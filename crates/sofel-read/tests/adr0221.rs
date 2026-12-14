//! Root ADR 0221: variation indices that point to rows the COLR or GDEF
//! ItemVariationStore does not have, and broken VARC stores, INDEXes
//! and Coverage, reported as `Warning` where drawing and shaping read
//! on, and as `Error` where drawing cannot read a VARC component's
//! deltas. The tables are built with `tests/support/build.rs`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

mod support;
use support::build::*;

use sofel_read::colr::Colr;
use sofel_read::layout::damage::DamageEvent;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, colr, gdef, gpos, validate, varc};

const COLR: Tag = Tag::new(b"COLR");
const GDEF: Tag = Tag::new(b"GDEF");
const GPOS: Tag = Tag::new(b"GPOS");
const GSUB: Tag = Tag::new(b"GSUB");
const VARC: Tag = Tag::new(b"VARC");

/// Whether `kind` is one of the kinds this ADR adds.
fn is_new(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::MissingVariationRow { .. }
            | Kind::SparseRegionIndexOutOfRange { .. }
            | Kind::VarcIndexFirstOffsetNotOne { .. }
            | Kind::VarcIndexOffsetsNotSorted { .. }
            | Kind::VarcCoverageExceedsRecords { .. }
            | Kind::VarcStoreOutOfBounds { .. }
            | Kind::VarcDataSetUnknownFormat { .. }
            | Kind::VarcDeltaUnreadable { .. }
    )
}

fn new_only(diags: &[Diagnostic]) -> Vec<Diagnostic> {
    diags.iter().copied().filter(|d| is_new(&d.kind)).collect()
}

fn find(hay: &[u8], needle: &[u8]) -> usize {
    let at = hay
        .windows(needle.len())
        .position(|w| w == needle)
        .unwrap_or_else(|| panic!("{needle:?} not found"));
    assert!(
        hay[at + 1..].windows(needle.len()).all(|w| w != needle),
        "{needle:?} is not unique"
    );
    at
}

fn put_u32(data: &mut [u8], at: usize, v: u32) {
    data[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn diag(table: Tag, offset: usize, kind: Kind) -> Diagnostic {
    Diagnostic {
        table,
        offset: offset as u32,
        severity: kind.severity(),
        kind,
    }
}

// ------------------------------------------------------------------ stores

/// An ItemVariationStore with no regions and one ItemVariationData of
/// `itemCount` `n` (and no region columns) per entry of `items`.
fn ivs(items: &[u16]) -> Vec<u8> {
    let header = 8 + 4 * items.len();
    let mut b = Buf::new().u16(1).u32(header as u32).u16(items.len() as u16);
    for i in 0..items.len() {
        b = b.u32((header + 4 + 6 * i) as u32);
    }
    b = b.u16(0).u16(0);
    for &n in items {
        b = b.u16(n).u16(0).u16(0);
    }
    b.done()
}

/// A DeltaSetIndexMap of format 0 with 32-bit entries and 16 inner bits.
fn dsim(entries: &[u32]) -> Vec<u8> {
    let mut b = Buf::new().u8(0).u8(0x3F).u16(entries.len() as u16);
    for &e in entries {
        b = b.u32(e);
    }
    b.done()
}

// -------------------------------------------------------------------- COLR

fn var_solid(base: u32) -> Vec<u8> {
    Buf::new().u8(3).u16(0).i16(0x4000).u32(base).done()
}

/// A PaintVarLinearGradient whose VarColorLine has one stop with
/// `stop_base`; the paint's own `varIndexBase` is 0xFFFFFFFF.
fn var_linear(stop_base: u32) -> Vec<u8> {
    let mut b = Buf::new().u8(5).u24(20);
    for _ in 0..6 {
        b = b.i16(0);
    }
    b = b.u32(u32::MAX);
    b.u8(0)
        .u16(1)
        .i16(0)
        .u16(0)
        .i16(0x4000)
        .u32(stop_base)
        .done()
}

fn var_translate(base: u32) -> Vec<u8> {
    Buf::new().u8(15).u24(0).i16(1).i16(2).u32(base).done()
}

fn clip_box2(base: u32) -> Vec<u8> {
    Buf::new()
        .u8(2)
        .i16(0)
        .i16(0)
        .i16(10)
        .i16(10)
        .u32(base)
        .done()
}

/// COLR version 1 with `paint` for glyph 1, the clip boxes, and the
/// optional DeltaSetIndexMap and ItemVariationStore at the end.
fn colr_with(
    paint: Vec<u8>,
    clips: &[(u16, u16, Vec<u8>)],
    map: Option<Vec<u8>>,
    store: Option<Vec<u8>>,
) -> Vec<u8> {
    let mut t = colr_v1(&[], &[], &[paint], &[(1, 0)], &[], clips);
    if let Some(m) = map {
        let at = t.len() as u32;
        put_u32(&mut t, 26, at);
        t.extend_from_slice(&m);
    }
    if let Some(s) = store {
        let at = t.len() as u32;
        put_u32(&mut t, 30, at);
        t.extend_from_slice(&s);
    }
    t
}

fn colr_diags(t: &[u8]) -> Vec<Diagnostic> {
    let mut v = Vec::new();
    colr::validate(t, None, None, &mut |d| v.push(d));
    v
}

fn paint_at(t: &[u8]) -> usize {
    Colr::new(t).unwrap().base_glyph_paint_record(0).unwrap().1
}

#[test]
fn adr0221_i1_i9_colr_no_variation_index_is_not_checked() {
    let t = colr_with(var_solid(u32::MAX), &[], None, Some(ivs(&[180])));
    assert_eq!(colr_diags(&t), vec![]);
}

#[test]
fn adr0221_i1_i9_colr_last_row_fits() {
    let fits = colr_with(var_solid(179), &[], None, Some(ivs(&[180])));
    let none = colr_with(var_solid(u32::MAX), &[], None, Some(ivs(&[180])));
    assert_eq!(colr_diags(&fits), colr_diags(&none));
    assert_eq!(new_only(&colr_diags(&fits)), vec![]);
}

#[test]
fn adr0221_i1_colr_color_stop_one_row_past_the_end() {
    let t = colr_with(var_linear(179), &[], None, Some(ivs(&[180])));
    let stop = paint_at(&t) + 20 + 3 + 6;
    assert_eq!(
        new_only(&colr_diags(&t)),
        vec![diag(
            COLR,
            stop,
            Kind::MissingVariationRow {
                outer: 0,
                inner: 180
            }
        )]
    );
    assert_eq!(
        Kind::MissingVariationRow {
            outer: 0,
            inner: 180
        }
        .severity(),
        Severity::Warning
    );
}

#[test]
fn adr0221_i1_colr_index_below_no_variation_checks_one_row() {
    let t = colr_with(var_translate(0xFFFF_FFFE), &[], None, Some(ivs(&[180])));
    let field = paint_at(&t) + 8;
    assert_eq!(
        new_only(&colr_diags(&t)),
        vec![diag(
            COLR,
            field,
            Kind::MissingVariationRow {
                outer: 0xFFFF,
                inner: 0xFFFE
            }
        )]
    );
}

#[test]
fn adr0221_i1_i9_colr_map_to_present_row_or_no_variation() {
    let none = colr_with(var_solid(u32::MAX), &[], None, Some(ivs(&[2])));
    for target in [1, u32::MAX] {
        let mut entries = vec![0; 6];
        entries[5] = target;
        let t = colr_with(var_solid(5), &[], Some(dsim(&entries)), Some(ivs(&[2])));
        let with_map = colr_with(
            var_solid(u32::MAX),
            &[],
            Some(dsim(&entries)),
            Some(ivs(&[2])),
        );
        assert_eq!(colr_diags(&t), colr_diags(&with_map), "{target:#x}");
        assert_eq!(new_only(&colr_diags(&t)), vec![], "{target:#x}");
        assert_eq!(new_only(&colr_diags(&none)), vec![]);
    }
}

#[test]
fn adr0221_i1_colr_empty_map_or_last_entry_to_missing_row() {
    let empty = colr_with(var_solid(5), &[], Some(dsim(&[])), Some(ivs(&[2])));
    let field = paint_at(&empty) + 5;
    assert_eq!(
        new_only(&colr_diags(&empty)),
        vec![diag(
            COLR,
            field,
            Kind::MissingVariationRow { outer: 0, inner: 5 }
        )]
    );
    let short = colr_with(var_solid(5), &[], Some(dsim(&[0, 7])), Some(ivs(&[2])));
    let field = paint_at(&short) + 5;
    assert_eq!(
        new_only(&colr_diags(&short)),
        vec![diag(
            COLR,
            field,
            Kind::MissingVariationRow { outer: 0, inner: 7 }
        )]
    );
}

#[test]
fn adr0221_i1_colr_unused_clip_box() {
    let t = colr_with(
        var_solid(u32::MAX),
        &[(5, 5, clip_box2(9))],
        None,
        Some(ivs(&[2])),
    );
    let field = Colr::new(&t).unwrap().clip_record(0).unwrap().2 + 9;
    // ClipBox format 2 has four indices: 9 to 12.
    let expected: Vec<_> = (9..13)
        .map(|inner| diag(COLR, field, Kind::MissingVariationRow { outer: 0, inner }))
        .collect();
    assert_eq!(new_only(&colr_diags(&t)), expected);
}

#[test]
fn adr0221_i9_colr_without_store() {
    let t = colr_with(var_solid(5), &[(5, 5, clip_box2(9))], None, None);
    let none = colr_with(
        var_solid(u32::MAX),
        &[(5, 5, clip_box2(u32::MAX))],
        None,
        None,
    );
    assert_eq!(colr_diags(&t), colr_diags(&none));
    assert_eq!(new_only(&colr_diags(&t)), vec![]);
}

// --------------------------------------------------------- GDEF and GPOS

fn variation_index(outer: u16, inner: u16) -> Vec<u8> {
    device(outer, inner, 0x8000, &[])
}

/// GDEF of `version` with one ligature caret of format 3 pointing to
/// `device`, and an ItemVariationStore of `items` from version 1.3.
fn gdef_caret(version: u32, device: Vec<u8>, items: &[u16]) -> Vec<u8> {
    let caret = link(
        Buf::new().u16(3).i16(100).u16(0).done(),
        vec![(4, 2, device)],
    );
    let lig_glyph = link(Buf::new().u16(1).u16(0).done(), vec![(2, 2, caret)]);
    let list = link(
        Buf::new().u16(0).u16(1).u16(0).done(),
        vec![(0, 2, coverage1(&[1])), (4, 2, lig_glyph)],
    );
    let mut b = Buf::new().u32(version).u16(0).u16(0).u16(0).u16(0);
    if version >= 0x0001_0002 {
        b = b.u16(0);
    }
    let mut kids = vec![(8, 2, list)];
    if version >= 0x0001_0003 {
        b = b.u32(0);
        kids.push((14, 4, ivs(items)));
    }
    link(b.done(), kids)
}

fn gdef_store_only(items: &[u16]) -> Vec<u8> {
    link(
        Buf::new()
            .u32(0x0001_0003)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u16(0)
            .u32(0)
            .done(),
        vec![(14, 4, ivs(items))],
    )
}

fn gdef_diags(t: &[u8]) -> Vec<Diagnostic> {
    let mut v = Vec::new();
    gdef::validate(t, &mut |d| v.push(d));
    v
}

fn sfnt_diags(font: &[u8]) -> Vec<Diagnostic> {
    let sfnt = Sfnt::new(font).unwrap();
    let mut v = Vec::new();
    validate::sfnt(&sfnt, &mut |d| v.push(d));
    v
}

#[test]
fn adr0221_i2_i9_gdef_caret_last_row_fits() {
    let t = gdef_caret(0x0001_0003, variation_index(0, 3), &[4]);
    let reference = gdef_caret(0x0001_0003, device(10, 10, 1, &[0]), &[4]);
    assert_eq!(new_only(&gdef_diags(&t)), vec![]);
    assert_eq!(gdef_diags(&t), gdef_diags(&reference));
}

#[test]
fn adr0221_i2_gdef_caret_missing_rows() {
    for (outer, inner) in [(0, 4), (1, 0), (0xFFFF, 0xFFFF)] {
        let device = variation_index(outer, inner);
        let t = gdef_caret(0x0001_0003, device.clone(), &[4]);
        let at = find(&t, &device);
        assert_eq!(
            new_only(&gdef_diags(&t)),
            vec![diag(
                GDEF,
                at,
                Kind::MissingVariationRow {
                    outer: u32::from(outer),
                    inner: u32::from(inner)
                }
            )],
            "({outer}, {inner})"
        );
    }
}

#[test]
fn adr0221_i9_gdef_version_1_2_has_no_store() {
    let t = gdef_caret(0x0001_0002, variation_index(7, 7), &[]);
    let reference = gdef_caret(0x0001_0002, variation_index(0, 0), &[]);
    assert_eq!(new_only(&gdef_diags(&t)), vec![]);
    assert_eq!(gdef_diags(&t), gdef_diags(&reference));
}

/// GPOS with one SinglePos format 1 whose ValueRecord has an
/// XAdvDevice pointing to `device`.
fn gpos_value_device(device: Vec<u8>) -> Vec<u8> {
    let sub = link(
        Buf::new().u16(1).u16(0).u16(0x0040).u16(0).done(),
        vec![(2, 2, coverage1(&[1])), (6, 2, device)],
    );
    simple_layout(vec![lookup(1, 0, vec![sub], None)])
}

/// GPOS with one CursivePos format 1 whose entry anchor of format 3 has
/// an XDevice pointing to `device`.
fn gpos_anchor_device(device: Vec<u8>) -> Vec<u8> {
    let anchor = link(
        Buf::new().u16(3).i16(0).i16(0).u16(0).u16(0).done(),
        vec![(6, 2, device)],
    );
    let sub = link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).u16(0).done(),
        vec![(2, 2, coverage1(&[1])), (6, 2, anchor)],
    );
    simple_layout(vec![lookup(3, 0, vec![sub], None)])
}

#[test]
fn adr0221_i2_gpos_value_record_and_anchor_missing_rows() {
    for (gpos, name) in [
        (gpos_value_device(variation_index(0, 9)), "ValueRecord"),
        (gpos_anchor_device(variation_index(0, 9)), "Anchor"),
    ] {
        let at = find(&gpos, &variation_index(0, 9));
        let font = sfnt(&[(b"GDEF", gdef_store_only(&[4])), (b"GPOS", gpos.clone())]);
        assert_eq!(
            new_only(&sfnt_diags(&font)),
            vec![diag(
                GPOS,
                at,
                Kind::MissingVariationRow { outer: 0, inner: 9 }
            )],
            "{name}"
        );
        // Root ADR 0221 I2: only a call that passes GDEF's store checks.
        let mut v = Vec::new();
        gpos::validate(&gpos, None, &mut |d| v.push(d));
        assert_eq!(new_only(&v), vec![], "{name}");
    }
}

#[test]
fn adr0221_i9_gpos_hinting_device_is_not_a_row() {
    let font = sfnt(&[
        (b"GDEF", gdef_store_only(&[4])),
        (b"GPOS", gpos_value_device(device(10, 10, 1, &[0x1000]))),
    ]);
    assert_eq!(new_only(&sfnt_diags(&font)), vec![]);
}

// ------------------------------------------------------ FeatureVariations

/// A condition of format 2 with `var_idx`.
fn condition_value(var_idx: u32) -> Vec<u8> {
    Buf::new().u16(2).i16(0).u32(var_idx).done()
}

/// FeatureVariations 1.0 with one record whose ConditionSet has the
/// condition.
fn fv_condition_set(condition: Vec<u8>) -> Vec<u8> {
    let set = link(Buf::new().u16(1).u32(0).done(), vec![(2, 4, condition)]);
    link(
        Buf::new().u32(0x0001_0000).u32(1).u32(0).u32(0).done(),
        vec![(8, 4, set)],
    )
}

/// FeatureVariations 1.1 with no records and one LookupVariationRecord
/// whose FeatureLookups table has one record with the condition.
fn fv_lookup_condition(condition: Vec<u8>) -> Vec<u8> {
    let indices = Buf::new().u16(0).done();
    let table = link(
        Buf::new()
            .u32(0x0001_0000)
            .u16(0)
            .u32(1)
            .u32(0)
            .u32(0)
            .done(),
        vec![(10, 4, condition), (14, 4, indices)],
    );
    link(
        Buf::new()
            .u32(0x0001_0001)
            .u32(0)
            .u32(1)
            .u16(0)
            .u32(0)
            .done(),
        vec![(14, 4, table)],
    )
}

/// GSUB or GPOS 1.1 with no lookups and the FeatureVariations table.
fn layout_with_fv(fv: Vec<u8>) -> Vec<u8> {
    let head = gsubgpos(
        0x0001_0001,
        script_list(vec![(b"DFLT", script(lang_sys(0xFFFF, &[0]), vec![]))]),
        feature_list(&[(b"test", &[])]),
        lookup_list(vec![], false),
    );
    link(head, vec![(10, 4, fv)])
}

#[test]
fn adr0221_i3_i9_condition_value_rows() {
    let gsub = |v: u32| layout_with_fv(fv_condition_set(condition_value(v)));
    let reference = sfnt_diags(&sfnt(&[
        (b"GDEF", gdef_store_only(&[2])),
        (b"GSUB", gsub(u32::MAX)),
    ]));
    assert_eq!(new_only(&reference), vec![]);
    let fits = sfnt_diags(&sfnt(&[
        (b"GDEF", gdef_store_only(&[2])),
        (b"GSUB", gsub(1)),
    ]));
    assert_eq!(fits, reference);
    let table = gsub(2);
    let at = find(&table, &condition_value(2)) + 4;
    let font = sfnt(&[(b"GDEF", gdef_store_only(&[2])), (b"GSUB", table.clone())]);
    assert_eq!(
        new_only(&sfnt_diags(&font)),
        vec![diag(
            GSUB,
            at,
            Kind::MissingVariationRow { outer: 0, inner: 2 }
        )]
    );
    let without_gdef = sfnt(&[(b"GSUB", table)]);
    assert_eq!(new_only(&sfnt_diags(&without_gdef)), vec![]);
}

#[test]
fn adr0221_i3_lookup_variation_condition_in_gpos() {
    let table = layout_with_fv(fv_lookup_condition(condition_value(0x0001_0000)));
    let at = find(&table, &condition_value(0x0001_0000)) + 4;
    let font = sfnt(&[(b"GDEF", gdef_store_only(&[2])), (b"GPOS", table)]);
    assert_eq!(
        new_only(&sfnt_diags(&font)),
        vec![diag(
            GPOS,
            at,
            Kind::MissingVariationRow { outer: 1, inner: 0 }
        )]
    );
}

#[test]
fn adr0221_i3_the_three_sfnt_validators_agree() {
    let gsub = layout_with_fv(fv_condition_set(condition_value(2)));
    let gpos = gpos_value_device(variation_index(3, 0));
    let font = sfnt(&[
        (b"GDEF", gdef_store_only(&[2])),
        (b"GPOS", gpos),
        (b"GSUB", gsub),
    ]);
    let sfnt_view = Sfnt::new(&font).unwrap();
    let plain = new_only(&sfnt_diags(&font));
    assert_eq!(plain.len(), 2);
    let mut damaged = Vec::new();
    validate::sfnt_with_layout_damage(&sfnt_view, &mut |d| damaged.push(d), &mut |_| {});
    assert_eq!(new_only(&damaged), plain);
    let mut layout = Vec::new();
    for tag in [GSUB, GPOS] {
        validate::sfnt_layout_damage(&sfnt_view, tag, &mut |e| {
            if let DamageEvent::Diagnostic(d) = e {
                layout.push(d);
            }
        });
    }
    let mut expected = plain.clone();
    expected.sort_by_key(|d| d.table);
    let mut layout = new_only(&layout);
    layout.sort_by_key(|d| d.table);
    assert_eq!(layout, expected);
}

// -------------------------------------------------------------------- VARC

/// A CFF2 INDEX (32-bit count, offset size 1) with the given offsets and
/// `data` after them.
fn raw_index(offsets: &[u8], data: &[u8]) -> Vec<u8> {
    let mut b = Buf::new().u32(offsets.len() as u32 - 1).u8(1);
    for &o in offsets {
        b = b.u8(o);
    }
    b.bytes(data).done()
}

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    cff_index(items, 1, true)
}

fn varint(v: u32) -> Vec<u8> {
    if v < 0x80 {
        vec![v as u8]
    } else {
        assert!(v < 0x20_0000);
        vec![0xC0 | (v >> 16) as u8, (v >> 8) as u8, v as u8]
    }
}

/// A component of glyph 2 with a translateX of 10 and, when given, a
/// transform variation index.
fn component(transform_var: Option<u32>) -> Vec<u8> {
    let mut flags = 1u32 << 4;
    if transform_var.is_some() {
        flags |= 1 << 3;
    }
    let mut c = varint(flags);
    c.extend_from_slice(&[0, 2]);
    if let Some(v) = transform_var {
        c.extend(varint(v));
    }
    c.extend_from_slice(&[0, 10]);
    c
}

/// A SparseVariationRegion with the axes `(axisIndex, start, peak, end)`.
fn region(axes: &[(u16, i16, i16, i16)]) -> Vec<u8> {
    let mut b = Buf::new().u16(axes.len() as u16);
    for i in 0..axes.len() {
        b = b.u32((2 + 4 * axes.len() + 8 * i) as u32);
    }
    for &(a, s, p, e) in axes {
        b = b.u16(a).i16(s).i16(p).i16(e);
    }
    b.done()
}

/// A MultiVarData of format 1 with the region indices and the delta sets.
fn dataset(regions: &[u16], delta_sets: Vec<u8>) -> Vec<u8> {
    let mut b = Buf::new().u8(1).u16(regions.len() as u16);
    for &r in regions {
        b = b.u16(r);
    }
    b = b.u32((3 + 2 * regions.len() + 4) as u32);
    b.bytes(&delta_sets).done()
}

/// The delta sets of one region and one value: +5 and +7.
fn two_items() -> Vec<u8> {
    index(&[vec![0x00, 5], vec![0x00, 7]])
}

/// A MultiItemVariationStore. `regions` are region offsets relative to
/// the list (`None`: right after the offsets, in order of `bodies`).
struct Store {
    region_offsets: Vec<Option<u32>>,
    bodies: Vec<Vec<u8>>,
    datasets: Vec<Vec<u8>>,
    tail: Vec<u8>,
}

impl Store {
    fn simple(datasets: Vec<Vec<u8>>) -> Store {
        Store {
            region_offsets: vec![None],
            bodies: vec![region(&[(0, 0, 0x4000, 0x4000)])],
            datasets,
            tail: Vec::new(),
        }
    }

    /// The bytes, and the position of the region list in them.
    fn build(&self) -> (Vec<u8>, usize) {
        let n = self.datasets.len();
        let list = 8 + 4 * n;
        let mut regions = Buf::new().u32(self.region_offsets.len() as u32);
        let mut at = 4 + 4 * self.region_offsets.len();
        let mut bodies = self.bodies.iter();
        for o in &self.region_offsets {
            match o {
                Some(o) => regions = regions.u32(*o),
                None => {
                    regions = regions.u32(at as u32);
                    at += bodies.next().unwrap().len();
                }
            }
        }
        let mut regions = regions.done();
        for b in &self.bodies {
            regions.extend_from_slice(b);
        }
        let mut b = Buf::new().u16(1).u32(list as u32).u16(n as u16);
        let mut at = list + regions.len();
        for d in &self.datasets {
            b = b.u32(at as u32);
            at += d.len();
        }
        let mut out = b.done();
        out.extend_from_slice(&regions);
        for d in &self.datasets {
            out.extend_from_slice(d);
        }
        out.extend_from_slice(&self.tail);
        (out, list)
    }
}

/// A VARC table; the store comes last, so that its tail ends the table.
/// Returns the table and the position of the store in it.
fn varc_table(
    coverage: Vec<u8>,
    records: Vec<u8>,
    axis_indices: Option<Vec<u8>>,
    store: Option<Vec<u8>>,
) -> (Vec<u8>, usize) {
    let head = Buf::new()
        .u32(0x0001_0000)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(0)
        .done();
    let t = link(
        head,
        vec![
            (4, 4, coverage),
            (20, 4, records),
            (16, 4, axis_indices.unwrap_or_default()),
        ],
    );
    let store_at = t.len();
    let t = link(t, vec![(8, 4, store.unwrap_or_default())]);
    (t, store_at)
}

fn varc_diags(t: &[u8]) -> Vec<Diagnostic> {
    let mut v = Vec::new();
    varc::validate(t, &mut |d| v.push(d));
    v
}

fn has_error(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

/// One covered glyph whose component reads `transform_var` from the
/// store.
fn one_glyph(transform_var: u32, store: &Store) -> (Vec<u8>, usize, usize) {
    let (s, list) = store.build();
    let (t, at) = varc_table(
        coverage1(&[1]),
        index(&[component(Some(transform_var))]),
        None,
        Some(s),
    );
    (t, at, at + list)
}

#[test]
fn adr0221_i9_valid_varc_has_no_diagnostics() {
    let (t, _, _) = one_glyph(1, &Store::simple(vec![dataset(&[0], two_items())]));
    assert_eq!(varc_diags(&t), vec![]);
}

#[test]
fn adr0221_i4_i9_region_index_boundaries() {
    let store = |index: u16| Store {
        region_offsets: vec![Some(4 + 4 * 39); 39],
        bodies: vec![region(&[(0, 0, 0x4000, 0x4000)])],
        datasets: vec![dataset(&[index], two_items())],
        tail: Vec::new(),
    };
    let (fits, _, _) = one_glyph(0, &store(38));
    assert_eq!(varc_diags(&fits), vec![]);
    let (t, at, _) = one_glyph(0, &store(39));
    let (s, list) = store(39).build();
    let field = at + list + 4 + 4 * 39 + region(&[(0, 0, 0x4000, 0x4000)]).len() + 3;
    assert_eq!(s.len() + at, t.len());
    assert_eq!(
        varc_diags(&t),
        vec![diag(
            VARC,
            field,
            Kind::SparseRegionIndexOutOfRange {
                index: 39,
                count: 39
            }
        )]
    );
}

#[test]
fn adr0221_i5_i9_empty_and_one_item_indexes() {
    for axis in [Buf::new().u32(0).done(), raw_index(&[1, 1], &[])] {
        let (t, _) = varc_table(coverage1(&[1]), index(&[component(None)]), Some(axis), None);
        assert_eq!(varc_diags(&t), vec![]);
    }
}

#[test]
fn adr0221_i5_first_offset_not_one() {
    for (offsets, data, found) in [([0u8, 1], vec![], 0u32), ([2, 3], vec![0, 0], 2)] {
        let axis = raw_index(&offsets, &data);
        let (t, _) = varc_table(
            coverage1(&[1]),
            index(&[component(None)]),
            Some(axis.clone()),
            None,
        );
        let at = find(&t, &axis);
        assert_eq!(
            varc_diags(&t),
            vec![diag(VARC, at, Kind::VarcIndexFirstOffsetNotOne { found })]
        );
    }
}

/// Delta sets whose item 1 has its offsets reversed (`1, 3, 2, 4`).
fn reversed_item_1() -> Vec<u8> {
    raw_index(&[1, 3, 2, 4], &[0x00, 5, 0])
}

#[test]
fn adr0221_i5_i8_reversed_delta_sets_read_by_drawing() {
    let store = Store::simple(vec![dataset(&[0], reversed_item_1())]);
    let (t, at, list) = one_glyph(1, &store);
    let (s, _) = store.build();
    let delta_sets = find(&t, &reversed_item_1());
    assert!(delta_sets > list && delta_sets < at + s.len());
    let diags = varc_diags(&t);
    assert_eq!(
        diags,
        vec![
            diag(
                VARC,
                delta_sets,
                Kind::VarcIndexOffsetsNotSorted { index: 2 }
            ),
            diag(
                VARC,
                delta_sets,
                Kind::VarcDeltaUnreadable { outer: 0, inner: 1 }
            ),
        ]
    );
    assert_eq!(
        diags[1].severity,
        Severity::Error,
        "drawing cannot read item 1"
    );
}

#[test]
fn adr0221_i5_i8_reversed_delta_sets_not_read_by_drawing() {
    let store = Store::simple(vec![dataset(&[0], reversed_item_1())]);
    let (t, _, _) = one_glyph(0, &store);
    let delta_sets = find(&t, &reversed_item_1());
    let diags = varc_diags(&t);
    assert_eq!(
        diags,
        vec![diag(
            VARC,
            delta_sets,
            Kind::VarcIndexOffsetsNotSorted { index: 2 }
        )]
    );
    assert!(!has_error(&diags));
}

#[test]
fn adr0221_i5_i8_unreferenced_axis_indices_reversed() {
    let axis = raw_index(&[1, 3, 2], &[0, 0]);
    let (t, _) = varc_table(
        coverage1(&[1]),
        index(&[component(None)]),
        Some(axis.clone()),
        None,
    );
    let at = find(&t, &axis);
    let diags = varc_diags(&t);
    assert_eq!(
        diags,
        vec![diag(VARC, at, Kind::VarcIndexOffsetsNotSorted { index: 2 })]
    );
    assert!(!has_error(&diags));
}

#[test]
fn adr0221_i9_reversed_glyph_records_stay_invalid_varc() {
    let c = component(None);
    let mut data = c.clone();
    data.extend_from_slice(&c);
    let records = raw_index(&[1, 1 + 2 * c.len() as u8, 1 + c.len() as u8], &data);
    let (t, _) = varc_table(coverage1(&[1, 2]), records, None, None);
    assert_eq!(varc_diags(&t), vec![diag(VARC, 0, Kind::InvalidVarc)]);
}

#[test]
fn adr0221_i6_i9_coverage_and_record_counts() {
    let records = |n: usize| index(&vec![component(None); n]);
    let glyphs = |n: u16| (1..=n).collect::<Vec<u16>>();
    for (covered, count) in [(7, 7), (7, 8)] {
        let (t, _) = varc_table(coverage1(&glyphs(covered)), records(count), None, None);
        assert_eq!(varc_diags(&t), vec![], "{covered} and {count}");
    }
    let (t, _) = varc_table(coverage1(&glyphs(8)), records(7), None, None);
    let at = find(&t, &coverage1(&glyphs(8)));
    let diags = varc_diags(&t);
    assert_eq!(
        diags,
        vec![diag(
            VARC,
            at,
            Kind::VarcCoverageExceedsRecords {
                coverage: 8,
                count: 7
            }
        )]
    );
    assert!(!has_error(&diags));
    // A range Coverage counts the glyphs of its ranges.
    let (t, _) = varc_table(coverage2(&[(1, 8, 0)]), records(7), None, None);
    assert!(matches!(
        varc_diags(&t)[..],
        [Diagnostic {
            kind: Kind::VarcCoverageExceedsRecords {
                coverage: 8,
                count: 7
            },
            ..
        }]
    ));
}

#[test]
fn adr0221_i7_i9_null_offsets_and_parts_that_end_the_table() {
    // A 0 region offset.
    let mut store = Store::simple(vec![dataset(&[0], two_items())]);
    store.region_offsets.push(Some(0));
    let (t, _, _) = one_glyph(0, &store);
    assert_eq!(varc_diags(&t), vec![]);
    // A region of no axes, the last 2 bytes of the table.
    let mut store = Store::simple(vec![dataset(&[0, 1], index(&[vec![0x01, 5, 0]]))]);
    let (s, list) = store.build();
    store.region_offsets.push(Some((s.len() + 4 - list) as u32));
    store.tail = region(&[]);
    let (t, _, _) = one_glyph(0, &store);
    assert_eq!(varc_diags(&t), vec![]);
    // A region whose one axis is the last 8 bytes of the table.
    let mut store = Store::simple(vec![dataset(&[0, 1], index(&[vec![0x01, 5, 0]]))]);
    let (s, list) = store.build();
    store.region_offsets.push(Some((s.len() + 4 - list) as u32));
    store.tail = region(&[(0, 0, 0x4000, 0x4000)]);
    let (t, _, _) = one_glyph(0, &store);
    assert_eq!(varc_diags(&t), vec![]);
}

/// A store whose region 1 is a single byte at the end of the table, and
/// whose data set 1 reads region 1.
fn store_with_short_region() -> (Store, usize) {
    let mut store = Store::simple(vec![dataset(&[0], two_items()), dataset(&[1], two_items())]);
    let (s, list) = store.build();
    let at = s.len() + 4 - list;
    store.region_offsets.push(Some(at as u32));
    store.tail = vec![0];
    (store, list + 4 + 4)
}

#[test]
fn adr0221_i7_i8_short_region_not_read_by_drawing() {
    let (store, field) = store_with_short_region();
    let (t, at, list) = one_glyph(0, &store);
    let diags = varc_diags(&t);
    assert_eq!(
        diags,
        vec![diag(
            VARC,
            at + field,
            Kind::VarcStoreOutOfBounds {
                offset: (t.len() - 1) as u32,
                length: 2,
                available: t.len() as u32
            }
        )]
    );
    assert_eq!(at + field, list + 8);
    assert!(!has_error(&diags));
}

#[test]
fn adr0221_i7_i8_short_region_read_by_drawing() {
    let (store, field) = store_with_short_region();
    let (t, at, _) = one_glyph(0x0001_0000, &store);
    assert_eq!(
        varc_diags(&t),
        vec![
            diag(
                VARC,
                at + field,
                Kind::VarcStoreOutOfBounds {
                    offset: (t.len() - 1) as u32,
                    length: 2,
                    available: t.len() as u32
                }
            ),
            diag(
                VARC,
                at + field,
                Kind::VarcDeltaUnreadable { outer: 1, inner: 0 }
            ),
        ]
    );
}

fn store_with_format_2() -> Store {
    let mut unknown = dataset(&[0], two_items());
    unknown[0] = 2;
    Store::simple(vec![dataset(&[0], two_items()), unknown])
}

#[test]
fn adr0221_i7_i8_unknown_data_set_format_not_read_by_drawing() {
    let store = store_with_format_2();
    let (t, at, _) = one_glyph(0, &store);
    let (s, _) = store.build();
    let dataset_at = at + be_u32(&s, 12) as usize;
    let diags = varc_diags(&t);
    assert_eq!(
        diags,
        vec![diag(
            VARC,
            dataset_at,
            Kind::VarcDataSetUnknownFormat { found: 2 }
        )]
    );
    assert!(!has_error(&diags));
}

fn be_u32(d: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(d[at..at + 4].try_into().unwrap())
}

#[test]
fn adr0221_i7_i8_unknown_data_set_format_read_by_drawing() {
    let store = store_with_format_2();
    let (t, at, _) = one_glyph(0x0001_0001, &store);
    let (s, _) = store.build();
    let dataset_at = at + be_u32(&s, 12) as usize;
    assert_eq!(
        varc_diags(&t),
        vec![
            diag(
                VARC,
                dataset_at,
                Kind::VarcDataSetUnknownFormat { found: 2 }
            ),
            diag(
                VARC,
                dataset_at,
                Kind::VarcDeltaUnreadable { outer: 1, inner: 1 }
            ),
        ]
    );
}

#[test]
fn adr0221_i8_no_record_read_by_drawing() {
    let (store, _) = store_with_short_region();
    let (s, _) = store.build();
    let (t, _) = varc_table(
        coverage1(&[]),
        index(&[component(Some(0x0001_0000))]),
        None,
        Some(s),
    );
    let diags = varc_diags(&t);
    assert!(matches!(
        diags[..],
        [Diagnostic {
            kind: Kind::VarcStoreOutOfBounds { .. },
            ..
        }]
    ));
    assert!(!has_error(&diags));
}

#[test]
fn adr0221_i7_i8_fuzz_input_with_region_offsets_outside() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fuzz-inputs/adr0221-fuzz-varc-region-offsets.bin"
    );
    let data = std::fs::read(path).unwrap();
    let diags = sfnt_diags(&data);
    assert!(
        diags
            .iter()
            .any(|d| d.table == VARC && matches!(d.kind, Kind::VarcStoreOutOfBounds { .. })),
        "{diags:?}"
    );
    assert!(!has_error(&diags), "{diags:?}");
}

#[test]
fn adr0221_i9_kinds_severities_and_ids() {
    use Severity::{Error, Warning};
    let table = [
        (
            Kind::MissingVariationRow { outer: 0, inner: 0 },
            "missing_variation_row",
            Warning,
        ),
        (
            Kind::SparseRegionIndexOutOfRange { index: 0, count: 0 },
            "sparse_region_index_out_of_range",
            Warning,
        ),
        (
            Kind::VarcIndexFirstOffsetNotOne { found: 0 },
            "varc_index_first_offset_not_one",
            Warning,
        ),
        (
            Kind::VarcIndexOffsetsNotSorted { index: 0 },
            "varc_index_offsets_not_sorted",
            Warning,
        ),
        (
            Kind::VarcCoverageExceedsRecords {
                coverage: 0,
                count: 0,
            },
            "varc_coverage_exceeds_records",
            Warning,
        ),
        (
            Kind::VarcStoreOutOfBounds {
                offset: 0,
                length: 0,
                available: 0,
            },
            "varc_store_out_of_bounds",
            Warning,
        ),
        (
            Kind::VarcDataSetUnknownFormat { found: 0 },
            "varc_data_set_unknown_format",
            Warning,
        ),
        (
            Kind::VarcDeltaUnreadable { outer: 0, inner: 0 },
            "varc_delta_unreadable",
            Error,
        ),
    ];
    for (kind, id, severity) in table {
        assert_eq!(kind.id(), id);
        assert_eq!(kind.severity(), severity, "{id}");
        assert!(!kind.to_string().is_empty());
        let mut keys = Vec::new();
        kind.details(&mut |k, _| keys.push(k));
        assert!(!keys.is_empty(), "{id}");
    }
}
