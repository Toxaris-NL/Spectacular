# fmt-sna Specification

## Purpose
Read and write 48K SNA snapshots (128K read later).

## Requirements

### Requirement: Read
The reader SHALL parse the 27-byte header and 49,152 RAM bytes, restore registers, IM, IFF, border, and PC from the stack.

#### Scenario: PC from stack
- **WHEN** an SNA with SP=0xFF00 and word 0x1234 at 0xFF00 is loaded
- **THEN** PC=0x1234 and SP=0xFF02

### Requirement: Write
The writer SHALL produce a 49,179-byte file such that reading it back restores an identical machine state.

#### Scenario: Round trip
- **WHEN** state is saved to SNA and loaded
- **THEN** CPU registers and RAM equal the original (except documented PC-on-stack effects)

### Requirement: Validation
Files with wrong sizes SHALL return an error.

#### Scenario: Short file
- **WHEN** an SNA of 1000 bytes is loaded
- **THEN** a `Truncated` error is returned
