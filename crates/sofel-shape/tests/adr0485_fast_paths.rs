//! Integration parity tests for root ADR 0485 (I2 & I3):
//! - I2: Cold `buffer_mask_pair` (`(buf_or, buf_and)`), `M::range_mask(0, len)` fast path,
//!   and `cold_unique` + `(buf_or, buf_and)` invalidation on GSUB mutation and `stage.pause`.
//! - I3: `normalize` `(may_reorder, may_recompose)` split and `substitute_pre_short_cached_inner`
//!   `HAS_CONT` specialization across single-char decompositions, 1/2-mark asc/desc, CGJ, VS,
//!   `extra/*` scripts (incl. Hebrew GPOS/non-GPOS), and `finish_substitute_pre_short_fallback`.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_shape::{
    BufferFlags, Direction, Feature, GlyphInfo, GlyphPosition, ResolvedProperties, Scale, Script,
    ShapePlan, UnicodeBuffer, shape,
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

fn shape_with_plan_out(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    cps: &[u32],
    flags: BufferFlags,
    reusable: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let mut buf = reusable.unwrap_or_default();
    buf.clear();
    buf.set_flags(flags);
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
    let out = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    let shaped = to_shaped(out.glyph_infos(), out.glyph_positions());
    (shaped, out.into_unicode())
}

fn assert_cold_and_warm_parity(
    label: &str,
    font: &Font<'_>,
    props: ResolvedProperties,
    features: &[Feature],
    flags: BufferFlags,
    runs: &[&[u32]],
) {
    let inst = font.default_instance();
    let lazy_plan = ShapePlan::new(inst, props.clone(), features);
    let eager_plan = ShapePlan::new(inst, props, features).with_eager_lookups();

    let mut lazy_warm: Option<UnicodeBuffer> = None;
    let mut eager_warm: Option<UnicodeBuffer> = None;

    for (idx, cps) in runs.iter().enumerate() {
        let (lazy_cold, _) = shape_with_plan_out(font, &lazy_plan, cps, flags, None);
        let (eager_cold, _) = shape_with_plan_out(font, &eager_plan, cps, flags, None);
        assert_eq!(
            lazy_cold, eager_cold,
            "{label} run {idx}: cold lazy vs eager mismatch"
        );

        let (lazy_res, next_lazy) = shape_with_plan_out(font, &lazy_plan, cps, flags, lazy_warm);
        let (eager_res, next_eager) =
            shape_with_plan_out(font, &eager_plan, cps, flags, eager_warm);
        lazy_warm = Some(next_lazy);
        eager_warm = Some(next_eager);

        assert_eq!(
            lazy_res, lazy_cold,
            "{label} run {idx}: warm lazy vs cold lazy mismatch"
        );
        assert_eq!(
            eager_res, eager_cold,
            "{label} run {idx}: warm eager vs cold eager mismatch"
        );
    }
}

fn repeat_cps(pat: &[u32], repeats: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(pat.len() * repeats);
    for _ in 0..repeats {
        out.extend_from_slice(pat);
    }
    out
}

#[test]
fn adr0485_i2_cold_buf_masks_range_and_invalidation_parity() {
    // Font with `ss01` (bit-masked single subst), `liga` (GSUB mutating glyph count/masks),
    // `kern` (global GPOS), and `ss02` (user-disabled feature -> buf_or & mask == 0) across
    // Arabic (`stage.pause`), Indic (`stage.pause`), and Default scripts.
    let map: &[(u32, u16)] = &[
        (0x0061, 1),  // 'a'
        (0x0062, 2),  // 'b'
        (0x0063, 3),  // 'c'
        (0x0064, 4),  // 'd' (liga(1,2)->4)
        (0x0628, 5),  // Arabic Beh
        (0x062A, 6),  // Arabic Teh
        (0x0650, 7),  // Arabic Kasra
        (0x0915, 8),  // Devanagari Ka
        (0x094D, 9),  // Devanagari Virama
        (0x0937, 10), // Devanagari Ssa
        (0x093F, 11), // Devanagari Vowel I (pre-base reorder in pause)
    ];
    let advances = vec![500u16; 12];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 2),
        (5, 1),
        (6, 1),
        (7, 3),
        (8, 1),
        (9, 3),
        (10, 1),
        (11, 1),
    ]);
    let gsub = support::layout(
        &[
            (b"DFLT", vec![support::lang(None, &[0, 1, 2])]),
            (b"arab", vec![support::lang(None, &[0, 1, 2])]),
            (b"deva", vec![support::lang(None, &[0, 1, 2])]),
        ],
        &[(b"liga", vec![0]), (b"ss01", vec![1]), (b"ss02", vec![2])],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 4)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(3, 1), (5, 6)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(4, 2)])]),
        ],
    );

    let gpos = support::layout(
        &[
            (b"DFLT", vec![support::lang(None, &[0])]),
            (b"arab", vec![support::lang(None, &[0])]),
            (b"deva", vec![support::lang(None, &[0])]),
        ],
        &[(b"kern", vec![0])],
        &[support::lookup(
            2,
            0,
            vec![support::pair_pos(4, 1, -40), support::pair_pos(6, 6, -30)],
        )],
    );
    let bytes = support::font(
        12,
        map,
        &advances,
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("valid font");

    let dflt_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let arab_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Arab")),
        language: None,
    };
    let deva_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Deva")),
        language: None,
    };

    // Range feature `ss01` over partial range (`and == 0, or != 0`), full range (`and != 0`),
    // disabled `ss02` (`or == 0`), and `liga` mutation across <=32, 33..=128, >128 buffers.
    let partial_ss01 = Feature {
        tag: Tag::new(b"ss01"),
        value: 1,
        start: 1,
        end: 4,
    };
    let full_ss01 = Feature {
        tag: Tag::new(b"ss01"),
        value: 1,
        start: 0,
        end: u32::MAX,
    };
    let off_liga = Feature {
        tag: Tag::new(b"liga"),
        value: 0,
        start: 0,
        end: u32::MAX,
    };

    let run_10 = repeat_cps(&[0x61, 0x62, 0x63], 4); // 12 <= 32
    let run_60 = repeat_cps(&[0x61, 0x62, 0x63], 20); // 60 in 33..=128 (u128 cold)
    let run_150 = repeat_cps(&[0x61, 0x62, 0x63], 50); // 150 > 128

    for feats in [
        vec![],
        vec![partial_ss01],
        vec![full_ss01],
        vec![off_liga, partial_ss01],
    ] {
        assert_cold_and_warm_parity(
            "i2-dflt",
            &font,
            dflt_props.clone(),
            &feats,
            BufferFlags::DEFAULT,
            &[&run_10, &run_60, &run_150],
        );
    }

    // Arabic & Devanagari (`stage.pause` invalidation).
    let arab_12 = repeat_cps(&[0x0628, 0x0650, 0x062A], 4);
    let arab_60 = repeat_cps(&[0x0628, 0x0650, 0x062A], 20);
    assert_cold_and_warm_parity(
        "i2-arab",
        &font,
        arab_props,
        &[partial_ss01],
        BufferFlags::DEFAULT,
        &[&arab_12, &arab_60],
    );

    let deva_12 = repeat_cps(&[0x0915, 0x094D, 0x0937, 0x093F], 3);
    let deva_60 = repeat_cps(&[0x0915, 0x094D, 0x0937, 0x093F], 15);
    assert_cold_and_warm_parity(
        "i2-deva",
        &font,
        deva_props,
        &[full_ss01],
        BufferFlags::DEFAULT,
        &[&deva_12, &deva_60],
    );
}

#[test]
fn adr0485_i3_normalize_split_and_short_cached_continuations_matrix() {
    let map: &[(u32, u16)] = &[
        // Latin + marks + CGJ + VS + non-BMP single-char decompositions (ADR 0479 guard)
        (0x0061, 1), // 'a'
        (0x0065, 2), // 'e'
        (0x00E1, 3), // U+00E1
        (0x0301, 4), // combining acute (ccc 230, composable)
        (0x0316, 5), // combining grave accent below (ccc 220, non-composable)
        (0x0327, 6), // combining cedilla (ccc 202)
        (0x034F, 7), // CGJ
        (0x0350, 8), // combining right arrowhead above (ccc 230, non-composable)
        (0xFE00, 9), // VS1
        // Single-char decompositions from ADR 0479 regression guard (keep base+mark too)
        (0x0928, 10), // Devanagari Na
        (0x0929, 11), // Devanagari Nnna -> (0928, 093C)
        (0x09AF, 12), // Bengali Ya
        (0x09BC, 13), // Bengali Nukta (composable with 09AF -> 09DF)
        (0x09DF, 14), // Bengali Yya -> (09AF, 09BC)
        (0x093C, 15), // Devanagari Nukta
        (0x1B0E, 16), // Balinese -> (1B0D, 1B35)
        (0x1B0D, 17),
        (0x1B35, 18),
        (0x1026, 19), // Myanmar -> (1025, 102E)
        (0x1025, 20),
        (0x102E, 21),
        (0x1109A, 22), // Kaithi -> (11099, 110BA)
        (0x11099, 23),
        (0x110BA, 24),
        (0x105C9, 25), // Vithkuqi
        (0x11385, 26), // Tulu-Tigalari
        // Hebrew
        (0x05E9, 27), // Shin
        (0x05DC, 28), // Lamed
        (0x05D5, 29), // Vav
        (0x05DD, 30), // Final Mem
        (0x05B8, 31), // Qamats (mcc 21, HAS_HEBREW_COMPOSABLE)
        (0x05C1, 32), // Shin Dot (mcc 10, HAS_HEBREW_COMPOSABLE)
        (0x05B9, 33), // Holam (mcc 19, HAS_HEBREW_COMPOSABLE)
        (0x05BD, 34), // Meteg (ccc 22 -> mcc 25, non-composable)
        // Arabic
        (0x0628, 35), // Beh
        (0x062A, 36), // Teh
        (0x0650, 37), // Kasra (ccc 32 -> mcc 33)
        (0x064E, 38), // Fatha (ccc 30 -> mcc 31)
        (0x0653, 39), // Maddah (HAS_COMPOSABLE)
        // Devanagari / Khmer / Myanmar / Balinese clusters
        (0x0915, 40), // Ka
        (0x094D, 41), // Virama
        (0x0937, 42), // Ssa
        (0x1780, 43), // Khmer Ka
        (0x17BE, 44), // Khmer Split Vowel Oe (may_decompose_for_plan)
        (0x17C1, 45), // Khmer E
        (0x17CA, 46), // Khmer Triisap (ccc 7)
        (0x1000, 47), // Myanmar Ka
        (0x1039, 48), // Myanmar Virama
        (0x102D, 49), // Myanmar I
        (0x1B13, 50), // Balinese Ka
        (0x1B36, 51), // Balinese Ulu
    ];
    let advances = vec![500u16; 52];
    let mut classes = Vec::new();
    for g in 1u16..=51 {
        let cls = match g {
            4..=9 | 13 | 15 | 21 | 24 | 31..=34 | 37..=39 | 41 | 46 | 48 | 49 | 51 => 3,
            _ => 1,
        };
        classes.push((g, cls));
    }
    let gdef = support::gdef(&classes);
    let gpos_mark = support::simple_layout(
        &[b"mark"],
        vec![support::LookupSpec {
            ty: 4,
            flag: 0,
            mark_set: None,
            subtables: vec![support::mark_base(
                &[
                    (4, 0, 200),
                    (5, 0, -100),
                    (8, 0, 200),
                    (31, 0, -100),
                    (32, 0, 200),
                    (33, 0, 200),
                    (34, 0, -100),
                    (37, 0, -100),
                    (38, 0, 200),
                ],
                &[
                    (1, 250, 700),
                    (27, 250, 400),
                    (28, 250, 400),
                    (29, 250, 400),
                    (35, 250, 400),
                    (36, 250, 400),
                ],
            )],
        }],
    );
    let gsub_rtlm = support::layout(
        &[(b"arab", vec![support::lang(None, &[0])])],
        &[(b"rtlm", vec![0])],
        &[support::lookup(
            1,
            0,
            vec![support::single_subst(&[(35, 36)])],
        )],
    );

    let bytes_with_gpos = support::font(
        52,
        map,
        &advances,
        vec![
            (b"GDEF", gdef.clone()),
            (b"GPOS", gpos_mark),
            (b"GSUB", gsub_rtlm),
        ],
    );
    let font_with_gpos = Font::new(&bytes_with_gpos, 0).expect("valid gpos font");

    let bytes_no_gpos = support::font(52, map, &advances, vec![(b"GDEF", gdef)]);
    let font_no_gpos = Font::new(&bytes_no_gpos, 0).expect("valid no-gpos font");

    // 1. Default / Latn matrix: 1-mark non-composable, 2-mark asc/desc, CGJ, VS,
    //    fallback prefix restoration (`done > 0 && done < len` hitting VS or unmapped `0x200D`),
    //    plus single-char decompositions (must NEVER recompose).
    let latn_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let latn_1mark_noncomp = [0x0061, 0x0350];
    let latn_2mark_asc = [0x0061, 0x0316, 0x0350]; // 220 <= 230
    let latn_2mark_desc = [0x0061, 0x0350, 0x0316]; // 230 > 220 -> break
    let latn_cgj = [0x0061, 0x0350, 0x034F, 0x0316];
    let latn_vs = [0x0061, 0x0350, 0x0065, 0xFE00];
    let latn_composable = [0x0061, 0x0301];
    let latn_unmapped_zwj_fallback = [0x0061, 0x0350, 0x0065, 0x200D, 0x0061];
    let latn_long_1mark = repeat_cps(&[0x0061, 0x0350, 0x0065], 100);
    let single_char_decomps = [0x0929, 0x09DF, 0x1B0E, 0x1109A, 0x1026, 0x105C9, 0x11385];

    assert_cold_and_warm_parity(
        "i3-latn",
        &font_with_gpos,
        latn_props,
        &[],
        BufferFlags::DEFAULT,
        &[
            &latn_long_1mark, // warm up lazy_cache first too
            &latn_1mark_noncomp,
            &latn_2mark_asc,
            &latn_2mark_desc,
            &latn_cgj,
            &latn_vs,
            &latn_composable,
            &latn_unmapped_zwj_fallback,
            &single_char_decomps,
        ],
    );

    // 2. Hebrew GPOS mark vs non-GPOS mark:
    //    - 1 non-composable mark (`0x05BD`) -> short path
    //    - 1 composable mark (`0x05B8`) -> short path ONLY when `has_gpos_mark`
    //    - 2 marks asc (`0x05C1` mcc 10, `0x05B9` mcc 19) vs desc (`0x05B8` mcc 21, `0x05C1` mcc 10 -> fallback)
    //    - 3 marks asc (`0x05C1` mcc 10, `0x05B9` mcc 19, `0x05BD` mcc 25 -> `mcc_run_len >= 3` fallback)
    let hebr_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Hebr")),
        language: None,
    };
    let hebr_1noncomp = [0x05E9, 0x05BD];
    let hebr_1comp = [0x05E9, 0x05B8];
    let hebr_2asc = [0x05E9, 0x05C1, 0x05B9];
    let hebr_2desc = [0x05E9, 0x05B8, 0x05C1, 0x05DC, 0x05D5, 0x05B9, 0x05DD];
    let hebr_3asc = [0x05E9, 0x05C1, 0x05B9, 0x05BD];
    let hebr_long_warm = repeat_cps(&hebr_1comp, 140);

    for (label, f) in [
        ("i3-hebr-gpos", &font_with_gpos),
        ("i3-hebr-no-gpos", &font_no_gpos),
    ] {
        assert_cold_and_warm_parity(
            label,
            f,
            hebr_props.clone(),
            &[],
            BufferFlags::DEFAULT,
            &[
                &hebr_long_warm,
                &hebr_1noncomp,
                &hebr_1comp,
                &hebr_2asc,
                &hebr_2desc,
                &hebr_3asc,
            ],
        );
    }

    // 3. Arabic: 1-mark (takes short path), 2-mark (`mcc_run_len >= 2` -> fallback), ZWNJ
    //    (`HAS_DEFAULT_IGNORABLES` bypass), composable mark (`0x0653`), and `rtlm` preservation.
    let arab_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Arab")),
        language: None,
    };
    let arab_1mark = [0x0628, 0x0650, 0x062A];
    let arab_2mark = [0x0628, 0x064E, 0x0650, 0x062A];
    let arab_zwnj = [0x0628, 0x200C, 0x062A, 0x0650];
    let arab_comp = [0x0628, 0x0653];
    let arab_long = repeat_cps(&arab_1mark, 100);
    assert_cold_and_warm_parity(
        "i3-arab",
        &font_with_gpos,
        arab_props,
        &[],
        BufferFlags::DEFAULT,
        &[&arab_long, &arab_1mark, &arab_2mark, &arab_zwnj, &arab_comp],
    );

    // 4. Devanagari (`Indic`): non-decomposable cluster, ZWJ (`क्‍ष`), `0x09AF+0x09BC`, `0x09DF`.
    let deva_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Deva")),
        language: None,
    };
    let deva_short = [0x0915, 0x094D, 0x0937];
    let deva_zwj = [0x0915, 0x094D, 0x200D, 0x0937];
    let deva_nukta_comp = [0x09AF, 0x09BC];
    let deva_single_decomp = [0x09DF];
    let deva_long = repeat_cps(&deva_short, 90);
    assert_cold_and_warm_parity(
        "i3-deva",
        &font_with_gpos,
        deva_props,
        &[],
        BufferFlags::DEFAULT,
        &[
            &deva_long,
            &deva_short,
            &deva_zwj,
            &deva_nukta_comp,
            &deva_single_decomp,
        ],
    );

    // 5. Khmer (`0x17BE` split vowel fallback + non-split mark), Myanmar, Balinese.
    let khmr_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Khmr")),
        language: None,
    };
    let khmr_short = [0x1780, 0x17CA];
    let khmr_split = [0x1780, 0x17CA, 0x17BE];
    let khmr_long = repeat_cps(&khmr_short, 130);
    assert_cold_and_warm_parity(
        "i3-khmr",
        &font_with_gpos,
        khmr_props,
        &[],
        BufferFlags::DEFAULT,
        &[&khmr_long, &khmr_short, &khmr_split],
    );

    let mymr_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Mymr")),
        language: None,
    };
    let mymr_short = [0x1000, 0x1039, 0x1000, 0x102D];
    let mymr_long = repeat_cps(&mymr_short, 70);
    assert_cold_and_warm_parity(
        "i3-mymr",
        &font_with_gpos,
        mymr_props,
        &[],
        BufferFlags::DEFAULT,
        &[&mymr_long, &mymr_short],
    );

    let bali_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Bali")),
        language: None,
    };
    let bali_short = [0x1B13, 0x1B36];
    let bali_long = repeat_cps(&bali_short, 130);
    assert_cold_and_warm_parity(
        "i3-bali",
        &font_with_gpos,
        bali_props,
        &[],
        BufferFlags::DEFAULT,
        &[&bali_long, &bali_short],
    );
}
