# memory-map Specification

## Purpose
48K memory layout with a read-only ROM and RAM above it; debugger access that bypasses bus semantics.

## Requirements

### Requirement: 48K layout
The machine SHALL map a 16K ROM at 0x0000-0x3FFF and 48K RAM at 0x4000-0xFFFF.

#### Scenario: ROM write protection
- **WHEN** the CPU writes to 0x1000
- **THEN** the ROM content is unchanged

### Requirement: ROM loading
The machine SHALL load a ROM image of exactly 16,384 bytes from the configured path, allow `--rom` to override that path, and reject other sizes with an error.

#### Scenario: Wrong size
- **WHEN** the ROM file is 8,192 bytes
- **THEN** machine creation fails with a ROM-size error naming the file

#### Scenario: Command-line ROM override
- **WHEN** `spectacular run --rom <file>` is used with a different ROM path in configuration
- **THEN** the machine loads the 16 KiB image from `<file>`

### Requirement: Debug poke into ROM
The debugger `poke` SHALL be able to modify ROM only when explicitly enabled by `rom_writable`.

#### Scenario: Default
- **WHEN** `poke` targets 0x0000 with `rom_writable` false
- **THEN** the ROM is unchanged and the call reports that the address is read-only

### Requirement: Banking-ready
The memory module SHALL be structured so 128K paging can be added without changing the CPU.

#### Scenario: Page table
- **WHEN** a 128K model is added
- **THEN** only the memory/page mapping code changes
