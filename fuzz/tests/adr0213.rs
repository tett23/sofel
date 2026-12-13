//! Root ADR 0213: the round-trip check of the `subset` fuzz target skips
//! a subset without `head` where HarfBuzz writes none either. The inputs
//! are HarfBuzz's `test/api/fonts/Roboto-Regular.abc.ttf`
//! (`sh scripts/fetch-testdata.sh`), changed here.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use std::path::PathBuf;

use sofel_font::{Font, FontError};
use sofel_read::sfnt::Sfnt;
use sofel_read::{Severity, Tag, validate};
use sofel_read_fuzz::{Compared, compare_subset, head_less_subset_is_expected};
use sofel_subset::{Flags, Input, SetKind};

fn roboto() -> Vec<u8> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/testdata"),
            PathBuf::from,
        )
        .join("harfbuzz/test/api/fonts");
    let name = "Roboto-Regular.abc.ttf";
    std::fs::read(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e} (run sh scripts/fetch-testdata.sh)"))
}

/// Renames the table directory records tagged `from` to `to`.
fn rename(data: &mut [u8], from: &[u8; 4], to: &[u8; 4]) {
    let n = u16::from_be_bytes([data[4], data[5]]) as usize;
    for i in 0..n {
        let r = 12 + 16 * i;
        if &data[r..r + 4] == from {
            data[r..r + 4].copy_from_slice(to);
        }
    }
}

/// Roboto with head's `glyphDataFormat` set to `format` (input A).
fn glyph_data_format(format: u16) -> Vec<u8> {
    let mut data = roboto();
    let at = Sfnt::new(&data)
        .unwrap()
        .record(Tag::new(b"head"))
        .unwrap()
        .offset as usize;
    data[at + 52..at + 54].copy_from_slice(&format.to_be_bytes());
    data
}

/// Roboto with `head` renamed to `bhed` and no outline table (input B).
fn bhed_only() -> Vec<u8> {
    let mut data = roboto();
    rename(&mut data, b"glyf", b"zlyf");
    rename(&mut data, b"loca", b"zoca");
    rename(&mut data, b"head", b"bhed");
    data
}

/// Roboto with `glyf` renamed to `GLYF`, and `loca` to `LOCA` when
/// `with_loca` (input C).
fn wide_glyf(with_loca: bool) -> Vec<u8> {
    let mut data = roboto();
    rename(&mut data, b"glyf", b"GLYF");
    if with_loca {
        rename(&mut data, b"loca", b"LOCA");
    }
    data
}

/// Opens `data`, checks that the validator finds no `Error`, and gives
/// `compare_subset` and whether the subset opens without `NoHead`, for
/// glyph 1 with `flags`.
fn compare(data: &[u8], flags: Flags) -> (Result<Compared, sofel_read_fuzz::Mismatch>, bool) {
    let font = Font::new(data, 0).unwrap();
    let mut error = false;
    validate::sfnt(&font.sfnt(), &mut |d| {
        error |= d.severity == Severity::Error
    });
    assert!(!error);
    let input = Input::new()
        .with_flags(flags)
        .map_set(SetKind::Glyphs, |s| s.add_range(1, 1));
    let out = sofel_subset::subset(&font, &input).unwrap();
    let no_head = matches!(Font::new(&out, 0), Err(FontError::NoHead));
    (compare_subset(&font, &input), no_head)
}

#[test]
fn adr0213_i1_i2_glyph_data_format_above_one_is_skipped() {
    assert_eq!(
        compare(&glyph_data_format(2), Flags::DEFAULT),
        (Ok(Compared::Skipped), true)
    );
}

#[test]
fn adr0213_i3_glyph_data_format_one_is_compared() {
    assert_eq!(
        compare(&glyph_data_format(1), Flags::DEFAULT),
        (Ok(Compared::Same), false)
    );
}

#[test]
fn adr0213_i1_i2_bhed_font_is_skipped() {
    assert_eq!(
        compare(&bhed_only(), Flags::DEFAULT),
        (Ok(Compared::Skipped), true)
    );
}

#[test]
fn adr0213_i3_bhed_font_with_passthrough_is_compared() {
    assert_eq!(
        compare(&bhed_only(), Flags::PASSTHROUGH_UNRECOGNIZED),
        (Ok(Compared::Same), false)
    );
}

#[test]
fn adr0213_i1_i2_glyf_wide_without_loca_wide_is_skipped() {
    assert_eq!(
        compare(&wide_glyf(false), Flags::DEFAULT),
        (Ok(Compared::Skipped), true)
    );
    assert_eq!(
        compare(&wide_glyf(false), Flags::PASSTHROUGH_UNRECOGNIZED),
        (Ok(Compared::Skipped), true)
    );
}

#[test]
fn adr0213_i3_glyf_wide_with_loca_wide_is_compared() {
    assert_eq!(
        compare(&wide_glyf(true), Flags::DEFAULT),
        (Ok(Compared::Same), false)
    );
}

/// The tables of Roboto without those tagged in `drop`, written by
/// `build_sfnt`.
fn without(data: &[u8], drop: &[&[u8; 4]]) -> Vec<u8> {
    let sfnt = Sfnt::new(data).unwrap();
    let tables: Vec<(Tag, &[u8])> = sfnt
        .records()
        .filter(|r| !drop.iter().any(|t| Tag::new(t) == r.tag))
        .map(|r| (r.tag, r.data(data).unwrap()))
        .collect();
    sofel_write::build_sfnt(&tables).unwrap()
}

#[test]
fn adr0213_i2_expected_only_for_s1_or_s2() {
    let data = roboto();
    let source = Sfnt::new(&data).unwrap();
    // Neither S1 nor S2: the subset keeps glyf and lacks only head.
    let head_only = without(&data, &[b"head"]);
    assert!(!head_less_subset_is_expected(
        &source,
        &Sfnt::new(&head_only).unwrap()
    ));
    // S1: glyf, loca and head are gone.
    let outline = without(&data, &[b"head", b"glyf", b"loca"]);
    assert!(head_less_subset_is_expected(
        &source,
        &Sfnt::new(&outline).unwrap()
    ));
    // S2: an sfnt without tables has no head.
    let empty = sofel_write::build_sfnt(&[]).unwrap();
    let empty = Sfnt::new(&empty).unwrap();
    assert!(head_less_subset_is_expected(&empty, &empty));
}
