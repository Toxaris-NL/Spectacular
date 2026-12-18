# tape-deck Specification

## Purpose
Tape playback and recording state machine feeding the EAR bit, with three load modes and on-screen loading.

## Requirements

### Requirement: Pulse playback
The deck SHALL produce deterministic EAR input from elapsed machine T-states. Standard TAP playback SHALL use pilot pulses of 2168 T-states, 8063 pulses for flags below 128 or 3223 otherwise, sync pulses of 667 and 735, and MSB-first data with two 855-T-state pulses per zero or two 1710-T-state pulses per one. Each block SHALL end with a 3,500,000-T-state pause, retaining the final edge's level for the first 3,500 T-states before switching low.

#### Scenario: Standard block
- **WHEN** a TAP data block plays
- **THEN** it consists of pilot, sync, data bits (zero 2x855, one 2x1710 T-states) and a pause, using standard ROM timings

#### Scenario: Complete signal
- **WHEN** a standard block plays from its beginning
- **THEN** its flag, payload and stored checksum are all transmitted, and its first EAR transition occurs after one complete pilot pulse

#### Scenario: Boundary independence
- **WHEN** the same elapsed T-states are supplied in one batch or arbitrary smaller increments
- **THEN** the deck has identical EAR level, phase and position, including at exact pulse and block boundaries

#### Scenario: Preserve the final checksum edge
- **WHEN** the final checksum pulse completes
- **THEN** its edge remains observable for 3,500 T-states before EAR becomes low for the remaining 3,496,500 T-states of the pause

### Requirement: Load modes
The deck SHALL support `realtime`, `accelerated` (default), and `instant`. Realtime SHALL use normal host pacing. Accelerated SHALL execute the same pulses and CPU instructions without host frame waits while playing, keep publishing rendered frames, and return to normal pacing when playback stops. Instant SHALL assist only a recognized ROM loader and otherwise use realtime pulses.

#### Scenario: Accelerated
- **WHEN** the deck is playing in accelerated mode
- **THEN** the session runs uncapped until the deck stops, and the border stripes and screen still render

#### Scenario: Instant
- **WHEN** the recognized ROM LD-BYTES entry is reached in instant mode with playback active and a suitable matching block available
- **THEN** loading or verification completes with the documented RAM/VERIFY result, IX/DE and success carry, followed by safe ROM cleanup and return to the caller

#### Scenario: Instant fallback
- **WHEN** the loader is not the recognized ROM loader
- **THEN** loading continues in realtime

#### Scenario: Other unsafe fast paths
- **WHEN** a block has begun data playback, has the wrong flag, length or checksum, VERIFY would fail, or the transfer would write ROM or wrap memory
- **THEN** instant assistance leaves the transfer to the pulse-driven ROM loader rather than fabricating success or consuming the block out of band

#### Scenario: Play after the loader starts waiting
- **WHEN** Play is pressed in instant mode after the recognized ROM loader has entered its signal-wait loop and the current block is still in its pilot phase
- **THEN** the complete block remains eligible for assistance without requiring a rewind or a second call to the loader

#### Scenario: Instant fidelity boundary
- **WHEN** a block is successfully assisted
- **THEN** only that block is consumed, VERIFY leaves RAM unchanged, and timing and scratch registers are not represented as cycle-exact equivalents of pulse loading

#### Scenario: Mode change
- **WHEN** a different load mode is requested during playback
- **THEN** the request reports that playback must first be stopped and leaves mode and position unchanged

### Requirement: On-screen loading
Realtime and accelerated loading SHALL execute the actual ROM or custom loader against EAR input and render the resulting border writes and progressively changed screen RAM. Acceleration SHALL NOT replace pulse loading with a completed image. Instant loading SHALL be documented as skipping the assisted block's progressive loading effects.

#### Scenario: Loading screen
- **WHEN** a TAP with a SCREEN$ block loads in realtime or accelerated mode
- **THEN** the screen appears progressively during the load

#### Scenario: Loading stripes
- **WHEN** the ROM loader writes alternating border colors during pulse loading
- **THEN** the rendered frames contain those real border transitions rather than a synthetic loading overlay

### Requirement: Tape control
Typed commands SHALL support insertion, play, stop, rewind, block selection, mode selection and tape status. Insertion SHALL replace media atomically, stopped at block zero, without starting the CPU. Stop SHALL preserve position; rewind SHALL stop at block zero. Selecting a valid block SHALL stop at its beginning. End of tape SHALL stop without wrapping. Invalid commands SHALL return typed errors.

#### Scenario: Rewind
- **WHEN** rewind is requested
- **THEN** the position returns to block 0 and the deck stops

#### Scenario: Explicit playback
- **WHEN** a TAP is inserted
- **THEN** it remains stopped until Play, and Play does not implicitly resume a paused machine

#### Scenario: Stop and continue
- **WHEN** playback is stopped and then played without rewinding
- **THEN** pulse phase and remaining duration resume from the saved position without advancing during the stopped interval

#### Scenario: End and empty media
- **WHEN** the final block finishes
- **THEN** the deck stops at end of tape, Play reports that rewind or block selection is needed, and no block is replayed automatically

#### Scenario: Missing media or invalid selection
- **WHEN** Play targets missing or empty media, or block selection is outside the block list
- **THEN** a useful typed error is returned without changing machine or deck state

#### Scenario: Published status
- **WHEN** a client requests tape status during loading
- **THEN** it receives the mode, transport state, block list and current block/phase/progress from one consistent execution boundary

### Requirement: Recording
The deck SHALL capture blocks saved by the ROM SA-BYTES routine into an in-memory TAP and write it on request.

#### Scenario: SAVE
- **WHEN** `SAVE "x"` runs
- **THEN** a header block and a data block are appended and the produced TAP loads back byte-exact

### Requirement: EAR and execution integration
Even-port reads SHALL combine tape EAR on bit 6 with the existing keyboard result, preserving bits 0-5 and 7; odd ports SHALL be unaffected. No tape, stopped playback and completed playback SHALL expose EAR low. Tape time SHALL advance with CPU bus time, not host clocks, and SHALL freeze while execution is paused.

#### Scenario: Keyboard and tape together
- **WHEN** a selected key is pressed and the tape changes EAR
- **THEN** only bit 6 changes with the tape and the selected active-low keyboard bits remain correct

#### Scenario: Idle input
- **WHEN** no keys are pressed and the tape is absent or stopped
- **THEN** a ULA input read returns 0xBF, including the idle level expected by z80doc's input tests

### Requirement: Debuggable tape loading
Loading SHALL remain interruptible by session pause and shutdown commands and preserve debugger breakpoint semantics. Instant assistance SHALL fall back to real CPU execution when single stepping, tracing or bus watchpoints require the real instruction/access sequence. PC breakpoints SHALL be considered before assistance at the loader entry.

#### Scenario: Debugging an instant load
- **WHEN** a client single-steps or traces the recognized loader
- **THEN** it observes real ROM instructions and pulse reads, not invented cycle-exact trace entries for a bulk transfer

#### Scenario: Pause accelerated playback
- **WHEN** pause is requested during accelerated loading
- **THEN** execution and tape time stop at a safe execution boundary without waiting for the tape or block to finish

### Requirement: Tape state and portable snapshots
Capturing or saving a portable snapshot SHALL NOT alter inserted media or transport. Restoring a portable snapshot SHALL preserve inserted media and selected load mode but stop and rewind the deck because SNA/Z80 files do not contain tape position. Failed snapshot restoration SHALL leave the deck unchanged.

#### Scenario: Restore while loading
- **WHEN** a valid portable snapshot is restored during tape playback
- **THEN** the loaded machine is paused, the tape is stopped at block zero and no stale playback or accelerated pacing resumes automatically
