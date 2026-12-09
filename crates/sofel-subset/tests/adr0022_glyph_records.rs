//! Root ADR 0022: the subset has no validator `Error`, and matches
//! HarfBuzz 15.1.0's `hb-subset` for tables that are not broken.
//! HarfBuzz's sanitizer does not check that the records of VORG and of
//! COLR's BaseGlyphList ascend by glyph id, and `VORG::subset` and
//! `BaseGlyphList::subset` write the kept records as they are, so a
//! repeated or out-of-order glyph stays in the output. sofel keeps a
//! record only if HarfBuzz's own lookup of its glyph
//! (`VORG::get_y_origin`, `get_base_glyph_paintrecord`, both
//! `hb_bsearch`) finds that record: the output gives every glyph what
//! HarfBuzz reads from the source, and a table whose records ascend is
//! written as HarfBuzz writes it.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::Font;
use sofel_font::read::sfnt::Sfnt;
use sofel_font::read::{Severity, Tag, validate};
use sofel_subset::{Flags, Input, SetKind, subset};

/// The font of the `subset` fuzz target's input in PR #532's CI (run
/// 48328271725, `crash-074f693ab70e2169277a10b8b5a8edbf53868c5e`, 176
/// bytes) without its first six bytes of flags and sets: a VORG with
/// two records for glyph 0.
const FUZZ_VORG_DUPLICATES: &[u8] = include_bytes!("fuzz-inputs/adr0022-fuzz-vorg-duplicates.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x5b, 0xfe, 0x43, 0x42, 0x55, 0x43];

const VORG: Tag = Tag::new(b"VORG");

/// The input the fuzz target builds from `FUZZ_CONFIG`: flags 0x5BFE
/// (with `RETAIN_GIDS`), glyphs 0x4342 to 0x4397 and U+0020 to U+0063.
fn fuzz_input() -> Input {
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let count = u32::from(FUZZ_CONFIG[4] & 0x7F);
    let chars = u32::from(FUZZ_CONFIG[5]);
    assert_eq!(
        (flags, first, FUZZ_CONFIG[4] & 0x80, count, chars),
        (0x5BFE, 0x4342, 0, 0x55, 0x43)
    );
    Input::new()
        .with_flags(Flags(flags))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first + count))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars))
}

/// A version 1.0 VORG with `defaultVertOriginY` 900 and `records`.
fn vorg(records: &[(u16, u16)]) -> Vec<u8> {
    [1, 0, 900, records.len() as u16]
        .into_iter()
        .chain(records.iter().flat_map(|&(g, y)| [g, y]))
        .flat_map(u16::to_be_bytes)
        .collect()
}

fn font_with_vorg(records: &[(u16, u16)]) -> Vec<u8> {
    let mut t = sample_tables();
    t.push((b"VORG", vorg(records)));
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

/// The output's VORG and the validator's `Error`s on the output.
fn subset_vorg(font: &[u8], input: &Input) -> (Vec<u8>, Vec<String>) {
    let out = subset(&Font::new(font, 0).unwrap(), input).unwrap();
    let s = Sfnt::new(&out).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&s, &mut |d| {
        if d.severity == Severity::Error {
            errors.push(format!("{d:?}"));
        }
    });
    (s.table(VORG).unwrap().to_vec(), errors)
}

/// The subset to glyphs 0 to 3, so that the glyph ids do not change.
fn subset_glyphs_0_to_3(records: &[(u16, u16)]) -> (Vec<u8>, Vec<String>) {
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, 3));
    subset_vorg(&font_with_vorg(records), &input)
}

#[test]
fn adr0022_fuzz_input_vorg_duplicates_subsets_without_error() {
    let (table, errors) = subset_vorg(FUZZ_VORG_DUPLICATES, &fuzz_input());
    assert_eq!(errors, Vec::<String>::new());
    // Of the two records for glyph 0, `hb_bsearch` over the seven
    // records finds the one at index 3 (vertOriginY 0).
    assert_eq!(table, [0, 1, 0, 0, 0, 4, 0, 1, 0, 0, 0, 0]);
}

#[test]
fn adr0022_vorg_repeated_glyph_keeps_the_record_harfbuzz_finds() {
    // `hb_bsearch` over three records looks at index 1 first.
    let (table, errors) = subset_glyphs_0_to_3(&[(1, 10), (1, 20), (2, 30)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(table, vorg(&[(1, 20), (2, 30)]));
    // Over five records it looks at index 2 first.
    let (table, errors) = subset_glyphs_0_to_3(&[(0, 5), (1, 10), (1, 20), (1, 25), (2, 30)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(table, vorg(&[(0, 5), (1, 20), (2, 30)]));
}

#[test]
fn adr0022_vorg_out_of_order_glyph_keeps_the_records_harfbuzz_finds() {
    // `hb_bsearch` finds glyph 2 at index 0 and misses glyph 1, which it
    // reads as `defaultVertOriginY`.
    let (table, errors) = subset_glyphs_0_to_3(&[(2, 30), (1, 10)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(table, vorg(&[(2, 30)]));
}

#[test]
fn adr0022_vorg_ascending_records_match_harfbuzz() {
    // `hb-subset --gids=0-3` writes the records of glyphs 1 and 2, and
    // drops the repeated glyph 5, which the subset does not keep.
    for (records, expected) in [
        (&[(1, 10), (2, 20), (5, 30)][..], vorg(&[(1, 10), (2, 20)])),
        (&[(1, 10), (5, 20), (5, 30)][..], vorg(&[(1, 10)])),
    ] {
        let (table, errors) = subset_glyphs_0_to_3(records);
        assert_eq!(errors, Vec::<String>::new());
        assert_eq!(table, expected);
    }
}

const COLR: Tag = Tag::new(b"COLR");

/// The 34-byte header of a COLR version 1 with only a BaseGlyphList,
/// right after the header.
fn colr_header() -> impl Iterator<Item = u8> {
    [1u16, 0, 0, 0, 0, 0, 0]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .chain(34u32.to_be_bytes())
        .chain([0; 16])
}

/// A font whose COLR version 1 has a BaseGlyphList record for each glyph
/// of `records`, each with its own PaintSolid (palette entry 0, the given
/// alpha), and whose CPAL has one entry.
fn font_with_colr(records: &[(u16, u16)]) -> Vec<u8> {
    let n = records.len() as u32;
    let list = n
        .to_be_bytes()
        .into_iter()
        .chain(records.iter().zip(0u32..).flat_map(|(&(g, _), i)| {
            g.to_be_bytes()
                .into_iter()
                .chain((4 + 6 * n + 5 * i).to_be_bytes())
        }));
    let paints = records
        .iter()
        .flat_map(|&(_, alpha)| [2, 0, 0].into_iter().chain(alpha.to_be_bytes()));
    let colr = colr_header().chain(list).chain(paints).collect();
    let cpal = [0u16, 1, 1, 1, 0, 14, 0]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .chain([0, 0, 0, 255])
        .collect();
    let mut t = sample_tables();
    t.push((b"COLR", colr));
    t.push((b"CPAL", cpal));
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

/// The output's COLR for glyphs 0 to 3 and the validator's `Error`s.
fn subset_colr(records: &[(u16, u16)]) -> (Vec<u8>, Vec<String>) {
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, 3));
    let out = subset(&Font::new(&font_with_colr(records), 0).unwrap(), &input).unwrap();
    let s = Sfnt::new(&out).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&s, &mut |d| {
        if d.severity == Severity::Error {
            errors.push(format!("{d:?}"));
        }
    });
    (s.table(COLR).unwrap().to_vec(), errors)
}

#[test]
fn adr0022_colr_repeated_base_glyph_keeps_the_record_harfbuzz_finds() {
    // `hb_bsearch` over three records looks at index 1 first.
    let (table, errors) = subset_colr(&[(1, 0x3000), (1, 0x4000), (2, 0x3FFF)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(table, subset_colr(&[(1, 0x4000), (2, 0x3FFF)]).0);
}

#[test]
fn adr0022_colr_out_of_order_base_glyph_keeps_the_records_harfbuzz_finds() {
    // `hb_bsearch` finds glyph 2 at index 0 and misses glyph 1.
    let (table, errors) = subset_colr(&[(2, 0x3FFF), (1, 0x4000)]);
    assert_eq!(errors, Vec::<String>::new());
    assert_eq!(table, subset_colr(&[(2, 0x3FFF)]).0);
}

#[test]
fn adr0022_colr_ascending_base_glyphs_match_harfbuzz() {
    // `hb-subset --gids=0-3` writes the records of glyphs 1 and 2 and
    // their paints (the last record's paint first), and drops glyph 5.
    let (table, errors) = subset_colr(&[(1, 0x4000), (2, 0x3FFF), (5, 0x3FFE)]);
    assert_eq!(errors, Vec::<String>::new());
    let expected: Vec<u8> = colr_header()
        .chain(2u32.to_be_bytes())
        .chain([0, 1, 0, 0, 0, 21, 0, 2, 0, 0, 0, 16])
        .chain([2, 0, 0, 0x3F, 0xFF, 2, 0, 0, 0x40, 0x00])
        .collect();
    assert_eq!(table, expected);
}
