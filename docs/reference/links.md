# External sources

## Z80
- Z80 Documented, Sean Young: http://www.z80.info/zip/z80-documented.pdf (mirror: http://datasheets.chipdb.org/Zilog/Z80/z80-documented-0.90.pdf).
  `scripts/fetch-testdata -Docs` downloads it into `docs/reference/external/` (not committed).
- Decoding Z80 opcodes (Cristian Dinu): http://www.z80.info/decoding.htm. The x/y/z/p/q scheme used here.
- MEMPTR / WZ notes ("MEMPTR, esoteric register of the Z80", Boo-boo and others). Search for the document; also covered in Z80 Documented.
- Undocumented flags SCF/CCF: https://github.com/hoglet67/Z80Decoder/wiki/Undocumented-Flags
- Z80 user manual (Zilog UM0080) for official instruction semantics and timings.

## Test data
- SingleStepTests/z80: https://github.com/SingleStepTests/z80
- z80test (Patrik Rak): https://github.com/raxoft/z80test
- Fuse core tests: https://github.com/fuse-emulator/fuse (z80/tests/)
- zexdoc/zexall: Z80 instruction exerciser (supplied by you)

## Emulator implementations
- rustzx: https://github.com/rustzx/rustzx (ZX Spectrum emulator written in Rust).

## Spectrum
- ZX Spectrum Vault: https://github.com/ZXSpectrumVault
- World of Spectrum FAQ reference section (file formats, hardware): https://worldofspectrum.org/faq/reference/
  - TZX format: https://worldofspectrum.org/TZXformat.html **(verify URL; the spec is also mirrored by other sites)**
  - Z80 snapshot format: https://worldofspectrum.org/faq/reference/z80format.htm
  - SNA: https://worldofspectrum.org/faq/reference/formats.htm
- "The ZX Spectrum ULA" (Chris Smith): detailed ULA, contention and floating bus.
- ZX Spectrum ROM disassembly (Logan/O'Hara; also in SkoolKit's `rom.skool`) for ROM routine addresses.
- SkoolKit documentation (snapshot and tape formats, 48K ROM annotations): https://skoolkit.ca
- z88dk: https://github.com/z88dk/z88dk (z80asm, zcc, appmake, z88dk-ticks, z88dk-dis)
- OpenSE BASIC: search "OpenSE BASIC ROM" (open-source 48K ROM replacement).
