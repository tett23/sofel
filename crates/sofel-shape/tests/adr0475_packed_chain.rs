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
use support::{font, gdef, lookup, simple_layout, single_pos, single_subst};

fn shape_warm_vs_eager(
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
    let lazy_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]);
    let eager_plan = ShapePlan::new(f.default_instance(), props, &[]).with_eager_lookups();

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
        let lazy_out = shape(f.default_instance(), &scale, &lazy_plan, lazy_buf);
        let lazy_infos: Vec<_> = lazy_out
            .glyph_infos()
            .iter()
            .map(|i| (i.glyph, i.cluster, i.flags.0))
            .collect();
        let lazy_pos: Vec<_> = lazy_out
            .glyph_positions()
            .iter()
            .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
            .collect();
        lazy_buf = lazy_out.into_unicode();

        let mut eager_buf = UnicodeBuffer::new();
        eager_buf.set_flags(flags);
        eager_buf.push_utf8(text.as_bytes(), 0, None);
        let eager_out = shape(f.default_instance(), &scale, &eager_plan, eager_buf);
        let eager_infos: Vec<_> = eager_out
            .glyph_infos()
            .iter()
            .map(|i| (i.glyph, i.cluster, i.flags.0))
            .collect();
        let eager_pos: Vec<_> = eager_out
            .glyph_positions()
            .iter()
            .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
            .collect();

        assert_eq!(lazy_infos, eager_infos, "info mismatch for {text:?}");
        assert_eq!(lazy_pos, eager_pos, "pos mismatch for {text:?}");
    }
}

#[test]
fn adr0475_i1_packed_chain_shared_depths_props0_and_out_soa() {
    // Glyphs: 'a'->10 (cls 1), 'b'->11 (cls 2), 'c'->12 (cls 3), 'd'->13 (cls 4),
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

    // Nested lookups:
    // 0: single subst 11->21, 12->22, 10->20
    let lkp_sub = lookup(1, 0, vec![single_subst(&[(10, 20), (11, 21), (12, 22)])]);
    // 1: earlier GSUB lookup that forces have_output / have_separate_output (multiple subst 16 -> [16, 16])
    let lkp_mul = lookup(2, 0, vec![support::multiple_subst(16, &[14, 15])]);

    // Build > 16 rules for class 2 ('b') sharing backtrack/input/lookahead depths so list.len > 16
    // and multiple candidates survive Prev(0)/Prev(1)/Next(0)/Next(1) filtering.
    let mut rules_cls2 = Vec::new();
    for tail_la in 1u16..=6 {
        rules_cls2.push(Some(chain::chain_rule(
            &[1, 3],
            &[3, 4],
            &[5, tail_la],
            &[(0, 0)],
        )));
    }
    for tail_bt in 1u16..=6 {
        rules_cls2.push(Some(chain::chain_rule(
            &[1, tail_bt],
            &[3, 4],
            &[5],
            &[(1, 0)],
        )));
    }
    // Varying inp/la with same Next(0)=3, Next(1)=4:
    rules_cls2.push(Some(chain::chain_rule(
        &[1],
        &[3, 4, 5, 6],
        &[7],
        &[(0, 0)],
    )));
    rules_cls2.push(Some(chain::chain_rule(
        &[1],
        &[3, 4, 5],
        &[6, 7],
        &[(0, 0)],
    )));
    rules_cls2.push(Some(chain::chain_rule(&[1], &[3, 4], &[], &[(0, 0)])));
    // Rule with 0 lookup records (advances match_end without applying nested lookup)
    rules_cls2.push(Some(chain::chain_rule(&[7], &[3, 4], &[5], &[])));
    // Fallback winner at the end (no bt, inp=[3], la=[4]):
    rules_cls2.push(Some(chain::chain_rule(&[], &[3], &[4], &[(0, 0)])));
    assert!(rules_cls2.len() > 16);

    let lkp_chain = lookup(
        6,
        0,
        vec![chain::chain_classes(
            &[11],
            &cls_def,
            &[None, None, Some(chain::rule_set(&rules_cls2))],
        )],
    );

    let gsub = simple_layout(&[b"ccmp", b"calt"], vec![lkp_sub, lkp_mul, lkp_chain]);
    let gpos = simple_layout(
        &[b"kern"],
        vec![
            lookup(1, 0, vec![single_pos(&[21], 30, 0)]),
            lookup(
                8,
                0,
                vec![chain::chain_classes(
                    &[21],
                    &chain::class_def(&[(10, 10, 1), (21, 21, 2), (12, 12, 3), (13, 13, 4)]),
                    &[
                        None,
                        None,
                        Some(chain::rule_set(&[
                            Some(chain::chain_rule(&[1], &[3], &[4], &[(0, 0)])),
                            Some(chain::chain_rule(&[], &[3], &[], &[(0, 0)])),
                        ])),
                    ],
                )],
            ),
        ],
    );

    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef_t)],
    );

    let warmup = ["cabcdefgcabcdefgcabcdefg", "abcefgabcedfabcd"];
    let inputs = [
        "", "b", "abcde", "cabcdefg", "gabcdef", "gabcded", "abbcdef", "fbcdef", "cabcdf", "abcbcd",
    ];
    shape_warm_vs_eager(
        &bytes,
        BufferFlags::DEFAULT,
        &warmup,
        &inputs,
        b"Latn",
        Direction::Ltr,
    );
}

#[test]
fn adr0475_i1_i2_packed_chain_ignore_marks_zwnj_and_fallbacks() {
    // 'a'->10, 'b'->11, 'c'->12, 'd'->13, 'e'->14, 'm'->15 (mark class 1), 'n'->16 (mark class 2), U+200C->17 (ZWNJ)
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x6D, 15),
        (0x6E, 16),
        (0x200C, 17),
    ];
    let gdef_t = gdef(&[
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 1),
        (14, 1),
        (15, 3 | (1 << 8)),
        (16, 3 | (2 << 8)),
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

    let lkp_sub = lookup(1, 0, vec![single_subst(&[(11, 21), (12, 22)])]);
    // 1: IGNORE_MARKS (0x0008) with multiple packed rules + ZWNJ skip
    let mut rules_ignore = Vec::new();
    for la_end in 1u16..=5 {
        rules_ignore.push(Some(chain::chain_rule(
            &[1],
            &[3, 4],
            &[5, la_end],
            &[(0, 0)],
        )));
    }
    rules_ignore.push(Some(chain::chain_rule(&[1], &[3], &[4], &[(0, 0)])));
    // Very long rule (> 16 forward glyphs) to exercise PACKED_FORE_CAP fallback to apply_one_unit:
    let long_la: Vec<u16> = vec![3; 18];
    rules_ignore.push(Some(chain::chain_rule(&[1], &[3], &long_la, &[(0, 0)])));

    let lkp_chain_ignore = lookup(
        6,
        0x0008,
        vec![
            chain::chain_classes(
                &[11],
                &cls_def,
                &[None, None, Some(chain::rule_set(&rules_ignore))],
            ),
            // Mix RuleMatch::Glyphs (format 1) in the same lookup to test fallback
            chain::chain_glyphs(
                &[12],
                &[chain::rule_set(&[Some(chain::chain_rule(
                    &[10],
                    &[],
                    &[13],
                    &[(0, 0)],
                ))])],
                &[Some(0)],
            ),
        ],
    );
    // 2: MarkAttachmentType = 1 (0x0100) so 'm' (mark class 1) is kept and 'n' (mark class 2) is skipped
    let lkp_chain_mat = lookup(
        6,
        0x0100,
        vec![chain::chain_classes(
            &[11],
            &cls_def,
            &[
                None,
                None,
                Some(chain::rule_set(&[
                    Some(chain::chain_rule(&[1], &[6], &[3], &[(0, 0)])),
                    Some(chain::chain_rule(&[1], &[3], &[4], &[(0, 0)])),
                ])),
            ],
        )],
    );

    let gsub = simple_layout(
        &[b"calt", b"liga"],
        vec![lkp_sub, lkp_chain_ignore, lkp_chain_mat],
    );
    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t)],
    );

    let warmup = ["am\u{200C}bcdemam\u{200C}bncd"];
    let inputs = [
        "abcd",
        "am\u{200C}b\u{200C}c\u{200C}d",
        "am\u{200C}bcde",
        "abmcde",
        "anbmncd",
        "ambncd",
        "acde",
        &format!("ab{}", "c".repeat(20)),
    ];

    // Normal (!TRACK_UNSAFE)
    shape_warm_vs_eager(
        &bytes,
        BufferFlags::DEFAULT,
        &warmup,
        &inputs,
        b"Arab",
        Direction::Rtl,
    );
    // TRACK_UNSAFE (PRODUCE_UNSAFE_TO_CONCAT fallback)
    shape_warm_vs_eager(
        &bytes,
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
        &warmup,
        &inputs,
        b"Arab",
        Direction::Rtl,
    );
}

#[test]
fn adr0475_i2_packed_chain_per_syllable_deva() {
    // U+0915 KA->10, U+0916 KHA->11, U+094D VIRAMA->12, U+093E AA->13
    let map = [(0x0915, 10), (0x0916, 11), (0x094D, 12), (0x093E, 13)];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 3), (13, 1)]);
    let cls_def = chain::class_def(&[(10, 10, 1), (11, 11, 2), (12, 12, 3), (13, 13, 4)]);
    let lkp_sub = lookup(1, 0, vec![single_subst(&[(10, 20), (11, 21)])]);
    // Multi-rule set under `pres` (Indic PER_SYLLABLE):
    // - backtrack=[1] (KA), input=[2] (KHA) when current is VIRAMA (12) -> substitute KA->20
    // - input=[3, 2] (VIRAMA, KHA) when current is KA (10) -> substitute KA->20
    // - input=[2] (KHA) when current is KA (10) -> substitute KA->20 (must NOT cross syllable boundary!)
    let mut rules_ka = Vec::new();
    for la in 1u16..=3 {
        rules_ka.push(Some(chain::chain_rule(&[], &[3, 2], &[la], &[(0, 0)])));
    }
    rules_ka.push(Some(chain::chain_rule(&[], &[3, 2], &[], &[(0, 0)])));
    rules_ka.push(Some(chain::chain_rule(&[], &[2], &[], &[(0, 0)])));

    let lkp_pres = lookup(
        6,
        0,
        vec![chain::chain_classes(
            &[10, 12],
            &cls_def,
            &[
                None,
                Some(chain::rule_set(&rules_ka)),
                None,
                Some(chain::rule_set(&[Some(chain::chain_rule(
                    &[1],
                    &[2],
                    &[],
                    &[(0, 0)],
                ))])),
            ],
        )],
    );
    let gsub = simple_layout(&[b"pres"], vec![lkp_sub, lkp_pres]);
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
    shape_warm_vs_eager(
        &bytes,
        BufferFlags::DEFAULT,
        &warmup,
        &inputs,
        b"Deva",
        Direction::Ltr,
    );
}
