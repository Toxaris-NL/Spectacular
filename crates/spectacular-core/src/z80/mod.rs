//! Z80 CPU state, execution, decoding, and disassembly.

mod cpu;
mod decode;
mod disasm;

pub use cpu::Cpu;
pub use disasm::{disassemble, DisassembledInstruction};

/// Flag bit masks in register F.
pub mod flag {
    pub const C: u8 = 0x01;
    pub const N: u8 = 0x02;
    pub const PV: u8 = 0x04;
    /// Undocumented bit 3 (X).
    pub const X: u8 = 0x08;
    pub const H: u8 = 0x10;
    /// Undocumented bit 5 (Y).
    pub const Y: u8 = 0x20;
    pub const Z: u8 = 0x40;
    pub const S: u8 = 0x80;
}

/// External interrupt lines sampled by [`Cpu::step_with_interrupts`](crate::z80::Cpu::step_with_interrupts).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InterruptLines {
    /// `Some(byte)` asserts INT and provides the data-bus byte for IM 0/2.
    pub int_data: Option<u8>,
    /// NMI input level; a rising edge requests one non-maskable interrupt.
    pub nmi: bool,
}

/// Complete architectural register state, including the hidden registers that matter for accuracy.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Regs {
    pub af: u16,
    pub bc: u16,
    pub de: u16,
    pub hl: u16,
    pub af_: u16,
    pub bc_: u16,
    pub de_: u16,
    pub hl_: u16,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    /// NMOS interrupt-related P/V flag latch set by `LD A,I` and `LD A,R`.
    pub p: bool,
    /// Hidden WZ/MEMPTR register.
    pub wz: u16,
    pub iff1: bool,
    pub iff2: bool,
    /// Interrupt mode 0..=2.
    pub im: u8,
    pub halted: bool,
    /// Set when the previous instruction modified F (needed for SCF/CCF X/Y behaviour).
    pub q: u8,
    /// True right after EI so that no interrupt is accepted before the next instruction.
    pub ei_pending: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_are_distinct_bits() {
        use flag::*;
        let all = [C, N, PV, X, H, Y, Z, S];
        assert_eq!(all.iter().fold(0u8, |a, f| a | f), 0xFF);
    }

    #[test]
    fn regs_default_is_zero() {
        assert_eq!(Regs::default().pc, 0);
    }
}
