//! File formats. Pure functions from bytes to structs and back. Defensive: never panic on bad input.
//! Standard snapshots contain portable state, not the emulator's internal execution state.

pub mod sna;
pub mod snapshot;
pub mod tap;
pub mod z80;

use std::fmt;

/// Error for all format parsing and writing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// Input ended before a complete structure was read.
    Truncated { what: &'static str },
    /// A field has a value the format does not allow.
    Invalid { what: &'static str },
    /// Valid but not supported (yet).
    Unsupported { what: &'static str },
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { what } => write!(f, "truncated data: {what}"),
            Self::Invalid { what } => write!(f, "invalid data: {what}"),
            Self::Unsupported { what } => write!(f, "unsupported: {what}"),
        }
    }
}

impl std::error::Error for FormatError {}

/// Bounds-checked little-endian reader used by all parsers.
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    pub fn pos(&self) -> usize {
        self.pos
    }
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }
    pub fn bytes(&mut self, n: usize, what: &'static str) -> Result<&'a [u8], FormatError> {
        if self.remaining() < n {
            return Err(FormatError::Truncated { what });
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    pub fn u8(&mut self, what: &'static str) -> Result<u8, FormatError> {
        Ok(self.bytes(1, what)?[0])
    }
    pub fn u16(&mut self, what: &'static str) -> Result<u16, FormatError> {
        let b = self.bytes(2, what)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    pub fn u24(&mut self, what: &'static str) -> Result<u32, FormatError> {
        let b = self.bytes(3, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], 0]))
    }
    pub fn u32(&mut self, what: &'static str) -> Result<u32, FormatError> {
        let b = self.bytes(4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_reads_and_bounds_checks() {
        let mut r = Reader::new(&[0x34, 0x12, 0xFF]);
        assert_eq!(r.u16("w").unwrap(), 0x1234);
        assert_eq!(r.u8("b").unwrap(), 0xFF);
        assert_eq!(r.u8("b"), Err(FormatError::Truncated { what: "b" }));
    }
}
