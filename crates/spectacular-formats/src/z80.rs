//! Standard 48K Z80 v1/v2/v3 snapshots with bounded ED ED run-length decoding.
//!
//! Unpaged 48K Interface 1/MGT configurations are accepted; active expansion
//! hardware, extra memory pages and AY state are not emulated by this codec.

use crate::snapshot::{check_input_size, Snapshot, SnapshotRegisters, RAM_SIZE};
use crate::{FormatError, Reader};

const PAGE_SIZE: usize = 16_384;
const QUARTER_TSTATES: u32 = 17_472;

fn encode_rle(input: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(input.len());
    let mut position = 0;
    let mut after_literal_ed = false;
    while position < input.len() {
        let value = input[position];
        if after_literal_ed {
            output.push(value);
            position += 1;
            after_literal_ed = false;
            continue;
        }
        let count = input[position..]
            .iter()
            .take(255)
            .take_while(|byte| **byte == value)
            .count();
        if count >= 5 || (value == 0xED && count >= 2) {
            output.extend_from_slice(&[0xED, 0xED, count as u8, value]);
            position += count;
        } else {
            output.push(value);
            position += 1;
            after_literal_ed = value == 0xED;
        }
    }
    output
}

/// Write standard v3 with a 54-byte extension and pages 8/4/5.
///
/// Each page uses RLE only when smaller than raw data. An absent frame phase
/// is exported as frame start. No hidden-state extensions are emitted.
pub fn write(snapshot: &Snapshot) -> Result<Vec<u8>, FormatError> {
    snapshot.validate()?;
    let regs = &snapshot.regs;
    let mut bytes = vec![0; 86];
    bytes[..2].copy_from_slice(&regs.af.to_be_bytes());
    for (offset, pair) in [
        (2, regs.bc),
        (4, regs.hl),
        (8, regs.sp),
        (13, regs.de),
        (15, regs.bc_alt),
        (17, regs.de_alt),
        (19, regs.hl_alt),
        (23, regs.iy),
        (25, regs.ix),
        (32, regs.pc),
    ] {
        bytes[offset..offset + 2].copy_from_slice(&pair.to_le_bytes());
    }
    bytes[10] = regs.i;
    bytes[11] = regs.r & 127;
    bytes[12] = (regs.r >> 7) | (snapshot.border << 1);
    bytes[21..23].copy_from_slice(&regs.af_alt.to_be_bytes());
    bytes[27] = u8::from(regs.iff1);
    bytes[28] = u8::from(regs.iff2);
    bytes[29] = regs.im;
    bytes[30] = 54;
    bytes[37] = 3;
    let phase = snapshot.frame_phase.unwrap_or(0);
    let low = (QUARTER_TSTATES - 1 - phase % QUARTER_TSTATES) as u16;
    bytes[55..57].copy_from_slice(&low.to_le_bytes());
    bytes[57] = ((phase / QUARTER_TSTATES + 3) % 4) as u8;
    bytes[61] = 255;
    bytes[62] = 255;
    for (page, data) in [8, 4, 5]
        .into_iter()
        .zip(snapshot.ram.as_chunks::<PAGE_SIZE>().0)
    {
        let compressed = encode_rle(data);
        if compressed.len() < PAGE_SIZE {
            bytes.extend_from_slice(&(compressed.len() as u16).to_le_bytes());
            bytes.push(page);
            bytes.extend_from_slice(&compressed);
        } else {
            bytes.extend_from_slice(&0xFFFFu16.to_le_bytes());
            bytes.push(page);
            bytes.extend_from_slice(data);
        }
    }
    Ok(bytes)
}

fn word(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn decode_rle(input: &[u8], output: &mut [u8]) -> Result<(), FormatError> {
    let mut reader = Reader::new(input);
    let mut written: usize = 0;
    while reader.remaining() != 0 {
        let (count, value) = if input[reader.pos()..].starts_with(&[0xED, 0xED]) {
            let run = reader.bytes(4, "Z80 RLE run")?;
            if run[2] == 0 {
                return Err(FormatError::Invalid {
                    what: "zero Z80 run",
                });
            }
            (usize::from(run[2]), run[3])
        } else {
            (1, reader.u8("Z80 literal")?)
        };
        let end = written + count;
        let target = output.get_mut(written..end).ok_or(FormatError::Invalid {
            what: "Z80 RLE output overflow",
        })?;
        target.fill(value);
        written = end;
    }
    if written != output.len() {
        return Err(FormatError::Invalid {
            what: "Z80 RLE output underflow",
        });
    }
    Ok(())
}

/// Read v1 raw/compressed or v2/v3 page-block files, validating the whole image.
///
/// V1 requires its compressed terminator. V3 restores frame phase; earlier
/// versions leave it absent. Hidden CPU latches and raster history are not encoded.
pub fn read(bytes: &[u8]) -> Result<Snapshot, FormatError> {
    check_input_size(bytes)?;
    let mut reader = Reader::new(bytes);
    let header = reader.bytes(30, "Z80 base header")?;
    let flags = if header[12] == 255 { 1 } else { header[12] };
    let regs = SnapshotRegisters {
        af: u16::from_be_bytes([header[0], header[1]]),
        bc: word(header, 2),
        hl: word(header, 4),
        pc: word(header, 6),
        sp: word(header, 8),
        i: header[10],
        r: (header[11] & 127) | ((flags & 1) << 7),
        de: word(header, 13),
        bc_alt: word(header, 15),
        de_alt: word(header, 17),
        hl_alt: word(header, 19),
        af_alt: u16::from_be_bytes([header[21], header[22]]),
        iy: word(header, 23),
        ix: word(header, 25),
        iff1: header[27] != 0,
        iff2: header[28] != 0,
        im: header[29] & 3,
    };
    let mut snapshot = Snapshot {
        regs,
        border: (flags >> 1) & 7,
        ..Snapshot::default()
    };
    if snapshot.regs.pc != 0 {
        if flags & 16 != 0 {
            return Err(FormatError::Unsupported {
                what: "Z80 v1 SamRom",
            });
        }
        let data = reader.bytes(reader.remaining(), "Z80 v1 RAM")?;
        if flags & 32 != 0 {
            let payload = data
                .strip_suffix(&[0, 0xED, 0xED, 0])
                .ok_or(FormatError::Invalid {
                    what: "missing Z80 v1 terminator",
                })?;
            decode_rle(payload, &mut snapshot.ram[..])?;
        } else {
            if data.len() < RAM_SIZE {
                return Err(FormatError::Truncated { what: "Z80 v1 RAM" });
            }
            if data.len() != RAM_SIZE {
                return Err(FormatError::Invalid {
                    what: "Z80 v1 RAM length",
                });
            }
            snapshot.ram.copy_from_slice(data);
        }
    } else {
        let length = reader.u16("Z80 extension length")?;
        if !matches!(length, 23 | 54 | 55) {
            return Err(FormatError::Invalid {
                what: "Z80 extension length",
            });
        }
        let extension = reader.bytes(usize::from(length), "Z80 extension")?;
        let v3 = length != 23;
        let mode = extension[2];
        if !(mode == 0 || mode == 1 || (v3 && mode == 3)) {
            return Err(FormatError::Unsupported {
                what: "Z80 hardware mode",
            });
        }
        if extension[4] != 0 || extension[5] & 0x84 != 0 {
            return Err(FormatError::Unsupported {
                what: "Z80 expansion hardware or 16K model",
            });
        }
        snapshot.regs.pc = word(extension, 0);
        if v3 {
            if extension[27] != 0
                || extension[28] != 0
                || extension[29] != 255
                || extension[30] != 255
            {
                return Err(FormatError::Unsupported {
                    what: "Z80 expansion ROM/RAM mapping",
                });
            }
            let low = u32::from(word(extension, 23));
            let high = u32::from(extension[25]);
            if low >= QUARTER_TSTATES || high > 3 {
                return Err(FormatError::Invalid {
                    what: "Z80 frame timing",
                });
            }
            snapshot.frame_phase =
                Some(((high + 1) % 4) * QUARTER_TSTATES + (QUARTER_TSTATES - 1 - low));
        }
        let mut seen = [false; 3];
        while reader.remaining() != 0 {
            let length = reader.u16("Z80 page length")?;
            let page = reader.u8("Z80 page number")?;
            let index = match page {
                8 => 0,
                4 => 1,
                5 => 2,
                _ => {
                    return Err(FormatError::Invalid {
                        what: "Z80 48K page number",
                    })
                }
            };
            if seen[index] {
                return Err(FormatError::Invalid {
                    what: "duplicate Z80 RAM page",
                });
            }
            seen[index] = true;
            let output = &mut snapshot.ram[index * PAGE_SIZE..(index + 1) * PAGE_SIZE];
            if length == 0xFFFF {
                output.copy_from_slice(reader.bytes(PAGE_SIZE, "Z80 raw page")?);
            } else {
                decode_rle(
                    reader.bytes(usize::from(length), "Z80 compressed page")?,
                    output,
                )?;
            }
        }
        if seen != [true; 3] {
            return Err(FormatError::Invalid {
                what: "missing Z80 RAM page",
            });
        }
    }
    snapshot.validate()?;
    Ok(snapshot)
}
