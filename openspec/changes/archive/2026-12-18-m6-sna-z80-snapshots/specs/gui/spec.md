# Spec Delta

## MODIFIED Requirements

### Requirement: File handling
The GUI SHALL open TAP/TZX/SNA/Z80 via dialog and drag-and-drop, and save snapshots, TAPs, screenshots and dumps. Snapshot loading SHALL use the session restore command and saving SHALL offer SNA and Z80 v3 through the debugger. M6 SHALL implement the snapshot portion without removing BASIC text-listing import.

#### Scenario: Drag and drop
- **WHEN** a TAP file is dropped onto the window
- **THEN** it is loaded into the tape deck (and auto-started if configured)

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
- **THEN** no snapshot operation occurs and emulation state is unchanged

#### Scenario: Listing import still works
- **WHEN** the user opens a supported `.txt` BASIC listing
- **THEN** it follows the existing keyboard-entry workflow rather than snapshot decoding

## ADDED Requirements

### Requirement: Snapshot fidelity guidance
The snapshot export UI SHALL identify Z80 v3 as the preferred portable format and make SNA's stack overwrite and interrupt-state limitations discoverable. It SHALL NOT describe either format as an exact full-internal-state save.

#### Scenario: Choosing SNA
- **WHEN** the user selects SNA export
- **THEN** the UI explains that PC occupies two RAM stack bytes and IFF1 is restored from IFF2, and links or points to the documented remaining limitations
