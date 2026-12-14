//! Root ADR 0222: the differential comparison of subsetting skips a font
//! whose gvar glyphCount is below the number of glyphs
//! (`warning:gvar_glyph_count_below_num_glyphs`), and shaping still
//! compares it. HarfBuzz is the library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_font::Font;
use sofel_read::Tag;
use sofel_read::sfnt::Sfnt;
use sofel_read_fuzz_hb::{
    Allowed, Compared, SubsetRequest, allowed_source_difference, compare_shape, compare_subset,
};

/// `gvar-glyphcount0.bin` of the ADR without its first six bytes.
const GLYPH_COUNT_ZERO: &[u8] =
    include_bytes!("../../crates/sofel-read/tests/fuzz-inputs/adr0222-gvar-glyph-count-zero.bin");

/// The first six bytes `diff_subset` reads for these fonts: flags 0,
/// glyphs 0 to 127, U+0020 to U+0080.
const PREFIX: [u8; 6] = [0, 0, 0, 0, 0x7f, 0x60];

fn request() -> SubsetRequest {
    let (request, font) = SubsetRequest::parse(&PREFIX).unwrap();
    assert!(font.is_empty());
    assert_eq!(request.glyphs, (0..=127).collect::<Vec<_>>());
    assert_eq!(request.unicodes, (0x20..=0x80).collect::<Vec<_>>());
    request
}

/// The fixture with gvar's glyphCount rewritten to `count`, and the
/// table directory's gvar checksum fixed to match.
fn with_glyph_count(count: u16) -> Vec<u8> {
    let mut font = GLYPH_COUNT_ZERO.to_vec();
    let record = Sfnt::new(GLYPH_COUNT_ZERO)
        .unwrap()
        .record(Tag::new(b"gvar"))
        .unwrap();
    let at = record.offset as usize;
    let len = record.length as usize;
    font[at + 12..at + 14].copy_from_slice(&count.to_be_bytes());
    let mut sum = 0u32;
    for chunk in font[at..at + len].chunks(4) {
        let mut w = [0u8; 4];
        w[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(w));
    }
    let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let entry = (0..tables)
        .map(|i| 12 + 16 * i)
        .find(|&r| &font[r..r + 4] == b"gvar")
        .unwrap();
    font[entry + 4..entry + 8].copy_from_slice(&sum.to_be_bytes());
    font
}

#[test]
fn adr0222_i7_subset_skips_glyph_count_zero() {
    let font = Font::new(GLYPH_COUNT_ZERO, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::GvarGlyphCountBelowNumGlyphs)
    );
    assert_eq!(
        compare_subset(GLYPH_COUNT_ZERO, &request()),
        Ok(Compared::Skipped)
    );
}

#[test]
fn adr0222_i7_subset_skips_glyph_count_one() {
    let data = with_glyph_count(1);
    assert_eq!(compare_subset(&data, &request()), Ok(Compared::Skipped));
}

#[test]
fn adr0222_i7_subset_skips_whatever_the_request() {
    let data = with_glyph_count(1);
    for prefix in [
        [0, 0, 0, 0, 0, 0],
        [0, 1, 0, 2, 3, 0x10],
        [0x80, 0, 0, 0, 0x7f, 0x60],
    ] {
        let (request, _) = SubsetRequest::parse(&prefix).unwrap();
        assert_eq!(compare_subset(&data, &request), Ok(Compared::Skipped));
    }
}

#[test]
fn adr0222_i8_shape_still_compares_glyph_count_zero() {
    assert_eq!(compare_shape(GLYPH_COUNT_ZERO, b"AB"), Ok(Compared::Same));
    assert_eq!(
        compare_shape(&with_glyph_count(1), b"AB"),
        Ok(Compared::Same)
    );
}

#[test]
fn adr0222_i8_subset_still_compares_equal_counts() {
    let data = with_glyph_count(8);
    let font = Font::new(&data, 0).unwrap();
    // Root ADR 0231: the fixture's VARC Coverage, [8193, 2, 4, 6], is not
    // in ascending order, so the font falls under root ADR 0221's
    // allowed difference, not under root ADR 0222's.
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::WarnedVariationReference)
    );
    assert_eq!(compare_subset(&data, &request()), Ok(Compared::Same));
    assert_eq!(compare_shape(&data, b"AB"), Ok(Compared::Same));
}
