//! Integration tests for ADR 0427:
//! - I1, I2: `lookup_props == 0 && !has_di` specialization in `match_input`,
//!   `match_lookahead`, and `match_backtrack`, `first_lig_id == 0`, and
//!   streamlined `iter_next_slow` / `iter_prev`.
//! - I3: `collect_word0_into` and `collect_present` length transitions on reused buffers.
//! - I4: Pre-sliced `set_unicode_props_all`, `normalize_ascii_default`,
//!   `substitute_pre` (hoisted GDEF lookup), and `propagate_flags`.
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

const CMAP: [(u32, u16); 17] = [
    (0x31, 16),    // '1'
    (0x32, 17),    // '2'
    (0x61, 1),     // 'a'
    (0x62, 2),     // 'b'
    (0x63, 3),     // 'c'
    (0x64, 4),     // 'd'
    (0x65, 5),     // 'e'
    (0x66, 6),     // 'f'
    (0x67, 7),     // 'g'
    (0x0300, 8),   // combining grave (mark)
    (0x0301, 9),   // combining acute (mark)
    (0x180B, 18),  // Mongolian free variation selector (hidden default ignorable)
    (0x200C, 19),  // ZWNJ (default ignorable)
    (0x200D, 10),  // ZWJ (default ignorable)
    (0x2044, 20),  // fraction slash
    (0x1F1FA, 21), // regional indicator U
    (0x1F600, 22), // extended pictographic
];
const ADVANCES: [u16; 24] = [500; 24];

fn latin_props() -> ResolvedProperties {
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

fn class_def_fmt1(start: u16, classes: &[u16]) -> Vec<u8> {
    let mut b = Buf::new().u16(1).u16(start).u16(classes.len() as u16);
    for &c in classes {
        b = b.u16(c);
    }
    b.done()
}

fn class_def_fmt2(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut b = Buf::new().u16(2).u16(ranges.len() as u16);
    for &(first, last, cls) in ranges {
        b = b.u16(first).u16(last).u16(cls);
    }
    b.done()
}

fn chain_rule(bt: &[u16], inp: &[u16], la: &[u16], recs: &[(u16, u16)]) -> Vec<u8> {
    let mut b = Buf::new().u16(bt.len() as u16);
    for &v in bt {
        b = b.u16(v);
    }
    b = b.u16((inp.len() + 1) as u16);
    for &v in inp {
        b = b.u16(v);
    }
    b = b.u16(la.len() as u16);
    for &v in la {
        b = b.u16(v);
    }
    b = b.u16(recs.len() as u16);
    for &(seq, lid) in recs {
        b = b.u16(seq).u16(lid);
    }
    b.done()
}

fn chain_rule_set(rules: &[Vec<u8>]) -> Vec<u8> {
    let hdr = 2 + 2 * rules.len();
    let mut body = Vec::new();
    let mut b = Buf::new().u16(rules.len() as u16);
    for r in rules {
        b = b.u16((hdr + body.len()) as u16);
        body.extend_from_slice(r);
    }
    let mut out = b.done();
    out.extend_from_slice(&body);
    out
}

fn chain_context_fmt1(cov_glyph: u16, rules: &[Vec<u8>]) -> Vec<u8> {
    let cov = support::coverage(&[cov_glyph]);
    let set = chain_rule_set(rules);
    let hdr = 8;
    let cov_off = hdr;
    let set_off = cov_off + cov.len();
    Buf::new()
        .u16(1)
        .u16(cov_off as u16)
        .u16(1)
        .u16(set_off as u16)
        .bytes(&cov)
        .bytes(&set)
        .done()
}

fn chain_context_fmt2(
    cov_glyphs: &[u16],
    bt_cd: &[u8],
    in_cd: &[u8],
    la_cd: &[u8],
    sets: &[Option<Vec<u8>>],
) -> Vec<u8> {
    let cov = support::coverage(cov_glyphs);
    let hdr = 12 + 2 * sets.len();
    let cov_off = hdr;
    let bt_off = cov_off + cov.len();
    let in_off = bt_off + bt_cd.len();
    let la_off = in_off + in_cd.len();
    let mut body = Vec::new();
    let mut b = Buf::new()
        .u16(2)
        .u16(cov_off as u16)
        .u16(bt_off as u16)
        .u16(in_off as u16)
        .u16(la_off as u16)
        .u16(sets.len() as u16);
    let sets_base = la_off + la_cd.len();
    for s in sets {
        if let Some(bytes) = s {
            b = b.u16((sets_base + body.len()) as u16);
            body.extend_from_slice(bytes);
        } else {
            b = b.u16(0);
        }
    }
    let mut out = b.done();
    out.extend_from_slice(&cov);
    out.extend_from_slice(bt_cd);
    out.extend_from_slice(in_cd);
    out.extend_from_slice(la_cd);
    out.extend_from_slice(&body);
    out
}

fn chain_context_fmt3(
    bt: &[&[u16]],
    inp: &[&[u16]],
    la: &[&[u16]],
    recs: &[(u16, u16)],
) -> Vec<u8> {
    let hdr =
        2 + (2 + 2 * bt.len()) + (2 + 2 * inp.len()) + (2 + 2 * la.len()) + (2 + 4 * recs.len());
    let mut cov_body = Vec::new();
    let mut b = Buf::new().u16(3).u16(bt.len() as u16);
    for glyphs in bt {
        b = b.u16((hdr + cov_body.len()) as u16);
        cov_body.extend_from_slice(&support::coverage(glyphs));
    }
    b = b.u16(inp.len() as u16);
    for glyphs in inp {
        b = b.u16((hdr + cov_body.len()) as u16);
        cov_body.extend_from_slice(&support::coverage(glyphs));
    }
    b = b.u16(la.len() as u16);
    for glyphs in la {
        b = b.u16((hdr + cov_body.len()) as u16);
        cov_body.extend_from_slice(&support::coverage(glyphs));
    }
    b = b.u16(recs.len() as u16);
    for &(seq, lid) in recs {
        b = b.u16(seq).u16(lid);
    }
    let mut out = b.done();
    out.extend_from_slice(&cov_body);
    out
}

fn seq_context_fmt1(cov_glyph: u16, rules: &[(&[u16], &[(u16, u16)])]) -> Vec<u8> {
    let mut r_bytes = Vec::new();
    for &(inp, recs) in rules {
        let mut rb = Buf::new()
            .u16((inp.len() + 1) as u16)
            .u16(recs.len() as u16);
        for &g in inp {
            rb = rb.u16(g);
        }
        for &(seq, lid) in recs {
            rb = rb.u16(seq).u16(lid);
        }
        r_bytes.push(rb.done());
    }
    let set = chain_rule_set(&r_bytes);
    let cov = support::coverage(&[cov_glyph]);
    let hdr = 8;
    let cov_off = hdr;
    let set_off = cov_off + cov.len();
    Buf::new()
        .u16(1)
        .u16(cov_off as u16)
        .u16(1)
        .u16(set_off as u16)
        .bytes(&cov)
        .bytes(&set)
        .done()
}

fn reverse_chain_subst(input: &[u16], bt: &[&[u16]], la: &[&[u16]], subs: &[u16]) -> Vec<u8> {
    let hdr = 4 + (2 + 2 * bt.len()) + (2 + 2 * la.len()) + (2 + 2 * subs.len());
    let mut cov_body = Vec::new();
    let mut b = Buf::new().u16(1).u16(hdr as u16);
    cov_body.extend_from_slice(&support::coverage(input));
    b = b.u16(bt.len() as u16);
    for glyphs in bt {
        b = b.u16((hdr + cov_body.len()) as u16);
        cov_body.extend_from_slice(&support::coverage(glyphs));
    }
    b = b.u16(la.len() as u16);
    for glyphs in la {
        b = b.u16((hdr + cov_body.len()) as u16);
        cov_body.extend_from_slice(&support::coverage(glyphs));
    }
    b = b.u16(subs.len() as u16);
    for &s in subs {
        b = b.u16(s);
    }
    let mut out = b.done();
    out.extend_from_slice(&cov_body);
    out
}

/// GDEF v1.2 with GlyphClassDef, MarkAttachClassDef, and one MarkGlyphSets coverage.
fn gdef_with_mark_sets(
    classes: &[(u16, u16)],
    mark_attach: &[(u16, u16)],
    mark_set0: &[u16],
) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();

    let mut ma_ranges: Vec<(u16, u16, u16)> = mark_attach.iter().map(|&(g, c)| (g, g, c)).collect();
    ma_ranges.sort();
    let ma = class_def_fmt2(&ma_ranges);

    let cov = support::coverage(mark_set0);
    // MarkGlyphSetsDef: format 1, count 1, offset32 = 8, followed by cov.
    let mgs = Buf::new().u16(1).u16(1).u32(8).bytes(&cov).done();

    let cd_off = 14u16;
    let ma_off = cd_off + cd.len() as u16;
    let mgs_off = ma_off + ma.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(ma_off)
        .u16(0)
        .u16(mgs_off)
        .bytes(&cd)
        .bytes(&ma)
        .bytes(&mgs)
        .done()
}

#[test]
fn adr0427_i1_i2_context_match_props0_di_and_lig_parity() {
    // GSUB lookups:
    // 0 (liga, IGNORE_MARKS=0x0008): a + b -> 11, c + d -> 12
    // 1 (nested): single subst 5 -> 13, 6 -> 14
    // 2 (calt, props=0): fmt1 chain bt=[11], inp=[8, 5], la=[6, 7] -> nested 1 at seq 1 (first_lig_id != 0)
    // 3 (calt, props=0): fmt2 chain (classes) bt=[1, 2], inp=[5, 6], la=[7] -> nested 1 at seq 0 (first_lig_id == 0)
    // 4 (calt, props=0): fmt3 chain (coverages) bt=[2], inp=[5, 6], la=[7] -> nested 1 at seq 0
    // 5 (calt, props=0): seq context fmt1: [3, 5, 6] -> nested 1 at seq 1
    // 6 (calt, props=0x0008 IGNORE_MARKS): fmt2 chain bt=[11], inp=[5], la=[6] -> nested 1 at seq 0
    // 7 (calt, props=USE_MARK_FILTERING_SET mark_set=0): fmt3 chain bt=[1], inp=[5], la=[6] -> nested 1 at seq 0
    // 8 (calt, props=0): reverse chain 7 -> 15 when bt=[13] and la=[4]
    let l0 = support::lookup(
        4,
        0x0008,
        vec![
            support::ligature_subst(1, &[(&[2], 11)]),
            support::ligature_subst(3, &[(&[4], 12)]),
        ],
    );
    let l1 = support::lookup(1, 0, vec![support::single_subst(&[(5, 13), (6, 14)])]);
    let l2 = support::lookup(
        6,
        0,
        vec![chain_context_fmt1(
            8,
            &[chain_rule(&[11], &[5], &[6, 7], &[(1, 1)])],
        )],
    );
    let bt_cd = class_def_fmt2(&[(1, 2, 1), (3, 4, 2)]);
    let in_cd = class_def_fmt1(5, &[1, 2]);
    let la_cd = class_def_fmt2(&[(7, 7, 1)]);
    let l3 = support::lookup(
        6,
        0,
        vec![chain_context_fmt2(
            &[5],
            &bt_cd,
            &in_cd,
            &la_cd,
            &[
                None,
                Some(chain_rule_set(&[chain_rule(
                    &[1, 1],
                    &[2],
                    &[1],
                    &[(0, 1)],
                )])),
            ],
        )],
    );
    let l4 = support::lookup(
        6,
        0,
        vec![chain_context_fmt3(
            &[&[2]],
            &[&[5], &[6]],
            &[&[7]],
            &[(0, 1)],
        )],
    );
    let l5 = support::lookup(5, 0, vec![seq_context_fmt1(3, &[(&[5, 6], &[(1, 1)])])]);
    let l6 = support::lookup(
        6,
        0x0008,
        vec![chain_context_fmt2(
            &[5],
            &class_def_fmt2(&[(11, 11, 1)]),
            &in_cd,
            &class_def_fmt2(&[(6, 6, 1)]),
            &[
                None,
                Some(chain_rule_set(&[chain_rule(&[1], &[], &[1], &[(0, 1)])])),
            ],
        )],
    );
    let mut l7 = support::lookup(
        6,
        0,
        vec![chain_context_fmt3(&[&[1]], &[&[5]], &[&[6]], &[(0, 1)])],
    );
    l7.mark_set = Some(0);
    let l8 = support::lookup(
        8,
        0,
        vec![reverse_chain_subst(&[7], &[&[13]], &[&[4]], &[15])],
    );

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"liga", vec![0]), (b"calt", vec![2, 3, 4, 5, 6, 7, 8])],
        &[l0, l1, l2, l3, l4, l5, l6, l7, l8],
    );

    // GPOS:
    // 0 (nested): single pos 5,13,15 -> x_advance += 30
    // 1 (kern, props=0): fmt2 chain bt=[1], inp=[13, 6], la=[7] -> nested 0 at seq 0
    // 2 (kern, props=0x0008): fmt3 chain bt=[11], inp=[13], la=[7] -> nested 0 at seq 0
    let p0 = support::lookup(1, 0, vec![support::single_pos(&[5, 13, 15], 0, 30)]);
    let p1 = support::lookup(
        8,
        0,
        vec![chain_context_fmt2(
            &[13],
            &class_def_fmt2(&[(1, 2, 1)]),
            &class_def_fmt2(&[(13, 13, 1), (6, 6, 2)]),
            &la_cd,
            &[
                None,
                Some(chain_rule_set(&[chain_rule(&[1], &[2], &[1], &[(0, 0)])])),
            ],
        )],
    );
    let p2 = support::lookup(
        8,
        0x0008,
        vec![chain_context_fmt3(&[&[11]], &[&[13]], &[&[7]], &[(0, 0)])],
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![1, 2])],
        &[p0, p1, p2],
    );

    let gdef = gdef_with_mark_sets(
        &[
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (5, 1),
            (6, 1),
            (7, 1),
            (8, 3),
            (9, 3),
            (11, 2),
            (12, 2),
        ],
        &[(8, 1), (9, 2)],
        &[8],
    );

    let bytes = support::font(
        24,
        &CMAP,
        &ADVANCES,
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let lazy_plan = ShapePlan::new(font.default_instance(), latin_props(), &[]);
    let eager_plan =
        ShapePlan::new(font.default_instance(), latin_props(), &[]).with_eager_lookups();

    let cases = [
        "",
        "a",
        "ab",
        "abefg",
        "abefgd",
        "cefg",
        "a\u{0300}befg",
        "a\u{0300}b\u{0301}efg",
        "a\u{0300}\u{200D}be\u{200D}fg",
        "ab\u{200D}ef\u{200D}g",
        "a\u{200C}\u{180B}efg",
        "a\u{0301}efg",
        "abef",
        "a\u{0300}be",
    ];

    for plan in [&lazy_plan, &eager_plan] {
        for flags in [
            BufferFlags::default(),
            BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
            BufferFlags(
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT.0
                    | BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL.0,
            ),
        ] {
            let mut buf = UnicodeBuffer::new();
            for round in 0..4 {
                for &text in &cases {
                    let (got, next) = shape_once(&font, plan, text, flags, buf);
                    buf = next;
                    let expected = shape_fresh(&font, plan, text, flags);
                    assert_eq!(
                        got, expected,
                        "parity mismatch round={round} text={text:?} flags={flags:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn adr0427_i3_reused_buffer_collect_present_length_transitions() {
    // Font with 1-word lookups and multi-word (>64) lookups to cover both
    // collect_word0_into and load_column / note_glyph transitions across length changes.
    let mut lookups = Vec::new();
    lookups.push(support::lookup(
        1,
        0,
        vec![support::single_subst(&[(1, 11)])],
    ));
    lookups.push(support::lookup(
        1,
        0,
        vec![support::single_subst(&[(2, 12)])],
    ));
    for _ in 2..70 {
        lookups.push(support::lookup(
            1,
            0,
            vec![support::single_subst(&[(7, 15)])],
        ));
    }
    let single_word_gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![0, 1])],
        &lookups[..2],
    );
    let multi_word_gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", (0..70).collect())],
        &lookups,
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[support::lookup(2, 0, vec![support::pair_pos(11, 12, -20)])],
    );

    let b1 = support::font(
        24,
        &CMAP,
        &ADVANCES,
        vec![(b"GSUB", single_word_gsub), (b"GPOS", gpos.clone())],
    );
    let b2 = support::font(
        24,
        &CMAP,
        &ADVANCES,
        vec![(b"GSUB", multi_word_gsub), (b"GPOS", gpos)],
    );
    let f1 = Font::new(&b1, 0).unwrap();
    let f2 = Font::new(&b2, 0).unwrap();
    let p1 = ShapePlan::new(f1.default_instance(), latin_props(), &[]);
    let p2 = ShapePlan::new(f2.default_instance(), latin_props(), &[]);

    let long_a = "ab".repeat(90);
    let short = "cd";
    let long_with_new = format!("{}efg{}", "ab".repeat(60), "cd".repeat(50));
    let sequence = [
        long_a.as_str(),
        short,
        "",
        "a",
        long_with_new.as_str(),
        "efg",
        long_a.as_str(),
    ];

    for (font, plan) in [(&f1, &p1), (&f2, &p2)] {
        let mut buf = UnicodeBuffer::new();
        for &text in &sequence {
            let (got, next) = shape_once(font, plan, text, BufferFlags::default(), buf);
            buf = next;
            let expected = shape_fresh(font, plan, text, BufferFlags::default());
            assert_eq!(
                got,
                expected,
                "length transition mismatch on len={}",
                text.len()
            );
        }
    }
}

#[test]
fn adr0427_i4_presliced_props_gdef_and_propagate_flags_parity() {
    // Font A: GDEF classes + mark attach + liga (creates shared clusters) + frac + GPOS pair/mark.
    let l0 = support::lookup(1, 0, vec![support::single_subst(&[(16, 17)])]); // frac '1'->'2'
    let l1 = support::lookup(4, 0x0008, vec![support::ligature_subst(1, &[(&[2], 11)])]);
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"frac", vec![0]), (b"liga", vec![1])],
        &[l0, l1],
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"kern", vec![0]), (b"mark", vec![1])],
        &[
            support::lookup(2, 0, vec![support::pair_pos(11, 3, -15)]),
            support::lookup(
                4,
                0,
                vec![support::mark_base(
                    &[(8, 0, 0), (9, 5, 5)],
                    &[(11, 100, 200), (1, 100, 200)],
                )],
            ),
        ],
    );
    let gdef = gdef_with_mark_sets(
        &[(1, 1), (2, 1), (3, 1), (8, 3), (9, 3), (11, 2)],
        &[(8, 1), (9, 2)],
        &[8],
    );
    let bytes_gdef = support::font(
        24,
        &CMAP,
        &ADVANCES,
        vec![
            (b"GSUB", gsub.clone()),
            (b"GPOS", gpos.clone()),
            (b"GDEF", gdef),
        ],
    );
    // Font B: No GDEF (exercises fallback_glyph_classes + !has_gdef_classes path).
    let bytes_nogdef = support::font(24, &CMAP, &ADVANCES, vec![(b"GSUB", gsub), (b"GPOS", gpos)]);

    let f_gdef = Font::new(&bytes_gdef, 0).unwrap();
    let f_nogdef = Font::new(&bytes_nogdef, 0).unwrap();
    let p_gdef = ShapePlan::new(f_gdef.default_instance(), latin_props(), &[]);
    let p_nogdef = ShapePlan::new(f_nogdef.default_instance(), latin_props(), &[]);

    let long_ascii = "abcdefg ".repeat(40);
    let cases = [
        "",
        "a",
        "hello",
        long_ascii.as_str(),
        "a\u{0300}\u{0301}bc",
        "a\u{0300}bc",
        "1\u{2044}2",
        "a\u{200D}\u{1F600}\u{180B}\u{200C}b",
        "\u{1F1FA}\u{1F1FA}\u{1F1FA}",
    ];

    for (font, plan) in [(&f_gdef, &p_gdef), (&f_nogdef, &p_nogdef)] {
        for flags in [
            BufferFlags::default(),
            BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
            BufferFlags(
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT.0
                    | BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL.0,
            ),
        ] {
            let mut buf = UnicodeBuffer::new();
            for _ in 0..3 {
                for &text in &cases {
                    let (got, next) = shape_once(font, plan, text, flags, buf);
                    buf = next;
                    let expected = shape_fresh(font, plan, text, flags);
                    assert_eq!(got, expected, "mismatch on {text:?} flags={flags:?}");
                }
            }
        }
    }
}
