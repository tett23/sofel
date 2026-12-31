//! Integration tests for ADR 0435:
//! - I1: Non-variable vertical advance and origin parity without GlyphScratch.
//! - I2: SkipLinks generation tags, eviction across > 8 props, and has_di backtrack parity.
//! - I3: LazyParsedCache multi-subtable, c.recurse, apply_sequence, copy_from, and font-switch parity.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::read::GlyphId;
use sofel_font::{Font, GlyphScratch, HbScale};
use sofel_shape::{
    BufferFlags, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape, shape_fallback,
};
use support::build::{self, Buf};

fn shape_out(
    font: &Font<'_>,
    scale: &Scale,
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

fn simple_glyph(x_min: i16, y_min: i16, x_max: i16, y_max: i16) -> Vec<u8> {
    Buf::new()
        .i16(1) // numberOfContours
        .i16(x_min)
        .i16(y_min)
        .i16(x_max)
        .i16(y_max)
        .u16(0) // endPtsOfContours[0]
        .u16(0) // instructionLength
        .u8(1) // on-curve
        .u8(0)
        .u8(0)
        .done()
}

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

#[test]
fn adr0435_i1_nonvariable_vertical_advance_and_origin_parity() {
    let cmap = [(0x4E00, 1u16), (0x4E01, 2), (0x4E02, 3), (0x4E03, 4)];
    let hadv = [1000u16, 900, 820, 760, 1000];
    let vadv = [
        (1000u16, 0i16),
        (1100, 120),
        (960, 80),
        (1050, -40),
        (1000, 0),
    ];
    let glyphs = vec![
        vec![],
        simple_glyph(50, -100, 850, 780),
        simple_glyph(40, -120, 780, 740),
        simple_glyph(20, -80, 740, 700),
        simple_glyph(0, 0, 900, 800),
    ];
    let (glyf, loca) = build::glyf_loca(&glyphs, false);

    // 1) vmtx + glyf (no VORG).
    let f_vmtx_glyf = support::font(
        5,
        &cmap,
        &hadv,
        vec![
            (b"vhea", build::hhea(5)),
            (b"vmtx", build::hmtx(&vadv, &[])),
            (b"glyf", glyf.clone()),
            (b"loca", loca.clone()),
        ],
    );
    // 2) vmtx + VORG (no glyf).
    let f_vmtx_vorg = support::font(
        5,
        &cmap,
        &hadv,
        vec![
            (b"vhea", build::hhea(5)),
            (b"vmtx", build::hmtx(&vadv, &[])),
            (
                b"VORG",
                build::vorg(1, 880, &[(1, 860), (2, 810), (3, 790)]),
            ),
        ],
    );
    // 3) vmtx only (no glyf, no VORG).
    let f_vmtx_only = support::font(
        5,
        &cmap,
        &hadv,
        vec![
            (b"vhea", build::hhea(5)),
            (b"vmtx", build::hmtx(&vadv, &[])),
        ],
    );
    // 4) No vhea/vmtx/VORG (horizontal extents fallback).
    let f_fallback = support::font(5, &cmap, &hadv, vec![(b"glyf", glyf), (b"loca", loca)]);

    let ttb_props = ResolvedProperties {
        direction: Direction::Ttb,
        script: Script::from_iso15924(b"Hani"),
        language: None,
    };

    for (idx, bytes) in [f_vmtx_glyf, f_vmtx_vorg, f_vmtx_only, f_fallback]
        .iter()
        .enumerate()
    {
        let font = Font::for_shaping(bytes, 0).unwrap();
        let inst = font.default_instance();
        for &(x_scale, y_scale) in &[(1000i32, 1000i32), (640, 640), (1280, 960)] {
            let hb_scale = HbScale::for_font(&font, x_scale, y_scale);
            let scale = Scale::new(hb_scale, 16, 16);
            for g in 0u32..5 {
                let mut scratch = GlyphScratch::default();
                let expected_adv =
                    inst.scaled_v_advance_with_scratch(&hb_scale, GlyphId(g), &mut scratch);
                let got_adv = inst.scaled_v_advance(&hb_scale, GlyphId(g));
                assert_eq!(got_adv, expected_adv, "font {idx} glyph {g} v_advance");

                let ext = |gid: GlyphId| {
                    inst.glyf_extents(gid)
                        .map(|e| hb_scale.scale_glyph_extents(e))
                };
                let expected_orig =
                    inst.scaled_v_origin_with_scratch(&hb_scale, GlyphId(g), ext, &mut scratch);
                let got_orig = inst.scaled_v_origin(&hb_scale, GlyphId(g), ext);
                assert_eq!(got_orig, expected_orig, "font {idx} glyph {g} v_origin");
            }

            let plan = ShapePlan::new(inst, ttb_props.clone(), &[]);
            let long = "\u{4E00}\u{4E01}\u{4E02}\u{4E03}".repeat(10);
            let mut buf = UnicodeBuffer::new();
            for text in ["\u{4E00}\u{4E01}", long.as_str(), "\u{4E02}\u{4E03}"] {
                let (shaped, next_buf) =
                    shape_out(&font, &scale, &plan, text, BufferFlags::DEFAULT, buf);
                buf = next_buf;
                for &(gid, _, x_adv, y_adv, x_off, y_off, _) in &shaped {
                    assert_eq!(x_adv, 0);
                    let mut scratch = GlyphScratch::default();
                    let exp_adv =
                        inst.scaled_v_advance_with_scratch(&hb_scale, GlyphId(gid), &mut scratch);
                    let ext = |g: GlyphId| {
                        inst.glyf_extents(g)
                            .map(|e| hb_scale.scale_glyph_extents(e))
                    };
                    let (ox, oy) = inst.scaled_v_origin_with_scratch(
                        &hb_scale,
                        GlyphId(gid),
                        ext,
                        &mut scratch,
                    );
                    assert_eq!(y_adv, exp_adv, "font {idx} shaped y_advance gid {gid}");
                    assert_eq!(x_off, -ox, "font {idx} shaped x_offset gid {gid}");
                    assert_eq!(y_off, -oy, "font {idx} shaped y_offset gid {gid}");
                }
            }

            // Also verify vertical fallback shaping matches scratch origin/advance.
            let mut fb_buf = UnicodeBuffer::new();
            fb_buf.push_utf8("\u{4E00}\u{4E01}".as_bytes(), 0, None);
            let fb = shape_fallback(inst, &scale, &ttb_props, fb_buf);
            for (info, pos) in fb.glyph_infos().iter().zip(fb.glyph_positions()) {
                let mut scratch = GlyphScratch::default();
                let exp_adv = inst.scaled_v_advance_with_scratch(
                    &hb_scale,
                    GlyphId(info.glyph),
                    &mut scratch,
                );
                let ext = |g: GlyphId| {
                    inst.glyf_extents(g)
                        .map(|e| hb_scale.scale_glyph_extents(e))
                };
                let (ox, oy) = inst.scaled_v_origin_with_scratch(
                    &hb_scale,
                    GlyphId(info.glyph),
                    ext,
                    &mut scratch,
                );
                assert_eq!(pos.y_advance, exp_adv);
                assert_eq!(pos.x_offset, -ox);
                assert_eq!(pos.y_offset, -oy);
            }
        }
    }
}

#[test]
fn adr0435_i2_has_di_backtrack_and_eviction_parity() {
    // 10 distinct mark filtering sets (> 8 SkipLinks slots) + has_di (U+200D ZWJ).
    // Base glyphs: a(1), b(2); Mark glyphs: 3..=12; Replacements: 13..=22; ZWJ: 23.
    let mut cmap = vec![(0x61, 1u16), (0x62, 2u16), (0x200D, 23u16)];
    let mut classes = vec![(1, 1), (2, 1)];
    for i in 0..10u16 {
        cmap.push((0x0300 + u32::from(i), 3 + i));
        classes.push((3 + i, 3));
    }
    let mark_sets_storage: Vec<[u16; 1]> = (0..10u16).map(|i| [3 + i]).collect();
    let mark_sets: Vec<&[u16]> = mark_sets_storage.iter().map(|a| &a[..]).collect();
    let gdef = gdef_with_mark_sets(&classes, &mark_sets);

    // 10 ChainContext lookups with distinct mark_set (0..10) so > 8 SkipLinks slots are cycled,
    // backtracking over base(1) -> input(2) -> target single subst.
    let mut lookups = Vec::new();
    let mut feature_lookups = Vec::new();
    for i in 0..10u16 {
        let target_lid = 10 + i;
        lookups.push(support::LookupSpec {
            ty: 6,
            flag: 0,
            mark_set: Some(i),
            subtables: vec![chain_fmt3(&[&[1]], &[&[2]], &[], &[(0, target_lid)])],
        });
        feature_lookups.push(i);
    }
    for i in 0..10u16 {
        lookups.push(support::lookup(
            1,
            0,
            vec![support::single_subst(&[(2, 13 + i)])],
        ));
    }
    // Lookup 20: ChainContext ignoring all marks (flag = 0x0008), matching backtrack [13..=22] -> input [1] -> Single 1 -> 24.
    lookups.push(support::lookup(
        6,
        0x0008,
        vec![chain_fmt3(
            &[&[13, 14, 15, 16, 17, 18, 19, 20, 21, 22]],
            &[&[1]],
            &[],
            &[(0, 21)],
        )],
    ));
    feature_lookups.push(20);
    lookups.push(support::lookup(
        1,
        0,
        vec![support::single_subst(&[(1, 24)])],
    ));

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", feature_lookups)],
        &lookups,
    );
    let font_bytes = support::font(
        25,
        &cmap,
        &[500; 25],
        vec![(b"GDEF", gdef), (b"GSUB", gsub)],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };

    let lazy_plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager_plan = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let mut text = String::new();
    for rep in 0..12 {
        let m = char::from_u32(0x0300 + (rep % 10)).unwrap();
        let m2 = char::from_u32(0x0300 + ((rep + 3) % 10)).unwrap();
        text.push('a');
        text.push('\u{200D}');
        text.push(m);
        text.push(m2);
        text.push('b');
        text.push(m);
        text.push('a');
    }

    let flags = BufferFlags::PRODUCE_UNSAFE_TO_CONCAT;
    let (expected, _) = shape_out(
        &font,
        &scale,
        &eager_plan,
        &text,
        flags,
        UnicodeBuffer::new(),
    );
    let mut buf = UnicodeBuffer::new();
    for pass in 0..4 {
        let (got, next_buf) = shape_out(&font, &scale, &lazy_plan, &text, flags, buf);
        buf = next_buf;
        assert_eq!(got, expected, "pass {pass} mismatch");
    }
}

#[test]
fn adr0435_i3_lazy_multi_subtable_recurse_sequence_and_font_switch_parity() {
    let cmap: Vec<(u32, u16)> = (0..18u32).map(|i| (0x61 + i, (i + 1) as u16)).collect();

    // Font A:
    // Lookup 0 (MultipleSubst, 3 subtables): a(1)->[6,7], b(2)->[8], c(3)->[9,10,11]
    // Lookup 1 (ChainContext fmt3): backtrack [d(4)], input [e(5)], recurse Lookup 2
    // Lookup 2 (SingleSubst, 2 subtables): 12->13 (unused), 5->14 (used via recurse!)
    // Lookup 3 (MultipleSubst, 2 subtables): 14->[15,16], 4->[17]
    let gsub_a = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![0, 1, 3])],
        &[
            support::lookup(
                2,
                0,
                vec![
                    support::multiple_subst(1, &[6, 7]),
                    support::multiple_subst(2, &[8]),
                    support::multiple_subst(3, &[9, 10, 11]),
                ],
            ),
            support::lookup(6, 0, vec![chain_fmt3(&[&[4]], &[&[5]], &[], &[(0, 2)])]),
            support::lookup(
                1,
                0,
                vec![
                    support::single_subst(&[(12, 13)]),
                    support::single_subst(&[(5, 14)]),
                ],
            ),
            support::lookup(
                2,
                0,
                vec![
                    support::multiple_subst(14, &[15, 16]),
                    support::multiple_subst(4, &[17]),
                ],
            ),
        ],
    );

    // Font B: same cmap, different targets to verify LazyParsedCache never leaks across fonts.
    let gsub_b = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![0, 1, 3])],
        &[
            support::lookup(
                2,
                0,
                vec![
                    support::multiple_subst(1, &[7, 6]),
                    support::multiple_subst(2, &[9]),
                    support::multiple_subst(3, &[11, 10]),
                ],
            ),
            support::lookup(6, 0, vec![chain_fmt3(&[&[4]], &[&[5]], &[], &[(0, 2)])]),
            support::lookup(
                1,
                0,
                vec![
                    support::single_subst(&[(12, 14)]),
                    support::single_subst(&[(5, 15)]),
                ],
            ),
            support::lookup(
                2,
                0,
                vec![
                    support::multiple_subst(15, &[16, 17]),
                    support::multiple_subst(4, &[18]),
                ],
            ),
        ],
    );

    let bytes_a = support::font(20, &cmap, &[500; 20], vec![(b"GSUB", gsub_a)]);
    let bytes_b = support::font(20, &cmap, &[500; 20], vec![(b"GSUB", gsub_b)]);
    let font_a = Font::for_shaping(&bytes_a, 0).unwrap();
    let font_b = Font::for_shaping(&bytes_b, 0).unwrap();
    let scale_a = Scale::unscaled(&font_a);
    let scale_b = Scale::unscaled(&font_b);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };

    let lazy_a = ShapePlan::new(font_a.default_instance(), props.clone(), &[]);
    let eager_a =
        ShapePlan::new(font_a.default_instance(), props.clone(), &[]).with_eager_lookups();
    let lazy_b = ShapePlan::new(font_b.default_instance(), props.clone(), &[]);
    let eager_b = ShapePlan::new(font_b.default_instance(), props, &[]).with_eager_lookups();

    // Long text (> WARM_RUN) with multi-subtable hits, expansions, 1-glyph replacements, and skips ('f', 'g').
    let long_text = "afbfcfdeffg".repeat(20);
    let short_text = "abcfde";

    let flags = BufferFlags::PRODUCE_UNSAFE_TO_CONCAT;
    let (exp_a_long, _) = shape_out(
        &font_a,
        &scale_a,
        &eager_a,
        &long_text,
        flags,
        UnicodeBuffer::new(),
    );
    let (exp_b_long, _) = shape_out(
        &font_b,
        &scale_b,
        &eager_b,
        &long_text,
        flags,
        UnicodeBuffer::new(),
    );
    let (exp_a_short, _) = shape_out(
        &font_a,
        &scale_a,
        &eager_a,
        short_text,
        flags,
        UnicodeBuffer::new(),
    );
    let (exp_b_short, _) = shape_out(
        &font_b,
        &scale_b,
        &eager_b,
        short_text,
        flags,
        UnicodeBuffer::new(),
    );

    // Warm up on Font A, then switch to Font B on the SAME reused buffer, then back to Font A.
    let mut buf = UnicodeBuffer::new();
    let (got, next_buf) = shape_out(&font_a, &scale_a, &lazy_a, &long_text, flags, buf);
    assert_eq!(got, exp_a_long, "font A warm long");
    buf = next_buf;

    let (got, next_buf) = shape_out(&font_a, &scale_a, &lazy_a, short_text, flags, buf);
    assert_eq!(got, exp_a_short, "font A warm short");
    buf = next_buf;

    let (got, next_buf) = shape_out(&font_b, &scale_b, &lazy_b, &long_text, flags, buf);
    assert_eq!(got, exp_b_long, "font B after switch long");
    buf = next_buf;

    let (got, next_buf) = shape_out(&font_b, &scale_b, &lazy_b, short_text, flags, buf);
    assert_eq!(got, exp_b_short, "font B after switch short");
    buf = next_buf;

    let (got, _) = shape_out(&font_a, &scale_a, &lazy_a, &long_text, flags, buf);
    assert_eq!(got, exp_a_long, "font A after switching back");
}
