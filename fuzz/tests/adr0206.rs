//! Root ADR 0206: the round-trip checks of the `subset` and `rebuild`
//! fuzz targets, on the rows of the ADR's boundary table. The valid
//! fonts are HarfBuzz's `test/api/fonts` (`sh scripts/fetch-testdata.sh`);
//! the sfnt inputs are built here.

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

use sofel_font::Font;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Severity, Tag, validate};
use sofel_read_fuzz::{
    Compared, compare_empty, compare_glyph, compare_rebuild, compare_subset, glyph_data,
};
use sofel_subset::{Flags, Input, SetKind};

fn api_font(name: &str) -> Vec<u8> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/testdata"), PathBuf::from)
        .join("harfbuzz/test/api/fonts");
    std::fs::read(dir.join(name))
        .unwrap_or_else(|e| panic!("{name}: {e} (run sh scripts/fetch-testdata.sh)"))
}

fn glyphs(list: &[u32], flags: Flags) -> Input {
    Input::new()
        .with_flags(flags)
        .map_set(SetKind::Glyphs, |s| {
            for &g in list {
                s.add_range(g, g);
            }
        })
}

fn subset_font(font: &Font<'_>, input: &Input) -> Vec<u8> {
    sofel_subset::subset(font, input).expect("the subset succeeds")
}

fn has_validator_error(data: &[u8]) -> bool {
    let font = Font::new(data, 0).unwrap();
    let mut error = false;
    validate::sfnt(&font.sfnt(), &mut |d| error |= d.severity == Severity::Error);
    error
}

#[test]
fn adr0206_i1_skips_empty_input_validator_errors_and_cff2() {
    assert!(Font::new(&[], 0).is_err());
    // An hhea whose major version is 9 is an Error for the validator;
    // the subset leaves hhea and hmtx out and succeeds (root ADR 0204).
    let mut broken = api_font("Roboto-Regular.abc.ttf");
    let sfnt = Sfnt::new(&broken).unwrap();
    let at = sfnt.record(Tag::new(b"hhea")).unwrap().offset as usize;
    broken[at..at + 2].copy_from_slice(&9u16.to_be_bytes());
    assert!(has_validator_error(&broken));
    let font = Font::new(&broken, 0).unwrap();
    let input = glyphs(&[1], Flags::DEFAULT);
    assert!(sofel_subset::subset(&font, &input).is_ok());
    assert_eq!(compare_subset(&font, &input), Ok(Compared::Skipped));

    let cff2 = api_font("AdobeVFPrototype.abc.otf");
    let font = Font::new(&cff2, 0).unwrap();
    assert!(font.sfnt().table(Tag::new(b"CFF2")).is_some());
    assert!(!has_validator_error(&cff2));
    assert!(sofel_subset::subset(&font, &input).is_ok());
    assert_eq!(compare_subset(&font, &input), Ok(Compared::Skipped));
}

#[test]
fn adr0206_i2_glyf_notdef_is_empty_without_notdef_outline() {
    // OpenSans-Regular.ttf has an outline for glyph 0.
    let data = api_font("OpenSans-Regular.ttf");
    let font = Font::new(&data, 0).unwrap();
    assert!(!has_validator_error(&data));
    let input = glyphs(&[0], Flags::DEFAULT);
    assert_eq!(compare_subset(&font, &input), Ok(Compared::Same));
    let out = subset_font(&font, &input);
    let subset = Font::new(&out, 0).unwrap();
    assert_eq!(compare_empty(0, &glyph_data(&subset, 0)), Ok(()));
    assert!(compare_empty(0, &glyph_data(&font, 0)).is_err());
}

#[test]
fn adr0206_i1_notdef_outline_and_cff_glyphs_match() {
    let data = api_font("OpenSans-Regular.ttf");
    let font = Font::new(&data, 0).unwrap();
    let input = glyphs(&[0], Flags::NOTDEF_OUTLINE);
    assert_eq!(compare_subset(&font, &input), Ok(Compared::Same));
    let out = subset_font(&font, &input);
    let subset = Font::new(&out, 0).unwrap();
    assert_eq!(glyph_data(&subset, 0), glyph_data(&font, 0));
    assert!(!glyph_data(&font, 0).0.unwrap().is_empty());

    let cff = api_font("SourceHanSans-Regular.41,4C2E.otf");
    assert!(!has_validator_error(&cff));
    let font = Font::new(&cff, 0).unwrap();
    assert_eq!(
        compare_subset(&font, &glyphs(&[1], Flags::DEFAULT)),
        Ok(Compared::Same)
    );
}

#[test]
fn adr0206_i1_i2_i3_retain_gids_leaves_dropped_glyphs_empty() {
    let data = api_font("Roboto-Regular.abc.ttf");
    let font = Font::new(&data, 0).unwrap();
    let input = glyphs(&[2], Flags::RETAIN_GIDS);
    assert_eq!(compare_subset(&font, &input), Ok(Compared::Same));
    let out = subset_font(&font, &input);
    let subset = Font::new(&out, 0).unwrap();
    assert_eq!(compare_empty(1, &glyph_data(&subset, 1)), Ok(()));
    assert!(compare_empty(1, &glyph_data(&font, 1)).is_err());
}

#[test]
fn adr0206_i1_changed_outline_is_a_mismatch() {
    let data = api_font("Roboto-Regular.abc.ttf");
    let font = Font::new(&data, 0).unwrap();
    let source = glyph_data(&font, 1);
    assert_eq!(compare_glyph(1, 1, &source, &source), Ok(()));
    let mut changed = source.clone();
    changed.0.as_mut().unwrap().pop();
    assert!(compare_glyph(1, 1, &changed, &source).is_err());
    let mut wider = source.clone();
    wider.1 += 1;
    assert!(compare_glyph(1, 1, &wider, &source).is_err());
}

/// The sum of the whole file as big-endian words, as I5 reads it.
fn whole_sum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut w = [0u8; 4];
        w[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(w))
    })
}

#[test]
fn adr0206_i4_i6_rebuild_keeps_tables() {
    assert_eq!(compare_rebuild(&[]), Ok(Compared::Skipped));
    let one = build::sfnt(&[(b"cmap", build::cmap(&[]))]);
    assert_eq!(compare_rebuild(&one), Ok(Compared::Same));
    let none = build::sfnt(&[]);
    assert_eq!(compare_rebuild(&none), Ok(Compared::Same));
    let dfont = build::dfont(&[(b"sfnt", vec![(128, build::sample_font())])]);
    assert_eq!(compare_rebuild(&dfont), Ok(Compared::Skipped));
}

#[test]
fn adr0206_i4_i5_i6_head_checksum() {
    let font = build::sample_font();
    assert_eq!(compare_rebuild(&font), Ok(Compared::Same));
    let tables: Vec<(Tag, Vec<u8>)> = build::sample_tables()
        .into_iter()
        .map(|(t, d)| (Tag::new(t), d))
        .collect();
    let refs: Vec<(Tag, &[u8])> = tables.iter().map(|(t, d)| (*t, d.as_slice())).collect();
    let out = sofel_write::build_sfnt(&refs).unwrap();
    assert_eq!(Sfnt::new(&out).unwrap().table(Tag::new(b"head")).unwrap().len(), 54);
    assert_eq!(whole_sum(&out), 0xB1B0_AFBA);
}

#[test]
fn adr0206_i4_i6_table_outside_the_file_is_left_out() {
    let mut font = build::sample_font();
    let sfnt = Sfnt::new(&font).unwrap();
    let index = sfnt
        .records()
        .position(|r| r.tag == Tag::new(b"cmap"))
        .unwrap();
    let at = 12 + 16 * index + 12;
    font[at..at + 4].copy_from_slice(&0x00FF_FFFFu32.to_be_bytes());
    let sfnt = Sfnt::new(&font).unwrap();
    assert!(sfnt.table(Tag::new(b"cmap")).is_none());
    assert_eq!(compare_rebuild(&font), Ok(Compared::Same));
}
