//! Invariant tests for ADR 0483 (`try_packed_chain_trie`, `apply_lookup_from_slice`
//! `seq_index < count` + `try_recurse_gsub_simple`, `lc.present` reuse,
//! `LazyParsedCache` short skip, `h_advances_zeroed_skip_marks`, and `shape_core` boundaries).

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
    BufferFlags, Direction, MAX_LEN_DEFAULT, MAX_OPS_DEFAULT, ResolvedProperties, Scale, Script,
    ShapePlan, UnicodeBuffer, shape,
};
use support::{
    font, gdef, lang, layout, lookup, mark_base, multiple_subst, pair_pos, single_pos, single_subst,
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

fn assert_lookup_fired(font_bytes: &[u8], script_tag: &[u8; 4], dir: Direction, text: &str) {
    let f = Font::for_shaping(font_bytes, 0).expect("valid test font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let plan = ShapePlan::new(
        f.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(script_tag),
            language: None,
            direction: dir,
        },
        &[],
    );
    let mut buf = UnicodeBuffer::new();
    buf.push_utf8(text.as_bytes(), 0, None);
    let out = shape(f.default_instance(), &scale, &plan, buf);
    assert!(
        out.glyph_infos().iter().any(|g| g.glyph >= 20)
            || out.glyph_infos().len() != text.chars().count(),
        "expected lookup transformation for {text:?}, got {:?}",
        out.glyph_infos()
            .iter()
            .map(|g| g.glyph)
            .collect::<Vec<_>>()
    );
}

#[test]
fn adr0483_i1_packed_chain_trie_fore_deep_and_fallbacks() {
    // 'a'->10 (cls 1), 'b'->11 (cls 2), 'c'->12 (cls 3), 'd'->13 (cls 4),
    // 'e'->14 (cls 5), 'm'->15 (mark cls 6), ZWNJ->16 (cls 7), 'x'->17 (cls 8)
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x6D, 15),
        (0x200C, 16),
        (0x78, 17),
    ];
    let gdef_t = gdef(&[
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 1),
        (14, 1),
        (15, 3),
        (17, 1),
    ]);
    let cls_def = chain::class_def(&[
        (10, 10, 1),
        (11, 11, 2),
        (12, 12, 3),
        (13, 13, 4),
        (14, 14, 5),
        (15, 15, 6),
        (16, 16, 7),
        (17, 17, 8),
    ]);

    // 0: single subst for nested actions
    let lkp_sub = lookup(
        1,
        0,
        vec![single_subst(&[(10, 20), (11, 21), (12, 22), (17, 27)])],
    );

    // 1: Single-subtable ChainedSequenceContext::Classes (IGNORE_MARKS = 0x0008),
    // bt == 0, len > 64 (80 rules across word 0 and word 1 so masks_and.count_ones() >= 2),
    // forward depth in + la >= 3.
    let mut fore_rules: Vec<Option<Vec<u8>>> = Vec::new();
    // Rule 0 (word 0): matches input=[2,3], la=[4] -> replace seq 0
    fore_rules.push(Some(chain::chain_rule(&[], &[2, 3], &[4], &[(0, 0)])));
    // Rules 1..64: non-matching padding starting with class 8, lookahead=[2]
    for _ in 1..64 {
        fore_rules.push(Some(chain::chain_rule(&[], &[8], &[2, 8], &[(0, 0)])));
    }
    // Rules 64..79 (word 1): match input=[2], la=[3,5] (in+la == 3) at rule 70, plus wildcard Next(0) fillers
    for k in 64..80 {
        if k == 70 {
            fore_rules.push(Some(chain::chain_rule(&[], &[2], &[3, 5], &[(0, 0)])));
        } else {
            fore_rules.push(Some(chain::chain_rule(&[], &[2], &[8, 8], &[(0, 0)])));
        }
    }
    let lkp_fore_deep = lookup(
        6,
        0x0008,
        vec![chain::chain_classes(
            &[10],
            &cls_def,
            &[None, Some(chain::rule_set(&fore_rules))],
        )],
    );

    // 2: Large set with bt >= 1 (excluded from trie_fore_candidate, stays on PackedChainCache)
    let mut bt_rules: Vec<Option<Vec<u8>>> = Vec::new();
    bt_rules.push(Some(chain::chain_rule(&[8], &[3], &[4, 5], &[(0, 0)])));
    for _ in 1..72 {
        bt_rules.push(Some(chain::chain_rule(&[8], &[8], &[8, 8], &[(0, 0)])));
    }
    let lkp_bt_non_zero = lookup(
        6,
        0,
        vec![chain::chain_classes(
            &[11],
            &cls_def,
            &[None, None, Some(chain::rule_set(&bt_rules))],
        )],
    );

    // 3: Multi-subtable ChainedSequenceContext::Classes (not single_packed_classes)
    let mut multi_sub_rules: Vec<Option<Vec<u8>>> = Vec::new();
    for _ in 0..70 {
        multi_sub_rules.push(Some(chain::chain_rule(&[], &[8], &[8, 8], &[(0, 0)])));
    }
    let lkp_multi_sub = lookup(
        6,
        0,
        vec![
            chain::chain_classes(
                &[17],
                &cls_def,
                &[
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some(chain::rule_set(&multi_sub_rules)),
                ],
            ),
            chain::chain_classes(
                &[17],
                &cls_def,
                &[
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    None,
                    Some(chain::rule_set(&[Some(chain::chain_rule(
                        &[],
                        &[5],
                        &[3, 4],
                        &[(0, 0)],
                    ))])),
                ],
            ),
        ],
    );

    let gsub = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"calt", vec![1, 2, 3])],
        &[lkp_sub, lkp_fore_deep, lkp_bt_non_zero, lkp_multi_sub],
    );
    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t)],
    );

    let warmup = ["abcd", "abce", "xbcde", "abm\u{200C}cd", "xecd"];
    let inputs = [
        "abcd",
        "abce",
        "abmcde",
        "am\u{200C}bce",
        "amcd",
        "xbcde",
        "xecd",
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
    for text in ["abcd", "abce", "xbcde", "xecd"] {
        assert_lookup_fired(&bytes, b"Latn", Direction::Ltr, text);
    }
}

#[test]
fn adr0483_i2_seq_index_gt0_and_simple_recurse_bypass() {
    // 'a'->10 (cls 1), 'b'->11 (cls 2), 'c'->12 (cls 3), 'd'->13 (cls 4),
    // 'e'->14 (cls 5), 'f'->15 (cls 6), 'g'->16 (cls 7), 'm'->17 (mark cls 8)
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x66, 15),
        (0x67, 16),
        (0x6D, 17),
    ];
    let gdef_t = gdef(&[
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 1),
        (14, 1),
        (15, 1),
        (16, 1),
        (17, 3),
    ]);
    let cls_def = chain::class_def(&[
        (10, 10, 1),
        (11, 11, 2),
        (12, 12, 3),
        (13, 13, 4),
        (14, 14, 5),
        (15, 15, 6),
        (16, 16, 7),
        (17, 17, 8),
    ]);

    // 0: Single (props=0) with 2 subtables
    let lkp_single = lookup(
        1,
        0,
        vec![
            single_subst(&[(11, 21), (12, 22)]),
            single_subst(&[(15, 25)]),
        ],
    );
    // 1: Multiple (props=0): 13 -> [23, 24] (delta=+1), 14 -> [] (delta=-1), 15 -> [26] (delta=0)
    let lkp_mult = lookup(
        2,
        0,
        vec![
            multiple_subst(13, &[23, 24]),
            multiple_subst(14, &[]),
            multiple_subst(15, &[26]),
        ],
    );
    // 2: Pre-expansion Multiple (16 -> [10, 11]) so have_separate_output == true before ctx lookup
    let lkp_pre_mult = lookup(2, 0, vec![multiple_subst(16, &[10, 11])]);
    // 3: Single with props != 0 (IGNORE_MARKS, excluded from props==0 bypass)
    let lkp_single_props = lookup(1, 0x0008, vec![single_subst(&[(10, 20)])]);

    // 4: ChainedSequenceContext::Classes (IGNORE_MARKS = 0x0008, parent lprops != 0)
    // testing rec == 1 with seq_index == 0, seq_index == 1, seq_index == 2, and seq_index >= count
    let rules_a = chain::rule_set(&[
        // input=[2,3], seq_index=1 -> Single (11->21)
        Some(chain::chain_rule(&[], &[2, 3], &[], &[(1, 0)])),
        // input=[3,4], seq_index=2 -> Multiple (13->[23,24])
        Some(chain::chain_rule(&[], &[3, 4], &[], &[(2, 1)])),
        // input=[5], seq_index=1 -> Multiple delete (14->[])
        Some(chain::chain_rule(&[], &[5], &[], &[(1, 1)])),
        // input=[6], seq_index=1 -> Single subtable 1 (15->25)
        Some(chain::chain_rule(&[], &[6], &[], &[(1, 0)])),
        // input=[2], seq_index=5 (>= count=2, out of range boundary)
        Some(chain::chain_rule(&[], &[2], &[], &[(5, 0)])),
    ]);
    let rules_b = chain::rule_set(&[
        // seq_index=0 -> Single props!=0
        Some(chain::chain_rule(&[], &[6], &[], &[(0, 3)])),
        // seq_index=0 -> Multiple 1-glyph (15->[26]) when started on 'f' via rules_f
    ]);
    let rules_f = chain::rule_set(&[Some(chain::chain_rule(&[], &[1], &[], &[(0, 1)]))]);

    let lkp_ctx = lookup(
        6,
        0x0008,
        vec![chain::chain_classes(
            &[10, 11, 15],
            &cls_def,
            &[
                None,
                Some(rules_a),
                Some(rules_b),
                None,
                None,
                None,
                Some(rules_f),
            ],
        )],
    );

    let gsub = layout(
        &[(b"DFLT", vec![lang(None, &[0, 1])])],
        &[(b"liga", vec![2]), (b"calt", vec![4])],
        &[
            lkp_single,
            lkp_mult,
            lkp_pre_mult,
            lkp_single_props,
            lkp_ctx,
        ],
    );
    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t)],
    );

    let warmup = ["abc", "acd", "ae", "af", "gbc", "fa"];
    let inputs = ["abc", "amcd", "ae", "af", "ab", "gf", "gbc", "fa", "abcdef"];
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
    for text in ["abc", "amcd", "ae", "af", "gbc", "fa"] {
        assert_lookup_fired(&bytes, b"Latn", Direction::Ltr, text);
    }
}

#[test]
fn adr0483_i3_present_reuse_parsed_cache_skip_marks_and_buffer_bounds() {
    // Font A (Mymr, ByGdefEarly + GPOS -> !adjust): marks have non-zero hmtx advance (777)
    // that must be zeroed by h_advances_zeroed_skip_marks while bases keep 500.
    // U+1000 (Ka)->10 (base), U+102D (mark)->11 (mark), U+102F (mark)->12 (mark), U+0020->13 (space)
    let map_a = [(0x1000, 10), (0x102D, 11), (0x102F, 12), (0x0020, 13)];
    let gdef_a = gdef(&[(10, 1), (11, 3), (12, 3), (13, 1)]);
    let mut adv_a = vec![500u16; 32];
    adv_a[11] = 777;
    adv_a[12] = 666;
    let gsub_a = layout(
        &[(b"mym2", vec![lang(None, &[0])])],
        &[(b"pres", vec![0])],
        &[lookup(1, 0, vec![single_subst(&[(11, 12)])])],
    );
    let gpos_a = layout(
        &[(b"mym2", vec![lang(None, &[0])])],
        &[(b"mark", vec![0])],
        &[lookup(
            4,
            0,
            vec![mark_base(&[(11, 0, 100), (12, 0, 200)], &[(10, 150, 300)])],
        )],
    );
    let bytes_a = font(
        32,
        &map_a,
        &adv_a,
        vec![(b"GSUB", gsub_a), (b"GPOS", gpos_a), (b"GDEF", gdef_a)],
    );

    // Font B (Latn, >64 GPOS lookups so collect_present words == 2 != Font A words == 1)
    let map_b = [(0x61, 10), (0x62, 11), (0x63, 12)];
    let gdef_b = gdef(&[(10, 1), (11, 1), (12, 1)]);
    let gsub_b = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"calt", vec![0])],
        &[lookup(1, 0, vec![single_subst(&[(10, 20)])])],
    );
    let mut gpos_lookups_b = Vec::new();
    for _ in 0..65 {
        gpos_lookups_b.push(lookup(1, 0, vec![single_pos(&[20], 5, 10)]));
    }
    gpos_lookups_b.push(lookup(2, 0, vec![pair_pos(20, 11, -35)]));
    let gpos_b = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![65])],
        &gpos_lookups_b,
    );
    let bytes_b = font(
        32,
        &map_b,
        &[500; 32],
        vec![(b"GSUB", gsub_b), (b"GPOS", gpos_b), (b"GDEF", gdef_b)],
    );

    let short_mymr = "\u{1000}\u{102D}\u{102F}";
    let long_mymr = short_mymr.repeat(8); // len >= 16 triggers LazyParsedCache path
    let space_mymr = "\u{1000}\u{102D} \u{1000}\u{102F}";
    shape_cold_and_warm_vs_eager(
        &bytes_a,
        BufferFlags::DEFAULT,
        &[&long_mymr, short_mymr],
        &[short_mymr, &long_mymr, space_mymr],
        b"Mymr",
        Direction::Ltr,
    );

    // Cross-font reuse on one buffer verifying sync_cmap / sync_gdef_for_shape / words 1 <-> 2 / enter-leave.
    let fa = Font::for_shaping(&bytes_a, 0).expect("font A");
    let fb = Font::for_shaping(&bytes_b, 0).expect("font B");
    let sa = Scale::new(HbScale::new(1000, 1000, fa.hb_units_per_em()), 16, 16);
    let sb = Scale::new(HbScale::new(1000, 1000, fb.hb_units_per_em()), 16, 16);
    let pa = ShapePlan::new(
        fa.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Mymr"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let pb = ShapePlan::new(
        fb.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let pb_eager = pb.clone().with_eager_lookups();

    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        buf.push_utf8(short_mymr.as_bytes(), 0, None);
        let out = shape(fa.default_instance(), &sa, &pa, buf);
        // Both U+102D (11->12 via pres) and U+102F (12) must end as glyph 12 with x_advance == 0.
        assert_eq!(
            out.glyph_infos()
                .iter()
                .map(|g| g.glyph)
                .collect::<Vec<_>>(),
            vec![10, 12, 12],
            "Mymr pres GSUB must fire"
        );
        assert_eq!(
            out.glyph_positions()[1].x_advance,
            0,
            "Mymr mark advance must be zeroed"
        );
        assert_eq!(
            out.glyph_positions()[2].x_advance,
            0,
            "Mymr mark advance must be zeroed"
        );
        buf = out.into_unicode();
    }
    for text in ["ab", &"ab".repeat(10), "abc"] {
        buf.push_utf8(text.as_bytes(), 0, None);
        let lazy = collect_out(shape(fb.default_instance(), &sb, &pb, buf));
        buf = lazy.buf;
        assert_eq!(lazy.infos[0].0, 20, "Font B GSUB must fire");
        assert!(lazy.pos[0].0 < 500, "Font B GPOS pair_pos must fire");

        let mut eb = UnicodeBuffer::new();
        eb.push_utf8(text.as_bytes(), 0, None);
        let eager = collect_out(shape(fb.default_instance(), &sb, &pb_eager, eb));
        assert_eq!(
            lazy.infos, eager.infos,
            "cross-font info mismatch for {text:?}"
        );
        assert_eq!(lazy.pos, eager.pos, "cross-font pos mismatch for {text:?}");
    }
    // Check default limits constants remain usable and unchanged.
    assert_eq!(MAX_LEN_DEFAULT, 0x3FFF_FFFF);
    assert_eq!(MAX_OPS_DEFAULT, 0x1FFF_FFFF);
}
