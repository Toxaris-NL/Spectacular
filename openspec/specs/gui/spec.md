# gui Specification

## Purpose
Native desktop frontend (egui) over the session thread; not browser-based.

## Requirements

### Requirement: Display
The GUI SHALL show the framebuffer scaled with nearest-neighbour or optional smoothing, with border and aspect options and full screen.

#### Scenario: Resize
- **WHEN** the window is resized
- **THEN** the screen scales and keeps its aspect ratio (unless disabled)

#### Scenario: Full screen
- **WHEN** the user switches full-screen mode
- **THEN** the framebuffer fills the available display area using the selected aspect and border options

### Requirement: Panels
The GUI SHALL provide debugger panels (registers, disassembly, memory, breakpoints, trace), a tape panel, and a virtual keyboard, all driven by commands.

#### Scenario: Live edit
- **WHEN** a memory cell is edited in the memory panel while running
- **THEN** the machine sees the new value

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

### Requirement: Cross-platform
The GUI SHALL build and run on Windows and Linux, and on macOS and Raspberry Pi ARM64 where practical.

#### Scenario: Windows and Linux CI
- **WHEN** CI builds the workspace
- **THEN** both targets compile without platform-specific forks in core logic

### Requirement: Responsiveness
GUI interaction SHALL not block the emulation, and emulation SHALL not block the GUI; real-time emulation SHALL run at 50 Hz.

#### Scenario: Slow UI frame
- **WHEN** a UI frame takes 100 ms
- **THEN** emulation timing is unaffected

#### Scenario: Real-time pacing
- **WHEN** the machine is running in real-time mode
- **THEN** it advances at 50 frames per second independently of UI rendering

### Requirement: CPU software rendering
The native GUI SHALL use CPU software rendering for the framebuffer and debugger panels and SHALL NOT require OpenGL or a GPU adapter.

#### Scenario: No graphics adapter
- **WHEN** the host has no usable OpenGL context or GPU adapter
- **THEN** the GUI still opens and displays the emulated framebuffer

#### Scenario: Debugger without a GPU
- **WHEN** the GUI uses software rendering
- **THEN** debugger panels remain usable along with the Spectrum display

### Requirement: Host keyboard input
The GUI SHALL route host key presses and releases to the emulated keyboard using the configured host mapping.

#### Scenario: Interactive BASIC input
- **WHEN** the user types a BASIC line at the BASIC prompt
- **THEN** the mapped host key events reach the machine and the line appears on the Spectrum screen

### Requirement: BASIC text listing import
The GUI SHALL let the user open a `.txt` BASIC listing and enter its contents through the emulated keyboard when the ROM requests input.

#### Scenario: Select a text listing
- **WHEN** the user selects a `.txt` listing in the open dialog
- **THEN** its BASIC lines are queued for keyboard entry at the BASIC prompt

#### Scenario: Listing line endings
- **WHEN** a listing uses LF or CRLF line endings
- **THEN** each line ending is entered as one ENTER key press

#### Scenario: Unsupported listing character
- **WHEN** a listing contains a character that cannot be mapped to Spectrum keys
- **THEN** the GUI reports the input error and does not enqueue a partial listing

### Requirement: Debugger panels
The GUI SHALL provide command-driven panels for registers and flags, readable Z80 disassembly, editable memory, breakpoints and watchpoints, and trace, together with execution controls and memory dump actions.

#### Scenario: Debugging a running program
- **WHEN** the user sets a PC breakpoint, runs to it, steps, edits memory, and resumes
- **THEN** the panels show the stop and updated state and each action reaches the session command interface

#### Scenario: Instruction display
- **WHEN** the debugger displays a decodable instruction near PC
- **THEN** it shows its address, bytes, mnemonic, operands, and a marker at PC

#### Scenario: Editor focus
- **WHEN** a debugger text field has focus
- **THEN** typing edits that field rather than pressing Spectrum keys

### Requirement: Snapshot fidelity guidance
The snapshot export UI SHALL identify Z80 v3 as the preferred portable format and make SNA's stack overwrite and interrupt-state limitations discoverable. It SHALL NOT describe either format as an exact full-internal-state save.

#### Scenario: Choosing SNA
- **WHEN** the user selects SNA export
- **THEN** the UI explains that PC occupies two RAM stack bytes and IFF1 is restored from IFF2, and links or points to the documented remaining limitations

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
