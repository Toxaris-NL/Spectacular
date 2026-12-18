//! Spectacular emulation core.
//!
//! Rules (see AGENTS.md): no I/O, no threads, no clocks, deterministic, no unsafe.
//! Everything the CPU touches goes through [`bus::Bus`].

pub mod bus;
pub mod condition;
pub mod debugger;
pub mod input_queue;
pub mod keyboard;
pub mod machine;
pub mod memory;
pub mod tape;
pub mod ula;
pub mod z80;

/// Portable snapshot values and standard SNA/Z80 codecs.
pub use spectacular_formats as formats;

/// T-states per frame on the 48K Spectrum (224 x 312).
pub const TSTATES_PER_FRAME_48K: u32 = 69_888;
