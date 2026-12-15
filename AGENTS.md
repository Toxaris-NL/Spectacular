# AGENTS.md: rules for coding agents working on Spectacular

Spectacular is a ZX Spectrum emulator in Rust. It is **headless-first**: the emulation core has no
window, audio device, file dialogs or threads. The GUI, the CLI and the remote-control API are
clients of the same core.

Read this file fully before every task. Then read the relevant spec in `openspec/specs/` and the
milestone in `docs/BUILD_ORDER.md`.

## Source-of-truth documents

| Need | Read |
|---|---|
| What to build next, acceptance tests | `docs/BUILD_ORDER.md` |
| Crate layout, threading, data flow | `docs/ARCHITECTURE.md` |
| Behaviour requirements per capability | `openspec/specs/<capability>/spec.md` |
| Z80, 48K hardware, ROM routines, file formats | `docs/reference/*.md` |
| How tests are run and what the oracles are | `docs/TESTING.md` |
| ROM files and licensing | `docs/ROMS.md` and `roms/README.md` |
| Spec-driven workflow | `docs/WORKFLOW.md` |

If reference docs and your memory disagree, the reference docs win. If a reference doc is wrong
(it was written from memory and flagged "verify" in places), fix the doc in the same change and say so.

## Hard rules

1. **No I/O in `spectacular-core`.** No files, sockets, threads, clocks, randomness, `println!`.
   The core is deterministic: same inputs give the same frames, byte for byte.
2. **No `unsafe`** anywhere (workspace lint forbids it).
3. **All CPU memory and port access goes through the `Bus` trait**, including internal cycles
   (`tick`) and the contention hook (`contend`), even while contention is not implemented.
   Never let the CPU touch memory directly.
4. **Debugger access uses `peek`/`poke`**, which never advance T-states, trigger contention,
   fire watchpoints or call port handlers. Bus `read`/`write` are for the CPU only.
5. **Decode the Z80 by bit fields** (x/y/z/p/q, see `docs/reference/z80.md`). Do not hand-write
   256-arm `match` blocks per prefix. Share the decode tables with the disassembler.
6. **Parsers are defensive.** Formats (`TAP`, `TZX`, `SNA`, `Z80`, `SCR`) are untrusted input:
   no panics, no unchecked indexing, no unbounded allocation from length fields. Return typed errors.
7. **Tests first, and never weaken a test to get green.** A milestone is done only when its
   acceptance tests in `docs/BUILD_ORDER.md` pass. If a test seems wrong, say so and ask.
8. **Small changes.** One capability per change, one milestone at a time. Do not start the next
   milestone unprompted. Do not refactor unrelated code.
9. **No new dependencies without a reason.** The core and formats crates stay (nearly)
   dependency-free. Allowed per crate are listed in `docs/ARCHITECTURE.md`. Pin to the latest
   stable version at the time of adding. Do not add a dependency to save ten lines.
10. **Do not commit the original Sinclair ROM**, test suites or downloaded tools.

## Conventions

- Rust 2021, `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings` must be clean.
- Errors: typed enums with `thiserror`-style manual impls in core/formats (no `anyhow` in libs);
  `anyhow` is acceptable in binaries.
- Public types in the core are documented. State structs derive `Clone` (snapshots rely on it)
  and `Debug`; give them `PartialEq` where tests compare them.
- Time is measured in **T-states** (`u64` absolute counter in `Machine`, `u32` within a frame).
- Endianness: Z80 and Spectrum data are little-endian. Use `u16::from_le_bytes`; never hand-roll shifts
  that hide the byte order.
- Names: `spectacular-*` crates, binary `spectacular`, config file `spectacular.toml`.
- Windows is the primary dev machine, Linux and Raspberry Pi (ARM64) must keep working. Use
  `std::path`, never hard-code separators or assume case-sensitive paths.

## Commands

```
cargo build --workspace
cargo test --workspace                       # fast tests only
cargo test --workspace -- --ignored          # slow oracle tests (zexall, SingleStepTests, ...)
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
scripts/fetch-testdata.sh   |   scripts/fetch-testdata.ps1     # download oracles/tools
```

Slow oracle tests are marked `#[ignore]` and documented in `docs/TESTING.md`. Run them before
declaring a CPU-related milestone done and paste the summary in your final message.

## Definition of done (every change)

- [ ] Spec requirements for this change are implemented and have tests
- [ ] Acceptance tests of the milestone pass (list which ones you ran)
- [ ] fmt, clippy, `cargo test --workspace` are clean
- [ ] Docs updated (`BUILD_ORDER.md` checkbox, reference doc fixes, spec updates if behaviour changed)
- [ ] Summary states what was done, what was NOT done, and anything uncertain

## When uncertain

Prefer asking over guessing for: timing numbers, undocumented-instruction behaviour, file format
fields flagged "verify". For Z80 behaviour the SingleStepTests data is the oracle. For
hardware timing use `docs/reference/spectrum48k.md` and cross-check with the Fuse tests. For ROM
addresses, verify against the real ROM disassembly (the ROM is in `roms/`).
