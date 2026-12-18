# Tasks

## 1. Portable data and verified format facts

- [x] 1.1 Add the dependency-free portable snapshot value type in formats, documenting encoded fields and omissions; verify `cargo check -p spectacular-formats` and rustdoc builds.
- [x] 1.2 Verify the SNA/Z80 header offsets, version-specific 48K hardware modes, RLE rules and v3 timing conversion against the linked references; update the snapshot sections of `docs/reference/formats.md` with source links and explicit support boundaries, checking each fact used by the forthcoming fixtures.

## 2. SNA codec

- [x] 2.1 Write failing SNA tests with handcrafted header/RAM data: stack PC recovery, all stored register fields, IFF normalization, SP=0 export/wrap, ROM-overlapping pushes, saved SP=0xFFFF, invalid IM/border, short and extended files. Verify failures identify missing codec behavior rather than fixture errors.
- [x] 2.2 Implement checked 48K SNA read/write using the portable value and existing typed errors; verify exact 49,179-byte output, independent header-byte assertions, round-trip RAM with only the expected two overwritten bytes, and source-value immutability with `cargo test -p spectacular-formats`.
- [x] 2.3 Document SNA stack boundaries and fidelity in the codec API and `docs/TESTING.md`; verify the documented exceptions match the passing tests.

## 3. Z80 codec

- [x] 3.1 Write failing v1/v2/v3 and RLE tests from independent fixtures: compressed/raw v1, both v3 extension lengths, shuffled pages, literal/trailing ED, long runs, byte-12 compatibility, R high bit, PC=0 and malformed/truncated/duplicate/missing-page cases. Include version-specific accepted/rejected hardware modes; verify the cases fail for the intended missing behavior.
- [x] 3.2 Implement bounded Z80 reading and RLE, with exact output sizes, required pages and typed invalid/unsupported errors; verify `cargo test -p spectacular-formats` passes the reader tests, including malformed-input loops and the input-size cap without new test dependencies.
- [x] 3.3 Add failing independent v3 output/timing expectations, then implement the v3 writer with compressed/raw page selection; verify all encoded fields and RAM round-trip, exact header/page bytes, and phase values at 0, each quarter boundary and 69,887 using the formats tests.
- [x] 3.4 Document supported versions, hardware/page policy, compression and timing behavior in the public codec API and `docs/TESTING.md`; verify documentation matches the independently tested layouts.

## 4. Core capture and transactional restoration

- [x] 4.1 Add the allowed core-to-formats workspace dependency and tests before snapshot behavior: direct export leaves the complete machine unchanged, import preserves ROM/breakpoints, resets omitted state/input/trace, restores RAM/registers/border/phase and leaves errors transactional. Verify tests fail for missing behavior without altering existing CPU expectations.
- [x] 4.2 Implement coherent portable capture and validated restore with deterministic hidden-state/timeline initialization and a refreshed framebuffer, without CPU cycles, port handlers or watchpoint side effects; verify `cargo test -p spectacular-core` and a synthetic restored program that actually executes and changes the screen.
- [x] 4.3 Document capture/restore APIs and initialization/loss policy in `docs/ARCHITECTURE.md` and `docs/TESTING.md`; clarify the M6 exactness sentence in `docs/BUILD_ORDER.md` to the approved representable-state contract, leaving the milestone unchecked until acceptance evidence is complete. Verify tests cover each documented reset/preservation rule.

## 5. Session commands and file helpers

- [x] 5.1 Add failing session tests for coherent save while running, successful load leaving the session paused, cancellation of run-until/step-over, preservation of user breakpoints, input/trace cleanup and failed-load non-mutation; verify failures exercise the new command behavior.
- [x] 5.2 Implement typed capture/restore requests and replies plus path-aware host file helpers following memory dumps, with bounded reads and immutable-data encoding outside core; verify `cargo test -p spectacular-control`, including oversize/unreadable inputs, invalid SNA stack exports and unwritable destinations.
- [x] 5.3 Document the commands, paused-after-load policy, file limit and error behavior alongside existing session/debugger usage in `docs/TESTING.md`; verify documented load/save examples use the actual APIs and no core filesystem access was introduced.

## 6. GUI snapshot workflow

- [x] 6.1 Add failing import/GUI tests for case-insensitive SNA/Z80 dispatch, dialog/drop routing, binary-versus-text handling, error propagation and cancellation; retain existing `.txt` listing tests and verify only the new behavior fails initially.
- [x] 6.2 Extend existing open/drop and debugger export controls for SNA and Z80 v3, defaulting to Z80 and showing SNA limitations; verify GUI tests, legacy frontend compilation, and manual open -> inspect -> resume -> save actions with refreshed display/registers/disassembly.
- [x] 6.3 Document controls and fidelity guidance in `docs/TESTING.md`; verify visible errors for a malformed snapshot and unwritable destination and confirm `.txt` import, raw/hex dumps and software rendering still work.

## 7. Milestone integration acceptance

- [x] 7.1 Run `cargo fmt --all -- --check`, `cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`; record results in `docs/TESTING.md`, distinguishing ignored tests and any unavailable platform validation from executed checks.
- [x] 7.2 Load and run a legally obtained known-game snapshot kept outside version control; record title, source/license, hash, format and observable execution in `docs/TESTING.md`. Verify the display and program advance after explicit resume, not just successful parsing; leave this task pending if the fixture is unavailable.
- [x] 7.3 Open exported SNA and Z80 v3 files in another emulator; record emulator version, host and observed screen/register/resume results in `docs/TESTING.md`. Verify both formats, acknowledging documented fidelity limitations; leave this task pending if interoperability cannot be checked.
- [x] 7.4 Review acceptance against all four delta specs, the automated results and recorded manual evidence; check M6 in `docs/BUILD_ORDER.md` only when every required check has passed, and report any remaining limitations without starting M7.
