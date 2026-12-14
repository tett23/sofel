//! Root ADR 0225: a source font whose COLR maps a variation index to a
//! row through its DeltaSetIndexMap without an ItemVariationStore falls
//! under `warning:warned_variation_reference` (root ADR 0205, root ADR
//! 0221). The fuzz input is HarfBuzz's `colr-null-store-sentinel-map.ttf`
//! with the ADR's byte changes (`sh scripts/fetch-testdata.sh`), and
//! HarfBuzz is the library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../crates/sofel-read/tests/support/build.rs"]
mod build;

use std::path::PathBuf;

use build::{Buf, HeadSpec, colr_v1, head, maxp05, sfnt};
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

fn sentinel_font() -> Option<Vec<u8>> {
    let path = testdata().join("harfbuzz/test/api/fonts/colr-null-store-sentinel-map.ttf");
    match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(_) => {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "missing {}; run scripts/fetch-testdata.sh",
                path.display()
            );
            eprintln!("missing {}; skipped", path.display());
            None
        }
    }
}

/// Entries 0 (bytes 880 to 883) and 1 (884 to 887) of the
/// DeltaSetIndexMap as in the fuzz input `crash-8ef78bd9…`: (256, 0) and
/// (0, 364) (`crates/sofel-read/tests/fuzz-inputs/README.md`).
const ENTRY_0: [(usize, u8, u8); 4] = [
    (880, 0xFF, 0x01),
    (881, 0xFF, 0x00),
    (882, 0xFF, 0x00),
    (883, 0xFF, 0x00),
];
const ENTRY_1: [(usize, u8, u8); 4] = [
    (884, 0xFF, 0x00),
    (885, 0xFF, 0x00),
    (886, 0xFF, 0x01),
    (887, 0xFF, 0x6C),
];

fn patched(changes: &[(usize, u8, u8)]) -> Option<Vec<u8>> {
    let mut bytes = sentinel_font()?;
    for &(at, before, after) in changes {
        assert_eq!(bytes[at], before, "byte {at}");
        bytes[at] = after;
    }
    Some(bytes)
}

/// The fuzz input's font: both entries changed.
fn fuzz_font() -> Option<Vec<u8>> {
    patched(&[ENTRY_0, ENTRY_1].concat())
}

/// Variant D: only entry 1, which `varIndexBase + 1` maps with, changed.
fn variant_d() -> Option<Vec<u8>> {
    patched(&ENTRY_1)
}

/// Variant C: the fuzz input's font with `varIndexMapOffset` (COLR+26,
/// byte 794) 0.
fn variant_c() -> Option<Vec<u8>> {
    let mut bytes = fuzz_font()?;
    assert_eq!(&bytes[794..798], &[0, 0, 0, 0x6C]);
    bytes[797] = 0;
    Some(bytes)
}

/// The minimal reproduction: COLR, head and maxp; glyph 0's paint is a
/// PaintVarSolid with `varIndexBase` 0, the DeltaSetIndexMap maps index
/// 0 to (0, 0), and there is no ItemVariationStore.
fn min_font() -> Vec<u8> {
    let paint = Buf::new().u8(3).u16(0xFFFF).i16(0x4000).u32(0).done();
    let mut colr = colr_v1(&[], &[], &[paint], &[(0, 0)], &[], &[]);
    let at = colr.len() as u32;
    colr[26..30].copy_from_slice(&at.to_be_bytes());
    colr.extend_from_slice(&Buf::new().u8(0).u8(0).u16(1).u8(0).done());
    sfnt(&[
        (b"COLR", colr),
        (b"head", head(HeadSpec::default())),
        (b"maxp", maxp05(1)),
    ])
}

/// The `diff_subset` input of `font` with the first two bytes `flags`:
/// glyphs 0 to 127 and U+0020 to U+007F, then the font.
fn compare_with(flags: u16, font: &[u8]) -> Result<Compared, sofel_read_fuzz_hb::Mismatch> {
    let mut input = flags.to_be_bytes().to_vec();
    input.extend_from_slice(&[0, 0, 0x7F, 0x5F]);
    input.extend_from_slice(font);
    let (request, font) = SubsetRequest::parse(&input).unwrap();
    compare_subset(font, &request)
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

#[test]
fn adr0225_i5_fuzz_input_is_skipped() {
    assert_eq!(compare_with(0, &min_font()), Ok(Compared::Skipped), "min");
    let (Some(fuzz), Some(d)) = (fuzz_font(), variant_d()) else {
        return;
    };
    assert_eq!(compare_with(0, &fuzz), Ok(Compared::Skipped), "fuzz input");
    assert_eq!(compare_with(0, &d), Ok(Compared::Skipped), "variant D");
}

#[test]
fn adr0225_i5_warned_source_is_an_allowed_difference() {
    let data = min_font();
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        allowed_source_difference(&font),
        Some(Allowed::WarnedVariationReference)
    );
    let request = SubsetRequest {
        flags: 0,
        pin_all_axes: false,
        glyphs: vec![0],
        unicodes: Vec::new(),
    };
    let out = vec![0u8, 1, 0, 0];
    let other = vec![0u8, 1, 0, 1];
    let malformed = Err(SubsetError::Malformed {
        tag: sofel_read::Tag::new(b"COLR"),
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
fn adr0225_i5_pinned_fuzz_input_is_the_same() {
    let Some(fuzz) = fuzz_font() else {
        return;
    };
    assert_eq!(compare_with(0x8000, &fuzz), Ok(Compared::Same));
}

#[test]
fn adr0225_i6_sentinel_maps_are_the_same() {
    let (Some(sentinel), Some(c)) = (sentinel_font(), variant_c()) else {
        return;
    };
    for (name, data) in [("sentinel", &sentinel), ("variant C", &c)] {
        let font = Font::new(data, 0).unwrap();
        assert_eq!(allowed_source_difference(&font), None, "{name}");
        assert_eq!(compare_with(0, data), Ok(Compared::Same), "{name}");
    }
}
