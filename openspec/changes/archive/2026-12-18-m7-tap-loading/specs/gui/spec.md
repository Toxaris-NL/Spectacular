# Spec Delta

## MODIFIED Requirements

### Requirement: File handling
The GUI SHALL open TAP/TZX/SNA/Z80 via dialog and drag-and-drop, and save snapshots, TAPs, screenshots and dumps. Snapshot loading SHALL use the session restore command and saving SHALL offer SNA and Z80 v3 through the debugger. M6 SHALL implement the snapshot portion without removing BASIC text-listing import. M7 SHALL add TAP insertion through the same file routes, stopped until explicit Play; TZX and tape saving remain later milestones.

#### Scenario: Drag and drop
- **WHEN** a TAP file is dropped onto the window
- **THEN** it is inserted into the tape deck stopped at block zero without starting playback or resetting the machine

#### Scenario: Open a snapshot
- **WHEN** a valid 48K SNA or supported Z80 file is selected or dropped onto the window
- **THEN** the machine loads it paused and the display, registers and disassembly reflect the loaded state

#### Scenario: Save from debugger
- **WHEN** the user selects SNA or Z80 v3 export and a destination
- **THEN** the GUI saves a coherent snapshot through the session interface and reports success only after writing succeeds

#### Scenario: Snapshot errors
- **WHEN** a snapshot is malformed, unsupported, unreadable or cannot be written
- **THEN** the GUI displays a useful error and remains usable without partially replacing the machine

#### Scenario: Cancel file selection
- **WHEN** the user cancels an open or save dialog
- **THEN** no snapshot or tape operation occurs and emulation state is unchanged

#### Scenario: Listing import still works
- **WHEN** the user opens a supported `.txt` BASIC listing
- **THEN** it follows the existing keyboard-entry workflow rather than snapshot decoding

#### Scenario: Open TAP
- **WHEN** a `.tap` file is selected in the open dialog, regardless of extension case
- **THEN** its binary blocks are inserted through the same command path as a dropped TAP, not interpreted as a text listing

#### Scenario: Invalid tape file
- **WHEN** a tape file is unreadable, structurally malformed or exceeds the supported resource limits
- **THEN** the GUI reports a useful path-aware error while preserving the current tape and running program

## ADDED Requirements

### Requirement: Tape panel
The GUI SHALL provide a command-driven tape panel with the inserted tape's block list, recognizable header information, checksum warnings, mode, transport state and current block/phase/progress. It SHALL offer Play, Stop, Rewind and block selection. Binary names SHALL be displayed safely without losing their original bytes or requiring UTF-8.

#### Scenario: Inspect blocks
- **WHEN** a TAP is inserted
- **THEN** the panel lists its headers/data blocks, sizes and checksum warnings and shows it stopped at block zero

#### Scenario: Operate the deck
- **WHEN** a user presses a transport control or selects a block
- **THEN** the GUI issues the same typed operation available to headless clients and refreshes the displayed state

#### Scenario: Paused CPU
- **WHEN** Play is selected while the machine is paused
- **THEN** the panel indicates that emulation must be resumed for tape progress rather than silently starting the CPU

#### Scenario: Select a mode
- **WHEN** the tape is stopped
- **THEN** the user can choose realtime, accelerated or instant, with accelerated selected initially and mode changes disabled during playback

#### Scenario: Loading visibility
- **WHEN** a SCREEN$ sample loads in realtime or accelerated mode
- **THEN** the Spectrum display continues updating with progressive screen changes and loader-generated border stripes while controls remain responsive

#### Scenario: Instant explanation
- **WHEN** instant mode is selected
- **THEN** the panel explains that assistance requires the recognized ROM loader, skips progressive effects for assisted blocks and falls back to realtime pulses otherwise

#### Scenario: End of tape
- **WHEN** playback reaches the end
- **THEN** the panel reports end of tape and allows rewind or block selection without automatically replaying media
