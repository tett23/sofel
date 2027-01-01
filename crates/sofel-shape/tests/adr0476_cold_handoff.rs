//! Integration tests for ADR 0476:
//! - I1: Cold `u32 -> u128` handoff mid-stage/mid-lookup (including pause hooks,
//!   `use_lazy == false`, `> 128` warm promotion, `GPOS`, and `TRACK_UNSAFE`)
//!   matching `ShapePlan::with_eager_lookups()`.
//! - I2: `ReverseChainSingle` multi-subtable `NeighborWindow` sharing (including
//!   chained lookahead mutations, `IGNORE_MARKS`, ZWNJ, and `TRACK_UNSAFE`)
//!   matching `ShapePlan::with_eager_lookups()`.
//! - I3: Cold `ChainContext` rule-set fast path (`!lc.warm && len < WARM_RUN`)
//!   with precomputed first/second match values matching `with_eager_lookups()`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

#[path = "support/chain.rs"]
mod chain;

use sofel_font::{Font, HbScale};
use sofel_shape::{
    BufferFlags, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;
use support::{font, gdef, layout, lookup, multiple_subst, single_pos, single_subst};

type ShapedTuple = (Vec<(u32, u32, GlyphFlags)>, Vec<(i32, i32, i32, i32)>);

fn shape_fresh(
    font_bytes: &[u8],
    props: &ResolvedProperties,
    text: &str,
    flags: BufferFlags,
    eager: bool,
) -> ShapedTuple {
    let f = Font::for_shaping(font_bytes, 0).expect("valid font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let mut plan = ShapePlan::new(f.default_instance(), props.clone(), &[]);
    if eager {
        plan = plan.with_eager_lookups();
    }
    let mut buf = UnicodeBuffer::new();
    buf.set_flags(flags);
    buf.push_utf8(text.as_bytes(), 0, None);
    let out = shape(f.default_instance(), &scale, &plan, buf);
    let infos = out
        .glyph_infos()
        .iter()
        .map(|i| (i.glyph, i.cluster, i.flags))
        .collect();
    let pos = out
        .glyph_positions()
        .iter()
        .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
        .collect();
    (infos, pos)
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
    for &(seq, lid) in recs {
        b = b.u16(seq).u16(lid);
    }
    for c in bt_c.iter().chain(&in_c).chain(&la_c) {
        b = b.bytes(c);
    }
    b.done()
}

fn reverse_chain_single(cov: &[u16], bt: &[&[u16]], la: &[&[u16]], subs: &[u16]) -> Vec<u8> {
    let cov_b = support::coverage(cov);
    let bt_c: Vec<Vec<u8>> = bt.iter().map(|c| support::coverage(c)).collect();
    let la_c: Vec<Vec<u8>> = la.iter().map(|c| support::coverage(c)).collect();
    let header = 10 + 2 * bt.len() + 2 * la.len() + 2 * subs.len();
    let mut off = header;
    let mut b = Buf::new().u16(1).u16(off as u16);
    off += cov_b.len();
    b = b.u16(bt.len() as u16);
    for c in &bt_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(la.len() as u16);
    for c in &la_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(subs.len() as u16);
    for &s in subs {
        b = b.u16(s);
    }
    b = b.bytes(&cov_b);
    for c in bt_c.iter().chain(&la_c) {
        b = b.bytes(c);
    }
    b.done()
}

fn build_cold_handoff_font() -> Vec<u8> {
    // Arabic letters mapped to glyphs 1..=3, plus ZWNJ / marks.
    let cmap: [(u32, u16); 5] = [
        (0x0628, 1), // beh
        (0x062A, 2), // teh
        (0x062B, 3), // theh
        (0x064E, 4), // fatha (mark)
        (0x200C, 5), // ZWNJ
    ];
    let advances = [500u16; 35];

    // GSUB lookups:
    // 0 (ccmp): MultipleSubst 1 -> [10, 11, 12, 13, 14] and 2 -> [15, 16, 17, 18, 19]
    // 1 (ccmp, same stage!): ChainContext fmt3 [10] with lookahead [11] -> seq 0 -> Lookup 5 (10 -> 20)
    // 2 (medi, after stage pause): SingleSubst 13 -> 22
    // 3 (rlig, after stage pause): MultipleSubst 14 -> [23, 24, 25, 26, 27, 28]
    // 4 (calt, after stage pause): ChainContext fmt3 bt=[20, 11, 12, 22], in=[23], la=[24] -> seq 0 -> Lookup 6 (23 -> 29)
    // 5 (nested): SingleSubst 10 -> 20
    // 6 (nested): SingleSubst 23 -> 29
    let gsub = layout(
        &[(b"arab", vec![support::lang(None, &[0, 1, 2, 3])])],
        &[
            (b"ccmp", vec![0, 1]),
            (b"medi", vec![2]),
            (b"rlig", vec![3]),
            (b"calt", vec![4]),
        ],
        &[
            lookup(
                2,
                0,
                vec![
                    multiple_subst(1, &[10, 11, 12, 13, 14]),
                    multiple_subst(2, &[15, 16, 17, 18, 19]),
                ],
            ),
            lookup(
                6,
                0x0008,
                vec![chain_fmt3(&[], &[&[10]], &[&[11]], &[(0, 5)])],
            ),
            lookup(1, 0, vec![single_subst(&[(13, 22)])]),
            lookup(2, 0, vec![multiple_subst(14, &[23, 24, 25, 26, 27, 28])]),
            lookup(
                6,
                0x0008,
                vec![chain_fmt3(
                    &[&[22], &[12], &[11], &[20]],
                    &[&[23]],
                    &[&[24]],
                    &[(0, 6)],
                )],
            ),
            lookup(1, 0, vec![single_subst(&[(10, 20)])]),
            lookup(1, 0, vec![single_subst(&[(23, 29)])]),
        ],
    );

    // GPOS:
    // 0 (kern): ChainContext fmt2 (> 4 rules for cls 2: glyph 20) -> nested Lookup 1
    // 1 (nested): SinglePos 20 -> (+30, +10)
    let cls_def = chain::class_def(&[
        (11, 11, 1),
        (12, 12, 3),
        (15, 15, 6),
        (20, 20, 2),
        (22, 22, 4),
        (29, 29, 5),
    ]);
    let gpos_rules = vec![
        Some(chain::chain_rule(&[], &[6], &[], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[1], &[5], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[], &[6, 1], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[], &[1, 4], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[], &[1, 3, 4], &[(0, 1)])),
        Some(chain::chain_rule(&[1], &[], &[], &[(0, 1)])),
    ];
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![
            lookup(
                8,
                0x0008,
                vec![chain::chain_classes(
                    &[20],
                    &cls_def,
                    &[None, None, Some(chain::rule_set(&gpos_rules))],
                )],
            ),
            lookup(1, 0, vec![single_pos(&[20], 30, 10)]),
        ],
    );

    let gdef_t = gdef(&[(4, 3), (20, 1), (22, 1), (29, 1)]);
    font(
        35,
        &cmap,
        &advances,
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef_t)],
    )
}

#[test]
fn adr0476_i1_cold_u32_to_u128_handoff_mid_stage_pause_and_gpos_parity() {
    let bytes = build_cold_handoff_font();
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"arab"),
        language: None,
        direction: Direction::Rtl,
    };

    // Case 1: len = 7 (<= 8, use_lazy == false) -> expands in ccmp Lookup 0 to 35 (33..=128),
    // then runs mid-stage Lookup 1, pause, medi/rlig/calt, and GPOS.
    let short_under_8 = "\u{0628}\u{062A}\u{0628}\u{062A}\u{0628}\u{062A}\u{0628}";
    // Case 2: len = 10 (9..=32, use_lazy == true) -> 30 glyphs after ccmp (stays <u32, 32>), then 55 in rlig (handoff).
    let mid_33_to_128 = "\u{0628}\u{064E}".repeat(5);
    // Case 3: len = 18 (9..=32, use_lazy == true) -> expands to 90 in ccmp (u32->u128 handoff),
    // then expands > 128 in rlig (180 glyphs -> lc.warm = true mid-GSUB).
    let expand_over_128_two_stage = "\u{0628}".repeat(18);
    // Case 4: len = 28 (9..=32, use_lazy == true) -> expands > 128 directly in Lookup 0 (140 glyphs).
    let expand_over_128_direct = "\u{0628}".repeat(28);

    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
    ] {
        for text in [
            short_under_8,
            &mid_33_to_128,
            &expand_over_128_two_stage,
            &expand_over_128_direct,
        ] {
            let lazy = shape_fresh(&bytes, &props, text, flags, false);
            let eager = shape_fresh(&bytes, &props, text, flags, true);
            assert_eq!(
                lazy,
                eager,
                "mismatch len={} flags={flags:?}",
                text.chars().count()
            );
        }
    }

    // Confirm mid-stage Lookup 1 (10 -> 20), rlig/calt (23 -> 29), and GPOS (+30 advance) all executed.
    let (infos, pos) = shape_fresh(&bytes, &props, &mid_33_to_128, BufferFlags::DEFAULT, false);
    assert!(
        infos.iter().any(|t| t.0 == 20),
        "ccmp mid-stage lookup 1 must fire"
    );
    assert!(
        infos.iter().any(|t| t.0 == 29),
        "calt post-pause lookup 4 must fire"
    );
    assert!(
        pos.iter().any(|p| p.0 == 510 && p.2 == 30),
        "GPOS ChainContext after GSUB must fire"
    );
}

#[test]
fn adr0476_i2_reverse_chain_single_multi_subtable_and_fallbacks_parity() {
    let cmap: [(u32, u16); 9] = [
        (0x61, 1),   // a
        (0x62, 2),   // b
        (0x63, 3),   // c
        (0x64, 4),   // d
        (0x65, 5),   // e
        (0x66, 6),   // f
        (0x67, 7),   // g
        (0x0300, 9), // combining grave (mark)
        (0x200C, 8), // ZWNJ
    ];
    let advances = [500u16; 25];

    // Lookup 0 (calt, type 8 ReverseChainSingle, IGNORE_MARKS):
    //   Subtable 0: cov=[1], bt=[2], la=[3], subs=[11] (matches when surrounded by 2 and 3)
    //   Subtable 1: cov=[4], bt=[24], la=[5], subs=[12] (non-matching backtrack 24)
    //   Subtable 2: cov=[1], bt=[5], la=[19], subs=[13] (chained: 19 is produced at at+1 by Subtable 3!)
    //   Subtable 3: cov=[6], bt=[1], la=[7], subs=[19] (mutates 6 -> 19 in-place)
    //   Subtable 4: cov=[5], bt=[3], la=[13], subs=[15] (chained: 13 is produced at at+1 by Subtable 2!)
    let gsub = layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![0])],
        &[lookup(
            8,
            0x0008,
            vec![
                reverse_chain_single(&[1], &[&[2]], &[&[3]], &[11]),
                reverse_chain_single(&[4], &[&[24]], &[&[5]], &[12]),
                reverse_chain_single(&[1], &[&[5]], &[&[19]], &[13]),
                reverse_chain_single(&[6], &[&[1]], &[&[7]], &[19]),
                reverse_chain_single(&[5], &[&[3]], &[&[13]], &[15]),
            ],
        )],
    );
    let gdef_t = gdef(&[(9, 3)]);
    let bytes = font(
        25,
        &cmap,
        &advances,
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t)],
    );
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };

    let short_u32 = "ce\u{0300}a\u{0300}fg";
    let chained_zwnj = "ceafg\u{200C}bac";
    let mid_u128 = format!("ceafg{}bac{}", "x".repeat(20), "ce\u{0300}afg");
    let over_128 = format!("ceafg{}", "bac".repeat(45));

    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
    ] {
        for text in [short_u32, chained_zwnj, &mid_u128, &over_128] {
            let lazy = shape_fresh(&bytes, &props, text, flags, false);
            let eager = shape_fresh(&bytes, &props, text, flags, true);
            assert_eq!(
                lazy, eager,
                "reverse mismatch text={text:?} flags={flags:?}"
            );
        }
    }

    // Confirm chained ReverseChainSingle (6->19, 1->13, 5->15) across IGNORE_MARKS executed.
    let (infos, _) = shape_fresh(&bytes, &props, short_u32, BufferFlags::DEFAULT, false);
    assert_eq!(
        infos.iter().map(|t| t.0).collect::<Vec<_>>(),
        vec![3, 15, 9, 13, 9, 19, 7]
    );
}

#[test]
fn adr0476_i3_cold_chain_rule_set_precomputed_class_parity() {
    let cmap: [(u32, u16); 6] = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x66, 15),
    ];
    let advances = [500u16; 25];
    let cls_def = chain::class_def(&[
        (10, 10, 1),
        (11, 11, 2),
        (12, 12, 3),
        (13, 13, 4),
        (14, 14, 5),
        (15, 15, 6),
    ]);
    // > 4 rules mixing input-sequence rules (len_p1 > 1, skipped group) and input-empty
    // lookahead rules (len_p1 == 1), exercising precomputed first/second class checks.
    let rules = vec![
        Some(chain::chain_rule(&[], &[6, 6], &[], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[6, 5], &[], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[5], &[4], &[(0, 1)])),
        Some(chain::chain_rule(&[1], &[], &[3, 4], &[(0, 1)])),
        Some(chain::chain_rule(&[1], &[], &[3, 5], &[(0, 1)])),
        Some(chain::chain_rule(&[1], &[3], &[4, 5], &[(0, 1)])),
    ];
    // Lookup 0: ChainContext::Classes (> 4 rules), Lookup 1: SinglePos (+25, 0)
    // Lookup 2: ChainContext::Glyphs (> 4 rules), Lookup 3: SinglePos (+15, 0)
    let glyph_rules = vec![
        Some(chain::chain_rule(&[], &[15, 15], &[], &[(0, 3)])),
        Some(chain::chain_rule(&[], &[15, 14], &[], &[(0, 3)])),
        Some(chain::chain_rule(&[], &[14], &[13], &[(0, 3)])),
        Some(chain::chain_rule(&[10], &[], &[12, 13], &[(0, 3)])),
        Some(chain::chain_rule(&[10], &[12], &[13, 14], &[(0, 3)])),
    ];
    let gpos = layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![0, 2])],
        &[
            lookup(
                8,
                0,
                vec![chain::chain_classes(
                    &[11],
                    &cls_def,
                    &[None, None, Some(chain::rule_set(&rules))],
                )],
            ),
            lookup(1, 0, vec![single_pos(&[11], 25, 0)]),
            lookup(
                8,
                0,
                vec![chain::chain_glyphs(
                    &[11],
                    &[chain::rule_set(&glyph_rules)],
                    &[Some(0)],
                )],
            ),
            lookup(1, 0, vec![single_pos(&[11], 15, 0)]),
        ],
    );
    let bytes = font(25, &cmap, &advances, vec![(b"GPOS", gpos)]);
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };

    // 12-glyph cold line (!lc.warm && len < WARM_RUN) and 140-glyph warm line.
    let cold_12 = "abcdefabcdef";
    let warm_140 = "abcdefabcd".repeat(14);
    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
    ] {
        for text in [cold_12, &warm_140] {
            let lazy = shape_fresh(&bytes, &props, text, flags, false);
            let eager = shape_fresh(&bytes, &props, text, flags, true);
            assert_eq!(lazy, eager, "rule-set mismatch len={}", text.len());
        }
    }
    let (_, pos) = shape_fresh(&bytes, &props, cold_12, BufferFlags::DEFAULT, false);
    assert_eq!(
        pos[1].2, 40,
        "both Classes (+25 x_offset) and Glyphs (+15 x_offset) rules must apply"
    );
}
