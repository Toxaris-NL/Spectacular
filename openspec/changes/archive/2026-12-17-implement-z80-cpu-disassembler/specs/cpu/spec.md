# Spec Delta

## MODIFIED Requirements

### Requirement: Instruction set coverage
The CPU SHALL implement all documented and undocumented Z80 instructions, including prefixes CB, DD, ED, FD, DDCB, FDCB, IXH/IXL/IYH/IYL, SLL, and the ED duplicates/NOPs.

#### Scenario: Reference test suites pass
- **WHEN** the SingleStepTests `v1` suite is run
- **THEN** register state, RAM state and bus cycle sequence match for every test (except documented exclusions in docs/TESTING.md)
- **AND** `zexdoc` and `zexall` report OK for every test
- **AND** Fuse `tests.in/expected` cases match their expected registers, memory and events

#### Scenario: z80full acceptance at M2
- **WHEN** `z80test` `z80full` is run in the machine at M2
- **THEN** the complete test passes

### Requirement: Disassembler
The system SHALL provide a disassembler sharing the decode tables with the CPU, producing text, byte length and operands for any address. Instruction text SHALL use uppercase mnemonics and register names, one space before operands, comma followed by one space between operands, parentheses for memory operands, signed decimal IX/IY displacements, and fixed-width uppercase hexadecimal immediates and addresses with a `0x` prefix. Text SHALL contain only the instruction, without address or encoded-byte columns.

#### Scenario: Prefixed instruction
- **WHEN** disassembling the bytes `DD CB 05 06`
- **THEN** the text is `RLC (IX+5)` and the length is 4

#### Scenario: Immediate operand formatting
- **WHEN** disassembling `LD A,0x2a` encoded as `3E 2A`
- **THEN** the text is `LD A, 0x2A` and the length is 2

## ADDED Requirements

### Requirement: CPU oracle harnesses
The CPU test tools SHALL run the specified reference suites and compare every state and event category required by those suites.

#### Scenario: SingleStepTests validation
- **WHEN** the SingleStepTests `v1` JSON corpus is run
- **THEN** each non-excluded case compares final registers, RAM and per-cycle bus activity against its expected result

#### Scenario: CP/M program output and termination
- **WHEN** `zexdoc` or `zexall` is run by the CP/M harness
- **THEN** a call to `0x0005` with C=2 emits E, a call with C=9 emits the `$`-terminated string at DE, each call returns to the emulated caller, and execution at `0x0000` terminates the run
- **AND** every test reports OK

#### Scenario: Fuse event validation
- **WHEN** the Fuse `tests.in/expected` corpus is run
- **THEN** the harness compares expected registers, memory and events for each case
