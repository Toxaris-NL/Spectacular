# Proposal

## Why

M6 can restore a running program, but Spectacular cannot yet load software from tape through the Spectrum's own loader. M7 adds standard TAP playback with visible loading and the same controls available to headless clients and the GUI.

## What Changes

- Parse TAP blocks defensively, retaining raw bytes, checksum validity and recognizable header metadata.
- Add a deterministic, T-state-driven tape deck producing standard pilot, sync, data and pause signals on the ULA's EAR input.
- Support `realtime`, default `accelerated`, and guarded `instant` loading. Acceleration changes host pacing, not emulated pulse durations.
- Insert tapes stopped, with explicit Play; expose Stop, Rewind, block selection, mode and progress through typed session commands and a small GUI panel.
- Restrict instant assistance to the verified original 48K ROM loader and suitable blocks. Guarantee documented transfer/VERIFY results, IX/DE, carry and safe ROM cleanup/return, not cycle-exact scratch registers or timing. Use real ROM pulse loading whenever assistance is unsafe or inapplicable.
- Validate a sample `LOAD ""` in all three modes, progressive screen/border loading in both pulse modes, and the actual `z80test` `z80doc.tap` running to success in the machine.
- Keep TAP writing/recording for M10, TZX for M9, and audible output for M8. Do not add a generic media framework, private persistence format or new third-party dependencies.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `fmt-tap`: Specify structural validation, preserved checksum errors/header metadata and bounded read-only parsing.
- `tape-deck`: Specify standard signal timing, transport state, load-mode behavior, safe instant fallback and snapshot interaction.
- `gui`: Add TAP import and command-driven tape transport/progress without removing listing, snapshot or debugger workflows.

## Impact

- Formats gains a small TAP data model/parser; core owns the deck and integrates it with the existing machine bus and instruction execution path.
- Control extends its existing commands, published state, path-aware file helpers and frame pacing. GUI extends its existing file dispatcher and software-rendered frontend.
- Documentation will distinguish implemented M7 behavior from future architecture sketches, record verified ROM/timing facts and explain instant-load limitations.
- Existing M6 implementation changes remain untouched. This proposal authorizes planning only; implementation and M7 completion require a later apply request.
