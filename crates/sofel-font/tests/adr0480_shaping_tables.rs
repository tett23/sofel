//! Integration tests for root ADR 0480 (I3):
//! Single-pass `Font::shaping_tables` preserves first-match SFNT semantics
//! on unsorted directories, duplicate out-of-bounds records, and rejected tables.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{Buf, feature_list, gsubgpos, lookup_list, script_list, sfnt};
use sofel_font::Font;
use sofel_font::read::{Tag, gdef, gpos, gsub};

fn minimal_gdef() -> Vec<u8> {
    Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .done()
}

fn minimal_layout() -> Vec<u8> {
    gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        lookup_list(vec![], false),
    )
}

#[test]
fn adr0480_i3_single_pass_shaping_tables_unsorted_and_duplicate_oob() {
    let gdef_bytes = minimal_gdef();
    let gsub_bytes = minimal_layout();
    let gpos_bytes = minimal_layout();

    let mut base_sorted = build::sample_tables_with_glyf();
    base_sorted.push((b"GDEF", gdef_bytes.clone()));
    base_sorted.push((b"GSUB", gsub_bytes.clone()));
    base_sorted.push((b"GPOS", gpos_bytes.clone()));
    base_sorted.sort_by_key(|(t, _)| **t);

    let mut reversed = base_sorted.clone();
    reversed.reverse();

    let sorted_sfnt = sfnt(&base_sorted);
    let rev_sfnt = sfnt(&reversed);
    let f_sorted = Font::new(&sorted_sfnt, 0).unwrap();
    let f_rev = Font::new(&rev_sfnt, 0).unwrap();

    let st_sorted = f_sorted.shaping_tables();
    let st_rev = f_rev.shaping_tables();
    assert_eq!(st_sorted.gdef(), Some(gdef_bytes.as_slice()));
    assert_eq!(st_sorted.gsub(), Some(gsub_bytes.as_slice()));
    assert_eq!(st_sorted.gpos(), Some(gpos_bytes.as_slice()));
    assert_eq!(st_rev.gdef(), st_sorted.gdef());
    assert_eq!(st_rev.gsub(), st_sorted.gsub());
    assert_eq!(st_rev.gpos(), st_sorted.gpos());

    // Duplicate `GSUB` record where the FIRST record has an out-of-bounds offset
    // and the SECOND record is valid: `shaping_tables()` must match
    // `shaping_table(gsub::TAG)` (first-match semantics -> None).
    let mut dup_bytes = sorted_sfnt.clone();
    let record_count = u16::from_be_bytes([dup_bytes[4], dup_bytes[5]]) as usize;
    let gsub_i = (0..record_count)
        .find(|&i| {
            let off = 12 + i * 16;
            &dup_bytes[off..off + 4] == b"GSUB"
        })
        .unwrap();
    let gpos_i = (0..record_count)
        .find(|&i| {
            let off = 12 + i * 16;
            &dup_bytes[off..off + 4] == b"GPOS"
        })
        .unwrap();
    let (first_off, second_off) = if gsub_i < gpos_i {
        (12 + gsub_i * 16, 12 + gpos_i * 16)
    } else {
        (12 + gpos_i * 16, 12 + gsub_i * 16)
    };
    let saved_gsub: [u8; 16] = dup_bytes[12 + gsub_i * 16..12 + gsub_i * 16 + 16]
        .try_into()
        .unwrap();
    // Place valid GSUB in the second slot and an OOB GSUB in the first slot;
    // first-match semantics must return None identical to `shaping_table`.
    dup_bytes[second_off..second_off + 16].copy_from_slice(&saved_gsub);
    dup_bytes[first_off..first_off + 16].copy_from_slice(&saved_gsub);
    let oob = (dup_bytes.len() as u32 + 128).to_be_bytes();
    dup_bytes[first_off + 8..first_off + 12].copy_from_slice(&oob);

    let f_dup = Font::new(&dup_bytes, 0).unwrap();
    let st_dup = f_dup.shaping_tables();
    assert_eq!(st_dup.gsub(), f_dup.shaping_table(gsub::TAG));
    assert_eq!(st_dup.gsub(), None);
    assert_eq!(st_dup.gdef(), f_dup.shaping_table(gdef::TAG));
    assert_eq!(st_dup.gpos(), f_dup.shaping_table(gpos::TAG));

    // Invalid GDEF (truncated 4 bytes) is rejected by sanitize -> None.
    let mut bad_gdef = build::sample_tables_with_glyf();
    bad_gdef.push((b"GDEF", vec![0, 1, 0, 0]));
    bad_gdef.push((b"GSUB", gsub_bytes));
    let bad_sfnt = sfnt(&bad_gdef);
    let f_bad = Font::new(&bad_sfnt, 0).unwrap();
    let st_bad = f_bad.shaping_tables();
    assert_eq!(st_bad.gdef(), None);
    assert!(st_bad.gsub().is_some());
    let _ = Tag::new(b"GDEF");
}
