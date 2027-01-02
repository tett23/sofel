//! Parity tests for root ADR 0499 (I2 `tail_only`, I3 `reverse_output`, I4 `props0`/`may_skip_kept`, and I5 Indic/Myanmar shaper fast paths).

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
use support::build::Buf;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    unsafe_to_break: bool,
    unsafe_to_concat: bool,
    x_adv: i32,
    x_off: i32,
}

fn collect_shaped_with_flags(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    flags: BufferFlags,
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(flags);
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
            x_off: p.x_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

fn collect_shaped(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    collect_shaped_with_flags(font, plan, chars, BufferFlags::DEFAULT, reuse)
}

#[test]
fn adr0499_i2_tail_only_expand_then_shrink_to_original_len_parity() {
    // Lookup 0 (`calt`): 1 -> 2 expansion (10 -> [20, 21]).
    // Lookup 1 (`calt`): 2 -> 1 ligature back to original length ([20, 21] -> 22).
    // Lookup 2 (`calt`): SingleSubst in the untouched `clean_tail` (11 -> 23) + GPOS SinglePos on 22, 23.
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![0, 1, 2])],
        &[
            support::lookup(2, 0, vec![support::multiple_subst(10, &[20, 21])]),
            support::lookup(4, 0, vec![support::ligature_subst(20, &[(&[21], 22)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(11, 23)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            1,
            0,
            vec![support::single_pos(&[22, 23], 15, 700)],
        )],
    );
    let bytes = support::font(
        32,
        &[(0x0041, 10), (0x0042, 11), (0x0043, 12)],
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy_plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager_plan = lazy_plan.clone().with_eager_lookups();
    let mut lazy_buf = None;
    let mut eager_buf = None;

    let cases: [&[(u32, u32)]; 4] = [
        &[(0x0041, 0), (0x0043, 1), (0x0042, 2), (0x0043, 3)],
        &[(0x0043, 0), (0x0042, 1), (0x0041, 2), (0x0042, 3)],
        &[(0x0041, 0), (0x0041, 1), (0x0042, 2)],
        &[(0x0043, 0), (0x0043, 1)],
    ];
    for run in 0..4 {
        let chars = cases[run];
        for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
            let (l, lb) =
                collect_shaped_with_flags(&font, &lazy_plan, chars, flags, lazy_buf.take());
            let (e, eb) =
                collect_shaped_with_flags(&font, &eager_plan, chars, flags, eager_buf.take());
            assert_eq!(l, e, "run={run} flags={flags:?}");
            lazy_buf = Some(lb);
            eager_buf = Some(eb);
        }
    }
    let (res, _) = collect_shaped(&font, &lazy_plan, cases[0], lazy_buf);
    let gids: Vec<u32> = res.iter().map(|g| g.glyph).collect();
    assert_eq!(gids, vec![22, 12, 23, 12]);
}

#[test]
fn adr0499_i3_rtl_final_reverse_output_and_stch_default_ignorable_parity() {
    // Arabic RTL (`Arab`) exercising final `reverse_output` (with and without `HAS_DEFAULT_IGNORABLES`
    // and `stch` stretchable mark postprocessing) in both lazy and eager modes.
    let gdef = support::gdef(&[(10, 1), (11, 3), (12, 1)]);
    let gsub = support::layout(
        &[(b"arab", vec![support::lang(None, &[0, 1])])],
        &[(b"isol", vec![0]), (b"stch", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 12)])]),
            // `stch` lookup with a mark substitution to set SHAPER0 when applied.
            support::lookup(2, 0, vec![support::multiple_subst(11, &[11, 11])]),
        ],
    );
    let gpos = support::layout(
        &[(b"arab", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[support::lookup(
            1,
            0,
            vec![support::single_pos(&[10, 11, 12], 25, 620)],
        )],
    );
    let bytes = support::font(
        20,
        &[
            (0x0628, 10), // Beh
            (0x06DD, 11), // Arabic End of Ayah (stch candidate)
            (0x062A, 12), // Teh
            (0x200D, 13), // ZWJ (default ignorable)
        ],
        &[500; 20],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Arab"),
        language: None,
    };
    let lazy_plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager_plan = lazy_plan.clone().with_eager_lookups();

    let inputs: [&[(u32, u32)]; 3] = [
        &[(0x0628, 0), (0x062A, 1), (0x0628, 2)],
        &[(0x0628, 0), (0x200D, 1), (0x062A, 2)],
        &[(0x0628, 0), (0x06DD, 1), (0x062A, 2)],
    ];
    let mut lazy_buf = None;
    let mut eager_buf = None;
    for chars in inputs {
        let (l, lb) = collect_shaped(&font, &lazy_plan, chars, lazy_buf.take());
        let (e, eb) = collect_shaped(&font, &eager_plan, chars, eager_buf.take());
        assert_eq!(l, e, "chars={chars:?}");
        // RTL reverses clusters relative to logical input.
        assert!(l.windows(2).all(|w| w[0].cluster >= w[1].cluster));
        lazy_buf = Some(lb);
        eager_buf = Some(eb);
    }

    // Fallback (no GPOS table) RTL path exercising `fallback_with_font` and `HAS_VARIATION_SELECTOR_FALLBACK`.
    let fb_bytes = support::font(
        20,
        &[(0x0628, 10), (0x062A, 12), (0xFE00, 14)],
        &[500; 20],
        Vec::new(),
    );
    let fb_font = Font::new(&fb_bytes, 0).expect("fb font");
    let fb_lazy = ShapePlan::new(fb_font.default_instance(), props, &[]);
    let fb_eager = fb_lazy.clone().with_eager_lookups();
    for chars in [
        &[(0x0628, 0), (0x062A, 1)][..],
        &[(0x0628, 0), (0xFE00, 1), (0x062A, 2)][..],
    ] {
        let (l, _) = collect_shaped(&fb_font, &fb_lazy, chars, None);
        let (e, _) = collect_shaped(&fb_font, &fb_eager, chars, None);
        assert_eq!(l, e, "fallback rtl chars={chars:?}");
        assert!(l.windows(2).all(|w| w[0].cluster >= w[1].cluster));
    }
}

#[test]
fn adr0499_i4_props0_syl_limit_lookahead_oob_and_di_unsafe_parity() {
    // Tests:
    // 1. `match_lookahead` early `start >= buffer.len` and `match_*_general_with` with `has_di == true`
    //    (ZWJ + CGJ U+034F) checking exact glyph and `UNSAFE_TO_BREAK` / `UNSAFE_TO_CONCAT` parity.
    // 2. `props0` multi-glyph input / lookahead bounded by `syl_limit` in Devanagari (`Deva`).
    let cov10 = support::coverage(&[10]);
    let cov11 = support::coverage(&[11]);
    let cov12 = support::coverage(&[12]);

    // ChainContext fmt 3: bt=[12], in=[10, 11], la=[12] -> SingleSubst lookup 0 (10 -> 14).
    let chain_hdr = 22usize;
    let mut chain_sub = Buf::new()
        .u16(3)
        .u16(1)
        .u16(chain_hdr as u16)
        .u16(2)
        .u16((chain_hdr + cov12.len()) as u16)
        .u16((chain_hdr + cov12.len() + cov10.len()) as u16)
        .u16(1)
        .u16((chain_hdr + cov12.len() + cov10.len() + cov11.len()) as u16)
        .u16(1)
        .u16(0)
        .u16(0)
        .done();
    chain_sub.extend_from_slice(&cov12);
    chain_sub.extend_from_slice(&cov10);
    chain_sub.extend_from_slice(&cov11);
    chain_sub.extend_from_slice(&cov12);

    // ChainContext fmt 3 props0 with 2-glyph input [10, 11] and 1-glyph lookahead [12] -> lookup 0.
    let chain_props0_hdr = 20usize;
    let mut chain_props0 = Buf::new()
        .u16(3)
        .u16(0) // bt=0
        .u16(2)
        .u16(chain_props0_hdr as u16)
        .u16((chain_props0_hdr + cov10.len()) as u16)
        .u16(1)
        .u16((chain_props0_hdr + cov10.len() + cov11.len()) as u16)
        .u16(1)
        .u16(0)
        .u16(0)
        .done();
    chain_props0.extend_from_slice(&cov10);
    chain_props0.extend_from_slice(&cov11);
    chain_props0.extend_from_slice(&cov12);

    let gdef = support::gdef(&[(10, 1), (11, 1), (12, 1), (14, 1), (15, 3)]);
    let gsub = support::layout(
        &[
            (b"DFLT", vec![support::lang(None, &[0])]),
            (b"dev2", vec![support::lang(None, &[0])]),
            (b"deva", vec![support::lang(None, &[0])]),
        ],
        &[(b"ccmp", vec![1, 2])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 14)])]),
            // Ignore marks (0x0008) on chain_sub to exercise `general_with`.
            support::lookup(6, 8, vec![chain_sub]),
            // props=0 with `syl_limit` across Devanagari syllable boundaries.
            support::lookup(6, 0, vec![chain_props0]),
        ],
    );
    let bytes = support::font(
        20,
        &[
            (0x0041, 10),
            (0x0042, 11),
            (0x0043, 12),
            (0x034F, 15), // CGJ (default ignorable)
            (0x0915, 10), // Ka
            (0x094D, 11), // Virama
            (0x0916, 12), // Kha
            (0x0917, 13), // Ga (starts new syllable -> hits syl_limit!)
            (0x0905, 12), // Independent vowel A (starts new syllable -> hits la syl_limit!)
        ],
        &[500; 20],
        vec![(b"GDEF", gdef), (b"GSUB", gsub)],
    );
    let font = Font::new(&bytes, 0).expect("font");

    let latn_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy_latn = ShapePlan::new(font.default_instance(), latn_props, &[]);
    let eager_latn = lazy_latn.clone().with_eager_lookups();
    let di_inputs: [&[(u32, u32)]; 4] = [
        &[(0x0043, 0), (0x034F, 1), (0x0041, 2), (0x0042, 3)], // lookahead at len
        &[
            (0x0043, 0),
            (0x034F, 1),
            (0x0041, 2),
            (0x0042, 3),
            (0x0043, 4),
        ], // full match with DI
        &[(0x0043, 0), (0x0041, 1), (0x034F, 2), (0x0041, 3)], // mismatch in input with has_di
        &[
            (0x0041, 0),
            (0x034F, 1),
            (0x0041, 2),
            (0x0042, 3),
            (0x0043, 4),
        ], // mismatch in bt with has_di
    ];
    for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        for (idx, chars) in di_inputs.iter().enumerate() {
            let (l, _) = collect_shaped_with_flags(&font, &lazy_latn, chars, flags, None);
            let (e, _) = collect_shaped_with_flags(&font, &eager_latn, chars, flags, None);
            assert_eq!(l, e, "latn flags={flags:?} chars={chars:?}");
            if idx == 1 {
                assert!(l.iter().any(|g| g.glyph == 14));
                assert!(l.iter().any(|g| g.unsafe_to_break));
            } else if idx == 3 {
                assert!(l.iter().any(|g| g.unsafe_to_break));
            }
            if flags == BufferFlags::PRODUCE_UNSAFE_TO_CONCAT && idx == 0 {
                assert!(l.iter().any(|g| g.unsafe_to_concat));
            }
        }
    }

    let deva_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Deva"),
        language: None,
    };
    let lazy_deva = ShapePlan::new(font.default_instance(), deva_props, &[]);
    let eager_deva = lazy_deva.clone().with_eager_lookups();
    let deva_inputs: [&[(u32, u32)]; 3] = [
        &[(0x0915, 0), (0x094D, 1), (0x0916, 2)],
        &[(0x0915, 0), (0x0905, 1), (0x094D, 2)], // hits syl_limit inside props0 2-glyph input
        &[(0x0915, 0), (0x094D, 1), (0x0905, 2)], // hits syl_limit inside props0 lookahead
    ];
    for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        for (idx, chars) in deva_inputs.iter().enumerate() {
            let (l, _) = collect_shaped_with_flags(&font, &lazy_deva, chars, flags, None);
            let (e, _) = collect_shaped_with_flags(&font, &eager_deva, chars, flags, None);
            assert_eq!(l, e, "deva flags={flags:?} chars={chars:?}");
            if idx == 0 {
                assert!(l.iter().any(|g| g.glyph == 14));
                assert!(l.iter().any(|g| g.unsafe_to_break));
            }
            if flags == BufferFlags::PRODUCE_UNSAFE_TO_CONCAT && (idx == 0 || idx == 2) {
                assert!(
                    l.iter().any(|g| g.unsafe_to_concat),
                    "expected deva UNSAFE_TO_CONCAT at case {idx}"
                );
            }
        }
    }
}

#[test]
fn adr0499_i5_myanmar_pre_m_vs_reversal_and_indic_halant_zwj_parity() {
    // Myanmar: exercises `set_positions` (`needs_sort` skipped vs sorted, 0/1 PRE_M vs 2+ PRE_M + VS)
    // Indic (`Deva`): exercises `initial_reordering_consonant_syllable` with single-cons skip,
    // `has_halant_zwj`, and `Ra + H + ZWJ + cons`.
    let myanmar_gsub = support::layout(
        &[
            (b"mym2", vec![support::lang(None, &[0])]),
            (b"mymr", vec![support::lang(None, &[0])]),
        ],
        &[(b"rphf", vec![0])],
        &[support::lookup(
            4,
            0,
            vec![support::ligature_subst(10, &[(&[11, 12], 15)])],
        )],
    );
    let myanmar_bytes = support::font(
        24,
        &[
            (0x1000, 10), // Ka (consonant)
            (0x1031, 11), // Vowel E (PRE_M)
            (0x103C, 12), // Medial Ra (MR -> PRE_C)
            (0x102F, 13), // VBLW
            (0x103A, 14), // Asat
            (0x1039, 15), // Virama
            (0x1004, 16), // Nga (Ra for rphf)
            (0xFE00, 17), // VS1
        ],
        &[500; 24],
        vec![(b"GSUB", myanmar_gsub)],
    );
    let m_font = Font::new(&myanmar_bytes, 0).expect("myanmar font");
    let m_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Mymr"),
        language: None,
    };
    let m_lazy = ShapePlan::new(m_font.default_instance(), m_props, &[]);
    let m_eager = m_lazy.clone().with_eager_lookups();
    let m_cases: [&[(u32, u32)]; 4] = [
        &[(0x1000, 0)],                                        // !needs_sort, pre_m=0
        &[(0x1000, 0), (0x1031, 1)],                           // needs_sort, pre_m=1
        &[(0x1000, 0), (0x1031, 1), (0xFE00, 2), (0x1031, 3)], // pre_m >= 2 with VS reversal
        &[(0x1000, 0), (0x103C, 1), (0x102F, 2), (0x1031, 3)], // MR + VBLW + VPRE
    ];
    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::PRESERVE_DEFAULT_IGNORABLES,
    ] {
        for chars in m_cases {
            let (l, _) = collect_shaped_with_flags(&m_font, &m_lazy, chars, flags, None);
            let (e, _) = collect_shaped_with_flags(&m_font, &m_eager, chars, flags, None);
            assert_eq!(l, e, "myanmar flags={flags:?} chars={chars:?}");
        }
    }
    // Verify 2+ PRE_M with VS keeps `1031+FE00` together before `1000` (HarfBuzz #3863 order).
    let (vs_res, _) = collect_shaped_with_flags(
        &m_font,
        &m_lazy,
        m_cases[2],
        BufferFlags::PRESERVE_DEFAULT_IGNORABLES,
        None,
    );
    let vs_gids: Vec<u32> = vs_res.iter().map(|g| g.glyph).collect();
    assert_eq!(vs_gids, vec![11, 11, 17, 10]);

    // Indic Devanagari with `rphf` and `half` features triggering `has_consonant_positions()` and `has_reph`.
    let indic_gsub = support::layout(
        &[
            (b"dev2", vec![support::lang(None, &[0, 1])]),
            (b"deva", vec![support::lang(None, &[0, 1])]),
        ],
        &[(b"rphf", vec![0]), (b"half", vec![1])],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(14, &[(&[11], 16)])]),
            support::lookup(4, 0, vec![support::ligature_subst(10, &[(&[11], 17)])]),
        ],
    );
    let indic_bytes = support::font(
        24,
        &[
            (0x0915, 10), // Ka
            (0x094D, 11), // Virama
            (0x0916, 12), // Kha
            (0x093F, 13), // Vowel I (pre-base)
            (0x0930, 14), // Ra
            (0x200D, 15), // ZWJ
        ],
        &[500; 24],
        vec![(b"GSUB", indic_gsub)],
    );
    let i_font = Font::new(&indic_bytes, 0).expect("indic font");
    let i_props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Deva"),
        language: None,
    };
    let i_lazy = ShapePlan::new(i_font.default_instance(), i_props, &[]);
    let i_eager = i_lazy.clone().with_eager_lookups();
    let i_cases: [&[(u32, u32)]; 5] = [
        &[(0x0915, 0), (0x093F, 1)],              // 1-cons, !any_halant_zwj
        &[(0x0915, 0), (0x094D, 1), (0x200D, 2)], // cons == 1 && !has_reph && any_halant_zwj
        &[(0x0915, 0), (0x094D, 1), (0x200D, 2), (0x0916, 3)], // has_halant_zwj without reph
        &[
            (0x0930, 0),
            (0x094D, 1),
            (0x0915, 2),
            (0x094D, 3),
            (0x200D, 4),
        ], // reph + cons=1 + H+ZWJ
        &[(0x0930, 0), (0x094D, 1), (0x0915, 2), (0x093F, 3)], // reph + 1-cons, !H+ZWJ
    ];
    for chars in i_cases {
        let (l, _) = collect_shaped(&i_font, &i_lazy, chars, None);
        let (e, _) = collect_shaped(&i_font, &i_eager, chars, None);
        assert_eq!(l, e, "indic chars={chars:?}");
    }
}
