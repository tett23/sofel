//! Root ADR 0205: the differential comparisons of subsetting and shaping
//! against HarfBuzz, on the rows of the ADR's boundary table. The fonts
//! are HarfBuzz's `test/api/fonts` (`sh scripts/fetch-testdata.sh`), and
//! HarfBuzz is the library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::path::PathBuf;

use sofel_font::Font;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Severity, Tag, validate};
use sofel_read_fuzz_hb::{
    Compared, Glyph, SubsetRequest, compare_shape, compare_shaped, compare_subset,
    compare_subset_results, hb_shape,
};

fn api_font(name: &str) -> Vec<u8> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/testdata"),
            PathBuf::from,
        )
        .join("harfbuzz/test/api/fonts");
    std::fs::read(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e} (run sh scripts/fetch-testdata.sh)"))
}

fn has_validator_error(data: &[u8]) -> bool {
    let font = Font::new(data, 0).unwrap();
    let mut error = false;
    validate::sfnt(&font.sfnt(), &mut |d| {
        error |= d.severity == Severity::Error;
    });
    error
}

fn glyphs(list: &[u32]) -> SubsetRequest {
    SubsetRequest {
        flags: 0,
        pin_all_axes: false,
        glyphs: list.to_vec(),
        unicodes: Vec::new(),
    }
}

const ROBOTO: &str = "Roboto-Regular.abc.ttf";

#[test]
fn adr0205_i1_i2_i3_skips_empty_input() {
    assert_eq!(compare_subset(&[], &glyphs(&[1])), Ok(Compared::Skipped));
    assert_eq!(compare_shape(&[], b"A"), Ok(Compared::Skipped));
}

#[test]
fn adr0205_i1_i2_i3_skips_fonts_with_validator_errors() {
    // An hhea whose major version is 9 is an Error for the validator
    // (root ADR 0204).
    let mut broken = api_font(ROBOTO);
    let sfnt = Sfnt::new(&broken).unwrap();
    let at = sfnt.record(Tag::new(b"hhea")).unwrap().offset as usize;
    broken[at..at + 2].copy_from_slice(&9u16.to_be_bytes());
    assert!(has_validator_error(&broken));
    assert_eq!(
        compare_subset(&broken, &glyphs(&[1])),
        Ok(Compared::Skipped)
    );
    assert_eq!(compare_shape(&broken, b"a"), Ok(Compared::Skipped));
}

#[test]
fn adr0205_i1_i2_subset_of_one_glyph_is_the_same() {
    let data = api_font(ROBOTO);
    assert!(!has_validator_error(&data));
    assert_eq!(compare_subset(&data, &glyphs(&[1])), Ok(Compared::Same));
}

#[test]
fn adr0205_i1_i2_subset_of_nothing_is_the_same() {
    let data = api_font(ROBOTO);
    assert_eq!(compare_subset(&data, &glyphs(&[])), Ok(Compared::Same));
}

#[test]
fn adr0205_i3_empty_text_is_the_same() {
    let data = api_font(ROBOTO);
    assert_eq!(hb_shape(&data, b""), Some(Vec::new()));
    assert_eq!(compare_shape(&data, b""), Ok(Compared::Same));
}

#[test]
fn adr0205_i3_character_not_in_cmap_is_the_same() {
    let data = api_font(ROBOTO);
    // U+4E00 is not in the font's cmap: one glyph 0.
    let text = "\u{4E00}".as_bytes();
    let theirs = hb_shape(&data, text).unwrap();
    assert_eq!(theirs.len(), 1);
    assert_eq!(theirs[0].glyph, 0);
    assert_eq!(compare_shape(&data, text), Ok(Compared::Same));
}

#[test]
fn adr0205_i1_i2_i3_different_results_are_a_mismatch() {
    let data = api_font(ROBOTO);
    let font = Font::new(&data, 0).unwrap();
    let request = glyphs(&[1]);
    let out = sofel_subset::subset(&font, &request.input(&font)).unwrap();
    let mut other = out.clone();
    let last = other.len() - 1;
    other[last] ^= 1;
    // I1: one side fails, the other succeeds (an output without a
    // validator Error).
    assert!(compare_subset_results(&font, &request, &Ok(out.clone()), None).is_err());
    assert!(
        compare_subset_results(
            &font,
            &request,
            &Err(sofel_subset::SubsetError::NoGlyphs),
            Some(&out)
        )
        .is_err()
    );
    // I2: both succeed with different bytes.
    assert!(compare_subset_results(&font, &request, &Ok(out.clone()), Some(&other)).is_err());
    assert_eq!(
        compare_subset_results(&font, &request, &Ok(out.clone()), Some(&out)),
        Ok(Compared::Same)
    );
    // I3: one of the five kinds of values differs.
    let glyph = Glyph {
        glyph: 3,
        cluster: 0,
        x_advance: 500,
        y_advance: 0,
        x_offset: 0,
        y_offset: 0,
    };
    let moved = Glyph {
        x_offset: 1,
        ..glyph
    };
    assert!(compare_shaped(&[glyph], &[moved]).is_err());
    assert!(compare_shaped(&[glyph], &[]).is_err());
    assert_eq!(compare_shaped(&[glyph], &[glyph]), Ok(Compared::Same));
}
