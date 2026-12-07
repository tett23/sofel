//! Root ADR 0157 tests for `sofel_font::validate`.
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[allow(dead_code)]
#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::read::{Kind, Tag, gpos, gsub, sfnt::Sfnt};
use sofel_font::validate::{
    CollectionLayoutDamage, FaceLayoutDamage, FileValidation, FontDiagnostic, LayoutDamageSummary,
    validate_sfnt, validate_unwrapped,
};

fn valid_gsub_table() -> Vec<u8> {
    let sub = link(
        Buf::new().u16(1).u16(0).u16(0).done(),
        vec![(2, 2, coverage2(&[(0, 0, 0)]))],
    );
    simple_layout(vec![lookup(1, 0, vec![sub], None)])
}

#[test]
fn adr0157_i2_damage_summary_deduplicates_and_tracks_completeness() {
    // Healthy layout table produces a complete summary with 0 damage.
    let mut healthy_tables = sample_tables();
    healthy_tables.push((b"GSUB", valid_gsub_table()));
    healthy_tables.sort_by_key(|(t, _)| **t);
    let healthy_bytes = sfnt(&healthy_tables);
    let healthy_sfnt = Sfnt::new(&healthy_bytes).unwrap();
    let (diags, summary) = validate_sfnt(&healthy_sfnt);
    assert!(diags.is_empty(), "{diags:?}");
    let summary = summary.expect("healthy layout table should produce a summary");
    assert!(summary.complete());
    assert_eq!(summary.damage_count(), 0);
    assert!(summary.locations.is_empty());
    assert!(summary.unchecked.is_empty());
    assert!(summary.limits.is_empty());

    // Duplicate reasons at the same offset in GPOS + hitting the walk budget (WorkLimitExceeded).
    // Two identical LookupList entries or repeating out-of-bounds + >1000 reports triggers WorkLimit.
    let n = 1050usize;
    let mut ll = Buf::new().u16(u16::try_from(n).unwrap());
    for _ in 0..n {
        ll = ll.u16(0xffff);
    }
    // Also place a subtable with duplicate reserved bits or invalid lookup at fixed offset by pointing
    // two features / scripts at the same broken lookup or using scan_partial_lists / duplicate Kind.
    // Specifically, build a GPOS with a broken FeatureList offset AND >1000 lookup entries:
    let gpos_table = gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        ll.done(),
    );
    let mut tables = sample_tables();
    tables.push((b"GPOS", gpos_table));
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let parsed = Sfnt::new(&bytes).unwrap();
    let (diags, summary) = validate_sfnt(&parsed);
    assert!(
        diags.iter().any(|d| d.kind == Kind::WorkLimitExceeded),
        "{diags:?}"
    );
    let summary = summary.unwrap();
    assert!(!summary.complete());
    assert_eq!(summary.damage_count(), summary.locations.len());
    assert!(summary.limits.contains(&gpos::TAG));
    assert!(!summary.locations.values().flatten().any(|k| matches!(
        k,
        Kind::LayoutTableDiscarded { .. } | Kind::WorkLimitExceeded
    )));

    // Partial LookupList where both ordinary validation and partial-list scanning could emit
    // diagnostics at the same `(table, offset)`: verify every `(table, offset)` keeps distinct kinds.
    let mut partial_gpos = vec![0u8; 29];
    partial_gpos[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    partial_gpos[8..10].copy_from_slice(&10u16.to_be_bytes());
    partial_gpos[10..12].copy_from_slice(&20u16.to_be_bytes());
    partial_gpos[12..14].copy_from_slice(&11u16.to_be_bytes());
    partial_gpos[21..23].copy_from_slice(&1u16.to_be_bytes());
    partial_gpos[25..27].copy_from_slice(&1u16.to_be_bytes());
    partial_gpos[27..29].copy_from_slice(&0xffffu16.to_be_bytes());
    let mut partial_tables = sample_tables();
    partial_tables.push((b"GPOS", partial_gpos));
    partial_tables.sort_by_key(|(t, _)| **t);
    let partial_bytes = sfnt(&partial_tables);
    let partial_sfnt = Sfnt::new(&partial_bytes).unwrap();
    let (_, partial_summary) = validate_sfnt(&partial_sfnt);
    let partial_summary = partial_summary.unwrap();
    assert!(!partial_summary.complete());
    assert!(!partial_summary.unchecked.is_empty());
    assert_eq!(
        partial_summary.damage_count(),
        partial_summary.locations.len()
    );
    for reasons in partial_summary.locations.values() {
        let mut uniq = reasons.clone();
        uniq.dedup();
        assert_eq!(uniq.len(), reasons.len(), "duplicate kinds in {reasons:?}");
    }

    // Explicit `LayoutDamageSummary` default check.
    let empty = LayoutDamageSummary::default();
    assert!(empty.complete());
    assert_eq!(empty.damage_count(), 0);
}

#[test]
fn adr0157_i3_collection_and_single_face_damage_indices() {
    // Healthy single sfnt without layout tables -> layout_damage empty, total None.
    let plain_bytes = sample_font();
    let plain = validate_unwrapped(&plain_bytes);
    assert!(!plain.has_errors());
    assert_eq!(plain.error_count(), 0);
    assert_eq!(plain.warning_count(), 0);
    assert!(plain.layout_damage.is_empty());
    assert_eq!(plain.total_layout_damage, None);

    // Healthy single sfnt with layout table -> 1 summary with font: None, total None.
    let mut layout_tables = sample_tables();
    layout_tables.push((b"GSUB", valid_gsub_table()));
    layout_tables.sort_by_key(|(t, _)| **t);
    let layout_bytes = sfnt(&layout_tables);
    let single_layout = validate_unwrapped(&layout_bytes);
    assert!(!single_layout.has_errors());
    assert_eq!(single_layout.layout_damage.len(), 1);
    assert_eq!(single_layout.layout_damage[0].font, None);
    assert!(single_layout.layout_damage[0].summary.complete());
    assert_eq!(single_layout.total_layout_damage, None);

    // Single sfnt error -> font: None.
    let truncated = validate_unwrapped(&[0, 1, 0, 0, 0, 1, 0, 16, 0, 0]);
    assert!(truncated.has_errors());
    assert_eq!(truncated.error_count(), 1);
    assert_eq!(truncated.diagnostics.len(), 1);
    assert_eq!(truncated.diagnostics[0].font, None);
    assert_eq!(truncated.total_layout_damage, None);

    // TTC with 3 faces: face 0 no layout, face 1 GSUB with damage, face 2 GSUB valid.
    let mut damaged_tables = sample_tables();
    damaged_tables.push((b"GSUB", vec![0, 1, 0, 0, 0, 255, 0, 0, 0, 0]));
    damaged_tables.sort_by_key(|(t, _)| **t);
    let ttc_bytes = ttc(
        false,
        &[
            sample_tables(),
            damaged_tables.clone(),
            layout_tables.clone(),
        ],
    );
    let ttc_res = validate_unwrapped(&ttc_bytes);
    assert!(ttc_res.has_errors());
    assert!(
        ttc_res.diagnostics.iter().all(|d| d.font == Some(1)),
        "{:?}",
        ttc_res.diagnostics
    );
    assert_eq!(ttc_res.layout_damage.len(), 2);
    assert_eq!(ttc_res.layout_damage[0].font, Some(1));
    assert_eq!(ttc_res.layout_damage[1].font, Some(2));
    assert_eq!(
        ttc_res.total_layout_damage,
        Some(CollectionLayoutDamage {
            face_count: 2,
            damage_count: 1,
            complete: false,
        })
    );

    // TTC with 2 faces both having GSUB.
    let ttc_two = ttc(true, &[layout_tables.clone(), layout_tables.clone()]);
    let ttc_two_res = validate_unwrapped(&ttc_two);
    assert!(!ttc_two_res.has_errors());
    assert_eq!(ttc_two_res.layout_damage.len(), 2);
    assert_eq!(ttc_two_res.layout_damage[0].font, Some(0));
    assert_eq!(ttc_two_res.layout_damage[1].font, Some(1));
    assert_eq!(
        ttc_two_res.total_layout_damage,
        Some(CollectionLayoutDamage {
            face_count: 2,
            damage_count: 0,
            complete: true,
        })
    );

    // TTC with no layout tables -> total_layout_damage is None.
    let ttc_plain = ttc(false, &[sample_tables(), sample_tables()]);
    let ttc_plain_res = validate_unwrapped(&ttc_plain);
    assert!(ttc_plain_res.layout_damage.is_empty());
    assert_eq!(ttc_plain_res.total_layout_damage, None);

    // TTC with broken header -> ttcf diagnostic has font: None, valid face has Some(0).
    let mut bad_ttc = ttc(false, &[layout_tables.clone(), sample_tables()]);
    bad_ttc[16..20].copy_from_slice(&0xffff_ffffu32.to_be_bytes());
    let bad_ttc_res = validate_unwrapped(&bad_ttc);
    assert!(
        bad_ttc_res
            .diagnostics
            .iter()
            .any(|d| d.font.is_none() && d.diagnostic.table == Tag::new(b"ttcf"))
    );
    assert_eq!(bad_ttc_res.layout_damage.len(), 1);
    assert_eq!(bad_ttc_res.layout_damage[0].font, Some(0));

    // dfont with 2 faces having layout tables.
    let face_damaged = sfnt(&damaged_tables);
    let face_ok = sfnt(&layout_tables);
    let dfont_bytes = dfont(&[(b"sfnt", vec![(1, face_damaged), (2, face_ok)])]);
    let dfont_res = validate_unwrapped(&dfont_bytes);
    assert!(dfont_res.has_errors());
    assert_eq!(dfont_res.layout_damage.len(), 2);
    assert_eq!(dfont_res.layout_damage[0].font, Some(0));
    assert_eq!(dfont_res.layout_damage[1].font, Some(1));
    assert_eq!(
        dfont_res.total_layout_damage,
        Some(CollectionLayoutDamage {
            face_count: 2,
            damage_count: 1,
            complete: false,
        })
    );

    // Type-check public field/struct types explicitly.
    let _: fn(&FileValidation) -> bool = FileValidation::has_errors;
    let _: fn(&[FontDiagnostic], &[FaceLayoutDamage]) = |_, _| {};
    let _ = gsub::TAG;
}
