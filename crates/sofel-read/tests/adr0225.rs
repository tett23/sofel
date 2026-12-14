//! Root ADR 0225: a COLR version 1 with a DeltaSetIndexMap that opens
//! and no ItemVariationStore reports `variation_index_without_store`
//! (`Warning`) for each checked variation index whose mapped row is not
//! 0xFFFFFFFF. The tables are built with `tests/support/build.rs`.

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

use std::path::PathBuf;

use sofel_read::colr::Colr;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, colr, validate};

const COLR: Tag = Tag::new(b"COLR");

fn is_new(kind: &Kind) -> bool {
    matches!(kind, Kind::VariationIndexWithoutStore { .. })
}

fn new_only(diags: &[Diagnostic]) -> Vec<Diagnostic> {
    diags.iter().copied().filter(|d| is_new(&d.kind)).collect()
}

fn old_only(diags: &[Diagnostic]) -> Vec<Diagnostic> {
    diags.iter().copied().filter(|d| !is_new(&d.kind)).collect()
}

fn put_u32(data: &mut [u8], at: usize, v: u32) {
    data[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn without_store(offset: usize, outer: u32, inner: u32) -> Diagnostic {
    let kind = Kind::VariationIndexWithoutStore { outer, inner };
    Diagnostic {
        table: COLR,
        offset: offset as u32,
        severity: kind.severity(),
        kind,
    }
}

/// An ItemVariationStore with no regions and one ItemVariationData of
/// `itemCount` `n` per entry of `items`.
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

fn var_solid(base: u32) -> Vec<u8> {
    Buf::new().u8(3).u16(0xFFFF).i16(0x4000).u32(base).done()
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

fn errors(diags: &[Diagnostic]) -> Vec<Diagnostic> {
    diags
        .iter()
        .copied()
        .filter(|d| d.severity == Severity::Error)
        .collect()
}

#[test]
fn adr0225_i1_i3_dangling_base_index_is_a_warning() {
    let t = colr_with(var_solid(0), &[], Some(dsim(&[0])), None);
    let diags = colr_diags(&t);
    assert_eq!(
        new_only(&diags),
        vec![without_store(paint_at(&t) + 5, 0, 0)]
    );
    assert_eq!(new_only(&diags)[0].severity, Severity::Warning);
    assert_eq!(errors(&diags), vec![]);
    // I3: without the new kind, the diagnostics are those of the same
    // table whose map has no row.
    let sentinel = colr_with(var_solid(0), &[], Some(dsim(&[u32::MAX])), None);
    assert_eq!(old_only(&diags), colr_diags(&sentinel));
}

#[test]
fn adr0225_i1_dangling_index_after_the_base() {
    // Index 0 maps to 0xFFFFFFFF, index 1 to (0, 364).
    let t = colr_with(
        var_translate(0),
        &[],
        Some(dsim(&[u32::MAX, 0x0000_016C])),
        None,
    );
    assert_eq!(
        new_only(&colr_diags(&t)),
        vec![without_store(paint_at(&t) + 8, 0, 364)]
    );
}

#[test]
fn adr0225_i1_no_variation_rows_report_nothing() {
    let sentinels = colr_with(var_translate(0), &[], Some(dsim(&[u32::MAX; 2])), None);
    assert_eq!(new_only(&colr_diags(&sentinels)), vec![]);
    let no_index = colr_with(var_solid(u32::MAX), &[], Some(dsim(&[0])), None);
    assert_eq!(new_only(&colr_diags(&no_index)), vec![]);
}

#[test]
fn adr0225_i1_empty_map_and_index_past_the_map() {
    // An empty map leaves index 0 as row (0, 0).
    let empty = colr_with(var_solid(0), &[], Some(dsim(&[])), None);
    assert_eq!(
        new_only(&colr_diags(&empty)),
        vec![without_store(paint_at(&empty) + 5, 0, 0)]
    );
    // Index 5 maps with the last entry, (0, 0).
    let past = colr_with(
        var_solid(5),
        &[],
        Some(dsim(&[u32::MAX, u32::MAX, u32::MAX, u32::MAX, 0])),
        None,
    );
    assert_eq!(
        new_only(&colr_diags(&past)),
        vec![without_store(paint_at(&past) + 5, 0, 0)]
    );
}

#[test]
fn adr0225_i1_clip_box_without_store() {
    let t = colr_with(
        var_solid(u32::MAX),
        &[(1, 1, clip_box2(0))],
        Some(dsim(&[0])),
        None,
    );
    let field = Colr::new(&t).unwrap().clip_record(0).unwrap().2 + 9;
    // ClipBox format 2 has four indices, 0 to 3, all mapped to (0, 0).
    assert_eq!(
        new_only(&colr_diags(&t)),
        vec![without_store(field, 0, 0); 4]
    );
}

#[test]
fn adr0225_i2_no_map_reports_nothing() {
    let t = colr_with(var_solid(0), &[(1, 1, clip_box2(0))], None, None);
    let none = colr_with(
        var_solid(u32::MAX),
        &[(1, 1, clip_box2(u32::MAX))],
        None,
        None,
    );
    assert_eq!(colr_diags(&t), colr_diags(&none));
    assert_eq!(new_only(&colr_diags(&t)), vec![]);
}

#[test]
fn adr0225_i2_i3_store_present_keeps_adr0221() {
    let t = colr_with(var_solid(5), &[], Some(dsim(&[7])), Some(ivs(&[2])));
    let diags = colr_diags(&t);
    assert_eq!(new_only(&diags), vec![]);
    assert_eq!(
        diags,
        vec![Diagnostic {
            table: COLR,
            offset: (paint_at(&t) + 5) as u32,
            severity: Severity::Warning,
            kind: Kind::MissingVariationRow { outer: 0, inner: 7 },
        }]
    );
    // A store offset that does not open: no new diagnostic either.
    let mut broken = colr_with(var_solid(0), &[], Some(dsim(&[0])), Some(ivs(&[2])));
    let len = broken.len() as u32;
    put_u32(&mut broken, 30, len + 100);
    assert_eq!(new_only(&colr_diags(&broken)), vec![]);
}

#[test]
fn adr0225_i2_i3_map_that_does_not_open() {
    // Two 2-byte entries declared, one byte present.
    let map = Buf::new().u8(0).u8(0x10).u16(2).u8(0).done();
    let t = colr_with(var_solid(0), &[], Some(map), None);
    let diags = colr_diags(&t);
    assert_eq!(new_only(&diags), vec![]);
    assert!(
        diags
            .iter()
            .any(|d| matches!(d.kind, Kind::Truncated { .. }) && d.severity == Severity::Error),
        "{diags:?}"
    );
}

#[test]
fn adr0225_i3_kind_severity_and_id() {
    let kind = Kind::VariationIndexWithoutStore {
        outer: 256,
        inner: 0,
    };
    assert_eq!(kind.severity(), Severity::Warning);
    assert_eq!(kind.id(), "variation_index_without_store");
    assert_eq!(
        kind.to_string(),
        "variation index maps to row (256, 0), but COLR has no ItemVariationStore"
    );
}

// --------------------------------------------------------------- fuzz input

/// The COLR of `colr-null-store-sentinel-map.ttf` starts at byte 768;
/// entries 0 and 1 of its DeltaSetIndexMap (COLR+112 to +119) are
/// 0xFFFFFFFF there and (256, 0) and (0, 364) in the fuzz input
/// (`tests/fuzz-inputs/README.md`).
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

fn testdata_font(name: &str) -> Option<Vec<u8>> {
    let testdata = std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
        PathBuf::from,
    );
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

fn sfnt_diags(font: &[u8]) -> Vec<Diagnostic> {
    let sfnt = Sfnt::new(font).unwrap();
    let mut v = Vec::new();
    validate::sfnt(&sfnt, &mut |d| v.push(d));
    v
}

#[test]
fn adr0225_i1_i3_fuzz_input() {
    let Some(mut font) = testdata_font("colr-null-store-sentinel-map.ttf") else {
        return;
    };
    for (at, before, after) in FUZZ_PATCH {
        assert_eq!(font[at], before, "byte {at}");
        font[at] = after;
    }
    let diags = sfnt_diags(&font);
    assert_eq!(
        new_only(&diags),
        vec![without_store(60, 256, 0), without_store(60, 0, 364)]
    );
    let others = old_only(&diags);
    assert!(
        others
            .iter()
            .all(|d| matches!(d.kind, Kind::ChecksumMismatch { .. })),
        "{others:?}"
    );
}
