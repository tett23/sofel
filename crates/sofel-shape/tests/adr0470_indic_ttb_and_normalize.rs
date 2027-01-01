//! Integration tests for ADR 0470:
//! - I1: Deferred Indic `update_consonant_positions`, `would_substitute` digest pre-prune,
//!   and `ip.pref` digest prune match `ShapePlan::with_eager_lookups()`.
//! - I2: Cold/short cacheless 1-pass `v_advances_and_origins` and hoisted `scaled_h_extents`
//!   in `origins` match `Instance` metrics and warm cached runs across length boundaries.
//! - I3: `MapBuilder` feature-table reuse and lazy `normalize` stage 3 `clear_output`
//!   match `ShapePlan::with_eager_lookups()` across empty, non-composing, and mid-run
//!   composing inputs.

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
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::build::{self, Buf};

type Out = Vec<(u32, u32, u32, i32, i32, i32, i32)>;

fn collect_out(g: &sofel_shape::GlyphBuffer) -> Out {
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

fn shape_both(
    font: &Font<'_>,
    scale: &Scale,
    lazy: &ShapePlan<'_>,
    eager: &ShapePlan<'_>,
    cps: &[u32],
    warm_prefix: Option<&[u32]>,
) -> (Out, Out) {
    let mut b_lazy = UnicodeBuffer::new();
    let mut b_eager = UnicodeBuffer::new();
    if let Some(prefix) = warm_prefix {
        b_lazy.push_codepoints(prefix, 0, None);
        b_lazy = shape(font.default_instance(), scale, lazy, b_lazy).into_unicode();
        b_eager.push_codepoints(prefix, 0, None);
        b_eager = shape(font.default_instance(), scale, eager, b_eager).into_unicode();
    }
    b_lazy.push_codepoints(cps, 0, None);
    let g_lazy = shape(font.default_instance(), scale, lazy, b_lazy);
    b_eager.push_codepoints(cps, 0, None);
    let g_eager = shape(font.default_instance(), scale, eager, b_eager);
    (collect_out(&g_lazy), collect_out(&g_eager))
}

#[test]
fn adr0470_i1_indic_deferred_consonant_pos_and_pref_digest_match_eager() {
    // Devanagari (`dev2`): rphf, blwf (old & new order), pstf, half, plus dotted circle.
    const KA: u32 = 0x0915;
    const RA: u32 = 0x0930;
    const SSA: u32 = 0x0937;
    const H: u32 = 0x094D;
    const I: u32 = 0x093F;
    const A: u32 = 0x0905;
    const AA: u32 = 0x093E;
    const ZWJ: u32 = 0x200D;
    const DC: u32 = 0x25CC;
    const REPH: u32 = 0xE000;
    const FORM_HALF: u32 = 0xE001;
    const FORM_BLWF: u32 = 0xE002;
    const FORM_PSTF: u32 = 0xE003;
    const FORM_PREF: u32 = 0xE004;

    let chars = [
        KA, RA, SSA, H, I, A, AA, ZWJ, DC, REPH, FORM_HALF, FORM_BLWF, FORM_PSTF, FORM_PREF,
    ];
    let gl = |c: u32| chars.iter().position(|&x| x == c).unwrap() as u16 + 1;
    let cmap: Vec<(u32, u16)> = chars
        .iter()
        .enumerate()
        .map(|(i, &c)| (c, i as u16 + 1))
        .collect();
    let gsub = support::layout(
        &[(b"dev2", vec![support::lang(None, &[0, 1, 2, 3, 4])])],
        &[
            (b"rphf", vec![0]),
            (b"blwf", vec![1]),
            (b"pstf", vec![2]),
            (b"half", vec![3]),
            (b"pref", vec![4]),
        ],
        &[
            support::lookup(
                4,
                0,
                vec![support::ligature_subst(gl(RA), &[(&[gl(H)], gl(REPH))])],
            ),
            support::lookup(
                4,
                0,
                vec![support::ligature_subst(
                    gl(H),
                    &[(&[gl(RA)], gl(FORM_BLWF))],
                )],
            ),
            support::lookup(
                4,
                0,
                vec![support::ligature_subst(
                    gl(H),
                    &[(&[gl(SSA)], gl(FORM_PSTF))],
                )],
            ),
            support::lookup(
                4,
                0,
                vec![support::ligature_subst(
                    gl(KA),
                    &[(&[gl(H)], gl(FORM_HALF))],
                )],
            ),
            // `pref` lookup with non-matching glyph in buffer to test digest prune,
            // and matching glyph when `SSA` precedes `RA`? Keep `[H, SSA]` vs `[H, KA]`.
            support::lookup(
                4,
                0,
                vec![support::ligature_subst(
                    gl(FORM_PREF),
                    &[(&[gl(RA)], gl(FORM_PREF))],
                )],
            ),
        ],
    );
    let bytes = support::font(
        chars.len() as u16 + 1,
        &cmap,
        &vec![500; chars.len() + 1],
        vec![(b"GSUB", gsub)],
    );
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Deva"),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props, &[]);
    let eager = lazy.clone().with_eager_lookups();

    let cases: &[&[u32]] = &[
        &[],
        &[KA],
        &[KA, H],
        &[KA, I],
        &[KA, H, ZWJ],
        &[RA, H, KA, I],
        &[RA, H, KA, H, ZWJ],
        &[KA, H, RA],
        &[KA, H, SSA],
        &[RA, H, KA, H, SSA, I],
        &[I],
        &[A, AA],
    ];
    let warm = [KA, H, SSA, I, KA, H, RA];
    for &case in cases {
        let (l_cold, e_cold) = shape_both(&font, &scale, &lazy, &eager, case, None);
        assert_eq!(l_cold, e_cold, "cold Indic mismatch for {case:?}");
        let (l_warm, e_warm) = shape_both(&font, &scale, &lazy, &eager, case, Some(&warm));
        assert_eq!(l_warm, e_warm, "warm Indic mismatch for {case:?}");
    }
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

#[test]
fn adr0470_i2_cold_short_ttb_v_advances_and_origins_and_fallback_h_extents() {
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

    for bytes in [&f_vorg, &f_vmtx_glyf, &f_fallback] {
        let font = Font::for_shaping(bytes, 0).unwrap();
        let inst = font.default_instance();
        let hb_scale = HbScale::for_font(&font, 1000, 1000);
        let scale = Scale::new(hb_scale, 16, 16);
        let plan = ShapePlan::new(inst, ttb_props.clone(), &[]);

        // Boundary lengths: 0, 1, 2 (cold/short: cacheless 1-pass or hoisted h_extents),
        // 15 (just below 16 threshold), and 16 (at threshold, initializes advance_cache).
        for len in [0usize, 1, 2, 15, 16] {
            let text: String = ['\u{4E00}', '\u{4E01}', '\u{4E02}', '\u{4E03}']
                .into_iter()
                .cycle()
                .take(len)
                .collect();
            // Cold fresh buffer (`shape_count == 0`).
            let mut cold_buf = UnicodeBuffer::new();
            cold_buf.set_flags(BufferFlags::DEFAULT);
            cold_buf.push_utf8(text.as_bytes(), 0, None);
            let g_cold = shape(inst, &scale, &plan, cold_buf);
            let cold_out = collect_out(&g_cold);

            // Warm reused buffer (`shape_count > 0`, uses VerticalCache when available).
            let mut warm_buf = g_cold.into_unicode();
            warm_buf.push_utf8(text.as_bytes(), 0, None);
            let g_warm = shape(inst, &scale, &plan, warm_buf);
            let warm_out = collect_out(&g_warm);
            assert_eq!(
                cold_out, warm_out,
                "cold vs warm TTB mismatch for len={len}"
            );

            for &(gid, _, _, x_adv, y_adv, x_off, y_off) in &cold_out {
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
}

#[test]
fn adr0470_i3_map_builder_reuse_and_normalize_lazy_stage3_match_eager() {
    // 1. Arabic GSUB with duplicate feature tags in LangSys (`init` appears twice, first wins)
    //    exercising `MapBuilder::has_gsub_feature` and `MapBuilder::has_feature` reuse.
    let cmap_arab = [
        (0x0627u32, 1u16), // Alef
        (0x0628, 2),       // Beh
        (0x064E, 3),       // Fatha (mark, non-composing)
        (0x0061, 4),       // 'a'
        (0x0301, 5),       // acute
        (0x00E1, 6),       // a-acute (composed)
        (0x0078, 7),       // 'x'
        (0x0300, 8),       // grave
        (0x0065, 9),       // 'e'
        (0x00E8, 10),      // e-grave (composed)
    ];
    let gsub_arab = support::layout(
        &[(b"arab", vec![support::lang(None, &[0, 1, 2])])],
        &[
            (b"init", vec![0]),
            (b"init", vec![1]), // duplicate tag: first entry (lookup 0) must win
            (b"ccmp", vec![1]),
        ],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(2, 2)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 1)])]),
        ],
    );
    let bytes_arab = support::font(11, &cmap_arab, &[500; 11], vec![(b"GSUB", gsub_arab)]);
    let font_arab = Font::for_shaping(&bytes_arab, 0).unwrap();
    let scale_arab = Scale::unscaled(&font_arab);
    let props_arab = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Arab"),
        language: None,
    };
    let lazy_arab = ShapePlan::new(font_arab.default_instance(), props_arab, &[]);
    let eager_arab = lazy_arab.clone().with_eager_lookups();
    let (l_a, e_a) = shape_both(
        &font_arab,
        &scale_arab,
        &lazy_arab,
        &eager_arab,
        &[0x0628, 0x064E, 0x0627],
        None,
    );
    assert_eq!(l_a, e_a);

    // 2. Normalization stage 3 (lazy `clear_output` until first actual compose):
    //    empty, 1 char, non-composing mark only, non-composing followed by composing,
    //    and multiple composing pairs.
    let props_latn = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy_latn = ShapePlan::new(font_arab.default_instance(), props_latn, &[]);
    let eager_latn = lazy_latn.clone().with_eager_lookups();
    let norm_cases: &[&[u32]] = &[
        &[],
        &[0x0061],
        &[0x0078, 0x0301],                 // x + acute (does not compose in cmap)
        &[0x0078, 0x0300, 0x0061, 0x0301], // non-composing then composing
        &[0x0061, 0x0301, 0x0065, 0x0300], // two consecutive compositions
        &[0x0061, 0x0301, 0x0078, 0x0301, 0x0065], // composing then non-composing
    ];
    let warm_latn = [0x0061, 0x0301, 0x0078, 0x0065, 0x0300];
    for &case in norm_cases {
        let (l_cold, e_cold) =
            shape_both(&font_arab, &scale_arab, &lazy_latn, &eager_latn, case, None);
        assert_eq!(l_cold, e_cold, "cold normalize mismatch for {case:?}");
        let (l_warm, e_warm) = shape_both(
            &font_arab,
            &scale_arab,
            &lazy_latn,
            &eager_latn,
            case,
            Some(&warm_latn),
        );
        assert_eq!(l_warm, e_warm, "warm normalize mismatch for {case:?}");
    }
}
