# Proposal

## Why

Spectacular currently runs headlessly, so users cannot interact with BASIC through a native window. M4 adds a small desktop frontend that reuses the same machine and keyboard behavior while keeping emulation independent of GUI timing.

## What Changes

- Add a native software-rendered window that runs the machine through the control session thread and paces it at 50 Hz.
- Display the Spectrum framebuffer with nearest-neighbour scaling and user-selectable aspect-ratio and border options; support full screen.
- Map host keyboard input in positional or symbolic mode, including shifted punctuation and common key combinations, with mappings configurable in TOML.
- Add an `rfd` open dialog for `.txt` BASIC listings. A selected listing is entered through the existing keyboard queue when the ROM requests input; SNA/Z80 snapshot handling remains in M6.
- Use `winit` for native window/input events and `softbuffer` for CPU presentation, so the GUI does not require OpenGL or a GPU adapter.
- Build and run the GUI on Windows and Linux.
- Keep TAP/TZX loading, drag-and-drop, save workflows, debugger panels, virtual keyboard, and audio out of M4; TAP and TZX remain in their later tape milestones.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `gui`: Specify responsive interactive emulation, display options, file-dialog behavior for text listings, and M4 platform support.
- `config`: Specify positional/symbolic host mapping, TOML overrides, and mappings that produce Spectrum key chords.

## Impact

- `spectacular-gui`: replace the placeholder binary with a native `winit`/`softbuffer` application.
- `spectacular-control`: provide the session-thread command/event path and configuration needed by the GUI.
- `spectacular-core`: reuse the existing machine, framebuffer, keyboard, and frame-based text queue; no GUI dependencies enter the core.
- Dependencies: add the GUI dependencies `winit`, `softbuffer`, and `rfd`; no additional core dependencies.
