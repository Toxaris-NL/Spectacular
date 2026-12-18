use spectacular_formats::snapshot::{Snapshot, SnapshotRegisters, RAM_SIZE};
use spectacular_formats::{sna, FormatError};

fn fixture() -> Vec<u8> {
    let mut bytes = vec![
        0x3F, 0x22, 0x11, 0x44, 0x33, 0x66, 0x55, 0x88, 0x77, 0xAA, 0x99, 0xCC, 0xBB, 0xEE, 0xDD,
        0x34, 0x12, 0x78, 0x56, 4, 0xFE, 0xBC, 0x9A, 0x00, 0xFF, 2, 5,
    ];
    bytes.resize(27 + RAM_SIZE, 0xA5);
    bytes[27 + 0xBF00..27 + 0xBF02].copy_from_slice(&[0x68, 0x24]);
    bytes
}

fn expected_registers() -> SnapshotRegisters {
    SnapshotRegisters {
        af: 0x9ABC,
        bc: 0xDDEE,
        de: 0xBBCC,
        hl: 0x99AA,
        af_alt: 0x7788,
        bc_alt: 0x5566,
        de_alt: 0x3344,
        hl_alt: 0x1122,
        ix: 0x5678,
        iy: 0x1234,
        sp: 0xFF02,
        pc: 0x2468,
        i: 0x3F,
        r: 0xFE,
        iff1: true,
        iff2: true,
        im: 2,
    }
}

#[test]
fn reads_independent_header_and_stack_without_erasing_ram() {
    let bytes = fixture();
    let state = sna::read(&bytes).unwrap();
    assert_eq!(state.regs, expected_registers());
    assert_eq!(state.border, 5);
    assert_eq!(state.frame_phase, None);
    assert_eq!(&state.ram[..], &bytes[27..]);
    let mut wrapped = bytes;
    wrapped[23..25].copy_from_slice(&0xFFFEu16.to_le_bytes());
    let state = sna::read(&wrapped).unwrap();
    assert_eq!(state.regs.pc, 0xA5A5);
    assert_eq!(state.regs.sp, 0);
}

#[test]
fn writes_standard_bytes_with_only_documented_round_trip_losses() {
    let mut original = Snapshot {
        regs: expected_registers(),
        ram: Box::new([0xCC; RAM_SIZE]),
        border: 5,
        frame_phase: Some(123),
    };
    original.regs.iff1 = false;
    let before = original.clone();
    let bytes = sna::write(&original).unwrap();
    assert_eq!(original, before);
    assert_eq!(bytes.len(), 49_179);
    assert_eq!(&bytes[..27], &fixture()[..27]);
    let restored = sna::read(&bytes).unwrap();
    let mut expected = original;
    expected.regs.iff1 = true;
    expected.frame_phase = None;
    expected.ram[0xBF00..0xBF02].copy_from_slice(&[0x68, 0x24]);
    assert_eq!(restored, expected);
}

#[test]
fn stack_boundaries_and_interrupt_normalization() {
    let mut state = Snapshot::default();
    state.regs.pc = 0x1234;
    for (sp, valid) in [
        (0, true),
        (0x4000, false),
        (0x4001, false),
        (0x4002, true),
        (0xFFFF, true),
    ] {
        state.regs.sp = sp;
        if valid {
            let loaded = sna::read(&sna::write(&state).unwrap()).unwrap();
            assert_eq!(loaded.regs.sp, sp);
            assert_eq!(loaded.regs.pc, 0x1234);
        } else {
            assert!(matches!(
                sna::write(&state),
                Err(FormatError::Invalid { .. })
            ));
        }
    }
    let mut bytes = fixture();
    bytes[19] = 0;
    let loaded = sna::read(&bytes).unwrap();
    assert!(!loaded.regs.iff1 && !loaded.regs.iff2);
}

#[test]
fn rejects_bad_sizes_fields_and_stack_locations() {
    let bytes = fixture();
    for length in [0, 26, 1000, 49_178] {
        assert!(matches!(
            sna::read(&bytes[..length]),
            Err(FormatError::Truncated { .. })
        ));
    }
    let mut extended = bytes.clone();
    extended.resize(131_103, 0);
    assert!(matches!(
        sna::read(&extended),
        Err(FormatError::Unsupported { .. })
    ));
    for (offset, value) in [(25, 3), (26, 8)] {
        let mut bad = bytes.clone();
        bad[offset] = value;
        assert!(matches!(sna::read(&bad), Err(FormatError::Invalid { .. })));
    }
    for sp in [0u16, 0x3FFF, 0xFFFF] {
        let mut bad = bytes.clone();
        bad[23..25].copy_from_slice(&sp.to_le_bytes());
        assert!(matches!(sna::read(&bad), Err(FormatError::Invalid { .. })));
    }
    let mut state = Snapshot::default();
    state.regs.im = 3;
    assert!(sna::write(&state).is_err());
}
