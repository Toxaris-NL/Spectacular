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
The GUI SHALL open TAP/TZX/SNA/Z80 via dialog and drag-and-drop, and save snapshots, TAPs, screenshots and dumps.

#### Scenario: Drag and drop
- **WHEN** a TAP file is dropped onto the window
- **THEN** it is loaded into the tape deck (and auto-started if configured)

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
