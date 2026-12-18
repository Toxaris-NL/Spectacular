use super::decode::{decode, Fields};

/// One decoded instruction, separate from its address or encoded bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DisassembledInstruction {
    /// Canonical instruction text.
    pub text: String,
    /// Number of bytes consumed, including all prefixes.
    pub length: usize,
}

/// Disassembles one instruction at `address` using debugger-style byte access.
///
/// The callback must return the byte at the requested address without advancing emulated time.
/// Returns `None` if the complete address space contains only DD/FD prefixes.
pub fn disassemble(
    address: u16,
    read_byte: impl FnMut(u16) -> u8,
) -> Option<DisassembledInstruction> {
    let mut stream = ByteStream {
        start: address,
        length: 0,
        read_byte,
    };
    let mut index = None;
    let mut opcode = stream.byte();

    while let Some(prefix) = match opcode {
        0xdd => Some(Index::Ix),
        0xfd => Some(Index::Iy),
        _ => None,
    } {
        index = Some(prefix);
        if stream.length == 0x1_0000 {
            return None;
        }
        opcode = stream.byte();
    }

    let text = match opcode {
        0xcb => {
            if let Some(index) = index {
                let displacement = stream.byte() as i8;
                let fields = decode(stream.byte());
                indexed_cb(fields, index, displacement)
            } else {
                cb(decode(stream.byte()))
            }
        }
        0xed => ed(decode(stream.byte()), &mut stream),
        _ => base(decode(opcode), index, &mut stream),
    };
    Some(DisassembledInstruction {
        text,
        length: stream.length,
    })
}

#[derive(Clone, Copy)]
enum Index {
    Ix,
    Iy,
}

impl Index {
    fn name(self) -> &'static str {
        match self {
            Self::Ix => "IX",
            Self::Iy => "IY",
        }
    }

    fn high(self) -> &'static str {
        match self {
            Self::Ix => "IXH",
            Self::Iy => "IYH",
        }
    }

    fn low(self) -> &'static str {
        match self {
            Self::Ix => "IXL",
            Self::Iy => "IYL",
        }
    }
}

struct ByteStream<F> {
    start: u16,
    length: usize,
    read_byte: F,
}

impl<F: FnMut(u16) -> u8> ByteStream<F> {
    fn byte(&mut self) -> u8 {
        let address = self.start.wrapping_add(self.length as u16);
        let byte = (self.read_byte)(address);
        self.length += 1;
        byte
    }

    fn word(&mut self) -> u16 {
        u16::from_le_bytes([self.byte(), self.byte()])
    }

    fn relative_target(&mut self) -> u16 {
        let displacement = self.byte() as i8;
        self.start
            .wrapping_add(self.length as u16)
            .wrapping_add_signed(i16::from(displacement))
    }
}

fn base<F: FnMut(u16) -> u8>(
    op: Fields,
    index: Option<Index>,
    stream: &mut ByteStream<F>,
) -> String {
    match (op.x, op.z) {
        (0, 0) => match op.y {
            0 => "NOP".to_owned(),
            1 => "EX AF, AF'".to_owned(),
            2 => format!("DJNZ {}", hex16(stream.relative_target())),
            3 => format!("JR {}", hex16(stream.relative_target())),
            _ => format!(
                "JR {}, {}",
                condition(op.y - 4),
                hex16(stream.relative_target())
            ),
        },
        (0, 1) if op.q == 0 => format!("LD {}, {}", pair(op.p, index), hex16(stream.word())),
        (0, 1) => format!("ADD {}, {}", hl(index), pair(op.p, index)),
        (0, 2) => match op.y {
            0 => "LD (BC), A".to_owned(),
            1 => "LD A, (BC)".to_owned(),
            2 => "LD (DE), A".to_owned(),
            3 => "LD A, (DE)".to_owned(),
            4 => format!("LD ({}), {}", hex16(stream.word()), hl(index)),
            5 => format!("LD {}, ({})", hl(index), hex16(stream.word())),
            6 => format!("LD ({}), A", hex16(stream.word())),
            _ => format!("LD A, ({})", hex16(stream.word())),
        },
        (0, 3) => format!(
            "{} {}",
            if op.q == 0 { "INC" } else { "DEC" },
            pair(op.p, index)
        ),
        (0, 4 | 5) => {
            let mnemonic = if op.z == 4 { "INC" } else { "DEC" };
            if op.y == 6 {
                format!(
                    "{} {}",
                    mnemonic,
                    indexed_memory(index, stream.byte() as i8)
                )
            } else {
                format!("{} {}", mnemonic, register(op.y, index, false))
            }
        }
        (0, 6) => {
            let destination = if op.y == 6 {
                indexed_memory(index, stream.byte() as i8)
            } else {
                register(op.y, index, false).to_owned()
            };
            format!("LD {}, {}", destination, hex8(stream.byte()))
        }
        (0, 7) => {
            const ACCUMULATOR: [&str; 8] =
                ["RLCA", "RRCA", "RLA", "RRA", "DAA", "CPL", "SCF", "CCF"];
            ACCUMULATOR[op.y as usize].to_owned()
        }
        (1, _) if op.y == 6 && op.z == 6 => "HALT".to_owned(),
        (1, _) => {
            let memory = op.y == 6 || op.z == 6;
            let destination = if op.y == 6 {
                indexed_memory(index, stream.byte() as i8)
            } else {
                register(op.y, index, memory).to_owned()
            };
            let source = if op.z == 6 {
                indexed_memory(index, stream.byte() as i8)
            } else {
                register(op.z, index, memory).to_owned()
            };
            format!("LD {}, {}", destination, source)
        }
        (2, _) => {
            const ALU: [&str; 8] = ["ADD A", "ADC A", "SUB", "SBC A", "AND", "XOR", "OR", "CP"];
            let source = if op.z == 6 {
                indexed_memory(index, stream.byte() as i8)
            } else {
                register(op.z, index, false).to_owned()
            };
            format!("{} {}", ALU[op.y as usize], source)
        }
        (3, 0) => format!("RET {}", condition(op.y)),
        (3, 1) if op.q == 0 => format!("POP {}", pair2(op.p, index)),
        (3, 1) => match op.p {
            0 => "RET".to_owned(),
            1 => "EXX".to_owned(),
            2 => format!("JP ({})", hl(index)),
            _ => format!("LD SP, {}", hl(index)),
        },
        (3, 2) => format!("JP {}, {}", condition(op.y), hex16(stream.word())),
        (3, 3) => match op.y {
            0 => format!("JP {}", hex16(stream.word())),
            1 => "PREFIX CB".to_owned(),
            2 => format!("OUT ({}), A", hex8(stream.byte())),
            3 => format!("IN A, ({})", hex8(stream.byte())),
            4 => format!("EX (SP), {}", hl(index)),
            5 => "EX DE, HL".to_owned(),
            6 => "DI".to_owned(),
            _ => "EI".to_owned(),
        },
        (3, 4) => format!("CALL {}, {}", condition(op.y), hex16(stream.word())),
        (3, 5) if op.q == 0 => format!("PUSH {}", pair2(op.p, index)),
        (3, 5) if op.p == 0 => format!("CALL {}", hex16(stream.word())),
        (3, 6) => {
            const ALU: [&str; 8] = ["ADD A", "ADC A", "SUB", "SBC A", "AND", "XOR", "OR", "CP"];
            format!("{} {}", ALU[op.y as usize], hex8(stream.byte()))
        }
        (3, 7) => format!("RST {}", hex16(u16::from(op.y) * 8)),
        _ => "NOP".to_owned(),
    }
}

fn cb(op: Fields) -> String {
    const ROTATE: [&str; 8] = ["RLC", "RRC", "RL", "RR", "SLA", "SRA", "SLL", "SRL"];
    let target = register(op.z, None, false);
    match op.x {
        0 => format!("{} {}", ROTATE[op.y as usize], target),
        1 => format!("BIT {}, {}", op.y, target),
        2 => format!("RES {}, {}", op.y, target),
        _ => format!("SET {}, {}", op.y, target),
    }
}

fn indexed_cb(op: Fields, index: Index, displacement: i8) -> String {
    const ROTATE: [&str; 8] = ["RLC", "RRC", "RL", "RR", "SLA", "SRA", "SLL", "SRL"];
    let memory = indexed_memory(Some(index), displacement);
    match op.x {
        0 if op.z != 6 => format!(
            "{} {}, {}",
            ROTATE[op.y as usize],
            memory,
            register(op.z, None, false)
        ),
        0 => format!("{} {}", ROTATE[op.y as usize], memory),
        1 => format!("BIT {}, {}", op.y, memory),
        2 if op.z != 6 => format!("RES {}, {}, {}", op.y, memory, register(op.z, None, false)),
        2 => format!("RES {}, {}", op.y, memory),
        3 if op.z != 6 => format!("SET {}, {}, {}", op.y, memory, register(op.z, None, false)),
        _ => format!("SET {}, {}", op.y, memory),
    }
}

fn ed<F: FnMut(u16) -> u8>(op: Fields, stream: &mut ByteStream<F>) -> String {
    if op.x == 1 {
        match op.z {
            0 => format!(
                "IN {}, (C)",
                if op.y == 6 {
                    "F"
                } else {
                    register(op.y, None, false)
                }
            ),
            1 => format!(
                "OUT (C), {}",
                if op.y == 6 {
                    "0"
                } else {
                    register(op.y, None, false)
                }
            ),
            2 => format!(
                "{} HL, {}",
                if op.q == 0 { "SBC" } else { "ADC" },
                pair(op.p, None)
            ),
            3 if op.q == 0 => format!("LD ({}), {}", hex16(stream.word()), pair(op.p, None)),
            3 => format!("LD {}, ({})", pair(op.p, None), hex16(stream.word())),
            4 => "NEG".to_owned(),
            5 if op.y & 1 != 0 => "RETI".to_owned(),
            5 => "RETN".to_owned(),
            6 => format!(
                "IM {}",
                match op.y {
                    0 | 1 | 4 | 5 => 0,
                    2 | 6 => 1,
                    _ => 2,
                }
            ),
            _ => match op.y {
                0 => "LD I, A".to_owned(),
                1 => "LD R, A".to_owned(),
                2 => "LD A, I".to_owned(),
                3 => "LD A, R".to_owned(),
                4 => "RRD".to_owned(),
                5 => "RLD".to_owned(),
                _ => "NOP".to_owned(),
            },
        }
    } else if op.x == 2 && op.y >= 4 && op.z <= 3 {
        const BLOCK: [[&str; 4]; 4] = [
            ["LDI", "CPI", "INI", "OUTI"],
            ["LDD", "CPD", "IND", "OUTD"],
            ["LDIR", "CPIR", "INIR", "OTIR"],
            ["LDDR", "CPDR", "INDR", "OTDR"],
        ];
        BLOCK[(op.y - 4) as usize][op.z as usize].to_owned()
    } else {
        "NOP".to_owned()
    }
}

fn register(code: u8, index: Option<Index>, memory_operand: bool) -> &'static str {
    match code {
        0 => "B",
        1 => "C",
        2 => "D",
        3 => "E",
        4 if !memory_operand => index.map_or("H", Index::high),
        5 if !memory_operand => index.map_or("L", Index::low),
        4 => "H",
        5 => "L",
        6 => "(HL)",
        _ => "A",
    }
}

fn pair(code: u8, index: Option<Index>) -> &'static str {
    match code {
        0 => "BC",
        1 => "DE",
        2 => hl(index),
        _ => "SP",
    }
}

fn pair2(code: u8, index: Option<Index>) -> &'static str {
    match code {
        3 => "AF",
        _ => pair(code, index),
    }
}

fn hl(index: Option<Index>) -> &'static str {
    index.map_or("HL", Index::name)
}

fn condition(code: u8) -> &'static str {
    ["NZ", "Z", "NC", "C", "PO", "PE", "P", "M"][code as usize]
}

fn indexed_memory(index: Option<Index>, displacement: i8) -> String {
    match index {
        Some(index) if displacement < 0 => {
            format!(
                "({}-{})",
                index.name(),
                i16::from(displacement).unsigned_abs()
            )
        }
        Some(index) => format!("({}+{})", index.name(), displacement),
        None => "(HL)".to_owned(),
    }
}

fn hex8(value: u8) -> String {
    format!("0x{value:02X}")
}

fn hex16(value: u16) -> String {
    format!("0x{value:04X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from_bytes(address: u16, bytes: &[u8]) -> DisassembledInstruction {
        disassemble(address, |byte_address| {
            bytes[byte_address.wrapping_sub(address) as usize]
        })
        .expect("instruction has a terminating opcode")
    }

    #[test]
    fn decodes_indexed_cb_displacement_and_length() {
        let instruction = from_bytes(0x1000, &[0xdd, 0xcb, 0x05, 0x06]);

        assert_eq!(instruction.text, "RLC (IX+5)");
        assert_eq!(instruction.length, 4);
    }

    #[test]
    fn decodes_indexed_memory_and_signed_displacement() {
        let instruction = from_bytes(0x2000, &[0xfd, 0x7e, 0xfe]);

        assert_eq!(instruction.text, "LD A, (IY-2)");
        assert_eq!(instruction.length, 3);
    }

    #[test]
    fn repeated_index_prefixes_use_the_last_index_register() {
        let instruction = from_bytes(0x3000, &[0xdd, 0xfd, 0x21, 0x34, 0x12]);

        assert_eq!(instruction.text, "LD IY, 0x1234");
        assert_eq!(instruction.length, 5);
    }

    #[test]
    fn ed_prefix_ignores_index_substitution_and_counts_all_bytes() {
        let instruction = from_bytes(0x4000, &[0xdd, 0xed, 0x44]);

        assert_eq!(instruction.text, "NEG");
        assert_eq!(instruction.length, 3);
    }

    #[test]
    fn ed_undocumented_input_names_the_flags_register() {
        let instruction = from_bytes(0x5000, &[0xed, 0x70]);

        assert_eq!(instruction.text, "IN F, (C)");
        assert_eq!(instruction.length, 2);
    }

    #[test]
    fn ed_retn_and_reti_duplicates_are_named_correctly() {
        for (opcode, mnemonic) in [
            (0x45, "RETN"),
            (0x4d, "RETI"),
            (0x55, "RETN"),
            (0x5d, "RETI"),
            (0x65, "RETN"),
            (0x6d, "RETI"),
            (0x75, "RETN"),
            (0x7d, "RETI"),
        ] {
            let instruction = from_bytes(0x6000, &[0xed, opcode]);

            assert_eq!(instruction.text, mnemonic);
            assert_eq!(instruction.length, 2);
        }
    }

    #[test]
    fn formats_register_names_and_operand_separators() {
        let instruction = from_bytes(0x7000, &[0x41]);

        assert_eq!(instruction.text, "LD B, C");
        assert_eq!(instruction.length, 1);
    }

    #[test]
    fn formats_byte_and_word_immediates_as_fixed_width_hex() {
        let byte = from_bytes(0x7100, &[0x3e, 0x2a]);
        let word = from_bytes(0x7200, &[0x21, 0x34, 0x12]);

        assert_eq!(byte.text, "LD A, 0x2A");
        assert_eq!(byte.length, 2);
        assert_eq!(word.text, "LD HL, 0x1234");
        assert_eq!(word.length, 3);
    }

    #[test]
    fn formats_memory_operands_and_addresses_consistently() {
        let instruction = from_bytes(0x7300, &[0x32, 0x34, 0x12]);

        assert_eq!(instruction.text, "LD (0x1234), A");
        assert_eq!(instruction.length, 3);
    }

    #[test]
    fn formats_relative_target_addresses_with_wraparound() {
        let instruction = from_bytes(0xffff, &[0x18, 0xfe]);

        assert_eq!(instruction.text, "JR 0xFFFF");
        assert_eq!(instruction.length, 2);
    }
}
