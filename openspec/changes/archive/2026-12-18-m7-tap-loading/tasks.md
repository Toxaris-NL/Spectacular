# Tasks

## 1. Defensive TAP parsing

- [x] 1.1 Add failing handcrafted TAP tests for all four header types, binary names/parameters, arbitrary flags, preserved bad checksums, empty input, zero/one-byte blocks, incomplete lengths/bodies and trailing partial input; verify failures identify missing parsing behavior rather than invalid test fixtures.
- [x] 1.2 Implement the small owned TAP model/parser using existing checked-reader/errors, with 16 MiB and 4,096-block limits; verify independent byte/header/checksum expectations, limit boundaries and deterministic malformed-input loops with `cargo test -p spectacular-formats`, without implementing the M10 writer.
- [x] 1.3 Document raw-block/header/checksum and structural-error policies in the public API, `docs/reference/formats.md` and `docs/TESTING.md`; verify the documented cases correspond to passing parser tests and no unchecked length allocation was introduced.

## 2. Streaming pulse deck and transport

- [x] 2.1 Add failing deck tests with independently calculated edge schedules for both pilot counts, sync, mixed MSB-first bytes, stored checksum and pause; include exact boundaries and equivalent single/chunked advancement, verifying the expected failure before implementation.
- [x] 2.2 Implement the deterministic streaming deck, default accelerated mode and typed transport errors; verify insertion stopped, play/stop/resume, low idle EAR, rewind, block selection, mode-change rejection, empty/end-of-tape behavior and no automatic wrap with `cargo test -p spectacular-core`, without expanding pulse arrays.
- [x] 2.3 Verify the pulse numbers against the linked standard-speed reference and document the one-second TAP pause policy, progress units and transport state in `docs/reference/spectrum48k.md`, `docs/ARCHITECTURE.md` and API docs; verify documentation matches the independently passing edge/transport tests.

## 3. Machine bus and snapshot integration

- [x] 3.1 Add failing machine tests that execute actual IN instructions across EAR edges, combine multiple selected keyboard rows, leave odd ports unchanged, advance tape on memory/internal/I/O bus time, and leave tape unchanged under debugger peek/poke; verify they exercise the intended new machine behavior.
- [x] 3.2 Integrate the deck into the shared machine/bus path, including idle ULA input 0xBF without changing keyboard's standalone matrix API; verify `cargo test -p spectacular-core` covers ordinary/debugger execution and that stopped or paused tape time does not advance.
- [x] 3.3 Add and pass capture/restore regressions proving portable capture is non-mutating, successful restore preserves media/mode but stops/rewinds, and failed restore leaves the whole machine/deck unchanged; update implemented snapshot/port behavior in `docs/ARCHITECTURE.md` and `docs/TESTING.md`, checking no core I/O or new dependencies were introduced.

## 4. Guarded instant ROM assistance

- [x] 4.1 Add failing ROM-assist eligibility/result tests and the local-ROM ignored comparison fixture: verified identity versus modified/unknown ROM, Play before/after loader wait, matching LOAD and VERIFY, caller return, IX/DE/carry, BREAK and cleanup. Cross-check entry 0x0556, wait point 0x056B, final RET 0x05E2 and cleanup 0x053F against the local ROM and cited disassembly; verify tests fail for missing behavior, not an assumed scratch-register contract.
- [x] 4.2 Implement narrowly guarded successful-transfer assistance in the common machine boundary path, preserving real ROM setup/return/cleanup and bus-mediated writes; verify one-block consumption, no mutation before eligibility succeeds, no writes during VERIFY and no tape consumption while stopped with targeted core tests.
- [x] 4.3 Verify real-ROM pulse fallback for unknown/custom loaders, begun data, bad flag/checksum/length, unequal VERIFY, unsafe stack and ROM-overlapping/wrapping destinations; include pending-interrupt, entry-breakpoint, single-step, trace and bus-watchpoint tests proving assistance does not fabricate access sequences or bypass debugger stops.
- [x] 4.4 Update `docs/ROMS.md`, `docs/reference/spectrum48k.md`, public API docs and `docs/TESTING.md` with verified identity/ABI/cleanup and approved instant fidelity limits, distinguishing current support from configuration sketches; run the documented ignored ROM comparison tests and record executed versus unavailable checks honestly.

## 5. Session commands, bounded imports and pacing

- [x] 5.1 Add failing session/file-helper tests for insert/play/stop/rewind/select/mode/status, coherent metadata/progress, insertion without CPU resume, invalid-command non-mutation, oversized/growing or unreadable files, snapshot transport reset and accelerated pause/shutdown; verify the new command behavior is the source of failure.
- [x] 5.2 Extend existing typed commands/replies, published status and path-aware bounded TAP file helpers; add accelerated deadline selection/rebasing through the existing bounded worker loop and discard unused accelerated speaker events. Verify `cargo test -p spectacular-control` covers normal pacing restoration after stop/end/restore, frame publication and command processing without sleep-based speed assertions or a second worker thread.
- [x] 5.3 Document executable headless command examples, resource limits, paused-CPU transport behavior, mode/pacing/fallback and temporary audio-event policy in `docs/ARCHITECTURE.md` and `docs/TESTING.md`; verify examples use the actual APIs and no core filesystem access was added.

## 6. GUI file routes and tape panel

- [x] 6.1 Add failing GUI/import tests for case-insensitive binary TAP dialog/drop routing, cancellation and path-aware structural errors preserving prior media/program; retain listing/snapshot tests and verify only the new TAP behavior fails initially.
- [x] 6.2 Extend the current dispatcher and software-rendered GUI with block metadata/checksum warnings, mode/phase/progress, Play/Stop/Rewind and block selection; verify GUI-state tests cover command results, stopped-on-insert, no implicit CPU resume, disabled mode changes while playing and end-of-tape controls, and keep the legacy frontend compiling with `cargo test -p spectacular-gui`.
- [x] 6.3 Document tape controls, explicit Play plus machine Resume, supported formats and instant limitations in `docs/TESTING.md`; verify native Windows open/drop/cancel/error and transport actions, and confirm retained BASIC listing, snapshot export/reload and debugger workflows without claiming unexecuted platform checks.

## 7. Real ROM and milestone integration acceptance

- [x] 7.1 Add a project-authored BASIC/SCREEN$/completion TAP fixture generated in test code and ignored licensed-ROM integration tests using existing keyboard and deck APIs; verify `LOAD ""` completes with expected RAM and actual completion output in all three modes, instant completes in fewer emulated T-states than the independently calculated full pulse duration, and realtime/accelerated show intermediate partial-screen and real border-stripe frames.
- [x] 7.2 Add and run an ignored `z80doc.tap` machine harness using actual tape/ROM loading and test-only executed-output collection through existing debugger facilities; require the suite header and `Result: all tests passed.` with no `FAILED`, report bounded-execution timeouts, and record ROM/tape hashes, fixture source/version and exact command/output in `docs/TESTING.md` without bundling or bypass-loading the oracle.
- [x] 7.3 Run `cargo fmt --all -- --check`, `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and existing ignored CPU/ROM/oracle tests; record commands, counts and exclusions in `docs/TESTING.md`, preserving oracle expectations and reporting unavailable checks or pre-existing failures rather than silently skipping them.
- [x] 7.4 Demonstrate the authored sample in the Windows GUI for all three modes, including visibly progressive screen/border loading in both pulse modes and responsive Stop/Pause/Rewind; review all three deltas against automated/manual evidence and tick M7 in `docs/BUILD_ORDER.md` only after every required acceptance check passes, without starting M8.
