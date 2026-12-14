//! Root ADR 0225: subsetting a COLR whose DeltaSetIndexMap maps a kept
//! variation index to a row while the COLR has no ItemVariationStore is
//! unchanged: `Malformed { tag: COLR }`, and an output with every axis
//! pinned (I4).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::path::{Path, PathBuf};

use build::{Buf, HeadSpec, colr_v1, head, maxp05, sfnt};
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_subset::{Flags, Input, SetKind, SubsetError};

const COLR: Tag = Tag::new(b"COLR");

/// Entries 0 and 1 of the DeltaSetIndexMap of HarfBuzz's
/// `colr-null-store-sentinel-map.ttf` (bytes 880 to 887, COLR+112 to
/// +119) as in the fuzz input `crash-8ef78bd9…`: (256, 0) and (0, 364)
/// (`crates/sofel-read/tests/fuzz-inputs/README.md`).
const FUZZ_PATCH: [(usize, u8, u8); 8] = [
    (880, 0xFF, 0x01),
    (881, 0xFF, 0x00),
    (882, 0xFF, 0x00),
    (883, 0xFF, 0x00),
    (884, 0xFF, 0x00),
    (885, 0xFF, 0x00),
    (886, 0xFF, 0x01),
    (887, 0xFF, 0x6C),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn testdata_font(name: &str) -> Option<Vec<u8>> {
    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(|| root().join("target/testdata"), PathBuf::from);
    let path = testdata.join("harfbuzz/test/api/fonts").join(name);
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

fn fuzz_font() -> Option<Vec<u8>> {
    let mut bytes = testdata_font("colr-null-store-sentinel-map.ttf")?;
    for (at, before, after) in FUZZ_PATCH {
        assert_eq!(bytes[at], before, "byte {at}");
        bytes[at] = after;
    }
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

/// The request of `diff_subset` for the six bytes `00 00 00 00 7f 5f`:
/// glyphs 0 to 127 and U+0020 to U+007F.
fn fuzz_input() -> Input {
    Input::new()
        .with_flags(Flags::DEFAULT)
        .map_set(SetKind::Glyphs, |s| s.add_range(0, 127))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x7f))
}

#[test]
fn adr0225_i4_subsetting_is_unchanged() {
    let min = min_font();
    let font = Font::new(&min, 0).unwrap();
    assert_eq!(
        sofel_subset::subset(&font, &fuzz_input()),
        Err(SubsetError::Malformed { tag: COLR })
    );
    let Some(bytes) = fuzz_font() else {
        return;
    };
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        sofel_subset::subset(&font, &fuzz_input()),
        Err(SubsetError::Malformed { tag: COLR })
    );
    let pinned = fuzz_input().with_all_axes_pinned_to_default(&font).unwrap();
    let out = sofel_subset::subset(&font, &pinned).unwrap();
    assert_eq!(out.len(), 728);
}
