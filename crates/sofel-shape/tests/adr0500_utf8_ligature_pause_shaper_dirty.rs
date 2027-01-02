//! Parity and buffer-reuse contamination tests for root ADR 0500
//! (I3 `add_gsub_pause_pure` / mask-union skip and I4 `shaper_dirty` exemption).

#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_sign_loss
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    unsafe_to_break: bool,
    unsafe_to_concat: bool,
    x_adv: i32,
    y_adv: i32,
    x_off: i32,
    y_off: i32,
}

fn shape_case(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(BufferFlags::DEFAULT);
    buf.set_cluster_level(ClusterLevel::MonotoneGraphemes);
    for &(cp, cluster) in chars {
        buf.push(cp, cluster);
    }
    let out = shape(inst, &scale, plan, buf);
    let glyphs = out
        .glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(i, p)| ShapedGlyph {
            glyph: i.glyph,
            cluster: i.cluster,
            unsafe_to_break: i.flags.contains(GlyphFlags::UNSAFE_TO_BREAK),
            unsafe_to_concat: i.flags.contains(GlyphFlags::UNSAFE_TO_CONCAT),
            x_adv: p.x_advance,
            y_adv: p.y_advance,
            x_off: p.x_offset,
            y_off: p.y_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

#[test]
fn adr0500_i3_pure_pause_skip_mask_union_matches_eager_myanmar_and_arabic_stch() {
    // 1. Myanmar font exercising `setup_syllables`, `reorder` (both `!changed` normal
    //    syllables and `changed == true` broken dotted-circle insertion), `pref`, `blwf`, `pstf`.
    let m_gsub = support::layout(
        &[(b"mym2", vec![support::lang(None, &[0, 1, 2, 3])])],
        &[
            (b"rphf", vec![0]),
            (b"pref", vec![1]),
            (b"blwf", vec![2]),
            (b"pstf", vec![3]),
        ],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(14, &[(&[15, 11], 22)])]),
            support::lookup(4, 0, vec![support::ligature_subst(11, &[(&[12], 18)])]),
            support::lookup(4, 0, vec![support::ligature_subst(11, &[(&[10], 19)])]),
            support::lookup(4, 0, vec![support::ligature_subst(11, &[(&[13], 20)])]),
        ],
    );
    let m_bytes = support::font(
        32,
        &[
            (0x1000, 10), // Ka
            (0x1039, 11), // Virama
            (0x101B, 12), // Ra
            (0x1010, 13), // Ta
            (0x1004, 14), // Nga
            (0x103A, 15), // Asat
            (0x1031, 16), // Vowel E
            (0x102C, 17), // Vowel AA
            (0x25CC, 21), // Dotted circle
        ],
        &[500; 32],
        vec![(b"GSUB", m_gsub)],
    );
    let m_font = Font::new(&m_bytes, 0).expect("myanmar font");
    let m_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Mymr"),
        language: None,
    };
    let m_lazy = ShapePlan::new(m_font.default_instance(), m_props, &[]);
    let m_eager = m_lazy.clone().with_eager_lookups();
    let m_cases: [&[(u32, u32)]; 3] = [
        // Normal syllable (`changed == false` in `myanmar::reorder`).
        &[(0x1000, 0), (0x1039, 1), (0x101B, 2), (0x1031, 3)],
        // Reordered kinzi + normal below-base.
        &[
            (0x1004, 0),
            (0x103A, 1),
            (0x1039, 2),
            (0x1000, 3),
            (0x1039, 4),
            (0x1010, 5),
        ],
        // Broken syllable (`changed == true` via dotted-circle insertion in `reorder`).
        &[(0x1039, 0), (0x101B, 1)],
    ];
    for chars in m_cases {
        let (l, _) = shape_case(&m_font, &m_lazy, chars, None);
        let (e, _) = shape_case(&m_font, &m_eager, chars, None);
        assert_eq!(l, e, "myanmar chars={chars:?}");
    }

    // 2. Arabic font with `stch` (`record_stch` pure pause) + `init`/`medi`/`fina`/`rlig`.
    let a_gsub = support::layout(
        &[(b"arab", vec![support::lang(None, &[0, 1, 2, 3, 4])])],
        &[
            (b"stch", vec![0]),
            (b"init", vec![1]),
            (b"medi", vec![2]),
            (b"fina", vec![3]),
            (b"rlig", vec![4]),
        ],
        &[
            support::lookup(2, 0, vec![support::multiple_subst(14, &[15, 16, 17])]),
            support::lookup(1, 0, vec![support::single_subst(&[(10, 20), (11, 21)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(10, 22), (11, 23)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(10, 24), (11, 25)])]),
            support::lookup(4, 0, vec![support::ligature_subst(20, &[(&[25], 26)])]),
        ],
    );
    let a_bytes = support::font(
        32,
        &[
            (0x0628, 10), // Beh
            (0x062A, 11), // Teh
            (0x0644, 12), // Lam
            (0x0627, 13), // Alef
            (0x06DD, 14), // End of ayah (`stch` expandable mark)
        ],
        &[500; 32],
        vec![(b"GSUB", a_gsub)],
    );
    let a_font = Font::new(&a_bytes, 0).expect("arabic stch font");
    let a_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Arab"),
        language: None,
    };
    let a_lazy = ShapePlan::new(a_font.default_instance(), a_props, &[]);
    let a_eager = a_lazy.clone().with_eager_lookups();
    let a_cases: [&[(u32, u32)]; 2] = [
        &[(0x0628, 0), (0x062A, 1)],
        &[(0x06DD, 0), (0x0628, 1), (0x062A, 2)],
    ];
    for chars in a_cases {
        let (l, _) = shape_case(&a_font, &a_lazy, chars, None);
        let (e, _) = shape_case(&a_font, &a_eager, chars, None);
        assert_eq!(l, e, "arabic stch chars={chars:?}");
    }
}

#[test]
fn adr0500_i4_shaper_dirty_exemption_and_buffer_reuse_contamination_parity() {
    // Combined font covering Hebrew, Arabic (`Arab` + `stch`), Mongolian (`Mong`),
    // Devanagari (`Deva`), and Myanmar (`Mymr`), plus a second no-GPOS font for
    // Hebrew `fallback_mark_positioning`.
    let gsub = support::layout(
        &[
            (b"hebr", vec![support::lang(None, &[0])]),
            (b"arab", vec![support::lang(None, &[1, 2, 3])]),
            (b"mong", vec![support::lang(None, &[2, 3])]),
            (b"dev2", vec![support::lang(None, &[4])]),
            (b"mym2", vec![support::lang(None, &[5])]),
        ],
        &[
            (b"liga", vec![0]),
            (b"stch", vec![1]),
            (b"init", vec![2]),
            (b"medi", vec![3]),
            (b"half", vec![4]),
            (b"pref", vec![5]),
        ],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(10, &[(&[11], 24)])]),
            support::lookup(2, 0, vec![support::multiple_subst(14, &[25, 26])]),
            support::lookup(1, 0, vec![support::single_subst(&[(12, 27), (15, 28)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(12, 29), (15, 30)])]),
            support::lookup(4, 0, vec![support::ligature_subst(17, &[(&[18], 31)])]),
            support::lookup(4, 0, vec![support::ligature_subst(20, &[(&[21], 32)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            1,
            0,
            vec![support::single_pos(&[10, 12, 27, 29], 25, 525)],
        )],
    );
    let cmap_entries = &[
        (0x05D0, 10), // Hebrew Alef
        (0x05B4, 11), // Hebrew Hiriq
        (0x0628, 12), // Arabic Beh
        (0x062A, 13), // Arabic Teh
        (0x06DD, 14), // Arabic End of Ayah (`stch`)
        (0x1820, 15), // Mongolian A
        (0x1828, 16), // Mongolian Na
        (0x0915, 17), // Devanagari Ka
        (0x094D, 18), // Devanagari Virama
        (0x093F, 19), // Devanagari Vowel I
        (0x1000, 20), // Myanmar Ka
        (0x1039, 21), // Myanmar Virama
        (0x101B, 22), // Myanmar Ra
        (0x1031, 23), // Myanmar Vowel E
    ];
    let bytes_with_gpos = support::font(
        40,
        cmap_entries,
        &[500; 40],
        vec![(b"GSUB", gsub.clone()), (b"GPOS", gpos.clone())],
    );
    let bytes_no_gpos = support::font(40, cmap_entries, &[500; 40], vec![(b"GSUB", gsub)]);
    // Plain Arabic font without `stch` (so `!has_stch && !Mong && !fallback_mark_positioning`).
    let gsub_arab_plain = support::layout(
        &[(b"arab", vec![support::lang(None, &[0, 1])])],
        &[(b"init", vec![0]), (b"medi", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(12, 27), (13, 28)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(12, 29), (13, 30)])]),
        ],
    );
    let bytes_arab_plain = support::font(
        40,
        cmap_entries,
        &[500; 40],
        vec![(b"GSUB", gsub_arab_plain), (b"GPOS", gpos)],
    );
    let f_main = Font::new(&bytes_with_gpos, 0).expect("main font");
    let f_fallback = Font::new(&bytes_no_gpos, 0).expect("fallback font");
    let f_arab_plain = Font::new(&bytes_arab_plain, 0).expect("arab plain font");

    fn mk_plan<'a>(f: &'a Font<'a>, dir: Direction, tag: &[u8; 4]) -> ShapePlan<'a> {
        ShapePlan::new(
            f.default_instance(),
            ResolvedProperties {
                direction: dir,
                script: Script::from_iso15924(tag),
                language: None,
            },
            &[],
        )
    }
    let p_hebr_fb = mk_plan(&f_fallback, Direction::Rtl, b"Hebr");
    let p_hebr = mk_plan(&f_main, Direction::Rtl, b"Hebr");
    let p_arab = mk_plan(&f_main, Direction::Rtl, b"Arab");
    let p_arab_plain = mk_plan(&f_arab_plain, Direction::Rtl, b"Arab");
    let p_mong = mk_plan(&f_main, Direction::Ltr, b"Mong");
    let p_deva = mk_plan(&f_main, Direction::Ltr, b"Deva");
    let p_mymr = mk_plan(&f_main, Direction::Ltr, b"Mymr");

    let hebr_chars: &[(u32, u32)] = &[(0x05D0, 0), (0x05B4, 1), (0x05D0, 2)];
    let arab_chars: &[(u32, u32)] = &[(0x06DD, 0), (0x0628, 1), (0x062A, 2), (0x0628, 3)];
    let arab_plain_chars: &[(u32, u32)] = &[(0x0628, 0), (0x062A, 1), (0x0628, 2)];
    let mong_chars: &[(u32, u32)] = &[(0x1820, 0), (0x1828, 1), (0x1820, 2)];
    let deva_chars: &[(u32, u32)] = &[(0x0915, 0), (0x094D, 1), (0x0915, 2), (0x093F, 3)];
    let mymr_chars: &[(u32, u32)] = &[(0x1000, 0), (0x1039, 1), (0x101B, 2), (0x1031, 3)];

    let sequence: [(&str, &Font<'_>, &ShapePlan, &[(u32, u32)]); 13] = [
        ("hebr_fb_1", &f_fallback, &p_hebr_fb, hebr_chars),
        ("hebr_1", &f_main, &p_hebr, hebr_chars),
        (
            "arab_no_stch_1",
            &f_arab_plain,
            &p_arab_plain,
            arab_plain_chars,
        ),
        ("arab_stch_1", &f_main, &p_arab, arab_chars),
        ("mong", &f_main, &p_mong, mong_chars),
        (
            "arab_no_stch_after_mong",
            &f_arab_plain,
            &p_arab_plain,
            arab_plain_chars,
        ),
        ("deva_after_arab_no_stch", &f_main, &p_deva, deva_chars),
        ("mymr", &f_main, &p_mymr, mymr_chars),
        ("hebr_after_mymr", &f_main, &p_hebr, hebr_chars),
        (
            "arab_no_stch_after_hebr",
            &f_arab_plain,
            &p_arab_plain,
            arab_plain_chars,
        ),
        ("mymr_after_arab_no_stch", &f_main, &p_mymr, mymr_chars),
        ("hebr_fb_after_mymr", &f_fallback, &p_hebr_fb, hebr_chars),
        ("deva_after_hebr_fb", &f_main, &p_deva, deva_chars),
    ];

    let mut reused = Some(UnicodeBuffer::new());
    for (label, font, plan, chars) in sequence {
        let (fresh, _) = shape_case(font, plan, chars, None);
        let (got, returned) = shape_case(font, plan, chars, reused.take());
        assert_eq!(got, fresh, "buffer-reuse mismatch at step {label}");
        reused = Some(returned);
    }
}
