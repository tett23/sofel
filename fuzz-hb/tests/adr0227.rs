//! Root ADR 0227: the allowed difference `warning:avar_segment_map_invalid`
//! of the differential comparisons (root ADR 0205). HarfBuzz is the
//! library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_font::Font;
use sofel_read_fuzz_hb::{
    Allowed, Compared, allowed_source_difference, check_diff_shape, compare_shape,
    compare_shape_results, hb_shape, shape_with_sofel,
};

/// The font of `crash-046ca2c4e084ee58ae6baadd61c08c0b6b138906`.
const AVAR_WITHOUT_ZERO_MAP: &[u8] =
    include_bytes!("../../crates/sofel-read/tests/fuzz-inputs/adr0227-avar-without-zero-map.bin");

/// The `diff_shape` input of the crash: the length of the font, a
/// skipped byte, the font, then the text `A` and a 0 byte.
fn crash_input() -> Vec<u8> {
    let mut input = (AVAR_WITHOUT_ZERO_MAP.len() as u16).to_be_bytes().to_vec();
    input.push(0);
    input.extend_from_slice(AVAR_WITHOUT_ZERO_MAP);
    input.extend_from_slice(b"A\0");
    input
}

#[test]
fn adr0227_i5_i6_invalid_avar_is_allowed() {
    let font = Font::new(AVAR_WITHOUT_ZERO_MAP, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::InvalidAvarSegmentMap)
    );

    // The difference of the ADR is still there: glyph 1's advance is 600
    // in sofel and 609 in HarfBuzz.
    let ours = shape_with_sofel(&font, b"A");
    let theirs = hb_shape(AVAR_WITHOUT_ZERO_MAP, b"A").unwrap();
    assert_ne!(ours, theirs);
    assert_eq!(
        compare_shape_results(&font, &ours, &theirs),
        Ok(Compared::Skipped)
    );
    assert_eq!(
        compare_shape(AVAR_WITHOUT_ZERO_MAP, b"A"),
        Ok(Compared::Skipped)
    );
    // Equal runs still compare as the same.
    assert_eq!(
        compare_shape_results(&font, &ours, &ours),
        Ok(Compared::Same)
    );

    let input = crash_input();
    assert_eq!(input.len(), 2353);
    check_diff_shape(&input);
}
