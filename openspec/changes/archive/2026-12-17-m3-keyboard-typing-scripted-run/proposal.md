# Proposal

## Why

The 48K machine can run and render frames, but it has no keyboard matrix or scripted input path. M3 adds deterministic keyboard input so the headless emulator can enter and run a BASIC line reproducibly.

## What Changes

- Add an 8x5 Spectrum keyboard matrix with a host-independent `Key` type and port 0xFE half-row reads.
- Add frame-based scripted typing that maps text to Spectrum keys, including shifts, symbols, ENTER, and BASIC keyword-entry rules.
- Signal when the ROM is waiting for keyboard input so scripted typing starts at the BASIC prompt rather than during startup.
- Add `spectacular run --type <text>` and verify `10 PRINT "HI"\nRUN\n` produces a reproducible screenshot showing `HI` that matches a stored reference PNG.
- Keep keyboard input in the deterministic core; leave host key mapping and GUI keyboard controls for M4.

## Capabilities

### New Capabilities

### Modified Capabilities

- `keyboard`: Specify the public key identifiers, matrix reads, frame-based text-to-key behavior, and key-request detection.
- `text-io`: Specify typed input and the headless CLI script option and result.

## Impact

- `spectacular-core`: add keyboard state and frame-based input processing, integrate keyboard reads through the machine bus, and expose input APIs.
- `spectacular-cli`: accept scripted text and deliver it to the machine while running frames.
- Tests and docs: cover matrix selection, text-to-key expansion, keyword entry, ENTER, and deterministic CLI screenshots.
- No new dependencies are anticipated.
