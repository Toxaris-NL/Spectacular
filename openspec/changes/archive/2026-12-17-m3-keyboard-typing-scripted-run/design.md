# Design

## Context

M2's core runs and renders the 48K machine. `MachineBus::port_in` currently returns `0xFF`, and the CLI run command has no input option. The core must remain deterministic and headless; see [proposal.md](./proposal.md) and the keyboard/text-input deltas.

## Goals / Non-Goals

**Goals:**
- Keep keyboard state and scripted input in `spectacular-core`, shared by every client.
- Read the active-low half-row matrix through the existing CPU bus path.
- Start CLI typing only after the ROM requests a key, avoiding input loss during ROM startup.
- Make the requested `--type` run reproducible without host input or wall-clock timing.

**Non-Goals:**
- Host-key mapping, virtual keyboard UI, joystick input, and GUI work.
- BASIC parsing or execution outside the Spectrum ROM.

## Decisions

- **Keep matrix state in the core and connect it through the bus.** Model the eight half-rows as five active-low key bits each; combine rows selected by A8-A15 for reads of port 0xFE. This preserves the existing bus boundary instead of letting the CPU access keyboard state directly.
- **Advance input only with emulated frames.** A compact queue stores key chords and hold/gap frame counts. The machine applies each chord to the matrix while it is held and releases it during the gap. This avoids timers or threads and makes input repeatable; use the reference defaults of three hold frames and two gap frames.
- **Translate input to key chords, not BASIC execution.** Use a table-driven text-to-key mapping for letters, digits, symbols, shifts, ENTER, and Spectrum BASIC keyword-entry sequences. Track only the input mode needed to select the applicable sequence; do not add a BASIC parser or bypass ROM keyboard handling. The required `PRINT`/`RUN` script is the end-to-end acceptance case.
- **Use the ROM key-input request as the readiness signal.** Verify and detect entry to the 48K ROM's key-input routine, and let the CLI wait for that signal before enqueuing text. This avoids a guessed startup delay; a polling heuristic is an alternative only if the ROM entry hook cannot be verified.
- **Keep CLI orchestration thin.** Decode the documented `\n` argument escape as ENTER, enqueue the result through the core input API, then use the existing frame and screenshot flow. Do not add a second input path in the CLI.
- **Preserve existing run behavior.** With no `--type`, the current ROM, frame-count, and screenshot options behave unchanged. No new dependency or on-disk format is needed.

## Risks / Trade-offs

- **BASIC keyword entry depends on ROM keyboard modes.** Incorrect mode tracking can type ordinary letters instead of a keyword token → test the `10 PRINT "HI"` and `RUN` flow against the licensed boot ROM and add focused key-sequence tests.
- **Input timing may be too short for ROM polling.** The reference defaults provide several ROM scan opportunities; validate the 300-frame acceptance run and adjust only if evidence requires it.
- **The readiness hook is ROM-specific.** Verify the entry address against the supplied 48K ROM and test that startup does not trigger it prematurely.
- **Key mapping edge cases can expand scope.** Keep conversion table-driven and cover the required letters, quote, newline, and keywords without introducing a general BASIC parser.

## Migration Plan

No persisted state or configuration format changes. Existing CLI invocations remain valid; scripted input is opt-in through `--type`.
