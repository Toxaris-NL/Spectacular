# Design

## Context

See [proposal.md](proposal.md) for motivation and the three [capability deltas](specs/) for behavior.

Observed implementation:

- Formats has a checked `Reader`, `FormatError` and snapshot codecs, but no TAP module.
- `MachineBus::tick` advances absolute T-states; `port_in` currently returns the keyboard result with EAR always high. ULA rendering already records timestamped border writes and renders current screen RAM.
- Ordinary execution, debugger execution and session frames share `Machine::execute_cpu_step`. The session already runs bounded debugger batches between command checks, publishes completed frames and owns host pacing.
- The default Iced frontend dispatches listing/snapshot opens and drops through `file_import` and `open_path`; the legacy frontend also matches the imported-file enum.
- Shared configuration currently supports ROM paths and keyboard mappings, not the trap configuration sketched in `docs/ROMS.md`. There is no existing tape or ROM-identity registry to reuse.

The user approved insertion stopped until explicit Play and a documented instant-load result contract rather than cycle-exact scratch registers. M6 work is still present in the worktree and must not be refactored or reverted.

## Goals / Non-Goals

**Goals**

- Small owned TAP data plus one deterministic pulse cursor, reused by every client.
- Independent pulse/layout expectations and real ROM loading tests, not mutually consistent parser/player assumptions.
- Fast loading that is narrowly guarded and can safely decline without altering the pending transfer.

**Non-Goals**

- A tape plugin hierarchy, precomputed pulse arrays, background tape thread, general scheduler, recorder or TZX interpreter.
- New configuration infrastructure, ROM patching, speculative OpenSE trap addresses, automatic keyboard injection on insertion or new production text-capture APIs.
- Changes to CPU instruction semantics, contention, audio output, TAP writing or private snapshot persistence.

## Decisions

### 1. Retain raw blocks and derive metadata

Add a small `tap` module in formats. A tape owns a vector of blocks; each block retains its complete raw flag/payload/checksum bytes. Header metadata and XOR validity are derived from those bytes, not independently mutable copies. Decode only conventional flag-zero, 19-byte headers with recognized types 0-3. Unknown types/flags remain raw blocks; checksum mismatch is a visible warning, not structural corruption.

Use the existing checked reader. Reject lengths below two, incomplete prefixes/bodies and trailing partial input. Empty input is a valid empty tape. Cap input at 16 MiB and block count at 4,096 in both parser and host import paths. Host reading follows M6's bounded `take(limit + 1)` pattern; do not rely solely on metadata when a file can grow.

This avoids a lenient-parser mode and supports deliberately bad-checksum tapes through the real loader. The existing future `fmt-tap` Write requirement remains for M10; test-only handcrafted fixtures do not require a production writer.

### 2. Stream pulse phases instead of expanding a tape

Add a focused core tape module containing transport/mode enums, typed errors, block metadata/status and a deck cursor. Keep state `Clone`, `Debug` and comparable like `Machine`.

The cursor tracks block, pilot/sync/data/pause phase, byte/bit/half-pulse, remaining T-states and current EAR level. An advance consumes all crossed boundaries, retaining any remainder; zero elapsed time does nothing. At normal CPU tick sizes this is a decrement and occasional phase transition, not per-T-state processing.

Start from low EAR; toggle after each completed pulse. Use the reference timings in the delta, MSB first, flag-dependent pilot counts, and transmit the checksum unchanged. Each block ends with a one-second pause: retain the final edge's level for 3,500 T-states, then switch low for the remaining 3,496,500. The user approved this correction during reference verification: immediately forcing low would erase the final checksum edge. TAP has no pause field, so this is a documented playback policy, not parsed metadata. Precompute only a block's total duration if needed for progress; never materialize every pulse.

Transport rules:

- Insert validated media stopped at block zero; leave RAM, registers and CPU run state untouched.
- Stop retains cursor and saved waveform state but exposes low EAR. Play restores that cursor; stopped machine time does not consume tape.
- Rewind and valid block selection stop at the relevant block's pilot start.
- End of tape stays stopped at the end until explicit rewind/selection.
- Default mode is accelerated. Change modes only while stopped; return a typed busy error otherwise.

No separate wall-clock position or playback thread is needed.

### 3. Integrate with the existing bus, not a second execution loop

Give `Machine` the deck and pass its mutable cursor into `MachineBus`. Advance it through `tick` so memory, I/O and internal CPU cycles all contribute. Compose only bit 6 of even-port keyboard reads; leave odd ports and all other bits unchanged. Debugger peeks/pokes do not advance it.

The intentional port-behavior change is idle EAR low: with no keys, ULA input becomes `0xBF` rather than the current hardcoded `0xFF`. Keyboard's standalone matrix API stays unchanged. Test this explicitly rather than weakening the keyboard tests. Upstream `z80doc` checks precisely this idle input.

Keep the existing ULA renderer. Its frame-by-frame RAM rendering is sufficient for progressive loading across frames; no subpixel raster-history redesign is required. Border stripes come from actual loader OUTs, never generated UI animation.

Portable capture leaves media/transport untouched. Successful SNA/Z80 restore preserves media and selected mode but stops/rewinds the deck; it cannot inherit unencoded tape progress. Validate first so failed restore does not change it.

### 4. Implement a guarded successful-transfer assist

Recognize the original Sinclair 48K ROM by a tested complete-ROM fingerprint and verified loader bytes, not PC alone. Use a compact dependency-free identity check; do not add a cryptographic package or configurable ROM registry. Unknown or modified ROMs, including unverified replacements, remain usable through pulses with no trap.

Verified against the actual local ROM and the annotated disassembly on 2026-12-18:

- LD-BYTES entry is `0x0556`. Entry takes A=flag, carry=LOAD versus VERIFY, IX=address and DE=count.
- Its setup saves the input AF in AF', disables interrupts and pushes cleanup address `0x053F`. The post-setup signal-wait point is `0x056B`; successful byte loading ultimately returns through `0x05E2`.
- `0x053F` is SA/LD-RET, which restores border from BORDCR, tests BREAK and enables interrupts before returning.
- Local reference ROM SHA-256 is `D55DAA439B673B0E3F5897F99AC37ECB45F974D1862B4DADB85DEC34AF99CB42`. This records provenance for local verification, not ROM content to bundle.

Place the decision in the common machine instruction-boundary path after PC-breakpoint checks. Let the real loader entry/setup instructions execute, then assist at the verified post-setup wait point `0x056B`, checking the genuine cleanup stack context and saved input AF'. Require that its RET NZ would not return and BREAK is not pressed. This also works when Play is pressed after the ROM has already started waiting. Assist only in instant mode with playback active, before the current block's data begins (its pilot may be partly played), when ROM identity, flag/checksum/exact requested payload length and destination/stack safety match. For VERIFY also require that all requested bytes already match. Decline during single stepping, tracing or bus watchpoints that need real accesses, or when an interrupt must be accepted first.

Perform all eligibility checks before mutation. Transfer through the machine bus, not debugger poke or direct CPU access to RAM. Preserve the genuine caller stack, set the documented success result and rejoin the verified final RET at `0x05E2`; execute that RET and `0x053F` cleanup normally to handle border, BREAK, interrupts and caller return. Do not build a second return-stack implementation or synthesize the whole loader's temporary CPU state. Advance only the assisted block, intentionally skipping its remaining pulse time/pause; continue at the next block or end of tape. Keep trap work bounded by one standard block.

Do not implement speculative fast-failure cases. Wrong flag/length/checksum, unequal VERIFY, blocks whose data has begun, ROM-overlapping/wrapping writes or unsafe stack contexts use normal ROM instructions and realtime pulses, preserving partial-load/error behavior. A stopped tape cannot be consumed by assistance.

Successful assist guarantees the documented RAM/VERIFY result, advanced IX, exhausted DE, carry success and safe cleanup/return. It does not claim matching R, WZ/Q, scratch pairs, all incidental flags, interrupt phase or pulse timing. Compare that contract with real ROM calls and independently specified expected results. Do not mask failures or invent a return address to make tests pass.

### 5. Extend existing commands, pacing and import paths

Add ordinary typed commands/replies for insert, play, stop, rewind, select block, set mode and inspect tape. Publish cheap transport/progress state with existing session snapshots; retrieve metadata through the same command boundary. Keep bytes and file I/O outside core and reject invalid media before replacing the deck.

In the worker, remove frame-deadline waiting only while CPU execution is running and an accelerated deck is playing. Keep rendering/publishing completed frames and checking commands between existing bounded batches. Realtime and instant fallback retain normal pacing. When acceleration ends, rebase the next deadline to now to avoid catch-up bursts or a stale wait. Do not force CPU resume or change debugger run targets when Play is pressed.

M8 has not implemented an audio output device. Drain/discard speaker transitions while running uncapped so temporary acceleration cannot build an unbounded unused event log; preserve ordinary speaker-event behavior outside that policy and document the future audio-mute requirement.

Extend `file_import` with a TAP variant and bounded binary reading. Reuse open/drop and native dialogs, error reporting and software rendering. Add a modest tape panel with mode selection, block summaries/checksum warnings, progress/phase and transport controls. Make the machine-paused state and instant limitations visible. Keep legacy enum matches compiling without building a second debugger/tape frontend.

### 6. Verify real loading and oracle completion

Fast tests cover handcrafted TAP headers and malformed input; exact pulse edges and MSB order; chunk-independent advancement; stop/resume/seek/end; keyboard/EAR composition; core/session transactional behavior; pacing transitions and responsive command processing; and GUI routing/controls.

Use a project-authored test fixture with a BASIC autoloader, a deterministic SCREEN$ block and a small program that reports completion. Generate its bytes in test code with independently asserted framing/checksums; no production writer or downloaded game fixture is necessary. Boot the licensed ROM, type `LOAD ""` through the existing keyboard path, explicitly Play and run. Check expected RAM and actual completion output in all modes. Also require the instant run to complete in fewer emulated T-states than the independently calculated full pulse duration, so a test that always falls back cannot pass as successful instant assistance. At deterministic intermediate emulated checkpoints in realtime and accelerated modes, assert partial screen loading and real multicolor border pixels before the final screen.

Slow ignored integration tests use locally supplied ROM/oracles. Load the real `testdata/z80test/z80doc.tap` through the deck and ROM, not snapshot restoration, direct payload injection or patched success state. Upstream `main.asm` reports `Result: all tests passed.`; its printer uses RST `0x10`. A test-only collector can use existing PC-breakpoint/register/step facilities at that entry to capture executed output, with bounded emulated execution and explicit failure/timeout diagnostics. Require the suite header and terminal success with no `FAILED` output, not just the presence of the success string in static RAM. Keep any result collector local to the harness, not a new text-IO feature.

Run the existing ignored CPU suites before completing M7 because bus/step integration changes. Record exact commands, counts and exclusions; do not relax CPU oracles. Demonstrate Windows GUI loading in all three modes with the authored sample, progressive display/stripes in the two pulse modes and responsive Stop/Pause/Rewind. Record unavailable Linux runtime checks separately. M7 remains unchecked until required evidence exists; do not start M8.

## Risks / Trade-offs

- **A PC-only trap corrupts replacement/custom loaders** -> Full ROM identity, verified entry/cleanup and pulse fallback without side effects.
- **Fast failure semantics are subtle** -> Assist only proven-success transfers; use the actual ROM for failures and unsupported cases.
- **Accelerated loading finishes between UI refreshes** -> Keep frame publication active, use a sufficiently long sample, verify intermediate emulated frames and manually confirm visible loading without adding a frame queue.
- **Bulk transfer conflicts with instruction debugging** -> Fall back whenever real instruction/bus observation is needed; do not fabricate trace entries.
- **Pulse timing bugs pass symmetric tests** -> Independent edge schedules, chunk-boundary tests and successful licensed-ROM loading.
- **Existing CPU tests expose a real pre-existing error** -> Report the failing oracle and seek guidance rather than special-casing the tape or weakening expectations.
- **Resource limits reject unusually large tapes** -> Publish the explicit limits and typed errors; no unbounded allocations or silent truncation.

## Migration Plan

Implementation adds parser/deck first, then bus/assist/session integration and GUI controls in tests-first increments. Update the format/hardware reference with verified facts, `ARCHITECTURE.md` with implemented behavior, `ROMS.md` to distinguish sketches from supported identity checks, and `TESTING.md` with commands and evidence. Keep M7 unchecked until its acceptance checks pass. No persisted configuration or private snapshot schema changes are required.

## References

- [Local formats](../../../docs/reference/formats.md), [48K hardware/loader](../../../docs/reference/spectrum48k.md), [ROM policy](../../../docs/ROMS.md).
- [World of Spectrum TAP layout](https://worldofspectrum.org/faq/reference/formats.htm).
- [TZX v1.20 mirrored standard](https://k1.spdns.de/Develop/Projects/zasm/Info/TZX%20format.html), Rules and standard-speed sections: pulse numbers and at least 1 ms settling before a low pause.
- [Annotated LD-BYTES](https://skoolkit.ca/disassemblies/rom/asm/1366.html) and [SA/LD-RET](https://skoolkit.ca/disassemblies/rom/asm/1343.html), cross-checked against the local ROM.
- [z80test driver](https://github.com/raxoft/z80test/blob/master/src/main.asm) and [printer](https://github.com/raxoft/z80test/blob/master/src/print.asm), plus the local release readme.
