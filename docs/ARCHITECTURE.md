# Architecture

## Principles

1. **Headless-first.** `spectacular-core` has no window, audio, files or threads. Every client (GUI, CLI, remote scripts) uses the same commands.
2. **Deterministic core.** No clocks, no randomness. Identical inputs give identical frames. This enables tests, replay, rewind and search-based tooling.
3. **Single-threaded core, threaded app.** One session thread owns the `Machine`. Everything else talks to it over channels.
4. **Time is T-states.** Frame pacing, audio and tape are driven by T-state timestamps, never wall-clock inside the core.
5. **Debug access is separate from CPU access.** `peek`/`poke` versus `Bus::read`/`write`.

## Crates

```
spectacular-formats   (no deps)           bytes <-> structs: tap, tzx, sna, z80, scr
spectacular-core      -> formats          Z80, bus, memory, ULA, keyboard, joystick, beeper log,
                                          tape deck, machine, debugger, input queue, snapshots
spectacular-text      -> core             screen -> text (glyph match), optional OCR
spectacular-control   -> core, text       Command/Reply types, Session thread, JSON-RPC server,
                                          image encoding (png/jpg/gif), config
spectacular-cli       -> control          `spectacular` headless binary
spectacular-gui       -> control, core,   `spectacular-gui` native software-rendered app
```

Dependency direction only goes down the list. The core never depends on control, cli, or gui.

### Allowed dependencies (add only when the milestone needs them)

| Crate | Allowed |
|---|---|
| formats | none |
| core | `spectacular-formats` only |
| text | optional OCR backend behind a cargo feature (`ocrs` or Tesseract bindings) |
| control | `serde`, `serde_json`, `toml`, `image` (png/jpeg), `gif`, `thiserror` optional |
| cli | `clap`, `anyhow` |
| gui | `iced` (tiny-skia renderer), `winit`, `softbuffer`, `cpal`, `gilrs`, `rfd`, `anyhow` |

The workspace minimum Rust version is 1.100.1, as requested for this project. CI checks the workspace against this minimum and current stable Rust. Iced 0.14 itself supports an older Rust version.

### Core module layout (target)

```
spectacular-core/src/
  lib.rs
  bus.rs            Bus trait, FlatBus (tests)
  z80/              mod.rs (Regs, flags), cpu.rs (execute), decode.rs (x/y/z/p/q), alu.rs, disasm.rs
  memory.rs         48K map (ROM write-protected), later 128K banking; peek/poke
  ula.rs            frame timing, interrupt, video rendering, border, flash, port 0xFE
  keyboard.rs       8x5 active-low port 0xFE matrix, host-independent Key enum
  joystick.rs       Kempston port; Sinclair 1/2 and Cursor injected into the keyboard matrix
  beeper.rs         EAR/MIC toggle events with T-state stamps
  tape/             deck.rs (pulse player/recorder), traps.rs (LD-BYTES, SA-BYTES), model.rs (blocks)
  input_queue.rs    scripted key events (frames), wait-for-key trigger
  debug.rs          breakpoints, watchpoints, trace ring, step/run_until
  machine.rs        Machine: owns all of the above; run_frame(); snapshot()/restore()
```

## Core API (sketch, target shape)

```rust
pub struct Machine { /* cpu, memory, ula, keyboard, tape, debugger, input queue ... */ }

impl Machine {
    pub fn new(cfg: MachineConfig, roms: Roms) -> Self;
    pub fn reset(&mut self);
    pub fn run_frame(&mut self) -> FrameResult;        // 69,888 T-states (48K); stops early on a break
    pub fn run_until(&mut self, stop: StopCond) -> StopReason;
    pub fn step(&mut self) -> StopReason;              // one instruction
    pub fn framebuffer(&self) -> &Framebuffer;         // incl. border; screen-only crop helper
    pub fn audio_events(&mut self) -> Vec<AudioEvent>; // (frame_tstate, level), drained
    pub fn key(&mut self, key: Key, down: bool);
    pub fn joystick(&mut self, joy: JoyState);
    // debugger (never advances time)
    pub fn peek(&self, addr: u16) -> u8;
    pub fn poke(&mut self, addr: u16, v: u8);
    pub fn regs(&self) -> Regs;
    pub fn set_regs(&mut self, r: &Regs);
    // snapshots
    pub fn save_state(&self) -> State;                 // in-memory, fast, Clone
    pub fn restore_state(&mut self, s: &State);
    pub fn to_snapshot(&self, fmt: SnapshotFormat) -> Vec<u8>;
    pub fn load_snapshot(&mut self, bytes: &[u8]) -> Result<(), LoadError>;
}
```

`MachineConfig` selects the model (48K first), tape load mode, joystick wiring and ROM choice.

### Implemented portable snapshots (M6)

`Machine::snapshot()` captures one coherent portable value without touching the CPU bus or
advancing time. `Machine::restore_snapshot(&snapshot)` validates before committing, preserving
ROM, palette, border dimensions, user breakpoint definitions/IDs and trace configuration.
The portable value and pure SNA/Z80 codecs live in formats, re-exported as
`spectacular_core::formats`; formats never depends on core.

Restore creates fresh CPU execution state, installs encoded registers/RAM/border, releases
keys, clears queued input and ROM-input-helper state, and clears old trace entries and PC-hit
suppression. WZ/Q/P, HALT, EI delay and the NMI edge latch reset. ULA beeper/MIC, events and
raster history reset; a full screen is rendered immediately from restored RAM without CPU
execution. The new absolute timeline starts at v3's frame phase or zero, with completed
frame/FLASH count zero and the next frame target aligned to 69,888 T-states. SNA/v1/v2 have
no encoded frame phase. This is intentionally not the full internal `State` persistence
sketched above; no private fields or sidecars extend the standard formats.

## Application architecture

```
        spectacular-gui (winit/softbuffer)    spectacular (cli)         remote script
          screen | keyboard                  headless runner         (TCP/stdio JSON-RPC)
              │                                    │                         │
              └──────────────── Command channel ───┴─────────────────────────┘
                                      │
                             ┌────────▼─────────┐
                             │ Session thread   │  owns Machine; paces frames (50 Hz or uncapped);
                             │ (spectacular-    │  applies commands between frames/instructions;
                             │  control)        │  publishes Events (frame, audio, debug state)
                             └────────┬─────────┘
                                      ▼
                                spectacular-core
```

- **Commands** are an enum (`Command::Poke { addr, value }`, `Command::Type { text, .. }`, ...) with request ids.
  The JSON-RPC server maps JSON onto the same enum. The GUI sends the same commands.
- **Session.** `spectacular-control::Session` owns the `Machine` on one worker thread. Clients send
  typed input/frame commands and read a latest-state snapshot; the core remains single-threaded and
  does not know about wall-clock pacing or the GUI.
- **Debugger memory dumps.** `Command::ReadMemoryRange` snapshots a non-empty range of 1–65,536
  bytes in ascending address order; ranges that wrap past `0xFFFF` are rejected. `Session::dump_memory`
  uses that command, then writes either the exact bytes (`MemoryDumpFormat::Raw`) or uppercase
  hexadecimal rows (`MemoryDumpFormat::Hex`, 16 bytes per row, four-digit row address and a final
  newline). For example, `session.dump_memory("ram.hex", 0x4000, 0x100, MemoryDumpFormat::Hex)`
  writes 256 bytes beginning at `0x4000`. File I/O stays outside the core and failures identify the
  destination path.
- **Pacing.** Real-time mode: sleep to 50.08 Hz (or follow the audio buffer fill). Uncapped mode (headless, accelerated
  tape loading): run frames back to back, no audio. The core never knows.
- **Audio.** The core emits beeper toggle events with T-state stamps. The GUI resamples (band-limited, blip-buf style)
  into a `cpal` ring buffer.
- **Frames.** The session publishes the latest framebuffer for the GUI. Remote clients request screenshots on demand.
- **Config** (`spectacular.toml`): the control layer parses shared ROM and keyboard settings; keyboard
  mode defaults to symbolic and is selected with `[input].keyboard_mode`. The same section accepts
  key overrides, for example `[input.overrides]` with `Backspace = ["CapsShift", "Num0"]`. Display
  aspect and border toggles remain window state.

## Tape architecture

Tape deck is a state machine producing the EAR level as a function of the T-state. Three load modes:

| Mode | Behaviour | Shows loading screen/border? |
|---|---|---|
| `realtime` | pulses at true speed | yes, as on hardware |
| `accelerated` (default) | same pulses, but while the deck is playing the session runs uncapped and mutes audio | yes (the real ROM loader runs) |
| `instant` | trap at LD-BYTES entry copies the block directly | result appears when the block is loaded |

`instant` falls back to real-time if the loader is not the ROM loader (turbo/custom loaders). TAP saving traps SA-BYTES and
appends blocks to an in-memory TAP; EAR/MIC capture for custom savers comes later.

## Input and output streaming

- **Input:** `type_text` is a frame-based queue of key chords with three hold frames and two gap frames by default;
  shifted keys, symbols, and BASIC keyword entry are generated from a text-to-keys table. The 48K machine exposes a
  key-request signal at the ROM input routine; scripted clients can wait for it rather than guess a startup delay.
- **Output:** (1) print hook on `RST 0x10` captures character codes exactly; (2) screen-to-text by matching 8x8 cells against the
  active font (CHARS system variable); (3) optional OCR; (4) images: SCR, PNG, JPG, GIF (frame recorder).

## Threading summary

- Core: none. Session: 1 thread. GUI: UI thread + session thread (+ audio callback thread owned by `cpal`).
- Remote server: its own thread(s), forwards to the session over a channel.

## Error handling

Libraries return typed errors. Nothing in core or formats panics on bad input (tapes, snapshots, API payloads are untrusted).
