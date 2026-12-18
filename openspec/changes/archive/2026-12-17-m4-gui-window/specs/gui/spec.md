# Spec Delta

## MODIFIED Requirements

### Requirement: Display
The GUI SHALL show the framebuffer scaled with nearest-neighbour or optional smoothing, with border and aspect options and full screen.

#### Scenario: Resize
- **WHEN** the window is resized
- **THEN** the screen scales and keeps its aspect ratio (unless disabled)

#### Scenario: Full screen
- **WHEN** the user switches full-screen mode
- **THEN** the framebuffer fills the available display area using the selected aspect and border options

### Requirement: Responsiveness
GUI interaction SHALL not block the emulation, and emulation SHALL not block the GUI; real-time emulation SHALL run at 50 Hz.

#### Scenario: Slow UI frame
- **WHEN** a UI frame takes 100 ms
- **THEN** emulation timing is unaffected

#### Scenario: Real-time pacing
- **WHEN** the machine is running in real-time mode
- **THEN** it advances at 50 frames per second independently of UI rendering

## ADDED Requirements

### Requirement: CPU software rendering
The native GUI SHALL render the framebuffer through a CPU-accessible software surface and SHALL NOT require OpenGL or a GPU adapter.

#### Scenario: No graphics adapter
- **WHEN** the host has no usable OpenGL context or GPU adapter
- **THEN** the GUI still opens and displays the emulated framebuffer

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
