# File formats

All multi-byte values are little-endian. Verify items against the specs linked in `links.md` before implementing. Every parser is defensive
(AGENTS.md rule 6): validate lengths, no panics, cap allocations by the actual input size.

## TAP

A sequence of blocks: `[len: u16][data: len bytes]`. Within `data`: first byte is the **flag** (0x00 header, 0xFF data by convention), last byte is the
**checksum** (XOR of all preceding bytes, including the flag).

Header block (len = 19): flag 0x00, `type` (0 Program, 1 Number array, 2 Character array, 3 Code), `name` (10 bytes, space padded),
`data_length` (u16), `param1` (u16: autostart line for Program, start address for Code), `param2` (u16: variables offset for Program, 32768 for Code), checksum.

Parsing: read blocks until the input ends; a trailing partial block is an error (or tolerated with a warning in a lenient mode).
Writing (SAVE trap): append `[len][flag][data][checksum]` for each block saved; header then data.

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

PC is **not** in the header: it is on the stack (at SP). On load: PC = word at SP, SP += 2. On save (48K): push PC onto the stack first (SP -= 2, write PC into RAM
at SP), then SP in the header points to it; this modifies two RAM bytes (which is why SNA saving traditionally used NMI/RETN semantics).
128K SNA: 49,179 bytes + 4 extra bytes (PC u16, last write to 0x7FFD, TR-DOS ROM flag), then the remaining 16K banks (total 131,103 or 147,487 bytes). **(verify)**

## Z80

Header (all versions, 30 bytes): A, F, C, B, L, H, PC (u16, 0 means v2/v3), SP (u16), I, R (bit 7 stored in byte 12), byte 12 flags (bit 0 = R bit 7, bits 1-3 border colour,
bit 4 SamRam, bit 5 = data compressed for v1; if byte 12 == 255 treat as 1), E, D, C', B', E', D', L', H', A', F', IY, IX, IFF1 (non-zero = EI),
IFF2, byte 29 (bits 0-1 interrupt mode, bit 2 issue 2, bit 3 double interrupt frequency, bits 4-5 video sync, bits 6-7 joystick type). **(verify offsets/field order against the spec)**

- **v1**: header (PC non-zero) followed by 48K of RAM, compressed if flagged, with end marker `00 ED ED 00`.
- **v2/v3**: PC field is 0. Bytes 30-31 = additional header length (23 for v2, 54 or 55 for v3); then extension: PC (u16), hardware mode (byte 34), last OUT to 0x7FFD (byte 35), Interface 1 ROM flag,
  emulation flags, last OUT to 0xFFFD, 16 AY register bytes, and (v3) T-state counters and extra flags. Hardware mode values differ between v2 and v3 (48K = 0 in both; 128K = 3 in v2, 4 in v3). **(verify)**
- After the header: memory blocks `[length: u16][page: u8][data]`. `length` 0xFFFF means 16,384 bytes uncompressed. 48K pages: **4 = 0x8000-0xBFFF, 5 = 0xC000-0xFFFF, 8 = 0x4000-0x7FFF**. 128K: page `n + 3` is RAM bank `n`.
- **Compression** (RLE): `ED ED nn bb` = byte `bb` repeated `nn` times. A single `ED` is stored literally, and the byte after a single `ED` must not start a run (encoder rule).
  Runs of 5 or more are compressed (`ED`-bytes runs of 2 or more must be). v1 blocks end with `00 ED ED 00`; v2/v3 blocks do not (length gives the end).
- Write only v3 (48K first). Read v1/v2/v3.

## SCR

6,912 bytes: 6,144 bitmap bytes (screen layout order) then 768 attribute bytes. No header. Border colour is not stored (the exporter takes it as a parameter).
