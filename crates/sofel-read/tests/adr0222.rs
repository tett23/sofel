//! Root ADR 0222: a gvar or GVAR whose glyphCount is below the number of
//! glyphs gets its own `Warning` (`gvar_glyph_count_below_num_glyphs`);
//! a glyphCount above it and the CFF CharStrings count stay a
//! `glyph_count_mismatch`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

mod support;

use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, gvar, validate};
use support::build::{Cff1Spec, Cs, cff1, charstring, checksum};

/// `gvar-glyphcount0.bin` of the ADR without its first six bytes: glyphCount
/// 0, and maxp has 8 glyphs.
const GLYPH_COUNT_ZERO: &[u8] = include_bytes!("fuzz-inputs/adr0222-gvar-glyph-count-zero.bin");

/// The fixture with gvar's glyphCount rewritten to `count`, and the
/// table directory's gvar checksum fixed to match.
fn with_glyph_count(count: u16) -> Vec<u8> {
    let mut font = GLYPH_COUNT_ZERO.to_vec();
    let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let record = (0..tables)
        .map(|i| 12 + 16 * i)
        .find(|&r| &font[r..r + 4] == b"gvar")
        .unwrap();
    let at = u32::from_be_bytes(font[record + 8..record + 12].try_into().unwrap()) as usize;
    let len = u32::from_be_bytes(font[record + 12..record + 16].try_into().unwrap()) as usize;
    font[at + 12..at + 14].copy_from_slice(&count.to_be_bytes());
    let sum = checksum(&font[at..at + len]);
    font[record + 4..record + 8].copy_from_slice(&sum.to_be_bytes());
    font
}

fn font_diagnostics(font: &[u8]) -> Vec<Diagnostic> {
    let sfnt = Sfnt::new(font).unwrap();
    let mut out = Vec::new();
    validate::sfnt(&sfnt, &mut |d| out.push(d));
    out
}

/// The diagnostics of a gvar (or GVAR) table on its own, with one axis
/// and `glyphs` from maxp.
fn table_diagnostics(data: &[u8], tag: Tag, glyphs: Option<u32>) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    gvar::validate(data, tag, Some(1), glyphs, &mut |d| out.push(d));
    out
}

/// A gvar (or GVAR) of one axis and one shared tuple, with glyphCount
/// `glyphs` and `glyphs + 1` short (or long) offsets, all 0, as `header`
/// of `tests/gvar.rs`.
fn header(tag: Tag, glyphs: u32, long: bool) -> Vec<u8> {
    let large = tag == gvar::GVAR_TAG;
    let mut data = vec![0, 1, 0, 0, 0, 1, 0, 1];
    let entries = glyphs as usize + 1;
    let offsets_at = if large { 21 } else { 20 };
    let tuples_at = offsets_at + entries * if long { 4 } else { 2 };
    data.extend_from_slice(&(tuples_at as u32).to_be_bytes());
    if large {
        data.extend_from_slice(&[(glyphs >> 16) as u8, (glyphs >> 8) as u8, glyphs as u8]);
    } else {
        data.extend_from_slice(&(glyphs as u16).to_be_bytes());
    }
    data.extend_from_slice(&(if long { 1u16 } else { 0 }).to_be_bytes());
    data.extend_from_slice(&(tuples_at as u32 + 2).to_be_bytes());
    data.resize(tuples_at, 0);
    data.extend_from_slice(&0x4000i16.to_be_bytes());
    data
}

/// The new diagnostics.
fn below(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| matches!(d.kind, Kind::GvarGlyphCountBelowNumGlyphs { .. }))
        .collect()
}

fn mismatches(diagnostics: &[Diagnostic]) -> Vec<&Diagnostic> {
    diagnostics
        .iter()
        .filter(|d| matches!(d.kind, Kind::GlyphCountMismatch { .. }))
        .collect()
}

/// The Error diagnostics as table, offset and kind id.
type Errors = Vec<(Tag, u32, &'static str)>;

fn errors(diagnostics: &[Diagnostic]) -> Errors {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.table, d.offset, d.kind.id()))
        .collect()
}

fn assert_one_below(diagnostics: &[Diagnostic], tag: Tag, found: u32, expected: u32) {
    let new = below(diagnostics);
    assert_eq!(new.len(), 1, "{diagnostics:?}");
    assert_eq!(new[0].table, tag);
    assert_eq!(new[0].offset, 12);
    assert_eq!(new[0].severity, Severity::Warning);
    assert_eq!(
        new[0].kind,
        Kind::GvarGlyphCountBelowNumGlyphs { found, expected }
    );
    assert_eq!(new[0].kind.id(), "gvar_glyph_count_below_num_glyphs");
}

#[test]
fn adr0222_i1_glyph_count_zero_is_a_warning() {
    assert_eq!(GLYPH_COUNT_ZERO.len(), 1480);
    let d = font_diagnostics(GLYPH_COUNT_ZERO);
    assert_one_below(&d, gvar::TAG, 0, 8);
    assert_eq!(
        Kind::GvarGlyphCountBelowNumGlyphs {
            found: 0,
            expected: 8
        }
        .to_string(),
        "gvar has variation data for 0 glyphs, but maxp has 8; glyphs from 0 are not varied"
    );
}

#[test]
fn adr0222_i1_glyph_count_one_is_a_warning() {
    let d = font_diagnostics(&with_glyph_count(1));
    assert_one_below(&d, gvar::TAG, 1, 8);
}

#[test]
fn adr0222_i1_one_below_num_glyphs_is_a_warning() {
    let d = table_diagnostics(&header(gvar::TAG, 7, false), gvar::TAG, Some(8));
    assert_one_below(&d, gvar::TAG, 7, 8);
    let d = table_diagnostics(&header(gvar::TAG, 7, true), gvar::TAG, Some(8));
    assert_one_below(&d, gvar::TAG, 7, 8);
}

#[test]
fn adr0222_i1_gvar24_below_maxp_is_a_warning() {
    let d = table_diagnostics(
        &header(gvar::GVAR_TAG, 0x10000, true),
        gvar::GVAR_TAG,
        Some(0x10001),
    );
    assert_one_below(&d, gvar::GVAR_TAG, 0x10000, 0x10001);
}

#[test]
fn adr0222_i2_no_mismatch_warning_below_maxp() {
    let rows = [
        font_diagnostics(GLYPH_COUNT_ZERO),
        font_diagnostics(&with_glyph_count(1)),
        table_diagnostics(&header(gvar::TAG, 7, false), gvar::TAG, Some(8)),
        table_diagnostics(
            &header(gvar::GVAR_TAG, 0x10000, true),
            gvar::GVAR_TAG,
            Some(0x10001),
        ),
    ];
    for d in &rows {
        assert_eq!(mismatches(d), Vec::<&Diagnostic>::new(), "{d:?}");
    }
}

#[test]
fn adr0222_i3_glyph_count_above_maxp_stays_a_mismatch() {
    // One more than maxp, and the G + 1 offsets fit.
    let d = table_diagnostics(&header(gvar::TAG, 9, false), gvar::TAG, Some(8));
    assert!(below(&d).is_empty(), "{d:?}");
    let m = mismatches(&d);
    assert_eq!(m.len(), 1, "{d:?}");
    assert_eq!(m[0].offset, 12);
    assert_eq!(m[0].severity, Severity::Warning);
    assert_eq!(
        m[0].kind,
        Kind::GlyphCountMismatch {
            found: 9,
            expected: 8
        }
    );
    assert_eq!(d.len(), 1, "{d:?}");
    // GVAR of 0x10000 glyphs and 3 in MAXP
    // (`i03_gvar_gvar24_and_validation`).
    let d = table_diagnostics(
        &header(gvar::GVAR_TAG, 0x10000, true),
        gvar::GVAR_TAG,
        Some(3),
    );
    assert!(below(&d).is_empty(), "{d:?}");
    let m = mismatches(&d);
    assert_eq!(m.len(), 1, "{d:?}");
    assert_eq!(m[0].severity, Severity::Warning);
    assert_eq!(
        m[0].kind,
        Kind::GlyphCountMismatch {
            found: 0x10000,
            expected: 3
        }
    );
}

#[test]
fn adr0222_i4_equal_counts_report_nothing() {
    let d = font_diagnostics(&with_glyph_count(8));
    assert!(below(&d).is_empty(), "{d:?}");
    assert!(mismatches(&d).is_empty(), "{d:?}");
    assert!(d.iter().all(|d| d.table != gvar::TAG), "{d:?}");
    // No glyphs at all.
    let d = table_diagnostics(&header(gvar::TAG, 0, false), gvar::TAG, Some(0));
    assert_eq!(d, Vec::new());
    // Neither maxp nor MAXP (outside the invariants): nothing, as before.
    let d = table_diagnostics(&header(gvar::TAG, 0, false), gvar::TAG, None);
    assert_eq!(d, Vec::new());
}

#[test]
fn adr0222_i5_cff_charstring_count_stays_a_mismatch() {
    let spec = Cff1Spec::new(vec![
        charstring(&[Cs::Op(14)]),
        charstring(&[Cs::Op(14)]),
        charstring(&[Cs::Op(14)]),
    ]);
    let mut d = Vec::new();
    sofel_read::cff::validate(&cff1(&spec), Some(4), &mut |x| d.push(x));
    assert!(below(&d).is_empty(), "{d:?}");
    let m = mismatches(&d);
    assert_eq!(m.len(), 1, "{d:?}");
    assert_eq!(m[0].severity, Severity::Warning);
    assert_eq!(
        m[0].kind,
        Kind::GlyphCountMismatch {
            found: 3,
            expected: 4
        }
    );
}

#[test]
fn adr0222_i6_no_new_error() {
    let gvar = gvar::TAG;
    let wide = gvar::GVAR_TAG;
    // G = N + 1 where only N + 1 offsets fit.
    let mut short = header(gvar, 9, false);
    short.truncate(20 + 9 * 2);
    // The Error diagnostics of each row of the ADR's boundary table, as
    // recorded before the ADR was implemented.
    let truncated = vec![(gvar, 0, "truncated")];
    let rows: Vec<(Vec<Diagnostic>, Errors)> = vec![
        (font_diagnostics(GLYPH_COUNT_ZERO), Vec::new()),
        (font_diagnostics(&with_glyph_count(1)), Vec::new()),
        (font_diagnostics(&with_glyph_count(8)), Vec::new()),
        (
            table_diagnostics(&header(gvar, 7, false), gvar, Some(8)),
            Vec::new(),
        ),
        (
            table_diagnostics(&header(gvar, 9, false), gvar, Some(8)),
            Vec::new(),
        ),
        (table_diagnostics(&short, gvar, Some(8)), truncated),
        (
            table_diagnostics(&header(gvar, 0, false), gvar, Some(0)),
            Vec::new(),
        ),
        (
            table_diagnostics(&header(wide, 0x10000, true), wide, Some(0x10001)),
            Vec::new(),
        ),
        (
            table_diagnostics(&header(wide, 0x10000, true), wide, Some(3)),
            Vec::new(),
        ),
        (
            table_diagnostics(&header(gvar, 0, false), gvar, None),
            Vec::new(),
        ),
    ];
    for (i, (d, expected)) in rows.iter().enumerate() {
        assert_eq!(&errors(d), expected, "row {i}: {d:?}");
    }
}
