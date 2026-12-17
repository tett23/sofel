//! Root ADR 0234 A3: differential subsetting on inputs whose `CPAL` has
//! `colorRecordsArrayOffset == 0` matches HarfBuzz 15.1.0 (`Compared::Same`).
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

use build::{Buf, colr_v0, sample_tables, sfnt};
use sofel_read::Tag;
use sofel_read::sfnt::Sfnt;
use sofel_read_fuzz_hb::{Compared, SubsetRequest, check_diff_subset, compare_subset, hb_subset};

const FUZZ_CPAL_ZERO_OFFSET: &[u8] =
    include_bytes!("../../crates/sofel-subset/tests/fuzz-inputs/adr0234-fuzz-cpal-zero-offset.bin");

/// The first six bytes of `crash-610dc001` and `crash-ba702386`:
/// flags 0, glyphs 0 to 127, U+0020 to U+007F.
const PREFIX: [u8; 6] = [0x00, 0x00, 0x00, 0x00, 0x7f, 0x5f];

/// Byte changes from `harfbuzz/test/api/fonts/COLRv0.extents.ttf` to the
/// font of `crash-610dc001e956680c070e37e748e1f65abf982d57`.
const PATCH_610DC001: [(usize, u8, u8); 2] = [(459, 0x24, 0x00), (460, 0x00, 0x24)];

/// Byte changes from
/// `harfbuzz/test/shape/data/in-house/fonts/53374c7ca3657be37efde7ed02ae34229a56ae1f.ttf`
/// to the font of `crash-ba70238654b04ae6f126a1d45bf56de9d3d69e36`.
const PATCH_BA702386: [(usize, u8, u8); 3] =
    [(3942, 0x00, 0x04), (4359, 0x10, 0x00), (4361, 0x00, 0x10)];

fn testdata() -> PathBuf {
    std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/testdata"),
        PathBuf::from,
    )
}

fn patched_testdata(rel: &str, patch: &[(usize, u8, u8)]) -> Option<Vec<u8>> {
    let path = testdata().join("harfbuzz/test").join(rel);
    match std::fs::read(&path) {
        Ok(mut bytes) => {
            for &(at, before, after) in patch {
                assert_eq!(bytes[at], before, "byte {at} of {}", path.display());
                bytes[at] = after;
            }
            Some(bytes)
        }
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

/// Minimal synthetic font with `colorRecordsArrayOffset == 0` in CPAL v0
/// and distinct non-zero header/trailing bytes as color records.
fn min_zero_offset_v0_font() -> Vec<u8> {
    let cpal = Buf::new()
        .u16(0) // version 0
        .u16(3) // numPaletteEntries
        .u16(2) // numPalettes
        .u16(6) // numColorRecords
        .u32(0) // colorRecordsArrayOffset = 0
        .u16(0) // palette 0 starts at record 0
        .u16(3) // palette 1 starts at record 3
        .bytes(&[0xaa, 0xbb, 0xcc, 0xff])
        .bytes(&[0xdd, 0xee, 0x01, 0xff])
        .done();
    let colr = colr_v0(&[(1, 0, 2)], &[(20, 0), (21, 1)]);
    let mut tables = sample_tables();
    tables.push((b"COLR", colr));
    tables.push((b"CPAL", cpal));
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

fn cpal_len(sfnt_bytes: &[u8]) -> usize {
    Sfnt::new(sfnt_bytes)
        .unwrap()
        .table(Tag::new(b"CPAL"))
        .unwrap()
        .len()
}

#[test]
fn adr0234_a3_diff_subset_matches_harfbuzz() {
    let reduced = [PREFIX.as_slice(), FUZZ_CPAL_ZERO_OFFSET].concat();
    let (req, font) = SubsetRequest::parse(&reduced).unwrap();
    let hb = hb_subset(font, &req).unwrap();
    assert_eq!(cpal_len(&hb), 76);
    assert_eq!(compare_subset(font, &req), Ok(Compared::Same));
    check_diff_subset(&reduced);

    let min_v0 = min_zero_offset_v0_font();
    let min_req = SubsetRequest {
        flags: 0,
        pin_all_axes: false,
        glyphs: vec![0, 1],
        unicodes: vec![0x41],
    };
    assert_eq!(compare_subset(&min_v0, &min_req), Ok(Compared::Same));

    if let Some(crash_610dc001) = patched_testdata("api/fonts/COLRv0.extents.ttf", &PATCH_610DC001)
    {
        let full = [PREFIX.as_slice(), crash_610dc001.as_slice()].concat();
        let (req, font) = SubsetRequest::parse(&full).unwrap();
        let hb = hb_subset(font, &req).unwrap();
        assert_eq!(cpal_len(&hb), 76);
        assert_eq!(compare_subset(font, &req), Ok(Compared::Same));
        check_diff_subset(&full);
    }

    if let Some(crash_ba702386) = patched_testdata(
        "shape/data/in-house/fonts/53374c7ca3657be37efde7ed02ae34229a56ae1f.ttf",
        &PATCH_BA702386,
    ) {
        let full = [PREFIX.as_slice(), crash_ba702386.as_slice()].concat();
        let (req, font) = SubsetRequest::parse(&full).unwrap();
        let hb = hb_subset(font, &req).unwrap();
        assert_eq!(cpal_len(&hb), 40);
        assert_eq!(compare_subset(font, &req), Ok(Compared::Same));
        check_diff_subset(&full);
    }
}
