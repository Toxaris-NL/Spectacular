# Design

## Context

The GUI binary is currently a placeholder. `spectacular-core` already owns the machine, framebuffer, keyboard, and frame-based text queue; it must remain free of clocks, I/O, and threads. `spectacular-control` currently has ROM and screenshot helpers but no session or shared application configuration. M4 file opening is limited to TXT BASIC listings; SNA/Z80 snapshot handling belongs to M6, while TAP/TZX playback and other GUI panels remain later work.

## Goals / Non-Goals

**Goals:**
- Keep the machine owned by one control-layer worker while the native window renders and sends input.
- Reuse the existing machine keyboard and text queue rather than creating a GUI-specific input path.
- Keep keyboard configuration typed and small: mapping mode and key overrides; keep display toggles in the window.
- Support opening TXT BASIC listings without adding file or thread access to core.

**Non-Goals:**
- TAP/TZX parsing or playback, drag-and-drop, save workflows, debugger panels, a virtual keyboard, and audio.
- A general plugin system or a second configuration format.

## Decisions

### One session worker owns the machine

Add a control-layer session that owns `Machine`, accepts typed commands, and publishes the latest frame and input/readiness state. The window event-loop thread sends host key presses/releases and file-load/type commands; it never accesses the machine directly. The worker runs one machine frame at a time and uses a wall-clock deadline for nominal 50 Hz pacing. Use a replaceable latest-frame slot so a slow UI cannot build an unbounded queue of stale frames.

This keeps core deterministic and avoids running a frame synchronously inside the window event loop. A shared `Machine` behind a lock was rejected because it couples rendering latency to emulation access and complicates ownership.

### Use a CPU software surface

Use `winit` for native window events and `softbuffer` to present a CPU-rendered pixel buffer. Scale the latest framebuffer with nearest-neighbour sampling; compute the aspect-fit viewport and optional border crop directly while writing the software surface. Full-screen and resize behavior use winit window APIs. This avoids OpenGL and GPU-adapter requirements and keeps presentation out of the core.

### Centralize host mapping in control configuration

Extend the control-layer TOML configuration rather than parsing key mappings independently in the GUI. A mapping resolves each host press to one or more `Key` values; retain that resolved chord until the corresponding host release so modifiers cannot become stuck. Use symbolic mode by default, with positional mode and explicit TOML overrides available. Keep aspect and border choices as window state rather than adding persistent settings.

### Handle file selection at the client boundary

Use the native file dialog to select `.txt` BASIC listings. Normalize CRLF to LF and queue their text only when the machine reports its ROM input request. Existing input validation must reject unsupported text before any part is queued. SNA/Z80 file selection and restoration are deferred to M6.

TAP/TZX formats are intentionally excluded here because their parser/playback work is assigned to M7/M9.

## Risks / Trade-offs

- **Slow or blocked UI updates** → The worker owns timing and publishes only the newest frame; test that delayed UI consumption does not pause or backlog emulation.
- **Different host keyboard layouts** → Keep positional and symbolic modes explicit, test representative punctuation and chord release, and allow TOML overrides.
- **Platform-specific native dialogs or window behavior** → Build and exercise the GUI on Windows and Linux; keep platform APIs behind winit, softbuffer, and rfd.

## Migration Plan

No persisted data migration is required. Existing headless CLI behavior remains available and continues to use the same core machine.
