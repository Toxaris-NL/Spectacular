# fmt-sna Specification

## Purpose
Read and write 48K SNA snapshots (128K read later).

## Requirements

### Requirement: Read
The reader SHALL parse the 27-byte header and 49,152 RAM bytes, restore stored registers, IM, border and IFF2, set IFF1 equal to IFF2, and recover PC from the RAM stack without executing an instruction. Restored SP SHALL advance by two modulo 65,536.

#### Scenario: PC from stack
- **WHEN** an SNA with SP=0xFF00 and word 0x1234 at 0xFF00 is loaded
- **THEN** PC=0x1234 and SP=0xFF02

#### Scenario: Stack wraps after the final RAM word
- **WHEN** the saved stack pointer is 0xFFFE
- **THEN** PC is read from 0xFFFE and 0xFFFF and restored SP is 0x0000

### Requirement: Write
The writer SHALL produce a 49,179-byte 48K file without modifying the source machine. Reload SHALL preserve all SNA-representable state, except for the two RAM bytes used to store PC and IFF1 being restored from IFF2. The format SHALL NOT claim to preserve unencoded internal machine state.

#### Scenario: Round trip
- **WHEN** state is saved to SNA and loaded
- **THEN** stored CPU registers, border and RAM equal the original except the documented PC-on-stack effects and IFF normalization

#### Scenario: Saving does not push onto the live stack
- **WHEN** a running or paused machine is saved
- **THEN** the PC push is applied only to the exported image and the source registers, RAM and emulated time are unchanged by capture

#### Scenario: No writable stack space
- **WHEN** either byte of the PC push would target ROM
- **THEN** saving returns a typed error instead of changing SP or losing PC

### Requirement: Validation
The reader SHALL reject truncated files, unsupported non-48K sizes, invalid interrupt modes or border values, and stack locations whose PC bytes are not both in RAM. Invalid input SHALL return a typed error without partial machine restoration.

#### Scenario: Short file
- **WHEN** an SNA of 1000 bytes is loaded
- **THEN** a `Truncated` error is returned

#### Scenario: Invalid stack location
- **WHEN** saved SP is 0xFFFF or points into ROM
- **THEN** loading returns an `Invalid` error without reading outside the RAM image

#### Scenario: Extended snapshot
- **WHEN** a 128K SNA is supplied
- **THEN** loading reports unsupported snapshot hardware rather than interpreting it as 48K
