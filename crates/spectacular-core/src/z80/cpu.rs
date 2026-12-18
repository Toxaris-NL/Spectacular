use super::decode::{decode, Fields};
use super::{flag, InterruptLines, Regs};
use crate::bus::Bus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IndexRegister {
    Ix,
    Iy,
}

/// Z80 processor state and single-instruction execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cpu {
    /// Main, shadow, index, and hidden processor registers.
    pub regs: Regs,
    nmi_line: bool,
    q_written: bool,
}

impl Cpu {
    /// Creates a processor with all registers cleared.
    pub fn new() -> Self {
        Self::default()
    }

    /// Executes one step through `bus` with external interrupt lines deasserted.
    pub fn step(&mut self, bus: &mut impl Bus) {
        self.step_with_interrupts(bus, InterruptLines::default());
    }

    /// Samples interrupt lines, then accepts an interrupt or executes one instruction.
    pub fn step_with_interrupts(&mut self, bus: &mut impl Bus, lines: InterruptLines) {
        self.q_written = false;
        let p_latch = self.regs.p;
        self.regs.p = false;
        let nmi_edge = lines.nmi && !self.nmi_line;
        self.nmi_line = lines.nmi;
        let ei_delay = self.regs.ei_pending;

        if nmi_edge {
            self.regs.ei_pending = false;
            self.accept_nmi(bus);
            self.finish_q();
            return;
        }
        if let Some(data) = lines.int_data {
            if self.regs.iff1 && !ei_delay {
                self.accept_int(data, p_latch, bus);
                self.finish_q();
                return;
            }
        }
        if ei_delay {
            self.regs.ei_pending = false;
        }
        if self.regs.halted {
            self.halt_cycle(bus);
            self.finish_q();
            return;
        }

        self.execute_instruction(bus);
        self.finish_q();
    }

    fn execute_instruction(&mut self, bus: &mut impl Bus) {
        let opcode = self.fetch_m1(bus);
        self.execute_opcode(opcode, None, bus);
    }

    fn execute_opcode(
        &mut self,
        mut opcode: u8,
        mut index: Option<IndexRegister>,
        bus: &mut impl Bus,
    ) {
        while let Some(prefix) = match opcode {
            0xdd => Some(IndexRegister::Ix),
            0xfd => Some(IndexRegister::Iy),
            _ => None,
        } {
            index = Some(prefix);
            self.regs.q = 0;
            opcode = self.fetch_m1(bus);
        }
        match opcode {
            0xcb => {
                if let Some(index) = index {
                    let address = self.indexed_address(index, bus);
                    let fields = decode(self.fetch_byte(bus));
                    bus.tick(2);
                    self.execute_indexed_cb(fields, address, bus);
                } else {
                    let fields = decode(self.fetch_m1(bus));
                    self.execute_cb(fields, bus);
                }
            }
            0xed => {
                let fields = decode(self.fetch_m1(bus));
                self.execute_ed(fields, bus);
            }
            _ => {
                let fields = decode(opcode);
                if let Some(index) = index {
                    self.execute_indexed(fields, index, bus);
                } else {
                    self.execute_unprefixed(fields, bus);
                }
            }
        }
    }

    fn accept_nmi(&mut self, bus: &mut impl Bus) {
        self.regs.halted = false;
        self.regs.iff2 = self.regs.iff1;
        self.regs.iff1 = false;
        self.increment_r();
        bus.tick(5);
        self.push(bus, self.regs.pc);
        self.regs.pc = 0x0066;
        self.regs.wz = self.regs.pc;
    }

    fn accept_int(&mut self, data: u8, p_latch: bool, bus: &mut impl Bus) {
        self.regs.halted = false;
        self.regs.iff1 = false;
        self.regs.iff2 = false;
        self.regs.ei_pending = false;
        if p_latch {
            self.set_f(self.f() & !flag::PV);
        }
        self.increment_r();
        match self.regs.im {
            0 => {
                bus.tick(6);
                self.execute_opcode(data, None, bus);
            }
            1 => {
                bus.tick(7);
                self.push(bus, self.regs.pc);
                self.regs.pc = 0x0038;
                self.regs.wz = self.regs.pc;
            }
            _ => {
                bus.tick(7);
                let vector = (u16::from(self.regs.i) << 8) | u16::from(data);
                let low = self.read_mem(bus, vector);
                let high = self.read_mem(bus, vector.wrapping_add(1));
                self.push(bus, self.regs.pc);
                self.regs.pc = u16::from_le_bytes([low, high]);
                self.regs.wz = self.regs.pc;
            }
        }
    }

    fn halt_cycle(&mut self, bus: &mut impl Bus) {
        let address = self.regs.pc.wrapping_sub(1);
        bus.contend(address, 4);
        bus.read(address);
        bus.tick(4);
        self.increment_r();
    }

    fn finish_q(&mut self) {
        self.regs.q = if self.q_written { self.f() } else { 0 };
        self.q_written = false;
    }

    fn execute_indexed(&mut self, op: Fields, index: IndexRegister, bus: &mut impl Bus) {
        match (op.x, op.z) {
            (0, 1) if op.q == 0 && op.p == 2 => {
                let value = self.fetch_word(bus);
                self.set_index(index, value);
            }
            (0, 1) if op.q == 1 => {
                let lhs = self.index(index);
                let rhs = self.indexed_pair(op.p, index);
                let result = lhs.wrapping_add(rhs);
                let mut f = self.f() & (flag::S | flag::Z | flag::PV);
                f |= result.to_be_bytes()[0] & (flag::X | flag::Y);
                if (lhs & 0x0fff) + (rhs & 0x0fff) > 0x0fff {
                    f |= flag::H;
                }
                if u32::from(lhs) + u32::from(rhs) > 0xffff {
                    f |= flag::C;
                }
                self.set_f(f);
                self.set_index(index, result);
                self.regs.wz = lhs.wrapping_add(1);
                bus.tick(7);
            }
            (0, 2) if matches!(op.y, 4 | 5) => {
                let address = self.fetch_word(bus);
                if op.y == 4 {
                    let [low, high] = self.index(index).to_le_bytes();
                    self.write_mem(bus, address, low);
                    self.write_mem(bus, address.wrapping_add(1), high);
                } else {
                    let low = self.read_mem(bus, address);
                    let high = self.read_mem(bus, address.wrapping_add(1));
                    self.set_index(index, u16::from_le_bytes([low, high]));
                }
                self.regs.wz = address.wrapping_add(1);
            }
            (0, 3) if op.p == 2 => {
                let value = self.index(index);
                self.set_index(
                    index,
                    if op.q == 0 {
                        value.wrapping_add(1)
                    } else {
                        value.wrapping_sub(1)
                    },
                );
                bus.tick(2);
            }
            (0, 4 | 5) => self.execute_indexed_inc_dec(op, index, bus),
            (0, 6) => self.execute_indexed_load(op, index, bus),
            (1, _) => self.execute_indexed_load_registers(op, index, bus),
            (2, _) => {
                let value = if op.z == 6 {
                    let address = self.indexed_address(index, bus);
                    bus.tick(5);
                    self.read_mem(bus, address)
                } else if matches!(op.z, 4 | 5) {
                    self.indexed_reg8(index, op.z)
                } else {
                    self.reg8(op.z)
                };
                self.alu(op.y, value);
            }
            (3, 1) if op.q == 0 && op.p == 2 => {
                let value = self.pop(bus);
                self.set_index(index, value);
            }
            (3, 1) if op.q != 0 && op.p == 2 => {
                self.regs.pc = self.index(index);
            }
            (3, 1) if op.q != 0 && op.p == 3 => {
                self.regs.sp = self.index(index);
                bus.tick(2);
            }
            (3, 3) if op.y == 4 => {
                let value = self.exchange_stack(self.index(index), bus);
                self.set_index(index, value);
            }
            (3, 5) if op.q == 0 && op.p == 2 => {
                bus.tick(1);
                self.push(bus, self.index(index));
            }
            _ => self.execute_unprefixed(op, bus),
        }
    }

    fn execute_indexed_inc_dec(&mut self, op: Fields, index: IndexRegister, bus: &mut impl Bus) {
        if op.y == 6 {
            let address = self.indexed_address(index, bus);
            bus.tick(5);
            let value = self.read_mem(bus, address);
            let result = if op.z == 4 {
                self.inc8(value)
            } else {
                self.dec8(value)
            };
            bus.tick(1);
            self.write_mem(bus, address, result);
        } else if matches!(op.y, 4 | 5) {
            let value = self.indexed_reg8(index, op.y);
            let result = if op.z == 4 {
                self.inc8(value)
            } else {
                self.dec8(value)
            };
            self.set_indexed_reg8(index, op.y, result);
        } else {
            let value = self.reg8(op.y);
            let result = if op.z == 4 {
                self.inc8(value)
            } else {
                self.dec8(value)
            };
            self.set_reg8(op.y, result);
        }
    }

    fn execute_indexed_load(&mut self, op: Fields, index: IndexRegister, bus: &mut impl Bus) {
        if op.y == 6 {
            let address = self.indexed_address(index, bus);
            let value = self.fetch_byte(bus);
            bus.tick(2);
            self.write_mem(bus, address, value);
        } else if matches!(op.y, 4 | 5) {
            let value = self.fetch_byte(bus);
            self.set_indexed_reg8(index, op.y, value);
        } else {
            let value = self.fetch_byte(bus);
            self.set_reg8(op.y, value);
        }
    }

    fn execute_indexed_load_registers(
        &mut self,
        op: Fields,
        index: IndexRegister,
        bus: &mut impl Bus,
    ) {
        if op.y == 6 && op.z == 6 {
            self.regs.halted = true;
        } else if op.y == 6 || op.z == 6 {
            let address = self.indexed_address(index, bus);
            bus.tick(5);
            let value = if op.z == 6 {
                self.read_mem(bus, address)
            } else {
                self.reg8(op.z)
            };
            if op.y == 6 {
                self.write_mem(bus, address, value);
            } else {
                self.set_reg8(op.y, value);
            }
        } else {
            let value = self.indexed_reg8(index, op.z);
            self.set_indexed_reg8(index, op.y, value);
        }
    }

    fn execute_indexed_cb(&mut self, op: Fields, address: u16, bus: &mut impl Bus) {
        let value = self.read_mem(bus, address);
        let result = match op.x {
            0 => {
                let old_carry = u8::from(self.f() & flag::C != 0);
                let (result, carry) = match op.y {
                    0 => (value.rotate_left(1), value >> 7),
                    1 => (value.rotate_right(1), value & 1),
                    2 => ((value << 1) | old_carry, value >> 7),
                    3 => ((value >> 1) | (old_carry << 7), value & 1),
                    4 => (value << 1, value >> 7),
                    5 => ((value >> 1) | (value & 0x80), value & 1),
                    6 => ((value << 1) | 1, value >> 7),
                    _ => (value >> 1, value & 1),
                };
                self.set_f(sz53(result) | parity_flags(result) | carry);
                result
            }
            1 => {
                let mask = 1 << op.y;
                let set = value & mask != 0;
                let mut f =
                    (self.f() & flag::C) | flag::H | ((address >> 8) as u8 & (flag::X | flag::Y));
                if !set {
                    f |= flag::Z | flag::PV;
                }
                if op.y == 7 && set {
                    f |= flag::S;
                }
                self.set_f(f);
                bus.tick(1);
                return;
            }
            2 => value & !(1 << op.y),
            _ => value | (1 << op.y),
        };
        bus.tick(1);
        self.write_mem(bus, address, result);
        if op.z != 6 {
            self.set_reg8(op.z, result);
        }
    }

    fn execute_cb(&mut self, op: Fields, bus: &mut impl Bus) {
        let value = self.read_r(op.z, bus);
        match op.x {
            0 => {
                let old_carry = u8::from(self.f() & flag::C != 0);
                let (result, carry) = match op.y {
                    0 => (value.rotate_left(1), value >> 7),
                    1 => (value.rotate_right(1), value & 1),
                    2 => ((value << 1) | old_carry, value >> 7),
                    3 => ((value >> 1) | (old_carry << 7), value & 1),
                    4 => (value << 1, value >> 7),
                    5 => ((value >> 1) | (value & 0x80), value & 1),
                    6 => ((value << 1) | 1, value >> 7),
                    _ => (value >> 1, value & 1),
                };
                self.set_f(sz53(result) | parity_flags(result) | carry);
                if op.z == 6 {
                    bus.tick(1);
                }
                self.write_r(op.z, result, bus);
            }
            1 => {
                let mask = 1 << op.y;
                let set = value & mask != 0;
                let xy = if op.z == 6 {
                    (self.regs.wz >> 8) as u8 & (flag::X | flag::Y)
                } else {
                    value & (flag::X | flag::Y)
                };
                let mut f = (self.f() & flag::C) | flag::H | xy;
                if !set {
                    f |= flag::Z | flag::PV;
                }
                if op.y == 7 && set {
                    f |= flag::S;
                }
                self.set_f(f);
                if op.z == 6 {
                    bus.tick(1);
                }
            }
            2 | 3 => {
                let mask = 1 << op.y;
                let result = if op.x == 2 {
                    value & !mask
                } else {
                    value | mask
                };
                if op.z == 6 {
                    bus.tick(1);
                }
                self.write_r(op.z, result, bus);
            }
            _ => unreachable!(),
        }
    }

    fn execute_ed(&mut self, op: Fields, bus: &mut impl Bus) {
        if op.x == 1 {
            match op.z {
                0 => {
                    let port = self.regs.bc;
                    let value = self.port_in(bus, port);
                    if op.y != 6 {
                        self.set_reg8(op.y, value);
                    }
                    self.set_f((self.f() & flag::C) | sz53(value) | parity_flags(value));
                    self.regs.wz = port.wrapping_add(1);
                }
                1 => {
                    let value = if op.y == 6 { 0 } else { self.reg8(op.y) };
                    let port = self.regs.bc;
                    self.port_out(bus, port, value);
                    self.regs.wz = port.wrapping_add(1);
                }
                2 => self.adc_sbc_hl(self.pair(op.p), op.q != 0, bus),
                3 => {
                    let address = self.fetch_word(bus);
                    if op.q == 0 {
                        let [low, high] = self.pair(op.p).to_le_bytes();
                        self.write_mem(bus, address, low);
                        self.write_mem(bus, address.wrapping_add(1), high);
                    } else {
                        let low = self.read_mem(bus, address);
                        let high = self.read_mem(bus, address.wrapping_add(1));
                        self.set_pair(op.p, u16::from_le_bytes([low, high]));
                    }
                    self.regs.wz = address.wrapping_add(1);
                }
                4 => {
                    let value = self.a();
                    self.set_a(0);
                    self.alu(2, value);
                }
                5 => {
                    self.regs.pc = self.pop(bus);
                    self.regs.wz = self.regs.pc;
                    self.regs.iff1 = self.regs.iff2;
                }
                6 => {
                    self.regs.im = match op.y {
                        0 | 1 | 4 | 5 => 0,
                        2 | 6 => 1,
                        _ => 2,
                    };
                }
                7 => self.execute_ed_misc(op.y, bus),
                _ => unreachable!(),
            }
        } else if op.x == 2 && op.y >= 4 && op.z <= 3 {
            self.execute_block(op, bus);
        }
    }

    fn execute_ed_misc(&mut self, y: u8, bus: &mut impl Bus) {
        match y {
            0 => {
                self.regs.i = self.a();
                bus.tick(1);
            }
            1 => {
                self.regs.r = self.a();
                bus.tick(1);
            }
            2 | 3 => {
                let value = if y == 2 { self.regs.i } else { self.regs.r };
                self.set_a(value);
                let mut f = (self.f() & flag::C) | sz53(value);
                if self.regs.iff2 {
                    f |= flag::PV;
                }
                self.set_f(f);
                self.regs.p = true;
                bus.tick(1);
            }
            4 | 5 => {
                let value = self.read_mem(bus, self.regs.hl);
                let a = self.a();
                let (new_a, new_mem) = if y == 4 {
                    ((a & 0xf0) | (value & 0x0f), (a << 4) | (value >> 4))
                } else {
                    ((a & 0xf0) | (value >> 4), (value << 4) | (a & 0x0f))
                };
                bus.tick(4);
                self.write_mem(bus, self.regs.hl, new_mem);
                self.set_a(new_a);
                self.set_f((self.f() & flag::C) | sz53(new_a) | parity_flags(new_a));
                self.regs.wz = self.regs.hl.wrapping_add(1);
            }
            _ => {}
        }
    }

    fn adc_sbc_hl(&mut self, rhs: u16, add: bool, bus: &mut impl Bus) {
        let lhs = self.regs.hl;
        let carry = u32::from(self.f() & flag::C != 0);
        let result;
        let mut f;
        if add {
            let sum = u32::from(lhs) + u32::from(rhs) + carry;
            result = sum as u16;
            f = (result.to_be_bytes()[0]) & (flag::S | flag::X | flag::Y);
            if result == 0 {
                f |= flag::Z;
            }
            if (lhs ^ rhs ^ result) & 0x1000 != 0 {
                f |= flag::H;
            }
            if (!(lhs ^ rhs) & (lhs ^ result)) & 0x8000 != 0 {
                f |= flag::PV;
            }
            if sum > 0xffff {
                f |= flag::C;
            }
        } else {
            let subtrahend = u32::from(rhs) + carry;
            result = lhs.wrapping_sub(rhs).wrapping_sub(carry as u16);
            f = (result.to_be_bytes()[0]) & (flag::S | flag::X | flag::Y);
            if result == 0 {
                f |= flag::Z;
            }
            f |= flag::N;
            if (lhs ^ rhs ^ result) & 0x1000 != 0 {
                f |= flag::H;
            }
            if ((lhs ^ rhs) & (lhs ^ result)) & 0x8000 != 0 {
                f |= flag::PV;
            }
            if u32::from(lhs) < subtrahend {
                f |= flag::C;
            }
        }
        self.regs.hl = result;
        self.set_f(f);
        self.regs.wz = lhs.wrapping_add(1);
        bus.tick(7);
    }

    fn execute_block(&mut self, op: Fields, bus: &mut impl Bus) {
        let decrement = op.y & 1 != 0;
        let repeat = op.y >= 6;
        let direction: i16 = if decrement { -1 } else { 1 };
        match op.z {
            0 => {
                let value = self.read_mem(bus, self.regs.hl);
                self.write_mem(bus, self.regs.de, value);
                self.regs.hl = self.regs.hl.wrapping_add_signed(direction);
                self.regs.de = self.regs.de.wrapping_add_signed(direction);
                self.regs.bc = self.regs.bc.wrapping_sub(1);
                let sum = self.a().wrapping_add(value);
                let mut f = self.f() & (flag::S | flag::Z | flag::C);
                if self.regs.bc != 0 {
                    f |= flag::PV;
                }
                f |= (sum & flag::X) | ((sum & 0x02) << 4);
                self.set_f(f);
                bus.tick(2);
                if repeat && self.regs.bc != 0 {
                    self.repeat_block(bus);
                }
            }
            1 => {
                let value = self.read_mem(bus, self.regs.hl);
                let a = self.a();
                let result = a.wrapping_sub(value);
                let half = (a & 0x0f) < (value & 0x0f);
                self.regs.hl = self.regs.hl.wrapping_add_signed(direction);
                self.regs.bc = self.regs.bc.wrapping_sub(1);
                let adjusted = result.wrapping_sub(u8::from(half));
                let mut f = (self.f() & flag::C) | flag::N | (result & flag::S);
                if result == 0 {
                    f |= flag::Z;
                }
                if half {
                    f |= flag::H;
                }
                if self.regs.bc != 0 {
                    f |= flag::PV;
                }
                f |= (adjusted & flag::X) | ((adjusted & 0x02) << 4);
                self.set_f(f);
                bus.tick(5);
                self.regs.wz = self.regs.wz.wrapping_add_signed(direction);
                if repeat && self.regs.bc != 0 && result != 0 {
                    self.repeat_block(bus);
                }
            }
            2 => {
                bus.tick(1);
                let port = self.regs.bc;
                let value = self.port_in(bus, port);
                self.write_mem(bus, self.regs.hl, value);
                self.regs.hl = self.regs.hl.wrapping_add_signed(direction);
                let b = self.reg_hi(self.regs.bc).wrapping_sub(1);
                self.set_reg_hi(0, b);
                let c = self.reg_lo(self.regs.bc);
                let repeating = repeat && b != 0;
                let addend = if decrement {
                    c.wrapping_sub(1)
                } else {
                    c.wrapping_add(1)
                };
                self.set_block_io_flags(b, value, addend);
                self.regs.wz = port.wrapping_add_signed(direction);
                if repeating {
                    self.repeat_block_io(bus);
                }
            }
            3 => {
                bus.tick(1);
                let value = self.read_mem(bus, self.regs.hl);
                self.regs.hl = self.regs.hl.wrapping_add_signed(direction);
                let b = self.reg_hi(self.regs.bc).wrapping_sub(1);
                self.set_reg_hi(0, b);
                let port = self.regs.bc;
                self.port_out(bus, port, value);
                let l = self.reg_lo(self.regs.hl);
                self.set_block_io_flags(b, value, l);
                self.regs.wz = port.wrapping_add_signed(direction);
                if repeat && b != 0 {
                    self.repeat_block_io(bus);
                }
            }
            _ => unreachable!(),
        }
    }

    fn set_block_io_flags(&mut self, b: u8, value: u8, addend: u8) {
        let sum = u16::from(value) + u16::from(addend);
        let mut f = sz53(b);
        if value & 0x80 != 0 {
            f |= flag::N;
        }
        if sum > 0xff {
            f |= flag::H | flag::C;
        }
        if parity(((sum as u8) & 7) ^ b) {
            f |= flag::PV;
        }
        self.set_f(f);
    }

    fn repeat_block(&mut self, bus: &mut impl Bus) {
        self.regs.pc = self.regs.pc.wrapping_sub(2);
        self.regs.wz = self.regs.pc.wrapping_add(1);
        let xy = (self.regs.pc >> 8) as u8 & (flag::X | flag::Y);
        self.set_f((self.f() & !(flag::X | flag::Y)) | xy);
        bus.tick(5);
    }

    fn repeat_block_io(&mut self, bus: &mut impl Bus) {
        self.repeat_block(bus);

        let b = self.reg_hi(self.regs.bc);
        let f = self.f();
        let carry = f & flag::C != 0;
        let negative = f & flag::N != 0;
        let parity_adjustment = if carry && negative {
            b.wrapping_sub(1) & 7
        } else if carry {
            b.wrapping_add(1) & 7
        } else {
            b & 7
        };
        let mut adjusted = f;
        if !parity(parity_adjustment) {
            adjusted ^= flag::PV;
        }
        if carry {
            let half_carry = if negative {
                b & 0x0f == 0
            } else {
                b & 0x0f == 0x0f
            };
            if half_carry {
                adjusted |= flag::H;
            } else {
                adjusted &= !flag::H;
            }
        }
        self.set_f(adjusted);
    }

    fn execute_unprefixed(&mut self, op: Fields, bus: &mut impl Bus) {
        match op.x {
            0 => self.execute_x0(op, bus),
            1 => self.execute_x1(op, bus),
            2 => {
                let value = self.read_r(op.z, bus);
                self.alu(op.y, value);
            }
            _ => self.execute_x3(op, bus),
        }
    }

    fn execute_x0(&mut self, op: Fields, bus: &mut impl Bus) {
        match op.z {
            0 => match op.y {
                0 => {}
                1 => std::mem::swap(&mut self.regs.af, &mut self.regs.af_),
                2 => {
                    bus.tick(1);
                    let displacement = self.fetch_byte(bus) as i8;
                    let b = self.reg_hi(self.regs.bc).wrapping_sub(1);
                    self.set_reg_hi(0, b);
                    if b != 0 {
                        self.regs.pc = self.regs.pc.wrapping_add_signed(i16::from(displacement));
                        self.regs.wz = self.regs.pc;
                        bus.tick(5);
                    }
                }
                3 => self.relative_jump(bus, true),
                4..=7 => self.relative_jump(bus, self.condition(op.y - 4)),
                _ => unreachable!(),
            },
            1 if op.q == 0 => {
                let value = self.fetch_word(bus);
                self.set_pair(op.p, value);
            }
            1 => {
                let lhs = self.regs.hl;
                let rhs = self.pair(op.p);
                let result = lhs.wrapping_add(rhs);
                let half = (lhs & 0x0fff) + (rhs & 0x0fff) > 0x0fff;
                let carry = u32::from(lhs) + u32::from(rhs) > 0xffff;
                let mut f = self.f() & (flag::S | flag::Z | flag::PV);
                f |= (result.to_be_bytes()[0]) & (flag::X | flag::Y);
                if half {
                    f |= flag::H;
                }
                if carry {
                    f |= flag::C;
                }
                self.set_f(f);
                self.regs.hl = result;
                self.regs.wz = lhs.wrapping_add(1);
                bus.tick(7);
            }
            2 => self.execute_indirect_load(op.y, bus),
            3 => {
                let value = self.pair(op.p);
                self.set_pair(
                    op.p,
                    if op.q == 0 {
                        value.wrapping_add(1)
                    } else {
                        value.wrapping_sub(1)
                    },
                );
                bus.tick(2);
            }
            4 | 5 => {
                let value = self.read_r(op.y, bus);
                let result = if op.z == 4 {
                    self.inc8(value)
                } else {
                    self.dec8(value)
                };
                if op.y == 6 {
                    bus.tick(1);
                    self.write_mem(bus, self.regs.hl, result);
                } else {
                    self.set_reg8(op.y, result);
                }
            }
            6 => {
                let value = self.fetch_byte(bus);
                self.write_r(op.y, value, bus);
            }
            7 => self.execute_accumulator_misc(op.y),
            _ => unreachable!(),
        }
    }

    fn execute_indirect_load(&mut self, y: u8, bus: &mut impl Bus) {
        match y {
            0..=3 => {
                let address = self.pair(if y < 2 { 0 } else { 1 });
                if y & 1 == 0 {
                    self.write_mem(bus, address, self.a());
                    self.regs.wz = (u16::from(self.a()) << 8) | address.wrapping_add(1) & 0xff;
                } else {
                    let value = self.read_mem(bus, address);
                    self.set_a(value);
                    self.regs.wz = address.wrapping_add(1);
                }
            }
            4 | 5 => {
                let address = self.fetch_word(bus);
                if y == 4 {
                    let [low, high] = self.regs.hl.to_le_bytes();
                    self.write_mem(bus, address, low);
                    self.write_mem(bus, address.wrapping_add(1), high);
                } else {
                    let low = self.read_mem(bus, address);
                    let high = self.read_mem(bus, address.wrapping_add(1));
                    self.regs.hl = u16::from_le_bytes([low, high]);
                }
                self.regs.wz = address.wrapping_add(1);
            }
            6 | 7 => {
                let address = self.fetch_word(bus);
                if y == 6 {
                    let a = self.a();
                    self.write_mem(bus, address, a);
                    self.regs.wz = (u16::from(a) << 8) | (address.wrapping_add(1) & 0xff);
                } else {
                    let value = self.read_mem(bus, address);
                    self.set_a(value);
                    self.regs.wz = address.wrapping_add(1);
                }
            }
            _ => unreachable!(),
        }
    }

    fn execute_x1(&mut self, op: Fields, bus: &mut impl Bus) {
        if op.y == 6 && op.z == 6 {
            self.regs.halted = true;
        } else {
            let value = self.read_r(op.z, bus);
            self.write_r(op.y, value, bus);
        }
    }

    fn execute_x3(&mut self, op: Fields, bus: &mut impl Bus) {
        match op.z {
            0 => {
                bus.tick(1);
                if self.condition(op.y) {
                    self.regs.pc = self.pop(bus);
                    self.regs.wz = self.regs.pc;
                }
            }
            1 if op.q == 0 => {
                let value = self.pop(bus);
                self.set_pair2(op.p, value);
            }
            1 => match op.p {
                0 => {
                    self.regs.pc = self.pop(bus);
                    self.regs.wz = self.regs.pc;
                }
                1 => {
                    std::mem::swap(&mut self.regs.bc, &mut self.regs.bc_);
                    std::mem::swap(&mut self.regs.de, &mut self.regs.de_);
                    std::mem::swap(&mut self.regs.hl, &mut self.regs.hl_);
                }
                2 => {
                    self.regs.pc = self.regs.hl;
                }
                3 => {
                    self.regs.sp = self.regs.hl;
                    bus.tick(2);
                }
                _ => unreachable!(),
            },
            2 => {
                let target = self.fetch_word(bus);
                self.regs.wz = target;
                if self.condition(op.y) {
                    self.regs.pc = target;
                }
            }
            3 => self.execute_x3_z3(op.y, bus),
            4 => {
                let target = self.fetch_word(bus);
                self.regs.wz = target;
                if self.condition(op.y) {
                    bus.tick(1);
                    self.push(bus, self.regs.pc);
                    self.regs.pc = target;
                }
            }
            5 if op.q == 0 => {
                bus.tick(1);
                self.push(bus, self.pair2(op.p));
            }
            5 => {
                if op.p == 0 {
                    let target = self.fetch_word(bus);
                    bus.tick(1);
                    self.push(bus, self.regs.pc);
                    self.regs.pc = target;
                    self.regs.wz = target;
                }
            }
            6 => {
                let value = self.fetch_byte(bus);
                self.alu(op.y, value);
            }
            7 => {
                bus.tick(1);
                self.push(bus, self.regs.pc);
                self.regs.pc = u16::from(op.y) * 8;
                self.regs.wz = self.regs.pc;
            }
            _ => unreachable!(),
        }
    }

    fn execute_x3_z3(&mut self, y: u8, bus: &mut impl Bus) {
        match y {
            0 => {
                let target = self.fetch_word(bus);
                self.regs.pc = target;
                self.regs.wz = target;
            }
            1 => {}
            2 => {
                let low = self.fetch_byte(bus);
                let port = (u16::from(self.a()) << 8) | u16::from(low);
                self.port_out(bus, port, self.a());
                self.regs.wz = (u16::from(self.a()) << 8) | u16::from(low.wrapping_add(1));
            }
            3 => {
                let low = self.fetch_byte(bus);
                let a = self.a();
                let port = (u16::from(a) << 8) | u16::from(low);
                let value = self.port_in(bus, port);
                self.set_a(value);
                self.regs.wz = port.wrapping_add(1);
            }
            4 => self.exchange_stack_hl(bus),
            5 => std::mem::swap(&mut self.regs.de, &mut self.regs.hl),
            6 => {
                self.regs.iff1 = false;
                self.regs.iff2 = false;
                self.regs.ei_pending = false;
            }
            7 => {
                self.regs.iff1 = true;
                self.regs.iff2 = true;
                self.regs.ei_pending = true;
            }
            _ => unreachable!(),
        }
    }

    fn execute_accumulator_misc(&mut self, y: u8) {
        let a = self.a();
        let old_f = self.f();
        match y {
            0..=3 => {
                let carry = match y {
                    0 => a & 0x80 != 0,
                    1 => a & 1 != 0,
                    2 => a & 0x80 != 0,
                    _ => a & 1 != 0,
                };
                let result = match y {
                    0 => a.rotate_left(1),
                    1 => a.rotate_right(1),
                    2 => (a << 1) | u8::from(old_f & flag::C != 0),
                    _ => (a >> 1) | (u8::from(old_f & flag::C != 0) << 7),
                };
                self.set_a(result);
                self.set_f(
                    (old_f & (flag::S | flag::Z | flag::PV))
                        | (result & (flag::X | flag::Y))
                        | u8::from(carry),
                );
            }
            4 => self.decimal_adjust(),
            5 => {
                self.set_a(!a);
                self.set_f(
                    (old_f & (flag::S | flag::Z | flag::PV | flag::C))
                        | flag::H
                        | flag::N
                        | ((!a) & (flag::X | flag::Y)),
                );
            }
            6 => {
                self.set_f(
                    (old_f & (flag::S | flag::Z | flag::PV))
                        | ((self.regs.q ^ old_f) & (flag::X | flag::Y))
                        | (a & (flag::X | flag::Y))
                        | flag::C,
                );
            }
            7 => {
                let carry = old_f & flag::C != 0;
                let mut f = (old_f & (flag::S | flag::Z | flag::PV))
                    | ((self.regs.q ^ old_f) & (flag::X | flag::Y))
                    | (a & (flag::X | flag::Y));
                if carry {
                    f |= flag::H;
                } else {
                    f |= flag::C;
                }
                self.set_f(f);
            }
            _ => unreachable!(),
        }
    }

    fn decimal_adjust(&mut self) {
        let a = self.a();
        let old_f = self.f();
        let subtract = old_f & flag::N != 0;
        let mut correction = 0;
        let mut carry = old_f & flag::C != 0;
        if old_f & flag::H != 0 || a & 0x0f > 9 {
            correction |= 0x06;
        }
        if carry || a > 0x99 {
            correction |= 0x60;
            carry = true;
        }
        let result = if subtract {
            a.wrapping_sub(correction)
        } else {
            a.wrapping_add(correction)
        };
        let mut f = sz53(result) | parity_flags(result);
        if subtract {
            f |= flag::N;
        }
        if (a ^ result) & 0x10 != 0 {
            f |= flag::H;
        }
        if carry {
            f |= flag::C;
        }
        self.set_a(result);
        self.set_f(f);
    }

    fn relative_jump(&mut self, bus: &mut impl Bus, take: bool) {
        let displacement = self.fetch_byte(bus) as i8;
        if take {
            self.regs.pc = self.regs.pc.wrapping_add_signed(i16::from(displacement));
            self.regs.wz = self.regs.pc;
            bus.tick(5);
        }
    }

    fn alu(&mut self, operation: u8, value: u8) {
        let a = self.a();
        let carry_in = u8::from(self.f() & flag::C != 0 && matches!(operation, 1 | 3));
        match operation {
            0 | 1 => {
                let sum = u16::from(a) + u16::from(value) + u16::from(carry_in);
                let result = sum as u8;
                let mut f = sz53(result);
                if (a ^ value ^ result) & 0x10 != 0 {
                    f |= flag::H;
                }
                if (!(a ^ value) & (a ^ result)) & 0x80 != 0 {
                    f |= flag::PV;
                }
                if sum > 0xff {
                    f |= flag::C;
                }
                self.set_a(result);
                self.set_f(f);
            }
            2 | 3 | 7 => {
                let subtrahend = u16::from(value) + u16::from(carry_in);
                let result = a.wrapping_sub(value).wrapping_sub(carry_in);
                let mut f = sz53(result) | flag::N;
                if operation == 7 {
                    f = (f & !(flag::X | flag::Y)) | (value & (flag::X | flag::Y));
                }
                if (a ^ value ^ result) & 0x10 != 0 {
                    f |= flag::H;
                }
                if ((a ^ value) & (a ^ result)) & 0x80 != 0 {
                    f |= flag::PV;
                }
                if u16::from(a) < subtrahend {
                    f |= flag::C;
                }
                if operation != 7 {
                    self.set_a(result);
                }
                self.set_f(f);
            }
            4 => {
                let result = a & value;
                self.set_a(result);
                self.set_f(sz53(result) | parity_flags(result) | flag::H);
            }
            5 => {
                let result = a ^ value;
                self.set_a(result);
                self.set_f(sz53(result) | parity_flags(result));
            }
            6 => {
                let result = a | value;
                self.set_a(result);
                self.set_f(sz53(result) | parity_flags(result));
            }
            _ => unreachable!(),
        }
    }

    fn inc8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        let f = (self.f() & flag::C)
            | sz53(result)
            | if value & 0x0f == 0x0f { flag::H } else { 0 }
            | if value == 0x7f { flag::PV } else { 0 };
        self.set_f(f);
        result
    }

    fn dec8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        let f = (self.f() & flag::C)
            | sz53(result)
            | flag::N
            | if value & 0x0f == 0 { flag::H } else { 0 }
            | if value == 0x80 { flag::PV } else { 0 };
        self.set_f(f);
        result
    }

    fn condition(&self, condition: u8) -> bool {
        let f = self.f();
        match condition & 7 {
            0 => f & flag::Z == 0,
            1 => f & flag::Z != 0,
            2 => f & flag::C == 0,
            3 => f & flag::C != 0,
            4 => f & flag::PV == 0,
            5 => f & flag::PV != 0,
            6 => f & flag::S == 0,
            _ => f & flag::S != 0,
        }
    }

    fn read_r(&mut self, register: u8, bus: &mut impl Bus) -> u8 {
        if register == 6 {
            self.read_mem(bus, self.regs.hl)
        } else {
            self.reg8(register)
        }
    }

    fn write_r(&mut self, register: u8, value: u8, bus: &mut impl Bus) {
        if register == 6 {
            self.write_mem(bus, self.regs.hl, value);
        } else {
            self.set_reg8(register, value);
        }
    }

    fn reg8(&self, register: u8) -> u8 {
        match register {
            0 => self.reg_hi(self.regs.bc),
            1 => self.reg_lo(self.regs.bc),
            2 => self.reg_hi(self.regs.de),
            3 => self.reg_lo(self.regs.de),
            4 => self.reg_hi(self.regs.hl),
            5 => self.reg_lo(self.regs.hl),
            7 => self.a(),
            _ => unreachable!("memory register must be accessed through the bus"),
        }
    }

    fn indexed_reg8(&self, index: IndexRegister, register: u8) -> u8 {
        match register {
            4 => self.reg_hi(self.index(index)),
            5 => self.reg_lo(self.index(index)),
            _ => self.reg8(register),
        }
    }

    fn set_reg8(&mut self, register: u8, value: u8) {
        match register {
            0 => self.set_reg_hi(0, value),
            1 => self.set_reg_lo(0, value),
            2 => self.set_reg_hi(1, value),
            3 => self.set_reg_lo(1, value),
            4 => self.set_reg_hi(2, value),
            5 => self.set_reg_lo(2, value),
            7 => self.set_a(value),
            _ => unreachable!("memory register must be accessed through the bus"),
        }
    }

    fn set_indexed_reg8(&mut self, index: IndexRegister, register: u8, value: u8) {
        match register {
            4 => self.set_index(
                index,
                (u16::from(value) << 8) | (self.index(index) & 0x00ff),
            ),
            5 => self.set_index(index, (self.index(index) & 0xff00) | u16::from(value)),
            _ => self.set_reg8(register, value),
        }
    }

    fn index(&self, index: IndexRegister) -> u16 {
        match index {
            IndexRegister::Ix => self.regs.ix,
            IndexRegister::Iy => self.regs.iy,
        }
    }

    fn set_index(&mut self, index: IndexRegister, value: u16) {
        match index {
            IndexRegister::Ix => self.regs.ix = value,
            IndexRegister::Iy => self.regs.iy = value,
        }
    }

    fn indexed_pair(&self, pair: u8, index: IndexRegister) -> u16 {
        if pair & 3 == 2 {
            self.index(index)
        } else {
            self.pair(pair)
        }
    }

    fn indexed_address(&mut self, index: IndexRegister, bus: &mut impl Bus) -> u16 {
        let displacement = self.fetch_byte(bus) as i8;
        let address = self
            .index(index)
            .wrapping_add_signed(i16::from(displacement));
        self.regs.wz = address;
        address
    }

    fn pair(&self, pair: u8) -> u16 {
        match pair & 3 {
            0 => self.regs.bc,
            1 => self.regs.de,
            2 => self.regs.hl,
            _ => self.regs.sp,
        }
    }

    fn set_pair(&mut self, pair: u8, value: u16) {
        match pair & 3 {
            0 => self.regs.bc = value,
            1 => self.regs.de = value,
            2 => self.regs.hl = value,
            _ => self.regs.sp = value,
        }
    }

    fn pair2(&self, pair: u8) -> u16 {
        if pair & 3 == 3 {
            self.regs.af
        } else {
            self.pair(pair)
        }
    }

    fn set_pair2(&mut self, pair: u8, value: u16) {
        if pair & 3 == 3 {
            self.regs.af = value;
        } else {
            self.set_pair(pair, value);
        }
    }

    fn reg_hi(&self, value: u16) -> u8 {
        value.to_be_bytes()[0]
    }

    fn reg_lo(&self, value: u16) -> u8 {
        value.to_le_bytes()[0]
    }

    fn set_reg_hi(&mut self, pair: u8, value: u8) {
        let pair_value = self.pair(pair);
        let low = pair_value.to_le_bytes()[0];
        self.set_pair(pair, u16::from_le_bytes([low, value]));
    }

    fn set_reg_lo(&mut self, pair: u8, value: u8) {
        let pair_value = self.pair(pair);
        let high = pair_value.to_le_bytes()[1];
        self.set_pair(pair, u16::from_le_bytes([value, high]));
    }

    fn a(&self) -> u8 {
        self.reg_hi(self.regs.af)
    }

    fn f(&self) -> u8 {
        self.reg_lo(self.regs.af)
    }

    fn set_a(&mut self, value: u8) {
        let low = self.reg_lo(self.regs.af);
        self.regs.af = u16::from_le_bytes([low, value]);
    }

    fn set_f(&mut self, value: u8) {
        let high = self.reg_hi(self.regs.af);
        self.regs.af = u16::from_le_bytes([value, high]);
        self.q_written = true;
    }

    fn fetch_m1(&mut self, bus: &mut impl Bus) -> u8 {
        let address = self.regs.pc;
        bus.contend(address, 4);
        let opcode = bus.read(address);
        bus.tick(4);
        self.regs.pc = self.regs.pc.wrapping_add(1);
        self.increment_r();
        opcode
    }

    fn increment_r(&mut self) {
        self.regs.r = (self.regs.r & 0x80) | (self.regs.r.wrapping_add(1) & 0x7f);
    }

    fn fetch_byte(&mut self, bus: &mut impl Bus) -> u8 {
        let address = self.regs.pc;
        let value = self.read_mem(bus, address);
        self.regs.pc = self.regs.pc.wrapping_add(1);
        value
    }

    fn fetch_word(&mut self, bus: &mut impl Bus) -> u16 {
        let low = self.fetch_byte(bus);
        let high = self.fetch_byte(bus);
        u16::from_le_bytes([low, high])
    }

    fn read_mem(&mut self, bus: &mut impl Bus, address: u16) -> u8 {
        bus.contend(address, 3);
        let value = bus.read(address);
        bus.tick(3);
        value
    }

    fn write_mem(&mut self, bus: &mut impl Bus, address: u16, value: u8) {
        bus.contend(address, 3);
        bus.write(address, value);
        bus.tick(3);
    }

    fn port_in(&mut self, bus: &mut impl Bus, port: u16) -> u8 {
        bus.contend(port, 4);
        let value = bus.port_in(port);
        bus.tick(4);
        value
    }

    fn port_out(&mut self, bus: &mut impl Bus, port: u16, value: u8) {
        bus.contend(port, 4);
        bus.port_out(port, value);
        bus.tick(4);
    }

    fn push(&mut self, bus: &mut impl Bus, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        self.write_mem(bus, self.regs.sp, high);
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        self.write_mem(bus, self.regs.sp, low);
    }

    fn pop(&mut self, bus: &mut impl Bus) -> u16 {
        let low = self.read_mem(bus, self.regs.sp);
        self.regs.sp = self.regs.sp.wrapping_add(1);
        let high = self.read_mem(bus, self.regs.sp);
        self.regs.sp = self.regs.sp.wrapping_add(1);
        u16::from_le_bytes([low, high])
    }

    fn exchange_stack(&mut self, value: u16, bus: &mut impl Bus) -> u16 {
        let low = self.read_mem(bus, self.regs.sp);
        let high = self.read_mem(bus, self.regs.sp.wrapping_add(1));
        bus.tick(1);
        let [old_low, old_high] = value.to_le_bytes();
        self.write_mem(bus, self.regs.sp.wrapping_add(1), old_high);
        self.write_mem(bus, self.regs.sp, old_low);
        bus.tick(2);
        let exchanged = u16::from_le_bytes([low, high]);
        self.regs.wz = exchanged;
        exchanged
    }

    fn exchange_stack_hl(&mut self, bus: &mut impl Bus) {
        self.regs.hl = self.exchange_stack(self.regs.hl, bus);
    }
}

fn sz53(value: u8) -> u8 {
    (value & (flag::S | flag::X | flag::Y)) | if value == 0 { flag::Z } else { 0 }
}

fn parity(value: u8) -> bool {
    value.count_ones() & 1 == 0
}

fn parity_flags(value: u8) -> u8 {
    if parity(value) {
        flag::PV
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    enum Event {
        Contend(u16, u32),
        Read(u16, u8),
        Write(u16, u8),
        PortIn(u16),
        PortOut(u16, u8),
        Tick(u32),
    }

    struct RecordingBus {
        events: Vec<Event>,
        mem: Box<[u8; 65536]>,
        input: u8,
    }

    impl Default for RecordingBus {
        fn default() -> Self {
            Self {
                events: Vec::new(),
                mem: Box::new([0; 65536]),
                input: 0xff,
            }
        }
    }

    impl Bus for RecordingBus {
        fn read(&mut self, address: u16) -> u8 {
            let value = self.mem[usize::from(address)];
            self.events.push(Event::Read(address, value));
            value
        }

        fn write(&mut self, address: u16, value: u8) {
            self.events.push(Event::Write(address, value));
            self.mem[usize::from(address)] = value;
        }

        fn port_in(&mut self, port: u16) -> u8 {
            self.events.push(Event::PortIn(port));
            self.input
        }

        fn port_out(&mut self, port: u16, value: u8) {
            self.events.push(Event::PortOut(port, value));
        }

        fn tick(&mut self, tstates: u32) {
            self.events.push(Event::Tick(tstates));
        }

        fn contend(&mut self, address: u16, tstates: u32) {
            self.events.push(Event::Contend(address, tstates));
        }
    }

    fn run(opcode: u8, following: &[u8], cpu: &mut Cpu, bus: &mut RecordingBus) {
        bus.mem[0] = opcode;
        bus.mem[1..1 + following.len()].copy_from_slice(following);
        cpu.step(bus);
    }

    fn elapsed(bus: &RecordingBus) -> u32 {
        bus.events
            .iter()
            .filter_map(|event| match event {
                Event::Tick(tstates) => Some(*tstates),
                _ => None,
            })
            .sum()
    }

    #[test]
    fn nop_fetches_and_decodes_through_bus() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();

        run(0, &[], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.pc, 1);
        assert_eq!(cpu.regs.r, 1);
        assert_eq!(
            bus.events,
            [Event::Contend(0, 4), Event::Read(0, 0), Event::Tick(4)]
        );
    }

    #[test]
    fn ld_register_immediate_uses_memory_read_cycle() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();

        run(0x06, &[0x42], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.bc.to_be_bytes()[0], 0x42);
        assert_eq!(cpu.regs.pc, 2);
        assert_eq!(
            bus.events,
            [
                Event::Contend(0, 4),
                Event::Read(0, 0x06),
                Event::Tick(4),
                Event::Contend(1, 3),
                Event::Read(1, 0x42),
                Event::Tick(3),
            ]
        );
    }

    #[test]
    fn ld_memory_register_calls_contention_before_write() {
        let mut cpu = Cpu::new();
        cpu.regs.af = 0xab00;
        cpu.regs.hl = 0x4000;
        let mut bus = RecordingBus::default();

        run(0x77, &[], &mut cpu, &mut bus);

        assert_eq!(bus.mem[0x4000], 0xab);
        assert_eq!(
            &bus.events[3..],
            [
                Event::Contend(0x4000, 3),
                Event::Write(0x4000, 0xab),
                Event::Tick(3)
            ]
        );
    }

    #[test]
    fn arithmetic_sets_sign_overflow_and_half_carry() {
        let mut cpu = Cpu::new();
        cpu.regs.af = 0x7f00;
        cpu.regs.bc = 0x0100;
        let mut bus = RecordingBus::default();

        run(0x80, &[], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.af, 0x8094);
    }

    #[test]
    fn logical_operations_set_the_parity_flag() {
        let mut cpu = Cpu::new();
        cpu.regs.bc = 0x0003;
        let mut bus = RecordingBus::default();

        run(0xb1, &[], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.af.to_be_bytes(), [0x03, flag::PV]);
    }

    #[test]
    fn scf_and_ccf_use_q_for_undocumented_xy_flags() {
        let mut scf = Cpu::new();
        scf.regs.af = 0x272c;
        let mut scf_bus = RecordingBus::default();

        run(0x37, &[], &mut scf, &mut scf_bus);

        assert_eq!(scf.regs.af.to_be_bytes(), [0x27, 0x2d]);
        assert_eq!(scf.regs.q, 0x2d);

        let mut ccf = Cpu::new();
        ccf.regs.af = 0x9efc;
        let mut ccf_bus = RecordingBus::default();

        run(0x3f, &[], &mut ccf, &mut ccf_bus);

        assert_eq!(ccf.regs.af.to_be_bytes(), [0x9e, 0xed]);
        assert_eq!(ccf.regs.q, 0xed);
    }

    #[test]
    fn instructions_without_flag_alu_output_clear_q() {
        let mut cpu = Cpu::new();
        cpu.regs.q = 0xa5;
        let mut bus = RecordingBus::default();

        run(0x00, &[], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.q, 0);
    }

    #[test]
    fn add_hl_updates_wz_to_the_previous_hl_plus_one() {
        let mut cpu = Cpu::new();
        cpu.regs.hl = 0x1234;
        cpu.regs.bc = 1;
        cpu.regs.wz = 0xaaaa;
        let mut bus = RecordingBus::default();

        run(0x09, &[], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.hl, 0x1235);
        assert_eq!(cpu.regs.wz, 0x1235);
    }

    #[test]
    fn compare_block_operations_update_wz_in_their_direction() {
        for (opcode, expected_wz) in [(0xa1, 0x5001), (0xa9, 0x4fff)] {
            let mut cpu = Cpu::new();
            cpu.regs.af = 0x1000;
            cpu.regs.bc = 1;
            cpu.regs.hl = 0x3000;
            cpu.regs.wz = 0x5000;
            let mut bus = RecordingBus::default();
            bus.mem[0] = 0xed;
            bus.mem[1] = opcode;
            bus.mem[0x3000] = 0x11;

            cpu.step(&mut bus);

            assert_eq!(cpu.regs.wz, expected_wz);
            assert_eq!(cpu.regs.bc, 0);
        }
    }

    #[test]
    fn repeating_cpir_uses_instruction_address_for_wz() {
        let mut cpu = Cpu::new();
        cpu.regs.af = 0x1000;
        cpu.regs.bc = 2;
        cpu.regs.hl = 0x3000;
        cpu.regs.wz = 0x5000;
        let mut bus = RecordingBus::default();
        bus.mem[0] = 0xed;
        bus.mem[1] = 0xb1;
        bus.mem[0x3000] = 0x11;

        cpu.step(&mut bus);

        assert_eq!(cpu.regs.pc, 0);
        assert_eq!(cpu.regs.wz, 1);
        assert_eq!(cpu.regs.bc, 1);
    }

    #[test]
    fn repeating_cpir_flags_use_the_instruction_address_high_byte() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x9fff;
        cpu.regs.af = 0x261b;
        cpu.regs.bc = 0xc780;
        cpu.regs.hl = 0x5208;
        let mut bus = RecordingBus::default();
        bus.mem[0x9fff] = 0xed;
        bus.mem[0xa000] = 0xb1;
        bus.mem[0x5208] = 0xcb;

        cpu.step(&mut bus);

        assert_eq!(cpu.regs.pc, 0x9fff);
        assert_eq!(cpu.regs.wz, 0xa000);
        assert_eq!(cpu.f(), 0x1f);
    }

    #[test]
    fn repeating_inir_flags_use_the_input_and_updated_l() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x7bd7;
        cpu.regs.bc = 0x6d9d;
        cpu.regs.hl = 0x13b2;
        let mut bus = RecordingBus {
            input: 0x76,
            ..RecordingBus::default()
        };
        bus.mem[0x7bd7] = 0xed;
        bus.mem[0x7bd8] = 0xb2;

        cpu.step(&mut bus);

        assert_eq!(cpu.regs.pc, 0x7bd7);
        assert_eq!(cpu.regs.hl, 0x13b3);
        assert_eq!(cpu.regs.wz, 0x7bd8);
        assert_eq!(cpu.f(), 0x29);
    }

    #[test]
    fn nonrepeating_ini_flags_use_the_input_and_adjusted_c() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x5cb7;
        cpu.regs.bc = 0x40ed;
        cpu.regs.hl = 0x72d5;
        let mut bus = RecordingBus {
            input: 0x75,
            ..RecordingBus::default()
        };
        bus.mem[0x5cb7] = 0xed;
        bus.mem[0x5cb8] = 0xa2;

        cpu.step(&mut bus);

        assert_eq!(cpu.regs.bc, 0x3fed);
        assert_eq!(cpu.regs.hl, 0x72d6);
        assert_eq!(cpu.f(), 0x3d);
    }

    #[test]
    fn block_io_wz_uses_the_documented_bc_side_of_each_access() {
        let mut input = Cpu::new();
        input.regs.bc = 0x01d8;
        input.regs.hl = 0x3000;
        let mut input_bus = RecordingBus::default();
        input_bus.mem[0] = 0xed;
        input_bus.mem[1] = 0xa2;

        input.step(&mut input_bus);

        assert_eq!(input.regs.wz, 0x01d9);

        let mut output = Cpu::new();
        output.regs.bc = 0x0105;
        output.regs.hl = 0x3000;
        let mut output_bus = RecordingBus::default();
        output_bus.mem[0] = 0xed;
        output_bus.mem[1] = 0xa3;
        output_bus.mem[0x3000] = 0x42;

        output.step(&mut output_bus);

        assert_eq!(output.regs.wz, 0x0006);
    }

    #[test]
    fn taken_relative_jump_updates_pc_and_wz() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();

        run(0x18, &[0xfe], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.pc, 0);
        assert_eq!(cpu.regs.wz, 0);
        assert_eq!(bus.events.last(), Some(&Event::Tick(5)));
    }

    #[test]
    fn conditional_jump_sets_wz_even_when_not_taken() {
        let mut cpu = Cpu::new();
        cpu.regs.af = u16::from(flag::Z);
        let mut bus = RecordingBus::default();

        run(0xc2, &[0x34, 0x12], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.pc, 3);
        assert_eq!(cpu.regs.wz, 0x1234);
    }

    #[test]
    fn conditional_call_sets_wz_even_when_not_taken() {
        let mut cpu = Cpu::new();
        cpu.regs.af = u16::from(flag::Z);
        cpu.regs.sp = 0x8000;
        let mut bus = RecordingBus::default();

        run(0xc4, &[0x34, 0x12], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.pc, 3);
        assert_eq!(cpu.regs.sp, 0x8000);
        assert_eq!(cpu.regs.wz, 0x1234);
        assert!(!bus
            .events
            .iter()
            .any(|event| matches!(event, Event::Write(..))));
    }

    #[test]
    fn ex_de_hl_swaps_register_pairs() {
        let mut cpu = Cpu::new();
        cpu.regs.de = 0x1234;
        cpu.regs.hl = 0xabcd;
        let mut bus = RecordingBus::default();

        run(0xeb, &[], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.de, 0xabcd);
        assert_eq!(cpu.regs.hl, 0x1234);
    }

    #[test]
    fn immediate_output_uses_bus_contention_hook() {
        let mut cpu = Cpu::new();
        cpu.regs.af = 0x1200;
        let mut bus = RecordingBus::default();

        run(0xd3, &[0xf0], &mut cpu, &mut bus);

        assert!(bus.events.windows(3).any(|events| {
            events
                == [
                    Event::Contend(0x12f0, 4),
                    Event::PortOut(0x12f0, 0x12),
                    Event::Tick(4),
                ]
        }));
        assert_eq!(cpu.regs.wz, 0x12f1);
    }

    #[test]
    fn bit_hl_uses_wz_high_byte_for_xy_flags() {
        let mut cpu = Cpu::new();
        cpu.regs.af = 0xb3e3;
        cpu.regs.hl = 0xb3fd;
        cpu.regs.wz = 0x5d48;
        cpu.regs.pc = 1832;
        cpu.regs.r = 69;
        let mut bus = RecordingBus::default();
        bus.mem[1832] = 0xcb;
        bus.mem[1833] = 0x46;
        bus.mem[0xb3fd] = 0x6b;

        cpu.step(&mut bus);

        assert_eq!(cpu.regs.pc, 1834);
        assert_eq!(cpu.regs.r, 71);
        assert_eq!(cpu.regs.af.to_be_bytes()[1], 0x19);
        assert_eq!(bus.mem[0xb3fd], 0x6b);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            12
        );
        assert!(!bus
            .events
            .iter()
            .any(|event| matches!(event, Event::Write(..))));
    }

    #[test]
    fn rrd_and_rld_rotate_nibbles_and_use_read_internal_write_cycles() {
        for (opcode, initial_af, memory, expected_a, expected_memory, expected_flags) in [
            (0x67, 0x4244, 0x38, 0x48, 0x23, 0x0c),
            (0x6f, 0xa501, 0x3c, 0xa3, 0xc5, 0xa5),
        ] {
            let mut cpu = Cpu::new();
            cpu.regs.af = initial_af;
            cpu.regs.hl = if opcode == 0x67 { 0x098f } else { 0x4000 };
            if opcode == 0x67 {
                cpu.regs.pc = 63800;
                cpu.regs.r = 4;
            }
            let mut bus = RecordingBus::default();
            let pc = cpu.regs.pc;
            let address = cpu.regs.hl;
            bus.mem[usize::from(pc)] = 0xed;
            bus.mem[usize::from(pc.wrapping_add(1))] = opcode;
            bus.mem[usize::from(address)] = memory;

            cpu.step(&mut bus);

            assert_eq!(cpu.regs.af.to_be_bytes(), [expected_a, expected_flags]);
            assert_eq!(bus.mem[usize::from(address)], expected_memory);
            assert_eq!(cpu.regs.pc, pc.wrapping_add(2));
            assert_eq!(cpu.regs.wz, address.wrapping_add(1));
            if opcode == 0x67 {
                assert_eq!(cpu.regs.r, 6);
            }
            assert_eq!(
                bus.events
                    .iter()
                    .filter_map(|event| match event {
                        Event::Tick(tstates) => Some(*tstates),
                        _ => None,
                    })
                    .sum::<u32>(),
                18
            );
        }
    }

    #[test]
    fn cb_rotate_memory_writes_after_the_internal_cycle() {
        let mut cpu = Cpu::new();
        cpu.regs.hl = 0x4000;
        let mut bus = RecordingBus::default();
        bus.mem[0] = 0xcb;
        bus.mem[1] = 0x06;
        bus.mem[0x4000] = 0x81;

        cpu.step(&mut bus);

        assert_eq!(bus.mem[0x4000], 0x03);
        assert_eq!(cpu.regs.af.to_be_bytes()[1], flag::C | flag::PV);
        assert!(bus.events.windows(4).any(|events| {
            events
                == [
                    Event::Read(0x4000, 0x81),
                    Event::Tick(3),
                    Event::Tick(1),
                    Event::Contend(0x4000, 3),
                ]
        }));
        assert_eq!(bus.events.last(), Some(&Event::Tick(3)));
    }

    #[test]
    fn ed_duplicates_and_unassigned_opcodes_have_documented_behavior() {
        let mut neg = Cpu::new();
        neg.regs.af = 0x0100;
        let mut neg_bus = RecordingBus::default();

        run(0xed, &[0x4c], &mut neg, &mut neg_bus);

        assert_eq!(neg.regs.af, 0xffbb);

        let mut nop = Cpu::new();
        let mut nop_bus = RecordingBus::default();

        run(0xed, &[0x00], &mut nop, &mut nop_bus);

        assert_eq!(nop.regs.pc, 2);
        assert_eq!(
            nop_bus
                .events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            8
        );
    }

    #[test]
    fn dd_loads_and_updates_the_index_register() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();

        run(0xdd, &[0x21, 0x34, 0x12], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.ix, 0x1234);
        assert_eq!(cpu.regs.pc, 4);
    }

    #[test]
    fn repeated_index_prefixes_use_the_last_index_register() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();

        run(0xdd, &[0xfd, 0x21, 0x00, 0x40], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.ix, 0);
        assert_eq!(cpu.regs.iy, 0x4000);
        assert_eq!(cpu.regs.pc, 5);
        assert_eq!(cpu.regs.r, 3);
    }

    #[test]
    fn dd_immediate_store_to_indexed_memory_matches_oracle_timing() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 14463;
        cpu.regs.r = 126;
        cpu.regs.ix = 62978;
        let mut bus = RecordingBus::default();
        bus.mem[14463] = 0xdd;
        bus.mem[14464] = 0x36;
        bus.mem[14465] = 0x14;
        bus.mem[14466] = 0x2f;

        cpu.step(&mut bus);

        assert_eq!(bus.mem[62998], 0x2f);
        assert_eq!(cpu.regs.pc, 14467);
        assert_eq!(cpu.regs.r, 0);
        assert_eq!(cpu.regs.wz, 62998);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            19
        );
    }

    #[test]
    fn dd_load_and_store_exceptions_use_real_h() {
        let mut cpu = Cpu::new();
        cpu.regs.ix = 0x2000;
        cpu.regs.hl = 0xa511;
        let mut bus = RecordingBus::default();

        run(0xdd, &[0x74, 0x01], &mut cpu, &mut bus);

        assert_eq!(bus.mem[0x2001], 0xa5);
        assert_eq!(cpu.regs.ix, 0x2000);
        assert_eq!(cpu.regs.hl, 0xa511);
    }

    #[test]
    fn dd_register_half_operations_use_ixh() {
        let mut cpu = Cpu::new();
        cpu.regs.ix = 0x7f00;
        cpu.regs.af = 0x0001;
        let mut bus = RecordingBus::default();

        run(0xdd, &[0x24], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.ix, 0x8000);
        assert_eq!(cpu.regs.af.to_be_bytes()[1], 0x95);
    }

    #[test]
    fn indexed_memory_uses_signed_displacement_and_real_h_for_load_exception() {
        let mut cpu = Cpu::new();
        cpu.regs.ix = 0x2000;
        cpu.regs.hl = 0x1100;
        let mut bus = RecordingBus::default();
        bus.mem[0x1ffd] = 0xa5;

        run(0xdd, &[0x66, 0xfd], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.hl, 0xa500);
        assert_eq!(cpu.regs.ix, 0x2000);
        assert_eq!(cpu.regs.pc, 3);
        assert_eq!(cpu.regs.wz, 0x1ffd);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            19
        );
    }

    #[test]
    fn ddcb_writes_memory_and_copies_result_to_the_encoded_register() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 47794;
        cpu.regs.r = 31;
        cpu.regs.af = 0x614f;
        cpu.regs.bc = 0xfb65;
        cpu.regs.ix = 3321;
        let mut bus = RecordingBus::default();
        bus.mem[47794] = 0xdd;
        bus.mem[47795] = 0xcb;
        bus.mem[47796] = 0xf2;
        bus.mem[47797] = 0x00;
        bus.mem[3307] = 0xfb;

        cpu.step(&mut bus);

        assert_eq!(bus.mem[3307], 0xf7);
        assert_eq!(cpu.regs.bc.to_be_bytes()[0], 0xf7);
        assert_eq!(cpu.regs.af.to_be_bytes()[1], 0xa1);
        assert_eq!(cpu.regs.pc, 47798);
        assert_eq!(cpu.regs.r, 33);
        assert_eq!(cpu.regs.wz, 3307);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            23
        );
    }

    #[test]
    fn ddcb_bit_uses_effective_address_flags_without_writing_memory() {
        let mut cpu = Cpu::new();
        cpu.regs.ix = 0x5cff;
        cpu.regs.af = 0xa501;
        let mut bus = RecordingBus::default();
        bus.mem[0] = 0xdd;
        bus.mem[1] = 0xcb;
        bus.mem[2] = 1;
        bus.mem[3] = 0x46;
        bus.mem[0x5d00] = 1;

        cpu.step(&mut bus);

        assert_eq!(cpu.regs.af.to_be_bytes()[1], 0x19);
        assert_eq!(bus.mem[0x5d00], 1);
        assert_eq!(cpu.regs.wz, 0x5d00);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            20
        );
    }

    #[test]
    fn fd_loads_from_signed_iy_displacement() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 19047;
        cpu.regs.r = 39;
        cpu.regs.iy = 17117;
        cpu.regs.af = 0x7bf3;
        let mut bus = RecordingBus::default();
        bus.mem[19047] = 0xfd;
        bus.mem[19048] = 0x7e;
        bus.mem[19049] = 0xf5;
        bus.mem[17106] = 0xc2;

        cpu.step(&mut bus);

        assert_eq!(cpu.regs.af.to_be_bytes()[0], 0xc2);
        assert_eq!(cpu.regs.pc, 19050);
        assert_eq!(cpu.regs.r, 41);
        assert_eq!(cpu.regs.wz, 17106);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            19
        );
    }

    #[test]
    fn indexed_increment_matches_displacement_and_memory_timing() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 44694;
        cpu.regs.r = 24;
        cpu.regs.ix = 61245;
        cpu.regs.af = 0xcff8;
        let mut bus = RecordingBus::default();
        bus.mem[44694] = 0xdd;
        bus.mem[44695] = 0x34;
        bus.mem[44696] = 0xa6;
        bus.mem[61155] = 0xbf;

        cpu.step(&mut bus);

        assert_eq!(bus.mem[61155], 0xc0);
        assert_eq!(cpu.regs.af.to_be_bytes()[1], 0x90);
        assert_eq!(cpu.regs.pc, 44697);
        assert_eq!(cpu.regs.r, 26);
        assert_eq!(cpu.regs.wz, 61155);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            23
        );
    }

    #[test]
    fn ignored_index_prefix_still_consumes_its_fetch_cycle() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();

        run(0xfd, &[0x00], &mut cpu, &mut bus);

        assert_eq!(cpu.regs.pc, 2);
        assert_eq!(
            bus.events
                .iter()
                .filter_map(|event| match event {
                    Event::Tick(tstates) => Some(*tstates),
                    _ => None,
                })
                .sum::<u32>(),
            8
        );
    }

    #[test]
    fn im1_interrupt_pushes_pc_and_takes_thirteen_tstates() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x1234;
        cpu.regs.sp = 0x8000;
        cpu.regs.iff1 = true;
        cpu.regs.iff2 = true;
        cpu.regs.im = 1;
        let mut bus = RecordingBus::default();

        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xff),
                nmi: false,
            },
        );

        assert_eq!(cpu.regs.pc, 0x0038);
        assert_eq!(cpu.regs.sp, 0x7ffe);
        assert_eq!(bus.mem[0x7ffe], 0x34);
        assert_eq!(bus.mem[0x7fff], 0x12);
        assert!(!cpu.regs.iff1);
        assert!(!cpu.regs.iff2);
        assert_eq!(elapsed(&bus), 13);
    }

    #[test]
    fn masked_int_executes_the_next_instruction() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();
        bus.mem[0] = 0x00;

        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xff),
                nmi: false,
            },
        );

        assert_eq!(cpu.regs.pc, 1);
        assert_eq!(cpu.regs.sp, 0);
        assert_eq!(elapsed(&bus), 4);
    }

    #[test]
    fn im0_executes_the_spectrum_rst_38_byte_in_thirteen_tstates() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x1234;
        cpu.regs.sp = 0x8000;
        cpu.regs.iff1 = true;
        cpu.regs.iff2 = true;
        let mut bus = RecordingBus::default();

        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xff),
                nmi: false,
            },
        );

        assert_eq!(cpu.regs.pc, 0x0038);
        assert_eq!(cpu.regs.sp, 0x7ffe);
        assert_eq!(elapsed(&bus), 13);
    }

    #[test]
    fn im2_reads_the_vector_then_pushes_pc_in_nineteen_tstates() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x1234;
        cpu.regs.sp = 0x8000;
        cpu.regs.i = 0x40;
        cpu.regs.iff1 = true;
        cpu.regs.iff2 = true;
        cpu.regs.im = 2;
        let mut bus = RecordingBus::default();
        bus.mem[0x40fe] = 0x78;
        bus.mem[0x40ff] = 0x56;

        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xfe),
                nmi: false,
            },
        );

        assert_eq!(cpu.regs.pc, 0x5678);
        assert_eq!(cpu.regs.sp, 0x7ffe);
        assert_eq!(bus.mem[0x7ffe], 0x34);
        assert_eq!(bus.mem[0x7fff], 0x12);
        assert_eq!(elapsed(&bus), 19);
    }

    #[test]
    fn nmi_preserves_old_iff1_in_iff2_and_takes_eleven_tstates() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x1234;
        cpu.regs.sp = 0x8000;
        cpu.regs.iff1 = true;
        cpu.regs.iff2 = false;
        let mut bus = RecordingBus::default();

        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: None,
                nmi: true,
            },
        );

        assert_eq!(cpu.regs.pc, 0x0066);
        assert_eq!(cpu.regs.sp, 0x7ffe);
        assert!(!cpu.regs.iff1);
        assert!(cpu.regs.iff2);
        assert_eq!(elapsed(&bus), 11);
    }

    #[test]
    fn held_nmi_line_does_not_retrigger_without_a_new_edge() {
        let mut cpu = Cpu::new();
        cpu.regs.pc = 0x1234;
        cpu.regs.sp = 0x8000;
        let mut bus = RecordingBus::default();
        let lines = InterruptLines {
            int_data: None,
            nmi: true,
        };

        cpu.step_with_interrupts(&mut bus, lines);
        bus.events.clear();
        cpu.step_with_interrupts(&mut bus, lines);

        assert_eq!(cpu.regs.pc, 0x0067);
        assert_eq!(cpu.regs.sp, 0x7ffe);
        assert_eq!(elapsed(&bus), 4);
    }

    #[test]
    fn ei_defers_maskable_interrupt_until_after_the_following_instruction() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();
        bus.mem[0] = 0xfb;
        bus.mem[1] = 0x00;

        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xff),
                nmi: false,
            },
        );
        assert_eq!(cpu.regs.pc, 1);
        assert!(cpu.regs.ei_pending);

        bus.events.clear();
        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xff),
                nmi: false,
            },
        );
        assert_eq!(cpu.regs.pc, 2);
        assert!(!cpu.regs.ei_pending);
        assert!(!bus
            .events
            .iter()
            .any(|event| matches!(event, Event::Write(..))));

        bus.events.clear();
        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xff),
                nmi: false,
            },
        );
        assert_eq!(cpu.regs.pc, 0x0038);
        assert_eq!(elapsed(&bus), 13);
    }

    #[test]
    fn halted_cpu_repeats_m1_cycles_without_advancing_pc() {
        let mut cpu = Cpu::new();
        let mut bus = RecordingBus::default();
        run(0x76, &[], &mut cpu, &mut bus);
        assert!(cpu.regs.halted);
        assert_eq!(cpu.regs.pc, 1);

        bus.events.clear();
        cpu.step(&mut bus);

        assert_eq!(cpu.regs.pc, 1);
        assert_eq!(cpu.regs.r, 2);
        assert_eq!(
            bus.events,
            [Event::Contend(0, 4), Event::Read(0, 0x76), Event::Tick(4)]
        );
    }

    #[test]
    fn accepted_interrupt_releases_halt_and_pushes_post_halt_pc() {
        let mut cpu = Cpu::new();
        cpu.regs.sp = 0x8000;
        cpu.regs.iff1 = true;
        cpu.regs.im = 1;
        let mut bus = RecordingBus::default();
        run(0x76, &[], &mut cpu, &mut bus);

        cpu.step_with_interrupts(
            &mut bus,
            InterruptLines {
                int_data: Some(0xff),
                nmi: false,
            },
        );

        assert!(!cpu.regs.halted);
        assert_eq!(cpu.regs.pc, 0x0038);
        assert_eq!(bus.mem[0x7ffe], 1);
        assert_eq!(bus.mem[0x7fff], 0);
    }

    #[test]
    fn refresh_register_wraps_low_seven_bits_and_ld_r_a_sets_all_bits() {
        let mut cpu = Cpu::new();
        cpu.regs.r = 0xfe;
        let mut bus = RecordingBus::default();
        run(0x00, &[], &mut cpu, &mut bus);
        run(0x00, &[], &mut cpu, &mut bus);
        assert_eq!(cpu.regs.r, 0x80);

        cpu.regs.af = 0xf500;
        cpu.regs.pc = 0;
        bus.mem[0] = 0xed;
        bus.mem[1] = 0x4f;
        cpu.step(&mut bus);
        assert_eq!(cpu.regs.r, 0xf5);
    }
}
