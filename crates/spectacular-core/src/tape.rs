//! Deterministic standard-speed TAP playback, driven only by machine T-states.

use spectacular_formats::tap::{Block, Tape};
use std::{error::Error, fmt};

/// Tape loading policy; acceleration changes host pacing, not pulse timing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoadMode {
    /// Standard pulses and normal host frame pacing.
    Realtime,
    /// Standard pulses without host frame waits while playing.
    #[default]
    Accelerated,
    /// Guarded ROM assistance, otherwise realtime pulses.
    ///
    /// Guarantees safe successful LOAD/VERIFY results, IX/DE and carry, not scratch
    /// registers or exact timing. Real setup/cleanup run; single stepping disables it.
    Instant,
}

/// Transport state independently of whether CPU execution is paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// No tape has been inserted.
    NoTape,
    /// An inserted tape contains no blocks.
    Empty,
    /// A valid block is selected but not playing.
    Stopped,
    /// Pulse time advances with CPU bus time.
    Playing,
    /// The final pause completed; rewind or selection is needed.
    EndOfTape,
}

/// Current portion of a standard TAP block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Flag-dependent pilot tone.
    Pilot,
    /// First sync pulse.
    Sync1,
    /// Second sync pulse.
    Sync2,
    /// Flag, payload and checksum, most-significant bit first.
    Data,
    /// One millisecond retaining the final data edge.
    Settling,
    /// Remaining 999 milliseconds of low EAR.
    Pause,
    /// No block is selected.
    End,
}

/// Cheap, coherent playback position, without copying tape bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TapeStatus {
    /// Selected load policy.
    pub mode: LoadMode,
    /// Current transport condition.
    pub transport: Transport,
    /// Zero-based selected block, or block count at end of tape.
    pub block_index: usize,
    /// Number of inserted blocks.
    pub block_count: usize,
    /// Current signal phase.
    pub phase: Phase,
    /// Raw byte position, including flag and checksum.
    pub byte_index: usize,
    /// Emulated playback time within the selected block, including its pause.
    pub elapsed_tstates: u64,
    /// Full duration of the selected block, including its pause.
    pub total_tstates: u64,
}

/// Invalid transport operation; requests leave deck state unchanged on error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapeError {
    /// Insert media before playing or selecting.
    NoTape,
    /// Inserted media has no playable blocks.
    Empty,
    /// Rewind or select a block before replaying.
    EndOfTape,
    /// A zero-based selection is outside the block list.
    InvalidBlock(usize),
    /// Mode changes require stopped playback.
    Playing,
}

impl fmt::Display for TapeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTape => formatter.write_str("no tape inserted"),
            Self::Empty => formatter.write_str("tape has no blocks"),
            Self::EndOfTape => formatter.write_str("end of tape; rewind or select a block"),
            Self::InvalidBlock(index) => write!(formatter, "tape block {index} is out of range"),
            Self::Playing => formatter.write_str("stop tape playback before changing mode"),
        }
    }
}

impl Error for TapeError {}

/// Owned tape and streaming pulse cursor; no expanded pulse array or host clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deck {
    tape: Option<Tape>,
    mode: LoadMode,
    playing: bool,
    block: usize,
    phase: Phase,
    pilot_left: u32,
    byte: usize,
    bit: u8,
    second_half: bool,
    remaining: u32,
    level: bool,
    elapsed: u64,
    total: u64,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            tape: None,
            mode: LoadMode::default(),
            playing: false,
            block: 0,
            phase: Phase::End,
            pilot_left: 0,
            byte: 0,
            bit: 7,
            second_half: false,
            remaining: 0,
            level: false,
            elapsed: 0,
            total: 0,
        }
    }
}

impl Deck {
    /// Replace validated media, stopped at block zero; retain the selected mode.
    pub fn insert(&mut self, tape: Tape) {
        self.tape = Some(tape);
        self.rewind();
    }

    /// Inserted blocks, or an empty slice without media.
    pub fn blocks(&self) -> &[Block] {
        self.tape.as_ref().map_or(&[], Tape::blocks)
    }

    pub(crate) fn instant_block(&self) -> Option<&Block> {
        (self.mode == LoadMode::Instant && self.playing && self.phase == Phase::Pilot)
            .then(|| &self.blocks()[self.block])
    }

    pub(crate) fn finish_block(&mut self) {
        self.block += 1;
        self.begin_block();
    }

    /// Begin or continue playback without changing CPU run state.
    pub fn play(&mut self) -> Result<(), TapeError> {
        if self.tape.is_none() {
            return Err(TapeError::NoTape);
        }
        if self.blocks().is_empty() {
            return Err(TapeError::Empty);
        }
        if self.block == self.blocks().len() {
            return Err(TapeError::EndOfTape);
        }
        self.playing = true;
        Ok(())
    }

    /// Stop without consuming the remaining pulse; EAR is low while stopped.
    pub fn stop(&mut self) {
        self.playing = false;
    }

    /// Stop and select the first pilot, retaining media and load policy.
    pub fn rewind(&mut self) {
        self.playing = false;
        self.block = 0;
        self.begin_block();
    }

    /// Stop at the beginning of a valid zero-based block.
    pub fn select_block(&mut self, index: usize) -> Result<(), TapeError> {
        if self.tape.is_none() {
            return Err(TapeError::NoTape);
        }
        if index >= self.blocks().len() {
            return Err(TapeError::InvalidBlock(index));
        }
        self.playing = false;
        self.block = index;
        self.begin_block();
        Ok(())
    }

    /// Select loading policy while stopped.
    pub fn set_mode(&mut self, mode: LoadMode) -> Result<(), TapeError> {
        if self.playing && mode != self.mode {
            return Err(TapeError::Playing);
        }
        self.mode = mode;
        Ok(())
    }

    /// Current external EAR input; no tape and stopped playback read low.
    pub fn ear(&self) -> bool {
        self.playing && self.level
    }

    /// Coherent transport and progress without advancing time.
    pub fn status(&self) -> TapeStatus {
        let transport = if self.tape.is_none() {
            Transport::NoTape
        } else if self.blocks().is_empty() {
            Transport::Empty
        } else if self.block == self.blocks().len() {
            Transport::EndOfTape
        } else if self.playing {
            Transport::Playing
        } else {
            Transport::Stopped
        };
        TapeStatus {
            mode: self.mode,
            transport,
            block_index: self.block,
            block_count: self.blocks().len(),
            phase: self.phase,
            byte_index: self.byte,
            elapsed_tstates: self.elapsed,
            total_tstates: self.total,
        }
    }

    /// Consume emulated T-states, including every crossed phase boundary.
    pub fn advance(&mut self, mut tstates: u64) {
        while self.playing && tstates > 0 {
            let consumed = tstates.min(u64::from(self.remaining));
            self.remaining -= consumed as u32;
            self.elapsed += consumed;
            tstates -= consumed;
            if self.remaining == 0 {
                self.next_pulse();
            }
        }
    }

    fn begin_block(&mut self) {
        self.byte = 0;
        self.bit = 7;
        self.second_half = false;
        self.level = false;
        self.elapsed = 0;
        if let Some(block) = self.blocks().get(self.block) {
            let pilot = if block.flag() < 128 { 8063 } else { 3223 };
            self.total = u64::from(pilot * 2168 + 667 + 735 + 3_500_000u32)
                + block
                    .raw()
                    .iter()
                    .map(|byte| {
                        u64::from(byte.count_ones() * 3420 + (8 - byte.count_ones()) * 1710)
                    })
                    .sum::<u64>();
            self.pilot_left = pilot;
            self.remaining = 2168;
            self.phase = Phase::Pilot;
        } else {
            self.playing = false;
            self.remaining = 0;
            self.total = 0;
            self.phase = Phase::End;
        }
    }

    fn data_pulse_length(&self) -> u32 {
        if self.blocks()[self.block].raw()[self.byte] & (1 << self.bit) == 0 {
            855
        } else {
            1710
        }
    }

    fn next_pulse(&mut self) {
        self.level = !self.level;
        match self.phase {
            Phase::Pilot => {
                self.pilot_left -= 1;
                if self.pilot_left == 0 {
                    self.phase = Phase::Sync1;
                    self.remaining = 667;
                } else {
                    self.remaining = 2168;
                }
            }
            Phase::Sync1 => {
                self.phase = Phase::Sync2;
                self.remaining = 735;
            }
            Phase::Sync2 => {
                self.phase = Phase::Data;
                self.remaining = self.data_pulse_length();
            }
            Phase::Data => {
                if !self.second_half {
                    self.second_half = true;
                } else {
                    self.second_half = false;
                    if self.bit == 0 {
                        self.bit = 7;
                        self.byte += 1;
                    } else {
                        self.bit -= 1;
                    }
                }
                if self.byte == self.blocks()[self.block].raw().len() {
                    self.phase = Phase::Settling;
                    self.remaining = 3500;
                } else {
                    self.remaining = self.data_pulse_length();
                }
            }
            Phase::Settling => {
                self.phase = Phase::Pause;
                self.level = false;
                self.remaining = 3_496_500;
            }
            Phase::Pause => {
                self.finish_block();
            }
            Phase::End => self.playing = false,
        }
    }
}
