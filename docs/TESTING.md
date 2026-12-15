# Testing

## Layers

| Layer | What | How |
|---|---|---|
| Unit | small pure logic (flags, address maths, parsers) | `cargo test` (fast, always on) |
| Oracle (slow) | CPU and machine correctness against reference data | `cargo test -- --ignored` |
| Golden | rendered frames and text vs stored references | `cargo test` with reference files in `crates/*/tests/golden/` |
| Fuzz-ish | parsers must not panic on random/truncated input | property tests, small generated corpora |

Slow tests are `#[ignore]` with a reason string so `cargo test` stays fast. `[profile.test]` uses opt-level 3 so zexall finishes in reasonable time.

## Oracles

### SingleStepTests/z80 (`testdata/singlesteptests/v1/*.json`)

Each file holds 1000 tests for one opcode (file names like `00.json`, `cb 33.json`, `dd cb __ 06.json`-style names; list the folder to confirm).
A test gives initial CPU and RAM state, final state, and a `cycles` list of bus states per T-state (`[address, data, "r-m"...]`), plus I/O `ports`.
Notes:
- Registers include `wz`, `q`, `iff1`, `iff2`, `im`, `ei`, `p`. Your CPU model needs them to match.
- RAM is sparse: `[[addr, value], ...]`. Everything else reads as zero in the harness's flat memory.
- Check final registers, final RAM, and the cycle sequence. Start with registers and RAM; add cycles when M1 timing is in.
- Read the upstream README for the options the data was generated with (simplified memory access cycles, wait-state address handling).

### zexdoc / zexall (`testdata/zex/*.com`)

CP/M programs loaded at 0x0100. Harness: flat 64K memory, trap at 0x0005 (BDOS): function 2 prints register E, function 9 prints the `$`-terminated
string at DE; warm boot (jump to 0x0000) ends the run. `zexdoc` covers documented flags only; `zexall` includes undocumented flags. Expect minutes of runtime.
Each test prints `OK` or `ERROR` with CRCs. All must be OK.

### z80test (`testdata/z80test/*.tap`)

Runs in the machine (needs M2-M7 or a forced load). `z80full` (all flags + registers), `z80doc`, `z80flags`, `z80docflags`, `z80ccf`, `z80memptr`.
The readme next to the taps explains what each tests. Goal: `z80full` and `z80ccf` fully OK.

### Fuse (`testdata/fuse/tests.in`, `tests.expected`)

Text format: per test, initial registers, memory chunks, and expected final state and bus events. Good cross-check for contention-aware timing.

### ROM boot reference

A reference PNG of the 48K boot screen is generated at M2 and stored as a golden file. Review it visually the first time; later changes must be deliberate.

## Tools

- **z88dk** (`scripts/fetch-testdata -z88dk`): `zcc` / `z80asm` build small test programs for `testdata/samples/`; `appmake` creates TAP/TZX;
  `z88dk-ticks` and `z88dk-dis` can cross-check execution and disassembly. After extraction add `tools/z88dk/bin` to PATH and set
  `ZCCCFG` to `tools/z88dk/lib/config`.
- **Other emulators** (Fuse, FUSE-compatible tools, MAME) for manual comparison of snapshots and screens.

## Writing golden tests

Store reference files under `tests/golden/`. Compare pixels exactly. When a golden changes on purpose, regenerate it with an
explicit env var (`SPECTACULAR_UPDATE_GOLDEN=1`) and say so in the change summary. Never regenerate to make a failing test pass without understanding why.

## CI

GitHub Actions matrix: `windows-latest`, `ubuntu-latest` (add `macos-latest` and an ARM64 runner later). Jobs: fmt, clippy `-D warnings`, `cargo test --workspace`.
Oracle tests run on demand (workflow dispatch) since the data is large.
