# fmt-tap Specification

## Purpose
Read and write the TAP tape format.

## Requirements

### Requirement: Parse
The parser SHALL read `[len u16][data]` blocks, expose flag, payload and checksum validity, and decode header blocks (type, 10-char name, length, params).

#### Scenario: Header decode
- **WHEN** a 19-byte header block with type 3 is parsed
- **THEN** it reports Code, the name, data length, start address

### Requirement: Robustness
Truncated or malformed input SHALL return an error (or a flagged partial result in lenient mode), never panic.

#### Scenario: Truncated block
- **WHEN** the declared block length exceeds the remaining bytes
- **THEN** a `Truncated` error is returned

### Requirement: Write
The writer SHALL emit blocks with correct length and XOR checksum.

#### Scenario: Round trip
- **WHEN** a TAP is parsed and written
- **THEN** the output equals the input bytes
