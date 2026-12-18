# fmt-tap Specification

## Purpose
Read and write the TAP tape format.

## Requirements

### Requirement: Parse
The parser SHALL read little-endian length-prefixed TAP blocks, preserve their flag, payload and stored checksum, and expose checksum validity. Recognized 19-byte header blocks SHALL expose type, raw 10-byte name, data length and both parameters. Structurally valid blocks with unknown flags or header types SHALL remain available as raw blocks.

#### Scenario: Header decode
- **WHEN** a 19-byte header block with type 3 is parsed
- **THEN** it reports Code, the name, data length, start address

#### Scenario: Standard header types
- **WHEN** well-formed Program, Number array, Character array and Code headers are parsed
- **THEN** each type and its raw name, length and parameters are available without interpreting binary names as UTF-8

#### Scenario: Checksum mismatch
- **WHEN** a complete block's flag, payload and checksum do not XOR to zero
- **THEN** parsing retains its exact bytes and reports an invalid checksum rather than repairing or discarding the block

#### Scenario: Nonstandard data
- **WHEN** a complete block uses an unknown flag or an unrecognized header type
- **THEN** parsing preserves it for pulse playback without inventing header metadata

### Requirement: Robustness
Truncated or structurally malformed TAP input SHALL return a typed error, never panic or expose a partially parsed tape as success. Blocks SHALL contain at least a flag and checksum. Input SHALL be limited to 16 MiB and 4,096 blocks; exceeding either limit SHALL return an explicit unsupported-size error. Allocation SHALL be bounded by validated input and these limits.

#### Scenario: Truncated block
- **WHEN** the declared block length exceeds the remaining bytes
- **THEN** a `Truncated` error is returned

#### Scenario: Incomplete length or undersized block
- **WHEN** input ends after one length byte or declares a block of zero or one byte
- **THEN** parsing returns a typed truncated or invalid error without unchecked indexing

#### Scenario: Empty tape
- **WHEN** an empty byte sequence is parsed
- **THEN** it produces an empty tape with no playable blocks

#### Scenario: Resource limits
- **WHEN** slice input or a host file exceeds 16 MiB, or parsing would add a 4,097th block
- **THEN** the operation fails explicitly without allocating from an unchecked declared length

#### Scenario: Trailing partial data
- **WHEN** valid blocks are followed by an incomplete block
- **THEN** parsing fails for the complete input and an already inserted tape is not replaced

### Requirement: Write
The writer SHALL emit blocks with correct length and XOR checksum.

#### Scenario: Round trip
- **WHEN** a TAP is parsed and written
- **THEN** the output equals the input bytes
