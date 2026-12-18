//! The bus: the only way the CPU touches memory, I/O and time.
//!
//! Implementations account for T-states (and later contention and the floating bus).
//! Debugger access never goes through this trait; it uses `peek`/`poke` on the machine.

pub trait Bus {
    /// Memory read (M1 opcode fetches also use this; see `m1_fetch` when added).
    fn read(&mut self, addr: u16) -> u8;
    fn write(&mut self, addr: u16, value: u8);
    fn port_in(&mut self, port: u16) -> u8;
    fn port_out(&mut self, port: u16, value: u8);
    /// Internal cycles that do not touch the bus.
    fn tick(&mut self, tstates: u32);
    /// Contention hook: called before an access to `addr` that takes `tstates` cycles.
    /// No-op until contention is implemented (milestone 14), but the CPU must call it.
    fn contend(&mut self, _addr: u16, _tstates: u32) {}
}

/// A flat 64K bus with no timing. Useful for unit tests and the CP/M harness for zexall.
pub struct FlatBus {
    pub mem: Box<[u8; 65536]>,
    pub tstates: u64,
}

impl Default for FlatBus {
    fn default() -> Self {
        Self {
            mem: Box::new([0; 65536]),
            tstates: 0,
        }
    }
}

impl Bus for FlatBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.mem[addr as usize]
    }
    fn write(&mut self, addr: u16, value: u8) {
        self.mem[addr as usize] = value;
    }
    fn port_in(&mut self, _port: u16) -> u8 {
        0xFF
    }
    fn port_out(&mut self, _port: u16, _value: u8) {}
    fn tick(&mut self, tstates: u32) {
        self.tstates += u64::from(tstates);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_bus_roundtrip() {
        let mut b = FlatBus::default();
        b.write(0x1234, 0xAB);
        assert_eq!(b.read(0x1234), 0xAB);
        b.tick(4);
        assert_eq!(b.tstates, 4);
    }
}
