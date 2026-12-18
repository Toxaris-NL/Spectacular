//! The 48K Spectrum ROM and RAM map.

use std::{error::Error, fmt};

/// Size of the 48K Spectrum ROM in bytes.
pub const ROM_SIZE: usize = 0x4000;

/// First address backed by writable RAM.
pub const RAM_START: u16 = 0x4000;

/// Size of the 48K Spectrum RAM in bytes.
pub const RAM_SIZE: usize = 0xC000;

/// An error editing protected machine memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemoryError {
    /// The debugger attempted to write to the read-only ROM address range.
    WriteToRom { address: u16 },
}

impl fmt::Display for MemoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WriteToRom { address } => {
                write!(formatter, "cannot write to ROM at 0x{address:04X}")
            }
        }
    }
}

impl Error for MemoryError {}

/// Memory for a 48K Spectrum: a read-only 16 KiB ROM and 48 KiB RAM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Memory {
    rom: Box<[u8; ROM_SIZE]>,
    ram: Box<[u8; RAM_SIZE]>,
}

impl Memory {
    pub(crate) fn snapshot_ram(&self) -> Box<[u8; RAM_SIZE]> {
        self.ram.clone()
    }

    pub(crate) fn replace_ram(&mut self, ram: Box<[u8; RAM_SIZE]>) {
        self.ram = ram;
    }

    /// Creates memory from a validated 16 KiB ROM image with zeroed RAM.
    pub fn new(rom: [u8; ROM_SIZE]) -> Self {
        Self {
            rom: Box::new(rom),
            ram: Box::new([0; RAM_SIZE]),
        }
    }

    /// Reads a byte from the ROM/RAM address space.
    pub fn read(&self, address: u16) -> u8 {
        if usize::from(address) < ROM_SIZE {
            self.rom[usize::from(address)]
        } else {
            self.ram[usize::from(address) - ROM_SIZE]
        }
    }

    /// Writes a byte to RAM. Writes to the ROM address range are ignored.
    pub fn write(&mut self, address: u16, value: u8) {
        if address >= RAM_START {
            self.ram[usize::from(address) - ROM_SIZE] = value;
        }
    }

    /// Writes a byte through debugger access, rejecting protected ROM addresses.
    pub fn poke(&mut self, address: u16, value: u8) -> Result<(), MemoryError> {
        if address < RAM_START {
            return Err(MemoryError::WriteToRom { address });
        }
        self.write(address, value);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rom_is_loaded_and_cpu_writes_are_ignored() {
        let mut rom = [0; ROM_SIZE];
        rom[0x1000] = 0xA5;
        let mut memory = Memory::new(rom);

        assert_eq!(memory.read(0x1000), 0xA5);
        memory.write(0x1000, 0x5A);
        assert_eq!(memory.read(0x1000), 0xA5);
    }

    #[test]
    fn ram_is_writable_at_both_boundaries() {
        let mut memory = Memory::new([0; ROM_SIZE]);

        memory.write(0x4000, 0x12);
        memory.write(0xFFFF, 0x34);

        assert_eq!(memory.read(0x4000), 0x12);
        assert_eq!(memory.read(0xFFFF), 0x34);
    }
}
