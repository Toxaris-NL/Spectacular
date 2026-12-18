# fmt-z80 Specification

## Purpose
Read Z80 v1/v2/v3 snapshots and write v3, with RLE compression.

## Requirements

### Requirement: Read all versions
The reader SHALL parse 48K v1 files with a 30-byte header and optional compression, and v2/v3 files with additional header lengths 23, 54 or 55 as appropriate. For extended files it SHALL map page 8 to 0x4000, page 4 to 0x8000 and page 5 to 0xC000, requiring each RAM page exactly once regardless of block order.

#### Scenario: Compressed v1
- **WHEN** a v1 file with the compressed flag is loaded
- **THEN** it is decompressed up to the `00 ED ED 00` end marker and RAM equals the original

#### Scenario: Uncompressed v1
- **WHEN** a valid v1 file without compression is loaded
- **THEN** exactly 49,152 RAM bytes and all encoded register fields are restored

#### Scenario: Extended page order
- **WHEN** valid v2 or v3 RAM blocks appear in any order
- **THEN** all three pages are restored at their defined addresses

#### Scenario: Header compatibility
- **WHEN** header byte 12 equals 255 or the R high bit differs from byte 11's high bit
- **THEN** the documented byte-12 compatibility rule and separately stored R high bit are used

### Requirement: Compression
The codec SHALL implement `ED ED nn bb` RLE, with the rule that the byte after a single literal `ED` never starts a run. Decoding SHALL be bounded to exactly 49,152 bytes for v1 or 16,384 bytes per extended RAM page; zero-length runs, incomplete sequences and output underflow or overflow SHALL return typed errors.

#### Scenario: Round trip
- **WHEN** random 16K blocks, including ED-heavy data, are compressed and decompressed
- **THEN** the output equals the input

#### Scenario: Output exceeds a page
- **WHEN** a run would expand beyond the expected output size
- **THEN** decoding fails before allocating or writing beyond that size

#### Scenario: Version-specific terminator
- **WHEN** compressed v1 data ends without its terminator or an extended block contains unused compressed payload
- **THEN** the reader rejects the malformed stream rather than silently accepting missing or extra data

### Requirement: Write v3
The writer SHALL emit standard 48K v3 snapshots with correct page blocks, using 0xFFFF lengths for uncompressed pages when compression is not smaller. Reload SHALL exactly preserve encoded registers, all RAM, border and frame T-state phase. Unencoded internal state SHALL be documented as excluded, not stored in private extensions.

#### Scenario: Reload
- **WHEN** a written v3 file is loaded again
- **THEN** every format-representable field and all RAM are identical

#### Scenario: Incompressible page
- **WHEN** compressing a RAM page would not reduce its size
- **THEN** the writer uses the uncompressed page representation

#### Scenario: Program counter zero
- **WHEN** the current PC is 0x0000
- **THEN** the writer places it in the v3 extended header and the reader restores it correctly

#### Scenario: Frame phase
- **WHEN** snapshots from different quarters of a 48K frame are written and read
- **THEN** the v3 T-state fields preserve each phase without an off-by-one or quarter-frame shift

### Requirement: Robustness
Bad lengths, missing or duplicate RAM pages, unknown page numbers, invalid register encodings, unsupported hardware or paged peripherals SHALL return typed errors, never panic. The reader SHALL bound input and decoded data and reject trailing malformed structures rather than partially restoring a machine.

#### Scenario: Unknown page
- **WHEN** a block references page 99
- **THEN** an `Invalid` error is returned

#### Scenario: Duplicate or missing RAM page
- **WHEN** an extended snapshot repeats a required page or omits one
- **THEN** loading fails without silently filling RAM or replacing an earlier page

#### Scenario: Unsupported hardware
- **WHEN** a snapshot requires 128K, SamRam or a paged expansion ROM
- **THEN** loading reports unsupported hardware instead of silently running it as an ordinary 48K machine

#### Scenario: Truncation and arbitrary bytes
- **WHEN** a header, page or run is truncated, or arbitrary malformed bytes are supplied
- **THEN** the reader returns an error without panic or unbounded allocation
