//! Bounded, read-only TAP parsing. Checksums are reported, never repaired.

use crate::{FormatError, Reader};

/// Maximum supported tape file size, including block length prefixes.
pub const MAX_TAP_SIZE: usize = 16 * 1024 * 1024;
/// Maximum number of blocks in one tape.
pub const MAX_TAP_BLOCKS: usize = 4096;

/// A structurally validated tape; empty tapes are valid but cannot play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tape {
    blocks: Vec<Block>,
}

impl Tape {
    /// Blocks in physical playback order.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }
}

/// A complete flag/payload/checksum block, including nonstandard data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    raw: Vec<u8>,
}

impl Block {
    /// Exact stored bytes, excluding the two-byte length prefix.
    pub fn raw(&self) -> &[u8] {
        &self.raw
    }

    /// The stored flag byte.
    pub fn flag(&self) -> u8 {
        self.raw[0]
    }

    /// Data between the flag and checksum.
    pub fn payload(&self) -> &[u8] {
        &self.raw[1..self.raw.len() - 1]
    }

    /// Whether all stored bytes XOR to zero.
    pub fn checksum_valid(&self) -> bool {
        self.raw.iter().fold(0, |xor, byte| xor ^ byte) == 0
    }

    /// Conventional header metadata, or `None` for unrecognized blocks.
    pub fn header(&self) -> Option<Header> {
        if self.flag() != 0 || self.raw.len() != 19 {
            return None;
        }
        let kind = match self.raw[1] {
            0 => HeaderType::Program,
            1 => HeaderType::NumberArray,
            2 => HeaderType::CharacterArray,
            3 => HeaderType::Code,
            _ => return None,
        };
        let mut name = [0; 10];
        name.copy_from_slice(&self.raw[2..12]);
        Some(Header {
            kind,
            name,
            data_length: u16::from_le_bytes([self.raw[12], self.raw[13]]),
            param1: u16::from_le_bytes([self.raw[14], self.raw[15]]),
            param2: u16::from_le_bytes([self.raw[16], self.raw[17]]),
        })
    }
}

/// Conventional Spectrum header type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderType {
    /// Tokenized BASIC program.
    Program,
    /// Numeric array.
    NumberArray,
    /// Character array.
    CharacterArray,
    /// Machine code or other address-based bytes.
    Code,
}

/// Header fields without lossy text decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// Header's type byte interpreted by the standard ROM.
    pub kind: HeaderType,
    /// Space-padded binary name, not necessarily UTF-8.
    pub name: [u8; 10],
    /// Payload size declared by the header.
    pub data_length: u16,
    /// Autostart line, array parameter or code address.
    pub param1: u16,
    /// Variables offset or second type-specific parameter.
    pub param2: u16,
}

/// Parse complete TAP input, rejecting structural errors and resource overflows.
///
/// Every block contains at least a flag and checksum. Invalid XOR checksums are
/// retained for inspection and faithful ROM playback. No lenient partial result
/// is returned when trailing input is malformed.
pub fn read(data: &[u8]) -> Result<Tape, FormatError> {
    if data.len() > MAX_TAP_SIZE {
        return Err(FormatError::Unsupported {
            what: "TAP exceeds 16 MiB",
        });
    }
    let mut reader = Reader::new(data);
    let mut blocks = Vec::new();
    while reader.remaining() != 0 {
        if blocks.len() == MAX_TAP_BLOCKS {
            return Err(FormatError::Unsupported {
                what: "TAP exceeds 4096 blocks",
            });
        }
        let length = usize::from(reader.u16("TAP block length")?);
        if length < 2 {
            return Err(FormatError::Invalid {
                what: "TAP block needs flag and checksum",
            });
        }
        let raw = reader.bytes(length, "TAP block")?.to_vec();
        blocks.push(Block { raw });
    }
    Ok(Tape { blocks })
}
