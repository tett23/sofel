//! Root ADR 0428 invariants: keyed hashed 4-way automatic-hinting glyph slot
//! retention with evict-on-collision, key isolation across targets/ppem/
//! properties/shaping-serial (ABA prevention), scratch deformation isolation,
//! clone sharing, location boundary, tricky/VARC/CFF/unsupported/error bypass,
//! and large CJK ring-wrap parity.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::path::PathBuf;

use build::*;
use sofel_font::{
    Font,
    read::{GlyphId, Tag},
    var::{Location, Variation},
};
use sofel_geom::Fixed;
use sofel_outline::{
    AutoHintCache, AutoHintShapedCluster, AutoHintShapedGlyph, AutoHintShapingData, HintMode,
    HintProperties, HintTarget, OutlineError, Outlines, PostScriptHintProperties, Scratch,
};

fn fixture(relative_path: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"));
    let path = dir.join(relative_path);
    let Ok(data) = std::fs::read(&path) else {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "missing {}",
            path.display()
        );
        return None;
    };
    Some(data)
}

fn build_tt_font(
    outlines: Vec<Vec<u8>>,
    h_metrics: &[(u16, i16)],
    extra: Vec<(&[u8; 4], Vec<u8>)>,
) -> Vec<u8> {
    let glyphs = outlines.len() as u16;
    let (glyf, loca) = glyf_loca(&outlines, true);
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (
            b"head",
            head(HeadSpec {
                index_to_loc_format: 1,
                ..Default::default()
            }),
        ),
        (b"hhea", hhea(glyphs)),
        (b"hmtx", hmtx(h_metrics, &[])),
        (b"maxp", maxp10(glyphs)),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.extend(extra);
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[allow(clippy::too_many_arguments)]
fn assert_matches_fresh(
    actual_outlines: &Outlines<'_, '_, '_>,
    actual_cache: &mut AutoHintCache,
    fresh_outlines: &Outlines<'_, '_, '_>,
    fresh_cache: &mut AutoHintCache,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
    properties: Option<&HintProperties>,
    actual_scratch: &mut Scratch,
) {
    let mut fresh_scratch = Scratch::default();
    let (actual, expected) = match properties {
        None => (
            actual_outlines.load_auto_hinted(glyph, ppem, target, actual_cache, actual_scratch),
            fresh_outlines.load_auto_hinted(glyph, ppem, target, fresh_cache, &mut fresh_scratch),
        ),
        Some(props) => (
            actual_outlines.load_auto_hinted_with_properties(
                glyph,
                ppem,
                target,
                actual_cache,
                actual_scratch,
                props,
            ),
            fresh_outlines.load_auto_hinted_with_properties(
                glyph,
                ppem,
                target,
                fresh_cache,
                &mut fresh_scratch,
                props,
            ),
        ),
    };
    assert_eq!(
        actual, expected,
        "glyph={glyph:?} ppem={ppem} target={target:?} props={properties:?}"
    );
    assert_eq!(actual_scratch.points(), fresh_scratch.points());
    assert_eq!(actual_scratch.point_tags(), fresh_scratch.point_tags());
    assert_eq!(actual_scratch.contour_ends(), fresh_scratch.contour_ends());
    assert_eq!(actual_cache.glyph_styles(), fresh_cache.glyph_styles());
}

fn sample_variable_font() -> Vec<u8> {
    use Pt::On;
    // Glyph 1: 'A'-like rectangle.
    let g1 = simple_glyph(
        &[&[On(100, 0), On(100, 700), On(600, 700), On(600, 0)]],
        false,
        &[0x00],
    );
    // Glyph 2: triangle.
    let g2 = simple_glyph(&[&[On(50, 0), On(50, 500), On(450, 500)]], true, &[]);
    // Glyph 3: composite of 1 and 2.
    let g3 = composite_glyph(
        &[comp(1, Args::Xy(0, 0)), comp(2, Args::Xy(200, 0))],
        [50, 0, 650, 700],
        false,
    );
    // Glyph 4: large simple glyph (> 4 KiB slot budget: 500 points * 9 bytes > 4096 bytes).
    let big_pts: Vec<Pt> = (0..500)
        .map(|i| {
            let v = (i % 100) as i16 * 5;
            if i % 2 == 0 {
                Pt::On(v, i as i16)
            } else {
                Pt::Off(v + 2, i as i16)
            }
        })
        .collect();
    let g4 = simple_glyph(&[&big_pts], false, &[]);
    // Glyph 5: Cyrillic-like stem.
    let g5 = simple_glyph(
        &[&[On(80, 0), On(80, 680), On(520, 680), On(520, 0)]],
        false,
        &[],
    );

    let mut glyphs = vec![Vec::new(); 1026];
    glyphs[1] = g1;
    glyphs[2] = g2;
    glyphs[3] = g3;
    glyphs[4] = g4;
    glyphs[5] = g5;
    glyphs[1025] = simple_glyph(&[&[On(20, 10), On(20, 300), On(320, 300)]], false, &[]);

    let metrics: Vec<(u16, i16)> = (0u16..1026)
        .map(|i| (500 + (i % 7) * 20, (i % 5).cast_signed() * 10))
        .collect();

    let cmap_sub = cmap4(&[seg(0x0041, 0x0042, -0x0040), seg(0x0410, 0x0410, -0x040B)]);
    let cmap_table = cmap(&[(3, 1, cmap_sub)]);

    // fvar with wght axis [-1, 0, 1].
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [-65536i32, 0, 65536] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);

    let glyph_count: u16 = 1026;
    let header_len = 20usize;
    let offsets_len = (usize::from(glyph_count) + 1) * 4;
    let shared_tuples_offset = (header_len + offsets_len) as u32;
    let gvar_data_offset = shared_tuples_offset + 2;
    let mut g1_var = Buf::new()
        .u16(0x8001)
        .u16(8)
        .u16(11)
        .u16(0)
        .u8(0)
        .u8(7)
        .bytes(&[40, 40, 40, 40, 0, 0, 0, 0])
        .u8(0x86)
        .u8(0x80)
        .done();
    if !g1_var.len().is_multiple_of(2) {
        g1_var.push(0);
    }
    let mut gvar = Buf::new()
        .u16(1)
        .u16(0)
        .u16(1)
        .u16(1)
        .u32(shared_tuples_offset)
        .u16(glyph_count)
        .u16(1)
        .u32(gvar_data_offset);
    let mut cur_off = 0u32;
    for gid in 0..=glyph_count {
        gvar = gvar.u32(cur_off);
        if gid == 1 {
            cur_off += g1_var.len() as u32;
        }
    }
    gvar = gvar.i16(0x4000).bytes(&g1_var);

    build_tt_font(
        glyphs,
        &metrics,
        vec![
            (b"cmap", cmap_table),
            (b"fvar", fvar),
            (b"gvar", gvar.done()),
        ],
    )
}

fn script_index(tag: &[u8; 4]) -> u32 {
    (0..100u32)
        .find(|&candidate| {
            AutoHintCache::default_style_for_script(candidate).is_some_and(|style| {
                AutoHintCache::style_specs()
                    .iter()
                    .any(|spec| spec.index == style && &spec.script == tag)
            })
        })
        .unwrap()
}

fn make_shaping_data(
    outlines: &Outlines<'_, '_, '_>,
    default_style: u16,
    glyph1_style: u16,
    cluster_glyph: u32,
    advance_override: i32,
) -> AutoHintShapingData {
    let base = AutoHintCache::new(outlines);
    let mut glyph_styles = base.glyph_styles().to_vec();
    glyph_styles[1] = glyph1_style;
    let cyrl = AutoHintCache::default_style_for_script(script_index(b"Cyrl")).unwrap();
    let latn = AutoHintCache::default_style_for_script(script_index(b"Latn")).unwrap();
    let mut map_latn = base.glyph_styles().to_vec();
    map_latn[1] = glyph1_style;
    let mut map_cyrl = vec![cyrl; glyph_styles.len()];
    map_cyrl[1] = cyrl;
    let spec = AutoHintCache::style_specs()
        .into_iter()
        .find(|s| s.index == glyph1_style)
        .unwrap();
    let mut clusters = Vec::new();
    for &blue in &spec.blue_strings {
        let end = blue.iter().position(|&b| b == b' ').unwrap_or(blue.len());
        clusters.push(AutoHintShapedCluster {
            style: glyph1_style,
            text: blue[..end].to_vec(),
            glyphs: vec![AutoHintShapedGlyph {
                glyph: cluster_glyph,
                x_advance: advance_override,
                y_offset: 0,
            }],
        });
    }
    clusters.push(AutoHintShapedCluster {
        style: glyph1_style,
        text: spec.standard.to_vec(),
        glyphs: vec![AutoHintShapedGlyph {
            glyph: cluster_glyph,
            x_advance: advance_override,
            y_offset: 0,
        }],
    });
    AutoHintShapingData {
        glyph_styles,
        default_style,
        style_maps: vec![(latn, map_latn), (cyrl, map_cyrl)],
        clusters,
        reverse: Vec::new(),
    }
}

#[test]
fn adr0428_i1_i3_i5_i6_parity_key_isolation_clone_location_oblique_and_bypass() {
    let data = sample_variable_font();
    let font = Font::new(&data, 0).unwrap();
    let default_loc = Location::default_ref();
    let varied_loc = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 1.0,
        }],
    );

    let outlines = Outlines::new(font.instance(default_loc));
    let fresh_default = Outlines::new(font.instance(default_loc));
    let fresh_varied = Outlines::new(font.instance(&varied_loc));
    let mut cache = AutoHintCache::new(&outlines);
    let mut fresh_cache = AutoHintCache::new(&fresh_default);
    let mut scratch = Scratch::default();

    // 1. First load, second load (admission), third+ loads (hit) across empty/simple/composite/oversize.
    for _pass in 0..4 {
        for gid in [0, 1, 2, 3, 4, 5, 1025] {
            assert_matches_fresh(
                &outlines,
                &mut cache,
                &fresh_default,
                &mut fresh_cache,
                GlyphId(gid),
                16,
                HintTarget::Normal,
                None,
                &mut scratch,
            );
        }
    }

    // 2. Oblique / slant deformation on Scratch does not corrupt retained slot.
    assert_matches_fresh(
        &outlines,
        &mut cache,
        &fresh_default,
        &mut fresh_cache,
        GlyphId(1),
        16,
        HintTarget::Normal,
        None,
        &mut scratch,
    );
    let expected_pts = scratch.points().to_vec();
    let sheared = scratch.oblique_slot();
    assert_ne!(scratch.points(), expected_pts.as_slice());
    assert_ne!(sheared, Default::default());
    let _ = scratch.slant_slot(Fixed(0x1000), Fixed(0x0800));
    assert_matches_fresh(
        &outlines,
        &mut cache,
        &fresh_default,
        &mut fresh_cache,
        GlyphId(1),
        16,
        HintTarget::Normal,
        None,
        &mut scratch,
    );
    assert_eq!(scratch.points(), expected_pts.as_slice());

    // 3. All 5 HintTargets and multiple ppem values never mis-hit.
    for target in [
        HintTarget::Normal,
        HintTarget::Light,
        HintTarget::Mono,
        HintTarget::Lcd,
        HintTarget::VerticalLcd,
    ] {
        for ppem in [16u16, 20, 16] {
            for gid in [0, 1, 2, 3, 4, 5, 1025] {
                assert_matches_fresh(
                    &outlines,
                    &mut cache,
                    &fresh_default,
                    &mut fresh_cache,
                    GlyphId(gid),
                    ppem,
                    target,
                    None,
                    &mut scratch,
                );
            }
        }
    }

    // 4. increase_x_height and autofitter (Light vs Normal) isolation.
    let props_ixh = HintProperties {
        increase_x_height: 24,
        ..HintProperties::default()
    };
    let props_dark = HintProperties {
        autofitter: PostScriptHintProperties {
            no_stem_darkening: false,
            darkening_parameters: [400, 350, 900, 250, 1500, 200, 2200, 0],
        },
        ..HintProperties::default()
    };
    for _pass in 0..3 {
        for target in [HintTarget::Normal, HintTarget::Light] {
            for props in [&HintProperties::default(), &props_ixh, &props_dark] {
                for gid in [1, 2, 5] {
                    assert_matches_fresh(
                        &outlines,
                        &mut cache,
                        &fresh_default,
                        &mut fresh_cache,
                        GlyphId(gid),
                        16,
                        target,
                        Some(props),
                        &mut scratch,
                    );
                }
            }
        }
    }

    // 5. fallback_script, default_script, and distinct AutoHintShapingData (ABA prevention).
    let props_fallback = HintProperties {
        fallback_script: Some(script_index(b"Cyrl")),
        ..HintProperties::default()
    };
    let props_default = HintProperties {
        default_script: Some(script_index(b"Cyrl")),
        ..HintProperties::default()
    };
    let latn_style = AutoHintCache::default_style_for_script(script_index(b"Latn")).unwrap();
    let cyrl_style = AutoHintCache::default_style_for_script(script_index(b"Cyrl")).unwrap();
    let mut shaped_a = AutoHintCache::new(&outlines)
        .with_shaping_data(make_shaping_data(&outlines, latn_style, latn_style, 1, 500))
        .unwrap();
    let mut fresh_shaped_a = AutoHintCache::new(&fresh_default)
        .with_shaping_data(make_shaping_data(
            &fresh_default,
            latn_style,
            latn_style,
            1,
            500,
        ))
        .unwrap();
    for _pass in 0..3 {
        for props in [&HintProperties::default(), &props_fallback, &props_default] {
            for gid in [1, 2, 1025] {
                assert_matches_fresh(
                    &outlines,
                    &mut shaped_a,
                    &fresh_default,
                    &mut fresh_shaped_a,
                    GlyphId(gid),
                    16,
                    HintTarget::Normal,
                    Some(props),
                    &mut scratch,
                );
            }
        }
    }
    let mut scratch_a = Scratch::default();
    let res_a = fresh_default
        .load_auto_hinted(
            GlyphId(1),
            16,
            HintTarget::Normal,
            &mut fresh_shaped_a,
            &mut scratch_a,
        )
        .unwrap();
    drop(shaped_a);
    // Keep the exact same default_style (latn_style) and fallback_style so only shaping_serial differs (ABA test).
    let mut shaped_b = AutoHintCache::new(&outlines)
        .with_shaping_data(make_shaping_data(&outlines, latn_style, cyrl_style, 2, 700))
        .unwrap();
    let mut fresh_shaped_b = AutoHintCache::new(&fresh_default)
        .with_shaping_data(make_shaping_data(
            &fresh_default,
            latn_style,
            cyrl_style,
            2,
            700,
        ))
        .unwrap();
    let mut scratch_b = Scratch::default();
    let res_b = fresh_default
        .load_auto_hinted(
            GlyphId(1),
            16,
            HintTarget::Normal,
            &mut fresh_shaped_b,
            &mut scratch_b,
        )
        .unwrap();
    assert_ne!(
        (res_a, scratch_a.points()),
        (res_b, scratch_b.points()),
        "shaping_b must produce distinct hinting from shaping_a under the same default_style"
    );
    for _pass in 0..3 {
        for gid in [1, 2, 1025] {
            assert_matches_fresh(
                &outlines,
                &mut shaped_b,
                &fresh_default,
                &mut fresh_shaped_b,
                GlyphId(gid),
                16,
                HintTarget::Normal,
                None,
                &mut scratch,
            );
        }
    }

    // 6. Outlines::clone shares published cache; with_location starts empty & isolated.
    let cloned = outlines.clone();
    let mut cloned_cache = AutoHintCache::new(&cloned);
    let mut fresh_cloned_cache = AutoHintCache::new(&fresh_default);
    for gid in [1, 2, 3, 1025] {
        assert_matches_fresh(
            &cloned,
            &mut cloned_cache,
            &fresh_default,
            &mut fresh_cloned_cache,
            GlyphId(gid),
            16,
            HintTarget::Normal,
            None,
            &mut scratch,
        );
    }

    let varied = outlines.with_location(&varied_loc);
    let mut varied_cache = AutoHintCache::new(&varied);
    let mut fresh_varied_cache = AutoHintCache::new(&fresh_varied);
    let mut varied_scratch = Scratch::default();
    let _ = fresh_default
        .load_auto_hinted(
            GlyphId(1),
            16,
            HintTarget::Normal,
            &mut fresh_cache,
            &mut scratch,
        )
        .unwrap();
    let _ = varied
        .load_auto_hinted(
            GlyphId(1),
            16,
            HintTarget::Normal,
            &mut varied_cache,
            &mut varied_scratch,
        )
        .unwrap();
    let _ = fresh_varied
        .load_auto_hinted(
            GlyphId(1),
            16,
            HintTarget::Normal,
            &mut fresh_varied_cache,
            &mut varied_scratch,
        )
        .unwrap();
    assert_ne!(varied_scratch.points(), scratch.points());
    for _pass in 0..3 {
        for gid in [0, 1, 2, 3, 1025] {
            assert_matches_fresh(
                &varied,
                &mut varied_cache,
                &fresh_varied,
                &mut fresh_varied_cache,
                GlyphId(gid),
                16,
                HintTarget::Normal,
                None,
                &mut scratch,
            );
        }
    }

    // 7. Error results never hit cache and return exact errors.
    for _ in 0..3 {
        assert_eq!(
            outlines.load_auto_hinted(
                GlyphId(9999),
                16,
                HintTarget::Normal,
                &mut cache,
                &mut scratch
            ),
            Err(OutlineError::InvalidGlyphIndex)
        );
    }

    // 8. CFF font parity.
    let cs = charstring(&[
        Cs::I(500),
        Cs::I(0),
        Cs::I(100),
        Cs::Op(21),
        Cs::I(0),
        Cs::I(100),
        Cs::Op(5),
        Cs::I(100),
        Cs::I(0),
        Cs::Op(5),
        Cs::Op(14),
    ]);
    let cff = cff1(&Cff1Spec::new(vec![cs.clone(), cs]));
    let otto = otto_font(2, vec![(b"CFF ", cff)]);
    let cff_font = Font::new(&otto, 0).unwrap();
    let cff_outlines = Outlines::new(cff_font.default_instance());
    let fresh_cff = Outlines::new(cff_font.default_instance());
    let mut cff_cache = AutoHintCache::new(&cff_outlines);
    let mut fresh_cff_cache = AutoHintCache::new(&fresh_cff);
    for _pass in 0..3 {
        for target in [HintTarget::Normal, HintTarget::Light] {
            assert_matches_fresh(
                &cff_outlines,
                &mut cff_cache,
                &fresh_cff,
                &mut fresh_cff_cache,
                GlyphId(1),
                16,
                target,
                None,
                &mut scratch,
            );
        }
    }

    // 9. Tricky glyf font bypasses AutoHintSlotCache (routes through load_truetype_v40).
    use Pt::On;
    let tricky_g1 = simple_glyph(
        &[&[On(100, 0), On(100, 700), On(600, 700), On(600, 0)]],
        false,
        &[0x01, 0xb1, 0, 64, 0x48],
    );
    let tricky_name = name(0, &[(3, 1, 0x0409, 1, &utf16be("MingLiU"))], &[]);
    let tricky_data = build_tt_font(
        vec![Vec::new(), tricky_g1],
        &[(500, 0), (700, 100)],
        vec![(b"name", tricky_name)],
    );
    let tricky_font = Font::new(&tricky_data, 0).unwrap();
    let tricky_outlines = Outlines::new(tricky_font.default_instance());
    let fresh_tricky = Outlines::new(tricky_font.default_instance());
    let mut tricky_cache = AutoHintCache::new(&tricky_outlines);
    let mut fresh_tricky_cache = AutoHintCache::new(&fresh_tricky);
    for _pass in 0..4 {
        assert_matches_fresh(
            &tricky_outlines,
            &mut tricky_cache,
            &fresh_tricky,
            &mut fresh_tricky_cache,
            GlyphId(1),
            16,
            HintTarget::Normal,
            None,
            &mut scratch,
        );
    }

    // 10. VARC-covered glyph bypasses AutoHintSlotCache.
    let vg1 = simple_glyph(&[&[On(10, 0), On(10, 200), On(210, 200)]], false, &[]);
    let vg2 = simple_glyph(&[&[On(30, 0), On(30, 300), On(330, 300)]], false, &[]);
    let varc = Buf::new()
        .u32(0x0001_0000)
        .u32(24)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(30)
        .bytes(&coverage1(&[1]))
        .u32(1)
        .u8(1)
        .u8(1)
        .u8(1)
        .done();
    let varc_data = build_tt_font(
        vec![Vec::new(), vg1, vg2],
        &[(500, 0), (600, 10), (700, 30)],
        vec![(b"VARC", varc)],
    );
    let varc_font = Font::new(&varc_data, 0).unwrap();
    let varc_outlines = Outlines::new(varc_font.default_instance());
    let fresh_varc = Outlines::new(varc_font.default_instance());
    let mut varc_cache = AutoHintCache::new(&varc_outlines);
    let mut fresh_varc_cache = AutoHintCache::new(&fresh_varc);
    for _pass in 0..4 {
        for gid in [1, 2] {
            assert_matches_fresh(
                &varc_outlines,
                &mut varc_cache,
                &fresh_varc,
                &mut fresh_varc_cache,
                GlyphId(gid),
                16,
                HintTarget::Normal,
                None,
                &mut scratch,
            );
        }
    }

    // 11. Unsupported format bypasses AutoHintSlotCache.
    let unsupported_data = sfnt_with_version(
        u32::from_be_bytes(*b"OTTO"),
        &[(b"head", head(HeadSpec::default())), (b"maxp", maxp05(2))],
    );
    let unsupported_font = Font::new(&unsupported_data, 0).unwrap();
    let unsupported_outlines = Outlines::new(unsupported_font.default_instance());
    let mut unsupported_cache = AutoHintCache::new(&unsupported_outlines);
    for _pass in 0..3 {
        assert_eq!(
            unsupported_outlines.load_with_hint(
                GlyphId(0),
                16,
                HintMode::Auto,
                HintTarget::Normal,
                &mut scratch
            ),
            Err(OutlineError::UnsupportedFormat)
        );
        assert_eq!(
            unsupported_outlines.load_auto_hinted(
                GlyphId(0),
                16,
                HintTarget::Normal,
                &mut unsupported_cache,
                &mut scratch
            ),
            Err(OutlineError::UnsupportedFormat)
        );
    }

    // 12. SourceHanSans-Regular_subset.otf (> 16,384 / ring overflow) graceful parity.
    let Some(shs_data) =
        fixture("harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf")
    else {
        return;
    };
    let shs_font = Font::new(&shs_data, 0).unwrap();
    let shs_outlines = Outlines::new(shs_font.default_instance());
    let fresh_shs = Outlines::new(shs_font.default_instance());
    let mut shs_cache = AutoHintCache::new(&shs_outlines);
    let mut fresh_shs_cache = AutoHintCache::new(&fresh_shs);
    // Load all glyphs twice on Normal, then check sampled glyphs across the entire range.
    let total = shs_font.num_glyphs();
    for pass in 0..2 {
        for gid in 0..total {
            if pass == 0 {
                let _ = shs_outlines.load_auto_hinted(
                    GlyphId(gid),
                    16,
                    HintTarget::Normal,
                    &mut shs_cache,
                    &mut scratch,
                );
            } else if gid % 17 == 0 || gid < 64 || gid + 64 >= total {
                assert_matches_fresh(
                    &shs_outlines,
                    &mut shs_cache,
                    &fresh_shs,
                    &mut fresh_shs_cache,
                    GlyphId(gid),
                    16,
                    HintTarget::Normal,
                    None,
                    &mut scratch,
                );
            } else {
                let _ = shs_outlines.load_auto_hinted(
                    GlyphId(gid),
                    16,
                    HintTarget::Normal,
                    &mut shs_cache,
                    &mut scratch,
                );
            }
        }
    }
}
