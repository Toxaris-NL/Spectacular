# gui Specification

## Purpose
Native desktop frontend (egui) over the session thread; not browser-based.

## Requirements

### Requirement: Display
The GUI SHALL show the framebuffer scaled with nearest-neighbour or optional smoothing, with border and aspect options and full screen.

#### Scenario: Resize
- **WHEN** the window is resized
- **THEN** the screen scales and keeps its aspect ratio (unless disabled)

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
GUI interaction SHALL not block the emulation, and emulation SHALL not block the GUI.

#### Scenario: Slow UI frame
- **WHEN** a UI frame takes 100 ms
- **THEN** emulation timing is unaffected
