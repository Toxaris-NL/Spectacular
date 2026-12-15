# keyboard Specification

## Purpose
Model the 40-key matrix read through port 0xFE; all input sources (host keys, virtual keyboard, joystick emulation, scripts) set matrix state.

## Requirements

### Requirement: Matrix
The keyboard SHALL be an 8x5 matrix; reads of port 0xFE with address lines A8-A15 select half-rows, a zero bit selects a row, results are ANDed, pressed keys read 0.

#### Scenario: Single key
- **WHEN** key A is down and the CPU reads port 0xFDFE
- **THEN** bit 0 of the result is 0 and bits 1-4 are 1

#### Scenario: Multiple rows
- **WHEN** keys Q and A are down and the CPU reads port 0xFCFE
- **THEN** bit 0 is 0

### Requirement: Host mapping
Host keys SHALL map to Spectrum keys in positional or symbolic mode, with composite keys (Backspace = CAPS SHIFT+0, arrows = CAPS SHIFT+5/6/7/8), configurable by TOML.

#### Scenario: Backspace
- **WHEN** the host Backspace is pressed
- **THEN** CAPS SHIFT and 0 are both down until it is released

### Requirement: Virtual keyboard
The GUI SHALL provide a virtual keyboard with sticky CAPS SHIFT and SYMBOL SHIFT acting on the same matrix.

#### Scenario: Sticky shift
- **WHEN** SYMBOL SHIFT is tapped then P
- **THEN** the machine sees SYMBOL SHIFT+P and the shift releases afterwards

### Requirement: Typing queue
Scripted text SHALL be typed by a frame-based queue with configurable hold and gap frames, expanding shifts and symbols automatically.

#### Scenario: Quote character
- **WHEN** the text contains `"`
- **THEN** SYMBOL SHIFT and P are held together for the hold duration

### Requirement: Key request detection
The system SHALL signal when the running program is waiting for a key (ROM key-input trap or polling heuristic).

#### Scenario: At BASIC prompt
- **WHEN** the machine idles at the BASIC prompt
- **THEN** a key-request event is raised
