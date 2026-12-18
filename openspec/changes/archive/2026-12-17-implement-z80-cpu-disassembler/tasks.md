# Tasks

## 1. Register state, bus, and unprefixed instructions

- [x] 1.1 Add the CPU execution entry point and x/y/z/p/q decode structure over the existing register state, with concise Rustdoc for public CPU APIs; verify focused fetch/decode tests and `cargo doc -p spectacular-core --no-deps`.
- [x] 1.2 Implement unprefixed instructions and route all memory, port, contention, and internal-cycle activity through `Bus`; verify a recording bus checks access ordering and cycle counts and `cargo test -p spectacular-core` passes.

## 2. Prefixed instruction families

- [x] 2.1 Implement CB and ED instructions, including undocumented operations and duplicates; verify focused instruction tests and corresponding SingleStepTests cases for registers, memory, and bus cycles.
- [x] 2.2 Implement DD/FD substitution and ignored-prefix behavior, IXH/IXL/IYH/IYL, and DDCB/FDCB displacement and register-copy behavior; verify focused prefix tests and corresponding SingleStepTests cases.

## 3. Interrupts and hidden CPU state

- [x] 3.1 Implement IM 0/1/2, NMI, EI delay, HALT, and R-register behavior; verify interrupt acceptance, stack/vector behavior, and specified timing with focused tests and SingleStepTests cases.
- [x] 3.2 Implement WZ/MEMPTR and Q-dependent SCF/CCF behavior and audit flag bits 3 and 5; verify the focused hidden-state tests plus relevant `z80ccf`/SingleStepTests cases, correcting `docs/reference/z80.md` only for behavior verified to be inaccurate.

## 4. Shared disassembler

- [x] 4.1 Add disassembly using the same opcode decoding as execution, including prefixed instruction lengths and operands; verify prefixed and displacement cases against the CPU spec.
- [x] 4.2 Apply the canonical text format from the CPU spec and add tests for register casing, operand separators, memory operands, and immediate/address formatting; verify all disassembler tests pass and keep the spec as the authoritative format documentation.

## 5. Oracle harnesses and acceptance

- [x] 5.1 Add the SingleStepTests runner in `spectacular-control` integration-test support and compare all non-excluded `v1` cases for registers, RAM, and per-cycle bus activity; verify the full corpus passes or report missing oracle data as unavailable.
- [x] 5.2 Add the CP/M harness in the same test support for `zexdoc`/`zexall` BDOS calls 2 and 9 at `0x0005`, including return and warm-boot termination; verify both programs complete with every test reporting OK.
- [x] 5.3 Add the Fuse `tests.in/expected` runner in that test support and document oracle setup, exclusions, and commands in `docs/TESTING.md`; verify registers, memory, and events match across the available Fuse corpus.
- [x] 5.4 Run `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; verify all three complete cleanly and report any unavailable slow oracle separately.

## Workflow follow-up

- Run `z80test` `z80full` in the machine at M2; record its result there and do not tick M1 in `docs/BUILD_ORDER.md` until this acceptance criterion is met.
- Commit each numbered implementation step separately after its tests and documentation are complete.
