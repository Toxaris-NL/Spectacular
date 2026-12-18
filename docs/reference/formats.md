# File formats

All multi-byte values are little-endian. Verify items against the specs linked in `links.md` before implementing. Every parser is defensive
(AGENTS.md rule 6): validate lengths, no panics, cap allocations by the actual input size.

## TAP

A sequence of blocks: `[len: u16][data: len bytes]`. Within `data`: first byte is the **flag** (0x00 header, 0xFF data by convention), last byte is the
**checksum** (XOR of all preceding bytes, including the flag).

Header block (len = 19): flag 0x00, `type` (0 Program, 1 Number array, 2 Character array, 3 Code), `name` (10 bytes, space padded),
`data_length` (u16), `param1` (u16: autostart line for Program, start address for Code), `param2` (u16: variables offset for Program, 32768 for Code), checksum.

Implemented parsing: read complete blocks until input ends; a partial prefix/body or a block shorter
than flag plus checksum is a typed error, with no partial-success result. Empty input is a valid
empty tape. Limits are 16 MiB including prefixes and 4,096 blocks; storage is allocated only after
checking the declared body against remaining input. Bad XOR checksums are reported but retained,
not repaired or rejected. Raw bytes, including unknown flags/types and binary names, are preserved.
Only flag-zero, 19-byte headers with types 0-3 expose conventional header metadata.

The layout was checked against the
[World of Spectrum TAP reference](https://worldofspectrum.org/faq/reference/formats.htm).
Writing (M10 SAVE trap, not implemented in M7): append `[len][flag][data][checksum]` for each
block saved; header then data.

## TZX (v1.20)

Header: `"ZXTape!"` (7 bytes), `0x1A`, major (1), minor (e.g. 20). Then blocks: `[id: u8][body]`.

| ID | Block | Body |
|---|---|---|
| 0x10 | Standard speed data | pause ms u16, length u16, data |
| 0x11 | Turbo speed data | pilot pulse u16, sync1 u16, sync2 u16, zero-bit pulse u16, one-bit pulse u16, pilot tone length (pulses) u16, used bits in last byte u8, pause ms u16, length u24, data |
| 0x12 | Pure tone | pulse length u16, count u16 |
| 0x13 | Pulse sequence | count u8, count x u16 lengths |
| 0x14 | Pure data | zero pulse u16, one pulse u16, used bits u8, pause ms u16, length u24, data |
| 0x15 | Direct recording | T-states per sample u16, pause ms u16, used bits u8, length u24, samples |
| 0x18 | CSW recording | length u32 ... (skip first; implement later) |
| 0x19 | Generalized data | length u32 ... (skip first) |
| 0x20 | Pause / stop the tape | pause ms u16 (0 = stop the tape) |
| 0x21 | Group start | name length u8, name |
| 0x22 | Group end | none |
| 0x23 | Jump | relative offset i16 |
| 0x24 | Loop start | repetitions u16 |
| 0x25 | Loop end | none |
| 0x26 | Call sequence | count u16, count x i16 relative offsets |
| 0x27 | Return from sequence | none |
| 0x28 | Select block | length u16 ... |
| 0x2A | Stop the tape if in 48K mode | length u32 (0) |
| 0x2B | Set signal level | length u32 (1), level u8 |
| 0x30 | Text description | length u8, text |
| 0x31 | Message | time s u8, length u8, text |
| 0x32 | Archive info | length u16, ... |
| 0x33 | Hardware type | count u8, count x 3 bytes |
| 0x35 | Custom info | identification 16 bytes, length u32, data |
| 0x4B | Kansas City Standard | length u32 ... (skip first) |
| 0x5A | "Glue" block | 9 bytes |

Unknown IDs: the format defines most blocks with a length field so you can skip them; for truly unknown IDs treat the next 4 bytes as a length (the
specification recommends this for forward compatibility **(verify)**). Pause: milliseconds of silence (EAR low after finishing the block's last pulse; see spec).
Pulse engine start set: 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x20, 0x21/0x22, 0x24/0x25, 0x26/0x27, 0x2A, 0x2B; the rest parse-and-skip.
Data blocks: the bit order is MSB first; each bit is two pulses of the bit's length. Standard block 0x10 uses the ROM timings (see `spectrum48k.md`);
pilot count 8063 if the first byte < 128 (header) else 3223 (data). Default pause for 0x10 is given by the block (often 1000 ms).

## SNA (48K)

27-byte header followed by 49,152 bytes of RAM (0x4000-0xFFFF). Total 49,179 bytes.

| Offset | Content |
|---|---|
| 0 | I |
| 1-2 | HL' |
| 3-4 | DE' |
| 5-6 | BC' |
| 7-8 | AF' |
| 9-10 | HL |
| 11-12 | DE |
| 13-14 | BC |
| 15-16 | IY |
| 17-18 | IX |
| 19 | bit 2 = IFF2 (IFF1 is set equal on restore) |
| 20 | R |
| 21-22 | AF |
| 23-24 | SP |
| 25 | interrupt mode |
| 26 | border colour (0-7) |

PC is **not** in the header: recover the little-endian word at saved SP and add two to SP, wrapping at 65536.
Export subtracts two from SP and puts PC in those two bytes of the exported RAM, never the live machine.
Both addresses must be RAM: original SP=0 exports at 0xFFFE and is valid; original SP=0x4000 or 0x4001
cannot be saved. Saved SP=0xFFFF cannot be loaded because the second PC byte would be in ROM.
The overwritten bytes are not erased on load. IFF1 is restored from IFF2, so unequal interrupt flip-flops
cannot round-trip. No CPU instruction is executed to perform the restore.

128K SNA adds PC, paging and TR-DOS fields after the first RAM image, then remaining banks
(131,103 or 147,487 total bytes). It is outside M6 and rejected rather than truncated to 48K.
SNA does not encode timing, hidden CPU latches or complete ULA state.

Layout and stack semantics checked against the
[World of Spectrum SNA reference](https://worldofspectrum.org/faq/reference/formats.htm) on 2026-12-18.

## Z80

Header (all versions, 30 bytes): A, F, C, B, L, H, PC (u16, 0 means v2/v3), SP (u16), I, R (bit 7 stored in byte 12), byte 12 flags (bit 0 = R bit 7, bits 1-3 border colour,
bit 4 SamRom for v1, bit 5 = data compressed for v1; if byte 12 == 255 treat as 1), E, D, C', B', E', D', L', H', A', F', IY, IX, IFF1 (non-zero = EI),
IFF2, byte 29 (bits 0-1 interrupt mode, bit 2 issue 2, bit 3 double interrupt frequency, bits 4-5 video sync, bits 6-7 joystick type).
The main AF pair is bytes 0=A, 1=F (not a little-endian word); alternate AF likewise uses A',F'.
BC/HL/PC/SP start at 2/4/6/8; DE/BC'/DE'/HL' at 13/15/17/19; IY/IX at 23/25; IFF1/IFF2 at 27/28.
Byte 11 contributes only R bits 0-6. Interrupt mode 3 is invalid.

- **v1**: header (PC non-zero) followed by 48K of RAM, compressed if flagged, with end marker `00 ED ED 00`.
- **v2/v3**: PC field is 0. Bytes 30-31 = additional header length (23 for v2, 54 or 55 for v3); then extension: PC (u16), hardware mode (byte 34), last OUT to 0x7FFD (byte 35), Interface 1 ROM flag,
  emulation flags, last OUT to 0xFFFD, 16 AY register bytes, and (v3) T-state counters and extra flags.
  Base-header flag bits 4 and 5 are ignored for these versions.
- After the header: memory blocks `[length: u16][page: u8][data]`. `length` 0xFFFF means 16,384 bytes uncompressed. 48K pages: **4 = 0x8000-0xBFFF, 5 = 0xC000-0xFFFF, 8 = 0x4000-0x7FFF**. 128K: page `n + 3` is RAM bank `n`.
- **Compression** (RLE): `ED ED nn bb` = byte `bb` repeated `nn` times. A single `ED` is stored literally, and the byte after a single `ED` must not start a run (encoder rule).
  Runs of 5 or more are compressed (`ED`-bytes runs of 2 or more must be). v1 blocks end with `00 ED ED 00`; v2/v3 blocks do not (length gives the end).
- M6 accepts mode 0 (48K), mode 1 (48K+Interface 1 when its ROM is not paged), and v3 mode 3
  (48K+MGT when not paged). Mode 3 in v2 is 128K and unsupported. Byte 37 bit 7 converts a
  48K model to 16K and is unsupported; bit 2 requests AY hardware, also outside M6.
  Paged expansion ROMs and extra ROM/RAM page blocks are rejected, not silently discarded.
  Version 3 byte 59 is MGT paging, byte 60 Multiface paging; bytes 61/62 describe the lower
  memory halves (0xFF means ROM, 0 means RAM). Normal 48K has ROM in both halves.
- V3 timing: little-endian word at 55 is the low down-counter (0..17471), byte 57 is the
  rotating quarter index (0..3, starting at 3). For frame phase `t` in 0..69888,
  `low = 17471 - t % 17472`, `high = (t / 17472 + 3) % 4`.
  Inverse: `t = ((high + 1) % 4) * 17472 + (17471 - low)`.
- Write v3 with a 54-byte extension, standard 48K mode and exactly three RAM pages. Compress each
  page independently; use raw 0xFFFF if compression is not smaller. Read v1/v2/v3; require the
  v1 compressed end marker and exact decompressed sizes. Reject zero-count runs, trailing payload,
  missing/duplicate pages and truncated blocks. Input is capped at 256 KiB; decoded RAM is fixed at 48K.
- Only v3 records frame phase. None of these formats preserves HALT, EI delay, WZ/Q/P, queued input,
  debugger state, FLASH frame count or partial-frame raster history. These are portable snapshots,
  not exact internal-machine persistence.

Header offsets, version rules, RLE and timing checked against the
[World of Spectrum Z80 reference](https://worldofspectrum.org/faq/reference/z80format.htm) on 2026-12-18.

## SCR

6,912 bytes: 6,144 bitmap bytes (screen layout order) then 768 attribute bytes. No header. Border colour is not stored (the exporter takes it as a parameter).
