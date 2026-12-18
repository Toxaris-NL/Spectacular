# Spec Delta

## MODIFIED Requirements

### Requirement: 48K layout
The machine SHALL map a 16K ROM at 0x0000-0x3FFF and 48K RAM at 0x4000-0xFFFF.

#### Scenario: ROM write protection
- **WHEN** the CPU writes to 0x1000
- **THEN** the ROM content is unchanged

#### Scenario: RAM boundary access
- **WHEN** the CPU writes and reads values at 0x4000 and 0xFFFF
- **THEN** both addresses retain their respective values

### Requirement: ROM loading
The machine SHALL load a ROM image of exactly 16,384 bytes from the configured path, allow `--rom` to override that path, and reject other sizes with an error.

#### Scenario: Wrong size
- **WHEN** the configured ROM file is 8,192 bytes
- **THEN** machine creation fails with a ROM-size error naming the file

#### Scenario: Command-line ROM override
- **WHEN** `spectacular run --rom <file>` is used with a different ROM path in configuration
- **THEN** the machine loads the 16 KiB image from `<file>`
