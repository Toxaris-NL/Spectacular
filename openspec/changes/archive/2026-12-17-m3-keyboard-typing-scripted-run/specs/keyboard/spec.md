# Spec Delta

## ADDED Requirements

### Requirement: Key identifiers
The keyboard API SHALL expose a `Key` identifier for each of the 40 Spectrum keyboard matrix positions, including CAPS SHIFT and SYMBOL SHIFT.

#### Scenario: Addressing every matrix key
- **WHEN** a caller supplies any Spectrum key to the keyboard API
- **THEN** that key maps to exactly one position in the 8x5 matrix

## MODIFIED Requirements

### Requirement: Typing queue
Scripted text SHALL be entered through a frame-based queue with configurable hold and gap durations, expanding shifts, symbols, ENTER, and BASIC keyword-entry key sequences according to the current BASIC input mode.

#### Scenario: Quote character
- **WHEN** the text contains `"`
- **THEN** SYMBOL SHIFT and P are held together for the hold duration

#### Scenario: Newline
- **WHEN** the text contains a newline
- **THEN** ENTER is pressed for the configured hold duration and released before the next character is typed

#### Scenario: BASIC keyword entry
- **WHEN** `10 PRINT "HI"` is typed at the BASIC prompt
- **THEN** the input uses Spectrum key entry, including K-mode keyword entry for PRINT and the required symbol combination for the quote

### Requirement: Key request detection
The system SHALL signal when the running program is waiting for a key (ROM key-input trap or polling heuristic).

#### Scenario: At BASIC prompt
- **WHEN** the machine idles at the BASIC prompt
- **THEN** a key-request event is raised

#### Scenario: BASIC prompt readiness
- **WHEN** the 48K ROM reaches its BASIC key-input routine while waiting for input
- **THEN** the system signals that keyboard input is requested

#### Scenario: Startup is not ready
- **WHEN** the machine is still executing ROM startup before it requests keyboard input
- **THEN** the system does not signal keyboard readiness
