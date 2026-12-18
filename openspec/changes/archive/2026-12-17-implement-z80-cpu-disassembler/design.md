# Design

## Context

See proposal.md for motivation and specs/cpu/spec.md and specs/bus-timing/spec.md for the behavior contract. The core currently has `Regs`, flag masks, and a `Bus`/`FlatBus`; there is no instruction executor, decoder, disassembler, or oracle harness. `docs/ARCHITECTURE.md` already establishes a `z80/` module split and prohibits I/O in the core. `testdata/zex` is present, while the other oracle directories are currently absent and are fetched by the documented script.

## Goals / Non-Goals

**Goals:**
- Build M1 on the existing CPU state and bus abstractions, with decoding and execution that cover the required instruction families and hidden behavior.
- Make CPU timing observable through ordered bus accesses, contention-hook calls, and internal ticks.
- Keep disassembly formatting deterministic and shared with execution decoding.
- Add repeatable harnesses for the specified CPU oracles, and clearly distinguish missing data or deferred machine-level tests from passing results.
- Keep the implementation and supporting test code limited to what these requirements need; document public APIs and the test workflow where maintainers will look for them.

**Non-Goals:**
- Implement the M2 machine, Spectrum memory map, ULA, or contention delays.
- Add I/O, threads, host timing, or other nondeterminism to `spectacular-core`.
- Begin later build-order milestones.
- Add a new production crate, a general-purpose instruction IR or test framework, extra abstractions unrelated to the required opcodes/harnesses, or unrelated refactors.

## Decisions

### Decode by Z80 bit fields and share decoded instruction information

Implement the x/y/z/p/q decoding approach documented in `docs/reference/z80.md`, with a compact shared decode helper or descriptor used by execution and disassembly. Prefix handling must preserve the documented DD/FD substitutions, ignored-prefix behavior, and DDCB/FDCB byte order. This avoids separate opcode interpretations drifting between execution and disassembly; a large independent 256-arm match per prefix and a general-purpose instruction IR are rejected. Add modules only where they keep this code clearer; do not create an abstraction layer for its own sake.

### Keep all timed CPU activity behind `Bus`

The CPU performs memory and port operations through `Bus`, invokes `contend` before each access, and uses `tick` for internal cycles. Use a recording test bus to assert hook/access/tick ordering and cycle counts without implementing machine contention. Do not let the CPU inspect FlatBus memory directly or move timekeeping into host clocks.

### Keep oracle adapters out of the runtime core

Keep `spectacular-core` limited to its allowed runtime dependencies. Put the data-driven oracle adapters in integration tests for the existing `spectacular-control` crate, which already depends on the core; use `serde_json` only as a test dependency there. Do not add a runner crate, runtime dependency, or reusable framework. The CP/M adapter loads programs into a flat bus, intercepts the `0x0005` BDOS entry for functions 2 and 9, returns through the emulated stack, and stops at warm boot. The Fuse adapter compares registers, memory, and events. Harness failures must report the input case and mismatched category.

### Make the disassembler's output contract explicit

Return instruction text and length separately from any address or byte presentation. Apply the CPU spec's canonical compatible subset consistently: uppercase mnemonics/registers, comma-space operands, parenthesized memory operands, signed decimal index displacements, and fixed-width uppercase hexadecimal immediates/addresses with `0x`. The shared decoder determines consumed bytes, including prefixes and displacement ordering.

### Keep M2-dependent validation gated

Run CPU-level reference suites in M1. Run `z80test` `z80full` only when the machine runner is available at M2, and record that acceptance at M2 rather than implementing machine support as part of this change.

### Keep documentation proportional and authoritative

Document public CPU APIs with concise Rustdoc, oracle setup and invocation in `docs/TESTING.md`, and the disassembly contract in the CPU spec. Update `docs/reference/z80.md` only to correct or clarify verified hardware behavior; do not duplicate the spec or add broad design documentation.

## Risks / Trade-offs

- [The instruction set and undocumented state create a large correctness surface] → Implement in the five build-order steps, add focused tests with each step, and use SingleStepTests as the per-opcode state and cycle oracle.
- [Oracle corpora are large and may be absent from a checkout] → Use the local data when present or the documented fetch script when authorized; report unavailable suites rather than counting them as passed.
- [Cycle traces can look correct while contention/tick calls are ordered incorrectly] → Test with a recording bus that observes both hook calls and accesses, and compare per-cycle activity to the oracle.
- [Some reference timing/hidden-state details are marked verify] → Treat the specified oracle suites as authoritative and do not infer behavior from timing totals alone.

## Migration Plan

No persisted state or user-facing machine configuration changes are required. Implement and validate each numbered M1 step as a separately reviewable commit, then run the full CPU acceptance suites available at that point. Defer the machine-dependent `z80full` run to M2.
