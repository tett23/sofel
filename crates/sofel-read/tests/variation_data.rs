//! Variation data readers and their bounds (ADR 0027, ADR 0030 I05).

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use sofel_read::item_variation::ItemVariationStore;
use sofel_read::{
    Diagnostic, Kind, Severity, Tag, delta_set_index_map::DeltaSetIndexMap, item_variation,
};

fn store(word_count: u16, rows: &[u8], items: u16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(1u16.to_be_bytes());
    out.extend(12u32.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend(16u32.to_be_bytes());
    out.extend(0u16.to_be_bytes());
    out.extend(3u16.to_be_bytes());
    out.extend(items.to_be_bytes());
    out.extend(word_count.to_be_bytes());
    out.extend(3u16.to_be_bytes());
    for i in 0..3u16 {
        out.extend(i.to_be_bytes());
    }
    out.extend(rows);
    out
}

fn diagnostics(bytes: &[u8]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    item_variation::validate(bytes, Tag::new(b"HVAR"), 7, None, &mut |d| out.push(d));
    out
}

#[test]
fn adr0030_i5_delta_rows_and_boundaries() {
    let mut rows = Vec::new();
    rows.extend((-300i16).to_be_bytes());
    rows.extend(400i16.to_be_bytes());
    rows.push((-5i8).to_be_bytes()[0]);
    rows.extend(1000i16.to_be_bytes());
    rows.extend((-2000i16).to_be_bytes());
    rows.push(7);
    let bytes = store(2, &rows, 2);
    let view = ItemVariationStore::new(&bytes).unwrap();
    let data = view.item_data(0).unwrap();
    assert_eq!((data.item_count, data.word_delta_count), (2, 2));
    assert_eq!(
        [data.delta(0, 0), data.delta(0, 1), data.delta(0, 2)],
        [Some(-300), Some(400), Some(-5)]
    );
    assert_eq!(
        [data.delta(1, 0), data.delta(1, 1), data.delta(1, 2)],
        [Some(1000), Some(-2000), Some(7)]
    );
    assert_eq!(data.delta(2, 0), None);
    assert_eq!(data.delta(1, 3), None);
    assert_eq!(view.delta(0, 1, 2), Some(7));
    assert_eq!(view.delta(1, 0, 0), None);
    assert!(diagnostics(&bytes).is_empty());
    let cut = &bytes[..bytes.len() - 1];
    assert_eq!(
        ItemVariationStore::new(cut)
            .unwrap()
            .item_data(0)
            .unwrap()
            .delta(1, 2),
        None
    );
    assert!(diagnostics(cut).iter().any(|d| d.offset == 35
        && d.severity == Severity::Error
        && matches!(
            d.kind,
            Kind::Truncated {
                needed: 10,
                available: 9
            }
        )));
}

#[test]
fn adr0030_i5_long_words_and_bad_word_count() {
    let mut rows = Vec::new();
    rows.extend((-100_000i32).to_be_bytes());
    rows.extend(2_000_000i32.to_be_bytes());
    rows.extend((-1234i16).to_be_bytes());
    let bytes = store(0x8002, &rows, 1);
    let data = ItemVariationStore::new(&bytes)
        .unwrap()
        .item_data(0)
        .unwrap();
    assert_eq!(
        [data.delta(0, 0), data.delta(0, 1), data.delta(0, 2)],
        [Some(-100_000), Some(2_000_000), Some(-1234)]
    );
    assert!(diagnostics(&bytes).is_empty());
    let bad = store(0x8004, &rows, 1);
    assert!(diagnostics(&bad).iter().any(|d| d.offset == 25
        && d.severity == Severity::Error
        && matches!(
            d.kind,
            Kind::WordDeltaCountOutOfRange { found: 4, count: 3 }
        )));
}

#[test]
fn delta_set_index_map_formats_and_empty() {
    let format0 = [0, 0x11, 0, 2, 0x12, 0x34, 0xab, 0xcd];
    let map = DeltaSetIndexMap::new(&format0).unwrap();
    assert_eq!(
        (map.format(), map.len(), map.width(), map.inner_bit_count()),
        (0, 2, 2, 2)
    );
    assert_eq!(map.map(0), (0x1234 >> 2) << 16);
    assert_eq!(map.map(9), (0xabcd >> 2) << 16 | (0xabcd & 3));
    let format1 = [1, 0x30, 0, 0, 0, 1, 0, 0, 0x01, 0x23];
    let map = DeltaSetIndexMap::new(&format1).unwrap();
    assert_eq!((map.format(), map.width(), map.len()), (1, 4, 1));
    assert_eq!(map.map(0), (0x123 >> 1) << 16 | 1);
    let empty = DeltaSetIndexMap::new(&[0, 0, 0, 0]).unwrap();
    assert_eq!(empty.map(0x12345), 0x12345);
    assert!(DeltaSetIndexMap::new(&[2, 0, 0, 0]).is_err());
    assert!(DeltaSetIndexMap::new(&format0[..7]).is_err());
    for (format, entry, raw, expected) in [
        (0u8, 0u8, vec![0b101], (2u32 << 16) | 1),
        (0, 0x1f, vec![0x12, 0x34], 0x1234),
        (0, 0x22, vec![0x01, 0x23, 0x45], (0x012345 >> 3) << 16 | 5),
        (1, 0x3f, vec![0x12, 0x34, 0xab, 0xcd], 0x1234_abcd),
    ] {
        let mut bytes = vec![format, entry];
        if format == 0 {
            bytes.extend(1u16.to_be_bytes());
        } else {
            bytes.extend(1u32.to_be_bytes());
        }
        bytes.extend(raw);
        assert_eq!(DeltaSetIndexMap::new(&bytes).unwrap().map(0), expected);
    }
}

#[test]
fn adr0421_i3_delta_set_index_map_pair_parity() {
    let empty = DeltaSetIndexMap::new(&[0, 0, 0, 0]).unwrap();
    for idx in [0u32, 1, 65_535, 0x0003_0007, u32::MAX] {
        assert_eq!(
            empty.map_pair(idx),
            (
                u16::try_from(idx >> 16).unwrap(),
                u16::try_from(idx & 0xffff).unwrap()
            )
        );
        let (o, i) = empty.map_pair(idx);
        assert_eq!((u32::from(o) << 16) | u32::from(i), empty.map(idx));
    }

    let cases: &[(u8, u8, u32, &[u8])] = &[
        // width 1, inner bits 1..=4
        (0, 0x00, 3, &[0x01, 0x02, 0xff]),
        (0, 0x03, 2, &[0x15, 0xab]),
        // width 2, inner bits 1..=16
        (0, 0x10, 2, &[0x00, 0x03, 0xff, 0xfe]),
        (0, 0x1f, 2, &[0x12, 0x34, 0xab, 0xcd]),
        // width 3, inner bits 8 and 16
        (0, 0x27, 2, &[0x01, 0x02, 0x03, 0x10, 0x20, 0x30]),
        (0, 0x2f, 1, &[0x04, 0xab, 0xcd]),
        // width 4, including 0xFFFF_FFFF sentinel and inner bits 1 and 16
        (
            1,
            0x30,
            3,
            &[
                0x00, 0x00, 0x01, 0x23, //
                0xff, 0xff, 0xff, 0xff, //
                0x00, 0x02, 0x00, 0x05, //
            ],
        ),
        (
            1,
            0x3f,
            2,
            &[
                0x12, 0x34, 0xab, 0xcd, //
                0xff, 0xff, 0xff, 0xff, //
            ],
        ),
    ];

    for &(format, entry_format, count, raw) in cases {
        let mut bytes = vec![format, entry_format];
        if format == 0 {
            bytes.extend(u16::try_from(count).unwrap().to_be_bytes());
        } else {
            bytes.extend(count.to_be_bytes());
        }
        bytes.extend_from_slice(raw);
        let map = DeltaSetIndexMap::new(&bytes).unwrap();
        for idx in [0, 1, 2, count.saturating_sub(1), count, count + 100] {
            let packed = map.map(idx);
            let pair = map.map_pair(idx);
            assert_eq!(
                pair,
                (
                    u16::try_from(packed >> 16).unwrap(),
                    u16::try_from(packed & 0xffff).unwrap(),
                ),
                "format={format} entry={entry_format:#x} idx={idx}"
            );
        }
    }
}

#[test]
fn adr0446_i4_delta_set_index_map_pair_direct_read() {
    for width in 1u8..=4 {
        for inner_bits in [1u8, 4, 8, 16] {
            let entry_format = ((width - 1) << 4) | (inner_bits - 1);
            let mask = (1u32 << u32::from(inner_bits)) - 1;
            let count = 5usize;
            let mut bytes = vec![0, entry_format, 0, u8::try_from(count).unwrap()];
            let mut expected = Vec::new();
            for i in 0..count {
                let raw = match width {
                    1 => u32::from(u8::try_from((i * 37 + 3) & 0xff).unwrap()),
                    2 => u32::from(u16::try_from((i * 257 + 19) & 0xffff).unwrap()),
                    3 => u32::try_from((i * 0x1_0203 + 0x12_3456) & 0xff_ffff).unwrap(),
                    _ => {
                        if i == count - 1 {
                            u32::MAX
                        } else {
                            u32::try_from(i * 0x0102_0304 + 0x0012_3456).unwrap()
                        }
                    }
                };
                match width {
                    1 => bytes.push(u8::try_from(raw).unwrap()),
                    2 => bytes.extend_from_slice(&u16::try_from(raw).unwrap().to_be_bytes()),
                    3 => bytes.extend_from_slice(&raw.to_be_bytes()[1..]),
                    _ => bytes.extend_from_slice(&raw.to_be_bytes()),
                }
                if width == 4 && raw == u32::MAX {
                    expected.push((u16::MAX, u16::MAX));
                } else {
                    #[allow(clippy::cast_possible_truncation)]
                    expected.push((
                        ((raw >> u32::from(inner_bits)) as u16),
                        ((raw & mask) as u16),
                    ));
                }
            }
            let map = DeltaSetIndexMap::new(&bytes).unwrap();
            for idx in [0u32, 1, 2, 3, 4, 5, 100] {
                let exp = expected[usize::try_from(idx).unwrap().min(count - 1)];
                assert_eq!(
                    map.map_pair(idx),
                    exp,
                    "w={width} bits={inner_bits} idx={idx}"
                );
            }
        }
    }
    // Empty format 0 and format 1 maps act as identity.
    for empty in [&[0u8, 0, 0, 0][..], &[1u8, 0, 0, 0, 0, 0][..]] {
        let map = DeltaSetIndexMap::new(empty).unwrap();
        assert_eq!(map.map_pair(0x0003_0009), (3, 9));
        assert_eq!(map.map_pair(u32::MAX), (u16::MAX, u16::MAX));
    }
}
