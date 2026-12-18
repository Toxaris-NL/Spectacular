# Tasks

## 1. Control Session

- [x] 1.1 Add a control-layer session worker that owns `Machine` and exchanges typed commands and latest-frame/input events with clients; test command delivery, frame publication, and shutdown with `cargo test -p spectacular-control`, and document the thread/data flow in `docs/ARCHITECTURE.md`.
- [x] 1.2 Pace frames at nominal 50 Hz outside the core, keep UI frame consumption from building a stale-frame backlog, and queue scripted text until ROM keyboard readiness; verify timing and readiness behavior with focused control-layer tests.

## 2. Configuration and Keyboard Mapping

- [x] 2.1 Extend the typed TOML configuration with symbolic-default and positional keyboard modes and explicit host-key overrides; test defaults, overrides, and invalid values with `cargo test -p spectacular-control`, and document the supported settings.
- [x] 2.2 Map host key-down/up events to Spectrum key chords, including Backspace, cursor arrows, and symbolic punctuation; test chord press/release and mode behavior with `cargo test -p spectacular-control`.

## 3. Desktop Window

- [x] 3.1 Replace the placeholder binary with a winit window and softbuffer CPU surface that displays the session framebuffer using nearest-neighbour scaling, aspect and border options, and full-screen mode; test presentation helpers, manually verify resize/full-screen behavior, and document GUI startup and controls in `docs/TESTING.md`.
- [x] 3.2 Route winit host key-down/up events through the configured mapping and session so BASIC can be entered interactively; verify with focused GUI/control tests and a licensed-ROM run showing a typed BASIC line.

## 4. File Opening

- [x] 4.1 Add an rfd dialog for TXT files only; normalize LF/CRLF in BASIC listings and queue them at ROM keyboard readiness with explicit errors and no partial input. Test the file/import paths with `cargo test -p spectacular-gui -p spectacular-control`, and document the supported file types in `docs/TESTING.md`. Defer SNA/Z80 handling to M6.

## 5. Integration Acceptance

- [x] 5.1 Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; verify a Windows workspace build, a Linux cross-target `cargo check`, and the M4 interactive BASIC, display, mapping, and file-open acceptance checks, then mark M4 complete in `docs/BUILD_ORDER.md` only if all checks pass.
