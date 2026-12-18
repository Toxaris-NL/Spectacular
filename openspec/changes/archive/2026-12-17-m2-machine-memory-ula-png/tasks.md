# Tasks

## 1. 48K Machine and Memory

- [x] 1.1 Add the 16 KiB ROM and 48 KiB RAM map in `spectacular-core`; verify CPU writes cannot change ROM and boundary reads/writes at 0x4000 and 0xFFFF pass focused memory tests.
- [x] 1.2 Add the 48K machine integration over the existing CPU and `Bus`; verify a hand-built program placed in RAM executes correctly without bypassing bus memory access.

## 2. Frame Timing and ULA

- [x] 2.1 Cross-check the 32-T-state frame-start INT pulse against Fuse and record the verified reference; if Fuse contradicts the expected duration or evidence is unavailable, stop and resolve the requirement before implementing that duration.
- [x] 2.2 Implement scheduled 69,888-T-state frame boundaries and the verified interrupt pulse; test frame-start timing, instruction-boundary overshoot, and repeated `run_frame` calls for cumulative drift.
- [x] 2.3 Implement the deterministic 48K framebuffer, bitmap/attribute mapping, border raster changes, palette, and 16-frame flash; add pixel tests for screen data, bright/flash attributes, and mid-frame border changes.
- [x] 2.4 Implement port 0xFE border, MIC, and speaker outputs; test output levels and timestamped speaker transitions through the machine bus.

## 3. ROM Configuration and Headless CLI

- [x] 3.1 Load the configured 48K ROM in the client layer, support `--rom` override, and reject missing or non-16-KiB images with clear path-specific errors; test config selection, override precedence, and invalid sizes.
- [x] 3.2 Implement `spectacular run --rom <file> --frames <count> --screenshot <path>`; test frame execution and PNG creation without opening a window, and document the command and ROM prerequisite in `docs/TESTING.md`.
- [x] 3.3 Add the pixel-exact boot-screen golden test using a locally supplied, licensed ROM; verify the copyright text and PNG match. The M2 acceptance remains pending until this ROM-dependent check is run.

## 4. M2 Acceptance

- [x] 4.1 Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, the hand-built RAM program, the frame/interrupt checks, and the boot-screen golden test; update the M2 checkbox in `docs/BUILD_ORDER.md` only after all acceptance checks pass.
