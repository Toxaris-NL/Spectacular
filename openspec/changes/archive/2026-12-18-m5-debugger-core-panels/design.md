# Design

## Context

See the proposal for scope. `Machine::run_frame` currently runs whole instructions to a frame boundary; `MachineBus` is the CPU's sole memory/port path. Memory owns a protected ROM and RAM. The existing disassembler accepts a side-effect-free byte callback. The session worker currently accepts a small private command enum between frames, and the GUI is winit/softbuffer without widgets.

The GUI spec requires CPU software rendering. M5 retains this behavior for both the display and debugger panels; GPU selection is deferred.

## Goals / Non-Goals

**Goals:**
- Keep the machine deterministic and all host I/O, UI, and pacing outside core.
- Use one session command path for the GUI and in-process clients, with typed replies and observable errors.
- Keep debugging inactive by default and preserve existing frame, input, and display behavior.
- Make Z80 instructions readable without maintaining a second decoder.

**Non-Goals:**
- Remote JSON-RPC transport, symbol-file parsing, snapshots, SCR export, tape panels, and virtual keyboard.
- Implementing the broader future step-out and T-state breakpoint requirements in M5.
- A general-purpose expression language, custom widget framework, GPU selection, or graphics driver workaround.

## Decisions

### Stop at instruction boundaries

Add a small core debugger state with breakpoint/watchpoint records, compiled conditions, and an optional bounded trace. Check PC breakpoints before execution; collect the first access for each matching memory/port watchpoint during an instruction, then evaluate their conditions after the instruction in bus-access order and stop at the earliest candidate whose condition is true. Report the access kind, address/port, value, and instruction address. Debugger peeks, pokes, disassembly, and condition reads bypass the CPU bus and cannot create hits.

The first resume or explicit step from a PC breakpoint suppresses that one breakpoint for that instruction only; other breakpoints/watchpoints remain active. Run-until and step-over use temporary stop targets without removing user breakpoints, and terminate on other stops or a pause. Handle taken and untaken conditional CALL and DJNZ, RST, wrapping addresses, HALT and interrupts without unsafe code; document exact behavior and test it. Avoid changing CPU timing or aborting an instruction mid-bus-cycle.

Frame execution must retain partial-frame state when stopped; resuming finishes the same scheduled frame rather than beginning another or reapplying per-frame keyboard input. Execute in bounded instruction batches so the session can process pause, edits, and other requests while running. Keep the existing no-debugger path efficient. A frame-only command loop was rejected because it cannot provide reliable stop/edit responsiveness or distinguish partial frames.

### Serialize client requests through the owning session

Use typed request/reply commands and explicit stop events/state through the existing worker. Apply register and memory changes at instruction boundaries; ROM writes return a typed error rather than bypassing protection. A command requesting long-running execution starts work and returns control to the worker loop, so subsequent pause is possible. Dump commands obtain a bounded memory snapshot through the same command path; encoding and path-based file I/O happen outside core, with write failures returned to the caller.

The breakpoint list is read from the machine through a typed session command, rather than cached
by the GUI. It includes identifiers, kinds, addresses and original condition text, so additions,
updates and removals by any client are reflected consistently.

### Keep conditional expressions deliberately small

Parse conditions once when installing a breakpoint. Support parentheses, `NOT`, `AND`, `OR`, numeric comparisons `== != < <= > >=`, decimal and `0x` hexadecimal literals, Z80 register names, `flag.<name>` for individual flags, and `[address]` for an unsigned byte read. Evaluate PC conditions before the instruction and bus-watchpoint conditions against machine state after that instruction; document this boundary. Reject syntax errors, unknown names, invalid addresses, and out-of-range literals before changing breakpoint state. No arbitrary code execution, side-effecting reads, or unbounded recursion.

### Reuse the Z80 disassembler

Use `z80::disassemble` with the machine's side-effect-free memory access and existing z88dk/SkoolKit-style formatting. Display address, raw bytes and mnemonic/operands; mark PC and distinguish data/undecodable bytes from instructions. Z80 instructions are variable-length, so preceding boundaries are ambiguous: search up to four bytes backward, choose the longest candidate that ends at the known anchor, and label that boundary heuristic; use a data-byte row when none matches. Cap each disassembly window at 64 lines. Return an explicit error or placeholder when no instruction can be decoded, including the all-prefix address-space edge case.

Tracing is disabled by default. When enabled, retain at most 1,024 entries; each stores the pre-step address, up to 16 encoded bytes with a truncation flag, and post-step registers. Interrupt and HALT idle cycles have no instruction bytes.

### Cross-platform panels and graphics

Use a maintainable software-rendered widget integration without requiring a GPU. Iced is a candidate: its [0.14 manifest](https://docs.rs/crate/iced/0.14.0/source/Cargo.toml.orig) documents a tiny-skia software renderer and Rust 1.88; its [software compositor](https://docs.rs/crate/iced_tiny_skia/0.14.0/source/src/window/compositor.rs) presents through softbuffer. Verify the selected approach rather than assuming it works with the existing display and input. Keep the prior winit/softbuffer path operational until its replacement passes the same Windows/no-adapter tests. Separate UI focus from Spectrum key routing and release held keys on focus changes.

An isolated Iced 0.14 software-only probe with an RGBA image, nearest-neighbour scaling, text input and keyboard event subscription built on Windows using Rust 1.100.1; `cargo check --target x86_64-unknown-linux-gnu` also passed. It does not integrate the emulator and has not been run interactively. The compile checks establish that the minimal display/input APIs build for both targets; actual display, input and runtime behavior remain for later GUI acceptance. The project minimum is set to Rust 1.100.1 by user direction, beyond Iced's own Rust 1.88 requirement. `cargo check --workspace --locked` passed using the default toolchain, confirmed as Rust 1.100.1.

The previous strict GPU-selection proposal was deferred: Iced's stock GPU compositor requests a power preference rather than accepting a selected adapter. This Windows environment reports Hyper-V and remote display adapters; WSL is not installed and a Linux linker is unavailable. Runtime results on Linux must not be inferred from cross-compilation.

The original winit/softbuffer frontend remains available as the temporary
`spectacular-gui-legacy` binary until the replacement passes the required display and input checks.
The default `spectacular-gui` binary uses Iced.

### Version and dependency migration

Use Rust 1.100.1 as the project minimum, as requested, and verify the complete dependency graph against it. Pin new direct dependencies to stable releases compatible with the minimum, and update CI/toolchain documentation. Do not make a GPU or a specific operating system mandatory.

## Risks / Trade-offs

- **Software widget integration may regress existing display or keyboard behavior** -> verify both together and retain the existing frontend until the replacement works.
- **Linux runtime is unavailable here** -> report cross-compilation separately from runtime verification and do not claim an untested platform passed.
- **Partial-frame debugging may change rendering or timing** -> compare uninterrupted and paused/resumed runs, including input and interrupt boundaries.
- **Breakpoint UI can steal emulated keyboard events** -> test focus transitions and release keys already held by the emulator.
- **Unbounded conditions, traces, or runs** -> bound expression complexity and trace capacity; make execution interruptible.

## Migration Plan

Introduce the widget integration and any required Rust floor change. Preserve existing settings, software rendering, and default behavior. If the graphics integration fails its display or input checks, retain the previous software surface while resolving the issue rather than removing the only working frontend.
