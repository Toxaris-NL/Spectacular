# Proposal

## Why

The emulator can run interactively but cannot yet inspect or control execution at instruction boundaries. M5 adds a debugger that can diagnose programs without changing emulated timing and exposes the same operations through the session and GUI.

## What Changes

- Add side-effect-free memory and register inspection/editing, instruction stepping, step-over, run-until, PC breakpoints, memory and port watchpoints, conditional expressions, and a bounded instruction trace.
- Expose debugger operations and stop reasons through typed session commands and replies, including while the machine is running.
- Add debugger panels for registers and flags, readable Z80 disassembly, editable memory, breakpoints, and trace, plus raw and hexadecimal memory dumps.
- Preserve the existing Spectrum display, keyboard, text import, and CPU software rendering while adding debugger panels.
- Raise the workspace Rust minimum to 1.100.1 as requested; Iced 0.14 itself supports an older Rust version.
- Defer GPU selection, snapshot and SCR dumps, tape and virtual-keyboard panels, and remote transports to later changes. Existing broader debugger requirements such as step-out and T-state breakpoints remain future capabilities, not M5 acceptance criteria.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `debugger`: define M5 debugger command semantics, conditional expressions, stop reporting, readable disassembly, and raw/hex dumps.
- `gui`: specify debugger panels while retaining CPU software rendering.

## Impact

- `spectacular-core`: instruction-boundary execution control, bus observation, side-effect-free inspection, and trace state; no I/O or threads.
- `spectacular-control`: request/reply session commands, bounded execution, dump serialization and filesystem writes outside core.
- `spectacular-gui`: cross-platform debugger controls and compatible rendering/input integration.
- Dependencies and tooling: choose a maintainable software-rendered widget integration; update the Rust minimum and applicable CI/docs only if required.
