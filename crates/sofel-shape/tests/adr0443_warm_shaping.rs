//! Integration tests for ADR 0443:
//! - I1: LazyParsedCache, column_len reuse, SkipLinks used_slots, and apply_present parity.
//! - I2: Buffer::clear room reuse and add_utf wipe elision across shapers and multi-push.
//! - I3: Continuous apply_known_pairs loop across all ClusterLevels and cluster orderings.
//! - I4: VerticalCache (VORG, vmtx+glyf, fallback extents) and font/scale rebind parity.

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
    BufferFlags, ClusterLevel, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape, shape_fallback, shape_with_extents,
};
use support::build::{self, Buf};

type ShapedOut = Vec<(u32, u32, i32, i32, i32, i32, GlyphFlags)>;

fn shape_out(
    font: &Font<'_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    text: &str,
    flags: BufferFlags,
    level: ClusterLevel,
    mut buf: UnicodeBuffer,
) -> (ShapedOut, UnicodeBuffer) {
    buf.set_flags(flags);
    buf.set_cluster_level(level);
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
        .i16(1)
        .i16(x_min)
        .i16(y_min)
        .i16(x_max)
        .i16(y_max)
        .u16(0)
        .u16(0)
        .u8(1)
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

fn pair_pos_fmt1(pairs: &[(u16, &[(u16, i16)])]) -> Vec<u8> {
    let firsts: Vec<u16> = pairs.iter().map(|(g, _)| *g).collect();
    let cov = support::coverage(&firsts);
    let mut sets = Vec::new();
    for &(_, seconds) in pairs {
        let mut s = Buf::new().u16(seconds.len() as u16);
        for &(sec, x_adv) in seconds {
            s = s.u16(sec).i16(x_adv);
        }
        sets.push(s.done());
    }
    let header = 10 + 2 * sets.len();
    let cov_off = header;
    let mut set_off = cov_off + cov.len();
    let mut b = Buf::new()
        .u16(1)
        .u16(cov_off as u16)
        .u16(0x0004)
        .u16(0)
        .u16(sets.len() as u16);
    for s in &sets {
        b = b.u16(set_off as u16);
        set_off += s.len();
    }
    b = b.bytes(&cov);
    for s in &sets {
        b = b.bytes(s);
    }
    b.done()
}

#[test]
fn adr0443_i1_lazy_parsed_column_and_skip_links_parity() {
    let mut cmap = vec![(0x61, 1u16), (0x62, 2u16), (0x63, 3u16), (0x64, 4u16)];
    let mut classes = vec![(1, 1), (2, 1), (3, 1), (4, 1), (15, 1), (16, 1), (17, 1)];
    for i in 0..10u16 {
        cmap.push((0x0300 + u32::from(i), 5 + i));
        classes.push((5 + i, 3));
    }
    let mark_sets_storage: Vec<[u16; 1]> = (0..10u16).map(|i| [5 + i]).collect();
    let mark_sets: Vec<&[u16]> = mark_sets_storage.iter().map(|a| &a[..]).collect();
    let gdef = gdef_with_mark_sets(&classes, &mark_sets);

    let mut lookups = Vec::new();
    let mut feature_lookups = Vec::new();
    // 10 ChainContext lookups with distinct mark_set (0..10) -> SkipLinks slot eviction (> 8).
    for i in 0..10u16 {
        lookups.push(support::LookupSpec {
            ty: 6,
            flag: 0,
            mark_set: Some(i),
            subtables: vec![chain_fmt3(&[&[1]], &[&[2]], &[], &[(0, 10 + i)])],
        });
        feature_lookups.push(i);
    }
    for i in 0..10u16 {
        lookups.push(support::lookup(
            1,
            0,
            vec![support::single_subst(&[(2, 18 + i)])],
        ));
    }
    // Lookup 20: multi-subtable MultipleSubst expanding 'a'(1) -> [15, 16] and 'c'(3) -> [17, 15].
    lookups.push(support::lookup(
        2,
        0,
        vec![
            support::multiple_subst(1, &[15, 16]),
            support::multiple_subst(3, &[17, 15]),
        ],
    ));
    feature_lookups.push(20);

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", feature_lookups)],
        &lookups,
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[support::lookup(
            2,
            0,
            vec![pair_pos_fmt1(&[(15, &[(16, -40)]), (16, &[(17, 25)])])],
        )],
    );
    let bytes = support::font(
        30,
        &cmap,
        &[500; 30],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let mut long = String::new();
    for rep in 0..14 {
        let m = char::from_u32(0x0300 + (rep % 10)).unwrap();
        long.push('a');
        long.push(m);
        long.push('b');
        long.push('c');
        long.push('d');
    }
    let short = "a\u{0301}bc";
    let medium = "acba\u{0305}bcda\u{0308}b";

    // Alternate long -> short -> medium -> long -> empty to exercise column_len without truncation.
    let mut buf = UnicodeBuffer::new();
    for text in [long.as_str(), short, medium, long.as_str(), "", short] {
        let (expected, _) = shape_out(
            &font,
            &scale,
            &eager,
            text,
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
            UnicodeBuffer::new(),
        );
        let (got, next) = shape_out(
            &font,
            &scale,
            &lazy,
            text,
            BufferFlags::DEFAULT,
            ClusterLevel::MonotoneGraphemes,
            buf,
        );
        buf = next;
        assert_eq!(got, expected, "parity mismatch on len {}", text.len());
    }
}

#[test]
fn adr0443_i2_reused_buffer_cross_shaper_and_multi_push_parity() {
    // Indic (Devanagari), Arabic, and Default (Latin) shaping sharing one reused buffer.
    let deva_cmap = [
        (0x0915, 1u16), // क
        (0x094D, 2),    // ्
        (0x0937, 3),    // ष
        (0x093F, 4),    // ि
        (0x0930, 5),    // र
    ];
    let deva_bytes = support::font(
        6,
        &deva_cmap,
        &[600; 6],
        vec![(
            b"GSUB",
            support::layout(
                &[(b"dev2", vec![support::lang(None, &[0])])],
                &[(b"akhn", vec![0])],
                &[support::lookup(
                    1,
                    0,
                    vec![support::single_subst(&[(1, 1)])],
                )],
            ),
        )],
    );
    let arab_cmap = [
        (0x0628, 1u16), // ب
        (0x0650, 2),    // ِ
        (0x062A, 3),    // ت
    ];
    let arab_bytes = support::font(4, &arab_cmap, &[550; 4], vec![]);
    let latn_cmap = [(0x61, 1u16), (0x62, 2), (0x63, 3), (0xE9, 4)];
    let latn_bytes = support::font(5, &latn_cmap, &[500; 5], vec![]);

    let deva_font = Font::for_shaping(&deva_bytes, 0).unwrap();
    let arab_font = Font::for_shaping(&arab_bytes, 0).unwrap();
    let latn_font = Font::for_shaping(&latn_bytes, 0).unwrap();

    let deva_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Deva"),
        language: None,
    };
    let arab_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Arab"),
        language: None,
    };
    let latn_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };

    let deva_plan = ShapePlan::new(deva_font.default_instance(), deva_props, &[]);
    let arab_plan = ShapePlan::new(arab_font.default_instance(), arab_props, &[]);
    let latn_plan = ShapePlan::new(latn_font.default_instance(), latn_props.clone(), &[]);

    let deva_long = "\u{0915}\u{094D}\u{0937}\u{093F}\u{0930}".repeat(6);
    let cases: &[(&Font<'_>, &ShapePlan<'_>, &[&str])] = &[
        (&deva_font, &deva_plan, &[deva_long.as_str()]),
        (&latn_font, &latn_plan, &["abcabc", "ab", "c\u{00E9}"]),
        (&arab_font, &arab_plan, &["\u{0628}\u{0650}\u{062A}"]),
        (&latn_font, &latn_plan, &["", "abc", "a", "b"]),
        (
            &deva_font,
            &deva_plan,
            &["\u{0915}\u{093F}", "\u{0915}\u{094D}\u{0937}"],
        ),
    ];

    let mut buf = UnicodeBuffer::new();
    for &(font, plan, chunks) in cases {
        let scale = Scale::unscaled(font);
        let mut fresh = UnicodeBuffer::new();
        for &c in chunks {
            buf.push_utf8(c.as_bytes(), 0, None);
            fresh.push_utf8(c.as_bytes(), 0, None);
        }
        let got_g = shape(font.default_instance(), &scale, plan, buf);
        let exp_g = shape(font.default_instance(), &scale, plan, fresh);
        assert_eq!(got_g.glyph_infos(), exp_g.glyph_infos());
        assert_eq!(got_g.glyph_positions(), exp_g.glyph_positions());
        buf = got_g.into_unicode();
    }

    // Fallback path on reused dirty buffer.
    buf.push_utf8("abc".as_bytes(), 0, None);
    let mut fresh = UnicodeBuffer::new();
    fresh.push_utf8("abc".as_bytes(), 0, None);
    let got_fb = shape_fallback(
        latn_font.default_instance(),
        &Scale::unscaled(&latn_font),
        &latn_props,
        buf,
    );
    let exp_fb = shape_fallback(
        latn_font.default_instance(),
        &Scale::unscaled(&latn_font),
        &latn_props,
        fresh,
    );
    assert_eq!(got_fb.glyph_infos(), exp_fb.glyph_infos());
    assert_eq!(got_fb.glyph_positions(), exp_fb.glyph_positions());
}

#[test]
fn adr0443_i3_apply_known_pairs_cluster_levels_and_budget_parity() {
    let cmap = [(0x61, 1u16), (0x62, 2), (0x63, 3), (0x64, 4)];
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[support::lookup(
            2,
            0,
            vec![pair_pos_fmt1(&[
                (1, &[(2, -30), (3, 0)]),
                (2, &[(3, -20)]),
                (3, &[(4, 15)]),
            ])],
        )],
    );
    let bytes = support::font(5, &cmap, &[500; 5], vec![(b"GPOS", gpos)]);
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let flags = BufferFlags::PRODUCE_UNSAFE_TO_CONCAT;
    for level in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        // Warm up PairCache and buffer.
        let mut buf = UnicodeBuffer::new();
        for _ in 0..3 {
            let (_, next) = shape_out(&font, &scale, &lazy, "abcdacbd", flags, level, buf);
            buf = next;
        }

        // Standard UTF-8 increasing clusters + equal clusters via codepoint push.
        let (expected, _) = shape_out(
            &font,
            &scale,
            &eager,
            "abcdacbdabcd",
            flags,
            level,
            UnicodeBuffer::new(),
        );
        let (got, next) = shape_out(&font, &scale, &lazy, "abcdacbdabcd", flags, level, buf);
        assert_eq!(got, expected, "level {level:?} utf8 parity");

        // Equal and reversed cluster patterns pushed explicitly.
        buf = next;
        for clusters in [
            &[0u32, 0, 1, 1][..],
            &[5u32, 3, 2, 1][..],
            &[1u32, 4, 2, 3][..],
        ] {
            let cps = [0x61u32, 0x62, 0x63, 0x64];
            let mut b_lazy = buf;
            let mut b_eager = UnicodeBuffer::new();
            for (&cp, &cl) in cps.iter().zip(clusters) {
                b_lazy.push(cp, cl);
                b_eager.push(cp, cl);
            }
            b_lazy.set_flags(flags);
            b_lazy.set_cluster_level(level);
            b_eager.set_flags(flags);
            b_eager.set_cluster_level(level);
            let g_lazy = shape(font.default_instance(), &scale, &lazy, b_lazy);
            let g_eager = shape(font.default_instance(), &scale, &eager, b_eager);
            assert_eq!(
                g_lazy.glyph_infos(),
                g_eager.glyph_infos(),
                "infos {level:?} {clusters:?}"
            );
            assert_eq!(
                g_lazy.glyph_positions(),
                g_eager.glyph_positions(),
                "pos {level:?} {clusters:?}"
            );
            buf = g_lazy.into_unicode();
        }
    }
}

#[test]
fn adr0443_i4_vertical_cache_vorg_vmtx_and_rebind_parity() {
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

    let f_vorg = support::font(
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
    let f_fallback = support::font(5, &cmap, &hadv, vec![(b"glyf", glyf), (b"loca", loca)]);

    let ttb_props = ResolvedProperties {
        direction: Direction::Ttb,
        script: Script::from_iso15924(b"Hani"),
        language: None,
    };

    let font_vorg = Font::for_shaping(&f_vorg, 0).unwrap();
    let font_vmtx = Font::for_shaping(&f_vmtx_glyf, 0).unwrap();
    let font_fb = Font::for_shaping(&f_fallback, 0).unwrap();

    let mut reused = UnicodeBuffer::new();
    let text = "\u{4E00}\u{4E01}\u{4E02}\u{4E03}\u{4E00}\u{4E01}";
    for (font, x_s, y_s) in [
        (&font_vorg, 1000, 1000),
        (&font_vorg, 640, 640),
        (&font_vmtx, 1000, 1000),
        (&font_vmtx, 1280, 960),
        (&font_fb, 1000, 1000),
        (&font_vorg, 1000, 1000),
    ] {
        let inst = font.default_instance();
        let hb_scale = HbScale::for_font(font, x_s, y_s);
        let scale = Scale::new(hb_scale, 16, 16);
        let plan = ShapePlan::new(inst, ttb_props.clone(), &[]);

        // Run twice on the reused buffer to verify warm cache hit + rebind parity.
        for _ in 0..2 {
            let (got, next) = shape_out(
                font,
                &scale,
                &plan,
                text,
                BufferFlags::DEFAULT,
                ClusterLevel::MonotoneGraphemes,
                reused,
            );
            reused = next;
            for &(gid, _, x_adv, y_adv, x_off, y_off, _) in &got {
                assert_eq!(x_adv, 0);
                let mut scratch = GlyphScratch::default();
                let exp_adv =
                    inst.scaled_v_advance_with_scratch(&hb_scale, GlyphId(gid), &mut scratch);
                let ext = |g: GlyphId| {
                    inst.glyf_extents(g)
                        .map(|e| hb_scale.scale_glyph_extents(e))
                };
                let (ox, oy) =
                    inst.scaled_v_origin_with_scratch(&hb_scale, GlyphId(gid), ext, &mut scratch);
                assert_eq!(y_adv, exp_adv);
                assert_eq!(x_off, -ox);
                assert_eq!(y_off, -oy);
            }
        }
    }

    // Verify custom extents closure on fallback font is never bypassed by VerticalCache.
    let scale_fb = Scale::unscaled(&font_fb);
    let plan_fb = ShapePlan::new(font_fb.default_instance(), ttb_props, &[]);
    let mut custom_buf = UnicodeBuffer::new();
    for custom_y_bearing in [300i32, 900i32] {
        custom_buf.push_utf8("\u{4E00}\u{4E01}".as_bytes(), 0, None);
        let g1 = shape_with_extents(
            font_fb.default_instance(),
            &scale_fb,
            &plan_fb,
            custom_buf,
            &|_| {
                Some(sofel_font::GlyphExtents {
                    x_bearing: 10,
                    y_bearing: custom_y_bearing,
                    width: 500,
                    height: -400,
                })
            },
        );
        custom_buf = g1.into_unicode();
        custom_buf.push_utf8("\u{4E00}\u{4E01}".as_bytes(), 0, None);
        let g2 = shape_with_extents(
            font_fb.default_instance(),
            &scale_fb,
            &plan_fb,
            custom_buf,
            &|_| {
                Some(sofel_font::GlyphExtents {
                    x_bearing: 10,
                    y_bearing: custom_y_bearing + 100,
                    width: 500,
                    height: -400,
                })
            },
        );
        let y1 = g2.glyph_positions()[0].y_offset;
        assert_ne!(y1, 0);
        custom_buf = g2.into_unicode();
        custom_buf.push_utf8("\u{4E00}\u{4E01}".as_bytes(), 0, None);
        let g3 = shape_with_extents(
            font_fb.default_instance(),
            &scale_fb,
            &plan_fb,
            custom_buf,
            &|_| {
                Some(sofel_font::GlyphExtents {
                    x_bearing: 10,
                    y_bearing: custom_y_bearing + 250,
                    width: 500,
                    height: -400,
                })
            },
        );
        assert_eq!(g3.glyph_positions()[0].y_offset, y1 - 150);
        custom_buf = g3.into_unicode();
    }
}
