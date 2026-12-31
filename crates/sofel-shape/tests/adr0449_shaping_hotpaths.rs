//! Integration tests for ADR 0449:
//! - I1: SkipLinks overflow (> 8 and > 128 props) & general context skip with HAS_DEFAULT_IGNORABLES + MarkFilteringSet + MarkAttachmentType.
//! - I2: CandidateKind::Other pre-resolved cov_index dispatch across Single, Multiple, Alternate, Ligature, Context, ChainContext, SinglePos, PairPos, MarkBase.
//! - I3: Zero-alloc Indic/Khmer/USE syllable detection (> 64 glyphs USE), update_consonant_positions max_ops parity, rotate_right, and add_utf.
//! - I4: ColdBufferUnique invalidation across GSUB rewrites and unsorted Coverage fallback parity.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;

type ShapedOut = Vec<(u32, u32, i32, i32, i32, i32, GlyphFlags)>;

fn shape_out(
    font: &Font<'_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    text: &[u8],
    mut buf: UnicodeBuffer,
) -> (ShapedOut, UnicodeBuffer) {
    buf.set_flags(BufferFlags::DEFAULT);
    buf.set_cluster_level(ClusterLevel::MonotoneCharacters);
    buf.push_utf8(text, 0, None);
    let g = shape(font.default_instance(), scale, plan, buf);
    let out = g
        .glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| {
            (
                i.glyph,
                i.cluster,
                p.x_advance,
                p.y_advance,
                p.x_offset,
                p.y_offset,
                i.flags,
            )
        })
        .collect();
    (out, g.into_unicode())
}

fn shape_fresh(font: &Font<'_>, scale: &Scale, plan: &ShapePlan<'_>, text: &[u8]) -> ShapedOut {
    shape_out(font, scale, plan, text, UnicodeBuffer::new()).0
}

fn gdef_with_mark_sets(
    classes: &[(u16, u16)],
    mark_attach: &[(u16, u16)],
    mark_sets: &[&[u16]],
) -> Vec<u8> {
    let mut cd = classes.to_vec();
    cd.sort();
    let mut cd_buf = Buf::new().u16(2).u16(cd.len() as u16);
    for (g, c) in &cd {
        cd_buf = cd_buf.u16(*g).u16(*g).u16(*c);
    }
    let glyph_class_bytes = cd_buf.done();

    let mut ma = mark_attach.to_vec();
    ma.sort();
    let mut ma_buf = Buf::new().u16(2).u16(ma.len() as u16);
    for (g, c) in &ma {
        ma_buf = ma_buf.u16(*g).u16(*g).u16(*c);
    }
    let mark_attach_bytes = ma_buf.done();

    let covs: Vec<Vec<u8>> = mark_sets.iter().map(|s| support::coverage(s)).collect();
    let mut mgs = Buf::new().u16(1).u16(covs.len() as u16);
    let mut mgs_off = 4 + 4 * covs.len();
    for c in &covs {
        mgs = mgs.u32(mgs_off as u32);
        mgs_off += c.len();
    }
    for c in &covs {
        mgs = mgs.bytes(c);
    }
    let mgs_bytes = mgs.done();

    let header_len = 14usize;
    let gc_off = header_len;
    let ma_off = gc_off + glyph_class_bytes.len();
    let mgs_off = ma_off + mark_attach_bytes.len();
    Buf::new()
        .u32(0x0001_0002)
        .u16(gc_off as u16)
        .u16(0)
        .u16(0)
        .u16(ma_off as u16)
        .u16(mgs_off as u16)
        .bytes(&glyph_class_bytes)
        .bytes(&mark_attach_bytes)
        .bytes(&mgs_bytes)
        .done()
}

fn chain_fmt3(bt: &[&[u16]], inp: &[&[u16]], la: &[&[u16]], recs: &[(u16, u16)]) -> Vec<u8> {
    let bt_c: Vec<Vec<u8>> = bt.iter().map(|c| support::coverage(c)).collect();
    let in_c: Vec<Vec<u8>> = inp.iter().map(|c| support::coverage(c)).collect();
    let la_c: Vec<Vec<u8>> = la.iter().map(|c| support::coverage(c)).collect();
    let header =
        2 + (2 + 2 * bt.len()) + (2 + 2 * inp.len()) + (2 + 2 * la.len()) + (2 + 4 * recs.len());
    let mut b = Buf::new().u16(3);
    let mut off = header;
    b = b.u16(bt.len() as u16);
    for c in &bt_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(inp.len() as u16);
    for c in &in_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(la.len() as u16);
    for c in &la_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(recs.len() as u16);
    for &(seq_idx, lookup_idx) in recs {
        b = b.u16(seq_idx).u16(lookup_idx);
    }
    for c in bt_c.into_iter().chain(in_c).chain(la_c) {
        b = b.bytes(&c);
    }
    b.done()
}

fn ctx_fmt3(inp: &[&[u16]], recs: &[(u16, u16)]) -> Vec<u8> {
    let in_c: Vec<Vec<u8>> = inp.iter().map(|c| support::coverage(c)).collect();
    let header = 2 + 2 + 2 + 2 * inp.len() + 4 * recs.len();
    let mut b = Buf::new()
        .u16(3)
        .u16(inp.len() as u16)
        .u16(recs.len() as u16);
    let mut off = header;
    for c in &in_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    for &(seq_idx, lookup_idx) in recs {
        b = b.u16(seq_idx).u16(lookup_idx);
    }
    for c in in_c {
        b = b.bytes(&c);
    }
    b.done()
}

fn ligature_for_test(first: u16, rest: &[u16], lig_glyph: u16) -> Vec<u8> {
    support::ligature_subst(first, &[(rest, lig_glyph)])
}

#[test]
fn adr0449_i1_skip_links_overflow_128_and_has_di_general_context() {
    // 14 distinct MarkFilteringSets (> 8) plus ZWJ (0x200D => HAS_DEFAULT_IGNORABLES)
    // and MarkAttachmentType flags, exercising cold vs warm parity across SkipLinks overflow.
    let mut cmap = vec![(0x61, 1), (0x62, 2), (0x63, 3), (0x200D, 4)];
    let mut classes = vec![(1, 1), (2, 1), (3, 1), (4, 1), (20, 1)];
    let mut mark_attach = Vec::new();
    let mut mark_sets_storage: Vec<[u16; 1]> = Vec::new();
    for m in 0..14u16 {
        let gid = 30 + m;
        cmap.push((0x0300 + u32::from(m), gid));
        classes.push((gid, 3));
        mark_attach.push((gid, (m % 4) + 1));
        mark_sets_storage.push([gid]);
    }
    let mark_set_refs: Vec<&[u16]> = mark_sets_storage.iter().map(|s| s.as_slice()).collect();
    let gdef = gdef_with_mark_sets(&classes, &mark_attach, &mark_set_refs);

    let mut lookups = Vec::new();
    for m in 0..14u16 {
        let mut ls = support::lookup(
            6,
            0x0010,
            vec![chain_fmt3(&[&[1]], &[&[2]], &[&[3]], &[(0, 14)])],
        );
        ls.mark_set = Some(m);
        lookups.push(ls);
    }
    // Single substitution lookup #14 triggered conditionally by lookup #15+
    lookups.push(support::lookup(
        1,
        0,
        vec![support::single_subst(&[(2, 20)])],
    ));
    // Lookup #15: MarkAttachmentType (class 1 in bits 8..15) ignoring non-matching marks.
    lookups.push(support::lookup(
        6,
        0x0100,
        vec![chain_fmt3(&[&[1]], &[&[20]], &[&[3]], &[(0, 16)])],
    ));
    lookups.push(support::lookup(
        1,
        0,
        vec![support::single_subst(&[(20, 2)])],
    ));

    let mut feat_lookups: Vec<u16> = (0..14).collect();
    feat_lookups.push(15);
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", feat_lookups)],
        &lookups,
    );
    let font_bytes = support::font(
        50,
        &cmap,
        &[500; 50],
        vec![(b"GDEF", gdef), (b"GSUB", gsub)],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let text = "a\u{0300}\u{0301}\u{0305}\u{200D}b\u{0309}\u{030D}c";
    let cold = shape_fresh(&font, &scale, &plan, text.as_bytes());
    let mut buf = UnicodeBuffer::new();
    for pass in 0..10 {
        let (warm, next_buf) = shape_out(&font, &scale, &plan, text.as_bytes(), buf);
        assert_eq!(warm, cold, "warm pass {pass} diverged from cold");
        buf = next_buf;
    }

    // Now trigger > 128 distinct props by using 140 mark sets in GDEF + lookups.
    let mut classes140 = vec![(1, 1), (2, 1), (3, 1)];
    let mut sets140 = Vec::new();
    for m in 0..140u16 {
        let gid = 10 + m;
        classes140.push((gid, 3));
        sets140.push([gid]);
    }
    let set_refs140: Vec<&[u16]> = sets140.iter().map(|s| s.as_slice()).collect();
    let gdef140 = gdef_with_mark_sets(&classes140, &[], &set_refs140);
    let mut lookups140 = Vec::new();
    for m in 0..140u16 {
        let mut ls = support::lookup(
            6,
            0x0010,
            vec![chain_fmt3(&[&[1]], &[&[2]], &[&[3]], &[(0, 140)])],
        );
        ls.mark_set = Some(m);
        lookups140.push(ls);
    }
    lookups140.push(support::lookup(
        1,
        0,
        vec![support::single_subst(&[(2, 2)])],
    ));
    let gsub140 = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", (0..140).collect())],
        &lookups140,
    );
    let fb140 = support::font(
        160,
        &[(0x61, 1), (0x62, 2), (0x63, 3), (0x0300, 10)],
        &[500; 160],
        vec![(b"GDEF", gdef140), (b"GSUB", gsub140)],
    );
    let f140 = Font::for_shaping(&fb140, 0).unwrap();
    let s140 = Scale::unscaled(&f140);
    let p140 = ShapePlan::new(
        f140.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let c140 = shape_fresh(&f140, &s140, &p140, "a\u{0300}bc".as_bytes());
    let mut b140 = UnicodeBuffer::new();
    for _ in 0..4 {
        let (w, nb) = shape_out(&f140, &s140, &p140, "a\u{0300}bc".as_bytes(), b140);
        assert_eq!(w, c140);
        b140 = nb;
    }
}

#[test]
fn adr0449_i2_candidate_other_cov_index_dispatch_all_subtable_kinds() {
    // Exercise CandidateKind::Other dispatch across Multiple, Ligature, Alternate, Context,
    // ChainContext, SinglePos, PairPos, and MarkBase — comparing fresh (cold) vs repeated warm.
    let cmap = vec![(0x61, 1), (0x62, 2), (0x63, 3), (0x64, 4), (0x0301, 5)];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 3),
        (6, 2),
        (7, 1),
        (8, 1),
    ]);
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2, 3, 4])])],
        &[
            (b"ccmp", vec![0]),
            (b"calt", vec![1, 2]),
            (b"liga", vec![3]),
            (b"salt", vec![4]),
        ],
        &[
            support::lookup(2, 0, vec![support::multiple_subst(1, &[7, 8])]),
            support::lookup(5, 0, vec![ctx_fmt3(&[&[7], &[8]], &[(0, 5)])]),
            support::lookup(6, 0, vec![chain_fmt3(&[&[8]], &[&[2]], &[&[3]], &[(0, 5)])]),
            support::lookup(4, 0, vec![ligature_for_test(2, &[3], 6)]),
            support::lookup(3, 0, vec![support::alternate_subst(4, &[4, 8])]),
            support::lookup(1, 0, vec![support::single_subst(&[(7, 1), (2, 2)])]),
        ],
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"kern", vec![0, 1]), (b"mark", vec![2])],
        &[
            support::lookup(1, 0, vec![support::single_pos(&[1], 15, 30)]),
            support::lookup(2, 0, vec![support::pair_pos(1, 8, -40)]),
            support::lookup(
                4,
                0,
                vec![support::mark_base(&[(5, 10, 20)], &[(6, 150, 250)])],
            ),
        ],
    );
    let font_bytes = support::font(
        16,
        &cmap,
        &[500; 16],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let text = b"abc\xcc\x81d";
    let cold = shape_fresh(&font, &scale, &plan, text);
    assert_eq!(
        cold.iter().map(|g| g.0).collect::<Vec<_>>(),
        vec![1, 8, 6, 5, 4]
    );

    let mut buf = UnicodeBuffer::new();
    for pass in 0..8 {
        let (warm, nb) = shape_out(&font, &scale, &plan, text, buf);
        assert_eq!(warm, cold, "warm pass {pass} diverged from cold");
        buf = nb;
    }
}

#[test]
fn adr0449_i3_syllables_indic_khmer_use_over_64_and_short_loops() {
    // 1. USE script with > 64 codepoints exercises the heap-reused scratch buffer path.
    let font_bytes = support::font(
        4,
        &[(0x1B13, 1), (0x1B44, 2), (0x1B36, 3)],
        &[500; 4],
        vec![],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Bali"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let long_use: String = "\u{1B13}\u{1B44}\u{1B13}\u{1B36}".repeat(24);
    assert!(long_use.chars().count() > 64);
    let cold_use = shape_fresh(&font, &scale, &plan, long_use.as_bytes());
    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        let (warm_use, nb) = shape_out(&font, &scale, &plan, long_use.as_bytes(), buf);
        assert_eq!(warm_use, cold_use);
        buf = nb;
    }

    // 2. Indic / Devanagari with update_consonant_positions (blwf/pstf/pref) repeated lines.
    let deva_bytes = support::font(
        6,
        &[(0x0915, 1), (0x094D, 2), (0x0930, 3), (0x200D, 4)],
        &[500; 6],
        vec![(
            b"GSUB",
            support::layout(
                &[(b"dev2", vec![support::lang(None, &[0])])],
                &[(b"pstf", vec![0])],
                &[support::lookup(4, 0, vec![ligature_for_test(2, &[3], 5)])],
            ),
        )],
    );
    let deva = Font::for_shaping(&deva_bytes, 0).unwrap();
    let deva_scale = Scale::unscaled(&deva);
    let deva_plan = ShapePlan::new(
        deva.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Deva"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let deva_cold = shape_fresh(
        &deva,
        &deva_scale,
        &deva_plan,
        "\u{0915}\u{094D}\u{0930}".as_bytes(),
    );
    let mut dbuf = UnicodeBuffer::new();
    for _ in 0..5 {
        let (w, nb) = shape_out(
            &deva,
            &deva_scale,
            &deva_plan,
            "\u{0915}\u{094D}\u{0930}".as_bytes(),
            dbuf,
        );
        assert_eq!(w, deva_cold);
        dbuf = nb;
    }

    // 3. Invalid UTF-8 + mixed ASCII/non-ASCII preserves exact cluster boundaries.
    let latin_plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let mixed = b"abc\xFF\xFE\xe3\x81\x82def";
    let (m_out, _) = shape_out(&font, &scale, &latin_plan, mixed, UnicodeBuffer::new());
    let clusters: Vec<u32> = m_out.iter().map(|g| g.1).collect();
    assert_eq!(clusters, vec![0, 1, 2, 3, 4, 5, 8, 9, 10]);
}

#[test]
fn adr0449_i4_cold_buffer_unique_mutation_and_unsorted_coverage() {
    // Unsorted Coverage Format 1 ([9, 2, 40, 1, 5]): hb_bsearch checks index 2 (40) first,
    // misses 2, hits 9 only depending on binary search midpoint path; verify cold matches warm.
    let unsorted_cov = support::coverage(&[9, 2, 40, 1, 5]);
    let mut subst = Buf::new()
        .u16(1) // SingleSubst Format 1
        .u16(6) // coverage offset
        .i16(1); // deltaGlyphID
    subst = subst.bytes(&unsorted_cov);
    let sub1 = subst.done();

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"ccmp", vec![0]), (b"liga", vec![1])],
        &[
            support::lookup(1, 0, vec![sub1]),
            support::lookup(1, 0, vec![support::single_subst(&[(41, 42)])]),
        ],
    );
    let font_bytes = support::font(
        50,
        &[(0x61, 40), (0x62, 2), (0x63, 40), (0x64, 5)],
        &[500; 50],
        vec![(b"GSUB", gsub)],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let cold = shape_fresh(&font, &scale, &plan, b"abcdabcd");
    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        let (warm, nb) = shape_out(&font, &scale, &plan, b"abcdabcd", buf);
        assert_eq!(warm, cold);
        buf = nb;
    }
}
