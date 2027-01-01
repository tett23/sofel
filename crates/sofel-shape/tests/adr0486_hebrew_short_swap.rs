//! Integration parity tests for root ADR 0486 (I1):
//! `N1a` Hebrew 2-mark swap (`mcc_run_len == 1 && cur_mcc < prev_mcc`) inside
//! `substitute_pre_short_cached_inner`, covering:
//! - 2-mark descending swap (`05B8` -> `05C1`), flushed on next valid `cur_mcc == 0` char or EOF
//! - multiple 2-mark descending words in a single buffer
//! - fallback on 3+ marks, variation selectors after 2-mark swap, and unmapped glyphs
//! - monotone vs non-monotone cluster levels (`ClusterLevel`)
//! - GPOS `mark` vs non-GPOS `mark` (presentation form composition) parity vs eager plan.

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
    BufferFlags, ClusterLevel, Direction, GlyphInfo, GlyphPosition, ResolvedProperties, Scale,
    Script, ShapePlan, UnicodeBuffer, shape,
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
    cluster_level: ClusterLevel,
    reusable: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let mut buf = reusable.unwrap_or_default();
    buf.clear();
    buf.set_flags(BufferFlags::DEFAULT);
    buf.set_cluster_level(cluster_level);
    for &(cp, cl) in items {
        buf.push(cp, cl);
    }
    let out = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    let shaped = to_shaped(out.glyph_infos(), out.glyph_positions());
    (shaped, out.into_unicode())
}

#[test]
fn adr0486_i1_hebrew_two_mark_swap_and_fallback_parity() {
    let map: &[(u32, u16)] = &[
        (0x0020, 1),  // space
        (0x05D0, 2),  // Alef
        (0x05DC, 3),  // Lamed
        (0x05D5, 4),  // Vav
        (0x05DD, 5),  // Final Mem
        (0x05E9, 6),  // Shin
        (0x05B8, 7),  // Qamats (mcc 21, HAS_HEBREW_COMPOSABLE)
        (0x05C1, 8),  // Shin Dot (mcc 10, HAS_HEBREW_COMPOSABLE)
        (0x05B9, 9),  // Holam (mcc 19, HAS_HEBREW_COMPOSABLE)
        (0x05BD, 10), // Meteg (ccc 22 -> mcc 25, non-composable)
        (0x05B4, 11), // Hiriq (mcc 14)
        (0xFE00, 12), // VS1
        (0xFB2A, 13), // Shin with Shin Dot (presentation form)
        (0xFB2F, 14), // Alef with Qamats (presentation form)
    ];
    let advances = vec![500u16; 15];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 1),
        (6, 1),
        (7, 3),
        (8, 3),
        (9, 3),
        (10, 3),
        (11, 3),
        (12, 3),
        (13, 1),
        (14, 1),
    ]);
    let gpos_mark = support::simple_layout(
        &[b"mark"],
        vec![support::LookupSpec {
            ty: 4,
            flag: 0,
            mark_set: None,
            subtables: vec![support::mark_base(
                &[
                    (7, 0, -100),
                    (8, 0, 200),
                    (9, 0, 220),
                    (10, 0, -80),
                    (11, 0, -120),
                ],
                &[(2, 250, 400), (3, 250, 400), (4, 250, 400), (6, 250, 400)],
            )],
        }],
    );

    let gpos_bytes = support::font(
        15,
        map,
        &advances,
        vec![(b"GDEF", gdef.clone()), (b"GPOS", gpos_mark)],
    );
    let no_gpos_bytes = support::font(15, map, &advances, vec![(b"GDEF", gdef)]);
    let font_gpos = Font::new(&gpos_bytes, 0).expect("valid gpos font");
    let font_no_gpos = Font::new(&no_gpos_bytes, 0).expect("valid no-gpos font");

    let props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Hebr")),
        language: None,
    };

    // Boundary inputs:
    // 1. Long warmup run to ensure lazy_cache is warm.
    let mut long_warm: Vec<(u32, u32)> = Vec::new();
    for k in 0..80u32 {
        let base = k * 3;
        long_warm.push((0x05E9, base));
        long_warm.push((0x05B8, base + 1));
        long_warm.push((0x05C1, base + 2));
    }
    // 2. Single word with 2-mark descending swap flushed at next base (`שָׁלוֹם`)
    let shalom: Vec<(u32, u32)> = [0x05E9, 0x05B8, 0x05C1, 0x05DC, 0x05D5, 0x05B9, 0x05DD]
        .into_iter()
        .enumerate()
        .map(|(i, cp)| (cp, i as u32))
        .collect();
    // 3. 2-mark descending swap at end of buffer (EOF flush)
    let eof_swap = vec![(0x05E9, 0), (0x05B8, 1), (0x05C1, 2)];
    // 4. Two separate words with 2-mark descending swaps + space
    let two_words = vec![
        (0x05E9, 0),
        (0x05B8, 1),
        (0x05C1, 2),
        (0x0020, 3),
        (0x05E9, 4),
        (0x05BD, 5), // mcc 25
        (0x05C1, 6), // mcc 10 < 25 -> swap
    ];
    // 5. 2-mark descending followed by 3rd mark -> `mcc_run_len == 3` fallback
    let three_marks_after_swap = vec![(0x05E9, 0), (0x05B8, 1), (0x05C1, 2), (0x05BD, 3)];
    // 6. 2-mark descending followed by Variation Selector -> VS fallback BEFORE swap!
    let vs_after_swap = vec![(0x05E9, 0), (0x05B8, 1), (0x05C1, 2), (0xFE00, 3)];
    // 7. 2-mark descending followed by space and then unmapped glyph -> fallback after flush
    let unmapped_after_flush = vec![
        (0x05E9, 0),
        (0x05B8, 1),
        (0x05C1, 2),
        (0x0020, 3),
        (0x05EF, 4), // unmapped
    ];
    // 8. 2-mark descending without GPOS mark (composable Hebrew marks -> presentation form path)
    let alef_swap = vec![(0x05D0, 0), (0x05B8, 1), (0x05C1, 2)];
    // 9. 2-mark descending non-composable Hebrew marks (reaches HEBREW_SWAP even without GPOS mark)
    let non_composable_swap = vec![(0x05E9, 0), (0x05BD, 1), (0x05B4, 2)];

    let cases: &[(&str, &[(u32, u32)])] = &[
        ("long_warm", &long_warm),
        ("shalom", &shalom),
        ("eof_swap", &eof_swap),
        ("two_words", &two_words),
        ("three_marks_after_swap", &three_marks_after_swap),
        ("vs_after_swap", &vs_after_swap),
        ("unmapped_after_flush", &unmapped_after_flush),
        ("alef_swap", &alef_swap),
        ("non_composable_swap", &non_composable_swap),
    ];

    for (font_label, font) in [("gpos", &font_gpos), ("no_gpos", &font_no_gpos)] {
        let lazy_plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);
        let eager_plan =
            ShapePlan::new(font.default_instance(), props.clone(), &[]).with_eager_lookups();

        for cl in [
            ClusterLevel::MonotoneGraphemes,
            ClusterLevel::MonotoneCharacters,
            ClusterLevel::Characters,
            ClusterLevel::Graphemes,
        ] {
            let mut warm_lazy = None;
            let mut warm_eager = None;
            for &(name, run) in cases {
                let (lc, _) = shape_out(font, &lazy_plan, run, cl, None);
                let (ec, _) = shape_out(font, &eager_plan, run, cl, None);
                assert_eq!(lc, ec, "{font_label} {cl:?} {name}: cold parity mismatch");

                let (lw, nl) = shape_out(font, &lazy_plan, run, cl, warm_lazy);
                let (ew, ne) = shape_out(font, &eager_plan, run, cl, warm_eager);
                warm_lazy = Some(nl);
                warm_eager = Some(ne);
                assert_eq!(lw, ew, "{font_label} {cl:?} {name}: warm parity mismatch");
                assert_eq!(
                    lw, ec,
                    "{font_label} {cl:?} {name}: warm HEBREW_SWAP vs cold normalize mismatch"
                );
            }
        }
    }
}
