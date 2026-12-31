//! Integration tests for ADR 0452:
//! - I1: column scan (`glyph_lookups::position`), PairCache pair-loop bounds, and warm reuse parity.
//! - I2: Utf8::add_chunk mixed/invalid UTF-8, iter_context lazy sync across recurse, and VORG vertical single-pass.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "support/chain.rs"]
mod chain;
mod support;

use chain::simple_rule;
use sofel_font::Font;
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;

type ShapedOut = Vec<(u32, u32, i32, i32, i32, i32, GlyphFlags)>;

fn shape_out(
    font: &Font<'_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    text: &[u8],
    mut buf: UnicodeBuffer,
) -> (ShapedOut, UnicodeBuffer) {
    buf.set_flags(BufferFlags::DEFAULT);
    buf.set_cluster_level(ClusterLevel::MonotoneCharacters);
    buf.push_utf8(text, 0, None);
    let g = shape(font.default_instance(), scale, plan, buf);
    let out = g
        .glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| {
            (
                i.glyph,
                i.cluster,
                p.x_advance,
                p.y_advance,
                p.x_offset,
                p.y_offset,
                i.flags,
            )
        })
        .collect();
    (out, g.into_unicode())
}

fn shape_fresh(font: &Font<'_>, scale: &Scale, plan: &ShapePlan<'_>, text: &[u8]) -> ShapedOut {
    shape_out(font, scale, plan, text, UnicodeBuffer::new()).0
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
    for &(seq_idx, lookup_idx) in recs {
        b = b.u16(seq_idx).u16(lookup_idx);
    }
    for c in bt_c.into_iter().chain(in_c).chain(la_c) {
        b = b.bytes(&c);
    }
    b.done()
}

#[test]
fn adr0452_i1_pair_cache_and_column_scan_parity() {
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            2,
            0,
            vec![
                support::pair_pos(1, 2, -40),
                support::pair_pos(2, 3, -25),
                support::pair_pos(4, 5, 15),
            ],
        )],
    );
    let mut cmap = Vec::new();
    for i in 0..20u16 {
        cmap.push((0x61 + u32::from(i), i + 1));
    }
    let font_bytes = support::font(32, &cmap, &[600; 32], vec![(b"GPOS", gpos)]);
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let line_long = b"abcdefghabczdeabchijabczdefgh";
    let line_short = b"ab";
    let cold_long = shape_fresh(&font, &scale, &plan, line_long);
    let cold_short = shape_fresh(&font, &scale, &plan, line_short);
    let mut buf = UnicodeBuffer::new();
    for _ in 0..5 {
        let (out, nb) = shape_out(&font, &scale, &plan, line_long, buf);
        assert_eq!(out, cold_long);
        let (out2, nb2) = shape_out(&font, &scale, &plan, line_short, nb);
        assert_eq!(out2, cold_short);
        buf = nb2;
    }
}

#[test]
fn adr0452_i2_utf8_chunk_mixed_and_invalid_bytes() {
    let bytes: &[u8] = &[
        b'a', b'b', 0xC3, 0xA9, // U+00E9 (2-byte)
        0x80, // stray continuation -> replacement
        b'c', 0xE3, 0x81, 0x82, // U+3042 (3-byte)
        0xED, 0xA0, 0x80, // UTF-8 surrogate -> 3 replacements
        0xF0, 0x9F, 0x98, 0x80, // U+1F600 (4-byte)
        0xF4, 0x90, 0x80, 0x80, // > U+10FFFF -> 4 replacements
        b'd', b'e', 0xE3, 0x81, // truncated 3-byte at end -> 2 replacements
    ];
    let mut b_utf8 = UnicodeBuffer::new();
    b_utf8.push_utf8(bytes, 0, None);

    // Build expected scalar + byte-offset clusters using core::str / HarfBuzz byte rules.
    let expected: &[(u32, u32)] = &[
        (0x61, 0),
        (0x62, 1),
        (0x00E9, 2),
        (0xFFFD, 4),
        (0x63, 5),
        (0x3042, 6),
        (0xFFFD, 9),
        (0xFFFD, 10),
        (0xFFFD, 11),
        (0x1F600, 12),
        (0xFFFD, 16),
        (0xFFFD, 17),
        (0xFFFD, 18),
        (0xFFFD, 19),
        (0x64, 20),
        (0x65, 21),
        (0xFFFD, 22),
        (0xFFFD, 23),
    ];
    let actual: Vec<(u32, u32)> = b_utf8.codepoints().zip(b_utf8.clusters()).collect();
    assert_eq!(actual, expected);

    // Reuse the same buffer with pure ASCII and then mixed UTF-8.
    let mut b = b_utf8;
    b.clear();
    b.push_utf8(b"hello", 0, None);
    assert_eq!(
        b.codepoints().collect::<Vec<_>>(),
        vec![0x68, 0x65, 0x6C, 0x6C, 0x6F]
    );
    assert_eq!(b.clusters().collect::<Vec<_>>(), vec![0, 1, 2, 3, 4]);
    b.clear();
    b.push_utf8("日本語a".as_bytes(), 0, None);
    assert_eq!(
        b.codepoints().collect::<Vec<_>>(),
        vec![0x65E5, 0x672C, 0x8A9E, 0x61]
    );
    assert_eq!(b.clusters().collect::<Vec<_>>(), vec![0, 3, 6, 9]);
}

#[test]
fn adr0452_i2_iter_context_lazy_sync_across_recurse_and_single_lookups() {
    // Lookup 0: SingleSubst a(1)->x(10) (called via recurse)
    // Lookup 1: SingleSubst b(2)->y(11) (non-contextual before contextual)
    // Lookup 2: Context Format 1 on [10, 11, 3] calling lookup 3 at pos 2
    // Lookup 3: SingleSubst c(3)->z(12)
    // Lookup 4: ChainContext Format 3: backtrack=[10], input=[11], lookahead=[12], rec (0, 5)
    // Lookup 5: SingleSubst y(11)->w(13)
    // Lookup 6: SingleSubst d(4)->v(14) (non-contextual after contextual)
    let ctx1 = chain::context_glyphs(
        &[10],
        &[chain::rule_set(&[Some(simple_rule(&[11, 3], &[(2, 3)]))])],
        &[Some(0)],
    );
    let chain3 = chain_fmt3(&[&[10]], &[&[11]], &[&[12]], &[(0, 5)]);
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2])])],
        &[
            (b"calt", vec![0, 1, 2]),
            (b"liga", vec![4]),
            (b"rlig", vec![6]),
        ],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(1, 10)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(2, 11)])]),
            support::lookup(5, 0, vec![ctx1]),
            support::lookup(1, 0, vec![support::single_subst(&[(3, 12)])]),
            support::lookup(6, 0, vec![chain3]),
            support::lookup(1, 0, vec![support::single_subst(&[(11, 13)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(4, 14)])]),
        ],
    );
    let font_bytes = support::font(
        20,
        &[(0x61, 1), (0x62, 2), (0x63, 3), (0x64, 4)],
        &[500; 20],
        vec![(b"GSUB", gsub)],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let cold = shape_fresh(&font, &scale, &plan, b"abcd");
    assert_eq!(
        cold.iter().map(|x| x.0).collect::<Vec<_>>(),
        vec![10, 13, 12, 14]
    );
    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        let (warm, nb) = shape_out(&font, &scale, &plan, b"abcd", buf);
        assert_eq!(warm, cold);
        buf = nb;
    }
}

#[test]
fn adr0452_i2_vertical_vorg_single_pass_matches_cold_and_short() {
    // VHEA + VMTX + VORG for direct vertical origins without outline extents.
    let vhea = Buf::new()
        .u32(0x0001_0000) // version 1.0
        .i16(500) // ascent
        .i16(-500) // descent
        .i16(0) // lineGap
        .i16(1000) // advanceHeightMax
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .u16(8) // numOfLongVerMetrics
        .done();
    let mut vmtx = Buf::new();
    for g in 0..8u16 {
        vmtx = vmtx.u16(900 + g * 10).i16(50 + g.cast_signed());
    }
    let vorg = Buf::new()
        .u16(1)
        .u16(0)
        .i16(880) // defaultVertOriginY
        .u16(2) // numVertOriginYMetrics
        .u16(1)
        .i16(850)
        .u16(2)
        .i16(910)
        .done();
    let font_bytes = support::font(
        8,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[600; 8],
        vec![(b"vhea", vhea), (b"vmtx", vmtx.done()), (b"VORG", vorg)],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Hani"),
            language: None,
            direction: Direction::Ttb,
        },
        &[],
    );
    let cold_short = shape_fresh(&font, &scale, &plan, b"abc");
    let cold_long = shape_fresh(&font, &scale, &plan, b"abcabcabcabcabcabc");
    // Expected: y_advance = -(900 + gid*10), x_offset = -300, y_offset = -vorgY
    assert_eq!(cold_short[0].3, -910);
    assert_eq!(cold_short[0].4, -300);
    assert_eq!(cold_short[0].5, -850);
    assert_eq!(cold_short[1].3, -920);
    assert_eq!(cold_short[1].5, -910);
    assert_eq!(cold_short[2].3, -930);
    assert_eq!(cold_short[2].5, -880);

    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        let (w1, nb) = shape_out(&font, &scale, &plan, b"abc", buf);
        assert_eq!(w1, cold_short);
        let (w2, nb2) = shape_out(&font, &scale, &plan, b"abcabcabcabcabcabc", nb);
        assert_eq!(w2, cold_long);
        buf = nb2;
    }
}
