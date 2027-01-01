//! Integration tests for ADR 0478:
//! - I1: Indic trigger skip (`SHAPER0 | HAS_BROKEN_SYLLABLE == 0`) and active-trigger parity.
//! - I2: Khmer, Myanmar, and USE trigger skip and active-trigger parity.
//! - I3: Dirty-flag gating for GDEF mark zeroing, fallback mark positioning, and GPOS attachment.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::{Font, HbScale};
use sofel_shape::{
    BufferFlags, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

type ShapeRow = Vec<(u32, u32, GlyphFlags, i32, i32, i32, i32)>;

fn shape_with_plan_out(
    font: &Font<'_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buf: UnicodeBuffer,
) -> (UnicodeBuffer, ShapeRow) {
    let g = shape(font.default_instance(), scale, plan, buf);
    let out = g
        .glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| {
            (
                i.glyph,
                i.cluster,
                i.flags,
                p.x_advance,
                p.y_advance,
                p.x_offset,
                p.y_offset,
            )
        })
        .collect();
    (g.into_unicode(), out)
}

fn assert_cold_and_warm_parity(
    font: &Font<'_>,
    scale: &Scale,
    script: &[u8; 4],
    warm_seed: &str,
    runs: &[&str],
    flags: BufferFlags,
) {
    let props = ResolvedProperties {
        script: Script::from_iso15924(script),
        language: None,
        direction: Direction::Ltr,
    };
    let fast = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = fast.clone().with_eager_lookups();

    for &run in runs {
        let mut bf = UnicodeBuffer::new();
        let mut be = UnicodeBuffer::new();
        bf.set_flags(flags);
        be.set_flags(flags);
        bf.push_utf8(run.as_bytes(), 0, None);
        be.push_utf8(run.as_bytes(), 0, None);
        let (_, of) = shape_with_plan_out(font, scale, &fast, bf);
        let (_, oe) = shape_with_plan_out(font, scale, &eager, be);
        assert_eq!(of, oe, "cold parity mismatch for {script:?} run {run:?}");
    }

    let mut bf = UnicodeBuffer::new();
    let mut be = UnicodeBuffer::new();
    for b in [&mut bf, &mut be] {
        b.set_flags(flags);
        b.push_utf8(warm_seed.repeat(16).as_bytes(), 0, None);
    }
    bf = shape_with_plan_out(font, scale, &fast, bf).0;
    be = shape_with_plan_out(font, scale, &eager, be).0;

    for &run in runs {
        for pass in 0..2 {
            bf.set_flags(flags);
            be.set_flags(flags);
            bf.push_utf8(run.as_bytes(), 0, None);
            be.push_utf8(run.as_bytes(), 0, None);
            let (bf_next, of) = shape_with_plan_out(font, scale, &fast, bf);
            let (be_next, oe) = shape_with_plan_out(font, scale, &eager, be);
            bf = bf_next;
            be = be_next;
            assert_eq!(
                of, oe,
                "warm pass {pass} parity mismatch for {script:?} run {run:?}"
            );
        }
    }
}

#[test]
fn adr0478_i1_indic_trigger_skip_and_active_parity() {
    let gsub = support::layout(
        &[
            (
                b"dev2",
                vec![support::lang(None, &[0, 1, 2, 3, 4, 5, 6, 7])],
            ),
            (
                b"deva",
                vec![support::lang(None, &[0, 1, 2, 3, 4, 5, 6, 7])],
            ),
        ],
        &[
            (b"rphf", vec![0]),
            (b"pref", vec![1]),
            (b"blwf", vec![2]),
            (b"pstf", vec![3]),
            (b"pres", vec![4]),
            (b"abvs", vec![5]),
            (b"blws", vec![6]),
            (b"akhn", vec![7]),
        ],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(3, &[(&[4], 12)])]),
            support::lookup(4, 0, vec![support::ligature_subst(4, &[(&[3], 13)])]),
            support::lookup(4, 0, vec![support::ligature_subst(4, &[(&[2], 14)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(6, 15)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(5, 16)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(7, 17)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(8, 18)])]),
            support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[4, 2], 19)])]),
        ],
    );
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 3),
        (5, 3),
        (6, 3),
        (7, 3),
        (8, 3),
        (9, 3),
        (10, 1),
        (11, 1),
        (12, 3),
        (13, 3),
        (14, 3),
        (15, 3),
        (16, 3),
        (17, 3),
        (18, 3),
        (19, 2),
    ]);
    let cmap = [
        (0x0905, 10), // अ
        (0x0915, 1),  // क
        (0x0924, 2),  // त
        (0x0930, 3),  // र
        (0x093C, 9),  // nukta
        (0x093E, 6),  // ा
        (0x093F, 5),  // ि (MPre)
        (0x0940, 7),  // ी
        (0x0941, 8),  // ु
        (0x094D, 4),  // ्
        (0x25CC, 11), // dotted circle
    ];
    let bytes = support::font(
        24,
        &cmap,
        &[600; 24],
        vec![(b"GDEF", gdef), (b"GSUB", gsub)],
    );
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let runs = [
        "क",
        "का",
        "की",
        "कु",
        "अ",
        "कि",
        "र्क",
        "क्त",
        "क्र",
        "्",
        "क़",
        "काा",
        "ककाकीर्कक्तकि",
    ];
    assert_cold_and_warm_parity(&font, &scale, b"Deva", "ककाकी", &runs, BufferFlags::DEFAULT);
}

#[test]
fn adr0478_i2_khmer_myanmar_use_trigger_skip_and_active_parity() {
    // Khmer
    let khmer_gsub = support::layout(
        &[(b"khmr", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"blwf", vec![0]), (b"pstf", vec![1]), (b"pres", vec![2])],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(4, &[(&[1], 10)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(2, 11)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(3, 12)])]),
        ],
    );
    let khmer_cmap = [
        (0x1780, 1), // ក
        (0x17B6, 2), // ា
        (0x17C1, 3), // េ (VPRE)
        (0x17D2, 4), // ្ (H)
        (0x25CC, 5),
    ];
    let khmer_bytes = support::font(16, &khmer_cmap, &[500; 16], vec![(b"GSUB", khmer_gsub)]);
    let khmer_font = Font::for_shaping(&khmer_bytes, 0).unwrap();
    assert_cold_and_warm_parity(
        &khmer_font,
        &Scale::unscaled(&khmer_font),
        b"Khmr",
        "កកា",
        &["ក", "កា", "កេ", "ក្ក", "្", "កកាកេក្ក"],
        BufferFlags::DEFAULT,
    );

    // Myanmar
    let mymr_gsub = support::layout(
        &[(b"mym2", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"blwf", vec![0]), (b"pstf", vec![1]), (b"pres", vec![2])],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(5, &[(&[1], 10)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(2, 11)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(3, 12)])]),
        ],
    );
    let mymr_cmap = [
        (0x1000, 1), // က
        (0x102C, 2), // ာ
        (0x1031, 3), // ေ (VPRE)
        (0x103B, 4), // ျ (MR)
        (0x1039, 5), // ္ (H)
        (0x25CC, 6),
    ];
    let mymr_bytes = support::font(16, &mymr_cmap, &[500; 16], vec![(b"GSUB", mymr_gsub)]);
    let mymr_font = Font::for_shaping(&mymr_bytes, 0).unwrap();
    assert_cold_and_warm_parity(
        &mymr_font,
        &Scale::unscaled(&mymr_font),
        b"Mymr",
        "ကကာ",
        &["က", "ကာ", "ကေ", "ကျ", "က္က", "္", "ကကာကေကျ"],
        BufferFlags::DEFAULT,
    );

    // USE (Balinese)
    let use_gsub = support::layout(
        &[(b"bali", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"rphf", vec![0]), (b"pstf", vec![1]), (b"pres", vec![2])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(4, 10)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(2, 11)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(3, 12)])]),
        ],
    );
    let use_cmap = [
        (0x1B03, 4), // ᬃ (R)
        (0x1B13, 1), // ᬓ
        (0x1B35, 2), // ᬵ
        (0x1B3E, 3), // ᬾ (VPRE)
        (0x1B44, 5), // ᭄
        (0x25CC, 6),
    ];
    let use_bytes = support::font(16, &use_cmap, &[500; 16], vec![(b"GSUB", use_gsub)]);
    let use_font = Font::for_shaping(&use_bytes, 0).unwrap();
    assert_cold_and_warm_parity(
        &use_font,
        &Scale::unscaled(&use_font),
        b"Bali",
        "ᬓᬵ",
        &["ᬓ", "ᬓᬵ", "ᬓᬾ", "ᬃᬓ", "ᬓ᭄ᬓ", "᭄", "ᬓᬓᬵᬓᬾᬃᬓ"],
        BufferFlags::DEFAULT,
    );
}

#[test]
fn adr0478_i3_dirty_flag_gating_marks_attach_and_fallback_parity() {
    // Part A: GDEF mark zeroing (both static GDEF class and GSUB-produced mark -> HAS_MARKS)
    // plus GPOS mark-to-base attachment (`HAS_GPOS_ATTACHMENT`) vs base-only runs.
    let gsub = support::simple_layout(
        &[b"ccmp"],
        vec![support::lookup(
            1,
            0,
            vec![support::single_subst(&[(3, 10)])],
        )],
    );
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(
                &[(2, 0, 0), (10, 0, 0)],
                &[(1, 100, 200)],
            )],
        )],
    );
    let gdef = support::gdef(&[(1, 1), (2, 3), (3, 1), (10, 3)]);
    let cmap = [(0x61, 1), (0x62, 2), (0x63, 3)];
    let bytes = support::font(
        16,
        &cmap,
        &[600; 16],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::for_shaping(&bytes, 0).unwrap();
    assert_cold_and_warm_parity(
        &font,
        &Scale::unscaled(&font),
        b"Latn",
        "aaaa",
        &["aa", "ab", "ac", "aabac"],
        BufferFlags::DEFAULT,
    );

    // Part B: Fallback mark positioning without GDEF/GPOS marks (tests `HAS_CONTINUATIONS`
    // and `HAS_DEFAULT_IGNORABLES` gating for `recategorize_marks` and `position_marks`).
    let fb_cmap = [
        (0x61, 1),   // a
        (0x62, 2),   // b
        (0x0301, 3), // combining acute accent (NonspacingMark)
        (0x034F, 4), // CGJ (default ignorable + hidden)
    ];
    let fb_bytes = support::font(8, &fb_cmap, &[500; 8], vec![]);
    let fb_font = Font::for_shaping(&fb_bytes, 0).unwrap();
    let fb_scale = Scale::new(HbScale::new(1000, 1000, fb_font.hb_units_per_em()), 16, 16);
    let fb_runs = ["ab", "a\u{0301}", "a\u{034F}b", "a\u{0301}b\u{0301}"];
    assert_cold_and_warm_parity(
        &fb_font,
        &fb_scale,
        b"Latn",
        "abab",
        &fb_runs,
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
    );
}
