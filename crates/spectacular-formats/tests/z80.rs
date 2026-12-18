use spectacular_formats::snapshot::{Snapshot, SnapshotRegisters, MAX_SNAPSHOT_SIZE, RAM_SIZE};
use spectacular_formats::{z80, FormatError};

fn header() -> Vec<u8> {
    vec![
        0x12, 0x34, 0x78, 0x56, 0xBC, 0x9A, 0x00, 0x80, 0x00, 0xFF, 0x3F, 0xE5, 11, 0xF0, 0xDE,
        0x22, 0x11, 0x44, 0x33, 0x66, 0x55, 0x77, 0x88, 0xAA, 0x99, 0xCC, 0xBB, 1, 0, 2,
    ]
}

fn expected_registers() -> SnapshotRegisters {
    SnapshotRegisters {
        af: 0x1234,
        bc: 0x5678,
        de: 0xDEF0,
        hl: 0x9ABC,
        af_alt: 0x7788,
        bc_alt: 0x1122,
        de_alt: 0x3344,
        hl_alt: 0x5566,
        ix: 0xBBCC,
        iy: 0x99AA,
        sp: 0xFF00,
        pc: 0x8000,
        i: 0x3F,
        r: 0xE5,
        iff1: true,
        iff2: false,
        im: 2,
    }
}

fn runs(value: u8, mut count: usize) -> Vec<u8> {
    let mut result = Vec::new();
    while count > 0 {
        let run = count.min(255);
        result.extend_from_slice(&[0xED, 0xED, run as u8, value]);
        count -= run;
    }
    result
}

fn extended(length: u16, mode: u8) -> Vec<u8> {
    let mut bytes = header();
    bytes[6..8].fill(0);
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.resize(32 + usize::from(length), 0);
    bytes[32..34].copy_from_slice(&0x8000u16.to_le_bytes());
    bytes[34] = mode;
    if length >= 54 {
        bytes[55..57].copy_from_slice(&17471u16.to_le_bytes());
        bytes[57] = 3;
        bytes[61] = 255;
        bytes[62] = 255;
    }
    for (page, value, compressed) in [(5, 0xC0, true), (8, 0x40, false), (4, 0x80, true)] {
        let data = if compressed {
            runs(value, 16_384)
        } else {
            vec![value; 16_384]
        };
        let size = if compressed {
            data.len() as u16
        } else {
            0xFFFF
        };
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes.push(page);
        bytes.extend_from_slice(&data);
    }
    bytes
}

#[test]
fn v1_raw_registers_r_high_bit_and_compatibility() {
    let mut bytes = header();
    bytes.resize(30 + RAM_SIZE, 0xA5);
    let state = z80::read(&bytes).unwrap();
    assert_eq!(state.regs, expected_registers());
    assert_eq!(state.border, 5);
    assert_eq!(state.frame_phase, None);
    assert!(state.ram.iter().all(|byte| *byte == 0xA5));
    bytes[12] = 10;
    assert_eq!(z80::read(&bytes).unwrap().regs.r, 0x65);
    bytes[12] = 255;
    let state = z80::read(&bytes).unwrap();
    assert_eq!(state.regs.r, 0xE5);
    assert_eq!(state.border, 0);
}

#[test]
fn v1_compression_literal_ed_long_runs_and_terminator() {
    let mut bytes = header();
    bytes[12] |= 32;
    bytes.extend_from_slice(&[0xED, 0, 0xED, 0xED, 4, 0]);
    bytes.extend_from_slice(&runs(0xA5, RAM_SIZE - 7));
    bytes.push(0xED);
    bytes.extend_from_slice(&[0, 0xED, 0xED, 0]);
    let state = z80::read(&bytes).unwrap();
    assert_eq!(&state.ram[..6], &[0xED, 0, 0, 0, 0, 0]);
    assert!(state.ram[6..RAM_SIZE - 1].iter().all(|byte| *byte == 0xA5));
    assert_eq!(state.ram[RAM_SIZE - 1], 0xED);
    bytes.truncate(bytes.len() - 4);
    assert!(z80::read(&bytes).is_err());
}

#[test]
fn all_extended_versions_map_shuffled_raw_and_compressed_pages() {
    for length in [23, 54, 55] {
        let mut bytes = extended(length, 0);
        // These base-header bits have no meaning in extended files.
        bytes[12] |= 0x30;
        let state = z80::read(&bytes).unwrap();
        assert_eq!(state.regs, expected_registers());
        assert_eq!(state.border, 5);
        assert_eq!(state.frame_phase, if length == 23 { None } else { Some(0) });
        for (page, value) in state
            .ram
            .as_chunks::<16_384>()
            .0
            .iter()
            .zip([0x40, 0x80, 0xC0])
        {
            assert!(page.iter().all(|byte| *byte == value));
        }
        bytes[32..34].fill(0);
        assert_eq!(z80::read(&bytes).unwrap().regs.pc, 0);
    }
}

#[test]
fn version_specific_hardware_and_expansion_state() {
    for (length, mode, accepted) in [
        (23, 0, true),
        (23, 1, true),
        (23, 3, false),
        (54, 1, true),
        (54, 3, true),
        (55, 3, true),
        (54, 2, false),
        (54, 4, false),
        (54, 7, false),
    ] {
        let result = z80::read(&extended(length, mode));
        assert_eq!(result.is_ok(), accepted, "length={length} mode={mode}");
        if !accepted {
            assert!(matches!(result, Err(FormatError::Unsupported { .. })));
        }
    }
    for (offset, value) in [
        (36, 255),
        (37, 128),
        (37, 4),
        (59, 255),
        (60, 255),
        (61, 0),
        (62, 0),
    ] {
        let mut bytes = extended(54, 0);
        bytes[offset] = value;
        assert!(matches!(
            z80::read(&bytes),
            Err(FormatError::Unsupported { .. })
        ));
    }
    let mut bytes = header();
    bytes[12] |= 16;
    bytes.resize(30 + RAM_SIZE, 0);
    assert!(matches!(
        z80::read(&bytes),
        Err(FormatError::Unsupported { .. })
    ));
}

#[test]
fn truncated_headers_and_pages() {
    let good = extended(54, 0);
    for cut in [0, 1, 29, 30, 31, 32, 85, 86, 87, 100, good.len() - 1] {
        assert!(z80::read(&good[..cut]).is_err(), "cut={cut}");
    }
}

#[test]
fn writer_standard_header_pages_and_compression_boundary() {
    let mut state = Snapshot {
        regs: expected_registers(),
        border: 5,
        frame_phase: Some(0),
        ..Snapshot::default()
    };
    for (index, byte) in state.ram[..16_384].iter_mut().enumerate() {
        *byte = (index % 251) as u8;
    }
    state.ram[16_384..32_768].fill(0xED);
    state.ram[32_768..].fill(1);
    state.ram[32_768..32_775].copy_from_slice(&[0xED, 0, 0, 0, 0, 0, 0]);
    let before = state.clone();
    let bytes = z80::write(&state).unwrap();
    assert_eq!(state, before);
    let mut base = header();
    base[6..8].fill(0);
    base[11] &= 127;
    assert_eq!(&bytes[..30], &base);
    assert_eq!(&bytes[30..35], &[54, 0, 0, 0x80, 0]);
    assert_eq!(&bytes[55..58], &[0x3F, 0x44, 3]);
    assert_eq!(&bytes[61..63], &[255, 255]);
    assert_eq!(&bytes[86..89], &[255, 255, 8]);
    assert_eq!(&bytes[89..89 + 16_384], &state.ram[..16_384]);
    let page2 = 89 + 16_384;
    assert_eq!(bytes[page2 + 2], 4);
    assert_eq!(&bytes[page2 + 3..page2 + 7], &[0xED, 0xED, 255, 0xED]);
    let page2_length = usize::from(u16::from_le_bytes([bytes[page2], bytes[page2 + 1]]));
    let page3 = page2 + 3 + page2_length;
    assert_eq!(bytes[page3 + 2], 5);
    assert_eq!(&bytes[page3 + 3..page3 + 9], &[0xED, 0, 0xED, 0xED, 5, 0]);
    assert_eq!(z80::read(&bytes).unwrap(), state);
}

#[test]
fn writer_frame_timing_and_pc_zero_have_independent_expected_values() {
    let mut state = Snapshot::default();
    for (phase, low, high) in [
        (0, 17471u16, 3),
        (17471, 0, 3),
        (17472, 17471, 0),
        (34943, 0, 0),
        (34944, 17471, 1),
        (52415, 0, 1),
        (52416, 17471, 2),
        (69887, 0, 2),
    ] {
        state.frame_phase = Some(phase);
        let bytes = z80::write(&state).unwrap();
        assert_eq!(&bytes[55..57], &low.to_le_bytes());
        assert_eq!(bytes[57], high);
        assert_eq!(z80::read(&bytes).unwrap(), state);
    }
    state.frame_phase = Some(69888);
    assert!(z80::write(&state).is_err());
}

#[test]
fn generated_ram_and_ed_heavy_data_round_trip() {
    let mut state = Snapshot {
        frame_phase: Some(12345),
        ..Snapshot::default()
    };
    let mut seed = 0xBADC0FFEu32;
    for pattern in 0..5 {
        for byte in state.ram.iter_mut() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            *byte = match pattern {
                0 => (seed >> 24) as u8,
                1 => {
                    if seed & 3 != 0 {
                        0xED
                    } else {
                        0
                    }
                }
                2 => 0xED,
                3 => 0,
                _ => (seed & 7) as u8,
            };
        }
        assert_eq!(z80::read(&z80::write(&state).unwrap()).unwrap(), state);
    }
}
#[test]
fn invalid_pages_lengths_runs_fields_and_input_bounds() {
    let good = extended(54, 0);
    for page in [99, 8] {
        let mut bad = good.clone();
        bad[88] = page;
        assert!(matches!(z80::read(&bad), Err(FormatError::Invalid { .. })));
    }
    let mut bad = good.clone();
    bad.truncate(86);
    assert!(z80::read(&bad).is_err());
    for data in [
        vec![0xED],
        vec![0xED, 0xED],
        vec![0xED, 0xED, 5],
        vec![0xED, 0xED, 0, 0xA5],
        runs(1, 16_385),
        [runs(1, 16_384), vec![0]].concat(),
    ] {
        let mut bytes = good[..86].to_vec();
        bytes.extend_from_slice(&(data.len() as u16).to_le_bytes());
        bytes.push(8);
        bytes.extend_from_slice(&data);
        assert!(z80::read(&bytes).is_err());
    }
    for (offset, value) in [(29, 3), (30, 24), (55, 255), (56, 255), (57, 4)] {
        let mut bad = good.clone();
        bad[offset] = value;
        assert!(z80::read(&bad).is_err());
    }
    assert!(z80::read(&vec![0; MAX_SNAPSHOT_SIZE + 1]).is_err());
    for length in 0..256 {
        let data: Vec<u8> = (0..length).map(|i| (i * 73 + length) as u8).collect();
        assert!(z80::read(&data).is_err());
    }
}
