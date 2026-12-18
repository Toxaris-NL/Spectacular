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
Memory SHALL be dumpable as raw binary, hex text, SCR, and as standard Z80 v3 or SNA snapshots. Snapshot fidelity SHALL cover format-representable state, not unencoded internal machine state; SNA's PC-stack effects and IFF normalization SHALL be documented.

#### Scenario: Z80 dump
- **WHEN** a Z80 v3 dump is requested
- **THEN** the file loads into the emulator with the same encoded state and can resume subject to documented format limitations

### Requirement: Disassembly
Disassembly SHALL work around PC and any address, with labels from a user symbol file (optional). It SHALL display readable Z80 mnemonics and operands, instruction addresses, and encoded bytes when decoding succeeds.

#### Scenario: Around PC
- **WHEN** disassembly is requested at PC
- **THEN** lines before and after are shown with the current line marked

#### Scenario: Readable instruction
- **WHEN** the debugger displays a decodable Z80 instruction
- **THEN** it shows its address, bytes, mnemonic, and operands in the existing disassembler's format

#### Scenario: Undecodable bytes
- **WHEN** an instruction cannot be decoded within the address space
- **THEN** the debugger reports the failure and remains usable without advancing emulated time

### Requirement: Debugger register and memory commands
The session SHALL provide typed commands and replies for reading and editing registers and memory, both while paused and while running. Commands SHALL be applied serially at safe execution boundaries.

#### Scenario: Register edit
- **WHEN** a client sets a valid register value and reads it back
- **THEN** the reply contains the updated value without executing an instruction

#### Scenario: Protected ROM
- **WHEN** a debugger write targets ROM
- **THEN** it reports that the write was rejected and leaves ROM unchanged

### Requirement: M5 execution control
Clients SHALL be able to pause, resume, step one instruction, step over CALL, RST and DJNZ, and run until a requested address, with an observable stop reason. Long-running commands SHALL remain interruptible.

#### Scenario: Step at breakpoint
- **WHEN** a client steps while stopped at a PC breakpoint
- **THEN** one instruction executes without immediately re-triggering that same breakpoint

#### Scenario: Break during step-over
- **WHEN** another breakpoint or watchpoint fires before the step-over target
- **THEN** execution stops and reports that event instead of silently passing it

#### Scenario: Cancel run-until
- **WHEN** the target is not reached and a pause is requested
- **THEN** execution stops at an instruction boundary and reports the pause

### Requirement: M5 bus watchpoints
PC breakpoints SHALL stop before the matching instruction. Memory-read, memory-write, port-input and port-output watchpoints SHALL observe CPU bus accesses and report the first matching access after the current instruction completes.

#### Scenario: Watchpoint versus debugger access
- **WHEN** a CPU write and then a debugger poke target a watched address
- **THEN** the CPU write reports a watchpoint hit and the debugger poke does not

#### Scenario: Resume from PC breakpoint
- **WHEN** execution resumes from a PC breakpoint
- **THEN** the stopped instruction can execute once before that breakpoint is considered again

### Requirement: Conditional breakpoint expressions
Breakpoint and watchpoint conditions SHALL support register and flag values, side-effect-free memory reads, integer literals, comparisons, parentheses, and AND, OR, and NOT. Invalid expressions SHALL be rejected with a useful error before installation.

#### Scenario: Conditional hit
- **WHEN** a matching breakpoint has condition `A == 1 AND [0x4000] != 0`
- **THEN** it stops only if both comparisons are true at the documented evaluation boundary

#### Scenario: Invalid condition
- **WHEN** a client submits a malformed expression or unknown register
- **THEN** it receives an error and no partial breakpoint is installed

### Requirement: Bounded instruction trace
When tracing is enabled, the debugger SHALL retain a bounded ring of executed instruction addresses, bytes, and register states, and allow clients to retrieve it without advancing the machine.

#### Scenario: Trace wraps
- **WHEN** more instructions execute than the configured capacity
- **THEN** the newest entries are returned in execution order and the oldest entries are discarded

### Requirement: M5 memory dumps
Clients SHALL be able to export a specified memory range as raw bytes or readable hexadecimal text through debugger commands. Invalid ranges and file-write failures SHALL be reported.

#### Scenario: Matching raw and hexadecimal dumps
- **WHEN** the same memory range is dumped in both formats
- **THEN** the hexadecimal text represents the same bytes and their addresses in order

### Requirement: Atomic snapshot commands
Clients SHALL be able to capture and restore 48K SNA or Z80 snapshots through typed session requests. Each capture or successful restore SHALL occur at one instruction boundary. Capture SHALL leave the machine and its running status unchanged, apart from ordinary execution before and after the boundary.

#### Scenario: Save while running
- **WHEN** a snapshot is requested during execution
- **THEN** registers, RAM, border and available timing information come from the same boundary, not separate samples

#### Scenario: Failed load
- **WHEN** a requested snapshot is invalid or unsupported
- **THEN** the machine, pending execution target, input and running status remain unchanged by the request and a typed error is returned

### Requirement: Snapshot load initialization
A successful load SHALL preserve the configured ROM, palette, display settings and user breakpoints, leave the session paused, cancel temporary run targets, release keys and discard queued input and old trace entries. It SHALL refresh the display and debugger state before execution resumes.

#### Scenario: Load during run-until
- **WHEN** a valid snapshot is loaded while running toward a target
- **THEN** the loaded state is published paused and the old target cannot resume automatically

#### Scenario: Existing keyboard input
- **WHEN** a snapshot is loaded while keys are held or text is queued
- **THEN** stale input is not injected into the restored program

#### Scenario: Format omissions
- **WHEN** a loaded file omits internal CPU latches or timing fields
- **THEN** those fields use the documented deterministic initialization policy instead of inheriting stale values from the previous program

### Requirement: Snapshot file errors
Snapshot file operations SHALL occur outside the emulation core and report path-aware read or write errors. A failed save SHALL NOT change emulated memory or registers.

#### Scenario: Unwritable destination
- **WHEN** a snapshot cannot be written to the selected destination
- **THEN** the caller receives the filesystem error and the emulated program remains unaffected by capture
