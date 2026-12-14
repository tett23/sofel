//! Root ADR 0229: the differential comparison skips subsetting and allows
//! a difference of shaping for a font with an odd segCountX2 in a cmap
//! format 4 subtable (`warning:seg_count_odd`). HarfBuzz is the library
//! of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_font::Font;
use sofel_read_fuzz_hb::{
    Allowed, Compared, SubsetRequest, allowed_source_difference, check_diff_shape,
    check_diff_subset, compare_shape_results, compare_shaped, compare_subset, hb_shape,
    shape_with_sofel,
};

/// `crash-0f226cd57777b8ac2342b442d7267d29c89e767e` without its first six
/// bytes.
const ODD_SEGCOUNTX2: &[u8] =
    include_bytes!("../../crates/sofel-read/tests/fuzz-inputs/adr0229-cmap-odd-segcountx2.bin");

/// A font without `seg_count_odd`.
const CONTROL: &[u8] = include_bytes!(
    "../../crates/sofel-read/tests/fuzz-inputs/adr0224-gsub-null-ligature-offset.bin"
);

/// The first six bytes of the crash input: flags 0, glyphs 0 to 127,
/// U+0020 to U+007F.
const PREFIX: [u8; 6] = [0, 0, 0, 0, 0x7f, 0x5f];

/// The text of the assembled input of the ADR: 17 ASCII characters from
/// the space, and U+007F.
const TEXT: &[u8] = b" !\"#$%&ABCabc0123\x7f";

/// The crash input: the first six bytes and the font.
fn crash_input() -> Vec<u8> {
    [PREFIX.as_slice(), ODD_SEGCOUNTX2].concat()
}

/// The assembled input of the ADR: the length of the font, a byte not
/// read, the font, the text and a 0 byte.
fn assembled_input() -> Vec<u8> {
    let len = u16::try_from(ODD_SEGCOUNTX2.len()).unwrap().to_be_bytes();
    [&len[..], &[0], ODD_SEGCOUNTX2, TEXT, &[0]].concat()
}

#[test]
fn adr0229_i1_i2_odd_segcountx2_skips_subset() {
    let font = Font::new(ODD_SEGCOUNTX2, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::OddSegCountX2)
    );
    let (request, _) = SubsetRequest::parse(&PREFIX).unwrap();
    assert_eq!(
        compare_subset(ODD_SEGCOUNTX2, &request),
        Ok(Compared::Skipped)
    );
    for prefix in [[0, 0, 0, 0, 0, 0], [0, 1, 0, 1, 2, 0x21]] {
        let (request, _) = SubsetRequest::parse(&prefix).unwrap();
        assert_eq!(
            compare_subset(ODD_SEGCOUNTX2, &request),
            Ok(Compared::Skipped)
        );
    }

    let control = Font::new(CONTROL, 0).unwrap();
    assert_ne!(
        allowed_source_difference(&control),
        Some(Allowed::OddSegCountX2)
    );
}

#[test]
fn adr0229_i3_odd_segcountx2_allows_shape_difference() {
    let font = Font::new(ODD_SEGCOUNTX2, 0).unwrap();
    let ours = shape_with_sofel(&font, TEXT);
    let theirs = hb_shape(ODD_SEGCOUNTX2, TEXT).unwrap();
    // The difference of the ADR: glyph 10 (`a`) maps to glyph 1 in sofel
    // and to glyph 0 in HarfBuzz.
    assert!(compare_shaped(&ours, &theirs).is_err());
    assert_eq!(
        compare_shape_results(&font, &ours, &theirs),
        Ok(Compared::Skipped)
    );
    assert_eq!(
        compare_shape_results(&font, &ours, &ours),
        Ok(Compared::Same)
    );
}

#[test]
fn adr0229_i4_crash_input_does_not_panic() {
    check_diff_subset(&crash_input());
    check_diff_shape(&assembled_input());
}
