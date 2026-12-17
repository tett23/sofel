//! Root ADR 0234: subsetting `CPAL` reads `colorRecordsArrayOffset == 0`
//! from offset 0 of the table (I1), while leaving non-zero offsets and
//! version 1 null extension offsets unchanged (I2).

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

use build::{Buf, colr_v0, cpal, sample_tables, sfnt};
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::cpal::Cpal;
use sofel_font::read::sfnt::Sfnt;
use sofel_subset::{Flags, Input, SetKind, subset};

const CPAL: Tag = Tag::new(b"CPAL");

/// Reduced synthetic regression font extracted from
/// `crash-610dc001e956680c070e37e748e1f65abf982d57` (without the 6-byte
/// fuzz request header).
const FUZZ_CPAL_ZERO_OFFSET: &[u8] =
    include_bytes!("fuzz-inputs/adr0234-fuzz-cpal-zero-offset.bin");

/// The six bytes of fuzz configuration for `FUZZ_CPAL_ZERO_OFFSET`,
/// `crash-610dc001`, and `crash-ba702386`: flags 0, glyphs 0..=127,
/// U+0020..=U+007F.
const FUZZ_CONFIG: [u8; 6] = [0x00, 0x00, 0x00, 0x00, 0x7f, 0x5f];

/// Byte changes from `harfbuzz/test/api/fonts/COLRv0.extents.ttf` to the
/// font of `crash-610dc001e956680c070e37e748e1f65abf982d57`.
const PATCH_610DC001: [(usize, u8, u8); 2] = [(459, 0x24, 0x00), (460, 0x00, 0x24)];

/// Byte changes from
/// `harfbuzz/test/shape/data/in-house/fonts/53374c7ca3657be37efde7ed02ae34229a56ae1f.ttf`
/// to the font of `crash-ba70238654b04ae6f126a1d45bf56de9d3d69e36`.
const PATCH_BA702386: [(usize, u8, u8); 3] =
    [(3942, 0x00, 0x04), (4359, 0x10, 0x00), (4361, 0x00, 0x10)];

fn fuzz_input() -> Input {
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let count = u32::from(FUZZ_CONFIG[4] & 0x7F);
    let chars = u32::from(FUZZ_CONFIG[5]);
    Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first + count))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars))
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn patched_testdata(rel: &str, patch: &[(usize, u8, u8)]) -> Option<Vec<u8>> {
    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(|| root().join("target/testdata"), PathBuf::from);
    let path = testdata.join("harfbuzz/test").join(rel);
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

fn out_cpal(out: &[u8]) -> Vec<u8> {
    Sfnt::new(out).unwrap().table(CPAL).unwrap().to_vec()
}

/// Hand-made minimal font with `colorRecordsArrayOffset == 0` in CPAL v0:
/// all kept records are non-zero bytes read from the CPAL header and
/// trailing bytes, and both palettes remain distinct.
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

#[test]
fn adr0234_i1_cpal_color_records_at_zero_offset() {
    // 1. Hand-made v0 font with colorRecordsArrayOffset == 0.
    let min_v0 = min_zero_offset_v0_font();
    let out = subset(
        &Font::new(&min_v0, 0).unwrap(),
        &Input::new().map_set(SetKind::Unicodes, |s| s.add(b'A' as u32)),
    )
    .unwrap();
    let cpal_bytes = out_cpal(&out);
    let p = Cpal::new(&cpal_bytes).unwrap();
    assert_eq!(p.num_palette_entries(), 2);
    assert_eq!(p.num_palettes(), 2);
    assert_eq!(p.num_color_records(), 4);
    assert_eq!(p.first_color_record(0), Some(0));
    assert_eq!(p.first_color_record(1), Some(2));
    assert_eq!(p.color(0, 0), Some([0x00, 0x00, 0x00, 0x03]));
    assert_eq!(p.color(0, 1), Some([0x00, 0x02, 0x00, 0x06]));
    assert_eq!(p.color(1, 0), Some([0x00, 0x00, 0x00, 0x03]));
    assert_eq!(p.color(1, 1), Some([0xaa, 0xbb, 0xcc, 0xff]));
    assert_eq!(
        cpal_bytes,
        vec![
            0, 0, 0, 2, 0, 2, 0, 4, 0, 0, 0, 16, 0, 0, 0, 2, 0, 0, 0, 3, 0, 2, 0, 6, 0, 0, 0, 3,
            0xaa, 0xbb, 0xcc, 0xff,
        ]
    );

    // 2. Reduced fuzz input extracted from crash-610dc001.
    let out = subset(&Font::new(FUZZ_CPAL_ZERO_OFFSET, 0).unwrap(), &fuzz_input()).unwrap();
    let cpal_bytes = out_cpal(&out);
    assert_eq!(cpal_bytes.len(), 76);
    let p = Cpal::new(&cpal_bytes).unwrap();
    assert_eq!(p.version(), 1);
    assert_eq!(p.num_palette_entries(), 5);
    assert_eq!(p.num_palettes(), 2);
    assert_eq!(p.num_color_records(), 10);
    assert_eq!(p.first_color_record(0), Some(0));
    assert_eq!(p.first_color_record(1), Some(5));
    assert_eq!(p.palette_flags(0), 1);
    assert_eq!(p.palette_flags(1), 2);
    // Palette 0 had first = 9216 >= numColorRecords, so its entries are 0.
    for entry in 0..5 {
        assert_eq!(p.color(0, entry), Some([0, 0, 0, 0]));
    }
    // Palette 1 reads records 5..10 starting at CPAL offset 0 (header/v1/trailing).
    assert_eq!(p.color(1, 0), Some([0, 0, 0, 0]));
    assert_eq!(p.color(1, 1), Some([0, 0, 0, 0]));
    assert_eq!(p.color(1, 2), Some([0, 0, 0, 1]));
    assert_eq!(p.color(1, 3), Some([0, 0, 0, 2]));
    assert_eq!(p.color(1, 4), Some([0x11, 0x22, 0x33, 0xff]));
    assert_eq!(
        cpal_bytes,
        vec![
            0, 1, 0, 5, 0, 2, 0, 10, 0, 0, 0, 36, 0, 0, 0, 5, 0, 0, 0, 28, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0x11, 0x22, 0x33, 0xff,
        ]
    );

    // 3. Reconstructed fuzz crash inputs when testdata is available.
    if let Some(crash_610dc001) = patched_testdata("api/fonts/COLRv0.extents.ttf", &PATCH_610DC001)
    {
        let out = subset(&Font::new(&crash_610dc001, 0).unwrap(), &fuzz_input()).unwrap();
        let cpal_bytes = out_cpal(&out);
        assert_eq!(cpal_bytes.len(), 76);
        let p = Cpal::new(&cpal_bytes).unwrap();
        assert_eq!(p.num_color_records(), 10);
        assert_eq!(p.color(1, 2), Some([0, 0, 0, 1]));
        assert_eq!(p.color(1, 3), Some([0, 0, 0, 2]));
        assert_eq!(p.color(1, 4), Some([0x37, 0xaf, 0xd4, 0xff]));
    }

    if let Some(crash_ba702386) = patched_testdata(
        "shape/data/in-house/fonts/53374c7ca3657be37efde7ed02ae34229a56ae1f.ttf",
        &PATCH_BA702386,
    ) {
        let out = subset(&Font::new(&crash_ba702386, 0).unwrap(), &fuzz_input()).unwrap();
        let cpal_bytes = out_cpal(&out);
        assert_eq!(cpal_bytes.len(), 40);
        let p = Cpal::new(&cpal_bytes).unwrap();
        assert_eq!(p.num_palette_entries(), 3);
        assert_eq!(p.num_color_records(), 6);
        assert_eq!(p.first_color_record(0), Some(0));
        assert_eq!(p.first_color_record(1), Some(3));
    }
}

#[test]
fn adr0234_i2_cpal_non_zero_records_and_null_v1_arrays() {
    let records: Vec<[u8; 4]> = (0..8u8).map(|i| [i + 1, i + 2, i + 3, 0xFF]).collect();
    let colr = colr_v0(&[(1, 0, 2)], &[(20, 0), (21, 2)]);
    let cases = [
        ("v0", cpal(4, &[0, 4], &records, None)),
        (
            "v1-all-null",
            cpal(4, &[0, 4], &records, Some((None, None, None))),
        ),
        (
            "v1-flags-only",
            cpal(4, &[0, 4], &records, Some((Some(vec![1, 2]), None, None))),
        ),
        (
            "v1-labels-only",
            cpal(
                4,
                &[0, 4],
                &records,
                Some((None, Some(vec![300, 301]), None)),
            ),
        ),
        (
            "v1-color-labels-only",
            cpal(
                4,
                &[0, 4],
                &records,
                Some((None, None, Some(vec![400, 401, 402, 403]))),
            ),
        ),
        (
            "v1-flags-and-color-labels",
            cpal(
                4,
                &[0, 4],
                &records,
                Some((Some(vec![1, 3]), None, Some(vec![400, 401, 402, 403]))),
            ),
        ),
    ];
    let input = Input::new().map_set(SetKind::Unicodes, |s| s.add(b'A' as u32));
    let mut got = Vec::new();
    for (name, cpal_t) in cases {
        let mut tables = sample_tables();
        tables.push((b"COLR", colr.clone()));
        tables.push((b"CPAL", cpal_t));
        tables.sort_by_key(|(t, _)| **t);
        let font_bytes = sfnt(&tables);
        let out = subset(&Font::new(&font_bytes, 0).unwrap(), &input).unwrap();
        got.push((name, out_cpal(&out)));
    }
    assert_eq!(got.len(), 6);
    assert_eq!(
        got[0].1,
        vec![
            0, 0, 0, 2, 0, 2, 0, 4, 0, 0, 0, 16, 0, 0, 0, 2, 1, 2, 3, 255, 3, 4, 5, 255, 5, 6, 7,
            255, 7, 8, 9, 255
        ]
    );
    assert_eq!(
        got[1].1,
        vec![
            0, 1, 0, 2, 0, 2, 0, 4, 0, 0, 0, 28, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
            2, 3, 255, 3, 4, 5, 255, 5, 6, 7, 255, 7, 8, 9, 255
        ]
    );
    assert_eq!(
        got[2].1,
        vec![
            0, 1, 0, 2, 0, 2, 0, 4, 0, 0, 0, 36, 0, 0, 0, 2, 0, 0, 0, 28, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 1, 0, 0, 0, 2, 1, 2, 3, 255, 3, 4, 5, 255, 5, 6, 7, 255, 7, 8, 9, 255
        ]
    );
    assert_eq!(
        got[3].1,
        vec![
            0, 1, 0, 2, 0, 2, 0, 4, 0, 0, 0, 32, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 0,
            1, 44, 1, 45, 1, 2, 3, 255, 3, 4, 5, 255, 5, 6, 7, 255, 7, 8, 9, 255
        ]
    );
    assert_eq!(
        got[4].1,
        vec![
            0, 1, 0, 2, 0, 2, 0, 4, 0, 0, 0, 32, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 28,
            1, 144, 1, 146, 1, 2, 3, 255, 3, 4, 5, 255, 5, 6, 7, 255, 7, 8, 9, 255
        ]
    );
    assert_eq!(
        got[5].1,
        vec![
            0, 1, 0, 2, 0, 2, 0, 4, 0, 0, 0, 40, 0, 0, 0, 2, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0, 0, 28,
            1, 144, 1, 146, 0, 0, 0, 1, 0, 0, 0, 3, 1, 2, 3, 255, 3, 4, 5, 255, 5, 6, 7, 255, 7, 8,
            9, 255
        ]
    );
}
