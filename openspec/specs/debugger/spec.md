# debugger Specification

## Purpose
Inspect and control a running or paused machine: registers, memory, breakpoints, stepping, tracing, dumps.

## Requirements

### Requirement: Side-effect-free access
`peek` and `poke` SHALL not advance time, trigger contention, fire watchpoints, or invoke port handlers.

#### Scenario: Peek screen memory
- **WHEN** the debugger peeks 0x4000 during a frame
- **THEN** the T-state counter is unchanged

### Requirement: Live memory editing
Memory SHALL be readable and writable while the machine runs; writes take effect at the next instruction or frame boundary without race conditions.

#### Scenario: Poke while running
- **WHEN** a poke to a game's lives counter is sent while running
- **THEN** the new value is visible to the CPU on its next read after the boundary

### Requirement: Breakpoints
The debugger SHALL support PC, memory read, memory write, port in, port out and T-state breakpoints with optional conditions.

#### Scenario: PC breakpoint
- **WHEN** execution reaches a breakpoint address
- **THEN** the machine stops before executing it and reports the break

### Requirement: Stepping
It SHALL support step, step-over (CALL/RST/DJNZ-aware), step-out, and run-until.

#### Scenario: Step over CALL
- **WHEN** stepping over a CALL
- **THEN** execution stops at the instruction after the call

### Requirement: Trace
An instruction trace ring buffer SHALL record recent instructions (address, bytes, registers) when enabled.

#### Scenario: Last instructions
- **WHEN** a break occurs
- **THEN** the last N executed instructions can be retrieved

### Requirement: Dumps
Memory SHALL be dumpable as raw binary, hex text, SCR, and as a full-state Z80 v3 or SNA snapshot.

#### Scenario: Z80 dump
- **WHEN** a Z80 v3 dump is requested
- **THEN** the file loads into the emulator and resumes identically

### Requirement: Disassembly
Disassembly SHALL work around PC and any address, with labels from a user symbol file (optional).

#### Scenario: Around PC
- **WHEN** disassembly is requested at PC
- **THEN** lines before and after are shown with the current line marked
