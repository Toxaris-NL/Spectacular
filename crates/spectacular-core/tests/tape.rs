use spectacular_core::{
    formats::tap,
    tape::{Deck, LoadMode, Phase, Transport},
};

fn deck(raw: &[u8]) -> Deck {
    let mut bytes = u16::try_from(raw.len()).unwrap().to_le_bytes().to_vec();
    bytes.extend_from_slice(raw);
    let mut deck = Deck::default();
    deck.insert(tap::read(&bytes).unwrap());
    deck
}

fn duration(raw: &[u8]) -> u64 {
    let pilot = if raw[0] < 128 { 8063 } else { 3223 };
    u64::from(pilot * 2168 + 667 + 735 + 3_500_000u32)
        + raw
            .iter()
            .map(|b| u64::from(b.count_ones() * 2 * 1710 + (8 - b.count_ones()) * 2 * 855))
            .sum::<u64>()
}

#[test]
fn exact_pilot_sync_and_msb_first_data_edges_include_the_checksum() {
    for raw in [[0, 0xA5, 0xA5], [0xFF, 0x81, 0x7E]] {
        let mut deck = deck(&raw);
        assert_eq!(deck.status().mode, LoadMode::Accelerated);
        assert_eq!(deck.status().transport, Transport::Stopped);
        assert!(!deck.ear());
        deck.play().unwrap();
        let count = if raw[0] < 128 { 8063 } else { 3223 };
        for pulse in 0..count {
            deck.advance(2167);
            assert_eq!(deck.ear(), pulse % 2 != 0);
            deck.advance(1);
            assert_eq!(deck.ear(), pulse % 2 == 0);
        }
        assert_eq!(deck.status().phase, Phase::Sync1);
        deck.advance(666);
        assert!(deck.ear());
        deck.advance(1);
        assert!(!deck.ear());
        assert_eq!(deck.status().phase, Phase::Sync2);
        deck.advance(735);
        assert!(deck.ear());
        for (byte_index, byte) in raw.iter().enumerate() {
            assert_eq!(deck.status().byte_index, byte_index);
            for bit in (0..8).rev() {
                for half in 0..2 {
                    let length = if byte & (1 << bit) == 0 { 855 } else { 1710 };
                    let before = deck.ear();
                    deck.advance(length - 1);
                    assert_eq!(deck.ear(), before);
                    deck.advance(1);
                    if byte_index == 2 && bit == 0 && half == 1 {
                        assert_eq!(deck.status().phase, Phase::Settling);
                        assert_eq!(deck.ear(), !before);
                    } else {
                        assert_eq!(deck.ear(), !before);
                    }
                }
            }
        }
        deck.advance(3499);
        assert!(deck.ear());
        deck.advance(1);
        assert_eq!(deck.status().phase, Phase::Pause);
        assert!(!deck.ear());
        deck.advance(3_496_499);
        assert_eq!(deck.status().transport, Transport::Playing);
        deck.advance(1);
        assert_eq!(deck.status().transport, Transport::EndOfTape);
        assert!(!deck.ear());
        assert!(deck.play().is_err());
    }
}

#[test]
fn arbitrary_advance_chunks_match_exact_multiblock_boundaries() {
    let tape = tap::read(&[3, 0, 0, 0x80, 0x80, 2, 0, 0xFF, 0xFF]).unwrap();
    let mut whole = Deck::default();
    whole.insert(tape);
    whole.play().unwrap();
    let total = duration(&[0, 0x80, 0x80]) + duration(&[0xFF, 0xFF]);
    let mut chunked = whole.clone();
    for time in [2168, 667, duration(&[0, 0x80, 0x80]) - 2835, 1, total] {
        whole.advance(time);
        let mut left = time;
        while left > 0 {
            let chunk = left.min(9973);
            chunked.advance(chunk);
            left -= chunk;
        }
        assert_eq!(whole, chunked);
        let before = whole.clone();
        whole.advance(0);
        assert_eq!(whole, before);
    }
    assert_eq!(whole.status().block_index, 2);
    assert_eq!(whole.status().transport, Transport::EndOfTape);
}

#[test]
fn transport_preserves_position_and_reports_invalid_actions_without_mutation() {
    let mut deck = Deck::default();
    assert!(deck.play().is_err());
    deck.insert(tap::read(&[]).unwrap());
    assert_eq!(deck.status().transport, Transport::Empty);
    assert!(deck.play().is_err());
    deck.insert(tap::read(&[2, 0, 0, 0, 2, 0, 0xFF, 0xFF]).unwrap());
    deck.play().unwrap();
    deck.advance(2222);
    let playing = deck.clone();
    assert!(deck.set_mode(LoadMode::Instant).is_err());
    assert_eq!(deck, playing);
    deck.stop();
    let stopped = deck.clone();
    deck.advance(123456);
    assert_eq!(deck, stopped);
    assert!(!deck.ear());
    deck.play().unwrap();
    assert_eq!(deck, playing);
    let before = deck.clone();
    assert!(deck.select_block(2).is_err());
    assert_eq!(deck, before);
    deck.select_block(1).unwrap();
    assert_eq!(deck.status().block_index, 1);
    assert_eq!(deck.status().phase, Phase::Pilot);
    assert_eq!(deck.status().elapsed_tstates, 0);
    assert_eq!(deck.status().transport, Transport::Stopped);
    deck.set_mode(LoadMode::Realtime).unwrap();
    deck.rewind();
    assert_eq!(deck.status().block_index, 0);
    assert_eq!(deck.status().mode, LoadMode::Realtime);
}
