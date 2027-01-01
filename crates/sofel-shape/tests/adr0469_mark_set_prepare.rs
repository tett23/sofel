//! Integration tests for ADR 0469 I1:
//! lazy `MarkSetPages::ensure_prepared` triggered from `apply_by_rules`
//! (`list.side_mask != 0`) and `apply_marks` matches
//! `ShapePlan::with_eager_lookups()` across matching marks, filtered-out
//! marks, out-of-range mark sets, and short/long warm buffers.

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

fn gdef_with_mark_sets(classes: &[(u16, u16)], mark_sets: &[&[u16]]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();

    let covs: Vec<Vec<u8>> = mark_sets.iter().map(|s| support::coverage(s)).collect();
    let mgs_hdr = 4 + 4 * covs.len();
    let mut mgs = Buf::new().u16(1).u16(covs.len() as u16);
    let mut off = mgs_hdr;
    for c in &covs {
        mgs = mgs.u32(off as u32);
        off += c.len();
    }
    for c in &covs {
        mgs = mgs.bytes(c);
    }
    let mgs = mgs.done();

    let cd_off = 14u16;
    let mgs_off = cd_off + cd.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(mgs_off)
        .bytes(&cd)
        .bytes(&mgs)
        .done()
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

fn collect_out(g: &sofel_shape::GlyphBuffer) -> Vec<(u32, u32, u32, i32, i32, i32, i32)> {
    g.glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| {
            (
                i.glyph,
                i.cluster,
                i.flags.0,
                p.x_advance,
                p.y_advance,
                p.x_offset,
                p.y_offset,
            )
        })
        .collect()
}

#[test]
fn adr0469_i1_mark_set_prepare_matches_eager_for_rules_and_marks() {
    // Glyphs: 1='a'(base), 2='b'(base), 3='c'(base), 4=replaced(base),
    //         5=U+0300(mark, in set 0), 6=U+0301(mark, in set 1).
    let cmap = [
        (0x61, 1u16),
        (0x62, 2u16),
        (0x63, 3u16),
        (0x0300, 5u16),
        (0x0301, 6u16),
    ];
    let classes = [(1, 1), (2, 1), (3, 1), (4, 1), (5, 3), (6, 3)];
    let gdef = gdef_with_mark_sets(&classes, &[&[5], &[6]]);

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![0])],
        &[
            // Lookup 0: ChainContext (side_mask != 0) using mark filtering set 0.
            // Mark 5 is visible (blocks `a <mark5> b c`), mark 6 is skipped (`a <mark6> b c` matches).
            support::LookupSpec {
                ty: 6,
                flag: 0,
                mark_set: Some(0),
                subtables: vec![chain_fmt3(&[&[1]], &[&[2]], &[&[3]], &[(0, 1)])],
            },
            // Lookup 1: SingleSubst 2 -> 4.
            support::lookup(1, 0, vec![support::single_subst(&[(2, 4)])]),
        ],
    );

    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"mark", vec![0, 1, 2])],
        &[
            // Lookup 0: MarkToBase using mark set 0 (anchors mark 5 on base 1/2/3/4, skips mark 6).
            support::LookupSpec {
                ty: 4,
                flag: 0,
                mark_set: Some(0),
                subtables: vec![support::mark_base(
                    &[(5, 10, 20), (6, 30, 40)],
                    &[(1, 100, 200), (2, 120, 220), (4, 140, 240)],
                )],
            },
            // Lookup 1: MarkToBase using mark set 1 (anchors mark 6 on base 1/4, skips mark 5).
            support::LookupSpec {
                ty: 4,
                flag: 0,
                mark_set: Some(1),
                subtables: vec![support::mark_base(
                    &[(5, 5, 5), (6, 15, 25)],
                    &[(1, 110, 210), (4, 150, 250)],
                )],
            },
            // Lookup 2: MarkToBase with out-of-range mark set 9 (fallback path).
            support::LookupSpec {
                ty: 4,
                flag: 0,
                mark_set: Some(9),
                subtables: vec![support::mark_base(&[(5, 1, 2)], &[(1, 50, 60)])],
            },
        ],
    );

    let bytes = support::font(
        10,
        &cmap,
        &[500; 10],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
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

    let mut lazy_buf = UnicodeBuffer::new();
    let mut eager_buf = UnicodeBuffer::new();

    // Warm up lazy_cache with long runs (> 12 glyphs) containing both filtered and unfiltered marks.
    let warmup = "a\u{0300}bca\u{0301}bca\u{0300}bca\u{0301}bc";
    for _ in 0..3 {
        lazy_buf.push_utf8(warmup.as_bytes(), 0, None);
        lazy_buf = shape(font.default_instance(), &scale, &lazy_plan, lazy_buf).into_unicode();
        eager_buf.push_utf8(warmup.as_bytes(), 0, None);
        eager_buf = shape(font.default_instance(), &scale, &eager_plan, eager_buf).into_unicode();
    }

    let cases = [
        "a\u{0300}bc",
        "a\u{0301}bc",
        "a\u{0300}\u{0301}bc",
        "a\u{0301}a\u{0300}bc",
        warmup,
    ];
    for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        for &text in &cases {
            lazy_buf.set_flags(flags);
            lazy_buf.push_utf8(text.as_bytes(), 0, None);
            let lg = shape(font.default_instance(), &scale, &lazy_plan, lazy_buf);

            eager_buf.set_flags(flags);
            eager_buf.push_utf8(text.as_bytes(), 0, None);
            let eg = shape(font.default_instance(), &scale, &eager_plan, eager_buf);

            assert_eq!(
                collect_out(&lg),
                collect_out(&eg),
                "text={text:?} flags={flags:?}"
            );
            lazy_buf = lg.into_unicode();
            eager_buf = eg.into_unicode();
        }
    }
}
