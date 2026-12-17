//! Root ADR 0238: `SingleSubst` formats 1 and 3 and `SinglePos` formats 1
//! and 3 discard the layout table when `coverage` is null, out of bounds,
//! truncated, or has a format outside `1..=4`, matching HarfBuzz 15.1.0's
//! `get_population() >> 1` budget check.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_read::layout::sanitize::{Admission, assess};
use sofel_read::{gpos, gsub};

const CRASH_FONT: &[u8] =
    include_bytes!("../../sofel-shape/tests/fuzz-inputs/adr0238-single-subst-null-coverage.bin");

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_u24(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes()[1..]);
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

/// Coverage format 1 (16-bit glyph array).
fn cov_format1(glyphs: &[u16]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 1);
    push_u16(&mut out, glyphs.len() as u16);
    for &g in glyphs {
        push_u16(&mut out, g);
    }
    out
}

/// Coverage format 2 (16-bit range records).
fn cov_format2(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 2);
    push_u16(&mut out, ranges.len() as u16);
    for &(first, last, start) in ranges {
        push_u16(&mut out, first);
        push_u16(&mut out, last);
        push_u16(&mut out, start);
    }
    out
}

/// Coverage format 3 (24-bit glyph array).
fn cov_format3(glyphs: &[u32]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 3);
    push_u24(&mut out, glyphs.len() as u32);
    for &g in glyphs {
        push_u24(&mut out, g);
    }
    out
}

/// Coverage format 4 (24-bit range records).
fn cov_format4(ranges: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 4);
    push_u24(&mut out, ranges.len() as u32);
    for &(first, last, start) in ranges {
        push_u24(&mut out, first);
        push_u24(&mut out, last);
        push_u24(&mut out, start);
    }
    out
}

/// Wraps a single subtable of lookup type `ty` into a minimal version 1.0
/// layout table with empty ScriptList and FeatureList.
fn wrap_layout(ty: u16, subtable: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    // Header (10 bytes): version 1.0, ScriptList=10, FeatureList=12, LookupList=14.
    push_u32(&mut out, 0x0001_0000);
    push_u16(&mut out, 10);
    push_u16(&mut out, 12);
    push_u16(&mut out, 14);
    // ScriptList (2 bytes) + FeatureList (2 bytes).
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    // LookupList (4 bytes): count=1, lookup[0]=4.
    push_u16(&mut out, 1);
    push_u16(&mut out, 4);
    // Lookup (8 bytes): ty, flag=0, subTableCount=1, subtable[0]=8.
    push_u16(&mut out, ty);
    push_u16(&mut out, 0);
    push_u16(&mut out, 1);
    push_u16(&mut out, 8);
    out.extend_from_slice(subtable);
    out
}

/// Wraps `subtable` inside an Extension (type 7 for GSUB, 9 for GPOS) lookup.
fn wrap_extension(ext_ty: u16, inner_ty: u16, subtable: &[u8]) -> Vec<u8> {
    let mut ext = Vec::new();
    push_u16(&mut ext, 1);
    push_u16(&mut ext, inner_ty);
    push_u32(&mut ext, 8);
    ext.extend_from_slice(subtable);
    wrap_layout(ext_ty, &ext)
}

/// Wraps `subtable` into a version 1.2 layout table whose narrow LookupList
/// holds the subtable and whose wide `lookupList2` is an empty valid LookupList.
fn wrap_v1_2_with_fallback_wide_list(ty: u16, subtable: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    // Header (26 bytes): version 1.2.
    push_u32(&mut out, 0x0001_0002);
    push_u16(&mut out, 26); // ScriptList
    push_u16(&mut out, 28); // FeatureList
    push_u16(&mut out, 30); // LookupList (narrow)
    push_u32(&mut out, 0); // FeatureVariations
    push_u32(&mut out, 0); // scriptList2
    push_u32(&mut out, 0); // featureList2
    let wide_lookup_off = 30 + 4 + 8 + subtable.len();
    push_u32(&mut out, wide_lookup_off as u32); // lookupList2
    // ScriptList (2 bytes) + FeatureList (2 bytes).
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    // Narrow LookupList (4 bytes) + Lookup (8 bytes) + subtable.
    push_u16(&mut out, 1);
    push_u16(&mut out, 4);
    push_u16(&mut out, ty);
    push_u16(&mut out, 0);
    push_u16(&mut out, 1);
    push_u16(&mut out, 8);
    out.extend_from_slice(subtable);
    // Wide empty LookupList (2 bytes).
    push_u16(&mut out, 0);
    out
}

#[derive(Clone, Copy)]
enum CovTarget<'a> {
    Null,
    Oob,
    Bytes(&'a [u8]),
}

fn push_cov_offset(out: &mut Vec<u8>, wide: bool, header_len: u32, cov: CovTarget<'_>) {
    let cov_off = match cov {
        CovTarget::Null => 0u32,
        CovTarget::Oob => 0xFFFFu32,
        CovTarget::Bytes(_) => header_len,
    };
    if wide {
        push_u32(out, cov_off);
    } else {
        push_u16(out, cov_off as u16);
    }
}

fn single_subst_delta(format: u16, cov: CovTarget<'_>) -> Vec<u8> {
    assert!(matches!(format, 1 | 3));
    let wide = format == 3;
    let header_len: u32 = if wide { 9 } else { 6 };
    let mut out = Vec::new();
    push_u16(&mut out, format);
    push_cov_offset(&mut out, wide, header_len, cov);
    if wide {
        push_u24(&mut out, 1); // deltaGlyphID
    } else {
        push_u16(&mut out, 1); // deltaGlyphID
    }
    if let CovTarget::Bytes(b) = cov {
        out.extend_from_slice(b);
    }
    out
}

fn single_pos_single(format: u16, value_format: u16, cov: CovTarget<'_>) -> Vec<u8> {
    assert!(matches!(format, 1 | 3));
    let wide = format == 3;
    let vf_values = (value_format & 0xFF).count_ones();
    let header_len = if wide { 8 } else { 6 } + vf_values * 2;
    let mut out = Vec::new();
    push_u16(&mut out, format);
    push_cov_offset(&mut out, wide, header_len, cov);
    push_u16(&mut out, value_format);
    for _ in 0..vf_values {
        push_u16(&mut out, 10);
    }
    if let CovTarget::Bytes(b) = cov {
        out.extend_from_slice(b);
    }
    out
}

fn single_subst_list(format: u16, cov: CovTarget<'_>) -> Vec<u8> {
    assert!(matches!(format, 2 | 4));
    let wide = format == 4;
    let header_len: u32 = if wide { 9 } else { 6 };
    let mut out = Vec::new();
    push_u16(&mut out, format);
    push_cov_offset(&mut out, wide, header_len, cov);
    if wide {
        push_u24(&mut out, 0); // glyphCount
    } else {
        push_u16(&mut out, 0); // glyphCount
    }
    if let CovTarget::Bytes(b) = cov {
        out.extend_from_slice(b);
    }
    out
}

fn single_pos_array(format: u16, cov: CovTarget<'_>) -> Vec<u8> {
    assert!(matches!(format, 2 | 4));
    let wide = format == 4;
    let header_len: u32 = if wide { 11 } else { 8 };
    let mut out = Vec::new();
    push_u16(&mut out, format);
    push_cov_offset(&mut out, wide, header_len, cov);
    push_u16(&mut out, 0); // valueFormat
    if wide {
        push_u24(&mut out, 0); // valueCount
    } else {
        push_u16(&mut out, 0); // valueCount
    }
    if let CovTarget::Bytes(b) = cov {
        out.extend_from_slice(b);
    }
    out
}

#[test]
fn adr0238_i1_i2_single_coverage_population_budget() {
    let cov_fmt0 = [0u8, 0, 0, 0];
    let cov_fmt5 = [0u8, 5, 0, 0];
    let cov_trunc = [0u8, 1, 0, 4];

    // I1: SingleSubst formats 1 and 3 reject null, OOB, truncated, and non-1..=4 Coverage.
    for fmt in [1u16, 3] {
        for (name, target) in [
            ("null", CovTarget::Null),
            ("oob", CovTarget::Oob),
            ("fmt0", CovTarget::Bytes(&cov_fmt0)),
            ("fmt5", CovTarget::Bytes(&cov_fmt5)),
            ("trunc", CovTarget::Bytes(&cov_trunc)),
        ] {
            let sub = single_subst_delta(fmt, target);
            let table = wrap_layout(gsub::SINGLE, &sub);
            assert_eq!(
                assess(gsub::TAG, Some(&table)),
                Admission::Discarded,
                "SingleSubst format {fmt} {name}"
            );
            let ext_table = wrap_extension(gsub::EXTENSION, gsub::SINGLE, &sub);
            assert_eq!(
                assess(gsub::TAG, Some(&ext_table)),
                Admission::Discarded,
                "Extension SingleSubst format {fmt} {name}"
            );
        }
    }

    // I1: GSUB version 1.2 cannot rescue an invalid narrow SingleSubst via lookupList2.
    let v1_2 =
        wrap_v1_2_with_fallback_wide_list(gsub::SINGLE, &single_subst_delta(1, CovTarget::Null));
    assert_eq!(assess(gsub::TAG, Some(&v1_2)), Admission::Discarded);

    // I1: GSUB of crash-4fcea902 is discarded.
    let crash_sfnt = sofel_read::sfnt::Sfnt::new(CRASH_FONT).unwrap();
    let crash_gsub = crash_sfnt.table(gsub::TAG).unwrap();
    assert_eq!(assess(gsub::TAG, Some(crash_gsub)), Admission::Discarded);

    // I1: SinglePos formats 1 and 3 reject null, OOB, truncated, and non-1..=4 Coverage.
    for fmt in [1u16, 3] {
        for vf in [0u16, 0x0004] {
            for (name, target) in [
                ("null", CovTarget::Null),
                ("oob", CovTarget::Oob),
                ("fmt0", CovTarget::Bytes(&cov_fmt0)),
                ("fmt5", CovTarget::Bytes(&cov_fmt5)),
                ("trunc", CovTarget::Bytes(&cov_trunc)),
            ] {
                let sub = single_pos_single(fmt, vf, target);
                let table = wrap_layout(gpos::SINGLE, &sub);
                assert_eq!(
                    assess(gpos::TAG, Some(&table)),
                    Admission::Discarded,
                    "SinglePos format {fmt} vf={vf:#x} {name}"
                );
                let ext_table = wrap_extension(gpos::EXTENSION, gpos::SINGLE, &sub);
                assert_eq!(
                    assess(gpos::TAG, Some(&ext_table)),
                    Admission::Discarded,
                    "Extension SinglePos format {fmt} vf={vf:#x} {name}"
                );
            }
        }
    }

    // I2: Valid Coverage formats 1..=4 within budget are accepted.
    let c1 = cov_format1(&[1, 3, 5]);
    let c2 = cov_format2(&[(1, 100, 0)]);
    let c3 = cov_format3(&[1, 70_000]);
    let c4 = cov_format4(&[(1, 10, 0), (70_000, 70_050, 10)]);
    let empty_c1 = cov_format1(&[]);
    let empty_c2 = cov_format2(&[]);
    let inverted_c2 = cov_format2(&[(10, 5, 0)]);
    for (cname, cov) in [
        ("fmt1", c1.as_slice()),
        ("fmt2", c2.as_slice()),
        ("fmt3", c3.as_slice()),
        ("fmt4", c4.as_slice()),
        ("empty1", empty_c1.as_slice()),
        ("empty2", empty_c2.as_slice()),
        ("inverted2", inverted_c2.as_slice()),
    ] {
        for fmt in [1u16, 3] {
            let gsub_tbl = wrap_layout(
                gsub::SINGLE,
                &single_subst_delta(fmt, CovTarget::Bytes(cov)),
            );
            assert_eq!(
                assess(gsub::TAG, Some(&gsub_tbl)),
                Admission::Accepted,
                "SingleSubst format {fmt} valid {cname}"
            );
            let gpos_tbl = wrap_layout(
                gpos::SINGLE,
                &single_pos_single(fmt, 0x0004, CovTarget::Bytes(cov)),
            );
            assert_eq!(
                assess(gpos::TAG, Some(&gpos_tbl)),
                Admission::Accepted,
                "SinglePos format {fmt} valid {cname}"
            );
        }
    }

    // I2: Valid format 2 Coverage whose half population exceeds budget (16384) is discarded.
    let huge_c2 = cov_format2(&[(0, 40_000, 0)]);
    assert_eq!(
        assess(
            gsub::TAG,
            Some(&wrap_layout(
                gsub::SINGLE,
                &single_subst_delta(1, CovTarget::Bytes(&huge_c2))
            ))
        ),
        Admission::Discarded
    );
    assert_eq!(
        assess(
            gpos::TAG,
            Some(&wrap_layout(
                gpos::SINGLE,
                &single_pos_single(1, 0x0004, CovTarget::Bytes(&huge_c2))
            ))
        ),
        Admission::Discarded
    );

    // I2: Subtables without get_population() >> 1 stay accepted even with null or format-5 Coverage.
    for fmt in [2u16, 4] {
        for (name, target) in [
            ("null", CovTarget::Null),
            ("fmt5", CovTarget::Bytes(&cov_fmt5)),
        ] {
            let gsub_tbl = wrap_layout(gsub::SINGLE, &single_subst_list(fmt, target));
            assert_eq!(
                assess(gsub::TAG, Some(&gsub_tbl)),
                Admission::Accepted,
                "SingleSubst format {fmt} {name}"
            );
        }
        for (name, target) in [
            ("null", CovTarget::Null),
            ("fmt5", CovTarget::Bytes(&cov_fmt5)),
        ] {
            let gpos_tbl = wrap_layout(gpos::SINGLE, &single_pos_array(fmt, target));
            assert_eq!(
                assess(gpos::TAG, Some(&gpos_tbl)),
                Admission::Accepted,
                "SinglePos format {fmt} {name}"
            );
        }
    }
    // MultipleSubst format 1 with null Coverage stays accepted.
    let multiple_null = [0u8, 1, 0, 0, 0, 0];
    assert_eq!(
        assess(
            gsub::TAG,
            Some(&wrap_layout(gsub::MULTIPLE, &multiple_null))
        ),
        Admission::Accepted
    );
}
