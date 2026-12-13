//! Root ADR 0215 (items 1 and 2): the glyf path returns
//! `Malformed { tag: head }` when head fails HarfBuzz's `head::sanitize`
//! (I1), reads `indexToLocFormat` and `glyphDataFormat` as unsigned and
//! writes no glyf, loca or head when either is over 1 (I2), and keeps its
//! output otherwise (I3).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::cast_possible_truncation
)]

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::sfnt::Sfnt;
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};
use sofel_write::build_sfnt;

/// The font of the `subset` fuzz target's input
/// `crash-474f526f737c6e075e265288b6dc2d154bf2f650` (2138 bytes) without
/// its first six bytes of flags and sets: a head whose `magicNumber` is
/// 0x0328100A and whose `indexToLocFormat` is 0xFFFF.
const FUZZ_HEAD_MAGIC: &[u8] = include_bytes!("fuzz-inputs/adr0215-fuzz-head-magic.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x00, 0x00, 0x00, 0x01, 0x01, 0x10];

const HEAD: Tag = Tag::new(b"head");

/// Glyph 0: a header with no contours.
const EMPTY_GLYPH: [u8; 10] = [0; 10];

/// A simple glyph with one contour of two on-curve points, its
/// coordinates as 16-bit values.
const SIMPLE_GLYPH: [u8; 24] = [
    0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x64, 0x00, 0x64, // header
    0x00, 0x01, // endPtsOfContours
    0x00, 0x00, // instructionLength
    0x01, 0x01, // flags
    0x00, 0x00, 0x00, 0x64, // x
    0x00, 0x00, 0x00, 0x64, // y
];

/// A composite glyph whose one component is glyph 0x5A48 (M1 in the
/// ADR).
const OUT_OF_RANGE_COMPOSITE: [u8; 16] = [
    0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, // header
    0x00, 0x00, 0x5a, 0x48, 0x00, 0x00, // component
];

/// A head of 54 bytes: version 1.0, the magic number, `unitsPerEm`
/// 1000 and the given formats.
fn head(loc: u16, data_format: u16) -> Vec<u8> {
    let mut h = vec![0u8; 54];
    h[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    h[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    h[18..20].copy_from_slice(&1000u16.to_be_bytes());
    h[50..52].copy_from_slice(&loc.to_be_bytes());
    h[52..54].copy_from_slice(&data_format.to_be_bytes());
    h
}

/// A font of head, loca, maxp (version 0.5, two glyphs) and glyf with
/// glyph 0 empty and glyph 1 `glyph`, with loca short or long.
fn font(head: &[u8], glyph: &[u8], long: bool) -> Vec<u8> {
    let mut glyf = EMPTY_GLYPH.to_vec();
    glyf.extend_from_slice(glyph);
    let offsets = [0, EMPTY_GLYPH.len(), glyf.len()];
    let loca: Vec<u8> = if long {
        offsets
            .iter()
            .flat_map(|&o| (o as u32).to_be_bytes())
            .collect()
    } else {
        offsets
            .iter()
            .flat_map(|&o| ((o / 2) as u16).to_be_bytes())
            .collect()
    };
    let maxp = [0x00, 0x00, 0x50, 0x00, 0x00, 0x02];
    build_sfnt(&[
        (Tag::new(b"glyf"), &glyf),
        (HEAD, head),
        (Tag::new(b"loca"), &loca),
        (Tag::new(b"maxp"), &maxp),
    ])
    .unwrap()
}

fn input() -> Input {
    Input::new()
        .map_set(SetKind::Glyphs, |s| s.add_range(1, 1))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20))
}

fn run(font: &[u8]) -> Result<Vec<u8>, SubsetError> {
    subset(&Font::new(font, 0).unwrap(), &input())
}

/// `Font::new` refuses a head that is short or whose version major is
/// not 1, but `Font::for_shaping` opens such a font with a default header
/// view and still gives the source head bytes to the subsetter.
fn run_for_shaping(font: &[u8]) -> Result<Vec<u8>, SubsetError> {
    subset(&Font::for_shaping(font, 0).unwrap(), &input())
}

fn malformed_head() -> Result<Vec<u8>, SubsetError> {
    Err(SubsetError::Malformed { tag: HEAD })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn adr0215_i1_glyf_path_rejects_head_with_bad_magic() {
    for magic in [0x0328_100Au32, 0x5F0F_3CF4] {
        let mut h = head(0, 0);
        h[12..16].copy_from_slice(&magic.to_be_bytes());
        assert_eq!(
            run(&font(&h, &SIMPLE_GLYPH, false)),
            malformed_head(),
            "{magic:#x}"
        );
    }
}

#[test]
fn adr0215_i1_glyf_path_rejects_head_one_byte_short() {
    let h = head(0, 0);
    assert_eq!(
        run_for_shaping(&font(&h[..53], &SIMPLE_GLYPH, false)),
        malformed_head()
    );
}

#[test]
fn adr0215_i1_glyf_path_rejects_head_version_2() {
    let mut h = head(0, 0);
    h[0..2].copy_from_slice(&2u16.to_be_bytes());
    assert_eq!(
        run_for_shaping(&font(&h, &SIMPLE_GLYPH, false)),
        malformed_head()
    );
}

#[test]
fn adr0215_i1_bad_magic_with_out_of_range_component_is_malformed() {
    let mut h = head(0, 0);
    h[12..16].copy_from_slice(&0x0328_100Au32.to_be_bytes());
    assert_eq!(
        run(&font(&h, &OUT_OF_RANGE_COMPOSITE, false)),
        malformed_head()
    );
}

#[test]
fn adr0215_i1_fuzz_input_head_magic_is_malformed() {
    let font = Font::new(FUZZ_HEAD_MAGIC, 0).unwrap();
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let count = u32::from(FUZZ_CONFIG[4] & 0x7F);
    let chars = u32::from(FUZZ_CONFIG[5]);
    let input = Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first + count))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars));
    assert_eq!(subset(&font, &input), malformed_head());
}

#[test]
fn adr0215_i2_unsigned_loca_format_drops_glyf() {
    let formats = [
        (2, 0),
        (0x7FFF, 0),
        (0x8000, 0),
        (0xFFFF, 0),
        (0, 0x8000),
        (0, 0xFFFF),
    ];
    for (loc, data_format) in formats {
        let out = run(&font(&head(loc, data_format), &SIMPLE_GLYPH, false)).unwrap();
        let s = Sfnt::new(&out).unwrap();
        for tag in [b"glyf", b"loca", b"head"] {
            assert!(
                s.table(Tag::new(tag)).is_none(),
                "{loc:#x} {data_format:#x}: {}",
                core::str::from_utf8(tag).unwrap()
            );
        }
        assert!(s.table(Tag::new(b"maxp")).is_some());
    }
}

/// The output of the 1.0 fonts (short or long loca), as written before
/// ADR 0215 and by `hb-dump --subset --gids=1 --unicodes=20`.
const I3_V1_0: &str = "000100000004004000020000676c79660065022e0000005c00000018686561645f1040dd00000074000000366c6f6361000c00000000004c000000066d61787000025000000000540000000600000000000c00000000500000020000000100000000006400640001000001010000006400000064000100000000000048ffd0ff5f0f3cf5000003e8000000000000000000000000000000000000000000000000000000000000000000000000";

/// The output of the 1.1 font, as written before ADR 0215 and by
/// `hb-dump --subset --gids=1 --unicodes=20`.
const I3_V1_1: &str = "000100000004004000020000676c79660065022e0000005c00000018686561645f1040de00000074000000366c6f6361000c00000000004c000000066d61787000025000000000540000000600000000000c00000000500000020000000100000000006400640001000001010000006400000064000100010000000048ffd0fd5f0f3cf5000003e8000000000000000000000000000000000000000000000000000000000000000000000000";

#[test]
fn adr0215_i3_sanitized_head_keeps_output() {
    let mut minor = head(0, 0);
    minor[2..4].copy_from_slice(&1u16.to_be_bytes());
    let cases = [
        (
            "1.0, short loca",
            font(&head(0, 0), &SIMPLE_GLYPH, false),
            I3_V1_0,
        ),
        (
            "1.1, short loca",
            font(&minor, &SIMPLE_GLYPH, false),
            I3_V1_1,
        ),
        (
            "1.0, long loca",
            font(&head(1, 0), &SIMPLE_GLYPH, true),
            I3_V1_0,
        ),
    ];
    for (name, font, expected) in cases {
        assert_eq!(hex(&run(&font).unwrap()), expected, "{name}");
    }
}
