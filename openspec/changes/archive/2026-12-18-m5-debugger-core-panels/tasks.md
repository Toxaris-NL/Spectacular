# Tasks

## 1. Software GUI Feasibility and Toolchain

- [x] 1.1 Verify a minimal software-rendered widget integration can represent the emulator display and receive keyboard events; compile-check it on Windows and Linux and document that runtime platform verification remains for GUI acceptance.
- [x] 1.2 Pin selected GUI dependencies to compatible stable releases; set the workspace Rust minimum to 1.100.1, update toolchain/CI and architecture documentation, and verify workspace builds on the declared minimum.

## 2. Core Debugger

- [x] 2.1 Test first, then add side-effect-free memory/register inspection and editing with explicit ROM-write rejection; verify unchanged T-states, no contention/watchpoint/port side effects, and valid register round-trips with `cargo test -p spectacular-core`.
- [x] 2.2 Test first, then implement PC breakpoints and memory/port watchpoints with reported first-access details and resume suppression; verify read/write/input/output hits, debugger-access isolation, and overlapping stops with focused core tests.
- [x] 2.3 Test first, then implement the documented bounded conditional-expression grammar, validation errors, and side-effect-free evaluation; verify comparisons, register/flag/memory operands, boolean precedence, PC-before-instruction and watchpoint-after-instruction evaluation boundaries, invalid input, and expression limits with focused core tests.
- [x] 2.4 Test first, then implement stepping, CALL/RST/DJNZ step-over, run-until and interruptible execution with stop reasons; verify taken/untaken branches, nested calls, wraparound, HALT/interrupts and interruption by existing breakpoints with focused core tests.
- [x] 2.5 Test first, then preserve partial-frame progress and input scheduling across stops/resumes; compare uninterrupted and interrupted runs for frame boundaries, T-states, keyboard input, framebuffer and interrupts with focused machine tests.
- [x] 2.6 Test first, then add bounded trace capture and debugger disassembly using the existing Z80 disassembler and safe memory reads; verify trace wrap/order, readable addresses/bytes/mnemonics, PC marking, ambiguous preceding boundaries and undecodable prefixes without advancing time.

## 3. Session Commands and Dumps

- [x] 3.1 Add typed request/reply commands and stop publication for all M5 debugger actions, with bounded instruction batches and live edits; test the breakpoint/step/edit/resume sequence, pause of a run-until, worker shutdown, error propagation, and concurrent client requests using `cargo test -p spectacular-control`.
- [x] 3.2 Implement raw binary and hex-text memory dumps outside core using the session command path; test matching contents, range validation and file errors, and document the dump formats and command usage.

## 4. GUI and Renderer

- [x] 4.1 Implement the verified cross-platform software-rendered widget integration and demonstrate usable display and debugger panels without a GPU.
- [x] 4.2 Implement command-driven debugger panels and controls for registers/flags, readable Z80 disassembly, memory editing, all M5 breakpoint/watchpoint types and conditions, tracing, stepping/run-until, and raw/hex dumps; test command routing, errors, focus/key release and existing Spectrum display/keyboard/text-import behavior.
- [x] 4.3 Document debugger controls, condition syntax/evaluation boundary, trace and dump usage, software rendering, and platform/toolchain requirements; manually verify the documented GUI workflow on Windows.

## 5. Integration Acceptance

- [x] 5.1 Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; run relevant ignored CPU oracle suites if CPU execution/bus timing behavior changed, and document results.
- [x] 5.2 Verify Windows and Linux builds, and exercise break at PC, step, edit memory while running with visible effect, and resume through both typed commands and GUI; verify previous M4 display/input and software rendering. Record hardware/platform limitations and mark M5 complete in `docs/BUILD_ORDER.md` only after acceptance passes.
