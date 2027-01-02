//! Parity tests for root ADR 0493 (`apply_known_marks` MarkMark filtering-set &
//! MarkLig span>2 cluster paths, and `apply_short_warm_gsub` per-lookup ligatures).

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
use support::LookupSpec;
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

fn assert_warm_parity(
    label: &str,
    font: &Font<'_>,
    lazy: &ShapePlan,
    eager: &ShapePlan,
    chars: &[(u32, u32)],
) {
    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        let mut warm_buf = UnicodeBuffer::new();
        for pass in 0..3 {
            let (got, next) =
                collect_shaped(font, lazy, chars, cl, BufferFlags::DEFAULT, Some(warm_buf));
            warm_buf = next;
            let (exp_eager, _) = collect_shaped(font, eager, chars, cl, BufferFlags::DEFAULT, None);
            let (exp_unsafe, _) = collect_shaped(
                font,
                lazy,
                chars,
                cl,
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                None,
            );
            assert_eq!(got, exp_eager, "{label} pass={pass} cl={cl:?} vs eager");
            assert_eq!(got, exp_unsafe, "{label} pass={pass} cl={cl:?} vs unsafe");
        }
    }
}

fn gdef_with_mark_sets(classes: &[(u16, u16)], mark_sets: &[&[u16]]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();

    let mut covs = Vec::new();
    for s in mark_sets {
        covs.push(support::coverage(s));
    }
    let mgs_header = 4 + 4 * mark_sets.len();
    let mut off = mgs_header;
    let mut mgs = Buf::new().u16(1).u16(mark_sets.len() as u16);
    for c in &covs {
        mgs = mgs.u32(off as u32);
        off += c.len();
    }
    let mut mgs = mgs.done();
    for c in covs {
        mgs.extend_from_slice(&c);
    }

    let cd_off = 14u16;
    let mgs_off = cd_off + cd.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(mgs_off)
        .bytes(&cd)
        .bytes(&mgs)
        .done()
}

fn mark_lig(marks: &[(u16, i16, i16)], ligs: &[(u16, &[(i16, i16)])]) -> Vec<u8> {
    let mut marks = marks.to_vec();
    marks.sort();
    let mcov = support::coverage(&marks.iter().map(|m| m.0).collect::<Vec<_>>());
    let lcov = support::coverage(&ligs.iter().map(|l| l.0).collect::<Vec<_>>());

    let mh = 2 + 4 * marks.len();
    let mut ma = Buf::new().u16(marks.len() as u16);
    let mut mbody = Vec::new();
    for m in &marks {
        let off = mh + mbody.len();
        ma = ma.u16(0).u16(off as u16);
        mbody.extend_from_slice(&Buf::new().u16(1).i16(m.1).i16(m.2).done());
    }
    let mut ma = ma.done();
    ma.extend_from_slice(&mbody);

    let lh = 2 + 2 * ligs.len();
    let mut la = Buf::new().u16(ligs.len() as u16);
    let mut lbody = Vec::new();
    for (_, comps) in ligs {
        let la_off = lh + lbody.len();
        la = la.u16(la_off as u16);
        let ah = 2 + 2 * comps.len();
        let mut att = Buf::new().u16(comps.len() as u16);
        let mut abody = Vec::new();
        for &(x, y) in *comps {
            let aoff = ah + abody.len();
            att = att.u16(aoff as u16);
            abody.extend_from_slice(&Buf::new().u16(1).i16(x).i16(y).done());
        }
        lbody.extend_from_slice(&att.done());
        lbody.extend_from_slice(&abody);
    }
    let mut la = la.done();
    la.extend_from_slice(&lbody);

    let mc = 12usize;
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

#[test]
fn adr0493_i2_known_marks_mark_set_and_lig_components_parity() {
    // Glyphs: a=10(Base), b=11(Base), lig=25(Ligature), m0=20(Mark, in set 0),
    // m1=21(Mark, NOT in set 0 -> skipped by mkmk with mark_set=0), m2=22(Mark, in set 0).
    let gdef = gdef_with_mark_sets(
        &[(10, 1), (11, 1), (20, 3), (21, 3), (22, 3), (25, 2)],
        &[&[20, 22]],
    );
    let gsub = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(10, &[(&[11], 25)])],
        )],
    );
    let gpos = support::simple_layout(
        &[b"mark", b"mkmk"],
        vec![
            // Lookup 0: MarkLig(5) on lig=25 with 2 components, plus MarkBase(4) omitted -> separate
            support::lookup(
                5,
                0,
                vec![mark_lig(
                    &[(20, 5, 10), (21, 7, 12), (22, 9, 14)],
                    &[(25, &[(100, 500), (400, 500)])],
                )],
            ),
            // Lookup 1: MarkMark(6) with MARK_FILTERING_SET(0) and IGNORE_BASE_GLYPHS | IGNORE_LIGATURES (0x06).
            // OpenType clears IGNORE_FLAGS for MarkMark: intervening non-mark stops attachment, while skipped m1 does not.
            LookupSpec {
                ty: 6,
                flag: 0x06,
                mark_set: Some(0),
                subtables: vec![support::mark_base(&[(22, 0, -20)], &[(20, 0, 120)])],
            },
        ],
    );
    let bytes = support::font(
        32,
        &[
            (0x61, 10),
            (0x62, 11),
            (0x0300, 20),
            (0x0301, 21),
            (0x0302, 22),
        ],
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("valid font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    // Intervening non-mark (11 = 'b') stops MarkMark scan even with IGNORE_BASE_GLYPHS | IGNORE_LIGATURES (0x06);
    // intervening ignored mark (0x0301 = 21, not in set 0) is skipped so m2 attaches to m0;
    // span > 2 over ligature tests both `first_c == last_c` and distinct/reverse clusters.
    let inputs: &[&[(u32, u32)]] = &[
        &[(0x61, 0), (0x0300, 0), (0x62, 1), (0x0302, 1)],
        &[(0x61, 0), (0x62, 0), (0x0300, 0), (0x0301, 0), (0x0302, 0)],
        &[(0x61, 0), (0x62, 1), (0x0300, 2), (0x0301, 3), (0x0302, 4)],
        &[(0x61, 4), (0x62, 3), (0x0300, 2), (0x0301, 1), (0x0302, 0)],
    ];
    for (idx, &inp) in inputs.iter().enumerate() {
        assert_warm_parity(&format!("adr0493_i2_{idx}"), &font, &lazy, &eager, inp);
    }

    // Concrete attachment assertions for MarkMark flag=0x06:
    // 1. Intervening base `b=11` blocks `m2` (index 3) from attaching to `m0`: y_off remains 0.
    let (blocked, _) = collect_shaped(
        &font,
        &lazy,
        inputs[0],
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    assert_eq!(blocked[3].glyph, 22);
    assert_eq!((blocked[3].x_off, blocked[3].y_off), (0, 0));

    // 2. Skipped mark `m1=21` (not in set 0) allows `m2` (index 3 after [a,b]->25) to attach to `m0`:
    // m0 has y_off = 500 - 10 = 490 (MarkLig comp 0); m2 gets m0_y + (120 - (-20)) = 630!
    let (attached, _) = collect_shaped(
        &font,
        &lazy,
        inputs[1],
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    assert_eq!(attached[0].glyph, 25);
    assert_eq!(attached[3].glyph, 22);
    assert_eq!(attached[3].y_off, attached[1].y_off + 140);
}

#[test]
fn adr0493_i4_short_warm_later_ligature_with_feature_mask_parity() {
    // 1. Multi-lookup `no_pause` GSUB: Lookup 0 (`ccmp` SingleSubst 10->15) runs first (`first_hit`),
    // followed by Lookup 1 (`dlig` LigatureSubst [15, 11]->25) with non-global feature mask.
    let gsub_no_pause = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"ccmp", vec![0]), (b"dlig", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 15)])]),
            support::lookup(4, 0, vec![support::ligature_subst(15, &[(&[11], 25)])]),
        ],
    );
    let bytes_np = support::font(
        32,
        &[(0x61, 10), (0x62, 11)],
        &[500; 32],
        vec![(b"GSUB", gsub_no_pause)],
    );
    let font_np = Font::new(&bytes_np, 0).expect("valid font");
    let props_np = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let dlig = [Feature {
        tag: Tag::new(b"dlig"),
        value: 1,
        start: 2,
        end: 4,
    }];
    let lazy_np = ShapePlan::new(font_np.default_instance(), props_np.clone(), &dlig);
    let eager_np =
        ShapePlan::new(font_np.default_instance(), props_np.clone(), &dlig).with_eager_lookups();
    // Prefix glyphs 0..2 lack `dlig` mask (stay [15, 11]), glyphs 2..4 have `dlig` (ligate -> [25]).
    let inp_np = [(0x61, 0), (0x62, 1), (0x61, 2), (0x62, 3)];
    assert_warm_parity(
        "adr0493_i4_no_pause",
        &font_np,
        &lazy_np,
        &eager_np,
        &inp_np,
    );
    let (got_np, _) = collect_shaped(
        &font_np,
        &lazy_np,
        &inp_np,
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    let got_glyphs: Vec<u32> = got_np.iter().map(|g| g.glyph).collect();
    assert_eq!(got_glyphs, vec![15, 11, 25]);

    // 2. Staged GSUB (`Arab` shaper inserts stage pauses between `init`/`medi` and `rlig`/`liga`):
    // tests `apply_short_ligature_soa` inside the `stages` loop after stage pause.
    let gsub_arab = support::layout(
        &[(b"arab", vec![support::lang(None, &[0, 1])])],
        &[(b"init", vec![0]), (b"liga", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 15)])]),
            support::lookup(4, 0, vec![support::ligature_subst(15, &[(&[11], 25)])]),
        ],
    );
    let bytes_ar = support::font(
        32,
        &[(0x0628, 10), (0x062A, 11)], // Beh, Teh
        &[500; 32],
        vec![(b"GSUB", gsub_arab)],
    );
    let font_ar = Font::new(&bytes_ar, 0).expect("valid font");
    let props_ar = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Arab")),
        language: None,
    };
    let lazy_ar = ShapePlan::new(font_ar.default_instance(), props_ar.clone(), &[]);
    let eager_ar = ShapePlan::new(font_ar.default_instance(), props_ar, &[]).with_eager_lookups();
    let inp_ar = [(0x0628, 0), (0x062A, 1)];
    assert_warm_parity("adr0493_i4_stages", &font_ar, &lazy_ar, &eager_ar, &inp_ar);
    let (got_ar, _) = collect_shaped(
        &font_ar,
        &lazy_ar,
        &inp_ar,
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    let got_ar_glyphs: Vec<u32> = got_ar.iter().map(|g| g.glyph).collect();
    assert_eq!(got_ar_glyphs, vec![25]);

    // 3. GDEF-absent multi-lookup GSUB (`SingleSubst` -> `LigatureSubst`): covers
    // `count == 1` component fallback and `NonspacingMark -> OtherLetter` promotion
    // inside the `U8` post-`first_hit` path.
    let no_gdef_lig = {
        let cov = support::coverage(&[12, 13, 15]);
        let ls0 = Buf::new().u16(1).u16(4).u16(26).u16(2).u16(15).done(); // [12(NSM), 15] -> 26
        let ls1 = Buf::new().u16(1).u16(4).u16(27).u16(1).done(); // [13] -> 27 (count == 1)
        let ls2 = Buf::new().u16(1).u16(4).u16(25).u16(2).u16(11).done(); // [15, 11] -> 25
        let h = 6 + 3 * 2;
        let cov_off = h as u16;
        let o0 = cov_off + cov.len() as u16;
        let o1 = o0 + ls0.len() as u16;
        let o2 = o1 + ls1.len() as u16;
        Buf::new()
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
            .done()
    };
    let gsub_no_gdef = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"ccmp", vec![0]), (b"dlig", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 15)])]),
            support::lookup(4, 0, vec![no_gdef_lig]),
        ],
    );
    let bytes_ng = support::font(
        32,
        &[(0x61, 10), (0x62, 11), (0x0301, 12), (0x63, 13)],
        &[500; 32],
        vec![(b"GSUB", gsub_no_gdef)],
    );
    let font_ng = Font::new(&bytes_ng, 0).expect("valid font");
    let feat_all = [Feature {
        tag: Tag::new(b"dlig"),
        value: 1,
        start: 0,
        end: u32::MAX,
    }];
    let lazy_ng = ShapePlan::new(font_ng.default_instance(), props_np.clone(), &feat_all);
    let eager_ng = ShapePlan::new(font_ng.default_instance(), props_np.clone(), &feat_all)
        .with_eager_lookups();
    let ng_inputs: &[(&str, &[(u32, u32)], &[u32])] = &[
        ("adr0493_i4_ng_count1", &[(0x63, 0), (0x63, 1)], &[27, 27]),
        ("adr0493_i4_ng_nsm", &[(0x0301, 0), (0x61, 1)], &[26]),
        (
            "adr0493_i4_ng_mix",
            &[(0x61, 0), (0x62, 1), (0x63, 2)],
            &[25, 27],
        ),
    ];
    for &(lbl, inp, exp) in ng_inputs {
        assert_warm_parity(lbl, &font_ng, &lazy_ng, &eager_ng, inp);
        let (got, _) = collect_shaped(
            &font_ng,
            &lazy_ng,
            inp,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
            None,
        );
        let glyphs: Vec<u32> = got.iter().map(|g| g.glyph).collect();
        assert_eq!(glyphs, exp, "{lbl}");
    }

    // 4. `lig_props != 0` fallback in `U8`: `MultipleSubst` (10 -> [15, 16]) sets `lig_props != 0`,
    // forcing `LigatureSubst` ([15, 16] -> 25) to fall back cleanly to `run_short_gsub`.
    let gsub_mult_lig = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"ccmp", vec![0]), (b"dlig", vec![1])],
        &[
            support::lookup(2, 0, vec![support::multiple_subst(10, &[15, 16])]),
            support::lookup(4, 0, vec![support::ligature_subst(15, &[(&[16], 25)])]),
        ],
    );
    let bytes_ml = support::font(
        32,
        &[(0x61, 10)],
        &[500; 32],
        vec![(b"GSUB", gsub_mult_lig)],
    );
    let font_ml = Font::new(&bytes_ml, 0).expect("valid font");
    let lazy_ml = ShapePlan::new(font_ml.default_instance(), props_np.clone(), &feat_all);
    let eager_ml =
        ShapePlan::new(font_ml.default_instance(), props_np, &feat_all).with_eager_lookups();
    let inp_ml = [(0x61, 0), (0x61, 1)];
    assert_warm_parity(
        "adr0493_i4_lig_props",
        &font_ml,
        &lazy_ml,
        &eager_ml,
        &inp_ml,
    );
    let (got_ml, _) = collect_shaped(
        &font_ml,
        &lazy_ml,
        &inp_ml,
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    let glyphs_ml: Vec<u32> = got_ml.iter().map(|g| g.glyph).collect();
    assert_eq!(glyphs_ml, vec![25, 25]);
}
