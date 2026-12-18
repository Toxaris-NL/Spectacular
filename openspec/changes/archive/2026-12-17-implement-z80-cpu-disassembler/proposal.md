# Proposal

## Why

The core currently contains only the Z80 register state and a flat bus; it cannot execute or disassemble instructions. M1 is the foundation for the emulator’s CPU and must establish complete documented and undocumented Z80 behavior, bus-cycle accuracy, and repeatable validation before later machine milestones depend on it.

## What Changes

- Implement the Z80 CPU, including the unprefixed, CB, ED, DD/FD, and DDCB/FDCB instruction families, hidden state, interrupts, HALT, and EI delay.
- Route every CPU memory, port, and internal-time operation through `Bus`, including pre-access contention hooks and internal `tick` calls.
- Provide a disassembler that shares instruction decoding with the CPU and follows the output conventions specified by the CPU capability.
- Add SingleStepTests and Fuse test harnesses, plus a CP/M runner for zexdoc/zexall that traps BDOS calls 2 and 9 at `0x0005`.
- Validate registers, memory, and per-cycle bus activity against the specified oracles. Run `z80test` `z80full` in the machine at M2; do not pull M2 machine implementation into this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `cpu`: Specify the oracle harness behavior and broaden the reference-suite acceptance criteria to include Fuse state/events and the M2-gated `z80full` test.
- `bus-timing`: Specify that CPU access traces include the ordering of pre-access contention hooks and internal ticks, and are checked against per-cycle oracle data.

## Impact

- `crates/spectacular-core/src/z80/` and `crates/spectacular-core/src/bus.rs`; the current CPU module contains only register definitions and flag tests.
- CPU and bus tests under `crates/spectacular-core`; data-driven oracle runners use the existing `spectacular-control` test target so the core keeps its restricted dependency set.
- No new production crate, runtime dependency, or machine/M2 implementation. A test-only `serde_json` dependency may be added to `spectacular-control` for JSON fixtures; oracle assets may be locally absent, and their absence must not be reported as a pass.
