# Tasks

## 1. Machine, Memory, and ULA Verification

- [x] 1.1 Verify the 48K memory map, ROM protection, bus-based RAM program, frame schedule, interrupt pulse, ULA rendering, and port outputs with `cargo test -p spectacular-core`; fix only failures against the existing M2 specs.
- [x] 1.2 Verify configured ROM loading, `--rom` precedence, path errors, and ROM-size validation with `cargo test -p spectacular-control rom::tests`; fix only demonstrated gaps.

## 2. Headless CLI and Golden Verification

- [x] 2.1 Verify headless PNG creation and CLI argument handling with `cargo test -p spectacular-cli`; correct any failure against existing behavior.
- [x] 2.2 Run `cargo test -p spectacular-cli --test run -- --ignored` with the locally supplied licensed ROM and verify the boot screenshot matches the golden exactly and shows the copyright line.

## 3. Documentation and Workspace Acceptance

- [x] 3.1 Confirm `docs/TESTING.md` documents the working ROM and screenshot commands and `docs/BUILD_ORDER.md` marks M2 complete; update only if verification finds stale documentation.
- [x] 3.2 Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; resolve change-related failures and record the results.
