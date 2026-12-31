//! Integration tests for ADR 0426:
//! - I1: ColdScratch reuse on short cold buffers (len <= 8, use_lazy == false,
//!   and overflow > 8 matching subtables) across GSUB/GPOS including nested
//!   Context mutating ahead glyphs and ReverseChainSingle.
//! - I3: !lc.warm mask-absent lookup skip and len <= 32 sub_len <= 1 bypass
//!   followed by warm buffer reuse (shape_count > 0 and len >= 128).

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

const CMAP: [(u32, u16); 10] = [
    (0x61, 1),   // a
    (0x62, 2),   // b
    (0x63, 3),   // c
    (0x64, 4),   // d
    (0x65, 5),   // e
    (0x66, 6),   // f
    (0x67, 7),   // g
    (0x68, 8),   // h
    (0x0300, 9), // combining grave (mark)
    (0x200D, 10),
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
) -> (Vec<(u32, u32, i32, i32, GlyphFlags)>, UnicodeBuffer) {
    buf.set_flags(flags);
    buf.push_utf8(text.as_bytes(), 0, None);
    let g = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    let out = g
        .glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| (i.glyph, i.cluster, p.x_advance, p.x_offset, i.flags))
        .collect();
    (out, g.into_unicode())
}

fn shape_fresh(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    text: &str,
    flags: BufferFlags,
) -> Vec<(u32, u32, i32, i32, GlyphFlags)> {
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

#[test]
fn adr0426_i1_short_cold_gsub_nested_context_and_multi_subtable_parity() {
    // Lookup 0 (liga):
    //   Subtable 0 (Context fmt3): matches [a(1)] (inputCount=1!), calls Lookup 1 at seq 0.
    //   Subtable 1 (Context fmt3): matches [g15] -> calls Lookup 5 (Single 15 -> 16).
    //   Note: g15 is NOT in the initial buffer! Lookup 1 (Context fmt3) matches [a(1), b(2)]
    //   and calls Lookup 2 at seq 1 (b(2) -> g15), leaving c.buffer.idx = 1 (because Lookup 0
    //   had inputCount=1!). Then Lookup 0 visits pos=1 (now g15) and Subtable 1 must fire!
    // Lookup 1 (nested): Context fmt3 [1, 2] -> seq 1 -> Lookup 2.
    // Lookup 2 (nested): Single 2 -> 15.
    // Lookup 3 (calt): Multiple 3 -> [11, 12].
    // Lookup 4 (calt): ReverseChainSingle 6 -> 14 when lookahead is 7.
    // Lookup 5 (nested): Single 15 -> 16.
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"calt", vec![3, 4]), (b"liga", vec![0])],
        &[
            support::lookup(
                5,
                0,
                vec![
                    context_fmt3(&[&[1]], &[(0, 1)]),
                    context_fmt3(&[&[15]], &[(0, 5)]),
                ],
            ),
            support::lookup(5, 0, vec![context_fmt3(&[&[1], &[2]], &[(1, 2)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(2, 15)])]),
            support::lookup(2, 0, vec![support::multiple_subst(3, &[11, 12])]),
            support::lookup(
                8,
                0,
                vec![
                    reverse_chain_single(&[17], &[], &[&[7]], &[18]), // unmatched first subtable
                    reverse_chain_single(&[6], &[], &[&[7]], &[14]),  // matched second subtable
                ],
            ),
            support::lookup(1, 0, vec![support::single_subst(&[(15, 16)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            2,
            0,
            vec![
                support::pair_pos(17, 18, -10), // unmatched
                support::pair_pos(11, 12, -35), // matched after Multiple
            ],
        )],
    );
    let gdef = support::gdef(&[(9, 3)]);
    let bytes = support::font(
        20,
        &CMAP,
        &ADVANCES,
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let lazy = ShapePlan::new(font.default_instance(), props(), &[]);
    let eager = lazy.clone().with_eager_lookups();

    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
    ] {
        for text in ["", "a", "ab", "abc", "abcfg", "abcfgh"] {
            assert_eq!(
                shape_fresh(&font, &lazy, text, flags),
                shape_fresh(&font, &eager, text, flags),
                "text={text:?} flags={flags:?}"
            );
        }
    }
    // Verify the nested Context -> ahead glyph mutation actually triggered Subtable 1 (g15 -> g16)
    let out = shape_fresh(&font, &lazy, "abcfg", BufferFlags::DEFAULT);
    assert_eq!(
        out.iter().map(|t| t.0).collect::<Vec<_>>(),
        vec![1, 16, 11, 12, 14, 7]
    );
}

#[test]
fn adr0426_i1_short_cold_gpos_overflow_scratch_parity() {
    // Build a single GPOS lookup with 12 matching subtables (exceeding ColdScratch inline cap 8)
    // plus several unmatched subtables.
    let mut subs = Vec::new();
    subs.push(support::single_pos(&[19], 10, 0)); // unmatched
    for i in 0..12 {
        let target = ((i % 4) + 1) as u16;
        subs.push(support::single_pos(&[target], 1, 2));
    }
    subs.push(chain_fmt3(&[], &[&[1], &[2]], &[], &[])); // unmatched recordless chain context
    let gpos = support::simple_layout(&[b"kern"], vec![support::lookup(1, 0, subs)]);
    let bytes = support::font(20, &CMAP, &ADVANCES, vec![(b"GPOS", gpos)]);
    let font = Font::new(&bytes, 0).unwrap();
    let lazy = ShapePlan::new(font.default_instance(), props(), &[]);
    let eager = lazy.clone().with_eager_lookups();

    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
    ] {
        for text in ["a", "abcd", "abcdefgh"] {
            assert_eq!(
                shape_fresh(&font, &lazy, text, flags),
                shape_fresh(&font, &eager, text, flags),
                "text={text:?} flags={flags:?}"
            );
        }
    }
}

#[test]
fn adr0426_i3_cold_32_then_warm_reuse_and_masked_out_lookups_parity() {
    // Include:
    // - feature `smcp` (not enabled by default -> mask-absent!)
    // - feature `liga` with sub_len == 1 (bypassed on !lc.warm && len <= 32!)
    // - feature `calt` with sub_len == 2 (uses lazy cache on len > 8!)
    // - GPOS `kern` with sub_len == 1 (bypassed on !lc.warm && len <= 32!)
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"smcp", vec![0]), (b"liga", vec![1]), (b"calt", vec![2])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(1, 11)])]),
            support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 12)])]),
            support::lookup(
                1,
                0,
                vec![
                    support::single_subst(&[(3, 13)]),
                    support::single_subst(&[(4, 14)]),
                ],
            ),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(12, 13, -40)])],
    );
    let bytes = support::font(20, &CMAP, &ADVANCES, vec![(b"GSUB", gsub), (b"GPOS", gpos)]);
    let font = Font::new(&bytes, 0).unwrap();
    let lazy = ShapePlan::new(font.default_instance(), props(), &[]);
    let eager = lazy.clone().with_eager_lookups();

    // 1. Cold medium-short (12 glyphs, 9 <= len <= 32, !lc.warm)
    let cold_text = "abcdabcdabcd";
    let (cold_out, buf) = shape_once(
        &font,
        &lazy,
        cold_text,
        BufferFlags::DEFAULT,
        UnicodeBuffer::new(),
    );
    assert_eq!(
        cold_out,
        shape_fresh(&font, &eager, cold_text, BufferFlags::DEFAULT)
    );

    // 2. Warm reuse on same buffer with shape_count > 0 (must build omitted entries cleanly!)
    let warm_short = "abcd";
    let (warm_out1, buf) = shape_once(&font, &lazy, warm_short, BufferFlags::DEFAULT, buf);
    assert_eq!(
        warm_out1,
        shape_fresh(&font, &eager, warm_short, BufferFlags::DEFAULT)
    );

    // 3. Warm reuse with >= 128 glyphs
    let long_text = "abcd".repeat(40);
    let (warm_out2, _buf) = shape_once(&font, &lazy, &long_text, BufferFlags::DEFAULT, buf);
    assert_eq!(
        warm_out2,
        shape_fresh(&font, &eager, &long_text, BufferFlags::DEFAULT)
    );
}
