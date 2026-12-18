# Proposal

## Why

M5 can inspect and edit a running Spectrum but cannot restore a saved program or export an interoperable snapshot. M6 adds standard 48K SNA and Z80 snapshots through the same core/session path used by the debugger.

## What Changes

- Read 48K SNA and Z80 v1/v2/v3, including Z80 compression; write 48K SNA and Z80 v3.
- Validate untrusted files with bounded decoding and typed errors, rejecting unsupported hardware rather than misloading it.
- Capture and restore snapshot state atomically at instruction boundaries; keep filesystem access outside core.
- Add snapshot open and debugger save actions to the default GUI, including snapshot drag-and-drop, without changing BASIC listing import or software rendering.
- Clarify exact round-trip acceptance: compare every format-representable field and all RAM, with the documented SNA PC-stack exception. Internal latches, input queues and debugger state are not portable file state; no private extension or sidecar is introduced.
- Document load initialization, SNA limitations, compatibility fixtures and manual checks.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `fmt-sna`: define defensive 48K parsing, side-effect-free writing, stack boundaries and format-limited round trips.
- `fmt-z80`: define supported versions, bounded RLE/page validation, v3 writing and format-limited round trips.
- `debugger`: replace the misleading full-internal-state snapshot promise with interoperable export semantics and atomic snapshot commands.
- `gui`: specify snapshot loading and saving workflows and errors for M6.

## Impact

- `spectacular-formats`: dependency-free snapshot value types, SNA/Z80 codecs and focused malformed-input tests, reusing `Reader` and `FormatError`.
- `spectacular-core`: portable snapshot capture/restore, RAM and ULA restoration, with a path dependency on formats as already allowed by the architecture.
- `spectacular-control`: typed snapshot requests/replies and path-aware file helpers.
- `spectacular-gui`: extend the existing import dialog/dispatcher and debugger actions, preserving `.txt` input and raw/hex dumps.
- Documentation: verified snapshot reference details, fidelity and load policy, fixture provenance and M6 acceptance results.
- No new third-party dependencies, ROM redistribution, 128K snapshots, tape support, rewind, native full-machine persistence, or unrelated GUI refactoring.
