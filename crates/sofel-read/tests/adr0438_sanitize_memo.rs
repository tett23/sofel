//! Integration tests for ADR 0438 I1 and I2:
//! - I1: `TableMemo` in `sanitize::assess` preserves exact `Budget` accounting
//!   for repeated, null, out-of-bounds, unknown-format, and >256-slot distinct
//!   `Coverage` tables.
//! - I2: `gsub::primary_coverage` and `gpos::primary_coverage` match `parse`
//!   primary coverages across tested types and formats.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_read::layout::sanitize::{Admission, assess};
use sofel_read::{GlyphId, Tag, gpos, gsub};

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

fn cov_fmt3(glyphs: &[u32]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u16(&mut out, 3);
    push_u24(&mut out, glyphs.len() as u32);
    for &g in glyphs {
        push_u24(&mut out, g);
    }
    out
}

fn wrap_lookups(ty: u16, subtables: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    push_u32(&mut out, 0x0001_0000);
    push_u16(&mut out, 10); // ScriptList
    push_u16(&mut out, 12); // FeatureList
    push_u16(&mut out, 14); // LookupList
    push_u16(&mut out, 0); // ScriptCount = 0
    push_u16(&mut out, 0); // FeatureCount = 0
    push_u16(&mut out, 1); // LookupCount = 1
    push_u16(&mut out, 4); // Lookup[0] offset = 4 from LookupList
    push_u16(&mut out, ty);
    push_u16(&mut out, 0); // flag
    push_u16(&mut out, subtables.len() as u16);
    let mut off = 6 + 2 * subtables.len();
    for s in subtables {
        push_u16(&mut out, off as u16);
        off += s.len();
    }
    for s in subtables {
        out.extend_from_slice(s);
    }
    out
}

fn build_shared_chain_subtable(refs: usize, cov_glyphs: &[u16]) -> Vec<u8> {
    // ChainContextFormat3 with `refs` backtrack offsets all pointing to the
    // same Coverage table right after the header, plus 1 input coverage (same).
    let header_len = 2 + 2 + 2 * refs + 2 + 2 + 2 + 2;
    let cov_off = header_len as u16;
    let mut sub = Vec::new();
    push_u16(&mut sub, 3); // format 3
    push_u16(&mut sub, refs as u16);
    for _ in 0..refs {
        push_u16(&mut sub, cov_off);
    }
    push_u16(&mut sub, 1); // inputCount = 1
    push_u16(&mut sub, cov_off);
    push_u16(&mut sub, 0); // lookaheadCount = 0
    push_u16(&mut sub, 0); // lookupCount = 0
    sub.extend(cov_fmt1(cov_glyphs));
    sub
}

#[test]
fn adr0438_i1_shared_coverage_budget_and_slot_collision_parity() {
    let gsub_tag = Tag::new(b"GSUB");

    // 1. Repeated identical u16 Coverage offsets must still charge Budget on
    // every reference so adversarial sharing cannot bypass work limits.
    // A 300-glyph format 1 Coverage has 600 record bytes.
    let glyphs: Vec<u16> = (1..=300).collect();
    // Measure exact threshold where total_len * 64 crosses cost:
    // With `refs` backtrack + 1 input = `refs + 1` visits * 600 bytes.
    // Table size ~ 14 + 6 + 2 + 12 + 2*refs + 604 ~ 638 + 2*refs (~790 bytes).
    // Budget ~ (638 + 2*refs) * 64. At refs=80: table=798, budget=51072,
    // coverage cost = 81 * 600 = 48600 -> Accepted!
    // At refs=90: table=818, budget=52352, coverage cost = 91 * 600 = 54600 -> Discarded!
    let ok_sub = build_shared_chain_subtable(80, &glyphs);
    let fail_sub = build_shared_chain_subtable(90, &glyphs);
    assert_eq!(
        assess(gsub_tag, Some(&wrap_lookups(6, &[ok_sub]))),
        Admission::Accepted
    );
    assert_eq!(
        assess(gsub_tag, Some(&wrap_lookups(6, &[fail_sub]))),
        Admission::Discarded
    );

    // 2. Null offset (0), unknown format (5), and out-of-bounds offset in
    // ChainContextFormat3.
    let mut null_and_unknown = Vec::new();
    // format 3: bt=1 (null), in=1 (off 16 -> fmt 5), la=1 (off 16 -> fmt 5), rec=0
    push_u16(&mut null_and_unknown, 3);
    push_u16(&mut null_and_unknown, 1);
    push_u16(&mut null_and_unknown, 0);
    push_u16(&mut null_and_unknown, 1);
    push_u16(&mut null_and_unknown, 16);
    push_u16(&mut null_and_unknown, 1);
    push_u16(&mut null_and_unknown, 16);
    push_u16(&mut null_and_unknown, 0);
    push_u16(&mut null_and_unknown, 5); // unknown coverage format 5
    assert_eq!(
        assess(gsub_tag, Some(&wrap_lookups(6, &[null_and_unknown]))),
        Admission::Accepted
    );

    let mut oob = Vec::new();
    push_u16(&mut oob, 3);
    push_u16(&mut oob, 1);
    push_u16(&mut oob, 0xFFFE); // out of bounds
    push_u16(&mut oob, 1);
    push_u16(&mut oob, 16);
    push_u16(&mut oob, 0);
    push_u16(&mut oob, 0);
    oob.extend(cov_fmt1(&[1]));
    assert_eq!(
        assess(gsub_tag, Some(&wrap_lookups(6, &[oob]))),
        Admission::Discarded
    );

    // 3. More than 256 distinct Coverages across SingleSubst subtables.
    let mut subs = Vec::new();
    for i in 0..300u16 {
        // SingleSubst format 2 with distinct 6-byte Coverage each.
        let mut s = vec![0, 2, 0, 6, 0, 1, 0, 10];
        // Wait: header for SingleSubst fmt 2 is 6 bytes + count*2 = 8 bytes!
        s.clear();
        push_u16(&mut s, 2);
        push_u16(&mut s, 8);
        push_u16(&mut s, 1);
        push_u16(&mut s, i + 2);
        s.extend(cov_fmt1(&[i + 1]));
        subs.push(s);
    }
    assert_eq!(
        assess(gsub_tag, Some(&wrap_lookups(1, &subs))),
        Admission::Accepted
    );

    // 4. More than 256 distinct Coverages across ChainContextFormat3 subtables
    // (triggering lazy TableMemo initialization and >256-slot eviction).
    let mut chain_subs = Vec::new();
    for i in 0..300u16 {
        chain_subs.push(build_shared_chain_subtable(0, &[i + 1]));
    }
    assert_eq!(
        assess(gsub_tag, Some(&wrap_lookups(6, &chain_subs))),
        Admission::Accepted
    );
}

#[test]
fn adr0438_i2_primary_coverage_matches_parse() {
    let cov1 = cov_fmt1(&[5, 10, 15]);
    let cov3 = cov_fmt3(&[5, 10, 15]);
    let check_gsub = |ty: u16, sub: &[u8]| {
        let parsed = gsub::parse(ty, sub).ok().map(|t| match t {
            gsub::SubstSubtable::SingleDelta { coverage, .. }
            | gsub::SubstSubtable::SingleList { coverage, .. }
            | gsub::SubstSubtable::Multiple { coverage, .. }
            | gsub::SubstSubtable::Alternate { coverage, .. }
            | gsub::SubstSubtable::Ligature { coverage, .. }
            | gsub::SubstSubtable::ReverseChainSingle { coverage, .. } => coverage,
            gsub::SubstSubtable::Context(c) => match c {
                sofel_read::layout::SequenceContext::Glyphs { coverage, .. }
                | sofel_read::layout::SequenceContext::Classes { coverage, .. } => coverage,
                sofel_read::layout::SequenceContext::Coverages { coverages, .. } => coverages
                    .get(0)
                    .ok()
                    .flatten()
                    .unwrap_or(sofel_read::layout::Coverage::empty()),
            },
            gsub::SubstSubtable::ChainContext(c) => match c {
                sofel_read::layout::ChainedSequenceContext::Glyphs { coverage, .. }
                | sofel_read::layout::ChainedSequenceContext::Classes { coverage, .. } => coverage,
                sofel_read::layout::ChainedSequenceContext::Coverages { input, .. } => input
                    .get(0)
                    .ok()
                    .flatten()
                    .unwrap_or(sofel_read::layout::Coverage::empty()),
            },
        });
        let direct = gsub::primary_coverage(ty, sub);
        assert_eq!(direct.is_some(), parsed.is_some(), "ty={ty}");
        if let (Some(d), Some(p)) = (direct, parsed) {
            for g in [0, 5, 6, 10, 15, 20] {
                assert_eq!(d.get(GlyphId(g)), p.get(GlyphId(g)), "ty={ty} g={g}");
            }
        }
    };

    // GSUB 1 fmt 1 & fmt 3 & fmt 2
    let mut s1_1 = vec![0, 1, 0, 6, 0, 1];
    s1_1.extend(&cov1);
    check_gsub(gsub::SINGLE, &s1_1);
    check_gsub(gsub::SINGLE, &s1_1[..5]);

    let mut s1_3 = vec![0, 3, 0, 0, 0, 9, 0, 0, 1];
    s1_3.extend(&cov3);
    check_gsub(gsub::SINGLE, &s1_3);

    let mut s1_2 = vec![0, 2, 0, 8, 0, 1, 0, 9];
    s1_2.extend(&cov1);
    check_gsub(gsub::SINGLE, &s1_2);

    // GSUB 2, 3, 4 fmt 1
    let mut s2 = vec![0, 1, 0, 8, 0, 1, 0, 18];
    s2.extend(&cov1);
    s2.extend([0, 1, 0, 9]);
    check_gsub(gsub::MULTIPLE, &s2);
    check_gsub(gsub::ALTERNATE, &s2);
    check_gsub(gsub::LIGATURE, &s2);

    // GSUB 5 Context fmt 1, 3, and glyphCount=0
    let mut ctx1 = vec![0, 1, 0, 8, 0, 1, 0, 18];
    ctx1.extend(&cov1);
    ctx1.extend([0, 1, 0, 4, 0, 1, 0, 0]);
    check_gsub(gsub::CONTEXT, &ctx1);

    let mut ctx3 = vec![0, 3, 0, 1, 0, 0, 0, 8];
    ctx3.extend(&cov1);
    check_gsub(gsub::CONTEXT, &ctx3);
    check_gsub(gsub::CONTEXT, &[0, 3, 0, 0, 0, 0]);

    // GSUB 6 ChainContext fmt 3, and inputCount=0
    let mut ch3 = vec![0, 3, 0, 1, 0, 16, 0, 1, 0, 16, 0, 0, 0, 0];
    // header = 2 + 4 + 4 + 2 + 2 = 14
    ch3.clear();
    push_u16(&mut ch3, 3);
    push_u16(&mut ch3, 1);
    push_u16(&mut ch3, 14);
    push_u16(&mut ch3, 1);
    push_u16(&mut ch3, 14);
    push_u16(&mut ch3, 0);
    push_u16(&mut ch3, 0);
    ch3.extend(&cov1);
    check_gsub(gsub::CHAIN_CONTEXT, &ch3);
    check_gsub(gsub::CHAIN_CONTEXT, &[0, 3, 0, 0, 0, 0, 0, 0, 0, 0]);

    // GSUB 8 ReverseChainSingle
    let mut rcs = vec![0, 1, 0, 10, 0, 0, 0, 0, 0, 0];
    rcs.extend(&cov1);
    check_gsub(gsub::REVERSE_CHAIN_SINGLE, &rcs);

    // Unknown format
    check_gsub(gsub::SINGLE, &[0, 99]);

    // GPOS 1..=4, 7, 8 check
    let check_gpos = |ty: u16, sub: &[u8]| {
        let parsed = gpos::parse(ty, sub).ok().map(|t| match t {
            gpos::PosSubtable::Single { coverage, .. }
            | gpos::PosSubtable::SingleArray { coverage, .. }
            | gpos::PosSubtable::PairGlyphs { coverage, .. }
            | gpos::PosSubtable::PairClasses { coverage, .. }
            | gpos::PosSubtable::Cursive { coverage, .. } => coverage,
            gpos::PosSubtable::MarkBase { mark_coverage, .. }
            | gpos::PosSubtable::MarkLig { mark_coverage, .. } => mark_coverage,
            gpos::PosSubtable::MarkMark { mark1_coverage, .. } => mark1_coverage,
            gpos::PosSubtable::Context(c) => match c {
                sofel_read::layout::SequenceContext::Glyphs { coverage, .. }
                | sofel_read::layout::SequenceContext::Classes { coverage, .. } => coverage,
                sofel_read::layout::SequenceContext::Coverages { coverages, .. } => coverages
                    .get(0)
                    .ok()
                    .flatten()
                    .unwrap_or(sofel_read::layout::Coverage::empty()),
            },
            gpos::PosSubtable::ChainContext(c) => match c {
                sofel_read::layout::ChainedSequenceContext::Glyphs { coverage, .. }
                | sofel_read::layout::ChainedSequenceContext::Classes { coverage, .. } => coverage,
                sofel_read::layout::ChainedSequenceContext::Coverages { input, .. } => input
                    .get(0)
                    .ok()
                    .flatten()
                    .unwrap_or(sofel_read::layout::Coverage::empty()),
            },
        });
        let direct = gpos::primary_coverage(ty, sub);
        assert_eq!(direct.is_some(), parsed.is_some(), "gpos ty={ty}");
        if let (Some(d), Some(p)) = (direct, parsed) {
            for g in [0, 5, 6, 10, 15, 20] {
                assert_eq!(d.get(GlyphId(g)), p.get(GlyphId(g)), "gpos ty={ty} g={g}");
            }
        }
    };

    let mut p1 = vec![0, 1, 0, 8, 0, 4, 0, 10];
    p1.extend(&cov1);
    check_gpos(gpos::SINGLE, &p1);
    check_gpos(gpos::PAIR, &{
        let mut p2 = vec![0, 1, 0, 10, 0, 4, 0, 0, 0, 0];
        p2.extend(&cov1);
        p2
    });
    check_gpos(gpos::CURSIVE, &{
        let mut p3 = vec![0, 1, 0, 6, 0, 0];
        p3.extend(&cov1);
        p3
    });
    check_gpos(gpos::MARK_BASE, &{
        let mut p4 = vec![0, 1, 0, 12, 0, 12, 0, 1, 0, 22, 0, 24];
        p4.extend(&cov1); // 10 bytes (12..22)
        p4.extend([0, 0, 0, 1, 0, 0]);
        p4
    });
    check_gpos(gpos::CONTEXT, &ctx3);
    check_gpos(gpos::CHAIN_CONTEXT, &ch3);
    check_gpos(gpos::PAIR, &[0, 99]);
}
