# Proposal

## Why

The Z80 and bus exist, but the core has no 48K machine, memory map, ULA, or frame output, and the CLI is still a stub. M2 connects these pieces so the emulator can boot a user-supplied 48K ROM and produce a deterministic, pixel-exact headless screenshot.

## What Changes

- Implement the 48K ROM/RAM map, loading a 16 KiB ROM from configuration with a `--rom` override and keeping CPU writes to ROM ineffective.
- Add deterministic 48K frame timing, a frame-start interrupt pulse whose 32-T-state duration is verified against Fuse, port 0xFE border/MIC/speaker output, and ULA rendering of bitmap, attributes, border, palette, and flash.
- Implement `spectacular run --rom <file> --frames 200 --screenshot out.png` and verify the boot screen against a stored reference PNG.
- Add focused machine tests, including a hand-built RAM program and frame-length checks. TAP loading and running `z80test` programs remain out of scope for M2.

## Capabilities

### New Capabilities

### Modified Capabilities

- `memory-map`: Specify writable 48K RAM behavior and ROM configuration/CLI selection for the M2 machine.
- `ula-video`: Specify port 0xFE output behavior and the complete headless boot screenshot invocation and reference.
- `bus-timing`: Specify frame-boundary execution and the permitted instruction-boundary overshoot for `run_frame`.

## Impact

- `spectacular-core`: add the memory, ULA, and machine components while keeping file access outside the core and routing CPU accesses through `Bus`.
- `spectacular-cli` and its supporting client layer: load configuration/ROM inputs, run frames, and write PNG screenshots without introducing I/O into the core.
- Tests and docs: add a pixel-exact golden boot image and M2 acceptance coverage; update the M2 build-order status when its acceptance checks pass.
- ROMs remain external user-provided files; the original Sinclair ROM is not added to the repository.
