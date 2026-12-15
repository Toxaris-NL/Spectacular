# control-api Specification

## Purpose
A remote and in-process command interface (JSON-RPC 2.0) used by the GUI, the CLI, and external scripts. See docs/reference/control-api.md.

## Requirements

### Requirement: Transports
The server SHALL offer JSON-lines over stdio and over TCP bound to loopback.

#### Scenario: Stdio
- **WHEN** `spectacular serve --stdio` is started and a request line is written
- **THEN** exactly one response line with the same id is written

### Requirement: Single command interface
GUI, CLI and remote clients SHALL use the same command set via the session thread.

#### Scenario: Equivalence
- **WHEN** the GUI pokes memory
- **THEN** it uses the same `Command` as the `mem.poke` RPC

### Requirement: Determinism of scripted runs
Given the same ROM, inputs and commands, a scripted run in uncapped mode SHALL produce identical outputs.

#### Scenario: Repeat run
- **WHEN** a script runs twice
- **THEN** screenshots and captured text are byte-identical

### Requirement: Wait primitives
The API SHALL provide waiting for key requests, tape end, frames, T-states and breakpoints, with timeouts.

#### Scenario: Key request
- **WHEN** `input.wait_key_request` is called while the ROM waits for a key
- **THEN** it returns without consuming a fixed delay

### Requirement: Safety
The server SHALL bind to loopback only by default and validate all inputs (sizes, paths, formats).

#### Scenario: Bad params
- **WHEN** `mem.read` is called with len 100000
- **THEN** an invalid-params error is returned

### Requirement: State snapshots
In-memory `state.save` / `state.restore` SHALL be fast and exact so search tools can branch machine states.

#### Scenario: Restore
- **WHEN** state is saved, 100 frames run, and state restored
- **THEN** the machine equals the saved state exactly
