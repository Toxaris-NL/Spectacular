# cpu Specification

## Purpose
Cycle-accurate-enough Z80 emulation, including undocumented behaviour, validated against reference test suites.

## Requirements

### Requirement: Instruction set coverage
The CPU SHALL implement all documented and undocumented Z80 instructions, including prefixes CB, DD, ED, FD, DDCB, FDCB, IXH/IXL/IYH/IYL, SLL, and the ED duplicates/NOPs.

#### Scenario: Reference test suites pass
- **WHEN** the SingleStepTests `v1` suite is run
- **THEN** register state, RAM state and bus cycle sequence match for every test (except documented exclusions in docs/TESTING.md)
- **AND** `zexdoc` and `zexall` report OK for every test

### Requirement: Flags and hidden state
The CPU SHALL model flag bits 3 and 5, WZ/MEMPTR, and the Q factor for SCF/CCF.

#### Scenario: BIT n,(HL) flags
- **WHEN** `BIT 0,(HL)` executes after an instruction that set WZ
- **THEN** flag bits 3 and 5 are taken from the high byte of WZ

### Requirement: Interrupts
The CPU SHALL accept maskable interrupts in IM 0/1/2 and NMI, with the one-instruction delay after EI.

#### Scenario: EI delay
- **WHEN** `EI` is followed by an instruction while INT is asserted
- **THEN** the instruction after EI executes before the interrupt is accepted

#### Scenario: IM 1 timing
- **WHEN** an interrupt is accepted in IM 1
- **THEN** it takes 13 T-states and execution continues at 0x0038

### Requirement: Bus-only access
The CPU SHALL access memory, ports and time only through the `Bus` trait.

#### Scenario: Access order
- **WHEN** an instruction executes
- **THEN** its bus reads, writes and internal ticks occur in the order and T-state count recorded by the SingleStepTests cycle lists

### Requirement: Disassembler
The system SHALL provide a disassembler sharing the decode tables with the CPU, producing text, byte length and operands for any address.

#### Scenario: Prefixed instruction
- **WHEN** disassembling the bytes `DD CB 05 06`
- **THEN** the text is `RLC (IX+5)` and the length is 4

### Requirement: Determinism
The CPU SHALL produce identical results for identical inputs, with no dependence on wall-clock or randomness.

#### Scenario: Replay
- **WHEN** the same initial state and bus responses are run twice
- **THEN** the final state is identical
