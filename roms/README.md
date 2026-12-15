# ROMs

Put ROM images here. See `docs/ROMS.md` for details and licensing notes.

| Machine | File(s) | Size |
|---|---|---|
| 48K, original Sinclair ROM | your 48K ROM image | 16,384 bytes |
| 48K, OpenSE BASIC (open source) | your OpenSE ROM image | 16,384 bytes (verify the variant you use) |
| 128K (later) | two 16K ROMs | 2 x 16,384 bytes |

File names are free. Spectacular selects ROMs in `spectacular.toml`:

```toml
[rom]
rom48 = "roms/48.rom"
```

`roms/*` is gitignored. Commit the OpenSE ROM only after checking its licence terms, and update
`.gitignore` explicitly if you do. The original Sinclair ROM must not be committed.
