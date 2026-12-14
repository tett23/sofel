//! Root ADR 0231: subsetting a font whose VARC Coverage is not in
//! ascending order is unchanged (I5): the binary search misses the record
//! of glyph 7, and subsetting returns `Malformed { tag: VARC }`.

#![allow(clippy::unwrap_used)]

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

/// `crash-d44a488c732cae8baa55a7d2fb8dec33b7d687e5` without its first six
/// bytes: its VARC Coverage has the glyphArray [1, 2, 219, 7].
const NOT_SORTED: &[u8] =
    include_bytes!("../../sofel-read/tests/fuzz-inputs/adr0231-varc-coverage-not-sorted.bin");

/// The request of the `diff_subset` target for the prefix
/// `00 00 00 00 7f 5f`: flags 0, glyphs 0 to 127, U+0020 to U+007F.
fn fuzz_input() -> Input {
    Input::new()
        .with_flags(Flags(0))
        .map_set(SetKind::Glyphs, |s| s.add_range(0, 127))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x7f))
}

#[test]
fn adr0231_i5_subsetting_is_unchanged() {
    assert_eq!(
        subset(&Font::new(NOT_SORTED, 0).unwrap(), &fuzz_input()),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"VARC")
        })
    );
}
