# Spec Delta

## MODIFIED Requirements

### Requirement: Dumps
Memory SHALL be dumpable as raw binary, hex text, SCR, and as standard Z80 v3 or SNA snapshots. Snapshot fidelity SHALL cover format-representable state, not unencoded internal machine state; SNA's PC-stack effects and IFF normalization SHALL be documented.

#### Scenario: Z80 dump
- **WHEN** a Z80 v3 dump is requested
- **THEN** the file loads into the emulator with the same encoded state and can resume subject to documented format limitations

## ADDED Requirements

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
