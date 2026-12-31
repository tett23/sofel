//! Integration tests for ADR 0464 I2:
//! Single-pass `FontTables::collect` preserves first-match semantics on unsorted
//! and duplicate directories, reuses tables for `FtMetrics`, and preserves HarfBuzz
//! stray `MVAR` semantics when `fvar` is absent.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{Buf, HeadSpec, head, hhea, hmtx, maxp05, sfnt};
use sofel_font::read::Tag;
use sofel_font::{Font, MetricsTag};

#[test]
fn adr0464_i2_single_pass_font_tables_unsorted_duplicate_and_stray_mvar() {
    // 1. Unsorted directory produces identical metrics and glyph count to sorted.
    let mut sorted = build::sample_tables_with_glyf();
    sorted.sort_by_key(|(t, _)| **t);
    let mut reversed = sorted.clone();
    reversed.reverse();

    let sorted_bytes = sfnt(&sorted);
    let rev_bytes = sfnt(&reversed);
    let f_sorted = Font::new(&sorted_bytes, 0).unwrap();
    let f_rev = Font::new(&rev_bytes, 0).unwrap();
    assert_eq!(f_sorted.num_glyphs(), f_rev.num_glyphs());
    assert_eq!(f_sorted.units_per_em(), f_rev.units_per_em());
    assert_eq!(
        f_sorted.default_instance().h_extents(),
        f_rev.default_instance().h_extents()
    );
    assert_eq!(
        f_sorted.default_instance().ft_face_metrics().ascender,
        f_rev.default_instance().ft_face_metrics().ascender
    );

    // 2. Duplicate tag where the FIRST record is out-of-bounds and the SECOND is valid
    //    must preserve first-match semantics (`sfnt.table` returns `None`).
    let mut dup_bytes = sfnt(&[
        (b"head", head(HeadSpec::default())),
        (b"maxp", maxp05(4)),
        (b"hhea", hhea(4)),
        (b"hhea", hhea(4)),
        (b"hmtx", hmtx(&[(500, 10); 4], &[])),
    ]);
    // Corrupt the first `hhea` record's offset (record 2 starts at 12 + 2 * 16 = 44; offset is at 44 + 8 = 52).
    dup_bytes[52..56].copy_from_slice(&0x7FFF_FFFFu32.to_be_bytes());
    let f_dup = Font::new(&dup_bytes, 0).unwrap();
    assert!(f_dup.table(Tag::new(b"hhea")).is_none());
    assert_eq!(
        f_dup
            .default_instance()
            .metrics_position(MetricsTag::HorizontalAscender),
        None
    );
    assert_eq!(f_dup.default_instance().ft_face_metrics().ascender, 0);

    // 3. Stray `MVAR` without `fvar` with a static default (peak == 0) region still
    //    applies to `has_variable_h_extents` / `h_extents`, matching HarfBuzz.
    let store = Buf::new()
        .u16(1)
        .u32(12)
        .u16(1)
        .u32(22)
        .u16(1)
        .u16(1)
        .i16(0)
        .i16(0)
        .i16(0)
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(0)
        .i16(25)
        .done();
    let mvar = Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(8)
        .u16(1)
        .u16(20)
        .bytes(b"hasc")
        .u16(0)
        .u16(0)
        .bytes(&store)
        .done();
    let mut tables = build::sample_tables_with_glyf();
    tables.push((b"MVAR", mvar));
    let mvar_bytes = sfnt(&tables);
    let f_mvar = Font::new(&mvar_bytes, 0).unwrap();
    assert!(!f_mvar.var_tables().has_fvar());
    assert_eq!(
        f_mvar
            .default_instance()
            .metrics_position(MetricsTag::HorizontalAscender),
        Some(825)
    );
    assert_eq!(f_mvar.default_instance().h_extents().ascender, 825);
}
