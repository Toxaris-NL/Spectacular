# testdata

Downloaded by `scripts/fetch-testdata.ps1` / `.sh`. Not committed (see `.gitignore`), except this file.

| Folder | Content | Source |
|---|---|---|
| `zex/` | `zexdoc.com`, `zexall.com` (you supply these) | Z80 exerciser (Frank Cringle / J.G. Harston ports) |
| `singlesteptests/` | per-opcode JSON tests with cycle traces | github.com/SingleStepTests/z80 |
| `z80test/` | prebuilt `.tap` files, readme | github.com/raxoft/z80test (release 1.2a) |
| `fuse/` | `tests.in`, `tests.expected` | Fuse emulator source |
| `output/` | test artifacts (PNGs, diffs); gitignored | generated |
| `samples/` | your own small sample tapes/snapshots | made by you with z88dk; may be committed if yours |

zexdoc/zexall are tiny CP/M programs. They are not downloaded because they come in several
variants; keep the ones you placed here.
