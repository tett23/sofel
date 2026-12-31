//! Integration tests for ADR 0468 I1:
//! warm short-run GSUB direct digest dispatch (`apply_short_warm_gsub`)
//! matches `ShapePlan::with_eager_lookups()` across boundaries (`0`, `1`,
//! `12`, `13` glyphs, expansion past `12` mid-GSUB, short run after long run
//! with prior `lc.column_word`, multi-stage pauses, and `PRODUCE_UNSAFE_TO_CONCAT`).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::build::Buf;

fn multiple_subst(glyph: u16, repl: &[u16]) -> Vec<u8> {
    let cov = support::coverage(&[glyph]);
    let seq = {
        let mut b = Buf::new().u16(repl.len() as u16);
        for &r in repl {
            b = b.u16(r);
        }
        b.done()
    };
    let seq_off = 6 + cov.len();
    Buf::new()
        .u16(1)
        .u16(6)
        .u16(1)
        .u16(seq_off as u16)
        .bytes(&cov)
        .bytes(&seq)
        .done()
}

fn collect_out(g: &sofel_shape::GlyphBuffer) -> Vec<(u32, u32, u32, i32, i32)> {
    g.glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| (i.glyph, i.cluster, i.flags.0, p.x_advance, p.x_offset))
        .collect()
}

#[test]
fn adr0468_i1_short_warm_gsub_matches_eager_across_boundaries() {
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"ccmp", vec![0]), (b"liga", vec![1])],
        &[
            // Lookup 0: multiple subst expanding glyph 1 into 4 glyphs (10, 11, 12, 13).
            support::lookup(2, 0, vec![multiple_subst(1, &[10, 11, 12, 13])]),
            // Lookup 1: ligature combining (10, 11) -> 14.
            support::lookup(4, 0, vec![support::ligature_subst(10, &[(&[11], 14)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(14, 12, -45)])],
    );
    let bytes = support::font(
        16,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500; 16],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy_plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager_plan = lazy_plan.clone().with_eager_lookups();

    // Warm up with a long run (> 12 glyphs) so `lc.warm == true` and `lc.column_word == 0`.
    let mut lazy_buf = UnicodeBuffer::new();
    let mut eager_buf = UnicodeBuffer::new();
    let long_input = "bbbbbbbbbbbbbbb"; // 15 glyphs
    for _ in 0..2 {
        lazy_buf.push_utf8(long_input.as_bytes(), 0, None);
        lazy_buf = shape(font.default_instance(), &scale, &lazy_plan, lazy_buf).into_unicode();
        eager_buf.push_utf8(long_input.as_bytes(), 0, None);
        eager_buf = shape(font.default_instance(), &scale, &eager_plan, eager_buf).into_unicode();
    }

    // Boundary inputs: empty (0), 1, 4 (expands 4 -> 16 > 12 mid-GSUB), 12 (exact limit), 13 (past limit),
    // plus `PRODUCE_UNSAFE_TO_CONCAT`.
    let cases = ["", "b", "aaaa", "abbbbbbbbbbb", "abbbbbbbbbbbb", "abca"];
    for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        for &text in &cases {
            lazy_buf.set_flags(flags);
            lazy_buf.push_utf8(text.as_bytes(), 0, None);
            let g_lazy = shape(font.default_instance(), &scale, &lazy_plan, lazy_buf);
            let out_lazy = collect_out(&g_lazy);
            lazy_buf = g_lazy.into_unicode();

            eager_buf.set_flags(flags);
            eager_buf.push_utf8(text.as_bytes(), 0, None);
            let g_eager = shape(font.default_instance(), &scale, &eager_plan, eager_buf);
            let out_eager = collect_out(&g_eager);
            eager_buf = g_eager.into_unicode();

            assert_eq!(out_lazy, out_eager, "mismatch for {text:?} flags={flags:?}");
        }
    }
}
