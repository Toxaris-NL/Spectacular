//! Portable 48K snapshot state shared by the SNA and Z80 codecs.

use crate::FormatError;

/// Number of bytes in the 48K RAM image, starting at address 0x4000.
pub const RAM_SIZE: usize = 49_152;
/// Maximum accepted snapshot input, including headers and compressed blocks.
pub const MAX_SNAPSHOT_SIZE: usize = 256 * 1024;
/// T-states in a standard 48K video frame.
pub const FRAME_TSTATES: u32 = 69_888;

/// Architectural registers encoded by standard Spectrum snapshots.
///
/// WZ, Q, HALT, EI delay and other internal CPU latches are deliberately absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SnapshotRegisters {
    pub af: u16,
    pub bc: u16,
    pub de: u16,
    pub hl: u16,
    pub af_alt: u16,
    pub bc_alt: u16,
    pub de_alt: u16,
    pub hl_alt: u16,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    pub iff1: bool,
    pub iff2: bool,
    pub im: u8,
}

/// Portable state, not a full-machine save.
///
/// RAM is ordered by address from 0x4000. SNA export replaces two stack bytes
/// with PC and merges IFF1 into IFF2 on reload. Only Z80 v3 stores frame phase.
/// Input, debugger state, raster history and hidden CPU/ULA latches are omitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub regs: SnapshotRegisters,
    pub ram: Box<[u8; RAM_SIZE]>,
    pub border: u8,
    pub frame_phase: Option<u32>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            regs: SnapshotRegisters::default(),
            ram: Box::new([0; RAM_SIZE]),
            border: 0,
            frame_phase: None,
        }
    }
}

impl Snapshot {
    /// Validate public state before encoding or restoring it.
    pub fn validate(&self) -> Result<(), FormatError> {
        if self.regs.im > 2 {
            return Err(FormatError::Invalid {
                what: "snapshot interrupt mode",
            });
        }
        if self.border > 7 {
            return Err(FormatError::Invalid {
                what: "snapshot border colour",
            });
        }
        if self.frame_phase.is_some_and(|phase| phase >= FRAME_TSTATES) {
            return Err(FormatError::Invalid {
                what: "snapshot frame phase",
            });
        }
        Ok(())
    }
}

pub(crate) fn check_input_size(bytes: &[u8]) -> Result<(), FormatError> {
    if bytes.len() > MAX_SNAPSHOT_SIZE {
        return Err(FormatError::Invalid {
            what: "snapshot exceeds 256 KiB",
        });
    }
    Ok(())
}
