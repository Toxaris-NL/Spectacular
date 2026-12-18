# Design

## Context

See [proposal.md](proposal.md) for motivation and scope.

The formats crate currently provides a checked `Reader` and typed `FormatError`, but no snapshot codecs. Core owns the CPU, RAM, ULA, input and debugger. The session worker already serializes commands at instruction boundaries; its memory-dump helper performs file I/O outside core. The default Iced frontend has listing import, file dialogs and debugger dump actions to extend.

The permitted dependency direction is core -> formats, not formats -> core. Machine equality includes far more state than standard SNA or Z80 can encode. The user explicitly chose standard formats with documented limitations rather than a private full-state format.

## Goals / Non-Goals

**Goals**

- One small portable state representation shared by the two codecs.
- Coherent capture and transactional restoration without advancing the CPU or invoking bus watchpoints.
- Exact, independently checked format layouts and explicit initialization for omitted state.
- Reuse existing command, file-error and GUI patterns.

**Non-goals**

- Generic persistence traits, serializer frameworks, plugins, schema migrations or asynchronous job infrastructure.
- A second internal snapshot system, private extension chunks, sidecar state or rewind.
- Implementing the unrelated future tape/SCR functionality mentioned in existing broad requirements.

## Decisions

### 1. Put portable values and codecs in formats

Use an ordinary snapshot struct containing the encoded register pairs and alternates, IX/IY, PC/SP, I/R, IFF1/IFF2, IM, border, boxed fixed-size 48K RAM and optional frame phase. Derive comparison/debug/clone traits. This is format-neutral portable data, not a clone of core `Regs`: hidden latches must not appear accidentally serializable.

Add separate SNA and Z80 modules with direct read/write functions using `Reader` and `FormatError`. Core converts to/from this value type; no reverse dependency or callback adapter is required. Add only the allowed workspace formats dependency to core. Reject a generic format registry or third-party compression library: there are only two formats and Z80 RLE is small.

Bound snapshot file reads to 256 KiB, testing the limit before decoding. This comfortably exceeds the supported three RAM pages even with inefficient RLE while rejecting arbitrary oversized input. Check slice inputs too; allocate only fixed RAM/page output, never a length-field-sized output buffer. Host file reading must enforce the limit even if the file grows after metadata inspection.

### 2. Make fidelity an explicit projection

Round-trip assertions compare independently constructed portable state, not the entire `Machine`, and do not merely assert writer/reader agreement. Golden header bytes, page locations and handcrafted fixtures catch mutually consistent codec errors.

| State | SNA | Z80 v1/v2 | Z80 v3 |
|---|---|---|---|
| Main/alternate pairs, IX/IY, I/R, IM, PC/SP | Preserved through stack-PC convention | Preserved | Preserved |
| IFF1/IFF2 | Store IFF2; restore both from it | Preserved separately | Preserved separately |
| RAM | Two exported stack bytes replaced by PC | Preserved | Preserved |
| Border | Preserved | Preserved | Preserved |
| Frame T-state phase | Not stored | Not stored | Preserve standard timing fields |
| Hidden CPU, input, debugger, full ULA state | Not stored | Not stored | Not stored |

SNA export computes `SP.wrapping_sub(2)` and writes PC little-endian into the exported RAM only. Both byte addresses must be RAM. Original SP=0 is valid (exported SP=0xFFFE); original SP=0x4000 or 0x4001 is not. Import likewise requires both PC bytes in RAM, so saved SP=0xFFFF is invalid. Pop uses wrapping addition and does not erase the PC bytes. Never heuristically repair overwritten RAM.

Saving a halted CPU or one with hidden interrupt/latch state cannot preserve that condition exactly. Explain this with the other losses; do not infer HALT from memory bytes or execute a synthetic RETN. Source machine equality before/after a direct capture/export must hold, including these hidden fields.

### 3. Support standard 48K Z80 layouts, not other machines

Use the base header's nonzero PC for v1 and the extension-length field for v2/v3. Apply the documented byte-12 value-255 compatibility rule and reconstruct R's high bit separately.

Support ordinary 48K mode 0 and unpaged 48K configurations declared with Interface 1 (mode 1) or MGT (v3 mode 3), provided no expansion ROM is paged or additional device state is required. Reject 16K-modified, SamRam and 128K modes and active peripherals with `Unsupported`; validate version-specific mode meanings rather than sharing a misleading mode-number table. Do not treat metadata-only joystick/synchronization hints as different memory hardware.

Require exactly pages 8, 4 and 5 for extended snapshots, accepting any order. Reject unknown, duplicate or missing pages and malformed trailing blocks. Optional ROM/expansion pages are not implemented in M6 and must not silently replace the configured ROM.

RLE decoding receives an expected output size. Check run count, remaining source and output capacity before expansion. V1's final marker is distinct from a run; extended blocks use their declared length, not a terminator. Test lone ED followed by a run candidate and terminal ED explicitly.

The v3 writer uses a 54-byte extension, standard 48K mode and independent per-page compression, falling back to raw 0xFFFF pages when not smaller. For 48K timing, each quarter has 17,472 T-states. Convert the standard down-counter and rotating quarter index to/from phase in 0..69,888; test all quarter boundaries and the final T-state. The conversion and header offsets must be cross-checked against the references below and updated in the local reference document during implementation.

### 4. Restore without inheriting the previous program

Validate the entire snapshot before changing the machine. Prepare reset CPU/ULA execution state with the configured ROM and restored RAM/registers/border, then commit it as one operation. This is simpler and safer than sequentially patching a live machine and rolling back on errors.

Deterministic policy for unrepresented state:

- Reset WZ/MEMPTR, Q, P, HALT, EI-pending and the NMI edge latch to their normal reset values; apply encoded architectural registers afterward.
- Start the new absolute timeline at the decoded v3 frame phase, or zero when absent. Set completed frame count/FLASH phase to zero and derive the next frame target from the new timeline; discard partial-frame bookkeeping.
- Reset unencoded ULA output bits, including beeper/MIC, retain the encoded border, and rebuild a complete presentation frame from RAM without running CPU instructions. A partial historical raster cannot be reconstructed.
- Release keys, clear queued input and ROM-entry helper state.
- Preserve user breakpoint definitions/IDs and trace configuration/capacity, but clear old trace entries, pending watchpoint hits and breakpoint-resume suppression.

Display preferences belong to the client and are retained. The session cancels step-over/run-until targets, clears obsolete stop information and publishes the loaded state paused. Resume is explicit. Failed decoding or restoration leaves all of these unchanged.

This policy trades invisible internal-state fidelity for deterministic, documented interoperability. Preserving old hidden state was rejected because load results would depend on the previously running program.

### 5. Use the existing session and file paths

Add typed capture/restore requests and replies. A capture samples all portable fields in one worker operation; do not assemble a snapshot with separate register and memory requests. Decode/validate before committing a restore. Encode immutable captured data and read/write files outside core, following the existing memory-dump helper pattern. File errors include the path and propagate to the UI; cancellation is not an error.

Extend `file_import` dispatch for `.sna`/`.z80`, case-insensitively, without decoding binary data as text. Use the same dispatch for dialog and drop. Add debugger export actions with explicit format selection, Z80 v3 preferred, and a short SNA limitation notice. Retain the legacy frontend's compilation and existing listing behavior; do not redesign either frontend.

### 6. Separate automated correctness from interoperability evidence

Use synthetic fixtures committed as test code for parser boundaries and portable-state round trips. Deterministic generated RAM patterns can cover RLE without a randomness dependency.

For M6 acceptance, use a legally obtained known-game snapshot kept outside version control, recording title, source/license, format and content hash in test instructions/results. Prefer an explicitly redistributable game; do not add commercial game images or ROMs. Confirm that it loads and advances in the machine rather than merely parsing.

Manually open both exported SNA and Z80 v3 files in another emulator. Record emulator version, host, representative program state and observed screen/resumption, including known limitations. These checks are not replaced by codec self-round-trips and must not be marked done without evidence. If fixtures or the external emulator are unavailable, leave that acceptance item pending and report the blocker.

## Risks / Trade-offs

- **Format round trips are not full-machine equality** -> Update M6's acceptance wording with the user-approved projection and keep loss documentation beside the tests and export UI.
- **Incorrect header/timing interpretation can pass symmetric tests** -> Independent handcrafted fixtures, exact output bytes and external-emulator checks.
- **Rebuilding the display loses raster history** -> Document that snapshot loading reconstructs a screen, not an earlier partial video waveform.
- **Strict support boundaries reject some files other emulators accept** -> Return precise typed unsupported errors; do not silently emulate absent hardware.
- **Bad input or file lengths consume resources** -> Fixed decoding sizes, bounded file reads and malformed-input tests.
- **Loading while running leaks stale execution/input** -> Session-level regression tests with run-until, held keys, trace and failure paths.

## Migration Plan

No persisted Spectacular snapshot format exists to migrate. Add APIs and file routes incrementally, retaining existing commands and `.txt` import. During implementation, update the local reference and testing documentation and clarify the M6 acceptance sentence; mark the milestone complete only after automated and manual evidence is recorded. Reverting the M6 additions leaves previously exported standard files usable in other emulators.

## References

- [Local format reference](../../../docs/reference/formats.md)
- [World of Spectrum SNA details](https://worldofspectrum.org/faq/reference/formats.htm)
- [World of Spectrum Z80 format](https://worldofspectrum.org/faq/reference/z80format.htm)
- [Project source index](../../../docs/reference/links.md), including ZX Spectrum Vault for additional provenance/source discovery.
