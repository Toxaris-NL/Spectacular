# Design

## Context

See proposal.md for motivation and specs for behavior. The core currently exports the Z80 and a bus trait but has no machine, memory, or ULA; the control library and CLI are scaffolds. The CPU already accepts interrupt lines and routes accesses through `Bus`. Core code must stay deterministic and free of file I/O, and ROM images must remain external.

## Goals / Non-Goals

**Goals:**
- Keep CPU, memory mapping, frame timing, ULA output, and framebuffer generation in `spectacular-core`.
- Keep configuration, ROM file access, PNG encoding, and screenshot writes in client crates.
- Make the required 48K boot and frame behavior testable without GUI, keyboard, or tape support.

**Non-Goals:**
- TAP playback or starting `z80test` programs; keyboard input; 128K paging; contention delays or floating-bus emulation; GUI or host audio playback.

## Decisions

1. **The core receives ROM bytes; clients own file access.** The client resolves `rom.rom48` from configuration, applies the `--rom` override, reads the image, and reports path/size errors. It passes a validated 16 KiB image to the core. This preserves the no-I/O rule; loading files in `Machine` was rejected.
2. **Use one 48K machine and its bus as the integration boundary.** The machine owns the CPU, ROM/RAM, ULA, and frame clock. Its `Bus` implementation maps CPU memory and I/O accesses; writes in the ROM range are ignored, and all RAM from 0x4000 through 0xFFFF is writable. Debugger access, if exposed, remains separate from CPU bus timing.
3. **Drive frame and ULA state from bus T-states.** Keep absolute T-states and a frame-relative position. `run_frame` targets scheduled 69,888-T-state boundaries, completes the current instruction if it crosses one, and does not shift later targets by the overshoot. Assert INT at frame start for the 32-T-state duration confirmed by Fuse.
4. **Render deterministic pixels from emulated state.** Derive bitmap and attribute pixels from the Spectrum address layout, apply the documented palette and 16-frame flash phase, and produce the default 352x296 output. Record border changes at their frame T-states so mid-frame writes affect the corresponding output rather than only the next frame. Port writes also update MIC and speaker levels; speaker transitions use the existing timestamped event contract.
5. **Keep image and command handling out of core.** Use the allowed client dependencies for TOML/config parsing, CLI options, and PNG encoding only where needed; the CLI owns filesystem writes. The core returns framebuffer data and has no dependency on those libraries.
6. **Keep boot verification independent of a bundled ROM.** The pixel-exact integration test uses a locally supplied, licensed 48K ROM and a stored golden PNG. Do not add the original Sinclair ROM or downloaded tools to the repository; clearly report when the local ROM needed for that test is unavailable.

## Risks / Trade-offs

- [The reference originally flagged the 32-T-state INT pulse for verification] → Fuse's 48K timing table confirms the duration; the verified source is recorded in `docs/reference/spectrum48k.md`.
- [A copyrighted ROM is not available in a clean checkout] → keep the ROM external and make the ROM-dependent golden test report its prerequisite; retain fast core tests that use synthetic ROM bytes.
- [Instruction execution can cross a frame boundary] → preserve scheduled frame targets and test repeated `run_frame` calls, not just a single frame's elapsed time.
- [Mid-frame border changes can be lost by end-of-frame-only rendering] → retain timestamped border changes through rasterization and test a change within a frame.
