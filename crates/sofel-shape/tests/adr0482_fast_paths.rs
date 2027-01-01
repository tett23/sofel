//! Invariant tests for ADR 0482 (`RuleForeCache`, `apply_lookup_from_slice` direct apply,
//! `Candidates`/`Rules::is_ready`, `PairCache::bind` deferral, and `apply_short_warm_gsub`).

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod support;

#[path = "support/chain.rs"]
mod chain;

use sofel_font::{Font, HbScale};
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::{
    font, gdef, lang, layout, ligature_subst, lookup, multiple_subst, pair_pos, simple_layout,
    single_pos, single_subst,
};

struct ShapedOut {
    infos: Vec<(u32, u32, u32)>,
    pos: Vec<(i32, i32, i32, i32)>,
    buf: UnicodeBuffer,
}

fn collect_out(out: sofel_shape::GlyphBuffer) -> ShapedOut {
    let infos: Vec<_> = out
        .glyph_infos()
        .iter()
        .map(|i| (i.glyph, i.cluster, i.flags.0))
        .collect();
    let pos: Vec<_> = out
        .glyph_positions()
        .iter()
        .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
        .collect();
    ShapedOut {
        infos,
        pos,
        buf: out.into_unicode(),
    }
}

fn shape_cold_and_warm_vs_eager(
    font_bytes: &[u8],
    flags: BufferFlags,
    warmup: &[&str],
    inputs: &[&str],
    script_tag: &[u8; 4],
    dir: Direction,
) {
    let f = Font::for_shaping(font_bytes, 0).expect("valid test font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let props = ResolvedProperties {
        script: Script::from_iso15924(script_tag),
        language: None,
        direction: dir,
    };
    let eager_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]).with_eager_lookups();

    // Cold path: fresh lazy plan and fresh buffer per input.
    for text in inputs {
        let cold_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]);
        let mut cold_buf = UnicodeBuffer::new();
        cold_buf.set_flags(flags);
        cold_buf.push_utf8(text.as_bytes(), 0, None);
        let cold = collect_out(shape(f.default_instance(), &scale, &cold_plan, cold_buf));

        let mut eager_buf = UnicodeBuffer::new();
        eager_buf.set_flags(flags);
        eager_buf.push_utf8(text.as_bytes(), 0, None);
        let eager = collect_out(shape(f.default_instance(), &scale, &eager_plan, eager_buf));

        assert_eq!(cold.infos, eager.infos, "cold info mismatch for {text:?}");
        assert_eq!(cold.pos, eager.pos, "cold pos mismatch for {text:?}");
    }

    // Warm path: single reused buffer across warmup and all inputs.
    let lazy_plan = ShapePlan::new(f.default_instance(), props, &[]);
    let mut lazy_buf = UnicodeBuffer::new();
    for w in warmup {
        lazy_buf.set_flags(flags);
        lazy_buf.push_utf8(w.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &lazy_plan, lazy_buf);
        lazy_buf = out.into_unicode();
    }

    for text in inputs {
        lazy_buf.set_flags(flags);
        lazy_buf.push_utf8(text.as_bytes(), 0, None);
        let lazy = collect_out(shape(f.default_instance(), &scale, &lazy_plan, lazy_buf));
        lazy_buf = lazy.buf;

        let mut eager_buf = UnicodeBuffer::new();
        eager_buf.set_flags(flags);
        eager_buf.push_utf8(text.as_bytes(), 0, None);
        let eager = collect_out(shape(f.default_instance(), &scale, &eager_plan, eager_buf));

        assert_eq!(lazy.infos, eager.infos, "warm info mismatch for {text:?}");
        assert_eq!(lazy.pos, eager.pos, "warm pos mismatch for {text:?}");
    }
}

#[test]
fn adr0482_i1_rule_classes_props0_output_soa_and_single_rec_direct() {
    // 'a'->10 (cls 1), 'b'->11 (cls 2), 'c'->12 (cls 3), 'd'->13 (cls 4),
    // 'e'->14 (cls 5), 'f'->15 (cls 6), 'g'->16 (cls 7)
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x66, 15),
        (0x67, 16),
    ];
    let gdef_t = gdef(&[
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 1),
        (14, 1),
        (15, 1),
        (16, 1),
    ]);
    let cls_def = chain::class_def(&[
        (10, 10, 1),
        (11, 11, 2),
        (12, 12, 3),
        (13, 13, 4),
        (14, 14, 5),
        (15, 15, 6),
        (16, 16, 7),
    ]);

    // 0: single subst for direct seq_index=0 delta=0
    let lkp_sub = lookup(1, 0, vec![single_subst(&[(10, 20), (11, 21), (12, 22)])]);
    // 1: ligature subst (11, 12 -> 25) for direct seq_index=0 delta < 0
    let lkp_lig = lookup(4, 0, vec![ligature_subst(11, &[(&[12], 25)])]);
    // 2: multiple subst (13 -> [23, 24]) for direct seq_index=0 delta > 0
    let lkp_mul_nested = lookup(2, 0, vec![multiple_subst(13, &[23, 24])]);
    // 3: earlier multiple subst (16 -> [14, 15]) forcing have_output / have_separate_output
    let lkp_mul_pre = lookup(2, 0, vec![multiple_subst(16, &[14, 15])]);

    // RuleSet for class 1 ('a'): test multi-record and seq_index > 0 fallback
    let rules_a = chain::rule_set(&[
        Some(chain::simple_rule(&[2], &[(1, 0)])),
        Some(chain::simple_rule(&[3, 4], &[(0, 0), (1, 0)])),
    ]);
    // RuleSet for class 2 ('b'): test single record seq_index == 0 with delta < 0 and > 16 glyphs fallback
    let long_input = vec![3u16; 18];
    let rules_b = chain::rule_set(&[
        Some(chain::simple_rule(&[3, 4], &[(0, 1)])),
        Some(chain::simple_rule(&[3], &[(0, 1)])),
        Some(chain::simple_rule(&long_input, &[(0, 0)])),
    ]);
    // RuleSet for class 4 ('d'): test single record seq_index == 0 with delta > 0
    let rules_d = chain::rule_set(&[Some(chain::simple_rule(&[5], &[(0, 2)]))]);

    let lkp_ctx = lookup(
        5,
        0,
        vec![chain::context_classes(
            &[10, 11, 13],
            &cls_def,
            &[None, Some(rules_a), Some(rules_b), None, Some(rules_d)],
        )],
    );

    let gsub = layout(
        &[(b"DFLT", vec![lang(None, &[0, 1])])],
        &[(b"liga", vec![3]), (b"calt", vec![4])],
        &[lkp_sub, lkp_lig, lkp_mul_nested, lkp_mul_pre, lkp_ctx],
    );
    let gpos = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[
            lookup(
                7,
                0,
                vec![chain::context_classes(
                    &[10, 11, 20, 25],
                    &chain::class_def(&[
                        (10, 10, 1),
                        (11, 11, 2),
                        (12, 12, 3),
                        (13, 13, 4),
                        (20, 20, 1),
                        (25, 25, 2),
                        (21, 21, 3),
                    ]),
                    &[
                        None,
                        Some(chain::rule_set(&[Some(chain::simple_rule(
                            &[3],
                            &[(0, 1)],
                        ))])),
                        Some(chain::rule_set(&[Some(chain::simple_rule(
                            &[4],
                            &[(0, 1)],
                        ))])),
                    ],
                )],
            ),
            lookup(1, 0, vec![single_pos(&[10, 11, 20, 25], 12, 24)]),
        ],
    );

    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t), (b"GPOS", gpos)],
    );

    let warmup = ["abcd", "gbcd", "adef", "ab", "acd", "bc"];
    let inputs = [
        "ab",
        "acd",
        "bcd",
        "bc",
        "de",
        "gbcde",
        "agde",
        &format!("b{}", "c".repeat(20)),
    ];

    shape_cold_and_warm_vs_eager(
        &bytes,
        BufferFlags::DEFAULT,
        &warmup,
        &inputs,
        b"Latn",
        Direction::Ltr,
    );
    shape_cold_and_warm_vs_eager(
        &bytes,
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
        &warmup,
        &inputs,
        b"Latn",
        Direction::Ltr,
    );
}

#[test]
fn adr0482_i1_rule_classes_ignore_marks_zwnj_and_ligature_component() {
    // 'a'->10 (base cls 1), 'b'->11 (base cls 2), 'c'->12 (base cls 3), 'd'->13 (base cls 4),
    // 'm'->14 (mark cls 5, mark att 1), 'n'->15 (mark cls 6, mark att 2), ZWNJ->16 (cls 7)
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x6D, 14),
        (0x6E, 15),
        (0x200C, 16),
    ];
    let gdef_t = gdef(&[
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 1),
        (14, 3 | (1 << 8)),
        (15, 3 | (2 << 8)),
    ]);
    let cls_def = chain::class_def(&[
        (10, 10, 1),
        (11, 11, 2),
        (12, 12, 3),
        (13, 13, 4),
        (14, 14, 5),
        (15, 15, 6),
        (16, 16, 7),
        (25, 25, 8),
    ]);

    let lkp_sub = lookup(1, 0, vec![single_subst(&[(11, 21), (12, 22), (25, 26)])]);
    // Ligature 10 + 11 -> 25 with IGNORE_MARKS (0x0008) so marks remain attached to components
    let lkp_lig = lookup(4, 0x0008, vec![ligature_subst(10, &[(&[11], 25)])]);

    // 2: SequenceContext::Classes with IGNORE_MARKS (0x0008) mixed with RuleMatch::Glyphs fallback
    let lkp_ctx_ignore = lookup(
        5,
        0x0008,
        vec![
            chain::context_classes(
                &[11, 25],
                &cls_def,
                &[
                    None,
                    None,
                    Some(chain::rule_set(&[
                        Some(chain::simple_rule(&[3, 4], &[(0, 0)])),
                        Some(chain::simple_rule(&[3], &[(0, 0)])),
                    ])),
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some(chain::rule_set(&[Some(chain::simple_rule(
                        &[3],
                        &[(0, 0)],
                    ))])),
                ],
            ),
            chain::context_glyphs(
                &[12],
                &[chain::rule_set(&[Some(chain::simple_rule(
                    &[13],
                    &[(0, 0)],
                ))])],
                &[Some(0)],
            ),
        ],
    );

    // 3: MarkAttachmentType = 1 (0x0100): keeps 'm' (att 1, cls 5), skips 'n' (att 2, cls 6)
    let lkp_ctx_mat = lookup(
        5,
        0x0100,
        vec![chain::context_classes(
            &[11],
            &cls_def,
            &[
                None,
                None,
                Some(chain::rule_set(&[
                    Some(chain::simple_rule(&[5, 3], &[(0, 0)])),
                    Some(chain::simple_rule(&[3], &[(0, 0)])),
                ])),
            ],
        )],
    );

    let gsub = layout(
        &[(b"DFLT", vec![lang(None, &[0, 1, 2])])],
        &[(b"liga", vec![1]), (b"calt", vec![2]), (b"clig", vec![3])],
        &[lkp_sub, lkp_lig, lkp_ctx_ignore, lkp_ctx_mat],
    );
    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t)],
    );

    let warmup = ["bm\u{200C}cd", "am\u{200C}bc"];
    let inputs = [
        "bm\u{200C}cd",
        "am\u{200C}bnc",
        "bnc",
        "bmc",
        "am\u{200C}ncd",
        "cd",
    ];
    shape_cold_and_warm_vs_eager(
        &bytes,
        BufferFlags::DEFAULT,
        &warmup,
        &inputs,
        b"Arab",
        Direction::Rtl,
    );
}

#[test]
fn adr0482_i1_rule_classes_per_syllable_deva() {
    // U+0915 KA->10, U+0916 KHA->11, U+094D VIRAMA->12, U+093E AA->13
    let map = [(0x0915, 10), (0x0916, 11), (0x094D, 12), (0x093E, 13)];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 3), (13, 1)]);
    let cls_def = chain::class_def(&[(10, 10, 1), (11, 11, 2), (12, 12, 3), (13, 13, 4)]);
    let lkp_sub = lookup(1, 0, vec![single_subst(&[(10, 20), (11, 21)])]);
    let lkp_pres = lookup(
        5,
        0,
        vec![chain::context_classes(
            &[10],
            &cls_def,
            &[
                None,
                Some(chain::rule_set(&[
                    Some(chain::simple_rule(&[3, 2, 4], &[(0, 0)])),
                    Some(chain::simple_rule(&[3, 2], &[(0, 0)])),
                    Some(chain::simple_rule(&[2], &[(0, 0)])),
                ])),
            ],
        )],
    );
    let gsub = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"pres", vec![1])],
        &[lkp_sub, lkp_pres],
    );
    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t)],
    );

    let warmup = ["\u{0915}\u{094D}\u{0916}\u{093E}"];
    let inputs = [
        "\u{0915}\u{0916}",
        "\u{0915}\u{094D}\u{0916}",
        "\u{0915}\u{094D}\u{0916}\u{093E}",
        "\u{0915}\u{094D}\u{0916}\u{0915}\u{0916}",
    ];
    shape_cold_and_warm_vs_eager(
        &bytes,
        BufferFlags::DEFAULT,
        &warmup,
        &inputs,
        b"Deva",
        Direction::Ltr,
    );
}

#[test]
fn adr0482_i2_short_warm_gsub_and_pair_cache_bind_boundaries() {
    let map = [(0x61, 10), (0x62, 11), (0x63, 12), (0x78, 13), (0x79, 14)];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 1), (13, 1), (14, 1)]);

    // Font A: GSUB (ligature ab->20, single subst c->22) + GPOS (PairPos on (20, 22))
    let gsub_a = simple_layout(
        &[b"liga", b"calt"],
        vec![
            lookup(4, 0, vec![ligature_subst(10, &[(&[11], 20)])]),
            lookup(1, 0, vec![single_subst(&[(12, 22)])]),
        ],
    );
    let gpos_a = simple_layout(&[b"kern"], vec![lookup(2, 0, vec![pair_pos(20, 22, -40)])]);
    let bytes_a = font(
        32,
        &map,
        &[500; 32],
        vec![
            (b"GSUB", gsub_a),
            (b"GDEF", gdef_t.clone()),
            (b"GPOS", gpos_a),
        ],
    );

    // Font B: GSUB-only (single subst a->25), no GPOS
    let gsub_b = simple_layout(
        &[b"calt"],
        vec![lookup(1, 0, vec![single_subst(&[(10, 25)])])],
    );
    let bytes_b = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub_b), (b"GDEF", gdef_t)],
    );

    // 1. GSUB + GPOS font: test short non-mutating, short mutating, len == 12 boundary, len == 13 fallback,
    //    and GPOS no-hit vs PairPos hit on both cold and warm reused buffers.
    let inputs = [
        "xy",
        "ab",
        "xyxyxyxyxyxy",  // len == 12 (SHORT_WARM_LIMIT), no GSUB/GPOS hit
        "abxyxyxyxyab",  // len == 12, GSUB hit without GPOS PairPos hit
        "abc",           // short GSUB + GPOS PairPos hit
        "xyxyxyxyxyxyx", // len == 13 (> SHORT_WARM_LIMIT), no hit
        "abcabcabcabcx", // len == 13, GSUB + GPOS hit
        "xy",
    ];
    shape_cold_and_warm_vs_eager(
        &bytes_a,
        BufferFlags::DEFAULT,
        &["abcabcabc", "xy"],
        &inputs,
        b"Latn",
        Direction::Ltr,
    );

    // 2. Reused buffer across Font A (scale 16), Font A (scale 32 -> bind_slow), Font B (GSUB-only), Font A again:
    let f_a = Font::for_shaping(&bytes_a, 0).expect("valid font A");
    let f_b = Font::for_shaping(&bytes_b, 0).expect("valid font B");
    let scale_16 = Scale::new(HbScale::new(1000, 1000, f_a.hb_units_per_em()), 16, 16);
    let scale_32 = Scale::new(HbScale::new(2000, 2000, f_a.hb_units_per_em()), 32, 32);
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let lazy_a = ShapePlan::new(f_a.default_instance(), props.clone(), &[]);
    let eager_a = ShapePlan::new(f_a.default_instance(), props.clone(), &[]).with_eager_lookups();
    let lazy_b = ShapePlan::new(f_b.default_instance(), props.clone(), &[]);
    let eager_b = ShapePlan::new(f_b.default_instance(), props, &[]).with_eager_lookups();

    let mut buf = UnicodeBuffer::new();
    let steps = [
        (&f_a, &lazy_a, &eager_a, &scale_16, "abc"),
        (&f_a, &lazy_a, &eager_a, &scale_16, "xy"),
        (&f_a, &lazy_a, &eager_a, &scale_32, "abc"),
        (&f_b, &lazy_b, &eager_b, &scale_32, "abc"),
        (&f_b, &lazy_b, &eager_b, &scale_32, "xy"),
        (&f_a, &lazy_a, &eager_a, &scale_16, "abc"),
    ];
    for &(font_ref, l_plan, e_plan, sc, text) in &steps {
        buf.push_utf8(text.as_bytes(), 0, None);
        let lazy = collect_out(shape(font_ref.default_instance(), sc, l_plan, buf));
        buf = lazy.buf;

        let mut e_buf = UnicodeBuffer::new();
        e_buf.push_utf8(text.as_bytes(), 0, None);
        let eager = collect_out(shape(font_ref.default_instance(), sc, e_plan, e_buf));

        assert_eq!(
            lazy.infos, eager.infos,
            "cross-font/scale info mismatch for {text:?}"
        );
        assert_eq!(
            lazy.pos, eager.pos,
            "cross-font/scale pos mismatch for {text:?}"
        );
    }
}
