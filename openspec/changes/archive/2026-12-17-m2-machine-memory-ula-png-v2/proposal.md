# Proposal

## Why

Revalidate the completed M2 machine and headless screenshot milestone against its existing specifications and acceptance tests. The implementation and main specs already exist, so this change focuses on confirming they still agree and fixing only any demonstrated gaps.

## What Changes

- Compare the existing 48K memory, ROM loading, frame timing, ULA output, and headless CLI against the current `memory-map`, `ula-video`, and `bus-timing` specifications.
- Rerun focused machine and ROM/PNG tests, the workspace checks, and the pixel-exact boot-screen golden test.
- Make a minimal implementation or documentation correction only if a check demonstrates a gap in the existing requirements.

## Capabilities

### New Capabilities

None. This is a verification-only change.

### Modified Capabilities

None. Existing main specs already cover the M2 behavior; no spec-level behavior changes are intended.

## Impact

- Existing implementation in `spectacular-core`, `spectacular-control`, and `spectacular-cli`.
- Existing machine, ROM-loading, CLI, and golden-image tests provide the acceptance baseline.
- No new dependencies or spec changes are expected.
