//! Integration tests for ADR 0447 I4:
//! - Coverage::get formats 1..=4 (count 0, 1, multiple, invalid reversed ranges).
//! - TableMemo high-collision coverage sanitization budget parity (> 256 coverages).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use sofel_read::{
    GlyphId, Tag,
    layout::Coverage,
    layout::sanitize::{Admission, assess},
};

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn push_u24(out: &mut Vec<u8>, v: u32) {
    let b = v.to_be_bytes();
    out.extend_from_slice(&[b[1], b[2], b[3]]);
}

fn coverage_fmt1(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    push_u16(&mut b, 1);
    push_u16(&mut b, glyphs.len() as u16);
    for &g in glyphs {
        push_u16(&mut b, g);
    }
    b
}

fn coverage_fmt2(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    push_u16(&mut b, 2);
    push_u16(&mut b, ranges.len() as u16);
    for &(first, last, start) in ranges {
        push_u16(&mut b, first);
        push_u16(&mut b, last);
        push_u16(&mut b, start);
    }
    b
}

fn coverage_fmt3(glyphs: &[u32]) -> Vec<u8> {
    let mut b = Vec::new();
    push_u16(&mut b, 3);
    push_u24(&mut b, glyphs.len() as u32);
    for &g in glyphs {
        push_u24(&mut b, g);
    }
    b
}

fn coverage_fmt4(ranges: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut b = Vec::new();
    push_u16(&mut b, 4);
    push_u24(&mut b, ranges.len() as u32);
    for &(first, last, start) in ranges {
        push_u24(&mut b, first);
        push_u24(&mut b, last);
        push_u24(&mut b, start);
    }
    b
}

#[test]
fn adr0447_i4_coverage_formats_edge_cases() {
    assert_eq!(Coverage::empty().get(GlyphId(0)), None);

    // Format 1: count 0, count 1, multiple (odd & even lengths).
    let c1_empty = coverage_fmt1(&[]);
    let cov = Coverage::new(&c1_empty).unwrap();
    assert_eq!(cov.get(GlyphId(0)), None);

    let c1_one = coverage_fmt1(&[42]);
    let cov = Coverage::new(&c1_one).unwrap();
    assert_eq!(cov.get(GlyphId(41)), None);
    assert_eq!(cov.get(GlyphId(42)), Some(0));
    assert_eq!(cov.get(GlyphId(43)), None);

    let glyphs1 = [3u16, 7, 12, 19, 25, 100, 512];
    let c1_many = coverage_fmt1(&glyphs1);
    let cov = Coverage::new(&c1_many).unwrap();
    for g in 0..=520u32 {
        let expected = glyphs1
            .iter()
            .position(|&x| u32::from(x) == g)
            .map(|i| i as u32);
        assert_eq!(cov.get(GlyphId(g)), expected, "format 1 mismatch at {g}");
    }

    // Format 2: count 0, count 1 (valid & reversed), multiple with reversed gap.
    let c2_empty = coverage_fmt2(&[]);
    let cov = Coverage::new(&c2_empty).unwrap();
    assert_eq!(cov.get(GlyphId(1)), None);

    let c2_one = coverage_fmt2(&[(10, 14, 5)]);
    let cov = Coverage::new(&c2_one).unwrap();
    for g in 8..=16u32 {
        let expected = (10..=14).contains(&g).then(|| 5 + (g - 10));
        assert_eq!(cov.get(GlyphId(g)), expected);
    }

    let c2_rev = coverage_fmt2(&[(20, 10, 0)]);
    let cov = Coverage::new(&c2_rev).unwrap();
    for g in 9..=21u32 {
        assert_eq!(cov.get(GlyphId(g)), None);
    }

    let ranges2 = [(2u16, 4u16, 0u16), (12, 9, 3), (20, 23, 3), (40, 40, 7)];
    let c2_many = coverage_fmt2(&ranges2);
    let cov = Coverage::new(&c2_many).unwrap();
    for g in 0..=45u32 {
        let expected = ranges2.iter().find_map(|&(f, l, s)| {
            (f <= l && g >= u32::from(f) && g <= u32::from(l))
                .then(|| u32::from(s) + (g - u32::from(f)))
        });
        assert_eq!(cov.get(GlyphId(g)), expected, "format 2 mismatch at {g}");
    }

    // Format 3: count 0, count 1, multiple including > 16-bit glyphs.
    let c3_empty = coverage_fmt3(&[]);
    assert_eq!(Coverage::new(&c3_empty).unwrap().get(GlyphId(0)), None);

    let c3_one = coverage_fmt3(&[0x01_2345]);
    let cov = Coverage::new(&c3_one).unwrap();
    assert_eq!(cov.get(GlyphId(0x01_2344)), None);
    assert_eq!(cov.get(GlyphId(0x01_2345)), Some(0));
    assert_eq!(cov.get(GlyphId(0x01_2346)), None);

    let glyphs3 = [1u32, 1000, 70_000, 100_005, 500_000, 999_999];
    let c3_many = coverage_fmt3(&glyphs3);
    let cov = Coverage::new(&c3_many).unwrap();
    for &probe in &[
        0, 1, 2, 1000, 69_999, 70_000, 100_005, 500_000, 999_999, 1_000_000,
    ] {
        let expected = glyphs3.iter().position(|&x| x == probe).map(|i| i as u32);
        assert_eq!(cov.get(GlyphId(probe)), expected);
    }

    // Format 4: count 0, count 1 (valid & reversed), multiple with > 16-bit ranges.
    let c4_empty = coverage_fmt4(&[]);
    assert_eq!(Coverage::new(&c4_empty).unwrap().get(GlyphId(0)), None);

    let c4_one = coverage_fmt4(&[(70_000, 70_004, 10)]);
    let cov = Coverage::new(&c4_one).unwrap();
    assert_eq!(cov.get(GlyphId(69_999)), None);
    assert_eq!(cov.get(GlyphId(70_000)), Some(10));
    assert_eq!(cov.get(GlyphId(70_004)), Some(14));
    assert_eq!(cov.get(GlyphId(70_005)), None);

    let c4_rev = coverage_fmt4(&[(80_005, 80_000, 0)]);
    let cov = Coverage::new(&c4_rev).unwrap();
    assert_eq!(cov.get(GlyphId(80_002)), None);

    let ranges4 = [(5u32, 7u32, 0u32), (80_010, 80_005, 3), (90_000, 90_002, 3)];
    let c4_many = coverage_fmt4(&ranges4);
    let cov = Coverage::new(&c4_many).unwrap();
    for g in [4, 5, 6, 7, 8, 80_007, 90_000, 90_002, 90_003] {
        let expected = ranges4
            .iter()
            .find_map(|&(f, l, s)| (f <= l && g >= f && g <= l).then(|| s + (g - f)));
        assert_eq!(cov.get(GlyphId(g)), expected);
    }
}

#[test]
fn adr0447_i4_table_memo_high_collision_sanitize_budget() {
    // Build a GSUB table with 360 distinct SingleSubstFormat1 subtables each
    // having its own Coverage (> 256 old MEMO_SLOTS), plus a second ChainContext3
    // lookup referencing distinct Coverage tables back-to-back to exercise memo
    // reuse and budget checks past slot 256.
    const SUB_COUNT: usize = 360;
    let mut table = Vec::new();
    // GSUB Header v1.0: version(4) + ScriptList(2) + FeatureList(2) + LookupList(2) = 10
    push_u16(&mut table, 1);
    push_u16(&mut table, 0);
    push_u16(&mut table, 10); // ScriptList
    push_u16(&mut table, 12); // FeatureList
    push_u16(&mut table, 14); // LookupList
    // Empty ScriptList(2) & FeatureList(2)
    push_u16(&mut table, 0);
    push_u16(&mut table, 0);

    // LookupList: 2 lookups at offsets relative to LookupList start (14)
    let lookup_list_start = table.len();
    push_u16(&mut table, 2);
    let l0_off_pos = table.len();
    push_u16(&mut table, 0);
    let l1_off_pos = table.len();
    push_u16(&mut table, 0);

    // Lookup 0: type 1 (SingleSubst), SUB_COUNT subtables
    let l0_start = table.len();
    let l0_rel = (l0_start - lookup_list_start) as u16;
    table[l0_off_pos..l0_off_pos + 2].copy_from_slice(&l0_rel.to_be_bytes());
    push_u16(&mut table, 1);
    push_u16(&mut table, 0);
    push_u16(&mut table, SUB_COUNT as u16);
    let l0_offs_pos = table.len();
    for _ in 0..SUB_COUNT {
        push_u16(&mut table, 0);
    }
    let mut cov_rel_offsets = Vec::with_capacity(SUB_COUNT);
    for i in 0..SUB_COUNT {
        let sub_start = table.len();
        let sub_rel = (sub_start - l0_start) as u16;
        let p = l0_offs_pos + i * 2;
        table[p..p + 2].copy_from_slice(&sub_rel.to_be_bytes());
        // SingleSubstFormat1: format=1, covOff=6, delta=1, followed immediately by CoverageFmt1(8 glyphs)
        push_u16(&mut table, 1);
        push_u16(&mut table, 6);
        push_u16(&mut table, 1);
        cov_rel_offsets.push((table.len() - lookup_list_start) as u16);
        let glyphs: Vec<u16> = (0..8u16)
            .map(|k| ((i * 8 + k as usize) as u16) + 1)
            .collect();
        table.extend_from_slice(&coverage_fmt1(&glyphs));
    }

    // Lookup 1: type 6 (ChainContextFormat3), referencing many coverages from Lookup 0 via
    // subtable offsets? Wait: offsets inside subtables are relative to subtable start,
    // so place repeated input coverages after Lookup 1 to exercise repeated & colliding slots.
    let l1_start = table.len();
    let l1_rel = (l1_start - lookup_list_start) as u16;
    table[l1_off_pos..l1_off_pos + 2].copy_from_slice(&l1_rel.to_be_bytes());
    push_u16(&mut table, 6);
    push_u16(&mut table, 0);
    push_u16(&mut table, 1); // 1 subtable
    push_u16(&mut table, 8); // subtable at +8 from l1_start

    // Subtable (ChainContextFormat3): backtrack=0, input=320 (each points to shared Coverage tail), lookahead=0, subst=0
    let sub1_start = table.len();
    push_u16(&mut table, 3); // format 3
    push_u16(&mut table, 0); // backtrackCount
    const INP_COUNT: usize = 320;
    push_u16(&mut table, INP_COUNT as u16);
    let inp_offs_pos = table.len();
    for _ in 0..INP_COUNT {
        push_u16(&mut table, 0);
    }
    push_u16(&mut table, 0); // lookaheadCount
    push_u16(&mut table, 0); // substCount
    // Write 16 distinct 10-glyph Coverage tables shared across the 320 slots
    let mut local_cov_offs = Vec::new();
    for c in 0..16u16 {
        local_cov_offs.push((table.len() - sub1_start) as u16);
        let glyphs: Vec<u16> = (0..10u16).map(|k| c * 20 + k + 1).collect();
        table.extend_from_slice(&coverage_fmt1(&glyphs));
    }
    for i in 0..INP_COUNT {
        let off = local_cov_offs[(i * 7) % 16];
        let p = inp_offs_pos + i * 2;
        table[p..p + 2].copy_from_slice(&off.to_be_bytes());
    }

    assert_eq!(assess(Tag::new(b"GSUB"), Some(&table)), Admission::Accepted);

    // Truncating the very last coverage record must still fail sanitization.
    let truncated = &table[..table.len() - 1];
    assert_eq!(
        assess(Tag::new(b"GSUB"), Some(truncated)),
        Admission::Discarded
    );
}
