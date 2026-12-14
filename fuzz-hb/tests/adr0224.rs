//! Root ADR 0224: the differential comparison of subsetting skips a font
//! with a null Ligature offset (`warning:null_ligature_offset`), and
//! shaping still compares it. HarfBuzz is the library of
//! `sh fuzz-hb/build-c.sh`.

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

/// `gsub-null-ligature-offset.bin` of the ADR without its first six
/// bytes.
const NULL_LIGATURE_OFFSET: &[u8] = include_bytes!(
    "../../crates/sofel-read/tests/fuzz-inputs/adr0224-gsub-null-ligature-offset.bin"
);

/// The first six bytes `diff_subset` reads for these fonts: flags 0,
/// glyphs 0 to 127, U+0020 to U+0080.
const PREFIX: [u8; 6] = [0, 0, 0, 0, 0x7f, 0x60];

fn request() -> SubsetRequest {
    SubsetRequest::parse(&PREFIX).unwrap().0
}

/// The control of the ADR: GSUB's offset 66 made 4.
fn control() -> Vec<u8> {
    let mut font = NULL_LIGATURE_OFFSET.to_vec();
    let at = Sfnt::new(NULL_LIGATURE_OFFSET)
        .unwrap()
        .record(Tag::new(b"GSUB"))
        .unwrap()
        .offset as usize;
    font[at + 66..at + 68].copy_from_slice(&4u16.to_be_bytes());
    font
}

#[test]
fn adr0224_i6_subset_skips_null_ligature_offset() {
    let font = Font::new(NULL_LIGATURE_OFFSET, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::NullLigatureOffset)
    );
    assert_eq!(
        compare_subset(NULL_LIGATURE_OFFSET, &request()),
        Ok(Compared::Skipped)
    );
    for prefix in [[0, 0, 0, 0, 0, 0], [0, 1, 0, 1, 2, 0x21]] {
        let (request, _) = SubsetRequest::parse(&prefix).unwrap();
        assert_eq!(
            compare_subset(NULL_LIGATURE_OFFSET, &request),
            Ok(Compared::Skipped)
        );
    }
}

#[test]
fn adr0224_i7_shape_still_compares_null_ligature_offset() {
    assert_eq!(
        compare_shape(NULL_LIGATURE_OFFSET, b"AB"),
        Ok(Compared::Same)
    );
}

#[test]
fn adr0224_i7_subset_still_compares_control() {
    let data = control();
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(allowed_source_difference(&font), None);
    assert_eq!(compare_subset(&data, &request()), Ok(Compared::Same));
    assert_eq!(compare_shape(&data, b"AB"), Ok(Compared::Same));
}
