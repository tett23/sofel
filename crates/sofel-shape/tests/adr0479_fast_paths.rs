//! Integration parity tests for root ADR 0479 (WARM shaping fast paths).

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
    BufferFlags, Direction, Feature, GlyphFlags, GlyphInfo, GlyphPosition, ResolvedProperties,
    Scale, Script, ShapePlan, UnicodeBuffer, shape,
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

fn push_cps(buf: &mut UnicodeBuffer, cps: &[u32]) {
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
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
    push_cps(&mut buf, cps);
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
fn adr0479_i1_normalize_deferred_round2_and_compose_bit_parity() {
    // Glyph map covers Latin bases/precomposed, combining marks (composable and
    // non-composable), CGJ, VS, Hebrew (with and without GPOS mark), Arabic,
    // and Devanagari codepoints.
    let map: &[(u32, u16)] = &[
        (0x0061, 1),  // 'a'
        (0x0065, 2),  // 'e'
        (0x00E1, 3),  // U+00E1 (a + acute)
        (0x00E9, 4),  // U+00E9 (e + acute)
        (0x0300, 5),  // combining grave (ccc 230, composable)
        (0x0301, 6),  // combining acute (ccc 230, composable)
        (0x0308, 7),  // combining diaeresis (ccc 230, composable)
        (0x0327, 8),  // combining cedilla (ccc 202, composable with c/s/etc.)
        (0x034F, 9),  // CGJ (HAS_CGJ)
        (0x0350, 10), // combining right arrowhead above (ccc 230, non-composable)
        (0x05D1, 11), // Hebrew Bet
        (0x05B4, 12), // Hebrew Hiriq (HAS_HEBREW_COMPOSABLE)
        (0x05BC, 13), // Hebrew Dagesh (HAS_HEBREW_COMPOSABLE)
        (0x0627, 14), // Arabic Alef
        (0x0653, 15), // Arabic Maddah Above (HAS_COMPOSABLE)
        (0x064E, 16), // Arabic Fatha
        (0x0915, 17), // Devanagari Ka
        (0x093C, 18), // Devanagari Nukta (HAS_COMPOSABLE)
        (0x094D, 19), // Devanagari Virama
        (0x0924, 20), // Devanagari Ta
        (0xFE00, 21), // VS1 (triggers has_vs)
    ];
    let advances = vec![500u16; 22];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 3),
        (6, 3),
        (7, 3),
        (8, 3),
        (9, 3),
        (10, 3),
        (11, 1),
        (12, 3),
        (13, 3),
        (14, 1),
        (15, 3),
        (16, 3),
        (17, 1),
        (18, 3),
        (19, 3),
        (20, 1),
    ]);

    // 1. Latin / Default script with GPOS mark + GSUB liga to exercise deferred
    //    have_output, Round 2 >= 2 vs len-1 + CGJ, and compose skip vs compose.
    let gpos_mark = support::simple_layout(
        &[b"mark"],
        vec![support::LookupSpec {
            ty: 4,
            flag: 0,
            mark_set: None,
            subtables: vec![support::mark_base(
                &[(5, 0, 200), (6, 0, 200), (10, 0, 200)],
                &[(1, 250, 700), (2, 250, 700)],
            )],
        }],
    );
    let bytes_latn = support::font(
        22,
        map,
        &advances,
        vec![(b"GDEF", gdef.clone()), (b"GPOS", gpos_mark)],
    );
    let font_latn = Font::new(&bytes_latn, 0).expect("valid latn font");

    let run_single_noncomp = [0x0061, 0x0350];
    let run_reorder_noncomp = [0x0061, 0x0350, 0x0327];
    let run_composable_pair = [0x0061, 0x0301];
    let run_cgj_len1 = [0x0061, 0x0301, 0x034F, 0x0327];
    let run_vs = [0x0061, 0xFE00, 0x0065];
    let run_precomposed = [0x00E1, 0x00E9];
    let long_mix = repeat_cps(&[0x0061, 0x0350, 0x0327, 0x0065, 0x0301, 0x0061], 50);

    assert_cold_and_warm_parity(
        "i1-latn",
        &font_latn,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(*b"Latn")),
            language: None,
        },
        &[],
        BufferFlags::DEFAULT,
        &[
            &run_single_noncomp,
            &run_reorder_noncomp,
            &run_composable_pair,
            &run_cgj_len1,
            &run_vs,
            &run_precomposed,
            &long_mix,
        ],
    );

    // 2. Hebrew with and without GPOS `mark` (exercises HAS_HEBREW_COMPOSABLE gating).
    let bytes_hebr_no_gpos = support::font(22, map, &advances, vec![(b"GDEF", gdef.clone())]);
    let font_hebr_no_gpos = Font::new(&bytes_hebr_no_gpos, 0).expect("valid hebr no-gpos font");
    let hebr_gpos = support::simple_layout(
        &[b"mark"],
        vec![support::LookupSpec {
            ty: 4,
            flag: 0,
            mark_set: None,
            subtables: vec![support::mark_base(
                &[(12, 0, -100), (13, 0, 200)],
                &[(11, 250, 400)],
            )],
        }],
    );
    let bytes_hebr_gpos = support::font(
        22,
        map,
        &advances,
        vec![(b"GDEF", gdef.clone()), (b"GPOS", hebr_gpos)],
    );
    let font_hebr_gpos = Font::new(&bytes_hebr_gpos, 0).expect("valid hebr gpos font");

    let hebr_run1 = [0x05D1, 0x05BC, 0x05B4];
    let hebr_run2 = [0x05D1, 0x05B4];
    let hebr_long = repeat_cps(&hebr_run1, 100);
    let hebr_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Hebr")),
        language: None,
    };
    assert_cold_and_warm_parity(
        "i1-hebr-no-gpos",
        &font_hebr_no_gpos,
        hebr_props.clone(),
        &[],
        BufferFlags::DEFAULT,
        &[&hebr_run1, &hebr_run2, &hebr_long],
    );
    assert_cold_and_warm_parity(
        "i1-hebr-gpos",
        &font_hebr_gpos,
        hebr_props,
        &[],
        BufferFlags::DEFAULT,
        &[&hebr_run1, &hebr_run2, &hebr_long],
    );

    // 3. Arabic & Devanagari marks with HAS_COMPOSABLE + Round 2 reordering.
    let bytes_plain = support::font(22, map, &advances, vec![(b"GDEF", gdef)]);
    let font_plain = Font::new(&bytes_plain, 0).expect("valid plain font");
    let arab_marks = [0x0627, 0x0653, 0x064E];
    let arab_long = repeat_cps(&arab_marks, 90);
    assert_cold_and_warm_parity(
        "i1-arab",
        &font_plain,
        ResolvedProperties {
            direction: Direction::Rtl,
            script: Some(Script::from_raw_tag(*b"Arab")),
            language: None,
        },
        &[],
        BufferFlags::DEFAULT,
        &[&arab_marks, &arab_long],
    );
    let deva_marks = [0x0915, 0x093C, 0x094D, 0x0924];
    let deva_long = repeat_cps(&deva_marks, 70);
    assert_cold_and_warm_parity(
        "i1-deva",
        &font_plain,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(*b"Deva")),
            language: None,
        },
        &[],
        BufferFlags::DEFAULT,
        &[&deva_marks, &deva_long],
    );
}

#[test]
fn adr0479_i2_default_ltr_fusion_rtlm_guard_and_propagate_flags_parity() {
    let mut map: Vec<(u32, u16)> = (b'a'..=b'z')
        .enumerate()
        .map(|(i, c)| (u32::from(c), (i + 1) as u16))
        .collect();
    map.push((b' ' as u32, 27));
    map.push((b'(' as u32, 28));
    map.push((b')' as u32, 29));
    map.push((0x00E9, 30)); // non-ASCII 'é'
    map.push((0x0628, 31)); // Arabic Beh
    let advances = vec![500u16; 32];

    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (28, 1), (29, 1), (30, 1), (31, 1)]);
    // GSUB: liga "ab" -> glyph 3, single_subst rtlm '(' -> glyph 29, smcp 'a' -> glyph 26
    let gsub = support::simple_layout(
        &[b"liga", b"rtlm", b"smcp"],
        vec![
            support::LookupSpec {
                ty: 4,
                flag: 0,
                mark_set: None,
                subtables: vec![support::ligature_subst(1, &[(&[2], 3)])],
            },
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(28, 29)])],
            },
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(1, 26)])],
            },
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::LookupSpec {
            ty: 2,
            flag: 0,
            mark_set: None,
            subtables: vec![support::pair_pos(1, 2, -40)],
        }],
    );

    let bytes_with_gdef = support::font(
        32,
        &map,
        &advances,
        vec![
            (b"GDEF", gdef),
            (b"GSUB", gsub.clone()),
            (b"GPOS", gpos.clone()),
        ],
    );
    let font_with_gdef = Font::new(&bytes_with_gdef, 0).expect("valid gdef font");

    let bytes_no_gdef = support::font(32, &map, &advances, vec![(b"GSUB", gsub), (b"GPOS", gpos)]);
    let font_no_gdef = Font::new(&bytes_no_gdef, 0).expect("valid no-gdef font");

    let ascii_short: Vec<u32> = b"ab ca bc".iter().map(|&b| u32::from(b)).collect();
    let ascii_long = repeat_cps(&ascii_short, 40);
    let mixed_non_ascii: Vec<u32> = vec![b'a' as u32, b'b' as u32, 0x00E9, b'c' as u32];

    let latn_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };

    // 1. Default LTR fused ASCII fast path with and without GDEF.
    for (tag, font) in [("with-gdef", &font_with_gdef), ("no-gdef", &font_no_gdef)] {
        assert_cold_and_warm_parity(
            &format!("i2-default-ltr-{tag}"),
            font,
            latn_props.clone(),
            &[],
            BufferFlags::DEFAULT,
            &[&ascii_short, &ascii_long, &mixed_non_ascii],
        );
    }

    // 2. Ranged user feature disables the `!has_range_user_features` fusion guard.
    let ranged_feat = Feature {
        tag: Tag::new(b"smcp"),
        value: 1,
        start: 1,
        end: 5,
    };
    assert_cold_and_warm_parity(
        "i2-ranged-feature",
        &font_with_gdef,
        latn_props.clone(),
        &[ranged_feat],
        BufferFlags::DEFAULT,
        &[&ascii_short, &ascii_long],
    );

    // 3. `frac` feature disables `!has_frac` guard.
    let frac_feat = Feature::new(Tag::new(b"frac"), 1);
    assert_cold_and_warm_parity(
        "i2-frac-feature",
        &font_with_gdef,
        latn_props.clone(),
        &[frac_feat],
        BufferFlags::DEFAULT,
        &[&ascii_short],
    );

    // 4. RTL `rotate_chars` both with `rtlm` disabled (`rtlm_mask == 0`) and enabled (`rtlm_mask != 0`),
    //    including an unmapped codepoint so the `substitute_pre_short_cached` fallback preserves `rtlm_mask`.
    let rtl_parens = [b'(' as u32, 0x0628, b')' as u32];
    let mut rtl_parens_unmapped = rtl_parens.to_vec();
    rtl_parens_unmapped.push(0x06FE);
    let arab_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Arab")),
        language: None,
    };
    assert_cold_and_warm_parity(
        "i2-rtl-no-rtlm",
        &font_with_gdef,
        arab_props.clone(),
        &[Feature::new(Tag::new(b"rtlm"), 0)],
        BufferFlags::DEFAULT,
        &[&rtl_parens],
    );
    assert_cold_and_warm_parity(
        "i2-rtl-with-rtlm",
        &font_with_gdef,
        arab_props,
        &[Feature::new(Tag::new(b"rtlm"), 1)],
        BufferFlags::DEFAULT,
        &[&rtl_parens, &rtl_parens_unmapped],
    );

    // 5. `propagate_flags::<false>` equivalence with `PRODUCE_UNSAFE_TO_CONCAT`
    //    (ignoring UNSAFE_TO_CONCAT bit while requiring identical glyph/cluster/pos
    //    and UNSAFE_TO_BREAK), on both distinct clusters and shared clusters.
    let inst = font_with_gdef.default_instance();
    let plan = ShapePlan::new(inst, latn_props, &[]);
    let mut b_default = UnicodeBuffer::new();
    let mut b_tracked = UnicodeBuffer::new();
    b_tracked.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    // Shared clusters on first two codepoints to hit `propagate_flags` cluster merge.
    for (cp, cl) in [
        (b'a' as u32, 0u32),
        (b'b' as u32, 0),
        (b' ' as u32, 2),
        (b'a' as u32, 3),
    ] {
        b_default.push(cp, cl);
        b_tracked.push(cp, cl);
    }
    let out_def = shape(inst, &Scale::unscaled(&font_with_gdef), &plan, b_default);
    let out_trk = shape(inst, &Scale::unscaled(&font_with_gdef), &plan, b_tracked);
    let g_def = to_shaped(out_def.glyph_infos(), out_def.glyph_positions());
    let mut g_trk = to_shaped(out_trk.glyph_infos(), out_trk.glyph_positions());
    for g in &mut g_trk {
        g.flags &= GlyphFlags::UNSAFE_TO_BREAK.0;
    }
    assert_eq!(g_def, g_trk, "i2 propagate_flags::<false> vs tracked");
}

#[test]
fn adr0479_i3_short_cached_setup_masks_no_short_circuit_and_fallback_parity() {
    // Glyph map includes Arabic letters + decomposable Alef Madda (U+0622),
    // Devanagari letters + decomposable Nna (U+0929), and Khmer letters.
    let map: &[(u32, u16)] = &[
        (0x0627, 1), // Alef
        (0x0628, 2), // Beh
        (0x062A, 3), // Teh
        (0x0622, 4), // Alef with Madda Above (decomposable -> fallback)
        (0x0653, 5), // Maddah Above
        (0x0915, 6), // Devanagari Ka
        (0x0924, 7), // Devanagari Ta
        (0x093E, 8), // Devanagari Aa sign
        (0x0929, 9), // Devanagari Nnna (0928 + 093C, decomposable -> fallback)
        (0x0928, 10),
        (0x093C, 11),
        (0x1780, 12), // Khmer Ka
        (0x17B6, 13), // Khmer Aa
    ];
    let advances = vec![500u16; 16];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 3),
        (6, 1),
        (7, 1),
        (8, 2),
        (9, 1),
        (10, 1),
        (11, 3),
        (12, 1),
        (13, 2),
    ]);

    // Arabic GSUB init/medi/fina/isol so `setup_masks` assigns distinct positional masks.
    let arab_gsub = support::simple_layout(
        &[b"init", b"medi", b"fina", b"isol"],
        vec![
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(2, 14)])],
            },
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(2, 15)])],
            },
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(2, 3)])],
            },
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(1, 1)])],
            },
        ],
    );
    let bytes_arab = support::font(
        16,
        map,
        &advances,
        vec![(b"GDEF", gdef.clone()), (b"GSUB", arab_gsub)],
    );
    let font_arab = Font::new(&bytes_arab, 0).expect("valid arab font");

    // Warm length >= 256 non-decomposable Arabic run -> hits substitute_pre_short_cached
    // with setup_masks pre-applied, plus a trailing-fallback run containing mapped U+0622
    // (short-circuits under `NormalizationMode::Auto`) and unmapped U+06FE to exercise
    // SAVE_ORIG_CP restore.
    let arab_clean_long = repeat_cps(&[0x0628, 0x062A, 0x0627], 100);
    let mut arab_fallback_decomp = repeat_cps(&[0x0628, 0x062A, 0x0627], 100);
    arab_fallback_decomp.extend_from_slice(&[0x0622, 0x0628, 0x06FE, 0x062A]);
    assert_cold_and_warm_parity(
        "i3-arab-short-cached",
        &font_arab,
        ResolvedProperties {
            direction: Direction::Rtl,
            script: Some(Script::from_raw_tag(*b"Arab")),
            language: None,
        },
        &[],
        BufferFlags::DEFAULT,
        &[&arab_clean_long, &arab_fallback_decomp],
    );
    assert_cold_and_warm_parity(
        "i3-arab-rtlm-fallback",
        &font_arab,
        ResolvedProperties {
            direction: Direction::Rtl,
            script: Some(Script::from_raw_tag(*b"Arab")),
            language: None,
        },
        &[Feature::new(Tag::new(b"rtlm"), 1)],
        BufferFlags::DEFAULT,
        &[&arab_clean_long, &arab_fallback_decomp],
    );

    // Devanagari without GPOS (`fallback_mark_positioning = true`):
    // `ComposedDiacriticsNoShortCircuit` still hits `substitute_pre_short_cached`
    // for non-decomposable runs, and falls back + `recategorize_marks` when `0x0929` appears.
    let deva_gsub = support::simple_layout(
        &[b"pres"],
        vec![support::LookupSpec {
            ty: 4,
            flag: 0,
            mark_set: None,
            subtables: vec![support::ligature_subst(6, &[(&[7], 14)])],
        }],
    );
    let bytes_deva = support::font(
        16,
        map,
        &advances,
        vec![(b"GDEF", gdef.clone()), (b"GSUB", deva_gsub)],
    );
    let font_deva = Font::new(&bytes_deva, 0).expect("valid deva font");

    let deva_clean_long = repeat_cps(&[0x0915, 0x0924, 0x093E], 100);
    let mut deva_fallback = repeat_cps(&[0x0915, 0x0924], 95);
    deva_fallback.extend_from_slice(&[0x0929, 0x0915]);
    assert_cold_and_warm_parity(
        "i3-deva-no-short-circuit",
        &font_deva,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(*b"Deva")),
            language: None,
        },
        &[],
        BufferFlags::DEFAULT,
        &[&deva_clean_long, &deva_fallback],
    );

    // Khmer (`ComposedDiacriticsNoShortCircuit`).
    let bytes_khmr = support::font(16, map, &advances, vec![(b"GDEF", gdef)]);
    let font_khmr = Font::new(&bytes_khmr, 0).expect("valid khmr font");
    let khmr_long = repeat_cps(&[0x1780, 0x17B6], 140);
    assert_cold_and_warm_parity(
        "i3-khmr-no-short-circuit",
        &font_khmr,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(*b"Khmr")),
            language: None,
        },
        &[],
        BufferFlags::DEFAULT,
        &[&khmr_long],
    );
}
