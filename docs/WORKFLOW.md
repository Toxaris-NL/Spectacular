# Spec-driven workflow (OpenSpec style)

The repo uses specs as the contract between you and the coding agent (Copilot, Claude Code, or another).

## Layout

```
openspec/
  project.md                 project-wide context for agents (conventions, domain, constraints)
  specs/<capability>/spec.md current behaviour, requirements + scenarios
  changes/<change-id>/       proposed changes (proposal.md, tasks.md, spec deltas) - created per milestone
```

If you use the OpenSpec CLI, run `openspec init` in the repo root; the structure above is compatible. If not, follow the same
convention by hand.

## Loop per milestone

1. **Pick** the milestone in `docs/BUILD_ORDER.md`.
2. **Read/adjust** the specs it lists. Requirements are `SHALL` statements; each has scenarios (`WHEN ... THEN ...`).
   Refine specs before coding. This is the cheap place to make decisions.
3. **Propose**: have the agent write `openspec/changes/<id>/proposal.md` and `tasks.md` (short). You review.
4. **Tests first**: agent writes tests from the scenarios and acceptance tests. You check they match the intent.
5. **Implement** in small commits. Agent runs fmt, clippy, tests.
6. **Verify** with the oracle tests; paste results into the PR/summary.
7. **Archive**: merge the change into `openspec/specs` and tick the box in `BUILD_ORDER.md`.

## Prompts that work

- Kickoff: "Implement milestone M3. Read AGENTS.md, specs keyboard and text-io, and docs/reference/spectrum48k.md first. Propose a plan, then write tests, then code."
- Debugging CPU: "SingleStepTests file `cb 46.json` fails for test #12. Show the diff between expected and actual state, find the cause in the decode logic. Do not special-case the opcode."
- Guarding against shortcuts: "Do not modify tests or goldens. If you think a test is wrong, explain with evidence from the reference docs."
- Interface review: "Before implementing, show me the proposed public types and function signatures for this milestone."

## Where agents go wrong (watch for it)

- Z80 flags: X/Y bits (3 and 5), `SCF`/`CCF`, block instructions (`LDIR`, `CPIR`, `INIR`), `BIT n,(HL)` using WZ, `DDCB` result-copy forms. "Mostly passing" is not done.
- Timing: instruction T-states are fine, but bus access order within instructions matters for contention and the SingleStepTests cycle lists.
- Hidden I/O in the core (println, file reads, `Instant::now`). Reject.
- Silent weakening of tests; large rewrites outside the milestone; new dependencies.
- Hallucinated ROM addresses and format fields: reference docs flag the ones to verify against the ROM disassembly and the format specs.

## Review checklist for you

- Public API changes (Bus, Machine, Command) are deliberate.
- Core still has no I/O or threads.
- Acceptance tests ran; output attached.
- Docs and specs updated if behaviour changed.
