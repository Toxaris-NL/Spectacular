# Design

## Context

The M2 behavior already exists across `spectacular-core` (machine, memory, ULA), `spectacular-control` (ROM loading and PNG output), and `spectacular-cli`. The core receives validated ROM bytes and remains free of file I/O. See the proposal and existing capability specs for motivation and requirements.

## Goals / Non-Goals

**Goals:**
- Verify existing behavior at each crate boundary and through the licensed-ROM screenshot path.
- Reuse existing implementation and tests; make only focused corrections for demonstrated failures.

**Non-Goals:**
- Add new emulator behavior, dependencies, peripherals, or GUI integration.
- Rewrite or broaden the already-synced M2 capability specs.

## Decisions

- Check core machine/memory/ULA behavior first, then client ROM loading and CLI image output. This localizes failures while keeping validation reproducible.
- Use the existing pixel-exact golden as the end-to-end oracle; it requires the locally supplied licensed ROM and remains separate from the fast workspace suite.
- Treat the current capability specs and `docs/BUILD_ORDER.md` as acceptance sources. If a failure indicates behavior outside those requirements, stop for clarification rather than silently expanding scope.

## Risks / Trade-offs

- The golden check cannot run without the local ROM → document the prerequisite and run it when the ROM is available; synthetic-ROM tests continue to cover the ordinary CLI path.
