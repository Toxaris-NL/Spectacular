# tape-deck Specification

## Purpose
Tape playback and recording state machine feeding the EAR bit, with three load modes and on-screen loading.

## Requirements

### Requirement: Pulse playback
The deck SHALL produce the EAR level as a function of the T-state from the loaded tape's pulses, readable on port 0xFE bit 6.

#### Scenario: Standard block
- **WHEN** a TAP data block plays
- **THEN** it consists of pilot, sync, data bits (zero 2x855, one 2x1710 T-states) and a pause, using standard ROM timings

### Requirement: Load modes
The deck SHALL support `realtime`, `accelerated` (default), and `instant`.

#### Scenario: Accelerated
- **WHEN** the deck is playing in accelerated mode
- **THEN** the session runs uncapped until the deck stops, and the border stripes and screen still render

#### Scenario: Instant
- **WHEN** the ROM LD-BYTES entry is reached with a matching block available
- **THEN** the block is copied to memory directly, registers and flags are set as the ROM would, and execution returns to the caller

#### Scenario: Instant fallback
- **WHEN** the loader is not the ROM loader
- **THEN** loading continues in realtime

### Requirement: On-screen loading
Loading SHALL be visible on screen when enabled (default on): border stripes and the screen filling in.

#### Scenario: Loading screen
- **WHEN** a TAP with a SCREEN$ block loads in realtime or accelerated mode
- **THEN** the screen appears progressively during the load

### Requirement: Tape control
The deck SHALL support play, stop, rewind, block position, and block list info.

#### Scenario: Rewind
- **WHEN** rewind is requested
- **THEN** the position returns to block 0 and the deck stops

### Requirement: Recording
The deck SHALL capture blocks saved by the ROM SA-BYTES routine into an in-memory TAP and write it on request.

#### Scenario: SAVE
- **WHEN** `SAVE "x"` runs
- **THEN** a header block and a data block are appended and the produced TAP loads back byte-exact
