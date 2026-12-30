//! Integration tests for ADR 0425:
//! - I3: rule_meta / RuleClassMeta in add_rules_mask & read_rule_match across
//!   ChainedSequenceContext formats 1, 2, 3, ReverseChainSingle, and font switches.
//! - I4: loop-invariant hoisting in match_input, match_lookahead, match_backtrack
//!   and lig_props == 0 shortcut with default ignorables, lookup_props, and ligatures.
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

const CMAP: [(u32, u16); 9] = [
    (0x61, 1),   // a
    (0x62, 2),   // b
    (0x63, 3),   // c
    (0x64, 4),   // d
    (0x65, 5),   // e
    (0x66, 6),   // f
    (0x67, 7),   // g
    (0x0300, 8), // combining grave (mark)
    (0x200D, 9), // ZWJ (default ignorable)
];
const ADVANCES: [u16; 12] = [500; 12];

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

fn class_def_fmt1(start: u16, classes: &[u16]) -> Vec<u8> {
    let mut b = Buf::new().u16(1).u16(start).u16(classes.len() as u16);
    for &c in classes {
        b = b.u16(c);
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

/// ChainedSequenceContextFormat1 with one RuleSet for `cov_glyphs[0]` (others null/empty).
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

/// ChainedSequenceContextFormat2 with explicit backtrack/input/lookahead ClassDefs.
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

/// ChainedSequenceContextFormat3: backtrack, input, lookahead coverages + lookups.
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

/// ReverseChainSingleSubstFormat1.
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

fn build_chain_font(gsub_single_to: u16, gpos_delta: i16) -> Vec<u8> {
    // Lookups:
    // 0 (nested): single subst 2 -> gsub_single_to
    // 1 (calt): fmt1 chain: a b [c] d -> nested 0 on b (pos 0)
    // 2 (calt): fmt2 chain (classes): bt class 1 (a,e), in class 1 (b,c), la class 1 (d,f)
    // 3 (calt): fmt3 chain (coverages): bt [e], in [c, d], la [f] -> nested 0 on c
    // 4 (calt): reverse chain: c -> 10 when bt [a] and la [g]
    let l0 = support::lookup(
        1,
        0,
        vec![support::single_subst(&[
            (2, gsub_single_to),
            (3, gsub_single_to),
        ])],
    );
    let l1 = support::lookup(
        6,
        0,
        vec![chain_context_fmt1(
            2,
            &[
                chain_rule(&[1], &[3], &[4], &[(0, 0)]),
                chain_rule(&[5], &[], &[6], &[(0, 0)]),
            ],
        )],
    );
    let cd = class_def_fmt1(1, &[1, 2, 2, 1, 1, 1, 0]);
    let l2 = support::lookup(
        6,
        0,
        vec![chain_context_fmt2(
            &[2, 3],
            &cd,
            &cd,
            &cd,
            &[
                None,
                None,
                Some(chain_rule_set(&[
                    chain_rule(&[1], &[2], &[1], &[(0, 0)]),
                    chain_rule(&[1, 1], &[2], &[1, 1], &[(0, 0)]),
                ])),
            ],
        )],
    );
    let l3 = support::lookup(
        6,
        0,
        vec![chain_context_fmt3(
            &[&[5]],
            &[&[3], &[4]],
            &[&[6]],
            &[(0, 0)],
        )],
    );
    let l4 = support::lookup(
        8,
        0,
        vec![reverse_chain_subst(&[3], &[&[1]], &[&[7]], &[10])],
    );
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![1, 2, 3, 4])],
        &[l0, l1, l2, l3, l4],
    );

    // GPOS:
    // 0 (nested): single pos 2..=10 -> x_advance += gpos_delta
    // 1 (kern): fmt2 chain (classes) -> nested 0
    let p0 = support::lookup(
        1,
        0,
        vec![support::single_pos(
            &[2, 3, 4, 10, gsub_single_to],
            0,
            gpos_delta,
        )],
    );
    let p1 = support::lookup(
        8,
        0,
        vec![chain_context_fmt2(
            &[2, 3, gsub_single_to],
            &cd,
            &cd,
            &cd,
            &[
                None,
                Some(chain_rule_set(&[chain_rule(&[1], &[], &[1], &[(0, 0)])])),
                Some(chain_rule_set(&[chain_rule(&[1], &[], &[1], &[(0, 0)])])),
            ],
        )],
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![1])],
        &[p0, p1],
    );
    support::font(12, &CMAP, &ADVANCES, vec![(b"GSUB", gsub), (b"GPOS", gpos)])
}

#[test]
fn adr0425_i3_warm_chain_context_formats_and_font_switch_match_fresh() {
    let bytes1 = build_chain_font(11, 40);
    let bytes2 = build_chain_font(7, -25);
    let f1 = Font::new(&bytes1, 0).unwrap();
    let f2 = Font::new(&bytes2, 0).unwrap();
    let p1 = ShapePlan::new(f1.default_instance(), props(), &[]);
    let p2 = ShapePlan::new(f2.default_instance(), props(), &[]);

    let inputs = [
        "abcd ebf ecdf acg abcdef abcd",
        "ecdf",
        "acg",
        "abcdefg",
        "a",
        "eb",
    ];
    let mut buf = UnicodeBuffer::new();
    // Warm up the buffer with multiple runs on f1.
    for _ in 0..4 {
        for &text in &inputs {
            let (got, next) = shape_once(&f1, &p1, text, BufferFlags::default(), buf);
            buf = next;
            let expected = shape_fresh(&f1, &p1, text, BufferFlags::default());
            assert_eq!(got, expected, "f1 warm mismatch on {text:?}");
        }
    }
    // Switch to f2 on the same warm reused buffer.
    for &text in &inputs {
        let (got, next) = shape_once(&f2, &p2, text, BufferFlags::default(), buf);
        buf = next;
        let expected = shape_fresh(&f2, &p2, text, BufferFlags::default());
        assert_eq!(got, expected, "f2 switch mismatch on {text:?}");
    }
}

#[test]
fn adr0425_i4_match_input_lookahead_backtrack_lig_and_di_parity() {
    // GSUB:
    // 0 (liga): a + b -> 10 (IGNORE_MARKS = 0x0008, so a + mark + b ligates and mark gets lig_id/lig_comp)
    // 1 (calt): nested single subst 3 -> 11
    // 2 (calt, props=0): fmt1 chain bt=[10], inp=[8, 3], la=[4, 5] -> nested 1 at seq 1 (3->11)
    // 3 (calt, props=0x0008 IGNORE_MARKS): fmt1 chain bt=[10], inp=[3], la=[4] -> nested 1 at seq 0
    // 4 (calt, props=0): fmt1 chain bt=[1, 2], inp=[3, 4], la=[5] -> nested 1 at seq 0
    let l0 = support::lookup(4, 0x0008, vec![support::ligature_subst(1, &[(&[2], 10)])]);
    let l1 = support::lookup(1, 0, vec![support::single_subst(&[(3, 11)])]);
    let l2 = support::lookup(
        6,
        0,
        vec![chain_context_fmt1(
            8,
            &[chain_rule(&[10], &[3], &[4, 5], &[(1, 1)])],
        )],
    );
    let l3 = support::lookup(
        6,
        0x0008,
        vec![chain_context_fmt1(
            3,
            &[chain_rule(&[10], &[], &[4], &[(0, 1)])],
        )],
    );
    let l4 = support::lookup(
        6,
        0,
        vec![chain_context_fmt1(
            3,
            &[chain_rule(&[1, 2], &[4], &[5], &[(0, 1)])],
        )],
    );
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"liga", vec![0]), (b"calt", vec![2, 3, 4])],
        &[l0, l1, l2, l3, l4],
    );
    // Mark glyph 8 has GDEF class 3 (mark), glyph 10 has class 2 (ligature).
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 1), (5, 1), (8, 3), (10, 2)]);
    let bytes = support::font(12, &CMAP, &ADVANCES, vec![(b"GSUB", gsub), (b"GDEF", gdef)]);
    let font = Font::new(&bytes, 0).unwrap();
    let plan = ShapePlan::new(font.default_instance(), props(), &[]);

    let cases = [
        // Ligature + mark (lig_props != 0) followed by c d e
        "a\u{0300}bcde",
        // Ligature + mark + ZWJ (default ignorable)
        "a\u{0300}\u{200D}bc\u{200D}de",
        // Plain glyphs (lig_props == 0) matching l4
        "abcde",
        // Plain glyphs with ZWJ (has_di = true) and lookup_props == 0
        "ab\u{200D}cde",
        // Edge misses for unsafe_to_concat
        "a\u{0300}bc",
        "ab",
    ];
    for flags in [
        BufferFlags::default(),
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
    ] {
        let mut buf = UnicodeBuffer::new();
        for _ in 0..4 {
            for &text in &cases {
                let (got, next) = shape_once(&font, &plan, text, flags, buf);
                buf = next;
                let expected = shape_fresh(&font, &plan, text, flags);
                assert_eq!(got, expected, "parity mismatch on {text:?} flags={flags:?}");
            }
        }
    }
}
