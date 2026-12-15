# fmt-tzx Specification

## Purpose
Read TZX tapes (v1.20) and expose them to the tape deck as pulse sequences.

## Requirements

### Requirement: Header and block parsing
The parser SHALL validate the `ZXTape!` + 0x1A header and parse every block defined in docs/reference/formats.md, skipping unplayable blocks by their length.

#### Scenario: Unknown block
- **WHEN** an unrecognised block ID is encountered
- **THEN** it is skipped using the specified length rule and parsing continues (or stops with a clear error)

### Requirement: Playback blocks
The pulse engine SHALL support blocks 0x10-0x15, 0x20 (pause and stop), groups, loops, call/return, stop-if-48K, and set-signal-level.

#### Scenario: Turbo loader
- **WHEN** a turbo-speed block plays with custom pulse lengths
- **THEN** the pulse lengths match the block fields in T-states

#### Scenario: Loop
- **WHEN** a loop of 3 repeats surrounds a pure tone block
- **THEN** the tone plays three times

### Requirement: Robustness
Parsing SHALL be defensive: never panic, never allocate based on an unchecked length field.

#### Scenario: Garbage
- **WHEN** random bytes are parsed
- **THEN** a typed error is returned
