# Spec Delta

## MODIFIED Requirements

### Requirement: CPU software rendering
The native GUI SHALL use CPU software rendering for the framebuffer and debugger panels and SHALL NOT require OpenGL or a GPU adapter.

#### Scenario: No graphics adapter
- **WHEN** the host has no usable OpenGL context or GPU adapter
- **THEN** the GUI still opens and displays the emulated framebuffer

#### Scenario: Debugger without a GPU
- **WHEN** the GUI uses software rendering
- **THEN** debugger panels remain usable along with the Spectrum display

## ADDED Requirements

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
