//! Regression and parity tests for root ADR 0491 (`ColdBufferUnique::hit_mask_memo`,
//! `digest_second` with `HAS_DEFAULT_IGNORABLES`, and `apply_short_ligature_soa`).

#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_sign_loss
)]

mod support;

use sofel_font::{Font, read::Tag};
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, Feature, GlyphFlags, ResolvedProperties, Scale, Script,
    ShapePlan, UnicodeBuffer, shape,
};
use support::build::Buf;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    unsafe_to_break: bool,
    x_adv: i32,
    y_adv: i32,
    x_off: i32,
    y_off: i32,
}

fn collect_shaped(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    cl: ClusterLevel,
    flags: BufferFlags,
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(flags);
    buf.set_cluster_level(cl);
    for &(cp, cluster) in chars {
        buf.push(cp, cluster);
    }
    let out = shape(inst, &scale, plan, buf);
    let glyphs = out
        .glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(i, p)| ShapedGlyph {
            glyph: i.glyph,
            cluster: i.cluster,
            unsafe_to_break: i.flags.contains(GlyphFlags::UNSAFE_TO_BREAK),
            x_adv: p.x_advance,
            y_adv: p.y_advance,
            x_off: p.x_offset,
            y_off: p.y_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

/// Builds a GSUB/GPOS ChainedSequenceContextFormat3 subtable with shared coverages.
fn chain_fmt3_shared(
    bt_glyphs: &[u16],
    in_glyphs: &[u16],
    la_glyphs: &[u16],
    bt_repeat: usize,
    in_repeat: usize,
    la_repeat: usize,
    seq_idx: u16,
    target_lookup: u16,
) -> Vec<u8> {
    let bt_cov = support::coverage(bt_glyphs);
    let in_cov = support::coverage(in_glyphs);
    let la_cov = support::coverage(la_glyphs);
    let header_len = 2 + 2 + bt_repeat * 2 + 2 + in_repeat * 2 + 2 + la_repeat * 2 + 2 + 4;
    let bt_off = header_len as u16;
    let in_off = (header_len + bt_cov.len()) as u16;
    let la_off = (header_len + bt_cov.len() + in_cov.len()) as u16;
    let mut b = Buf::new().u16(3).u16(bt_repeat as u16);
    for _ in 0..bt_repeat {
        b = b.u16(bt_off);
    }
    b = b.u16(in_repeat as u16);
    for _ in 0..in_repeat {
        b = b.u16(in_off);
    }
    b = b.u16(la_repeat as u16);
    for _ in 0..la_repeat {
        b = b.u16(la_off);
    }
    b.u16(1)
        .u16(seq_idx)
        .u16(target_lookup)
        .bytes(&bt_cov)
        .bytes(&in_cov)
        .bytes(&la_cov)
        .done()
}

/// Builds GSUB/GPOS ContextFormat1 matching `[first, second]` and applying `target_lookup` at 0.
fn context_fmt1_two(first: u16, second: u16, target_lookup: u16) -> Vec<u8> {
    let cov = support::coverage(&[first]);
    let rule = Buf::new()
        .u16(2)
        .u16(1)
        .u16(second)
        .u16(0)
        .u16(target_lookup)
        .done();
    let rule_set = Buf::new().u16(1).u16(4).bytes(&rule).done();
    Buf::new()
        .u16(1)
        .u16(8)
        .u16(1)
        .u16((8 + cov.len()) as u16)
        .bytes(&cov)
        .bytes(&rule_set)
        .done()
}

/// Builds GSUB ReverseChainSingleFormat1 replacing `from -> to` when followed by `la`.
fn reverse_chain_single(from: u16, to: u16, la: u16) -> Vec<u8> {
    let cov = support::coverage(&[from]);
    let la_cov = support::coverage(&[la]);
    // header: fmt(2) + covOff(2) + btCount(2) + laCount(2) + laOff[0](2) + glyphCount(2) + sub[0](2) = 14
    let cov_off = 14u16;
    let la_off = cov_off + cov.len() as u16;
    Buf::new()
        .u16(1)
        .u16(cov_off)
        .u16(0)
        .u16(1)
        .u16(la_off)
        .u16(1)
        .u16(to)
        .bytes(&cov)
        .bytes(&la_cov)
        .done()
}

/// Builds GPOS MarkLigPosFormat1 (`type 5`) with 1 mark class.
fn mark_lig(marks: &[(u16, i16, i16)], ligs: &[(u16, &[(i16, i16)])]) -> Vec<u8> {
    let mut marks = marks.to_vec();
    marks.sort();
    let mut ligs = ligs.to_vec();
    ligs.sort_by_key(|l| l.0);
    let mcov = support::coverage(&marks.iter().map(|m| m.0).collect::<Vec<_>>());
    let lcov = support::coverage(&ligs.iter().map(|l| l.0).collect::<Vec<_>>());

    let mh = 2 + 4 * marks.len();
    let mut ma = Buf::new().u16(marks.len() as u16);
    let mut mbody = Vec::new();
    for &(_, x, y) in &marks {
        let off = mh + mbody.len();
        mbody.extend_from_slice(&Buf::new().u16(1).i16(x).i16(y).done());
        ma = ma.u16(0).u16(off as u16);
    }
    let mut ma = ma.done();
    ma.extend_from_slice(&mbody);

    let lah = 2 + 2 * ligs.len();
    let mut la = Buf::new().u16(ligs.len() as u16);
    let mut lbody = Vec::new();
    for &(_, comps) in &ligs {
        let attach_off = lah + lbody.len();
        la = la.u16(attach_off as u16);
        let ah = 2 + 2 * comps.len();
        let mut attach = Buf::new().u16(comps.len() as u16);
        let mut abody = Vec::new();
        for &(x, y) in comps {
            let off = ah + abody.len();
            abody.extend_from_slice(&Buf::new().u16(1).i16(x).i16(y).done());
            attach = attach.u16(off as u16);
        }
        let mut attach_bytes = attach.done();
        attach_bytes.extend_from_slice(&abody);
        lbody.extend_from_slice(&attach_bytes);
    }
    let mut la = la.done();
    la.extend_from_slice(&lbody);

    let h = 12usize;
    let mc = h;
    let lc = mc + mcov.len();
    let mo = lc + lcov.len();
    let lo = mo + ma.len();
    Buf::new()
        .u16(1)
        .u16(mc as u16)
        .u16(lc as u16)
        .u16(1)
        .u16(mo as u16)
        .u16(lo as u16)
        .bytes(&mcov)
        .bytes(&lcov)
        .bytes(&ma)
        .bytes(&la)
        .done()
}

/// Builds GDEF v1.2 with GlyphClassDef (format 2) and one MarkGlyphSet (set 0).
fn gdef_with_mark_set(classes: &[(u16, u16)], mark_set_glyphs: &[u16]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();
    let mcov = support::coverage(mark_set_glyphs);
    let msets = Buf::new().u16(1).u16(1).u32(8).bytes(&mcov).done();
    let cd_off = 14u16;
    let msets_off = cd_off + cd.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(msets_off)
        .bytes(&cd)
        .bytes(&msets)
        .done()
}

#[test]
fn adr0491_i1_cold_coverage_memo_parity_across_mutations() {
    // a->10, b->11, c->12, d->13, e->14, x->15, y->16, z->17
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x78, 15),
        (0x79, 16),
        (0x7A, 17),
    ];
    // Lookup 0 (GSUB Single): a(10) -> d(13) (mutates buffer -> ColdBufferUnique::invalidate)
    // Lookup 1 (GSUB Single, nested): c(12)/d(13) -> x(15)
    // Lookup 2 (GSUB Single, nested): d(13)/e(14) -> y(16)
    // Lookup 3 (GSUB ChainContext fmt 3): shared coverages + padding between sub0 and sub3
    // (multiple subtables >= 130 bytes apart so 64-slot `cov_keys` collisions also trigger).
    let sub0 = chain_fmt3_shared(&[11], &[12], &[13], 1, 1, 1, 0, 1);
    let sub1 = chain_fmt3_shared(&[11, 12], &[13], &[14], 1, 1, 1, 0, 1);
    let sub2 = chain_fmt3_shared(&[13], &[13], &[13], 2, 1, 1, 0, 1);
    // Include extra distinct glyphs in `sub_pad` (~130 bytes) so `sub3`'s coverage hits a
    // colliding 64-slot hash bucket relative to earlier subtables.
    let pad_glyphs: Vec<u16> = (30..92).collect();
    let sub_pad = chain_fmt3_shared(&pad_glyphs, &[17], &[17], 1, 1, 1, 0, 1);
    let sub3 = chain_fmt3_shared(&[13], &[13, 14], &[14], 1, 2, 2, 0, 2);
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"liga", vec![0]), (b"calt", vec![3])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 13)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(12, 15), (13, 15)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(13, 16), (14, 16)])]),
            support::lookup(6, 0, vec![sub0, sub1, sub2, sub_pad, sub3]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![
            support::lookup(2, 0, vec![support::pair_pos(16, 14, -40)]),
            support::lookup(
                8,
                0,
                vec![
                    chain_fmt3_shared(&[13], &[16], &[14], 1, 1, 1, 0, 0),
                    chain_fmt3_shared(&pad_glyphs, &[17], &[17], 1, 1, 1, 0, 0),
                    chain_fmt3_shared(&[16], &[14], &[14], 1, 1, 1, 0, 0),
                ],
            ),
        ],
    );
    let sfnt = support::font(
        100,
        &map,
        &[500; 100],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&sfnt, 0).expect("valid font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    // 40-glyph sequence (`len > 32`) exercises `N = 128` (`ensure_hashed`) and `cov_keys` slot collisions.
    let mut long_40: Vec<(u32, u32)> = Vec::new();
    for idx in 0..40u32 {
        let cp = match idx % 4 {
            0 => 0x61,
            1 => 0x64,
            2 => 0x65,
            _ => 0x63,
        };
        long_40.push((cp, idx));
    }
    let inputs: Vec<&[(u32, u32)]> = vec![
        &[(0x61, 0), (0x61, 1), (0x65, 2)],
        &[(0x62, 0), (0x63, 1), (0x64, 2)],
        &[(0x64, 0), (0x64, 1), (0x64, 2), (0x64, 3)],
        &long_40,
    ];
    for inp in inputs {
        let (ec, _) = collect_shaped(
            &font,
            &eager,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            None,
        );
        let (lc, _) = collect_shaped(
            &font,
            &lazy,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            None,
        );
        let (uc, _) = collect_shaped(
            &font,
            &lazy,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
            None,
        );
        assert_eq!(lc, ec, "cold vs eager mismatch (len={})", inp.len());
        assert_eq!(
            lc,
            uc,
            "cold !TRACK_UNSAFE vs TRACK_UNSAFE mismatch (len={})",
            inp.len()
        );
    }
}

#[test]
fn adr0491_i2_digest_second_default_ignorable_parity() {
    // a->10, A->11, e->12, x->13, y->14, lig(xy)->15, c->19, C->20,
    // ZWJ(200D)->16, ZWNJ(200C)->17, SHY(00AD)->18, m1(0301)->21, m2(0302)->22
    let map = [
        (0x61, 10),
        (0x41, 11),
        (0x65, 12),
        (0x78, 13),
        (0x79, 14),
        (0x63, 19),
        (0x43, 20),
        (0x200D, 16),
        (0x200C, 17),
        (0x00AD, 18),
        (0x0301, 21),
        (0x0302, 22),
    ];
    let gdef = gdef_with_mark_set(
        &[
            (10, 1),
            (11, 1),
            (12, 1),
            (13, 1),
            (14, 1),
            (15, 2),
            (19, 1),
            (20, 1),
            (21, 3),
            (22, 3),
        ],
        &[21], // mark set 0 retains m1(21) and skips m2(22)
    );
    let mut ctx_mark_set = support::lookup(
        6,
        0x0010, // USE_MARK_FILTERING_SET with mark_set = 0
        vec![chain_fmt3_shared(&[], &[19, 12], &[], 0, 2, 0, 0, 4)],
    );
    ctx_mark_set.mark_set = Some(0);

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2, 3, 4])])],
        &[
            (b"liga", vec![0]),
            (b"calt", vec![1]),
            (b"ccmp", vec![2]),
            (b"rlig", vec![3]),
            (b"rclt", vec![5]),
        ],
        &[
            // Lookup 0 (Ligature, IGNORE_MARKS 0x0008): x y -> 15
            support::lookup(4, 0x0008, vec![support::ligature_subst(13, &[(&[14], 15)])]),
            // Lookup 1 (Context fmt 1): [x, y] -> target Lookup 4
            support::lookup(5, 0, vec![context_fmt1_two(13, 14, 4)]),
            // Lookup 2 (Single): a(10) -> A(11)
            support::lookup(1, 0, vec![support::single_subst(&[(10, 11)])]),
            // Lookup 3 (ChainContext with USE_MARK_FILTERING_SET 0x0010): c e -> target Lookup 4
            ctx_mark_set,
            // Lookup 4 (nested Single): c(19) -> C(20), x(13) -> C(20)
            support::lookup(1, 0, vec![support::single_subst(&[(13, 20), (19, 20)])]),
            // Lookup 5 (ReverseChainSingle, Digest::full()): A(11) before e(12) -> C(20)
            support::lookup(8, 0x0008, vec![reverse_chain_single(11, 20, 12)]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![
            // PairPos with IGNORE_MARKS (0x0008)
            support::lookup(
                2,
                0x0008,
                vec![
                    support::pair_pos(13, 14, -80),
                    support::pair_pos(20, 12, -35),
                ],
            ),
        ],
    );
    let sfnt = support::font(
        32,
        &map,
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&sfnt, 0).expect("valid font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let cases: &[&[(u32, u32)]] = &[
        &[(0x61, 0), (0x200D, 1), (0x65, 2)], // a ZWJ e (ReverseChainSingle fires + PairPos)
        &[(0x61, 0), (0x200C, 1), (0x65, 2)], // a ZWNJ e
        &[(0x61, 0), (0x00AD, 1), (0x65, 2)], // a SHY e
        &[(0x78, 0), (0x200D, 1), (0x79, 2), (0x61, 3)], // x ZWJ y a (Ligature + ChainContext)
        &[(0x63, 0), (0x0302, 1), (0x200D, 2), (0x65, 3)], // c m2 ZWJ e (m2 skipped by MarkSet)
        &[(0x63, 0), (0x0301, 1), (0x200D, 2), (0x65, 3)], // c m1 ZWJ e (m1 blocks [c, e])
    ];
    let warmup: Vec<(u32, u32)> = vec![(0x61, 0); 20];
    let (_, mut warm_buf) = collect_shaped(
        &font,
        &lazy,
        &warmup,
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );

    for &inp in cases {
        let (ec, _) = collect_shaped(
            &font,
            &eager,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            None,
        );
        let (lc_cold, _) = collect_shaped(
            &font,
            &lazy,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            None,
        );
        let (lc_warm, b) = collect_shaped(
            &font,
            &lazy,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            Some(warm_buf),
        );
        warm_buf = b;
        let (uc, _) = collect_shaped(
            &font,
            &lazy,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
            None,
        );
        assert_eq!(lc_cold, ec, "cold default-ignorable mismatch for {inp:?}");
        assert_eq!(lc_warm, ec, "warm default-ignorable mismatch for {inp:?}");
        assert_eq!(
            lc_warm, uc,
            "!TRACK_UNSAFE vs TRACK_UNSAFE mismatch for {inp:?}"
        );
    }
}

#[test]
fn adr0491_i3_short_ligature_soa_cluster_level_and_mark_lig_parity() {
    // 1. GDEF + GPOS MarkLig (type 5) + all 4 ClusterLevels + partial feature range reuse.
    // f->10(base), i->11(base), l->12(base), m(0301)->13(mark), ff->20(lig), ffi->21(lig), fi->22(lig), fl->23(lig)
    let map = [(0x66, 10), (0x69, 11), (0x6C, 12), (0x0301, 13)];
    let gdef = support::gdef(&[
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 3),
        (20, 2),
        (21, 2),
        (22, 2),
        (23, 2),
    ]);
    let gsub = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(
                10,
                &[
                    (&[10, 11], 21), // ffi
                    (&[10], 20),     // ff
                    (&[11], 22),     // fi
                    (&[12], 23),     // fl
                ],
            )],
        )],
    );
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            5,
            0,
            vec![mark_lig(
                &[(13, 0, 100)],
                &[
                    (21, &[(120, 400), (240, 420), (360, 440)]),
                    (22, &[(80, 350), (180, 370)]),
                ],
            )],
        )],
    );
    let sfnt = support::font(
        32,
        &map,
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&sfnt, 0).expect("valid font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let cases: &[&[(u32, u32)]] = &[
        &[(0x66, 0), (0x66, 1), (0x69, 2), (0x0301, 3)], // ffi + mark -> GPOS MarkLig
        &[(0x66, 10), (0x69, 5), (0x66, 7), (0x6C, 3)],  // non-monotone clusters fi fl
        &[(0x66, 0), (0x66, 1), (0x66, 2), (0x69, 3)],   // ffff? -> ff(0,1) + fi(2,3)
    ];

    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        let warmup: Vec<(u32, u32)> = vec![(0x66, 0); 20];
        let (_, mut warm_buf) =
            collect_shaped(&font, &lazy, &warmup, cl, BufferFlags::DEFAULT, None);
        for &inp in cases {
            let (ec, _) = collect_shaped(&font, &eager, inp, cl, BufferFlags::DEFAULT, None);
            let (lc, b) =
                collect_shaped(&font, &lazy, inp, cl, BufferFlags::DEFAULT, Some(warm_buf));
            warm_buf = b;
            let (uc, _) = collect_shaped(
                &font,
                &lazy,
                inp,
                cl,
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                None,
            );
            assert_eq!(lc, ec, "warm short ligature mismatch for {cl:?}");
            assert_eq!(lc, uc, "TRACK_UNSAFE mismatch for {cl:?}");
        }
    }

    // Partial feature range: "liga" off on [0..2], on on [2..4], reusing warmed buffer!
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);
    let plan_feat = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(*b"Latn")),
            language: None,
        },
        &[Feature {
            tag: Tag::new(b"liga"),
            value: 0,
            start: 0,
            end: 2,
        }],
    );
    let mut warm_p = UnicodeBuffer::new();
    for i in 0..20 {
        warm_p.push(0x66, i);
    }
    let mut warm_p = shape(inst, &scale, &plan_feat, warm_p).into_unicode();
    for (i, &cp) in [0x66, 0x69, 0x66, 0x69].iter().enumerate() {
        warm_p.push(cp, i as u32);
    }
    let out = shape(inst, &scale, &plan_feat, warm_p);
    let got_glyphs: Vec<u32> = out.glyph_infos().iter().map(|g| g.glyph).collect();
    assert_eq!(
        got_glyphs,
        vec![10, 11, 22],
        "partial liga mask must preserve disabled prefix"
    );

    // 2. GDEF-absent ligatures: `NonspacingMark -> OtherLetter` promotion & `count == 1` fallback.
    // a->10, b->11, U+0301(NSM)->12, c->13; [a, b]->20, [NSM, a]->24, [c](count=1)->25.
    let no_gdef_map = [(0x61, 10), (0x62, 11), (0x0301, 12), (0x63, 13)];
    let mut lig_set_10 = support::ligature_subst(10, &[(&[11], 20)]);
    let _ = &mut lig_set_10;
    // Build single lookup with 1 subtable covering 10, 12, 13:
    let no_gdef_gsub = {
        let cov = support::coverage(&[10, 12, 13]);
        // Each LigatureSet: count=1, offset=4, ligGlyph, compCount, components...
        let ls0 = Buf::new().u16(1).u16(4).u16(20).u16(2).u16(11).done(); // [10, 11] -> 20
        let ls1 = Buf::new().u16(1).u16(4).u16(24).u16(2).u16(10).done(); // [12(NSM), 10] -> 24
        let ls2 = Buf::new().u16(1).u16(4).u16(25).u16(1).done(); // [13] -> 25 (count == 1)
        let h = 6 + 3 * 2;
        let cov_off = h as u16;
        let o0 = cov_off + cov.len() as u16;
        let o1 = o0 + ls0.len() as u16;
        let o2 = o1 + ls1.len() as u16;
        let sub = Buf::new()
            .u16(1)
            .u16(cov_off)
            .u16(3)
            .u16(o0)
            .u16(o1)
            .u16(o2)
            .bytes(&cov)
            .bytes(&ls0)
            .bytes(&ls1)
            .bytes(&ls2)
            .done();
        support::simple_layout(&[b"liga"], vec![support::lookup(4, 0, vec![sub])])
    };
    let no_gdef_sfnt = support::font(32, &no_gdef_map, &[500; 32], vec![(b"GSUB", no_gdef_gsub)]);
    let no_gdef_font = Font::new(&no_gdef_sfnt, 0).expect("valid font");
    let no_gdef_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let ng_lazy = ShapePlan::new(no_gdef_font.default_instance(), no_gdef_props.clone(), &[]);
    let ng_eager =
        ShapePlan::new(no_gdef_font.default_instance(), no_gdef_props, &[]).with_eager_lookups();

    let ng_warm_inp: Vec<(u32, u32)> = vec![(0x61, 0); 20];
    let (_, mut ng_warm) = collect_shaped(
        &no_gdef_font,
        &ng_lazy,
        &ng_warm_inp,
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    let ng_cases: &[&[(u32, u32)]] = &[
        &[(0x63, 0), (0x63, 1)],            // standalone count == 1 fallback
        &[(0x61, 0), (0x62, 1), (0x63, 2)], // mixed count >= 2 then count == 1
        &[(0x0301, 0), (0x61, 1)],          // GDEF-absent NonspacingMark + base -> lig 24
        &[(0x61, 0), (0x62, 1), (0x0301, 2), (0x61, 3)],
    ];
    for &inp in ng_cases {
        let (ec, _) = collect_shaped(
            &no_gdef_font,
            &ng_eager,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            None,
        );
        let (lc, b) = collect_shaped(
            &no_gdef_font,
            &ng_lazy,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            Some(ng_warm),
        );
        ng_warm = b;
        let (uc, _) = collect_shaped(
            &no_gdef_font,
            &ng_lazy,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
            None,
        );
        assert_eq!(lc, ec, "GDEF-absent / count==1 eager mismatch for {inp:?}");
        assert_eq!(
            lc, uc,
            "GDEF-absent / count==1 TRACK_UNSAFE mismatch for {inp:?}"
        );
    }
}
