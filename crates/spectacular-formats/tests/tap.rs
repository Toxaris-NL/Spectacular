use spectacular_formats::{tap, FormatError};

fn framed(raw: &[u8]) -> Vec<u8> {
    let mut bytes = u16::try_from(raw.len()).unwrap().to_le_bytes().to_vec();
    bytes.extend_from_slice(raw);
    bytes
}

#[test]
fn decodes_all_headers_without_losing_binary_names_or_parameters() {
    for (kind, expected) in [
        (0, tap::HeaderType::Program),
        (1, tap::HeaderType::NumberArray),
        (2, tap::HeaderType::CharacterArray),
        (3, tap::HeaderType::Code),
    ] {
        let mut raw = vec![
            0, kind, b'A', 0xFF, 0, b' ', b'B', b'C', b'D', b'E', b'F', b'G', 0x34, 0x12, 0x78,
            0x56, 0xBC, 0x9A,
        ];
        raw.push(raw.iter().fold(0, |xor, byte| xor ^ byte));
        let tape = tap::read(&framed(&raw)).unwrap();
        let block = &tape.blocks()[0];
        let header = block.header().unwrap();
        assert_eq!(header.kind, expected);
        assert_eq!(
            header.name,
            [b'A', 0xFF, 0, b' ', b'B', b'C', b'D', b'E', b'F', b'G']
        );
        assert_eq!(
            (header.data_length, header.param1, header.param2),
            (0x1234, 0x5678, 0x9ABC)
        );
        assert_eq!(block.raw(), raw);
        assert_eq!(block.flag(), 0);
        assert_eq!(block.payload(), &raw[1..18]);
        assert!(block.checksum_valid());
    }
}

#[test]
fn retains_bad_checksums_and_nonstandard_blocks() {
    let bytes = [framed(&[0xFF, 0x12, 0xED]), framed(&[0x81, 0, 0x80])].concat();
    let tape = tap::read(&bytes).unwrap();
    assert!(tape.blocks()[0].checksum_valid());
    assert!(!tape.blocks()[1].checksum_valid());
    assert_eq!(tape.blocks()[1].raw(), &[0x81, 0, 0x80]);
    assert!(tape.blocks().iter().all(|block| block.header().is_none()));
    let mut unknown_header = vec![0; 19];
    unknown_header[1] = 4;
    assert!(tap::read(&framed(&unknown_header)).unwrap().blocks()[0]
        .header()
        .is_none());
    assert!(tap::read(&[]).unwrap().blocks().is_empty());
}

#[test]
fn rejects_structural_errors_and_trailing_partial_input() {
    for bytes in [vec![2], vec![3, 0, 0xFF, 0], vec![0xFF, 0xFF, 0]] {
        assert!(matches!(
            tap::read(&bytes),
            Err(FormatError::Truncated { .. })
        ));
    }
    for bytes in [vec![0, 0], vec![1, 0, 0xFF]] {
        assert!(matches!(
            tap::read(&bytes),
            Err(FormatError::Invalid { .. })
        ));
    }
    let mut bytes = framed(&[0xFF, 0xFF]);
    bytes.push(5);
    assert!(matches!(
        tap::read(&bytes),
        Err(FormatError::Truncated { .. })
    ));
    for length in 0..256 {
        let bytes: Vec<_> = (0..length).map(|i| (i * 73 + length * 19) as u8).collect();
        let _ = tap::read(&bytes);
    }
}

#[test]
fn accepts_limits_and_rejects_the_first_byte_or_block_over_them() {
    let blocks = framed(&[0, 0]).repeat(4096);
    assert_eq!(tap::read(&blocks).unwrap().blocks().len(), 4096);
    assert!(matches!(
        tap::read(&[blocks, framed(&[0, 0])].concat()),
        Err(FormatError::Unsupported { .. })
    ));
    let mut bytes = Vec::new();
    while bytes.len() < 16 * 1024 * 1024 {
        let length = (16 * 1024 * 1024 - bytes.len() - 2).min(65535);
        bytes.extend_from_slice(&u16::try_from(length).unwrap().to_le_bytes());
        bytes.resize(bytes.len() + length, 0);
    }
    assert!(tap::read(&bytes).is_ok());
    bytes.push(0);
    assert!(matches!(
        tap::read(&bytes),
        Err(FormatError::Unsupported { .. })
    ));
}
