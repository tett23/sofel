//! Unit tests for preindexed context coverages and stack-allocated
//! `MatchPositions` (ADR 0243).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

extern crate std;

use alloc::vec;
use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::gpos::PosSubtable;
use sofel_font::read::gsub::SubstSubtable;
use sofel_font::read::layout::{ChainedSequenceContext, Coverage, CoverageArray, SequenceContext};
use sofel_font::read::{GlyphId, Tag};

use super::Table;
use super::context_index::{CONTEXT_BITS_BUDGET, ContextCoverages};
use super::map::LookupMap;
use crate::{
    BufferFlags, Direction, GlyphBuffer, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

struct Buf(Vec<u8>);

impl Buf {
    fn new() -> Self {
        Self(Vec::new())
    }
    fn u16(mut self, v: u16) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn i16(mut self, v: i16) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn u24(mut self, v: u32) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes()[1..4]);
        self
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn tag(mut self, t: &[u8; 4]) -> Self {
        self.0.extend_from_slice(t);
        self
    }
    fn bytes(mut self, b: &[u8]) -> Self {
        self.0.extend_from_slice(b);
        self
    }
    fn done(self) -> Vec<u8> {
        self.0
    }
}

fn coverage1(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Buf::new().u16(1).u16(glyphs.len() as u16);
    for &g in glyphs {
        b = b.u16(g);
    }
    b.done()
}

fn coverage2(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut b = Buf::new().u16(2).u16(ranges.len() as u16);
    for &(s, e, start_idx) in ranges {
        b = b.u16(s).u16(e).u16(start_idx);
    }
    b.done()
}

fn coverage3(glyphs: &[u32]) -> Vec<u8> {
    let mut b = Buf::new().u16(3).u24(glyphs.len() as u32);
    for &g in glyphs {
        b = b.u24(g);
    }
    b.done()
}

fn coverage4(ranges: &[(u32, u32, u32)]) -> Vec<u8> {
    let mut b = Buf::new().u16(4).u24(ranges.len() as u32);
    for &(s, e, start_idx) in ranges {
        b = b.u24(s).u24(e).u24(start_idx);
    }
    b.done()
}

fn single_subst2(pairs: &[(u16, u16)]) -> Vec<u8> {
    let cov = coverage1(&pairs.iter().map(|p| p.0).collect::<Vec<_>>());
    let mut b = Buf::new()
        .u16(2)
        .u16((6 + pairs.len() * 2) as u16)
        .u16(pairs.len() as u16);
    for &(_, to) in pairs {
        b = b.u16(to);
    }
    b.bytes(&cov).done()
}

fn multiple_subst(glyph: u16, seq: &[u16]) -> Vec<u8> {
    let cov = coverage1(&[glyph]);
    let seq_table = {
        let mut s = Buf::new().u16(seq.len() as u16);
        for &g in seq {
            s = s.u16(g);
        }
        s.done()
    };
    Buf::new()
        .u16(1)
        .u16(8)
        .u16(1)
        .u16((8 + cov.len()) as u16)
        .bytes(&cov)
        .bytes(&seq_table)
        .done()
}

fn ligature_subst(first: u16, rest: &[u16], lig_glyph: u16) -> Vec<u8> {
    let cov = coverage1(&[first]);
    let lig = {
        let mut b = Buf::new().u16(lig_glyph).u16((rest.len() + 1) as u16);
        for &g in rest {
            b = b.u16(g);
        }
        b.done()
    };
    let set = Buf::new().u16(1).u16(4).bytes(&lig).done();
    Buf::new()
        .u16(1)
        .u16(8)
        .u16(1)
        .u16((8 + cov.len()) as u16)
        .bytes(&cov)
        .bytes(&set)
        .done()
}

fn single_pos_ax(glyphs: &[u16], ax: i16) -> Vec<u8> {
    Buf::new()
        .u16(1)
        .u16(8)
        .u16(0x0004)
        .i16(ax)
        .bytes(&coverage1(glyphs))
        .done()
}

fn pair_pos_ax(first: u16, second: u16, ax: i16) -> Vec<u8> {
    let cov = coverage1(&[first]);
    let set = Buf::new().u16(1).u16(second).i16(ax).done();
    Buf::new()
        .u16(1)
        .u16(12)
        .u16(0x0004)
        .u16(0)
        .u16(1)
        .u16((12 + cov.len()) as u16)
        .bytes(&cov)
        .bytes(&set)
        .done()
}

#[derive(Clone, Copy)]
enum CovOffset<'a> {
    Bytes(&'a [u8]),
    RawOffset(u32),
}

fn context_format3(covs: &[CovOffset<'_>], records: &[(u16, u16)]) -> Vec<u8> {
    let header_len = 6 + covs.len() * 2 + records.len() * 4;
    let mut body = Vec::new();
    let mut b = Buf::new()
        .u16(3)
        .u16(covs.len() as u16)
        .u16(records.len() as u16);
    for c in covs {
        match c {
            CovOffset::Bytes(bytes) => {
                let off = header_len + body.len();
                body.extend_from_slice(bytes);
                b = b.u16(off as u16);
            }
            CovOffset::RawOffset(off) => {
                b = b.u16(*off as u16);
            }
        }
    }
    for &(seq, lookup) in records {
        b = b.u16(seq).u16(lookup);
    }
    b.bytes(&body).done()
}

fn context_format6(covs: &[CovOffset<'_>], records: &[(u16, u16)]) -> Vec<u8> {
    let header_len = 6 + covs.len() * 3 + records.len() * 4;
    let mut body = Vec::new();
    let mut b = Buf::new()
        .u16(6)
        .u16(covs.len() as u16)
        .u16(records.len() as u16);
    for c in covs {
        match c {
            CovOffset::Bytes(bytes) => {
                let off = header_len + body.len();
                body.extend_from_slice(bytes);
                b = b.u24(off as u32);
            }
            CovOffset::RawOffset(off) => {
                b = b.u24(*off);
            }
        }
    }
    for &(seq, lookup) in records {
        b = b.u16(seq).u16(lookup);
    }
    b.bytes(&body).done()
}

fn chain_context_format3(
    backtrack: &[CovOffset<'_>],
    input: &[CovOffset<'_>],
    lookahead: &[CovOffset<'_>],
    records: &[(u16, u16)],
) -> Vec<u8> {
    let header_len = 2
        + (2 + backtrack.len() * 2)
        + (2 + input.len() * 2)
        + (2 + lookahead.len() * 2)
        + (2 + records.len() * 4);
    let mut body = Vec::new();
    let mut b = Buf::new().u16(3);
    for list in [backtrack, input, lookahead] {
        b = b.u16(list.len() as u16);
        for c in list {
            match c {
                CovOffset::Bytes(bytes) => {
                    let off = header_len + body.len();
                    body.extend_from_slice(bytes);
                    b = b.u16(off as u16);
                }
                CovOffset::RawOffset(off) => {
                    b = b.u16(*off as u16);
                }
            }
        }
    }
    b = b.u16(records.len() as u16);
    for &(seq, lookup) in records {
        b = b.u16(seq).u16(lookup);
    }
    b.bytes(&body).done()
}

fn reverse_chain_single(
    cov: &[u8],
    backtrack: &[CovOffset<'_>],
    lookahead: &[CovOffset<'_>],
    substs: &[u16],
) -> Vec<u8> {
    let header_len =
        4 + (2 + backtrack.len() * 2) + (2 + lookahead.len() * 2) + (2 + substs.len() * 2);
    let mut body = Vec::new();
    let cov_off = header_len;
    body.extend_from_slice(cov);

    let mut b = Buf::new().u16(1).u16(cov_off as u16);
    for list in [backtrack, lookahead] {
        b = b.u16(list.len() as u16);
        for c in list {
            match c {
                CovOffset::Bytes(bytes) => {
                    let off = header_len + body.len();
                    body.extend_from_slice(bytes);
                    b = b.u16(off as u16);
                }
                CovOffset::RawOffset(off) => {
                    b = b.u16(*off as u16);
                }
            }
        }
    }
    b = b.u16(substs.len() as u16);
    for &g in substs {
        b = b.u16(g);
    }
    b.bytes(&body).done()
}

fn layout_table(active_lookups: &[u16], lookups: &[(u16, u16, Vec<Vec<u8>>)]) -> Vec<u8> {
    let script_list = {
        let mut lang = Buf::new()
            .u16(0)
            .u16(0xFFFF)
            .u16(if active_lookups.is_empty() { 0 } else { 1 });
        if !active_lookups.is_empty() {
            lang = lang.u16(0);
        }
        let lang = lang.done();
        let script = Buf::new().u16(4).u16(0).bytes(&lang).done();
        Buf::new().u16(1).tag(b"DFLT").u16(8).bytes(&script).done()
    };
    let feature_list = if active_lookups.is_empty() {
        Buf::new().u16(0).done()
    } else {
        let mut feat = Buf::new().u16(0).u16(active_lookups.len() as u16);
        for &idx in active_lookups {
            feat = feat.u16(idx);
        }
        Buf::new()
            .u16(1)
            .tag(b"calt")
            .u16(8)
            .bytes(&feat.done())
            .done()
    };
    let lookup_list = {
        let hdr = 2 + lookups.len() * 2;
        let mut bodies = Vec::new();
        let mut hdr_buf = Buf::new().u16(lookups.len() as u16);
        for (ty, flag, subs) in lookups {
            let l_hdr = 6 + subs.len() * 2;
            let mut l_bodies = Vec::new();
            let mut l_buf = Buf::new().u16(*ty).u16(*flag).u16(subs.len() as u16);
            for sub in subs {
                let sub_off = l_hdr + l_bodies.len();
                l_bodies.extend_from_slice(sub);
                l_buf = l_buf.u16(sub_off as u16);
            }
            let l_bytes = l_buf.bytes(&l_bodies).done();
            let off = hdr + bodies.len();
            bodies.extend_from_slice(&l_bytes);
            hdr_buf = hdr_buf.u16(off as u16);
        }
        hdr_buf.bytes(&bodies).done()
    };
    let script_off = 10usize;
    let feature_off = script_off + script_list.len();
    let lookup_off = feature_off + feature_list.len();
    Buf::new()
        .u32(0x0001_0000)
        .u16(script_off as u16)
        .u16(feature_off as u16)
        .u16(lookup_off as u16)
        .bytes(&script_list)
        .bytes(&feature_list)
        .bytes(&lookup_list)
        .done()
}

fn minimal_sfnt(
    num_glyphs: u16,
    cmap_cps: &[(u32, u16)],
    extra: &[(&[u8; 4], Vec<u8>)],
) -> Vec<u8> {
    let head = {
        let mut h = vec![0u8; 54];
        h[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        h[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        h[18..20].copy_from_slice(&1000u16.to_be_bytes());
        h
    };
    let hhea = {
        let mut h = vec![0u8; 36];
        h[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        h[34..36].copy_from_slice(&1u16.to_be_bytes());
        h
    };
    let hmtx = Buf::new().u16(500).i16(0).done();
    let maxp = Buf::new().u32(0x0000_5000).u16(num_glyphs).done();
    let cmap = {
        let mut groups = cmap_cps.to_vec();
        groups.sort_by_key(|g| g.0);
        let mut fmt12 = Buf::new()
            .u16(12)
            .u16(0)
            .u32((16 + groups.len() * 12) as u32)
            .u32(0)
            .u32(groups.len() as u32);
        for (cp, gid) in groups {
            fmt12 = fmt12.u32(cp).u32(cp).u32(u32::from(gid));
        }
        let fmt12 = fmt12.done();
        Buf::new()
            .u16(0)
            .u16(1)
            .u16(3)
            .u16(10)
            .u32(12)
            .bytes(&fmt12)
            .done()
    };

    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cmap", cmap),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"maxp", maxp),
    ];
    tables.extend(extra.iter().map(|(tag, data)| (*tag, data.clone())));
    tables.sort_by_key(|t| *t.0);

    let n = tables.len() as u16;
    let entry_selector = (n as u32).ilog2() as u16;
    let search_range = (1u16 << entry_selector) * 16;
    let range_shift = n * 16 - search_range;
    let mut out = Buf::new()
        .u32(0x0001_0000)
        .u16(n)
        .u16(search_range)
        .u16(entry_selector)
        .u16(range_shift);
    let mut offset = 12 + tables.len() * 16;
    let mut bodies = Vec::new();
    for (tag, data) in &tables {
        out = out
            .tag(tag)
            .u32(0)
            .u32(offset as u32)
            .u32(data.len() as u32);
        bodies.extend_from_slice(data);
        while bodies.len() % 4 != 0 {
            bodies.push(0);
        }
        offset = 12 + tables.len() * 16 + bodies.len();
    }
    out.bytes(&bodies).done()
}

fn shape_with_plan(font_bytes: &[u8], plan: &ShapePlan<'_>, codepoints: &[u32]) -> GlyphBuffer {
    let font = Font::new(font_bytes, 0).unwrap();
    let instance = font.default_instance();
    let scale = Scale::unscaled(&font);
    let mut buf = UnicodeBuffer::new();
    buf.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    for (i, &cp) in codepoints.iter().enumerate() {
        buf.push(cp, i as u32);
    }
    shape(instance, &scale, plan, buf)
}

fn glyph_ids(buf: &GlyphBuffer) -> Vec<u32> {
    buf.glyph_infos().iter().map(|i| i.glyph).collect()
}

fn clear_context_indexes(plan: &mut ShapePlan<'_>) {
    plan.layout.context_coverages = ContextCoverages::default();
    for slot in &mut plan.layout.gsub.lookups {
        if let super::LookupSlot::Prepared(lookup) = slot {
            for sub in &mut lookup.subtables {
                sub.context = None;
            }
        }
    }
    for slot in &mut plan.layout.gpos.lookups {
        if let super::LookupSlot::Prepared(lookup) = slot {
            for sub in &mut lookup.subtables {
                sub.context = None;
            }
        }
    }
}

fn assert_buffers_match(a: &GlyphBuffer, b: &GlyphBuffer, label: &str) {
    assert_eq!(a.direction(), b.direction(), "{label}: direction");
    assert_eq!(a.glyph_infos(), b.glyph_infos(), "{label}: glyph_infos");
    assert_eq!(
        a.glyph_positions(),
        b.glyph_positions(),
        "{label}: glyph_positions"
    );
}

#[test]
fn adr0243_i1_indexed_context_matches_unindexed() {
    // 1..=15 glyphs with distinct coverages (including wide >4096 span fallback),
    // Format 3 & Format 6 SequenceContext, ChainedSequenceContext Format 3,
    // ReverseChainSingle, and GPOS SequenceContext/ChainedSequenceContext.
    let c_wide_a = coverage1(&[1, 4500]);
    let c_b = coverage1(&[2]);
    let c_c = coverage2(&[(3, 4, 0)]);
    let c_d = coverage1(&[5]);
    let c_e = coverage1(&[6]);
    let c_rev_target = coverage1(&[7]);
    let c_rev_bt = coverage1(&[10]);

    let gsub_lookups = vec![
        // 0: SingleSubst 1 -> 10
        (1, 0, vec![single_subst2(&[(1, 10)])]),
        // 1: SingleSubst 3 -> 11
        (1, 0, vec![single_subst2(&[(3, 11)])]),
        // 2: SequenceContext Format 3 ([1|4500, 2, 3..4]) -> 0@10, 2@11
        (
            5,
            0,
            vec![context_format3(
                &[
                    CovOffset::Bytes(&c_wide_a),
                    CovOffset::Bytes(&c_b),
                    CovOffset::Bytes(&c_c),
                ],
                &[(0, 0), (2, 1)],
            )],
        ),
        // 3: SequenceContext Format 6 (via Extension 7 wrapper): [5, 6] -> 0: 5->12
        (
            7,
            0,
            vec![
                Buf::new()
                    .u16(1)
                    .u16(5)
                    .u32(8)
                    .bytes(&context_format6(
                        &[CovOffset::Bytes(&c_d), CovOffset::Bytes(&c_e)],
                        &[(0, 4)],
                    ))
                    .done(),
            ],
        ),
        // 4: SingleSubst 5 -> 12
        (1, 0, vec![single_subst2(&[(5, 12)])]),
        // 5: ChainedSequenceContext Format 3: bt=[10], in=[2, 11], la=[12] -> 0: 2->13
        (
            6,
            0,
            vec![chain_context_format3(
                &[CovOffset::Bytes(&c_rev_bt)],
                &[CovOffset::Bytes(&c_b), CovOffset::Bytes(&coverage1(&[11]))],
                &[CovOffset::Bytes(&coverage1(&[12]))],
                &[(0, 6)],
            )],
        ),
        // 6: SingleSubst 2 -> 13
        (1, 0, vec![single_subst2(&[(2, 13)])]),
        // 7: ReverseChainSingle: bt=[10], in=7 -> 14, la=[13]
        (
            8,
            0,
            vec![reverse_chain_single(
                &c_rev_target,
                &[CovOffset::Bytes(&c_rev_bt)],
                &[CovOffset::Bytes(&coverage1(&[13]))],
                &[14],
            )],
        ),
    ];
    let gpos_lookups = vec![
        // 0: SinglePos 10 -> +25
        (1, 0, vec![single_pos_ax(&[10], 25)]),
        // 1: PairPos 13+11 -> +40
        (2, 0, vec![pair_pos_ax(13, 11, 40)]),
        // 2: SequenceContext Format 3: [10, 13] -> 0@SinglePos(+25)
        (
            7,
            0,
            vec![context_format3(
                &[
                    CovOffset::Bytes(&coverage1(&[10])),
                    CovOffset::Bytes(&coverage1(&[13])),
                ],
                &[(0, 0)],
            )],
        ),
        // 3: ChainedSequenceContext Format 3: bt=[10], in=[13, 11], la=[12] -> 0@PairPos
        (
            8,
            0,
            vec![chain_context_format3(
                &[CovOffset::Bytes(&coverage1(&[10]))],
                &[
                    CovOffset::Bytes(&coverage1(&[13])),
                    CovOffset::Bytes(&coverage1(&[11])),
                ],
                &[CovOffset::Bytes(&coverage1(&[12]))],
                &[(0, 1)],
            )],
        ),
    ];
    let gsub = layout_table(&[2, 3, 5, 7], &gsub_lookups);
    let gpos = layout_table(&[2, 3], &gpos_lookups);
    let cmap = [
        (0x61, 1),
        (0x62, 2),
        (0x63, 3),
        (0x64, 5),
        (0x65, 6),
        (0x66, 7),
    ];
    let bytes = minimal_sfnt(4600, &cmap, &[(b"GSUB", gsub), (b"GPOS", gpos)]);
    let font = Font::new(&bytes, 0).unwrap();
    let instance = font.default_instance();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"DFLT"),
        language: None,
    };

    let indexed_plan = ShapePlan::new(instance, props.clone(), &[]).with_eager_lookups();
    let mut unindexed_plan = indexed_plan.clone();
    clear_context_indexes(&mut unindexed_plan);

    assert!(indexed_plan.layout.context_coverages.unique_count() > 1);
    for seq in [
        &[0x61, 0x62, 0x63, 0x64, 0x65][..],
        &[0x61, 0x66, 0x62, 0x63, 0x64][..],
        &[0x61, 0x62, 0x66][..],
        &[0x64, 0x65, 0x61][..],
    ] {
        let a = shape_with_plan(&bytes, &indexed_plan, seq);
        let b = shape_with_plan(&bytes, &unindexed_plan, seq);
        assert_buffers_match(&a, &b, "synthetic");
    }

    // Also verify parity on real perf fonts when SOFEL_TESTDATA is present.
    let testdata = std::env::var_os("SOFEL_TESTDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata")
        });
    let real_cases: &[(&str, [u8; 4], Direction, &[u32])] = &[
        (
            "harfbuzz/perf/fonts/NotoSansDuployan-Regular.otf",
            *b"Dupl",
            Direction::Ltr,
            &[0x1BC00, 0x1BC41, 0x1BC5A, 0x1BC46, 0x1BC02, 0x1BC52],
        ),
        (
            "harfbuzz/perf/fonts/Gulzar-Regular.ttf",
            *b"Arab",
            Direction::Rtl,
            &[
                0x0628, 0x0631, 0x0627, 0x06D2, 0x0020, 0x0634, 0x06C1, 0x0631,
            ],
        ),
    ];
    for &(rel, tag, dir, cps) in real_cases {
        let path = testdata.join(rel);
        let font_data = match std::fs::read(&path) {
            Ok(data) => data,
            Err(e) => {
                assert!(
                    std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                    "missing {}: {e}; run scripts/fetch-testdata.sh",
                    path.display()
                );
                continue;
            }
        };
        let font = Font::new(&font_data, 0).unwrap();
        let instance = font.default_instance();
        let props = ResolvedProperties {
            direction: dir,
            script: Script::from_iso15924(&tag),
            language: None,
        };
        let indexed = ShapePlan::new(instance, props.clone(), &[]);
        let mut unindexed = ShapePlan::new(instance, props, &[]);
        clear_context_indexes(&mut unindexed);
        assert!(
            indexed.layout.context_coverages.unique_count() > 1,
            "{rel} should preindex context coverages"
        );
        let a = shape_with_plan(&font_data, &indexed, cps);
        let b = shape_with_plan(&font_data, &unindexed, cps);
        assert_buffers_match(&a, &b, rel);
    }
}

#[test]
fn adr0243_i2_nested_context_preserves_outer_match_positions() {
    // Part A: nested LigatureSubst (delta = -1) preceded by an inner failing
    // subtable inside SequenceLookupRecord 0, followed by outer SequenceLookupRecord 1
    // at adjusted sequence index 1 transforming glyph 3 -> 11.
    let gsub_lig = layout_table(
        &[0],
        &[
            // 0: outer SequenceContext [1, 2, 3] -> (0 -> lookup 1), (1 -> lookup 3)
            (
                5,
                0,
                vec![context_format3(
                    &[
                        CovOffset::Bytes(&coverage1(&[1])),
                        CovOffset::Bytes(&coverage1(&[2])),
                        CovOffset::Bytes(&coverage1(&[3])),
                    ],
                    &[(0, 1), (1, 3)],
                )],
            ),
            // 1: inner SequenceContext with failing subtable 0 ([1, 9]) + matching subtable 1 ([1, 2] -> 0@2)
            (
                5,
                0,
                vec![
                    context_format3(
                        &[
                            CovOffset::Bytes(&coverage1(&[1])),
                            CovOffset::Bytes(&coverage1(&[9])),
                        ],
                        &[(0, 3)],
                    ),
                    context_format3(
                        &[
                            CovOffset::Bytes(&coverage1(&[1])),
                            CovOffset::Bytes(&coverage1(&[2])),
                        ],
                        &[(0, 2)],
                    ),
                ],
            ),
            // 2: LigatureSubst 1 + 2 -> 10 (delta = -1)
            (4, 0, vec![ligature_subst(1, &[2], 10)]),
            // 3: SingleSubst 3 -> 11
            (1, 0, vec![single_subst2(&[(3, 11)])]),
        ],
    );
    let cmap = [(0x61, 1), (0x62, 2), (0x63, 3), (0x64, 4)];
    let bytes_lig = minimal_sfnt(16, &cmap, &[(b"GSUB", gsub_lig)]);
    let font = Font::new(&bytes_lig, 0).unwrap();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"DFLT"),
        language: None,
    };
    let plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let mut unindexed_lig = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    clear_context_indexes(&mut unindexed_lig);
    let out = shape_with_plan(&bytes_lig, &plan, &[0x61, 0x62, 0x63]);
    let ref_lig = shape_with_plan(&bytes_lig, &unindexed_lig, &[0x61, 0x62, 0x63]);
    assert_eq!(glyph_ids(&out), vec![10, 11]);
    assert_buffers_match(&out, &ref_lig, "nested ligature delta -1");

    // Part B: nested MultipleSubst (delta = +1) before trailing outer record at adjusted index 3.
    let gsub_mult = layout_table(
        &[0],
        &[
            // 0: outer SequenceContext [1, 2, 3] -> (1 -> lookup 1), (3 -> lookup 3)
            (
                5,
                0,
                vec![context_format3(
                    &[
                        CovOffset::Bytes(&coverage1(&[1])),
                        CovOffset::Bytes(&coverage1(&[2])),
                        CovOffset::Bytes(&coverage1(&[3])),
                    ],
                    &[(1, 1), (3, 3)],
                )],
            ),
            // 1: inner SequenceContext [2, 3] -> 0@2
            (
                5,
                0,
                vec![context_format3(
                    &[
                        CovOffset::Bytes(&coverage1(&[2])),
                        CovOffset::Bytes(&coverage1(&[3])),
                    ],
                    &[(0, 2)],
                )],
            ),
            // 2: MultipleSubst 2 -> [12, 13] (delta = +1)
            (2, 0, vec![multiple_subst(2, &[12, 13])]),
            // 3: SingleSubst 3 -> 11
            (1, 0, vec![single_subst2(&[(3, 11)])]),
        ],
    );
    let bytes_mult = minimal_sfnt(16, &cmap, &[(b"GSUB", gsub_mult)]);
    let font_mult = Font::new(&bytes_mult, 0).unwrap();
    let plan_mult = ShapePlan::new(font_mult.default_instance(), props.clone(), &[]);
    let mut unindexed_mult = ShapePlan::new(font_mult.default_instance(), props.clone(), &[]);
    clear_context_indexes(&mut unindexed_mult);
    let out_mult = shape_with_plan(&bytes_mult, &plan_mult, &[0x61, 0x62, 0x63]);
    let ref_mult = shape_with_plan(&bytes_mult, &unindexed_mult, &[0x61, 0x62, 0x63]);
    assert_eq!(glyph_ids(&out_mult), vec![1, 12, 13, 11]);
    assert_buffers_match(&out_mult, &ref_mult, "nested multiple delta +1");

    // Part C: deep nesting near MAX_NESTING_LEVEL = 64 preserves outer match positions.
    // Lookup 0: [1, 2, 3] -> (0 -> Lookup 1), (2 -> Lookup 64)
    // Lookups 1..=62: [1, 2] -> (0 -> next lookup)
    // Lookup 63: [1, 2] -> (0 -> Lookup 65)  (nesting_level_left = 1 inside leaf)
    // Lookup 64: SingleSubst 3 -> 11
    // Lookup 65: SingleSubst 1 -> 10
    // Note: when calling Lookup 65 at depth 64, nesting_level_left reaches 0 inside Lookup 63->65!
    // We verify both depth 62 (succeeds) and depth 63 (leaf stops at MAX_NESTING_LEVEL, outer index 2 still runs!).
    let make_deep = |depth: usize| -> Vec<u8> {
        let mut lookups: Vec<(u16, u16, Vec<Vec<u8>>)> = Vec::new();
        let leaf_idx = (depth + 1) as u16;
        let outer_trail_idx = (depth + 2) as u16;
        lookups.push((
            5,
            0,
            vec![context_format3(
                &[
                    CovOffset::Bytes(&coverage1(&[1])),
                    CovOffset::Bytes(&coverage1(&[2])),
                    CovOffset::Bytes(&coverage1(&[3])),
                ],
                &[(0, 1), (2, outer_trail_idx)],
            )],
        ));
        for d in 1..depth {
            lookups.push((
                5,
                0,
                vec![context_format3(
                    &[
                        CovOffset::Bytes(&coverage1(&[1])),
                        CovOffset::Bytes(&coverage1(&[2])),
                    ],
                    &[(0, (d + 1) as u16)],
                )],
            ));
        }
        lookups.push((
            5,
            0,
            vec![context_format3(
                &[
                    CovOffset::Bytes(&coverage1(&[1])),
                    CovOffset::Bytes(&coverage1(&[2])),
                ],
                &[(0, leaf_idx)],
            )],
        ));
        lookups.push((1, 0, vec![single_subst2(&[(1, 10)])]));
        lookups.push((1, 0, vec![single_subst2(&[(3, 11)])]));
        let gsub = layout_table(&[0], &lookups);
        minimal_sfnt(16, &cmap, &[(b"GSUB", gsub)])
    };

    // Depth 63: exact MAX_NESTING_LEVEL = 64 boundary (leaf executes at nesting_level_left == 0,
    // then outer trailing record at index 2 transforms 3 -> 11).
    let bytes_d63 = make_deep(63);
    let font_d63 = Font::new(&bytes_d63, 0).unwrap();
    let plan_d63 = ShapePlan::new(font_d63.default_instance(), props.clone(), &[]);
    let mut unindexed_d63 = ShapePlan::new(font_d63.default_instance(), props.clone(), &[]);
    clear_context_indexes(&mut unindexed_d63);
    let out_d63 = shape_with_plan(&bytes_d63, &plan_d63, &[0x61, 0x62, 0x63]);
    let ref_d63 = shape_with_plan(&bytes_d63, &unindexed_d63, &[0x61, 0x62, 0x63]);
    assert_eq!(glyph_ids(&out_d63), vec![10, 2, 11]);
    assert_buffers_match(&out_d63, &ref_d63, "depth 63");

    // Depth 64: exceeds MAX_NESTING_LEVEL (sets buffer.successful = false), matches unindexed cleanly.
    let bytes_d64 = make_deep(64);
    let font_d64 = Font::new(&bytes_d64, 0).unwrap();
    let plan_d64 = ShapePlan::new(font_d64.default_instance(), props.clone(), &[]);
    let mut unindexed_d64 = ShapePlan::new(font_d64.default_instance(), props, &[]);
    clear_context_indexes(&mut unindexed_d64);
    let out_d64 = shape_with_plan(&bytes_d64, &plan_d64, &[0x61, 0x62, 0x63]);
    let ref_d64 = shape_with_plan(&bytes_d64, &unindexed_d64, &[0x61, 0x62, 0x63]);
    assert_eq!(glyph_ids(&out_d64), vec![1, 2, 3]);
    assert_buffers_match(&out_d64, &ref_d64, "depth 64");
}

#[test]
fn adr0243_i3_max_context_length_and_early_fail_clean_up() {
    let cov1 = coverage1(&[1]);
    let cov2 = coverage1(&[2]);
    let cov_1_30: Vec<CovOffset<'_>> = (0..40)
        .map(|i| {
            if i == 30 {
                CovOffset::Bytes(&cov2)
            } else {
                CovOffset::Bytes(&cov1)
            }
        })
        .collect();
    let cov_64: Vec<CovOffset<'_>> = (0..64).map(|_| CovOffset::Bytes(&cov1)).collect();
    let cov_65: Vec<CovOffset<'_>> = (0..65).map(|_| CovOffset::Bytes(&cov1)).collect();

    // Lookup 0 (exact MAX_CONTEXT_LENGTH = 64):
    //   Subtable 0 matches first 30 positions then fails at pos 30 -> tests partial early fail cleanup.
    //   Subtable 1 matches 64 positions and transforms idx 0 -> 10, idx 63 -> 11.
    // Lookup 1 (65 > MAX_CONTEXT_LENGTH): ignored cleanly without partial mutation or panic.
    let gsub = layout_table(
        &[0],
        &[
            (
                5,
                0,
                vec![
                    context_format3(&cov_1_30, &[(0, 2)]),
                    context_format3(&cov_64, &[(0, 2), (63, 3)]),
                ],
            ),
            (5, 0, vec![context_format3(&cov_65, &[(0, 2)])]),
            (1, 0, vec![single_subst2(&[(1, 10)])]),
            (1, 0, vec![single_subst2(&[(1, 11)])]),
        ],
    );
    let gsub_over = layout_table(
        &[1],
        &[
            (5, 0, vec![context_format3(&cov_64, &[(0, 2), (63, 3)])]),
            (5, 0, vec![context_format3(&cov_65, &[(0, 2)])]),
            (1, 0, vec![single_subst2(&[(1, 10)])]),
            (1, 0, vec![single_subst2(&[(1, 11)])]),
        ],
    );

    let cmap = [(0x61, 1), (0x62, 2)];
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"DFLT"),
        language: None,
    };

    // Exact 64 glyphs: subtable 0 fails cleanly at pos 30, subtable 1 matches 64 glyphs.
    let bytes64 = minimal_sfnt(16, &cmap, &[(b"GSUB", gsub)]);
    let font64 = Font::new(&bytes64, 0).unwrap();
    let plan64 = ShapePlan::new(font64.default_instance(), props.clone(), &[]);
    let mut unindexed64 = ShapePlan::new(font64.default_instance(), props.clone(), &[]);
    clear_context_indexes(&mut unindexed64);
    let input64 = vec![0x61u32; 64];
    let out64 = shape_with_plan(&bytes64, &plan64, &input64);
    let ref64 = shape_with_plan(&bytes64, &unindexed64, &input64);
    let mut expected64 = vec![1u32; 64];
    expected64[0] = 10;
    expected64[63] = 11;
    assert_eq!(glyph_ids(&out64), expected64);
    assert_buffers_match(&out64, &ref64, "exact max context length 64");

    // 63 glyphs: subtable 0 fails at pos 30, subtable 1 fails at pos 63 -> clean no-op with flags matching unindexed.
    let input63 = vec![0x61u32; 63];
    let out63 = shape_with_plan(&bytes64, &plan64, &input63);
    let ref63 = shape_with_plan(&bytes64, &unindexed64, &input63);
    assert_eq!(glyph_ids(&out63), vec![1u32; 63]);
    assert_buffers_match(&out63, &ref63, "short 63 cleanup");

    // 65 glyphs on length-65 context (> MAX_CONTEXT_LENGTH): returns false cleanly.
    let bytes65 = minimal_sfnt(16, &cmap, &[(b"GSUB", gsub_over)]);
    let font65 = Font::new(&bytes65, 0).unwrap();
    let plan65 = ShapePlan::new(font65.default_instance(), props.clone(), &[]);
    let mut unindexed65 = ShapePlan::new(font65.default_instance(), props, &[]);
    clear_context_indexes(&mut unindexed65);
    let input65 = vec![0x61u32; 65];
    let out65 = shape_with_plan(&bytes65, &plan65, &input65);
    let ref65 = shape_with_plan(&bytes65, &unindexed65, &input65);
    assert_eq!(glyph_ids(&out65), vec![1u32; 65]);
    assert_buffers_match(&out65, &ref65, "length 65 rejected cleanly");
}

#[test]
fn adr0243_i5_coverage_bits_and_wide_span_fallback_match_raw() {
    let cov_f1_boundary = coverage1(&[10, 4105]); // span = 4096 (<= MAX_SPAN) -> Bits
    let cov_f1_over = coverage1(&[10, 4106]); // span = 4097 (> MAX_SPAN) -> Table
    let cov_f2_narrow = coverage2(&[(100, 110, 0), (4195, 4195, 11)]); // span = 4096 -> Bits
    let cov_f2_over = coverage2(&[(100, 110, 0), (4196, 4196, 11)]); // span = 4097 -> Table
    let cov_f2_unsorted = coverage2(&[(20, 22, 0), (10, 12, 3)]); // unsorted -> Table
    let cov_f3 = coverage3(&[0x1_0000, 0x1_0005, 0x1_0020]); // span = 33 -> Bits
    let cov_f4_wide = coverage4(&[(0x1_0000, 0x1_0001, 0), (0x2_0000, 0x2_0000, 2)]); // > MAX_SPAN -> Table
    let cov_empty = coverage1(&[]); // 0 records -> Empty

    // Format 3 SequenceContext in GSUB (lookup 0) with valid + null(0) + OOB(0xFFFF) + duplicate offset.
    // Header of 9-slot context_format3 with 0 records is 6 + 9 * 2 = 24 bytes, so slot 0 starts at offset 24.
    let sub0 = context_format3(
        &[
            CovOffset::Bytes(&cov_f1_boundary),
            CovOffset::Bytes(&cov_f1_over),
            CovOffset::Bytes(&cov_f2_narrow),
            CovOffset::Bytes(&cov_f2_over),
            CovOffset::Bytes(&cov_f2_unsorted),
            CovOffset::RawOffset(0),
            CovOffset::RawOffset(0xFFFF),
            CovOffset::Bytes(&cov_empty),
            CovOffset::RawOffset(24), // duplicate offset pointing to slot 0 coverage
        ],
        &[],
    );
    // Format 6 SequenceContext via Extension (lookup 1) with 24-bit coverages.
    let sub1_inner = context_format6(
        &[CovOffset::Bytes(&cov_f3), CovOffset::Bytes(&cov_f4_wide)],
        &[],
    );
    let sub1 = Buf::new().u16(1).u16(5).u32(8).bytes(&sub1_inner).done();
    // ChainedSequenceContext Format 3 (lookup 2, nested via record from lookup 0? Keep lookup 2 in active list).
    let sub2 = chain_context_format3(
        &[CovOffset::Bytes(&cov_f2_narrow), CovOffset::RawOffset(0)],
        &[CovOffset::Bytes(&cov_f1_boundary)],
        &[CovOffset::Bytes(&cov_f1_over)],
        &[(0, 4)],
    );
    // ReverseChainSingle (lookup 3)
    let sub3 = reverse_chain_single(
        &cov_f1_boundary,
        &[
            CovOffset::Bytes(&cov_f2_unsorted),
            CovOffset::RawOffset(0xFFFE),
        ],
        &[CovOffset::Bytes(&cov_f1_boundary)],
        &[99, 100],
    );
    // Unreachable lookup (lookup 5) must stay unindexed (`context == None`).
    let gsub_data = layout_table(
        &[0, 1, 2, 3],
        &[
            (5, 0, vec![sub0]),
            (7, 0, vec![sub1]),
            (6, 0, vec![sub2]),
            (8, 0, vec![sub3]),
            (1, 0, vec![single_subst2(&[(10, 20)])]), // reachable via record (0, 4)
            (
                5,
                0,
                vec![context_format3(&[CovOffset::Bytes(&cov_f1_boundary)], &[])],
            ),
        ],
    );
    let gpos_data = layout_table(
        &[0],
        &[(
            8,
            0,
            vec![chain_context_format3(
                &[CovOffset::Bytes(&cov_f1_boundary)],
                &[CovOffset::Bytes(&cov_f2_narrow)],
                &[CovOffset::Bytes(&cov_f1_over)],
                &[],
            )],
        )],
    );

    let mut gsub: Table<'_, SubstSubtable<'_>> = Table::new(
        Some(&gsub_data),
        sofel_font::read::gsub::EXTENSION,
        |l, i| sofel_font::read::gsub::subtable(l, i).ok().map(|t| (t, ())),
        |_| Coverage::empty(),
        crate::layout::compute_subst_digest_second,
        Some(sofel_font::read::gsub::REVERSE_CHAIN_SINGLE),
    );
    let mut gpos: Table<'_, PosSubtable<'_>, ()> = Table::new(
        Some(&gpos_data),
        sofel_font::read::gpos::EXTENSION,
        |l, i| sofel_font::read::gpos::subtable(l, i).ok().map(|t| (t, ())),
        |_| Coverage::empty(),
        crate::layout::compute_pos_digest_second,
        None,
    );

    let tag = Tag::new(b"calt");
    let gsub_map: Vec<LookupMap> = [0, 1, 2, 3]
        .into_iter()
        .map(|index| LookupMap {
            index,
            auto_zwnj: true,
            auto_zwj: true,
            per_syllable: false,
            random: false,
            mask: 1,
            feature_tag: tag,
        })
        .collect();
    let gpos_map = [LookupMap {
        index: 0,
        auto_zwnj: true,
        auto_zwj: true,
        per_syllable: false,
        random: false,
        mask: 1,
        feature_tag: tag,
    }];

    let cc = ContextCoverages::prepare(&mut gsub, &mut gpos, [&gsub_map, &gpos_map]);

    assert!(gsub.lookup(5).unwrap().subtables[0].context.is_none());

    let id0 = gsub.lookup(0).unwrap().subtables[0].context.unwrap();
    let slots0 = cc.sequence(id0).unwrap();
    assert_eq!(slots0.len(), 9);
    assert!(cc.slot_is_bits(slots0[0])); // span 4096
    assert!(cc.slot_is_table(slots0[1])); // span 4097
    assert!(cc.slot_is_bits(slots0[2])); // f2 span 4096
    assert!(cc.slot_is_table(slots0[3])); // f2 span 4097
    assert!(cc.slot_is_table(slots0[4])); // unsorted f2
    assert!(cc.slot_is_empty(slots0[5])); // null offset 0
    assert!(cc.slot_is_empty(slots0[6])); // OOB offset
    assert!(cc.slot_is_empty(slots0[7])); // empty coverage
    assert_eq!(slots0[0], slots0[8]); // deduplicated identical bytes

    let id1 = gsub.lookup(1).unwrap().subtables[0].context.unwrap();
    let slots1 = cc.sequence(id1).unwrap();
    assert_eq!(slots1.len(), 2);
    assert!(cc.slot_is_bits(slots1[0])); // format 3 24-bit narrow span
    assert!(cc.slot_is_table(slots1[1])); // format 4 24-bit wide span

    // Check raw CoverageArray equivalence across a wide range of GIDs.
    let mut gids: Vec<u32> = (0..=130).collect();
    gids.extend(4095..=4210);
    gids.extend([
        0xFFFF,
        0x1_0000,
        0x1_0001,
        0x1_0005,
        0x1_0020,
        0x1_0021,
        0x2_0000,
        0x2_0001,
        u32::MAX,
    ]);

    let check_array = |arr: CoverageArray<'_>, slots: &[u32]| {
        assert_eq!(arr.len(), slots.len());
        for (i, &slot) in slots.iter().enumerate() {
            let raw = arr.get(i).ok().flatten();
            for &gid in &gids {
                let expected = raw.is_some_and(|c| c.get(GlyphId(gid)).is_some());
                assert_eq!(
                    cc.covers(slot, GlyphId(gid)),
                    expected,
                    "slot {i} gid {gid}"
                );
            }
        }
    };

    assert!(matches!(
        &gsub.lookup(0).unwrap().subtables[0].table,
        SubstSubtable::Context(SequenceContext::Coverages { .. })
    ));
    if let SubstSubtable::Context(SequenceContext::Coverages { coverages, .. }) =
        &gsub.lookup(0).unwrap().subtables[0].table
    {
        check_array(*coverages, slots0);
    }

    assert!(matches!(
        &gsub.lookup(1).unwrap().subtables[0].table,
        SubstSubtable::Context(SequenceContext::Coverages { .. })
    ));
    if let SubstSubtable::Context(SequenceContext::Coverages { coverages, .. }) =
        &gsub.lookup(1).unwrap().subtables[0].table
    {
        check_array(*coverages, slots1);
    }

    let id2 = gsub.lookup(2).unwrap().subtables[0].context.unwrap();
    let (bt2, in2, la2) = cc.chained(id2).unwrap();
    assert!(matches!(
        &gsub.lookup(2).unwrap().subtables[0].table,
        SubstSubtable::ChainContext(ChainedSequenceContext::Coverages { .. })
    ));
    if let SubstSubtable::ChainContext(ChainedSequenceContext::Coverages {
        backtrack,
        input,
        lookahead,
        ..
    }) = &gsub.lookup(2).unwrap().subtables[0].table
    {
        check_array(*backtrack, bt2);
        check_array(*input, in2);
        check_array(*lookahead, la2);
    }

    let id3 = gsub.lookup(3).unwrap().subtables[0].context.unwrap();
    let (bt3, la3) = cc.reverse_chain(id3).unwrap();
    assert!(matches!(
        &gsub.lookup(3).unwrap().subtables[0].table,
        SubstSubtable::ReverseChainSingle { .. }
    ));
    if let SubstSubtable::ReverseChainSingle {
        backtrack,
        lookahead,
        ..
    } = &gsub.lookup(3).unwrap().subtables[0].table
    {
        check_array(*backtrack, bt3);
        check_array(*lookahead, la3);
    }

    let gpos_id0 = gpos.lookup(0).unwrap().subtables[0].context.unwrap();
    let (gbt0, gin0, gla0) = cc.chained(gpos_id0).unwrap();
    assert!(matches!(
        &gpos.lookup(0).unwrap().subtables[0].table,
        PosSubtable::ChainContext(ChainedSequenceContext::Coverages { .. })
    ));
    if let PosSubtable::ChainContext(ChainedSequenceContext::Coverages {
        backtrack,
        input,
        lookahead,
        ..
    }) = &gpos.lookup(0).unwrap().subtables[0].table
    {
        check_array(*backtrack, gbt0);
        check_array(*input, gin0);
        check_array(*lookahead, gla0);
    }

    // Budget exhaustion fallback: tiny budget falls back to CoverageEntry::Table
    // while still returning identical results.
    let mut gsub2: Table<'_, SubstSubtable<'_>> = Table::new(
        Some(&gsub_data),
        sofel_font::read::gsub::EXTENSION,
        |l, i| sofel_font::read::gsub::subtable(l, i).ok().map(|t| (t, ())),
        |_| Coverage::empty(),
        crate::layout::compute_subst_digest_second,
        Some(sofel_font::read::gsub::REVERSE_CHAIN_SINGLE),
    );
    let mut gpos2: Table<'_, PosSubtable<'_>, ()> = Table::new(
        Some(&gpos_data),
        sofel_font::read::gpos::EXTENSION,
        |l, i| sofel_font::read::gpos::subtable(l, i).ok().map(|t| (t, ())),
        |_| Coverage::empty(),
        crate::layout::compute_pos_digest_second,
        None,
    );
    assert!(CONTEXT_BITS_BUDGET >= 256 * 1024);
    let cc_zero_budget =
        ContextCoverages::prepare_with_budget(&mut gsub2, &mut gpos2, [&gsub_map, &gpos_map], 0);
    let id0_zero = gsub2.lookup(0).unwrap().subtables[0].context.unwrap();
    let slots0_zero = cc_zero_budget.sequence(id0_zero).unwrap();
    assert!(cc_zero_budget.slot_is_table(slots0_zero[0]));
    if let SubstSubtable::Context(SequenceContext::Coverages { coverages, .. }) =
        &gsub2.lookup(0).unwrap().subtables[0].table
    {
        for (i, &slot) in slots0_zero.iter().enumerate() {
            let raw = coverages.get(i).ok().flatten();
            for &gid in &gids {
                assert_eq!(
                    cc_zero_budget.covers(slot, GlyphId(gid)),
                    raw.is_some_and(|c| c.get(GlyphId(gid)).is_some())
                );
            }
        }
    }
}
