# Decisions and open questions

## Decided
- Rust, workspace of `spectacular-*` crates; core has no I/O (AGENTS.md).
- GUI: egui/eframe, native only. Audio `cpal`, gamepads `gilrs`, file dialogs `rfd`.
- Spec-driven development with OpenSpec-style specs; agent rules in AGENTS.md (Copilot reads `.github/copilot-instructions.md`).
- Test data lives in `testdata/` (data), downloaded tools in `tools/`, scripts in `scripts/`.
  zexdoc/zexall go in `testdata/zex/`.
- Default tape mode is `accelerated`, which keeps the loading screen visible.
- 48K first; 128K at M14.

## Open (decide before the milestone)
| Question | Needed by | Notes |
|---|---|---|
| OCR backend: `ocrs` (pure Rust) vs Tesseract bindings | M13 | Feature-gated either way; try `ocrs` first for easy Windows builds |
| Contention model granularity (per-access vs per-cycle) | M14 | Bus API already supports either |
| Palette defaults / CRT-style filters | M4 | Keep the palette configurable |
| Whether to ship OpenSE ROM in the repo | M2 | Check licence; see docs/ROMS.md |
| Auto-start (`LOAD ""`) behaviour on tape open | M7 | Config flag `tape.autostart` |
| Debugger expression syntax for conditions | M5 | Small grammar: registers, memory `[addr]`, comparison, `&&`, `||` |
| Symbol file format for the disassembler | M5 | Probably z88dk `.map` and a simple `name = addr` list |
