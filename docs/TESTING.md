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

Fetch the Fuse vectors with `pwsh -File scripts/fetch-testdata.ps1` on Windows or
`scripts/fetch-testdata.sh` on Linux/macOS, then run:

```text
cargo test -p spectacular-control --test fuse -- --ignored
```

To run one case, set `SPECTACULAR_FUSE_CASE` to its name (for example, `10`) before the same command.

The runner excludes one event for each Fuse test that uses its contention-only model of a
not-taken relative branch: cases `10` (`DJNZ`), `20_2` (`JR NZ,e`), `28_1` (`JR Z,e`),
`30_2` (`JR NC,e`), and `38_1` (`JR C,e`). In these cases Spectacular records the displacement-byte
read while Fuse records only the corresponding contention cycle and advances PC. Upstream Fuse's
`opcode_DJNZ` and `opcode_JR` implementations in
[`z80/z80.pl`](https://github.com/fuse-emulator/fuse/blob/master/z80/z80.pl) confirm this behavior.
The exclusions match only the specific read events in those cases; the CPU reads remain checked by
SingleStepTests.

For a final halted state, the runner compares PC after incrementing Fuse's expected value once.
Fuse stores PC on the HALT opcode (`opcode_HALT` decrements it), while Spectacular and
SingleStepTests expose the following instruction address. All other Fuse registers, events, memory,
and final T-state counts are compared.

For repeating `INIR`, `OTIR`, `INDR`, and `OTDR` cases, the runner compares A but not F when Fuse
repeats the instruction. Fuse's `inir_indr`/`otir_otdr` routines in `z80/z80.pl` use the
single-iteration flag formula and omit the repeat-specific flag behavior covered by SingleStepTests.
The runner also omits WZ comparison for those repeated cases: Fuse leaves WZ at BC+1/BC-1, while
SingleStepTests checks the repeating instruction's PC+1 value. The CPU remains unchanged; these
architectural flag and WZ behaviors are checked by the relevant SingleStepTests files.

For repeating `CPIR`/`CPDR`, only F bits 3 and 5 are omitted from comparison. Fuse retains these
bits from the compare result, while SingleStepTests verifies that they come from the rewound PC.
All other flag bits are still compared.

### ROM boot reference

The pixel-exact 48K boot reference is [`crates/spectacular-cli/tests/golden/boot.png`](../crates/spectacular-cli/tests/golden/boot.png).
It was reviewed visually and shows the Sinclair copyright line. The ignored golden test uses the
locally supplied, licensed ROM at `roms/spec48.rom`:

```text
cargo test -p spectacular-cli --test run licensed_rom_boot_screen_matches_the_golden_png -- --ignored
```

The original ROM is not tracked or bundled; supply a licensed copy before running this check.

Run the headless renderer with a licensed 16 KiB ROM:

```text
cargo run -p spectacular-cli -- run --rom roms/spec48.rom --frames 200 --screenshot out.png
```

The CLI writes a PNG without opening a window. `--rom` is optional when `[rom].rom48` is set in
`spectacular.toml`; without either, it looks for `roms/spec48.rom`. Relative configured paths are
resolved beside the config file, and the ROM must be exactly 16,384 bytes. The original Sinclair
ROM is not included in the repository; supply a ROM you are licensed to use.

### Scripted typing

The headless CLI can type through the keyboard matrix and interpret literal `\n` escapes as ENTER:

```text
cargo run -p spectacular-cli -- run --type '10 PRINT "HI"\nRUN\n' --frames 300 --screenshot out.png
```

Provide a valid licensed ROM with `--rom` or configure `[rom].rom48`. Repeating the same run with
the same ROM and options produces a pixel-identical screenshot. When `--type` is supplied, the CLI
waits for the ROM's keyboard-input request before typing; it reports an error if that request is not
reached within the requested frame count. With the licensed 48K ROM, the resulting screenshot must
match [`crates/spectacular-cli/tests/golden/typed_basic.png`](../crates/spectacular-cli/tests/golden/typed_basic.png)
pixel for pixel.

## Desktop GUI

Start the native window with:

```text
cargo run -p spectacular-gui
```

While the debugger frontend is being validated, the previous display-only software frontend
remains available as `cargo run -p spectacular-gui --bin spectacular-gui-legacy`. It does not
provide debugger panels.

The GUI loads the ROM from the local or platform `spectacular.toml` configuration, or falls back to
`roms/spec48.rom`. The framebuffer uses nearest-neighbour scaling and emulation runs independently
at 50 Hz. The workspace requires Rust 1.100.1 or later. Iced's tiny-skia renderer uses a CPU software
surface. Press
F2 to toggle aspect preservation, F3 to toggle the border, and F11 to toggle full screen.
Press Ctrl+O to open a UTF-8 `.txt` BASIC listing. Listings accept LF or CRLF endings; a final line
without a line ending is submitted with ENTER. Unsupported characters and malformed listings are
rejected before input is queued and reported in the debugger panel and log. In the default symbolic
keyboard mode, shifted punctuation uses the character produced by the host keyboard; for example,
typing `"` sends the Spectrum SYMBOL SHIFT+P chord. Positional mode maps physical key positions.

The current debugger panel shows the Z80 program counter (PC, the next instruction address) and
stack pointer (SP), both in hexadecimal, and the number of completed video frames since the session
started. While running, the register values are sampled separately from the frame counter, so they
are not an atomic snapshot. Pause stops execution, Step executes one instruction, and Run resumes
execution. Step over handles CALL, RST and DJNZ. Disassembly shows addresses, instruction bytes
and Z80 mnemonics around the sampled PC; `*` marks that PC and `?` marks an inferred preceding
instruction boundary. In Breakpoints and watchpoints, enter a hexadecimal address, optionally
enter a condition, cycle the type, and select Add / update; Remove deletes an installed entry.
Run until uses the same address field. The memory section reads up to 16 bytes at the selected
hexadecimal address and writes one hexadecimal byte, including while running. Writes to ROM
are rejected. Enter a register name and hexadecimal value to edit it; use `AF` to edit the flag
byte (the low byte), or an apostrophe for alternate pairs such as `HL'`. `I`, `R`, `IM`, `Q`,
`IFF1`, `IFF2`, `HALT`, `P`, and `EI_PENDING` are also editable; Boolean values are 0 or 1.
Single-register edits are applied atomically at an instruction boundary.

Conditions support decimal and `0x` hexadecimal literals, registers, `flag.C`-style flags,
`[address]` memory reads, comparisons, parentheses, and `NOT`, `AND`, `OR`. For example,
`A == 1 AND [0x4000] != 0`. PC conditions are evaluated before the instruction; watchpoint
conditions are evaluated after it. Invalid conditions are reported without changing the breakpoint.

Trace Enable / clear starts a fresh 256-instruction ring; Disable clears and disables it. Entries
show pre-instruction address and bytes and post-instruction registers, oldest first. To dump memory,
enter a start address and length in hexadecimal, choose Dump raw or Dump hex, and select a file.
Raw dumps contain bytes only; hex dumps use addressed rows. Errors are shown in the panel.
SNA/Z80 snapshot handling is deferred to M6.

M5 validation on Windows: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` passed.
The M5 changes do not alter the Z80 CPU execution or bus-timing implementation; the ignored CPU
oracle suites were not rerun. `cargo check --workspace --target x86_64-unknown-linux-gnu`
passed as a cross-compilation check, not a Linux runtime test.
On Windows, the user confirmed the breakpoint, step, running memory edit, resume, field focus,
register edit, trace, dump, conditional breakpoint, and BASIC listing workflows.
The user also reported a successful Linux workspace build and usable display and debugger in a
no-GPU environment; distribution, architecture, toolchain version, and GPU-check method were not
provided. Linux runtime behavior was not independently verified in this session.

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
