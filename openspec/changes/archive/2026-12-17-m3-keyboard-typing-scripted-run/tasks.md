# Tasks

## 1. Keyboard Matrix

- [x] 1.1 Add the public `Key` type and 8x5 active-low keyboard matrix, route port 0xFE reads through the existing bus, and document the API; verify single-key, multiple-row, and unpressed reads with `cargo test -p spectacular-core`.

## 2. Frame-Based Typing

- [x] 2.1 Add the deterministic frame-based typing queue and text-to-key mapping for shifts, symbols, ENTER, and BASIC keyword entry; document queue timing and verify key chords, hold/gap behavior, newline, and `PRINT`/`RUN` entry with `cargo test -p spectacular-core`.
- [x] 2.2 Detect when the 48K ROM requests keyboard input and expose readiness to clients; verify the request is absent during startup and raised at the BASIC prompt with focused core tests.

## 3. Scripted CLI Run

- [x] 3.1 Add `spectacular run --type <text>`, decode literal `\n` escapes as ENTER, and wait for ROM keyboard readiness before routing input through the core queue; update CLI help/docs and verify argument parsing and readiness handling with `cargo test -p spectacular-cli`.
- [x] 3.2 Store the licensed-ROM M3 screenshot as a reference PNG, confirm it shows `HI`, and verify two 300-frame runs match the reference pixel for pixel; run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`, then mark M3 complete in `docs/BUILD_ORDER.md` only if all acceptance checks pass.
