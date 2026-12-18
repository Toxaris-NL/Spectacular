# bus-timing Specification

## Purpose
Account time in T-states through the bus, so contention, the floating bus, tape and audio timing are all derived from one clock.

## Requirements

### Requirement: Frame length
A 48K frame SHALL be 69,888 T-states (312 lines x 224).

#### Scenario: Frame boundary
- **WHEN** `run_frame` completes
- **THEN** the frame T-state counter has wrapped and the ULA frame interrupt was asserted at T-state 0 of the new frame for 32 T-states, as verified against Fuse

#### Scenario: Instruction-boundary overshoot
- **WHEN** a frame boundary occurs before the current CPU instruction completes
- **THEN** `run_frame` completes that instruction and returns with no more than that instruction's T-state duration beyond the boundary, while successive calls remain aligned to scheduled frame boundaries

### Requirement: Absolute T-state counter
The machine SHALL keep a monotonic absolute T-state counter and a per-frame T-state position.

#### Scenario: Debugger peek
- **WHEN** the debugger peeks or pokes memory
- **THEN** neither counter changes

### Requirement: Contention hook
Every CPU memory and port access SHALL call the bus contention hook before the access, and the hook SHALL default to no delay until contention is enabled. Internal CPU cycles SHALL be accounted for through bus ticks in the order required by the instruction's bus-cycle sequence.

#### Scenario: Contention enabled
- **WHEN** contention is enabled and the CPU reads address 0x4000 at frame T-state 14335
- **THEN** the access is delayed by 6 T-states

#### Scenario: CPU access and internal-cycle ordering
- **WHEN** an instruction performs memory or port accesses and internal cycles
- **THEN** each access is preceded by its contention-hook call, internal cycles are represented by ticks, and the ordered bus activity and T-state count match the SingleStepTests cycle list

### Requirement: Port decoding
The ULA SHALL respond to I/O ports with bit 0 reset, and unclaimed ports SHALL read as 0xFF (floating bus later).

#### Scenario: Unclaimed port
- **WHEN** the CPU reads port 0x00FF with no device claiming it
- **THEN** the value read is 0xFF
