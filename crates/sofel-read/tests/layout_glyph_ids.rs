//! Glyph id range checks of the GDEF, GSUB and GPOS validators (ADR
//! 0191): glyph ids of Coverage and ClassDef tables and of GSUB
//! substitutes not below the glyph count of `MAXP` or `maxp` are
//! `layout_glyph_id_out_of_range` Errors.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

mod support;
use support::build::*;

use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, validate};

/// The glyph count of the fonts of these tests.
const N: u16 = 10;

/// The diagnostics of `validate::sfnt` on a font of `tables`.
fn validate_font(mut tables: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<Diagnostic> {
    tables.sort_by_key(|t| *t.0);
    let file = sfnt(&tables);
    let font = Sfnt::new(&file).unwrap();
    let mut out = Vec::new();
    validate::sfnt(&font, &mut |d| out.push(d));
    out
}

/// The `layout_glyph_id_out_of_range` diagnostics of a font of `N`
/// glyphs and `table` as `tag`.
fn out_of_range(tag: &'static [u8; 4], table: Vec<u8>) -> Vec<Diagnostic> {
    only_range(validate_font(vec![(b"maxp", maxp05(N)), (tag, table)]))
}

fn only_range(diags: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diags
        .into_iter()
        .filter(|d| matches!(d.kind, Kind::LayoutGlyphIdOutOfRange { .. }))
        .collect()
}

/// Asserts one Error for `glyph` in `tag` at `offset` (when given).
#[track_caller]
fn one_error(
    diags: &[Diagnostic],
    tag: &[u8; 4],
    glyph: u32,
    num_glyphs: u32,
    offset: Option<u32>,
) {
    assert_eq!(diags.len(), 1, "{diags:#?}");
    let d = diags[0];
    assert_eq!(d.table, Tag::new(tag));
    assert_eq!(d.kind, Kind::LayoutGlyphIdOutOfRange { glyph, num_glyphs });
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.kind.id(), "layout_glyph_id_out_of_range");
    if let Some(o) = offset {
        assert_eq!(d.offset, o, "{diags:#?}");
    }
}

/// The position of the first subtable of the first lookup of a table
/// built by `simple_layout`.
fn first_subtable(d: &[u8]) -> usize {
    let list = u16::from_be_bytes([d[8], d[9]]) as usize;
    let l = list + u16::from_be_bytes([d[list + 2], d[list + 3]]) as usize;
    l + u16::from_be_bytes([d[l + 6], d[l + 7]]) as usize
}

fn gsub_with(ty: u16, subtable: Vec<u8>) -> Vec<u8> {
    simple_layout(vec![lookup(ty, 0, vec![subtable], None)])
}

/// GSUB Single format 1 with `delta`.
fn single1(coverage: Vec<u8>, delta: i16) -> Vec<u8> {
    link(
        Buf::new().u16(1).u16(0).i16(delta).done(),
        vec![(2, 2, coverage)],
    )
}

fn single2(coverage: Vec<u8>, substitutes: &[u16]) -> Vec<u8> {
    let mut b = Buf::new().u16(2).u16(0).u16(substitutes.len() as u16);
    for s in substitutes {
        b = b.u16(*s);
    }
    link(b.done(), vec![(2, 2, coverage)])
}

/// Multiple (type 2) or Alternate (type 3) format 1 with one glyph
/// array per covered glyph.
fn sequences(coverage: Vec<u8>, arrays: &[&[u16]]) -> Vec<u8> {
    let n = arrays.len();
    let head = zeros(Buf::new().u16(1).u16(0).u16(n as u16), 2 * n).done();
    let mut kids = vec![(2, 2, coverage)];
    kids.extend(arrays.iter().enumerate().map(|(i, a)| {
        let mut b = Buf::new().u16(a.len() as u16);
        for g in *a {
            b = b.u16(*g);
        }
        (6 + 2 * i, 2, b.done())
    }));
    link(head, kids)
}

/// Ligature format 1: one LigatureSet with one Ligature of
/// `ligature_glyph` from the covered glyph and `components`.
fn ligature(coverage: Vec<u8>, ligature_glyph: u16, components: &[u16]) -> Vec<u8> {
    let mut lig = Buf::new()
        .u16(ligature_glyph)
        .u16(components.len() as u16 + 1);
    for c in components {
        lig = lig.u16(*c);
    }
    let set = link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, lig.done())]);
    link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).done(),
        vec![(2, 2, coverage), (6, 2, set)],
    )
}

/// ReverseChainSingle format 1 with no backtrack or lookahead.
fn reverse_chain(coverage: Vec<u8>, substitutes: &[u16]) -> Vec<u8> {
    let mut b = Buf::new()
        .u16(1)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(substitutes.len() as u16);
    for s in substitutes {
        b = b.u16(*s);
    }
    link(b.done(), vec![(2, 2, coverage)])
}

/// GDEF 1.0 with `class_def` as glyphClassDef.
fn gdef_with_class_def(class_def: Vec<u8>) -> Vec<u8> {
    link(
        Buf::new()
            .u32(0x0001_0000)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .done(),
        vec![(4, 2, class_def)],
    )
}

/// GPOS with one Single format 1 lookup (no value) on `coverage`.
fn gpos_with_coverage(coverage: Vec<u8>) -> Vec<u8> {
    simple_layout(vec![lookup(
        1,
        0,
        vec![link(
            Buf::new().u16(1).u16(0).u16(0).done(),
            vec![(2, 2, coverage)],
        )],
        None,
    )])
}

// ---- Coverage ----

#[test]
fn adr0191_i2_coverage1_last_glyph_is_clean() {
    let d = gsub_with(1, single2(coverage1(&[1, N - 1]), &[2, 3]));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
}

#[test]
fn adr0191_i1_coverage1_glyph_at_count_is_error() {
    let d = gsub_with(1, single2(coverage1(&[1, N]), &[2, 3]));
    let s = first_subtable(&d);
    let cov = s + u16::from_be_bytes([d[s + 2], d[s + 3]]) as usize;
    let diags = out_of_range(b"GSUB", d);
    one_error(&diags, b"GSUB", N.into(), N.into(), Some((cov + 6) as u32));
}

#[test]
fn adr0191_i1_coverage2_end_at_count_is_error() {
    let d = gsub_with(1, single2(coverage2(&[(N - 2, N, 0)]), &[1, 2, 3]));
    let s = first_subtable(&d);
    let cov = s + u16::from_be_bytes([d[s + 2], d[s + 3]]) as usize;
    let diags = out_of_range(b"GSUB", d);
    one_error(&diags, b"GSUB", N.into(), N.into(), Some((cov + 6) as u32));
}

#[test]
fn adr0191_i2_coverage2_end_below_count_is_clean() {
    let d = gsub_with(1, single2(coverage2(&[(N - 3, N - 1, 0)]), &[1, 2, 3]));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
}

#[test]
fn adr0191_i1_gpos_coverage_is_checked() {
    let diags = out_of_range(b"GPOS", gpos_with_coverage(coverage1(&[N])));
    one_error(&diags, b"GPOS", N.into(), N.into(), None);
    assert_eq!(
        out_of_range(b"GPOS", gpos_with_coverage(coverage1(&[N - 1]))),
        vec![]
    );
}

// ---- ClassDef ----

#[test]
fn adr0191_i2_class_def1_last_glyph_below_count_is_clean() {
    // Glyphs N - 3 ..= N - 1.
    let d = gdef_with_class_def(class_def1(N - 3, &[1, 1, 1]));
    assert_eq!(out_of_range(b"GDEF", d), vec![]);
}

#[test]
fn adr0191_i1_class_def1_last_glyph_at_count_is_error() {
    // Glyphs N - 2 ..= N.
    let d = gdef_with_class_def(class_def1(N - 2, &[1, 1, 1]));
    let at: u32 = 12;
    let diags = out_of_range(b"GDEF", d);
    one_error(&diags, b"GDEF", N.into(), N.into(), Some(at + 4));
}

#[test]
fn adr0191_i3_empty_class_def1_is_clean() {
    for start in [0, N, u16::MAX] {
        let d = gdef_with_class_def(class_def1(start, &[]));
        assert_eq!(out_of_range(b"GDEF", d), vec![], "start {start}");
    }
}

#[test]
fn adr0191_i1_class_def2_end_at_count_is_error() {
    let d = gdef_with_class_def(class_def2(&[(1, 2, 1), (N - 1, N, 2)]));
    let at: u32 = 12;
    let diags = out_of_range(b"GDEF", d);
    one_error(&diags, b"GDEF", N.into(), N.into(), Some(at + 4 + 6 + 2));
    let d = gdef_with_class_def(class_def2(&[(1, 2, 1), (N - 1, N - 1, 2)]));
    assert_eq!(out_of_range(b"GDEF", d), vec![]);
}

// ---- GSUB substitutes ----

#[test]
fn adr0191_i1_single1_delta_reaching_count_is_error() {
    // 7 + 3 = N.
    let d = gsub_with(1, single1(coverage1(&[1, 7]), 3));
    let s = first_subtable(&d);
    let diags = out_of_range(b"GSUB", d);
    one_error(&diags, b"GSUB", N.into(), N.into(), Some((s + 4) as u32));
    let d = gsub_with(1, single1(coverage2(&[(1, 7, 0)]), 3));
    one_error(&out_of_range(b"GSUB", d), b"GSUB", N.into(), N.into(), None);
}

#[test]
fn adr0191_i2_single1_wrapping_delta_below_count_is_clean() {
    // (5 + 65534) mod 65536 = 3, (8 + 65534) mod 65536 = 6.
    let d = gsub_with(1, single1(coverage1(&[5, 8]), -2));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
    let d = gsub_with(1, single1(coverage2(&[(5, 8, 0)]), -2));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
}

#[test]
fn adr0191_i1_single1_wrap_inside_a_range_is_error() {
    // 1 - 2 wraps to 65535 within the range 1 ..= 3.
    let d = gsub_with(1, single1(coverage2(&[(1, 3, 0)]), -2));
    one_error(&out_of_range(b"GSUB", d), b"GSUB", 65535, N.into(), None);
}

#[test]
fn adr0191_i1_single2_substitute_at_count_is_error() {
    let d = gsub_with(1, single2(coverage1(&[1, 2]), &[3, N]));
    let s = first_subtable(&d);
    let diags = out_of_range(b"GSUB", d);
    one_error(&diags, b"GSUB", N.into(), N.into(), Some((s + 8) as u32));
}

#[test]
fn adr0191_i1_multiple_substitute_at_count_is_error() {
    let d = gsub_with(2, sequences(coverage1(&[1, 2]), &[&[3, 4], &[5, N]]));
    one_error(&out_of_range(b"GSUB", d), b"GSUB", N.into(), N.into(), None);
    let d = gsub_with(2, sequences(coverage1(&[1, 2]), &[&[3, 4], &[5, N - 1]]));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
}

#[test]
fn adr0191_i1_alternate_substitute_at_count_is_error() {
    let d = gsub_with(3, sequences(coverage1(&[1]), &[&[N, 4]]));
    one_error(&out_of_range(b"GSUB", d), b"GSUB", N.into(), N.into(), None);
    let d = gsub_with(3, sequences(coverage1(&[1]), &[&[N - 1, 4]]));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
}

#[test]
fn adr0191_i1_ligature_glyph_at_count_is_error() {
    let d = gsub_with(4, ligature(coverage1(&[1]), N, &[2]));
    one_error(&out_of_range(b"GSUB", d), b"GSUB", N.into(), N.into(), None);
    let d = gsub_with(4, ligature(coverage1(&[1]), N - 1, &[2]));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
}

#[test]
fn adr0191_i1_reverse_chain_substitute_at_count_is_error() {
    let d = gsub_with(8, reverse_chain(coverage1(&[1, 2]), &[3, N]));
    let s = first_subtable(&d);
    let diags = out_of_range(b"GSUB", d);
    one_error(&diags, b"GSUB", N.into(), N.into(), Some((s + 12) as u32));
    let d = gsub_with(8, reverse_chain(coverage1(&[1, 2]), &[3, N - 1]));
    assert_eq!(out_of_range(b"GSUB", d), vec![]);
}

// ---- The glyph count ----

/// GSUB Single format 4 (24-bit substitutes) on `coverage`.
fn single4(coverage: Vec<u8>, substitutes: &[u32]) -> Vec<u8> {
    let mut b = Buf::new().u16(4).u32(0).u24(substitutes.len() as u32);
    for s in substitutes {
        b = b.u24(*s);
    }
    link(b.done(), vec![(2, 4, coverage)])
}

/// The `layout_glyph_id_out_of_range` diagnostics of a font with a
/// `MAXP` of `num_glyphs` glyphs and `gsub`.
fn wide_font(num_glyphs: u32, gsub: Vec<u8>) -> Vec<Diagnostic> {
    only_range(validate_font(vec![
        (b"MAXP", maxp_wide05(num_glyphs)),
        (b"GSUB", gsub),
    ]))
}

#[test]
fn adr0198_i1_i2_wide_maxp_coverage3_glyph_65535_is_clean() {
    let d = gsub_with(1, single4(coverage3(&[65535]), &[1]));
    assert_eq!(wide_font(65536, d), vec![]);
}

#[test]
fn adr0198_i1_i2_wide_maxp_coverage1_glyph_65535_is_clean() {
    let d = gsub_with(1, single2(coverage1(&[65534, 65535]), &[1, 2]));
    assert_eq!(wide_font(65536, d), vec![]);
}

#[test]
fn adr0198_i1_wide_maxp_coverage3_glyph_at_count_is_error() {
    let d = gsub_with(1, single4(coverage3(&[65536]), &[1]));
    one_error(&wide_font(65536, d), b"GSUB", 65536, 65536, None);
}

#[test]
fn adr0198_i1_i2_wide_maxp_coverage4_end_below_count_is_clean() {
    let subs: Vec<u32> = (1..=10).collect();
    let d = gsub_with(1, single4(coverage4(&[(69990, 69999, 0)]), &subs));
    assert_eq!(wide_font(70000, d), vec![]);
    let d = gsub_with(1, single4(coverage4(&[(69991, 70000, 0)]), &subs));
    one_error(&wide_font(70000, d), b"GSUB", 70000, 70000, None);
}

#[test]
fn adr0198_i1_i2_wide_maxp_single1_wrap_inside_a_range_is_clean() {
    // 1 - 2 wraps to 65535 within the range 1 ..= 3; 65535 < 70000.
    let d = gsub_with(1, single1(coverage2(&[(1, 3, 0)]), -2));
    assert_eq!(wide_font(70000, d), vec![]);
}

#[test]
fn adr0198_i1_narrow_maxp_coverage_glyph_at_count_is_error() {
    let diags = only_range(validate_font(vec![
        (b"maxp", maxp05(100)),
        (b"GSUB", gsub_with(1, single2(coverage1(&[100]), &[1]))),
    ]));
    one_error(&diags, b"GSUB", 100, 100, None);
}

#[test]
fn adr0191_i1_wide_maxp_takes_precedence() {
    let diags = only_range(validate_font(vec![
        (b"MAXP", maxp_wide05(5)),
        (b"maxp", maxp05(N)),
        (b"GSUB", gsub_with(1, single2(coverage1(&[5]), &[1]))),
    ]));
    one_error(&diags, b"GSUB", 5, 5, None);
}

#[test]
fn adr0191_i6_no_maxp_reports_nothing() {
    let diags = only_range(validate_font(vec![
        (b"GSUB", gsub_with(1, single2(coverage1(&[1000]), &[2000]))),
        (b"GDEF", gdef_with_class_def(class_def2(&[(1, 3000, 1)]))),
    ]));
    assert_eq!(diags, vec![]);
}

#[test]
fn adr0191_i1_damage_walk_reports_the_same() {
    let mut tables = vec![
        (b"maxp", maxp05(N)),
        (b"GSUB", gsub_with(1, single2(coverage1(&[1]), &[N]))),
    ];
    tables.sort_by_key(|t| *t.0);
    let file = sfnt(&tables);
    let font = Sfnt::new(&file).unwrap();
    let mut out = Vec::new();
    validate::sfnt_with_layout_damage(&font, &mut |d| out.push(d), &mut |_| {});
    one_error(&only_range(out), b"GSUB", N.into(), N.into(), None);
}
