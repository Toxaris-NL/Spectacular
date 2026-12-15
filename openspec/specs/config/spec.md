# config Specification

## Purpose
User configuration in TOML (`spectacular.toml`) with command-line overrides.

## Requirements

### Requirement: Config file
The system SHALL read `spectacular.toml` (current directory, then platform config dir) with defaults for everything.

#### Scenario: No file
- **WHEN** no config file exists
- **THEN** defaults are used and ROM discovery falls back to `roms/` with a clear error if no ROM is found

### Requirement: ROM and traps
ROM paths and per-ROM trap addresses SHALL be configurable; known ROMs SHALL get matching defaults by length and checksum.

#### Scenario: Unknown ROM
- **WHEN** an unrecognised ROM is configured
- **THEN** traps are disabled and tape loading uses realtime

### Requirement: Key mappings
Host key mapping (positional or symbolic, overrides) and joystick bindings SHALL be configurable.

#### Scenario: Override
- **WHEN** a mapping overrides host `F1` to Spectrum `1`
- **THEN** pressing F1 presses key 1

### Requirement: Overrides and validation
CLI options SHALL override the file; unknown or invalid keys SHALL produce clear errors naming the key and line.

#### Scenario: Bad value
- **WHEN** `load_mode = "fastest"` is set
- **THEN** startup fails listing the allowed values
