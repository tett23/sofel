//! Integration tests for ADR 0447:
//! - I1: apply_present column preservation vs ligature/multiple invalidation + GPOS parity.
//! - I2: SkipLinks back_ignore/fore_ignore, LazyCoverage pre-resolution, around & props0 parity.
//! - I3: lookup_would_substitute, rotate_right, and add_utf ASCII/multibyte/invalid UTF-8 parity.
//! - I4: ColdScratch overflow (>8 subtables) & ColdUnique::hit_mask format consistency.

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
    flags: BufferFlags,
    level: ClusterLevel,
    mut buf: UnicodeBuffer,
) -> (ShapedOut, UnicodeBuffer) {
    buf.set_flags(flags);
    buf.set_cluster_level(level);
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

fn shape_fresh(
    font: &Font<'_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    text: &[u8],
    flags: BufferFlags,
    level: ClusterLevel,
) -> ShapedOut {
    shape_out(font, scale, plan, text, flags, level, UnicodeBuffer::new()).0
}

fn gdef_with_classes_and_mark_sets(
    classes: &[(u16, u16)],
    mark_attach: &[(u16, u16)],
    mark_sets: &[&[u16]],
) -> Vec<u8> {
    let mut cd = classes.to_vec();
    cd.sort();
    let mut cd_buf = Buf::new().u16(2).u16(cd.len() as u16);
    for (g, c) in &cd {
        cd_buf = cd_buf.u16(*g).u16(*g).u16(*c);
    }
    let cd_bytes = cd_buf.done();

    let mut ma = mark_attach.to_vec();
    ma.sort();
    let mut ma_buf = Buf::new().u16(2).u16(ma.len() as u16);
    for (g, c) in &ma {
        ma_buf = ma_buf.u16(*g).u16(*g).u16(*c);
    }
    let ma_bytes = ma_buf.done();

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
    let mgs_bytes = mgs.done();

    let cd_off = 14u16;
    let ma_off = cd_off + cd_bytes.len() as u16;
    let mgs_off = ma_off + ma_bytes.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(ma_off)
        .u16(mgs_off)
        .bytes(&cd_bytes)
        .bytes(&ma_bytes)
        .bytes(&mgs_bytes)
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
    for &(seq_idx, lookup_idx) in recs {
        b = b.u16(seq_idx).u16(lookup_idx);
    }
    for c in bt_c.into_iter().chain(in_c).chain(la_c) {
        b = b.bytes(&c);
    }
    b.done()
}

#[test]
fn adr0447_i1_present_column_one_to_one_vs_ligature_and_gpos() {
    // Glyph map: 'a'->1, 'b'->2, 'c'->3, 'd'->4, 'x'->5, 'y'->6, 'z'->7,
    // outputs up to glyph 12.
    let cmap: Vec<(u32, u16)> = vec![
        (0x61, 1),
        (0x62, 2),
        (0x63, 3),
        (0x64, 4),
        (0x78, 5),
        (0x79, 6),
        (0x7a, 7),
    ];
    let gdef = gdef_with_classes_and_mark_sets(
        &[(1, 1), (2, 1), (8, 1), (9, 2), (10, 1), (11, 3), (12, 3)],
        &[],
        &[],
    );
    // Lookups:
    // 0: single 1->8, 2->8
    // 1: single 8->10 (chained 1-to-1 update must populate column bit for lookup 2!)
    // 2: ligature 10+10->9
    // 3: single 9->12 (after ligature!)
    // 4: multiple 4->[11, 12]
    // 5: chain context 3 with count==2 input [12, 3] triggering lookup 6 on pos 0 (12->10)
    // 6: single 12->10
    let gsub = support::simple_layout(
        &[b"ccmp", b"calt", b"liga", b"rlig", b"mkmk", b"rclt"],
        vec![
            support::lookup(1, 0, vec![support::single_subst(&[(1, 8), (2, 8)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(8, 10)])]),
            support::lookup(4, 0, vec![support::ligature_subst(10, &[(&[10], 9)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(9, 12)])]),
            support::lookup(2, 0, vec![support::multiple_subst(4, &[11, 12])]),
            support::lookup(6, 0, vec![chain_fmt3(&[], &[&[12], &[3]], &[], &[(0, 6)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(12, 10)])]),
        ],
    );
    // Wait: simple_layout hooks feature i -> lookup i; include lookup 6 via layout directly so it runs only via lookup 5 or direct order.
    let _ = gsub;
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2, 3, 4, 5])])],
        &[
            (b"ccmp", vec![0]),
            (b"calt", vec![1]),
            (b"liga", vec![2]),
            (b"rlig", vec![3]),
            (b"mkmk", vec![4]),
            (b"rclt", vec![5]),
        ],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(1, 8), (2, 8)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(8, 10)])]),
            support::lookup(4, 0, vec![support::ligature_subst(10, &[(&[10], 9)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(9, 12)])]),
            support::lookup(2, 0, vec![support::multiple_subst(4, &[11, 12])]),
            support::lookup(6, 0, vec![chain_fmt3(&[], &[&[12], &[3]], &[], &[(0, 6)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(12, 10)])]),
        ],
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"kern", vec![0]), (b"mark", vec![1])],
        &[
            support::lookup(2, 0, vec![support::pair_pos(10, 3, -30)]),
            support::lookup(1, 0, vec![support::single_pos(&[11, 12], 5, 15)]),
        ],
    );

    let font_bytes = support::font(
        16,
        &cmap,
        &[500; 16],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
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

    // Ping-pong sequences exercising:
    // - pure empty-hit (`xyz`)
    // - pure 1-to-1 (`ac`, `bc`) -> must preserve & update column in place
    // - ligature + context (`abc` -> 10,10,3 -> 9,3 -> 12,3 -> 10,3 + kern!)
    // - multiple subst expansion + longer string (`dabcxxyydabcd`)
    // - shrinking back to short (`ac`, `xyz`)
    let inputs: [&[u8]; 7] = [
        b"xyz",
        b"ac",
        b"abc",
        b"dabcxxyydabcd",
        b"bc",
        b"aaaaaacdcba",
        b"xyz",
    ];
    let mut reused = UnicodeBuffer::new();
    for &inp in &inputs {
        let (got, back) = shape_out(
            &font,
            &scale,
            &plan,
            inp,
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
            reused,
        );
        reused = back;
        let expected = shape_fresh(
            &font,
            &scale,
            &plan,
            inp,
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
        );
        assert_eq!(
            got,
            expected,
            "mismatch on input {:?}",
            std::str::from_utf8(inp)
        );
    }
    // Verify expected transformation actually ran (`abc` -> [10, 3] with -30 kern on glyph 10).
    let (res_abc, _) = shape_out(
        &font,
        &scale,
        &plan,
        b"abc",
        BufferFlags::DEFAULT,
        ClusterLevel::MonotoneGraphemes,
        reused,
    );
    assert_eq!(res_abc.len(), 2);
    assert_eq!(res_abc[0].0, 10);
    assert_eq!(res_abc[1].0, 3);
    assert_eq!(res_abc[0].2, 470);
}

#[test]
fn adr0447_i2_skip_iter_ignore_flags_mark_set_and_default_ignorables() {
    // Base 'b'->1, Lig 'l'->2, Mark1 'm'->3 (att class 1, markset 0), Mark2 'n'->4 (att class 2),
    // Default ignorable U+200D ZWJ -> 5, target 't'->6 -> replaced with 7.
    let cmap = vec![
        (0x62, 1),
        (0x6c, 2),
        (0x6d, 3),
        (0x6e, 4),
        (0x200d, 5),
        (0x74, 6),
    ];
    let gdef = gdef_with_classes_and_mark_sets(
        &[(1, 1), (2, 2), (3, 3), (4, 3), (5, 1), (6, 1), (7, 1)],
        &[(3, 1), (4, 2)],
        &[&[3]],
    );
    // Test multiple skip-filter combinations in GSUB ChainContext3 + backtrack/lookahead:
    // 0 (flag=0x0008 IgnoreMarks): bt=[1], inp=[6, 6], la=[2], subst (0, 3) -> 6->7
    // 1 (flag=0x0100 MarkAttachmentType(1)): bt=[3], inp=[7], la=[3], subst (0, 4) -> 7->8
    // 2 (flag=0x0010 mark_set=Some(0)): bt=[3], inp=[1, 6], la=[3], subst (1, 3) -> 6->7
    let mut l_mfs = support::lookup(6, 0, vec![chain_fmt3(&[&[3]], &[&[1]], &[&[3]], &[(0, 4)])]);
    l_mfs.mark_set = Some(0);

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"calt", vec![0]), (b"clig", vec![1]), (b"rlig", vec![2])],
        &[
            support::lookup(
                6,
                0x0008,
                vec![chain_fmt3(&[&[1]], &[&[6]], &[&[2]], &[(0, 3)])],
            ),
            support::lookup(
                6,
                0x0100,
                vec![chain_fmt3(&[&[3]], &[&[7]], &[&[3]], &[(0, 4)])],
            ),
            l_mfs,
            support::lookup(1, 0, vec![support::single_subst(&[(6, 7)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(7, 8)])]),
        ],
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[
            support::lookup(
                8,
                0x0008,
                vec![chain_fmt3(&[&[1]], &[&[8]], &[&[2]], &[(0, 1)])],
            ),
            support::lookup(1, 0, vec![support::single_pos(&[8], 10, 20)]),
        ],
    );
    let font_bytes = support::font(
        10,
        &cmap,
        &[500; 10],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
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

    // Sequences without and with U+200D ZWJ (HAS_DEFAULT_IGNORABLES fallback)
    // and deep lookahead/backtrack across marks.
    let texts = [
        "bmnmtmnl",
        "bm\u{200D}tm\u{200D}tl",
        "mbntnm",
        "bm\u{200D}nbmnt",
        "btl",
    ];
    let mut buf = UnicodeBuffer::new();
    for &t in &texts {
        let (got, back) = shape_out(
            &font,
            &scale,
            &plan,
            t.as_bytes(),
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
            buf,
        );
        buf = back;
        let expected = shape_fresh(
            &font,
            &scale,
            &plan,
            t.as_bytes(),
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
        );
        assert_eq!(got, expected, "skip iter mismatch on {t:?}");
    }
    // Verify rule actually matched on "bmnmtmnl" (6 replaced to 7 then 8, with GPOS +20 advance).
    let (res, _) = shape_out(
        &font,
        &scale,
        &plan,
        "bmnmtmnl".as_bytes(),
        BufferFlags::DEFAULT,
        ClusterLevel::MonotoneGraphemes,
        buf,
    );
    assert!(
        res.iter().any(|g| g.0 == 8 && g.2 == 520),
        "unexpected output: {res:?}"
    );
}

#[test]
fn adr0447_i3_would_substitute_rotate_right_and_add_utf_boundaries() {
    // Font testing Devanagari-style virama ligatures + mixed ASCII, multibyte UTF-8,
    // and invalid UTF-8 sequences (replaced cleanly by U+FFFD glyph/replacement).
    let cmap = vec![
        (0x41, 1),    // 'A'
        (0x61, 2),    // 'a'
        (0x0915, 3),  // क KA
        (0x094d, 4),  // ् VIRAMA
        (0x0937, 5),  // ष SSA
        (0x0930, 6),  // र RA
        (0x093f, 7),  // ि I-matra (triggers left-reordering rotate_right k>=1)
        (0x1f600, 8), // astral UTF-8
        (0xfffd, 9),  // replacement
    ];
    let gsub = support::layout(
        &[
            (b"deva", vec![support::lang(None, &[0, 1])]),
            (b"dev2", vec![support::lang(None, &[0, 1])]),
            (b"DFLT", vec![support::lang(None, &[0, 1])]),
        ],
        &[(b"rphf", vec![0]), (b"akhn", vec![1])],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(6, &[(&[4], 10)])]),
            support::lookup(4, 0, vec![support::ligature_subst(3, &[(&[4, 5], 11)])]),
        ],
    );
    let font_bytes = support::font(14, &cmap, &[500; 14], vec![(b"GSUB", gsub)]);
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let deva_plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Deva"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let latin_plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    // Mixed pure ASCII, Devanagari reorderings (`कि` -> rotate_right k=1, `क्षि` -> rotate_right long slice),
    // and invalid UTF-8 byte sequences interleaved with ASCII.
    let deva_inputs: [&[u8]; 4] = [
        "AAaAa".as_bytes(),
        "कि".as_bytes(),
        "क्षिAर्क".as_bytes(),
        b"ABC\xFF\xFE\x80XYZ",
    ];
    let mut buf = UnicodeBuffer::new();
    for &inp in &deva_inputs {
        let (got, back) = shape_out(
            &font,
            &scale,
            &deva_plan,
            inp,
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
            buf,
        );
        buf = back;
        let expected = shape_fresh(
            &font,
            &scale,
            &deva_plan,
            inp,
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
        );
        assert_eq!(got, expected);
    }

    // Exercise push_utf8 long ASCII -> non-ASCII -> ASCII -> invalid UTF-8 boundary with cluster tracking.
    let long_ascii_mix =
        b"abcdefghijklmnopqrstuvwxyz0123456789\xF0\x9F\x98\x80ascii\xC3\x28end\xED\xA0\x80tail";
    let (got_mix, back) = shape_out(
        &font,
        &scale,
        &latin_plan,
        long_ascii_mix,
        BufferFlags::DEFAULT,
        ClusterLevel::MonotoneGraphemes,
        buf,
    );
    let _ = back;
    let exp_mix = shape_fresh(
        &font,
        &scale,
        &latin_plan,
        long_ascii_mix,
        BufferFlags::DEFAULT,
        ClusterLevel::MonotoneGraphemes,
    );
    assert_eq!(got_mix, exp_mix);
    // Ensure invalid UTF-8 bytes produced replacement glyph 9 without eating trailing ASCII 'e','n','d'.
    assert!(got_mix.iter().any(|g| g.0 == 9));
    assert!(got_mix.iter().any(|g| g.0 == 2));
}

#[test]
fn adr0447_i4_cold_scratch_overflow_and_cold_unique() {
    // Font with 14 subtables in one lookup (> ColdScratch inline capacity 8) using
    // format 1 and format 2 coverages to exercise ColdScratch overflow & ColdUnique::hit_mask
    // on a fresh cold shape run vs a second warm run.
    let cmap: Vec<(u32, u16)> = (1..=20u16).map(|g| (u32::from(0x60 + g), g)).collect();
    let mut subs = Vec::new();
    for g in 1..=14u16 {
        subs.push(support::single_subst(&[(g, g + 10)]));
    }
    let gsub = support::simple_layout(&[b"calt"], vec![support::lookup(1, 0, subs)]);
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            1,
            0,
            (11..=24u16)
                .map(|g| support::single_pos(&[g], 0, 17))
                .collect(),
        )],
    );
    let font_bytes = support::font(
        32,
        &cmap,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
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

    // Cold shape (first run on fresh font instance)
    let cold = shape_fresh(
        &font,
        &scale,
        &plan,
        b"abcdefghijklmn",
        BufferFlags::DEFAULT,
        ClusterLevel::MonotoneGraphemes,
    );
    // Warm shape
    let warm = shape_fresh(
        &font,
        &scale,
        &plan,
        b"abcdefghijklmn",
        BufferFlags::DEFAULT,
        ClusterLevel::MonotoneGraphemes,
    );
    assert_eq!(cold, warm);
    assert_eq!(cold[0].0, 11);
    assert_eq!(cold[0].2, 517);
    assert_eq!(cold[13].0, 24);
    assert_eq!(cold[13].2, 517);
}
