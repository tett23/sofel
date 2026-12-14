//! Root ADR 0223 A3: the differential comparison of subsetting finds no
//! difference on the inputs with a glyf of length 0, where sofel now
//! fails as HarfBuzz does. HarfBuzz is the library of
//! `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_read::Tag;
use sofel_read::sfnt::Sfnt;
use sofel_read_fuzz_hb::{Compared, SubsetRequest, check_diff_subset, compare_subset, hb_subset};

const FONTS: [&[u8]; 3] = [
    include_bytes!("../../crates/sofel-subset/tests/fuzz-inputs/adr0223-fuzz-zero-length-glyf.bin"),
    include_bytes!(
        "../../crates/sofel-subset/tests/fuzz-inputs/adr0223-fuzz-zero-length-glyf-two-loca.bin"
    ),
    include_bytes!(
        "../../crates/sofel-subset/tests/fuzz-inputs/adr0223-fuzz-zero-length-glyf-three-loca.bin"
    ),
];

/// The first six bytes of the three fuzz inputs: flags 0, glyphs 0 to
/// 127, U+0020 to U+007F.
const PREFIX: [u8; 6] = [0, 0, 0, 0, 0x7f, 0x5f];

/// The whole fuzz input: the six bytes, then the font.
fn input(font: &[u8]) -> Vec<u8> {
    let mut data = PREFIX.to_vec();
    data.extend_from_slice(font);
    data
}

#[test]
fn adr0223_a3_zero_length_glyf_inputs_are_the_same() {
    for font in FONTS {
        let data = input(font);
        let (request, font) = SubsetRequest::parse(&data).unwrap();
        assert_eq!(hb_subset(font, &request), None);
        assert_eq!(compare_subset(font, &request), Ok(Compared::Same));
        check_diff_subset(&data);
    }
}

#[test]
fn adr0223_i2_one_byte_glyf_is_the_same_as_harfbuzz() {
    let mut font = FONTS[0].to_vec();
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let r = (0..count)
        .map(|i| 12 + 16 * i)
        .find(|&r| &font[r..r + 4] == b"glyf")
        .unwrap();
    font[r + 12..r + 16].copy_from_slice(&1u32.to_be_bytes());
    assert_eq!(
        Sfnt::new(&font)
            .unwrap()
            .table(Tag::new(b"glyf"))
            .map(<[u8]>::len),
        Some(1)
    );
    let (request, _) = SubsetRequest::parse(&PREFIX).unwrap();
    assert!(hb_subset(&font, &request).is_some());
    assert_eq!(compare_subset(&font, &request), Ok(Compared::Same));
}
