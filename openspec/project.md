# Project context: Spectacular

ZX Spectrum emulator in Rust. Headless-first: the core has no I/O; GUI, CLI and remote API are clients of one command interface.

## Goals
48K first (128K later). Accurate Z80 including undocumented behaviour. Debugger. Formats: read z80/sna/tap/tzx, write z80/sna/tap/scr.
Tape loading visible on screen. Keyboard and joysticks (Kempston, Sinclair 1/2, Cursor). Scripted input and output capture (text, SCR, PNG, JPG, GIF, OCR).

## Constraints
- Rust 2021, workspace `crates/spectacular-*`. See `AGENTS.md` (rules), `docs/ARCHITECTURE.md`, `docs/BUILD_ORDER.md`.
- Core: deterministic, no I/O, no threads, no unsafe.
- Platforms: Windows (primary dev), Linux, macOS, Raspberry Pi ARM64. GUI is native (egui), not browser.
- Time unit is the T-state.

## Conventions for specs
- Capability folders under `openspec/specs/<capability>/spec.md`.
- Requirements use SHALL. Every requirement has at least one scenario in WHEN/THEN form.
- Specs describe observable behaviour, not implementation structure. Numbers that are uncertain are marked (verify) and resolved by tests.

## Capabilities
cpu, bus-timing, memory-map, ula-video, keyboard, joystick, audio-beeper, tape-deck, fmt-tap, fmt-tzx, fmt-sna, fmt-z80,
debugger, control-api, text-io, gui, config.
