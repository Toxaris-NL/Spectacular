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

## M7 TAP loading

`cargo test -p spectacular-formats` includes four TAP tests using handcrafted length prefixes,
all four standard header types and independent register-sized field values. They verify binary
names, arbitrary flags, retained checksum errors, empty media, malformed/trailing data, generated
malformed inputs and both sides of the 16 MiB / 4,096-block limits. No downloaded tape or ROM
is needed for these fast tests. The public parser is `spectacular_core::formats::tap::read`
(or `spectacular_formats::tap::read`); only fully validated structural data is returned.
TAP writing remains M10. Integration acceptance and fidelity limits are recorded below.

`cargo test -p spectacular-core --test tape` independently checks both pilot counts, every
sync/data half-pulse (MSB first, including checksum), and the final-edge settling interval
(1 ms retained level, then 999 ms low within the one-second pause). It checks exact boundaries,
arbitrary advancement chunks across blocks, stop/resume/rewind/selection, empty/end-of-tape
errors and rejection of mode changes while playing. No ROM or host timing is used.

`cargo test -p spectacular-core --test tape_machine` executes IN across an EAR edge,
combines selected keyboard rows, checks odd/idle ports, and accounts for memory, internal
and I/O cycles in both normal and debugger execution. Debugger peeks/pokes, inspection and
zero-step batches leave tape time unchanged; stopped tape remains frozen while CPU runs.
Capture and both portable encoders leave the complete machine unchanged. Failed restore
is transactional; successful restore preserves media/mode and stops at block zero.

Fast core tests also assert non-mutating declined eligibility and that successful instant
VERIFY performs no bus writes, including writes of identical values.

Licensed-ROM comparison, executed on Windows during M7 implementation:

```text
cargo test -p spectacular-core --test tape_rom -- --include-ignored --nocapture
5 passed; 0 failed (four normally ignored licensed-ROM tests and one fast unknown-ROM test)
```

The reference is `roms/spec48.rom`, exactly 16,384 bytes, SHA-256
`D55DAA439B673B0E3F5897F99AC37ECB45F974D1862B4DADB85DEC34AF99CB42`.
Tests use authored blocks and actual ROM setup/cleanup, not a bundled ROM. LOAD and VERIFY
compare explicit RAM/IX/DE/carry/SP/border/IFF results with real pulse loading, both when
Play precedes the call and when pressed at the wait point. Assisted calls must finish in
under 1,000 emulated T-states after that point, so fallback-only implementations fail.
They consume exactly one block. Modified ROMs (including a change outside the loader),
unknown ROMs, BREAK and stopped media decline; bad flag/checksum/length, unequal VERIFY
and ROM-overlapping/wrapping destinations follow the same actual pulse-driven ROM outcome
and time as realtime mode. Debugger single-step/step-over, trace, bus watchpoints,
entry/wait/return PC breakpoints and a pending IM1 interrupt are exercised.

`cargo test -p spectacular-control` covers the typed tape commands, coherent metadata/status,
stopped insertion without CPU resume, invalid-command non-mutation, snapshot policy and
preserved debugger targets. File tests cover malformed, oversized and missing files with path
diagnostics and preservation of prior media/program. A deliberately endless reader proves that
growing input cannot exceed the limit plus one byte. Deterministic pacing-policy/deadline tests
cover realtime/instant, accelerated play, stop/end/pause/restore and transition rebasing without
sleep-based speed assertions. A running accelerated session publishes frames and accepts
Pause and Shutdown. During implementation: 39 control unit tests and three tape integration
tests passed; four CPU oracles remained ignored in that targeted command. Clippy passed with
an existing Cargo manifest warning for the unused `spectacular-text` dependency.

Headless example using the implemented APIs (supply a legally obtained ROM and TAP path):

```rust
use spectacular_control::session::{Command, Session};
use spectacular_core::tape::LoadMode;
use std::{error::Error, path::Path};

fn start_tape(rom: [u8; 0x4000], path: &Path) -> Result<Session, Box<dyn Error>> {
    let session = Session::spawn(rom)?;
    session.load_tape(path)?; // validated outside the worker; inserted stopped
    session.command(Command::SetTapeMode(LoadMode::Realtime))?;
    session.command(Command::PlayTape)?;
    session.command(Command::Resume)?; // separate from Play
    Ok(session)
}
```

The ROM must receive `LOAD ""` through the keyboard; insertion does not type it automatically.
Use `Command::GetTape` for `Reply::Tape` metadata, and `Session::snapshot()?.tape` for cheap
progress. Stop retains position; Rewind and valid selection stop at a pilot start. Pausing the
CPU freezes tape time even if transport still says Playing. Resume does not rewind. Accelerated
mode changes host pacing only; instant assists only eligible original-ROM calls and otherwise
uses realtime pulses. Discarding unused accelerated speaker events is temporary until M8.

The default GUI's Open file / Ctrl+O and drop routes accept case-insensitive `.tap` alongside
`.txt` / `.sna` / `.z80`. Insertion is stopped and does not reset or resume the program.
The tape panel below the display shows mode/transport, phase, raw-byte position and block
T-state progress. Scroll the block list for header type/name/length/parameters or raw sizes;
nonprintable name bytes are escaped and bad checksums warned, not repaired.

Enter `LOAD ""` on the Spectrum (J in keyword mode produces LOAD), choose a mode while stopped,
then Play. Press Run separately if the CPU is paused. Play after Stop resumes from the saved pulse;
Rewind and selecting a block stop at its pilot start. End-of-tape never wraps; rewind or
select before playing again. Realtime uses normal pacing; accelerated keeps the real pulses
and display updates without frame waits. Instant skips assisted blocks' progressive effects
and falls back to realtime pulses for unsupported loaders/transfers. It is not cycle-exact
debug stepping. Legacy GUI remains buildable but has no tape controls and reports that TAP
requires the default frontend.

GUI-state tests cover open/drop, cancel, malformed-input preservation, transport, modes,
selection, end/rewind, binary names and retained listing/snapshot/debugger behavior.

### Native Windows acceptance

After the user launched the built default GUI, desktop automation opened the exported authored
sample through the native file dialog and observed six blocks, Accelerated mode and Stopped
transport with zero elapsed tape time; the existing BASIC machine remained running. The panel
showed header metadata, mode/transport buttons and block/phase/progress.

The user confirmed the following native checks passed:

- Realtime and accelerated each finish with `M7 TAPE OK`, showing border stripes and a
  progressively drawn screen.
- Instant loads rapidly and reaches `M7 TAPE OK` (confirmed separately).
- Stop/Play, CPU Pause/Run and Rewind remain responsive.
- TAP drop, dialog cancellation and malformed-file errors preserve the existing state.
- BASIC listing import, snapshot save/reload and debugger workflows still work.

These are user-reported manual results, not automated pointer/keyboard verification.
Desktop automation could not reliably activate canvas-only buttons or deliver repeated
Spectrum keys; its native evidence is limited to the dialog import and observed panel state.
Linux runtime checks have not been performed.

### Real loading acceptance (automated)

```text
cargo test -p spectacular-core --test tape_loading authored_basic -- --ignored --nocapture
```

The test generates an authored six-block BASIC / code / SCREEN$ tape, boots the licensed ROM
and enters `LOAD ""` through the keyboard (five-frame holds/releases, so consecutive quotes
are distinct debounced keys). It checks all 6,912 screen bytes at the completion-code entry,
an executed code marker and executed `M7 TAPE OK` character output. In realtime and accelerated
modes, intermediate frames have a loaded screen prefix with an unfinished tail and actual
multicolor border pixels. Accelerated emulated timing must equal realtime. Instant must finish
in less than one quarter of the independently calculated full waveform duration and consume
all blocks; merely finishing before the unused final pause is not sufficient.

Executed Windows result:

```text
Realtime: completion, exact screen, partial=true, stripes=true; 235481001 T-states
Accelerated: completion, exact screen, partial=true, stripes=true; 235481001 T-states
Instant: completion, exact screen; 2289335 T-states
Full independently calculated waveform: 238274856 T-states
1 passed; 0 failed
```

Set `SPECTACULAR_TAPE_SAMPLE_OUT` to an output path in that command to export the authored
TAP for native checks; this is a test-only fixture export, not the M10 production TAP writer.

```text
cargo test -p spectacular-core --test tape_loading z80doc -- --ignored --nocapture
Z80 doc test
Result: all tests passed.
1479598849 emulated T-states including real TAP/ROM loading
1 passed; 0 failed
```

This uses local `testdata/z80test/z80doc.tap` from Patrik Rak's z80test release 1.2a
(local `changes.txt`: 2 December 2023), 14,390 bytes, SHA-256
`4B06CE9FD517FD5F5A86D4FF2EF05A3F0AB7ED20EB075B87B0623D42FBD3E4BD`.
Source: [raxoft/z80test](https://github.com/raxoft/z80test), local license/readme retained.
The ROM hash is recorded above. The harness pulse-loads through the actual deck/ROM in
accelerated mode, observes executed RST 0x10 output using PC breakpoints, and requires the
suite banner, terminal success and no `FAILED`. The unmodified suite's seven `scroll?` prompts
receive Y through the keyboard, released after five frames. Without those human-equivalent
answers the first harness attempt timed out at the ROM prompt; no CPU/oracle expectations
were changed. Execution has a 10,000,000,000-T-state deadline with PC/tape/output diagnostics.
There is no payload injection, snapshot bootstrap or patched success state.

### Final automated validation

Executed on Windows after M7 implementation:

```text
cargo fmt --all -- --check
cargo build --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
220 passed; 0 failed; 12 ignored
cargo test --workspace -- --ignored
12 passed; 0 failed
openspec validate m7-tap-loading --strict
Change 'm7-tap-loading' is valid
```

The slow run includes both licensed-ROM golden PNG tests, Fuse registers/memory/events,
SingleStepTests registers/RAM/per-cycle activity, complete zexdoc and zexall, authored tape
loading in all modes, the actual pulse-loaded z80doc suite, and four guarded-assist ROM tests.
Existing documented oracle exclusions remain unchanged; no new CPU exceptions or weakened
expectations were introduced. Cargo emits existing unused-dependency manifest warnings for
`spectacular-text` in control and `spectacular-core` in text; the requested Clippy command
completes successfully. Those unrelated manifests were not changed.

### Final M7 acceptance review

| Delta spec | Evidence |
|---|---|
| `fmt-tap` | Independent raw/header/checksum and malformed-input tests, exact resource boundaries and bounded host reads. |
| `tape-deck` | Independent pulse edges/transport tests, actual IN/bus timing, transactional snapshot policy, guarded-assist ROM comparisons, all-mode real-ROM loading and unmodified z80doc completion. |
| `gui` | Routing/state/control tests, observed native stopped insertion, and user-confirmed all-mode progressive loading, transport, file/error and retained workflows. |

M7 acceptance is complete with the instant fidelity limits and native evidence attribution
documented above. Linux runtime behavior remains unverified. No new dependencies, TAP writer,
TZX playback or audible output were added; M8 has not been started.

## M6 snapshots

The formats crate's `sna` tests use a handcrafted header and RAM image, not writer-generated
input, and check exact output header bytes:

```text
cargo test -p spectacular-formats
```

SNA files are exactly 49,179 bytes. Export stores PC in two bytes below SP in the exported
RAM only, leaving the source unchanged. Reload retains those PC bytes, increments saved SP
by two modulo 65,536, and restores both interrupt flip-flops from IFF2. Original SP=0 is
valid; original SP=0x4000/0x4001 cannot be exported because PC would overlap ROM. Saved
SP=0xFFFF is invalid on import. The tests cover these boundaries, every stored register,
border, invalid fields, truncation and rejection of extended non-48K SNA files.

Exactness means format-representable state, not equality of the complete emulator:
hidden CPU latches, timing absent from the format, input and debugger state are not encoded.
No private extensions or sidecars are used.

Z80 tests independently construct raw/compressed v1 and page-based v2/v3 images (23/54/55-byte
extensions). They check page order, exact registers including R's separate high bit, byte-12
compatibility, lone ED, ED-heavy/generated data, output bounds, terminators, truncation,
missing/duplicate/unknown pages and unsupported hardware. V3 writer tests inspect header/page
bytes independently and check both raw fallback and compression. Timing expectations cover both
ends of all four 17,472-T-state quarters, including frame phase 0 and 69,887.

Supported extended hardware is ordinary 48K and unpaged 48K+Interface 1/MGT configurations.
16K/128K/SamRam, active expansions/AY and additional page types are rejected with typed errors.
V3 preserves phase within a 69,888-T-state frame; v1/v2 have no frame phase. An absent phase
is written as frame start in v3. See [the format reference](reference/formats.md) for verified
offsets and version-specific mode numbers. Slice and file input limits are 256 KiB; decoded
RAM is always exactly 48K.

Core snapshot tests compare the complete machine before/after capture and both encoders.
Restore tests dirty hidden CPU/NMI state, keyboard/input queues, trace, frame state and ULA
outputs, then verify deterministic reset, preserved ROM/palette/border dimensions/breakpoints,
and immediate screen reconstruction. Invalid state leaves the complete machine unchanged.
A restored RAM program executes and changes the rendered screen on the next frame.

```text
cargo test -p spectacular-core
```

Loading resets WZ/Q/P, HALT, EI delay and NMI latch; stale input, trace entries and PC-hit
suppression are cleared. Trace capacity and user breakpoints remain. Beeper/MIC and raster
history reset; the screen is rebuilt from RAM. Absolute time starts at v3's saved frame phase
or zero; frame/FLASH count restarts at zero. These defaults do not inherit the previous program.

All clients use `Command::CaptureSnapshot` -> `Reply::Snapshot` and
`Command::RestoreSnapshot(snapshot)` -> `Reply::Completed`. Capture is one instruction-boundary
operation even while running, not separate register/memory reads. Successful restore publishes
a paused session before replying, cancels step-over/run-until and clears pending scripted text,
input errors and obsolete stop reasons. Failed restore leaves execution and input unchanged.
The published frame counter restarts at zero after load.

Host-side examples (import `Session` and `SnapshotFormat` from `spectacular_control::session`):
`session.save_snapshot("state.z80", SnapshotFormat::Z80)` and
`session.load_snapshot("state.sna", SnapshotFormat::Sna)`. Z80 export is always v3.
`read_snapshot_file(path, format)` is also available for clients that dispatch file types.
File reads consume at most 256 KiB plus one overflow-detection byte before decoding, even if a
file changes size. Filesystem/codec errors identify the path. Saving does not pause or push PC
onto the live stack; encoding and disk I/O occur outside the worker/core.

`cargo test -p spectacular-control` covers coherent running captures, paused publication, target
cancellation, pending-input/trace cleanup, invalid restore, both file exports/imports, oversized
and unreadable input, invalid SNA stack export and unwritable destinations. CPU oracle tests
remain ignored unless explicitly requested.

The default GUI's Open file button or Ctrl+O accepts `.txt`, `.sna` and `.z80`; snapshot drops
use the same dispatcher. Successful snapshot loads remain paused. Run explicitly to continue.
In the scrollable debugger's Portable snapshots section, Save Z80 v3 (preferred) or Save SNA
opens a destination dialog. SNA's stack/IFF warning is shown beside these controls; neither
format saves hidden internal state. Cancellation does nothing; errors appear in the debugger,
and a Saved status appears only after the write succeeds. Existing listing input and raw/hex
dump controls are retained.

M6 automated validation on Windows (2026-12-18): `cargo fmt --all -- --check`,
`cargo build --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, and
`cargo test --workspace` passed: 197 fast tests, six ignored oracle/golden tests not run.
Existing Cargo manifest warnings about unused dependencies in control/text remain unchanged.
No CPU execution implementation changed. Linux runtime behavior was not verified for M6.

Native validation on Windows: after the user launched the app from the repository, Ctrl+O
and the native file dialog loaded a synthetic Z80 v3 image paused at PC=0x8000, SP=0xFF00,
frame count zero, with the expected cyan border and reconstructed screen. The user confirmed
Open/Run/Pause, both snapshot exports and reloading the exports. Register/disassembly refresh
and the error/cancellation state paths also pass GUI-state tests. Desktop background clicks
did not activate canvas-only buttons; those checks rely on the user's confirmation, not
automated pointer actions. After a three-byte invalid Z80 file was submitted through the native
dialog, the user confirmed the truncated-file error was visible, the screen was preserved,
and canceling Open left the state unchanged. The unwritable-export error is verified by the
GUI-state test, not a native dialog check. Existing listing-import and raw/hex-dump tests pass;
the native display and debugger use software rendering.

The existing local `testdata/speccysnake.z80` is 7,621 bytes, SHA-256
`213BE58AB5A863D27D17930079B46AA87ABC0856CC17FB5EE5B100AD789951B0`.
Its v3 header declares hardware mode 6 (128K+MGT), outside M6's 48K support.
The user confirmed the local game files were legally obtained; SpeccySnake's specific source/license
is unknown. It is not accepted as the known-game fixture and was not copied or modified.

Known-game acceptance on Windows (2026-12-18): the user supplied `testdata/Freddy.z80`
(Freddy) from the [IF Archive Spectrum games collection](https://www.ifarchive.org/indexes/if-archive/games/spectrum/)
and confirmed it loads and advances after explicitly pressing Run in Spectacular. This is
user-observed execution, not an automated gameplay check. The file is 9,495 bytes, Z80 v2
(23-byte extension), hardware mode 0 (48K), SHA-256
`D97C7780472FB20D26DBE38E954080F77FAD89D9F445CB84C27F13F942C53DE7`.
It remains outside version control. The user confirmed legal acquisition; a redistribution
license was not independently verified, and the fixture is not bundled.

Interoperability acceptance (2026-12-18): the user tested both exported SNA and Z80 v3 files
in Fuse on Windows and confirmed that both display correctly and resume execution. The user
described Fuse as the latest version; its exact version number was not recorded. This is a
user-reported manual check, not automated evidence or an independent register-by-register
comparison. Encoded register equality is covered by the automated codec tests above; the
documented SNA stack/IFF effects and omitted internal state still apply.

Final M6 acceptance review (2026-12-18):

| Delta spec | Evidence |
|---|---|
| `fmt-sna` | Independent layout/stack/validation tests, representable-state round trips, and manual Fuse import/resume. |
| `fmt-z80` | Independent version/page/RLE/timing tests, generated-data round trips, Freddy execution, and manual Fuse v3 import/resume. |
| `debugger` | Core/session tests for coherent capture, transactional restoration, deterministic resets and file errors; native export checks. |
| `gui` | Import/drop/cancellation/error and retained-workflow tests, plus user-confirmed native load/run/save/reload and malformed-input checks. |

M6 acceptance is complete with the standard-format limitations documented above. Strict
OpenSpec validation passed. No 128K support, private full-state format, tape support or M7 work
was added. Exact Fuse version and Linux runtime validation remain unrecorded.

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
Press Ctrl+O to open a `.tap` tape, `.sna`/`.z80` snapshot or UTF-8 `.txt` BASIC listing.
Listings accept LF or CRLF endings; a final line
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
SNA/Z80 snapshot handling is described in [M6 snapshots](#m6-snapshots).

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
