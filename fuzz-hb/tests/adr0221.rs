//! Root ADR 0221: the allowed difference
//! `warning:warned_variation_reference` of the differential comparisons
//! (root ADR 0205). The reproductions of the ADR are HarfBuzz's fonts
//! with the ADR's byte changes (`sh scripts/fetch-testdata.sh`), and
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
use sofel_read_fuzz_hb::{
    Allowed, Compared, Glyph, SubsetRequest, allowed_source_difference, compare_shape_results,
    compare_subset, compare_subset_results,
};
use sofel_subset::SubsetError;

fn testdata() -> PathBuf {
    std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/testdata"),
        PathBuf::from,
    )
}

fn hb_font(path: &str) -> Vec<u8> {
    std::fs::read(testdata().join("harfbuzz/test").join(path))
        .unwrap_or_else(|e| panic!("{path}: {e} (run sh scripts/fetch-testdata.sh)"))
}

/// A byte change: position, before, after.
type Patch = (usize, u8, u8);

/// The font and the byte changes of each reproduction of the ADR but
/// `varc_index1`.
const REPRODUCTIONS: [(&str, &str, &[Patch]); 6] = [
    (
        "colr_varidx",
        "api/fonts/colr-negative-radii.ttf",
        &[(1799, 0xFF, 0x9D)],
    ),
    (
        "gsub_cond",
        "api/fonts/feature-variation-precision-GSUB-legacy-large-third.ttf",
        &[(1258, 0x00, 0x09)],
    ),
    (
        "gdef_caret",
        "subset/data/fonts/AnekBangla-subset.ttf",
        &[(2025, 0x00, 0xFF)],
    ),
    (
        "varc_region",
        "api/fonts/varc-6868.ttf",
        &[(2826, 0x00, 0x30)],
    ),
    ("varc_cov", "api/fonts/varc-coverage-longer.ttf", &[]),
    (
        "varc_region_offsets",
        "api/fonts/varc-condition-no-variation-index.ttf",
        &[(1011, 0x04, 0x00), (1042, 0x00, 0x64), (1043, 0x16, 0x6D)],
    ),
];

const VARC_INDEX1: (&str, &str, &[(usize, u8, u8)]) = (
    "varc_index1",
    "api/fonts/varc-condition-no-variation-index.ttf",
    &[(1105, 0x0F, 0x14)],
);

fn reproduction((name, path, changes): (&str, &str, &[(usize, u8, u8)])) -> Vec<u8> {
    let mut data = hb_font(path);
    for &(at, before, after) in changes {
        assert_eq!(data[at], before, "{name} at {at}");
        data[at] = after;
    }
    data
}

/// The `diff_subset` input of `font`: flags 0, glyphs 0 to 127 and
/// U+0020 to U+007F, then the font.
fn fuzz_input(font: &[u8]) -> Vec<u8> {
    let mut input = vec![0, 0, 0, 0, 0x7F, 0x5F];
    input.extend_from_slice(font);
    input
}

fn compare(font: &[u8]) -> Result<Compared, sofel_read_fuzz_hb::Mismatch> {
    let input = fuzz_input(font);
    let (request, font) = SubsetRequest::parse(&input).unwrap();
    compare_subset(font, &request)
}

#[test]
fn adr0221_i11_reproductions_are_skipped() {
    for r in REPRODUCTIONS {
        assert_eq!(compare(&reproduction(r)), Ok(Compared::Skipped), "{}", r.0);
    }
    // I8: the validator Error of varc_index1 skips it.
    assert_eq!(
        compare(&reproduction(VARC_INDEX1)),
        Ok(Compared::Skipped),
        "varc_index1"
    );
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/sofel-read/tests/fuzz-inputs/adr0221-fuzz-varc-region-offsets.bin"
    );
    let fuzz = std::fs::read(path).unwrap();
    assert_eq!(compare(&fuzz), Ok(Compared::Skipped), "cf1a2619");
}

fn glyph(id: u32) -> Glyph {
    Glyph {
        glyph: id,
        cluster: 0,
        x_advance: 500,
        y_advance: 0,
        x_offset: 0,
        y_offset: 0,
    }
}

fn request() -> SubsetRequest {
    SubsetRequest {
        flags: 0,
        pin_all_axes: false,
        glyphs: vec![0, 1],
        unicodes: Vec::new(),
    }
}

#[test]
fn adr0221_i11_warned_source_is_an_allowed_difference() {
    let data = reproduction(REPRODUCTIONS[1]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::WarnedVariationReference)
    );
    let request = request();
    // Two outputs to compare: the subset of the unchanged font, and a
    // copy with its last byte changed.
    let original = hb_font(REPRODUCTIONS[1].1);
    let original = Font::new(&original, 0).unwrap();
    let out = sofel_subset::subset(&original, &request.input(&original)).unwrap();
    let mut other = out.clone();
    let last = other.len() - 1;
    other[last] ^= 1;
    let malformed = Err(SubsetError::Malformed {
        tag: sofel_read::Tag::new(b"GSUB"),
    });
    for (ours, theirs) in [
        (Ok(out.clone()), Some(other.as_slice())),
        (malformed.clone(), Some(out.as_slice())),
        (Ok(out.clone()), None),
    ] {
        assert_eq!(
            compare_subset_results(&font, &request, &ours, theirs),
            Ok(Compared::Skipped)
        );
    }
    assert_eq!(
        compare_subset_results(&font, &request, &Ok(out.clone()), Some(&out)),
        Ok(Compared::Same)
    );
    assert_eq!(
        compare_subset_results(&font, &request, &malformed, None),
        Ok(Compared::Same)
    );
    assert_eq!(
        compare_shape_results(&font, &[glyph(1)], &[glyph(2)]),
        Ok(Compared::Skipped)
    );
    assert_eq!(
        compare_shape_results(&font, &[glyph(1)], &[glyph(1)]),
        Ok(Compared::Same)
    );
}

#[test]
fn adr0221_i12_unwarned_source_still_mismatches() {
    let data = hb_font(REPRODUCTIONS[1].1);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(allowed_source_difference(&font), None);
    let request = request();
    let out = sofel_subset::subset(&font, &request.input(&font)).unwrap();
    let mut other = out.clone();
    let last = other.len() - 1;
    other[last] ^= 1;
    let failed = Err(SubsetError::Malformed {
        tag: sofel_read::Tag::new(b"GSUB"),
    });
    for (ours, theirs) in [
        (Ok(out.clone()), Some(other.as_slice())),
        (failed, Some(out.as_slice())),
        (Ok(out.clone()), None),
    ] {
        assert!(compare_subset_results(&font, &request, &ours, theirs).is_err());
    }
    assert!(compare_shape_results(&font, &[glyph(1)], &[glyph(2)]).is_err());
    assert_eq!(
        compare_shape_results(&font, &[glyph(1)], &[glyph(1)]),
        Ok(Compared::Same)
    );
}

#[test]
fn adr0221_i12_original_fonts_are_the_same() {
    let mut paths: Vec<&str> = REPRODUCTIONS
        .iter()
        .filter(|r| !r.2.is_empty())
        .map(|r| r.1)
        .collect();
    paths.dedup();
    assert_eq!(paths.len(), 5);
    for path in paths {
        assert_eq!(compare(&hb_font(path)), Ok(Compared::Same), "{path}");
    }
}
