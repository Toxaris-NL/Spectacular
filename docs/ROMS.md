# ROMs

## Required to boot

One 48K ROM image of exactly 16,384 bytes, mapped at 0x0000-0x3FFF (read-only).

You have two:

| ROM | Notes |
|---|---|
| Original Sinclair 48K ROM | Best compatibility, the reference for all timing and loader behaviour. Amstrad has historically permitted distribution with emulators under conditions (keep the copyright notice, not for hardware use). Check current terms before putting it in a public repo. Keep it out of git by default. |
| OpenSE BASIC | Open-source replacement ROM. Good for a redistributable default and for tests that should not depend on the original. Not byte-compatible: ROM routine addresses (LD-BYTES, SA-BYTES, print routines) differ in places. |

## Implemented instant tape assistance (M7)

Only the original Sinclair 48K image is recognized for instant loading. Its SHA-256 is
`D55DAA439B673B0E3F5897F99AC37ECB45F974D1862B4DADB85DEC34AF99CB42`;
the dependency-free core checks its entire 16 KiB with FNV-1a-64
(`0A927C36965E6E82`) plus verified loader instructions, once at construction.
This identifies compatibility, not authenticity or security. ROM memory is immutable.
Modified/unknown ROMs, including unverified OpenSE images, use pulses even in instant mode.

The real LD-BYTES entry at `0x0556` performs setup. Assistance is considered at its
post-setup wait point `0x056B`, not on PC alone. It requires Play, pilot phase, matching
flag/exact payload length/checksum, saved input AF', disabled interrupts, an intact cleanup
stack and a non-wrapping RAM destination not overlapping that stack. VERIFY must already
match RAM and never writes it. Failure to qualify leaves the real ROM to handle the transfer.

Successful assistance consumes one block, advances IX, exhausts DE and sets carry, then rejoins
the actual RET at `0x05E2` and cleanup at `0x053F`. Cleanup restores border, checks BREAK,
enables interrupts and returns normally. Timing, R/WZ/Q, scratch pairs and incidental flags
are not cycle-exact promises. Single stepping (`step` or `debugger_step`), tracing and bus
watchpoints disable assistance; entry/wait/return PC breakpoints remain observable.

Addresses and ABI were checked against the local image and the
[annotated LD-BYTES](https://skoolkit.ca/disassemblies/rom/asm/1366.html) /
[SA/LD-RET](https://skoolkit.ca/disassemblies/rom/asm/1343.html) disassembly.
See [executed comparison tests](TESTING.md#m7-tap-loading).

### Future per-ROM configuration sketch (not implemented)

Shared configuration currently accepts the ROM path, not `[rom.traps]`. The example below
is a future design only; SA-BYTES recording and print hooks are not M7 features.
The existing keyboard-input request detector still uses the fixed original-ROM address `0x10A8`.

```toml
[rom]
rom48 = "roms/48.rom"

[rom.traps]        # defaults match the original ROM
ld_bytes = 0x0556
sa_bytes = 0x04C2
print_a  = 0x0010  # RST 0x10 entry
key_input = 0x10A8
```

Any future per-ROM trap addresses must be verified against the actual image, not guessed
from an original-ROM address table.

## 128K (later)

Two 16K ROMs: ROM 0 (editor/128 BASIC) and ROM 1 (48K BASIC). Same trap approach with per-ROM addresses.

## Where ROMs are loaded from

Path in `spectacular.toml`, overridable with `--rom`. Configured relative paths are resolved from the
config file's directory; `--rom` paths are relative to the current working directory. Without a
config file, the default is `roms/spec48.rom` relative to the current working directory. Never embed
a ROM in the binary without a licence decision.
