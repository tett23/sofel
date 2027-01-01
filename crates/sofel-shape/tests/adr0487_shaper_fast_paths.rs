//! Integration parity tests for root ADR 0487 (I1..I3):
//! - I1: `arabic::joining` (Mongolian) and `arabic::joining_with_masks` (Arabic)
//!   with empty and non-empty pre/post contexts (`UnicodeBuffer::append`).
//! - I2: `indic::setup_masks` slice loop, `indic::update_consonant_positions_range`
//!   short warm `indic_pos` path (`has_indic_pos && end - start <= 8`), and
//!   `indic::initial_reordering_consonant_syllable` `ZWNJ` vs `ZWJ` handling.
//! - I3: `vowel_constraints::preprocess_vowel_constraints` (`FIRST_MASKS`, `len < 2`,
//!   2/3-char sequences, flag bypass), `khmer::setup_masks`, `myanmar::setup_masks`,
//!   and `myanmar::find_syllables` direct `shaper_category` read.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, GlyphInfo, GlyphPosition, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

#[derive(Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    flags: u32,
    x_advance: i32,
    y_advance: i32,
    x_offset: i32,
    y_offset: i32,
}

fn to_shaped(infos: &[GlyphInfo], positions: &[GlyphPosition]) -> Vec<ShapedGlyph> {
    infos
        .iter()
        .zip(positions.iter())
        .map(|(i, p)| ShapedGlyph {
            glyph: i.glyph,
            cluster: i.cluster,
            flags: i.flags.0,
            x_advance: p.x_advance,
            y_advance: p.y_advance,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        })
        .collect()
}

fn shape_out(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    items: &[(u32, u32)],
    flags: BufferFlags,
    reusable: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let mut buf = reusable.unwrap_or_default();
    buf.clear();
    buf.set_flags(flags);
    for &(cp, cl) in items {
        buf.push(cp, cl);
    }
    let out = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    let shaped = to_shaped(out.glyph_infos(), out.glyph_positions());
    (shaped, out.into_unicode())
}

fn script_layout(
    script: &[u8; 4],
    features: &[&[u8; 4]],
    lookups: Vec<support::LookupSpec>,
) -> Vec<u8> {
    let idx: Vec<u16> = (0..features.len() as u16).collect();
    let feats: Vec<(&[u8; 4], Vec<u16>)> = features
        .iter()
        .enumerate()
        .map(|(i, t)| (*t, vec![i as u16]))
        .collect();
    support::layout(
        &[
            (script, vec![support::lang(None, &idx)]),
            (b"DFLT", vec![support::lang(None, &idx)]),
        ],
        &feats,
        &lookups,
    )
}

fn make_arabic_font() -> Vec<u8> {
    // Beh (U+0628) -> gid 1; FVS1/Mongolian A (U+1820) -> gid 2; FVS1 (U+180B) -> gid 3;
    // Beh.isol/init/medi/fina -> 4..7; Mong.isol/init/medi/fina -> 8..11;
    // Beh + FVS-less Mark (U+0650 Kasra) -> gid 12.
    let map: &[(u32, u16)] = &[
        (0x0628, 1),
        (0x1820, 2),
        (0x180B, 3),
        (0x0650, 12),
        (0x200D, 13),
    ];
    let advances = vec![500u16; 14];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 3),
        (4, 1),
        (5, 1),
        (6, 1),
        (7, 1),
        (8, 1),
        (9, 1),
        (10, 1),
        (11, 1),
        (12, 3),
        (13, 1),
    ]);
    let feats: &[&[u8; 4]] = &[b"isol", b"init", b"medi", b"fina"];
    let idx: Vec<u16> = (0..4).collect();
    let feat_defs: Vec<(&[u8; 4], Vec<u16>)> = feats
        .iter()
        .enumerate()
        .map(|(i, t)| (*t, vec![i as u16]))
        .collect();
    let gsub = support::layout(
        &[
            (b"arab", vec![support::lang(None, &idx)]),
            (b"mong", vec![support::lang(None, &idx)]),
            (b"DFLT", vec![support::lang(None, &idx)]),
        ],
        &feat_defs,
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(1, 4), (2, 8)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 5), (2, 9)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 6), (2, 10)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 7), (2, 11)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(6, 7, -30)])],
    );
    support::font(
        14,
        map,
        &advances,
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    )
}

#[test]
fn adr0487_i1_arabic_joining_empty_and_nonempty_context_parity() {
    let font_bytes = make_arabic_font();
    let font = Font::new(&font_bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);

    for (tag, dir, cp, fvs) in [
        (*b"Arab", Direction::Rtl, 0x0628u32, 0x0650u32),
        (*b"Mong", Direction::Ltr, 0x1820u32, 0x180Bu32),
    ] {
        let props = ResolvedProperties {
            direction: dir,
            script: Some(Script::from_raw_tag(tag)),
            language: None,
        };
        let lazy = ShapePlan::new(inst, props.clone(), &[]);
        let eager = ShapePlan::new(inst, props, &[]).with_eager_lookups();

        // Empty context [0, 0]: isolated, medial, and mark/FVS sequence, cold and warm.
        let mut warm = UnicodeBuffer::new();
        for run in [
            vec![(cp, 0)],
            vec![(cp, 0), (fvs, 0), (cp, 2), (cp, 3)],
            vec![(0x200D, 0), (cp, 1), (0x200D, 2)],
        ] {
            let (exp, _) = shape_out(&font, &eager, &run, BufferFlags::DEFAULT, None);
            let (cold, _) = shape_out(&font, &lazy, &run, BufferFlags::DEFAULT, None);
            assert_eq!(cold, exp, "cold mismatch for {tag:?}");
            let (w_out, b_next) = shape_out(&font, &lazy, &run, BufferFlags::DEFAULT, Some(warm));
            assert_eq!(w_out, exp, "warm mismatch for {tag:?}");
            warm = b_next;
        }

        // Non-empty pre/post context via `UnicodeBuffer::append`.
        let mut src = UnicodeBuffer::new();
        for i in 0..5u32 {
            src.push(cp, i);
        }
        let mut buf_lazy = UnicodeBuffer::new();
        buf_lazy.append(&src, 1, 3);
        assert_eq!(buf_lazy.pre_context().len(), 1);
        assert_eq!(buf_lazy.post_context().len(), 2);

        let mut buf_eager = UnicodeBuffer::new();
        buf_eager.append(&src, 1, 3);

        let shaped_lazy = shape(inst, &scale, &lazy, buf_lazy);
        let out_lazy = to_shaped(shaped_lazy.glyph_infos(), shaped_lazy.glyph_positions());
        let shaped_eager = shape(inst, &scale, &eager, buf_eager);
        let out_eager = to_shaped(shaped_eager.glyph_infos(), shaped_eager.glyph_positions());
        assert_eq!(out_lazy, out_eager, "context parity mismatch for {tag:?}");
        // Both chars inside `[1..3]` have joining neighbors on both sides -> medial (gid 6 or 10).
        let medi_gid = if tag == *b"Arab" { 6 } else { 10 };
        assert_eq!(
            out_lazy.iter().map(|g| g.glyph).collect::<Vec<_>>(),
            vec![medi_gid, medi_gid]
        );
    }
}

fn make_indic_font() -> Vec<u8> {
    // Ka (0915)=1, Halant (094D)=2, ZWJ (200D)=3, ZWNJ (200C)=4,
    // A (0905)=5, AA (093E)=6, Ra (0930)=7, I (0907)=8,
    // Dotted circle (25CC)=9,
    // Half Ka=10, Ka+Halant+Ka lig=11, Ta_below=12, Anusvara (0902)=13, Ta (0924)=14.
    let map: &[(u32, u16)] = &[
        (0x0915, 1),
        (0x094D, 2),
        (0x200D, 3),
        (0x200C, 4),
        (0x0905, 5),
        (0x093E, 6),
        (0x0930, 7),
        (0x0907, 8),
        (0x25CC, 9),
        (0x0902, 13),
        (0x0924, 14),
    ];
    let advances = vec![500u16; 15];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 3),
        (3, 3),
        (4, 3),
        (5, 1),
        (6, 3),
        (7, 1),
        (8, 1),
        (9, 1),
        (10, 1),
        (11, 2),
        (12, 1),
        (13, 3),
        (14, 1),
    ]);
    let gsub = script_layout(
        b"dev2",
        &[b"blwf", b"half", b"cjct"],
        vec![
            // blwf: Ta + Halant -> Ta_below (gid 12)
            support::lookup(4, 0, vec![support::ligature_subst(14, &[(&[2], 12)])]),
            // half: Ka + Halant -> Half Ka (gid 10)
            support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 10)])]),
            // cjct: Half Ka + Ka -> Lig (gid 11)
            support::lookup(4, 0, vec![support::ligature_subst(10, &[(&[1], 11)])]),
        ],
    );
    let gpos = script_layout(
        b"dev2",
        &[b"abvm"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(
                &[(13, 0, 200)],
                &[(1, 250, 600), (11, 250, 600)],
            )],
        )],
    );
    support::font(
        15,
        map,
        &advances,
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    )
}

#[test]
fn adr0487_i2_indic_warm_pos_and_joiner_parity() {
    let font_bytes = make_indic_font();
    let font = Font::new(&font_bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Deva")),
        language: None,
    };
    let lazy = ShapePlan::new(inst, props.clone(), &[]);
    let eager = ShapePlan::new(inst, props, &[]).with_eager_lookups();

    // Short <= 8 char syllables (with repeated Ka), > 8 char syllable, ZWNJ vs ZWJ.
    let short_kk: Vec<(u32, u32)> = [0x0915u32, 0x094D, 0x0915, 0x0902]
        .into_iter()
        .enumerate()
        .map(|(i, c)| (c, i as u32))
        .collect();
    let short_zwnj: Vec<(u32, u32)> = [0x0915u32, 0x094D, 0x200C, 0x0915]
        .into_iter()
        .enumerate()
        .map(|(i, c)| (c, i as u32))
        .collect();
    let short_zwj: Vec<(u32, u32)> = [0x0915u32, 0x094D, 0x200D, 0x0915]
        .into_iter()
        .enumerate()
        .map(|(i, c)| (c, i as u32))
        .collect();
    let long_syl: Vec<(u32, u32)> = [
        0x0915u32, 0x094D, 0x0915, 0x094D, 0x0915, 0x094D, 0x0915, 0x094D, 0x0915, 0x0902,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, c)| (c, i as u32))
    .collect();

    let mut warm = UnicodeBuffer::new();
    for run in [&short_kk, &short_zwnj, &short_zwj, &long_syl] {
        let (exp, _) = shape_out(&font, &eager, run, BufferFlags::DEFAULT, None);
        let (cold, _) = shape_out(&font, &lazy, run, BufferFlags::DEFAULT, None);
        assert_eq!(cold, exp);
        let (w1, b1) = shape_out(&font, &lazy, run, BufferFlags::DEFAULT, Some(warm));
        assert_eq!(w1, exp);
        // Second warm pass hits already-populated `indic_pos` on <= 8 char syllables.
        let (w2, b2) = shape_out(&font, &lazy, run, BufferFlags::DEFAULT, Some(b1));
        assert_eq!(w2, exp);
        warm = b2;
    }

    // Verify ZWNJ leaves first Ka unligated while plain Ka+Halant+Ka forms ligature (gid 11).
    let (zwnj_out, _) = shape_out(&font, &lazy, &short_zwnj, BufferFlags::DEFAULT, None);
    let (kk_out, _) = shape_out(&font, &lazy, &short_kk, BufferFlags::DEFAULT, None);
    assert_eq!(zwnj_out[0].glyph, 1);
    assert_eq!(kk_out[0].glyph, 11);
}

#[test]
fn adr0487_i3_vowel_constraints_khmer_myanmar_parity() {
    let deva_bytes = make_indic_font();
    let deva_font = Font::new(&deva_bytes, 0).expect("valid font");
    let deva_inst = deva_font.default_instance();
    let deva_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Deva")),
        language: None,
    };
    let deva_lazy = ShapePlan::new(deva_inst, deva_props.clone(), &[]);
    let deva_eager = ShapePlan::new(deva_inst, deva_props, &[]).with_eager_lookups();
    type VowelCase<'a> = (&'a [(u32, u32)], BufferFlags, bool);
    let runs: &[VowelCase<'_>] = &[
        (&[], BufferFlags::DEFAULT, false),
        (&[(0x0905, 0)], BufferFlags::DEFAULT, false),
        (&[(0x0915, 0), (0x093E, 1)], BufferFlags::DEFAULT, false),
        (&[(0x0905, 0), (0x093E, 1)], BufferFlags::DEFAULT, true),
        (
            &[(0x0905, 0), (0x093E, 1)],
            BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE,
            false,
        ),
        (&[(0x0930, 0), (0x094D, 1)], BufferFlags::DEFAULT, false),
        (
            &[(0x0930, 0), (0x094D, 1), (0x0907, 2)],
            BufferFlags::DEFAULT,
            true,
        ),
    ];
    let mut warm = UnicodeBuffer::new();
    for &(run, flags, expects_dc) in runs {
        let (exp, _) = shape_out(&deva_font, &deva_eager, run, flags, None);
        let (cold, _) = shape_out(&deva_font, &deva_lazy, run, flags, None);
        assert_eq!(cold, exp);
        let (w_out, b_next) = shape_out(&deva_font, &deva_lazy, run, flags, Some(warm));
        assert_eq!(w_out, exp);
        warm = b_next;
        let has_dc = exp.iter().any(|g| g.glyph == 9);
        assert_eq!(has_dc, expects_dc);
    }

    // Khmer (`Khmr`) and Myanmar (`Mymr`) `setup_masks` + Myanmar `find_syllables`.
    for (tag, ot_script, items) in [
        (
            *b"Khmr",
            b"khmr",
            vec![
                (0x1780u32, 0u32), // Ka
                (0x17D2, 1),       // Coeng
                (0x1781, 2),       // Kha
                (0x17C1, 3),       // Sign E (pre-base)
            ],
        ),
        (
            *b"Mymr",
            b"mym2",
            vec![
                (0x1000u32, 0u32), // Ka
                (0x1039, 1),       // Virama
                (0x1001, 2),       // Kha
                (0x1031, 3),       // Vowel E (pre-base)
            ],
        ),
    ] {
        let map: &[(u32, u16)] = &[
            (items[0].0, 1),
            (items[1].0, 2),
            (items[2].0, 3),
            (items[3].0, 4),
        ];
        let advances = vec![500u16; 6];
        let gdef = support::gdef(&[(1, 1), (2, 3), (3, 1), (4, 3), (5, 1)]);
        let gsub = script_layout(
            ot_script,
            &[b"blwf", b"pref"],
            vec![
                support::lookup(4, 0, vec![support::ligature_subst(2, &[(&[3], 5)])]),
                support::lookup(1, 0, vec![support::single_subst(&[(4, 4)])]),
            ],
        );
        let bytes = support::font(6, map, &advances, vec![(b"GDEF", gdef), (b"GSUB", gsub)]);
        let f = Font::new(&bytes, 0).expect("valid font");
        let i = f.default_instance();
        let p = ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(tag)),
            language: None,
        };
        let l = ShapePlan::new(i, p.clone(), &[]);
        let e = ShapePlan::new(i, p, &[]).with_eager_lookups();
        let (exp, _) = shape_out(&f, &e, &items, BufferFlags::DEFAULT, None);
        let (cold, _) = shape_out(&f, &l, &items, BufferFlags::DEFAULT, None);
        assert_eq!(cold, exp, "cold mismatch for {tag:?}");
        let (_, b1) = shape_out(&f, &l, &items, BufferFlags::DEFAULT, None);
        let (w_out, _) = shape_out(&f, &l, &items, BufferFlags::DEFAULT, Some(b1));
        assert_eq!(w_out, exp, "warm mismatch for {tag:?}");
    }
}
