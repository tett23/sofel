//! Root ADR 0231: the differential comparison counts a VARC Coverage that
//! is not in ascending order (`varc_coverage_not_sorted`) under
//! `warning:warned_variation_reference` of root ADR 0221. HarfBuzz is the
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
    Allowed, Compared, SubsetRequest, allowed_source_difference, check_diff_subset, compare_subset,
};

/// `crash-d44a488c732cae8baa55a7d2fb8dec33b7d687e5` without its first six
/// bytes.
const NOT_SORTED: &[u8] = include_bytes!(
    "../../crates/sofel-read/tests/fuzz-inputs/adr0231-varc-coverage-not-sorted.bin"
);

/// The first six bytes of the crash input: flags 0, glyphs 0 to 127,
/// U+0020 to U+007F.
const PREFIX: [u8; 6] = [0, 0, 0, 0, 0x7f, 0x5f];

#[test]
fn adr0231_i3_i4_unsorted_varc_coverage_is_allowed() {
    let font = Font::new(NOT_SORTED, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::WarnedVariationReference)
    );
    let (request, rest) = SubsetRequest::parse(&PREFIX).unwrap();
    assert!(rest.is_empty());
    assert_eq!(compare_subset(NOT_SORTED, &request), Ok(Compared::Skipped));
    check_diff_subset(&[PREFIX.as_slice(), NOT_SORTED].concat());
}
