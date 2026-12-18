//! Standard 48K SNA snapshots. PC occupies two exported RAM stack bytes.

use crate::snapshot::{check_input_size, Snapshot, SnapshotRegisters, RAM_SIZE};
use crate::{FormatError, Reader};

const HEADER_SIZE: usize = 27;
const FILE_SIZE: usize = HEADER_SIZE + RAM_SIZE;

fn stack_offset(sp: u16) -> Result<usize, FormatError> {
    if !(0x4000..=0xFFFE).contains(&sp) {
        return Err(FormatError::Invalid {
            what: "SNA PC stack word must be entirely in RAM",
        });
    }
    Ok(usize::from(sp) - 0x4000)
}

/// Read a standard 48K image. Restore PC/SP without executing RETN.
///
/// Both PC bytes must be RAM. IFF1 is set from IFF2; frame phase is absent.
pub fn read(bytes: &[u8]) -> Result<Snapshot, FormatError> {
    check_input_size(bytes)?;
    if bytes.len() < FILE_SIZE {
        return Err(FormatError::Truncated { what: "48K SNA" });
    }
    if bytes.len() != FILE_SIZE {
        return Err(FormatError::Unsupported {
            what: "non-48K SNA size",
        });
    }
    let mut reader = Reader::new(bytes);
    let mut regs = SnapshotRegisters {
        i: reader.u8("I")?,
        hl_alt: reader.u16("HL'")?,
        de_alt: reader.u16("DE'")?,
        bc_alt: reader.u16("BC'")?,
        af_alt: reader.u16("AF'")?,
        hl: reader.u16("HL")?,
        de: reader.u16("DE")?,
        bc: reader.u16("BC")?,
        iy: reader.u16("IY")?,
        ix: reader.u16("IX")?,
        ..SnapshotRegisters::default()
    };
    regs.iff2 = reader.u8("IFF2")? & 4 != 0;
    regs.iff1 = regs.iff2;
    regs.r = reader.u8("R")?;
    regs.af = reader.u16("AF")?;
    regs.sp = reader.u16("SP")?;
    regs.im = reader.u8("IM")?;
    let border = reader.u8("border")?;
    let mut ram = Box::new([0; RAM_SIZE]);
    ram.copy_from_slice(reader.bytes(RAM_SIZE, "RAM")?);
    let offset = stack_offset(regs.sp)?;
    regs.pc = u16::from_le_bytes([ram[offset], ram[offset + 1]]);
    regs.sp = regs.sp.wrapping_add(2);
    let snapshot = Snapshot {
        regs,
        ram,
        border,
        frame_phase: None,
    };
    snapshot.validate()?;
    Ok(snapshot)
}

/// Export without modifying source state.
///
/// PC replaces two bytes below SP in the exported RAM only. Both must be RAM;
/// original SP=0 is valid, while SP=0x4000 or 0x4001 cannot be represented.
/// Reload merges IFF1 into IFF2 and cannot preserve timing or hidden latches.
pub fn write(snapshot: &Snapshot) -> Result<Vec<u8>, FormatError> {
    snapshot.validate()?;
    let regs = &snapshot.regs;
    let saved_sp = regs.sp.wrapping_sub(2);
    let offset = stack_offset(saved_sp)?;
    let mut bytes = Vec::with_capacity(FILE_SIZE);
    bytes.push(regs.i);
    for pair in [
        regs.hl_alt,
        regs.de_alt,
        regs.bc_alt,
        regs.af_alt,
        regs.hl,
        regs.de,
        regs.bc,
        regs.iy,
        regs.ix,
    ] {
        bytes.extend_from_slice(&pair.to_le_bytes());
    }
    bytes.push(u8::from(regs.iff2) << 2);
    bytes.push(regs.r);
    bytes.extend_from_slice(&regs.af.to_le_bytes());
    bytes.extend_from_slice(&saved_sp.to_le_bytes());
    bytes.push(regs.im);
    bytes.push(snapshot.border);
    bytes.extend_from_slice(&snapshot.ram[..]);
    bytes[HEADER_SIZE + offset..HEADER_SIZE + offset + 2].copy_from_slice(&regs.pc.to_le_bytes());
    Ok(bytes)
}
