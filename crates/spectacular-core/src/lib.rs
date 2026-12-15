//! Spectacular emulation core.
//!
//! Rules (see AGENTS.md): no I/O, no threads, no clocks, deterministic, no unsafe.
//! Everything the CPU touches goes through [`bus::Bus`].

pub mod bus;
pub mod z80;

/// T-states per frame on the 48K Spectrum (224 x 312).
pub const TSTATES_PER_FRAME_48K: u32 = 69_888;
