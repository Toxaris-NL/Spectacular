# ROMs

## Required to boot

One 48K ROM image of exactly 16,384 bytes, mapped at 0x0000-0x3FFF (read-only).

You have two:

| ROM | Notes |
|---|---|
| Original Sinclair 48K ROM | Best compatibility, the reference for all timing and loader behaviour. Amstrad has historically permitted distribution with emulators under conditions (keep the copyright notice, not for hardware use). Check current terms before putting it in a public repo. Keep it out of git by default. |
| OpenSE BASIC | Open-source replacement ROM. Good for a redistributable default and for tests that should not depend on the original. Not byte-compatible: ROM routine addresses (LD-BYTES, SA-BYTES, print routines) differ in places. |

## Consequences for traps

The tape traps (LD-BYTES, SA-BYTES) and the key-request / print hooks use ROM addresses. These are defined **per ROM** in config:

```toml
[rom]
rom48 = "roms/48.rom"

[rom.traps]        # defaults match the original ROM
ld_bytes = 0x0556
sa_bytes = 0x04C2
print_a  = 0x0010  # RST 0x10 entry
key_input = 0x10A8
```

At startup the machine checks the ROM (length, and a checksum for known ROMs) and picks matching defaults. For unknown ROMs it disables traps
and uses real-time tape loading and the polling heuristic for key requests.
Verify all trap addresses against a disassembly of the ROM actually used (the ROM is in `roms/`).

## 128K (later)

Two 16K ROMs: ROM 0 (editor/128 BASIC) and ROM 1 (48K BASIC). Same trap approach with per-ROM addresses.

## Where ROMs are loaded from

Path in `spectacular.toml`, overridable with `--rom`. Configured relative paths are resolved from the
config file's directory; `--rom` paths are relative to the current working directory. Without a
config file, the default is `roms/spec48.rom` relative to the current working directory. Never embed
a ROM in the binary without a licence decision.
