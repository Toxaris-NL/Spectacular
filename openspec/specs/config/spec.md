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
Host keyboard mappings and joystick bindings SHALL be configurable in `spectacular.toml`. Host mapping SHALL support positional and symbolic modes and explicit overrides that map a host key to one or more Spectrum keys.

#### Scenario: Override
- **WHEN** a mapping overrides host `F1` to Spectrum `1`
- **THEN** pressing F1 presses key 1

#### Scenario: Default mapping mode
- **WHEN** no host keyboard mode is configured
- **THEN** symbolic mode is used

#### Scenario: Positional mapping
- **WHEN** positional mode is selected and the host key at the Spectrum Q position is pressed
- **THEN** Spectrum Q is pressed regardless of the host key's printed symbol

#### Scenario: Symbolic punctuation
- **WHEN** symbolic mode is selected and the host quote, comma, period, or semicolon key is pressed
- **THEN** SYMBOL SHIFT is held with P, N, M, or O respectively until the host key is released

#### Scenario: Composite host keys
- **WHEN** Backspace or a cursor arrow key is pressed
- **THEN** its configured Spectrum key chord is held until the host key is released

### Requirement: Overrides and validation
CLI options SHALL override the file; unknown or invalid keys SHALL produce clear errors naming the key and line.

#### Scenario: Bad value
- **WHEN** `load_mode = "fastest"` is set
- **THEN** startup fails listing the allowed values
