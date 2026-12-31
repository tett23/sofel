//! Integration tests for ADR 0426 I4:
//! Direct header, bounds, and budget validation in `sanitize::assess` across
//! GSUB types 1..=8 and GPOS types 1..=9 (16-bit, 24-bit, and extension).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_read::Tag;
use sofel_read::layout::sanitize::{Admission, assess};

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_u24(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes()[1..]);
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn cov_fmt1(glyphs: &[u16]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 1);
    push_u16(&mut out, glyphs.len() as u16);
    for &g in glyphs {
        push_u16(&mut out, g);
    }
    out
}

fn cov_fmt2(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 2);
    push_u16(&mut out, ranges.len() as u16);
    for &(a, b, s) in ranges {
        push_u16(&mut out, a);
        push_u16(&mut out, b);
        push_u16(&mut out, s);
    }
    out
}

fn cov_fmt3(glyphs: &[u32]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 3);
    push_u24(&mut out, glyphs.len() as u32);
    for &g in glyphs {
        push_u24(&mut out, g);
    }
    out
}

fn cov_fmt4(ranges: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 4);
    push_u24(&mut out, ranges.len() as u32);
    for &(a, b, s) in ranges {
        push_u24(&mut out, a);
        push_u24(&mut out, b);
        push_u24(&mut out, s);
    }
    out
}

fn class_fmt1(start: u16, classes: &[u16]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 1);
    push_u16(&mut out, start);
    push_u16(&mut out, classes.len() as u16);
    for &c in classes {
        push_u16(&mut out, c);
    }
    out
}

fn class_fmt2(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 2);
    push_u16(&mut out, ranges.len() as u16);
    for &(a, b, c) in ranges {
        push_u16(&mut out, a);
        push_u16(&mut out, b);
        push_u16(&mut out, c);
    }
    out
}

fn wrap_layout(ty: u16, subtable: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u32(&mut out, 0x0001_0000);
    push_u16(&mut out, 10);
    push_u16(&mut out, 12);
    push_u16(&mut out, 14);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, 1);
    push_u16(&mut out, 4);
    push_u16(&mut out, ty);
    push_u16(&mut out, 0);
    push_u16(&mut out, 1);
    push_u16(&mut out, 8);
    out.extend_from_slice(subtable);
    out
}

fn wrap_ext(ext_ty: u16, inner_ty: u16, subtable: &[u8]) -> Vec<u8> {
    let mut ext = Vec::new();
    push_u16(&mut ext, 1);
    push_u16(&mut ext, inner_ty);
    push_u32(&mut ext, 8);
    ext.extend_from_slice(subtable);
    wrap_layout(ext_ty, &ext)
}

#[test]
fn adr0426_i4_gsub_all_types_valid_truncated_and_unknown_format() {
    let gsub = Tag::new(b"GSUB");

    // Type 1 format 1 & 2 & 3 & 4
    let mut s1_1 = vec![0, 1, 0, 6, 0, 1];
    s1_1.extend(cov_fmt1(&[1, 2]));
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &s1_1))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &s1_1[..s1_1.len() - 1]))),
        Admission::Discarded
    );

    let mut s1_3 = vec![0, 3, 0, 0, 0, 9, 0, 0, 1];
    s1_3.extend(cov_fmt3(&[1, 2]));
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &s1_3))),
        Admission::Accepted
    );

    let mut s1_2 = vec![0, 2, 0, 8, 0, 1, 0, 9];
    s1_2.extend(cov_fmt2(&[(1, 1, 0)]));
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &s1_2))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &s1_2[..s1_2.len() - 1]))),
        Admission::Discarded
    );

    // Type 2 Multiple & Type 3 Alternate (format 1 and 2)
    for ty in [2u16, 3] {
        // format 1: cov at 8, seq/alt at 14
        let mut sub = vec![0, 1, 0, 8, 0, 1, 0, 14];
        sub.extend(cov_fmt1(&[1]));
        // Sequence/AlternateSet: count=1, glyph=2 (4 bytes)
        sub.extend([0, 1, 0, 2]);
        assert_eq!(
            assess(gsub, Some(&wrap_layout(ty, &sub))),
            Admission::Accepted
        );
        assert_eq!(
            assess(gsub, Some(&wrap_layout(ty, &sub[..sub.len() - 1]))),
            Admission::Discarded
        );

        // format 2: cov(4 bytes at 2) -> off 11, count(3) = 1, off(3) = 17
        let mut sub2 = vec![0, 2, 0, 0, 0, 12, 0, 0, 1, 0, 0, 18];
        sub2.extend(cov_fmt4(&[(1, 1, 0)]));
        // 3-byte glyph id
        sub2.extend([0, 1, 0, 0, 2]);
        assert_eq!(
            assess(gsub, Some(&wrap_ext(7, ty, &sub2))),
            Admission::Accepted
        );
    }

    // Type 4 Ligature format 1
    let mut lig = vec![0, 1, 0, 8, 0, 1, 0, 14]; // cov at 8 (6 bytes), ligSet at 14
    lig.extend(cov_fmt1(&[1]));
    lig.extend([0, 1, 0, 4]); // LigatureSet: count=1, lig[0]=4
    lig.extend([0, 9, 0, 2, 0, 2]); // Ligature: glyph=9, compCount=2, comp=[2]
    assert_eq!(
        assess(gsub, Some(&wrap_layout(4, &lig))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(4, &lig[..lig.len() - 1]))),
        Admission::Discarded
    );

    // Type 5 Context format 1, 2, 3
    // Format 1: cov at 8, count=1, ruleSet at 14
    let mut ctx1 = vec![0, 1, 0, 8, 0, 1, 0, 14];
    ctx1.extend(cov_fmt1(&[1]));
    ctx1.extend([0, 1, 0, 4]); // RuleSet: count=1, rule[0]=4
    ctx1.extend([0, 2, 0, 1, 0, 2, 0, 0, 0, 0]); // Rule: glyphCount=2, lookupCount=1, in=[2], rec=(0,0)
    assert_eq!(
        assess(gsub, Some(&wrap_layout(5, &ctx1))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(5, &ctx1[..ctx1.len() - 1]))),
        Admission::Discarded
    );

    // Format 2: cov at 10, classDef at 16, count=1, ruleSet at 24
    let mut ctx2 = vec![0, 2, 0, 10, 0, 16, 0, 1, 0, 24];
    ctx2.extend(cov_fmt1(&[1])); // 6 bytes (10..16)
    ctx2.extend(class_fmt1(1, &[1])); // 8 bytes (16..24)
    ctx2.extend([0, 1, 0, 4, 0, 1, 0, 0]); // RuleSet + empty Rule
    assert_eq!(
        assess(gsub, Some(&wrap_layout(5, &ctx2))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(5, &ctx2[..ctx2.len() - 1]))),
        Admission::Discarded
    );

    // Format 3: glyphCount=1, lookupCount=1, cov0 at 12, rec=(0,0)
    let mut ctx3 = vec![0, 3, 0, 1, 0, 1, 0, 12, 0, 0, 0, 0];
    ctx3.extend(cov_fmt1(&[1]));
    assert_eq!(
        assess(gsub, Some(&wrap_layout(5, &ctx3))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(5, &ctx3[..ctx3.len() - 1]))),
        Admission::Discarded
    );
    // Format 3 with glyphCount=0 must fail InvalidValue
    let ctx3_zero = vec![0, 3, 0, 0, 0, 0];
    assert_eq!(
        assess(gsub, Some(&wrap_layout(5, &ctx3_zero))),
        Admission::Discarded
    );

    // Type 6 ChainContext format 1, 2, 3
    let mut ch1 = vec![0, 1, 0, 8, 0, 1, 0, 14];
    ch1.extend(cov_fmt1(&[1]));
    ch1.extend([0, 1, 0, 4]);
    ch1.extend([0, 1, 0, 2, 0, 2, 0, 3, 0, 1, 0, 4, 0, 1, 0, 0, 0, 0]);
    assert_eq!(
        assess(gsub, Some(&wrap_layout(6, &ch1))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(6, &ch1[..ch1.len() - 1]))),
        Admission::Discarded
    );

    // Type 6 format 2: cov at 14, bt at 20, in at 28, la at 36, count=1 at 44
    let mut ch2 = vec![0, 2, 0, 14, 0, 20, 0, 28, 0, 36, 0, 1, 0, 44];
    ch2.extend(cov_fmt1(&[1])); // 6 bytes (14..20)
    ch2.extend(class_fmt1(1, &[1])); // 8 bytes (20..28)
    ch2.extend(class_fmt1(1, &[1])); // 8 bytes (28..36)
    ch2.extend(class_fmt1(1, &[1])); // 8 bytes (36..44)
    ch2.extend([0, 1, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(
        assess(gsub, Some(&wrap_layout(6, &ch2))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(6, &ch2[..ch2.len() - 1]))),
        Admission::Discarded
    );

    // Type 6 format 3: bt=1 (off 18), in=1 (off 24), la=1 (off 30), lookups=0
    let mut ch3 = vec![0, 3, 0, 1, 0, 18, 0, 1, 0, 24, 0, 1, 0, 30, 0, 0, 0, 0];
    // Wait: header size is 2 + 4 + 4 + 4 + 2 = 16 bytes! Fix offsets to 16, 22, 28:
    ch3.clear();
    ch3.extend([0, 3, 0, 1, 0, 16, 0, 1, 0, 22, 0, 1, 0, 28, 0, 0]);
    ch3.extend(cov_fmt1(&[1])); // 16..22
    ch3.extend(cov_fmt1(&[2])); // 22..28
    ch3.extend(cov_fmt1(&[3])); // 28..34
    assert_eq!(
        assess(gsub, Some(&wrap_layout(6, &ch3))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(6, &ch3[..ch3.len() - 1]))),
        Admission::Discarded
    );
    // Input count == 0 in format 3 must discard
    let ch3_zero_in = vec![0, 3, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        assess(gsub, Some(&wrap_layout(6, &ch3_zero_in))),
        Admission::Discarded
    );

    // Type 8 ReverseChainSingle format 1: cov at 14, bt=1 (off 20), la=1 (off 26), subCount=1, sub=[9]
    let mut rcs = vec![0, 1, 0, 14, 0, 1, 0, 20, 0, 1, 0, 26, 0, 1, 0, 9];
    // Wait: header is 2 + 2 + 2 + 2 + 2 + 2 + 2 + 2 = 16 bytes
    rcs.clear();
    rcs.extend([0, 1, 0, 16, 0, 1, 0, 22, 0, 1, 0, 28, 0, 1, 0, 9]);
    rcs.extend(cov_fmt1(&[1]));
    rcs.extend(cov_fmt1(&[2]));
    rcs.extend(cov_fmt1(&[3]));
    assert_eq!(
        assess(gsub, Some(&wrap_layout(8, &rcs))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub, Some(&wrap_layout(8, &rcs[..rcs.len() - 1]))),
        Admission::Discarded
    );

    // Unknown subtable format must be Accepted
    assert_eq!(
        assess(gsub, Some(&wrap_layout(4, &[0, 99]))),
        Admission::Accepted
    );
}

#[test]
fn adr0426_i4_gpos_all_types_valid_truncated_and_unknown_format() {
    let gpos = Tag::new(b"GPOS");

    // Type 1 format 1 & 2
    let mut p1_1 = vec![0, 1, 0, 8, 0, 4, 0, 10]; // cov at 8, vf=0x0004 (2 bytes)
    p1_1.extend(cov_fmt1(&[1, 2]));
    assert_eq!(
        assess(gpos, Some(&wrap_layout(1, &p1_1))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gpos, Some(&wrap_layout(1, &p1_1[..p1_1.len() - 1]))),
        Admission::Discarded
    );

    let mut p1_2 = vec![0, 2, 0, 10, 0, 4, 0, 1, 0, 50];
    p1_2.extend(cov_fmt1(&[1]));
    assert_eq!(
        assess(gpos, Some(&wrap_layout(1, &p1_2))),
        Admission::Accepted
    );

    // Type 2 format 2 PairClasses
    let mut p2_2 = vec![
        0, 2, 0, 18, 0, 4, 0, 0, 0, 24, 0, 32, 0, 1, 0, 1, 0, 10, // 18 bytes
    ];
    p2_2.extend(cov_fmt1(&[1])); // 18..24
    p2_2.extend(class_fmt1(1, &[0])); // 24..32
    p2_2.extend(class_fmt2(&[(1, 1, 0)])); // 32..42
    assert_eq!(
        assess(gpos, Some(&wrap_layout(2, &p2_2))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gpos, Some(&wrap_layout(2, &p2_2[..p2_2.len() - 1]))),
        Admission::Discarded
    );

    // Type 3 Cursive format 1
    let mut p3 = vec![0, 1, 0, 10, 0, 1, 0, 0, 0, 0];
    p3.extend(cov_fmt1(&[1]));
    assert_eq!(
        assess(gpos, Some(&wrap_layout(3, &p3))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gpos, Some(&wrap_layout(3, &p3[..p3.len() - 1]))),
        Admission::Discarded
    );

    // Type 4 MarkBase format 1 (with Anchor format 3 + Device)
    let mut p4 = vec![
        0, 1, 0, 12, 0, 18, 0, 1, 0, 24, 0, 36, // 12 bytes
    ];
    p4.extend(cov_fmt1(&[1])); // 12..18
    p4.extend(cov_fmt1(&[2])); // 18..24
    // MarkArray at 24 (12 bytes): count=1, class=0, anchorOff=6 -> Anchor fmt3 at 30?
    // Anchor fmt3 = 10 bytes + Device(8 bytes), let's use Anchor fmt1 (6 bytes) at offset 6:
    p4.extend([0, 1, 0, 0, 0, 6, 0, 1, 0, 10, 0, 20]); // 24..36
    // AnchorMatrix at 36: rows=1, cols=1, off=0
    p4.extend([0, 1, 0, 0]);
    assert_eq!(
        assess(gpos, Some(&wrap_layout(4, &p4))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gpos, Some(&wrap_layout(4, &p4[..p4.len() - 1]))),
        Admission::Discarded
    );

    // Type 5 MarkLig format 1
    let mut p5 = vec![0, 1, 0, 12, 0, 18, 0, 1, 0, 24, 0, 30];
    p5.extend(cov_fmt1(&[1])); // 12..18
    p5.extend(cov_fmt1(&[2])); // 18..24
    p5.extend([0, 1, 0, 0, 0, 0]); // MarkArray: 1 record, null anchor? Wait: anchor offset cannot be 0!
    // Put Anchor fmt1 after MarkArray: wait let's put MarkArray at 36 instead
    p5.clear();
    p5.extend([0, 1, 0, 12, 0, 18, 0, 1, 0, 24, 0, 36]);
    p5.extend(cov_fmt1(&[1])); // 12..18
    p5.extend(cov_fmt1(&[2])); // 18..24
    p5.extend([0, 1, 0, 0, 0, 6, 0, 1, 0, 10, 0, 20]); // 24..36
    // LigatureArray at 36: count=1, attach[0]=4 -> LigatureAttach: rows=1, off[0]=0
    p5.extend([0, 1, 0, 4, 0, 1, 0, 0]);
    assert_eq!(
        assess(gpos, Some(&wrap_layout(5, &p5))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gpos, Some(&wrap_layout(5, &p5[..p5.len() - 1]))),
        Admission::Discarded
    );

    // Type 6 MarkMark format 1
    assert_eq!(
        assess(gpos, Some(&wrap_layout(6, &p4))),
        Admission::Accepted
    );

    // Type 9 Extension wrapping Type 8 ChainContext format 3
    let mut ch3 = vec![0, 3, 0, 1, 0, 16, 0, 1, 0, 22, 0, 1, 0, 28, 0, 0];
    ch3.extend(cov_fmt1(&[1]));
    ch3.extend(cov_fmt1(&[2]));
    ch3.extend(cov_fmt1(&[3]));
    assert_eq!(
        assess(gpos, Some(&wrap_ext(9, 8, &ch3))),
        Admission::Accepted
    );

    // Unknown format
    assert_eq!(
        assess(gpos, Some(&wrap_layout(2, &[0, 99]))),
        Admission::Accepted
    );
}

#[test]
fn adr0426_i4_budget_boundary_and_single_coverage_population() {
    let gsub = Tag::new(b"GSUB");
    // SingleSubst format 1 with large population in format 2 coverage:
    // Budget starts at clamp(len * 64, 16384, 0x3fffffff).
    // For a small table (< 256 bytes), budget is 16384.
    // Header (10) + ScriptList (2) + FeatureList (2) + LookupList (4) + Lookup (8) = 26.
    // SingleSubst fmt 1 = 6 bytes, cov fmt 2 = 4 + 6 = 10 bytes.
    // Budget taken before SingleSubst:
    // 10 (header) + 0 (scripts) + 0 (features) + 2 (lookup_list.offsets) + 4 (lookup.offsets*2)
    // = 16. Remaining = 16384 - 16 = 16368.
    // Then single_coverage_budget takes (population >> 1) and lookups takes 6 (cov.records.len()).
    // If population >> 1 == 16361: 16368 - 16361 = 7; 7 - 6 = 1 > 0 -> Accepted!
    // If population >> 1 == 16362: 16368 - 16362 = 6; 6 - 6 = 0 -> Discarded!
    let mut sub_ok = vec![0, 1, 0, 6, 0, 1];
    // population = 32722 -> range (0..=32721) -> 32722 >> 1 = 16361.
    sub_ok.extend(cov_fmt2(&[(0, 32721, 0)]));
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &sub_ok))),
        Admission::Accepted
    );

    let mut sub_fail = vec![0, 1, 0, 6, 0, 1];
    // population = 32724 -> range (0..=32723) -> 32724 >> 1 = 16362.
    sub_fail.extend(cov_fmt2(&[(0, 32723, 0)]));
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &sub_fail))),
        Admission::Discarded
    );

    // Null coverage on SingleSubst format 1 must exhaust budget and discard
    let sub_null = vec![0, 1, 0, 0, 0, 1];
    assert_eq!(
        assess(gsub, Some(&wrap_layout(1, &sub_null))),
        Admission::Discarded
    );
}
