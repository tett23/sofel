//! Root ADR 0226: the `subset` fuzz target does not fail on an input
//! whose GSUB repeats a script tag, because the validator reports the
//! tag order of GSUB and GPOS as a `Warning`.

#![allow(clippy::all, clippy::panic, clippy::indexing_slicing)]

use sofel_read_fuzz::check_subset;

/// The font of `crash-85cb63d6b246224073b6305d8065f7f2f47e66e4`, stored
/// without the first six bytes by the `sofel-read` tests.
const REPEATED_SCRIPT_TAGS: &[u8] = include_bytes!(
    "../../crates/sofel-read/tests/fuzz-inputs/adr0226-gsub-repeated-script-tags.bin"
);

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x43, 0x46, 0x46, 0x20, 0xb4, 0xb4];

#[test]
fn adr0226_i4_repeated_script_tags_subset() {
    let mut data = FUZZ_CONFIG.to_vec();
    data.extend_from_slice(REPEATED_SCRIPT_TAGS);
    assert_eq!(data.len(), 405);
    check_subset(&data);
}
