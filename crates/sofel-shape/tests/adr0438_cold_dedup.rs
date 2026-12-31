//! Integration tests for ADR 0438 I3 and I4:
//! - I3: Cold path (`!is_warm && len <= COLD_LEN_LIMIT` (32), up to 64
//!   subtables for `<= 16` glyphs and 1 subtable for `17..=32`) handles
//!   multi-subtable lookups, `ChainContextFormat3`, `SequenceContextFormat3`,
//!   duplicate glyphs, `raw_fallback`, and `GPOS` pairs/marks via
//!   `primary_coverage`, `ColdGlyphs`, and `FIRST_COVERED` with exact parity
//!   against `with_eager_lookups()` up to 128 glyphs and past 128.
//! - I4: Keeping `!lc.warm` `.reserve()` alongside multi-subtable cold
//!   direct application preserves cold->warm buffer reuse parity.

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
    BufferFlags, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;

const CMAP: [(u32, u16); 8] = [
    (0x61, 1), // a
    (0x62, 2), // b
    (0x63, 3), // c
    (0x64, 4), // d
    (0x65, 5), // e
    (0x66, 6), // f
    (0x67, 7), // g
    (0x68, 8), // h
];
const ADVANCES: [u16; 20] = [500; 20];

fn props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

fn shape_once(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    text: &str,
    flags: BufferFlags,
    mut buf: UnicodeBuffer,
) -> (
    Vec<(u32, u32, i32, i32, i32, i32, GlyphFlags)>,
    UnicodeBuffer,
) {
    buf.set_flags(flags);
    buf.push_utf8(text.as_bytes(), 0, None);
    let g = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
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

fn shape_fresh(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    text: &str,
    flags: BufferFlags,
) -> Vec<(u32, u32, i32, i32, i32, i32, GlyphFlags)> {
    shape_once(font, plan, text, flags, UnicodeBuffer::new()).0
}

fn context_fmt3(covs: &[&[u16]], recs: &[(u16, u16)]) -> Vec<u8> {
    let cov_bytes: Vec<Vec<u8>> = covs.iter().map(|c| support::coverage(c)).collect();
    let header = 6 + 2 * covs.len() + 4 * recs.len();
    let mut b = Buf::new()
        .u16(3)
        .u16(covs.len() as u16)
        .u16(recs.len() as u16);
    let mut off = header;
    for cb in &cov_bytes {
        b = b.u16(off as u16);
        off += cb.len();
    }
    for &(seq, lid) in recs {
        b = b.u16(seq).u16(lid);
    }
    for cb in &cov_bytes {
        b = b.bytes(cb);
    }
    b.done()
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

fn build_multi_subtable_font() -> Vec<u8> {
    // Lookup 0 (GSUB): 3 ChainContextFormat3 subtables:
    //   sub 0: unmatched glyph 8 (skipped_any = true)
    //   sub 1: [a(1), b(2)] -> at pos 0 apply lookup 1 (a(1) -> g(7)) and pos 1 apply lookup 2 (b(2) -> h(8))
    //   sub 2: [g(7)] -> at pos 0 apply lookup 3 (g(7) -> c(3)) (only reachable after sub 1 runs => triggers raw_fallback!)
    // Lookup 1..3: SingleSubst
    // Lookup 4 (GSUB): multi-subtable ContextFormat3 + SingleSubst
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"calt", vec![0]), (b"liga", vec![4])],
        &[
            support::lookup(
                6,
                0,
                vec![
                    chain_fmt3(&[], &[&[8]], &[], &[]),
                    chain_fmt3(&[], &[&[1], &[2]], &[], &[(0, 1), (1, 2)]),
                    chain_fmt3(&[], &[&[7]], &[], &[(0, 3)]),
                ],
            ),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 7)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(2, 8)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(7, 3)])]),
            support::lookup(
                5,
                0,
                vec![
                    context_fmt3(&[&[6]], &[]),
                    context_fmt3(&[&[3], &[8]], &[(0, 1)]),
                ],
            ),
        ],
    );
    // GPOS: multi-subtable PairGlyphs + ChainContextFormat3 positioning
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![
            support::lookup(
                2,
                0,
                vec![
                    support::pair_pos(6, 6, -15),
                    support::pair_pos(7, 8, -45),
                    support::pair_pos(3, 8, -25),
                ],
            ),
            support::lookup(
                8,
                0,
                vec![
                    chain_fmt3(&[], &[&[6]], &[], &[]),
                    chain_fmt3(&[], &[&[7], &[8]], &[], &[(0, 0)]),
                ],
            ),
        ],
    );
    support::font(20, &CMAP, &ADVANCES, vec![(b"GSUB", gsub), (b"GPOS", gpos)])
}

#[test]
fn adr0438_i3_multi_subtable_cold_67_128_and_fallback_parity() {
    let bytes = build_multi_subtable_font();
    let font = Font::new(&bytes, 0).unwrap();
    let lazy = ShapePlan::new(font.default_instance(), props(), &[]);
    let eager = lazy.clone().with_eager_lookups();

    let s12 = "ababccddaaaa";
    let s16 = "ab".repeat(8);
    let s17 = "ab".repeat(8) + "c";
    let s29 = "ab".repeat(14) + "c";
    let s32 = "ab".repeat(16);
    let s33 = "ab".repeat(16) + "c";
    let s67 = "abccde".repeat(11) + "a";
    let s128 = "ab".repeat(64);
    let s129 = "ab".repeat(64) + "a";
    let cases = [
        "",
        "a",
        "ab",
        "abababcc",
        s12,
        &s16,
        &s17,
        &s29,
        &s32,
        &s33,
        &s67,
        &s128,
        &s129,
        "aaaaaaaaaaaa",
    ];
    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
    ] {
        for text in cases {
            assert_eq!(
                shape_fresh(&font, &lazy, text, flags),
                shape_fresh(&font, &eager, text, flags),
                "len={} flags={flags:?}",
                text.len()
            );
        }
    }
}

#[test]
fn adr0438_i4_cold_multi_subtable_keeps_warm_reuse_parity() {
    let bytes = build_multi_subtable_font();
    let font = Font::new(&bytes, 0).unwrap();
    let lazy = ShapePlan::new(font.default_instance(), props(), &[]);
    let eager = lazy.clone().with_eager_lookups();

    // 1. Cold 12-char run (allocates LazyLayoutCache while preserving warm reserve)
    let (out1, buf) = shape_once(
        &font,
        &lazy,
        "ababccddaaaa",
        BufferFlags::DEFAULT,
        UnicodeBuffer::new(),
    );
    assert_eq!(
        out1,
        shape_fresh(&font, &eager, "ababccddaaaa", BufferFlags::DEFAULT)
    );

    // 2. Warm reuse on short text (shape_count > 0)
    let (out2, buf) = shape_once(&font, &lazy, "ab", BufferFlags::DEFAULT, buf);
    assert_eq!(out2, shape_fresh(&font, &eager, "ab", BufferFlags::DEFAULT));

    // 3. Warm reuse on >= 128 chars
    let long = "abccde".repeat(27);
    let (out3, buf) = shape_once(&font, &lazy, &long, BufferFlags::DEFAULT, buf);
    assert_eq!(
        out3,
        shape_fresh(&font, &eager, &long, BufferFlags::DEFAULT)
    );

    // 4. Subsequent short reuse after warm
    let (out4, _buf) = shape_once(&font, &lazy, "abccdeab", BufferFlags::DEFAULT, buf);
    assert_eq!(
        out4,
        shape_fresh(&font, &eager, "abccdeab", BufferFlags::DEFAULT)
    );
}
