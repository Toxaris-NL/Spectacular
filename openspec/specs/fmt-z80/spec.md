# fmt-z80 Specification

## Purpose
Read Z80 v1/v2/v3 snapshots and write v3, with RLE compression.

## Requirements

### Requirement: Read all versions
The reader SHALL parse v1 (30-byte header, optionally compressed), v2 and v3 headers, and memory blocks with page mapping for 48K.

#### Scenario: Compressed v1
- **WHEN** a v1 file with the compressed flag is loaded
- **THEN** it is decompressed up to the `00 ED ED 00` end marker and RAM equals the original

### Requirement: Compression
The codec SHALL implement the `ED ED nn bb` RLE with the rule that the byte after a single `ED` is never the start of a run.

#### Scenario: Round trip
- **WHEN** random 16K blocks, including ED-heavy data, are compressed and decompressed
- **THEN** the output equals the input

### Requirement: Write v3
The writer SHALL emit v3 with correct page blocks, honouring 0xFFFF length for uncompressed pages.

#### Scenario: Reload
- **WHEN** a written v3 file is loaded again
- **THEN** machine state is identical

### Requirement: Robustness
Bad lengths, unknown hardware modes or page numbers SHALL return errors, never panic.

#### Scenario: Unknown page
- **WHEN** a block references page 99
- **THEN** an `Invalid` error is returned
