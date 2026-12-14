//! Root ADR 0228: the allowed difference `warning:aat_lookup_not_sorted`
//! of the differential comparison of shaping (root ADR 0205). HarfBuzz is
//! the library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_font::Font;
use sofel_read_fuzz_hb::{
    Allowed, Compared, Glyph, allowed_source_difference, check_diff_shape, compare_shape_results,
    parse_shape,
};

/// The font of `crash-de1a99a4b261823df8e6e2a6ad3b2545b28d4263` without
/// its first three bytes and its text.
const UNSORTED_LOOKUP: &[u8] =
    include_bytes!("../../crates/sofel-read/tests/fuzz-inputs/adr0228-morx-unsorted-lookup.bin");

/// The text of the crash input.
const TEXT: &[u8] = b"\x12OS/2EAF";

/// The assembled input of the ADR: the length `01 54`, the skipped byte
/// `00`, the font, the text and the closing `00`.
fn assembled() -> Vec<u8> {
    let mut input = vec![0x01, 0x54, 0x00];
    input.extend_from_slice(UNSORTED_LOOKUP);
    input.extend_from_slice(TEXT);
    input.push(0);
    input
}

fn glyph(glyph: u32, x_advance: i32) -> Glyph {
    Glyph {
        glyph,
        cluster: 0,
        x_advance,
        y_advance: 0,
        x_offset: 0,
        y_offset: 0,
    }
}

#[test]
fn adr0228_i4_i5_unsorted_lookup_is_allowed() {
    let input = assembled();
    assert_eq!(
        parse_shape(&input),
        Some((UNSORTED_LOOKUP, TEXT)),
        "the assembled input reads back as the font and the text"
    );
    let font = Font::new(UNSORTED_LOOKUP, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::UnsortedAatLookup)
    );
    // sofel's and HarfBuzz's first glyphs of the run of the ADR.
    assert_eq!(
        compare_shape_results(&font, &[glyph(4096, 0)], &[glyph(0, 500)]),
        Ok(Compared::Skipped)
    );
    check_diff_shape(&input);
}
