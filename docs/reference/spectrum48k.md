# ZX Spectrum 48K reference

## Memory map

| Range | Content |
|---|---|
| 0x0000-0x3FFF | ROM (16K, read-only; writes ignored) |
| 0x4000-0x57FF | Screen bitmap (6144 bytes) - contended |
| 0x5800-0x5AFF | Screen attributes (768 bytes) - contended |
| 0x5B00-0x5BFF | Printer buffer |
| 0x5C00-0x5CBF | System variables (starts at 0x5C00) |
| 0x5CC0-... | BASIC program area, variables, etc. |
| 0x4000-0x7FFF | The whole range is contended (slowed by the ULA); 0x8000-0xFFFF uncontended |

## Timing (48K)

- 3.5 MHz CPU. A frame is **312 lines x 224 T-states = 69,888 T-states** (~50.08 Hz).
- T-state 0 of a frame: start of the frame. The ULA asserts INT for **32 T-states** from T-state 0, confirmed by Fuse's 48K timing table in [`libspectrum` `timings.c`](https://github.com/fuse-emulator/libspectrum/blob/master/timings.c).
- First pixel line is at T-state 14336 (= 64 lines x 224). 192 display lines, then 56 bottom border lines.
- Per line: 24 left border + 128 pixel area (256 px / 2) + 24 right border + 48 retrace = 224.
- Typical output frame: 352 x 296 = 48 border left/right of 256 x 192, 48 border top, 56 bottom. Make the visible border size configurable.
- Flash: attribute bit 7 swaps ink/paper every 16 frames (state toggles every 16 frames).

## Contention (M14, plumbing earlier)

- When the CPU accesses a contended address (0x4000-0x7FFF) or port in the contended range, the ULA may delay it.
- Starts at T-state **14335** of the frame (48K) and applies to the first 128 T-states of each of the 192 display lines.
- Delay pattern per 8 T-states starting at the contention start: `6, 5, 4, 3, 2, 1, 0, 0`.
- Port accesses have their own contention pattern depending on whether the high byte is in 0x40-0x7F and whether the low bit is reset (the "N:1, N:3, C:1, C:3" rules).
  Implement from the documented table when needed. Contended memory also applies to I register values 0x40-0x7F during refresh (the "snow" effect; ignore at first).

## Video memory layout

Pixel address for line `y` (0..191), byte column `x` (0..31):

```
addr = 0x4000 | ((y & 0xC0) << 5) | ((y & 0x07) << 8) | ((y & 0x38) << 2) | x
```
Attribute address: `0x5800 + (y / 8) * 32 + x`.
Attribute byte: bit 7 FLASH, bit 6 BRIGHT, bits 5-3 PAPER, bits 2-0 INK.
A pixel bit of 1 shows INK, 0 shows PAPER. If FLASH and the flash phase is inverted, swap them.

Colours: 0 black, 1 blue, 2 red, 3 magenta, 4 green, 5 cyan, 6 yellow, 7 white. Normal intensity components about 0xD7 (215) and
bright 0xFF (black stays 0). Make the palette configurable. `SCR` file = 6912 bytes = bitmap (6144) followed by attributes (768).

## Ports

The ULA responds to any I/O port with **bit 0 = 0** (conventionally 0xFE).

Write port 0xFE: bits 0-2 border colour, bit 3 MIC output (tape), bit 4 speaker (EAR output, the beeper).
Read port 0xFE: bits 0-4 keyboard (0 = pressed), bit 5 and 7 read 1, bit 6 = EAR input (tape).

Keyboard: the high byte of the port address selects half-rows (a 0 bit selects the row; several rows can be selected at once, results ANDed).

| Port | bit 0 | bit 1 | bit 2 | bit 3 | bit 4 |
|---|---|---|---|---|---|
| 0xFEFE (A8 low) | CAPS SHIFT | Z | X | C | V |
| 0xFDFE (A9) | A | S | D | F | G |
| 0xFBFE (A10) | Q | W | E | R | T |
| 0xF7FE (A11) | 1 | 2 | 3 | 4 | 5 |
| 0xEFFE (A12) | 0 | 9 | 8 | 7 | 6 |
| 0xDFFE (A13) | P | O | I | U | Y |
| 0xBFFE (A14) | ENTER | L | K | J | H |
| 0x7FFE (A15) | SPACE | SYMBOL SHIFT | M | N | B |

Unused ports return the "floating bus" value (what the ULA is reading from video memory), or 0xFF if the ULA is not reading. Start by returning 0xFF.

### Joysticks

- **Kempston**: read port 0x1F (typically decoded as A5 low, i.e. `(port & 0xE0) == 0`), active-high bits: 0 right, 1 left, 2 down, 3 up, 4 fire.
  Make decoding configurable; some software misdetects when other ports fall into the same decode. When no Kempston interface is configured, 0x1F reads as floating bus.
- **Sinclair 1** (Interface 2 port 1): left 6, right 7, down 8, up 9, fire 0. **Sinclair 2**: left 1, right 2, down 3, up 4, fire 5. Both are keyboard-matrix injection.
- **Cursor** (Protek/AGF): left 5, down 6, up 7, right 8, fire 0. Keyboard-matrix injection.

## Host keyboard mapping notes

Spectrum keys that need two physical keys: DELETE = CAPS SHIFT + 0; cursor keys = CAPS SHIFT + 5/6/7/8; punctuation = SYMBOL SHIFT + letter
(e.g. `"` = SYM+P, `,` = SYM+N, `.` = SYM+M, `;` = SYM+O). Provide **positional** and **symbolic** modes and a TOML override.
Keys must be held for several frames for the ROM keyboard scan to see them (typing queue defaults: hold 3 frames, gap 2 frames; tune later).

## ROM routines and variables (original 48K ROM, verify against the disassembly)

| Address | Name | Use |
|---|---|---|
| 0x0010 | PRINT-A (RST 0x10) | character output, A = code. Print hook point. |
| 0x0038 | maskable interrupt handler (IM 1) | |
| 0x0556 | LD-BYTES | verified entry ABI below; execute real setup before instant assistance |
| 0x056B / 0x056C | LD-BREAK / LD-START | verified post-setup wait; M7 assistance at 0x056B rejoins real RET 0x05E2 and cleanup 0x053F |
| 0x04C2 | SA-BYTES | entry: A = flag, IX = start, DE = length. Capture the block, emulate the exit. |
| 0x10A8 | KEY-INPUT | called by the main/editing loops to read a key; "waiting for key" detection hook |
| 0x15D4 | WAIT-KEY | waits for a key |
| 0x3D00 | character set | 96 chars x 8 bytes, starting at char code 32 (the CHARS variable points 0x100 below, at 0x3C00) |

System variables (addresses are fixed): LAST-K 0x5C08 (23560), FLAGS 0x5C3B (23611), CHARS 0x5C36 (23606), FRAMES 0x5C78 (23672, 3 bytes),
BORDCR 0x5C48 (23624), PROG 0x5C53, E-LINE 0x5C59, RAMTOP 0x5CB2 (23730), UDG 0x5C7B. **(verify each before use.)**

## Tape pulses (standard ROM loader)

T-state lengths: pilot pulse 2168, sync1 667, sync2 735, bit 0 = 2 x 855, bit 1 = 2 x 1710.
Pilot count is 8063 when the flag is below 128, otherwise 3223. Bytes are MSB first, including
the flag and stored XOR checksum. These numbers were checked against the standard-speed and
turbo defaults in the [TZX v1.20 specification mirror](https://k1.spdns.de/Develop/Projects/zasm/Info/TZX%20format.html).

TAP has no encoded pause. Spectacular uses one second (3,500,000 T-states) per block, including
a 1 ms (3,500 T-state) settling interval at the final edge's level followed by 999 ms low.
The standard requires at least 1 ms settling before switching low; immediately forcing low
would erase the final checksum edge. This corrects the earlier oversimplified pause description.
Loading reads the EAR bit (port 0xFE bit 6); the border stripes are the ROM loader writing to port 0xFE while it works.

### Verified LD-BYTES ABI

The original 48K ROM's entry `0x0556` takes A=flag, carry=LOAD (clear=VERIFY), IX=destination
and DE=payload length. Setup saves AF in AF', disables interrupts and pushes cleanup `0x053F`.
The wait point is `0x056B` (RET NZ, then CALL LD-EDGE-1). Success ends with XOR parity in H,
CP 1 and RET at `0x05E2`. Cleanup restores the border from BORDCR (`0x5C48`), tests SPACE/BREAK,
enables interrupts and returns. These addresses/bytes were checked against the local ROM
(SHA-256 recorded in [ROMS.md](../ROMS.md)) and
[annotated disassembly](https://skoolkit.ca/disassemblies/rom/asm/1366.html).

M7 instant assistance only handles successful, safe matching transfers after real setup.
It preserves the RAM/VERIFY outcome, IX/DE and success carry, not scratch-register or
cycle-exact state; real RET/cleanup still execute. Unrecognized or unsafe cases use pulses.

## 128K (later)

Port 0x7FFD: bits 0-2 RAM bank at 0xC000, bit 3 screen select (normal/shadow), bit 4 ROM select, bit 5 lock. AY-3-8912 on ports 0xFFFD (register select/read)
and 0xBFFD (data write). Frame 228 T-states x 311 lines = 70,908 T-states. Contention pattern shifts. (**verify** all numbers when starting M14.)
