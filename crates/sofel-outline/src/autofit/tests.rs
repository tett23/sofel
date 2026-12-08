//! Root ADR 0167: the scaled style metrics and the coordinate work area
//! that an `AutoHintCache` keeps across glyph loads. Root ADR 0171: the
//! work area of the unscaled loads of the style metrics. Root ADR 0172:
//! the cache kept for the loads with other script properties.

#![allow(clippy::unwrap_used)]

extern crate std;

use super::*;
use std::path::PathBuf;

fn roboto() -> Option<Vec<u8>> {
    testdata_font("harfbuzz/perf/fonts/Roboto-Regular.ttf")
}

fn testdata_font(relative: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"));
    let path = dir.join(relative);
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

fn keys(cache: &AutoHintCache) -> Vec<ScaleKey> {
    cache.scaled.iter().map(|slot| slot.key).collect()
}

#[test]
fn adr0167_i2_scaled_metrics_are_kept_under_their_key_only() {
    let Some(data) = roboto() else {
        return;
    };
    let font = sofel_font::Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut cache = AutoHintCache::new(&outlines);
    let mut scratch = Scratch::default();
    let properties = HintProperties::default();
    let glyph = GlyphId(36);
    let mut load = |cache: &mut AutoHintCache, ppem: u16, target: HintTarget, ixh: u32| {
        let properties = HintProperties {
            increase_x_height: ixh,
            ..properties
        };
        outlines
            .load_auto_hinted_with_properties(glyph, ppem, target, cache, &mut scratch, &properties)
            .unwrap();
    };

    load(&mut cache, 16, HintTarget::Normal, 0);
    let first = keys(&cache);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].ppem, 16);
    assert_eq!(first[0].render_mode, RenderMode::Normal);
    assert!(cache.coords.0.capacity() > 0 && cache.coords.1.capacity() > 0);

    // The same key reuses its slot.
    load(&mut cache, 16, HintTarget::Normal, 0);
    assert_eq!(keys(&cache), first);

    // Another ppem, target or setting is another key.
    load(&mut cache, 17, HintTarget::Normal, 0);
    load(&mut cache, 16, HintTarget::Light, 0);
    load(&mut cache, 16, HintTarget::Normal, 20);
    let all = keys(&cache);
    assert_eq!(all.len(), 4.min(SCALED_SLOTS));
    assert!(all.iter().any(|key| key.increase_x_height == 20));

    // More keys than slots keep the number of slots and the latest key.
    for ppem in 20..20 + u16::try_from(SCALED_SLOTS).unwrap() + 3 {
        load(&mut cache, ppem, HintTarget::Normal, 0);
    }
    let all = keys(&cache);
    assert_eq!(all.len(), SCALED_SLOTS);
    let last = 20 + u16::try_from(SCALED_SLOTS).unwrap() + 2;
    assert!(all.iter().any(|key| key.ppem == last));
}

/// The Latin font and the CJK font of root ADR 0171's tests.
const ADR0171_FONTS: [&str; 2] = [
    "harfbuzz/perf/fonts/Roboto-Regular.ttf",
    "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf",
];

/// The glyph with the most points among the first glyphs of `face`.
fn glyph_with_most_points(face: &Face<'_, '_, '_, '_>) -> u32 {
    let mut work = UnscaledWork::default();
    (0..face.num_glyphs.min(512))
        .max_by_key(|&glyph| {
            face.load_unscaled(glyph, &mut work)
                .map_or(0, |outline| outline.x.len())
        })
        .unwrap_or(0)
}

#[test]
fn adr0171_i1_metrics_match_fresh_work_area() {
    for path in ADR0171_FONTS {
        let Some(data) = testdata_font(path) else {
            return;
        };
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let face = Face::new(&outlines).with_unicode_cmap();
        let big = glyph_with_most_points(&face);
        let (mut latin, mut cjk) = (0, 0);
        let mut shared = UnscaledWork::default();
        let mut stale = UnscaledWork::default();
        for style in 0..STYLES.len() {
            let fresh = init_style_metrics(&face, style, &mut UnscaledWork::default());
            match &fresh {
                Some(StyleMetrics::Latin(_)) => latin += 1,
                Some(StyleMetrics::Cjk(m)) if !m.axis[VERT].blues.is_empty() => cjk += 1,
                _ => {}
            }
            // One work area for every style in turn.
            assert!(
                init_style_metrics(&face, style, &mut shared) == fresh,
                "{path}: style {style} with the shared work area"
            );
            // A work area that holds the points of a larger glyph.
            assert!(face.load_unscaled(big, &mut stale).is_some());
            assert!(
                init_style_metrics(&face, style, &mut stale) == fresh,
                "{path}: style {style} after glyph {big}"
            );
        }
        assert!(latin > 0, "{path}: no Latin style with blue zones");
        if path == ADR0171_FONTS[1] {
            assert!(cjk > 0, "{path}: no CJK style with blue zones");
        }
    }
}

#[test]
fn adr0171_i2_metrics_independent_of_build_order() {
    for path in ADR0171_FONTS {
        let Some(data) = testdata_font(path) else {
            return;
        };
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let face = Face::new(&outlines);
        let probe = AutoHintCache::new(&outlines);
        // One glyph of each style that the cmap assigns.
        let mut glyphs: Vec<(usize, usize)> = Vec::new();
        for (glyph, &style) in probe.glyph_styles.iter().enumerate() {
            let style = usize::from(style & STYLE_MASK);
            if !glyphs.iter().any(|&(s, _)| s == style) {
                glyphs.push((style, glyph));
            }
        }
        let is_latin = |s: usize| matches!(STYLES[s].writing_system, WritingSystem::Latin);
        let latin: Vec<_> = glyphs.iter().filter(|&&(s, _)| is_latin(s)).collect();
        let other: Vec<_> = glyphs.iter().filter(|&&(s, _)| !is_latin(s)).collect();
        assert!(!latin.is_empty(), "{path}: no Latin glyph");
        if path == ADR0171_FONTS[1] {
            assert!(!other.is_empty(), "{path}: no CJK glyph");
        }
        // Latin and the other writing systems alternately, in both orders.
        let mut forward = Vec::new();
        for i in 0..latin.len().max(other.len()) {
            forward.extend(latin.get(i).copied());
            forward.extend(other.get(i).copied());
        }
        let backward: Vec<_> = forward.iter().rev().copied().collect();
        for order in [forward, backward] {
            let mut cache = AutoHintCache::new(&outlines);
            let built: Vec<_> = order
                .iter()
                .map(|&&(_, glyph)| {
                    let (style, metrics) = style_metrics(&mut cache, &face, glyph);
                    (glyph, style, metrics.clone())
                })
                .collect();
            for (glyph, style, metrics) in built {
                let mut alone = AutoHintCache::new(&outlines);
                let (alone_style, alone_metrics) = style_metrics(&mut alone, &face, glyph);
                assert_eq!(style, alone_style, "{path}: glyph {glyph}");
                assert!(
                    metrics == *alone_metrics,
                    "{path}: glyph {glyph} style {style}"
                );
            }
        }
    }
}

// Root ADR 0172: the cache that an `AutoHintCache` keeps for the loads
// whose script properties differ from its own.

/// The result of a load: the outline information or the error, then the
/// points, tags and contour ends of the scratch.
type Loaded = (
    Result<(OutlineInfo, i32), OutlineError>,
    Vec<Point>,
    Vec<u8>,
    Vec<usize>,
);

/// A failed load keeps the error only: what the scratch holds after it
/// is not part of the result.
fn loaded(result: Result<(OutlineInfo, i32), OutlineError>, scratch: &Scratch) -> Loaded {
    if result.is_err() {
        return (result, Vec::new(), Vec::new(), Vec::new());
    }
    (
        result,
        scratch.points.clone(),
        scratch.tags.clone(),
        scratch.ends.clone(),
    )
}

/// Whether `step` reads `fresh` itself: the script properties give the
/// styles that `fresh` was made with.
fn reads_cache_itself(fresh: &AutoHintCache, step: Step) -> bool {
    let Some(properties) = step else {
        return true;
    };
    let fallback_style = properties.fallback_script.map_or(
        Some(STYLE_FALLBACK),
        AutoHintCache::default_style_for_script,
    );
    let default_style = properties.default_script.map_or(57, |script| {
        AutoHintCache::default_style_for_script(script).unwrap_or(u16::MAX)
    });
    fallback_style == Some(fresh.fallback_style())
        && (!fresh.has_shaping() || default_style == fresh.default_style())
}

/// FreeType's `AF_Script` value of the script tagged `tag`.
fn script(tag: &[u8; 4]) -> u32 {
    u32::try_from(SCRIPTS.iter().position(|s| s.tag == tag).unwrap()).unwrap()
}

fn fallback(tag: &[u8; 4]) -> HintProperties {
    HintProperties {
        fallback_script: Some(script(tag)),
        ..HintProperties::default()
    }
}

fn default_script(tag: &[u8; 4]) -> HintProperties {
    HintProperties {
        default_script: Some(script(tag)),
        ..HintProperties::default()
    }
}

/// Shaping data made from the cmap coverage: the default style maps the
/// cmap coverage, the Cyrillic style maps it with the Latin glyphs moved
/// to the Cyrillic style. No other default style has a map.
fn shaping_data(outlines: &Outlines<'_, '_, '_>) -> AutoHintShapingData {
    let raw = compute_style_coverage(&Face::new(outlines).with_unicode_cmap(), STYLE_UNASSIGNED);
    let latin = AutoHintCache::default_style_for_script(script(b"Latn")).unwrap();
    let cyrillic = AutoHintCache::default_style_for_script(script(b"Cyrl")).unwrap();
    assert_eq!(latin, 57);
    let moved = raw
        .iter()
        .map(|&word| {
            if word & STYLE_MASK == latin {
                (word & !STYLE_MASK) | cyrillic
            } else {
                word
            }
        })
        .collect();
    let glyph_styles = raw
        .iter()
        .map(|&word| {
            if word & STYLE_MASK == STYLE_UNASSIGNED {
                (word & !STYLE_MASK) | STYLE_FALLBACK
            } else {
                word
            }
        })
        .collect();
    AutoHintShapingData {
        glyph_styles,
        default_style: latin,
        style_maps: alloc::vec![(latin, raw), (cyrillic, moved)],
        clusters: Vec::new(),
        reverse: Vec::new(),
    }
}

/// Glyphs of every style word of the cmap coverage, including glyphs that
/// the cmap does not cover, at most three of each.
fn sample_glyphs(outlines: &Outlines<'_, '_, '_>) -> Vec<GlyphId> {
    let raw = compute_style_coverage(&Face::new(outlines).with_unicode_cmap(), STYLE_UNASSIGNED);
    let mut seen: Vec<(u16, usize)> = Vec::new();
    let mut glyphs = Vec::new();
    for (glyph, &word) in raw.iter().enumerate().skip(1) {
        let style = word & STYLE_MASK;
        match seen.iter_mut().find(|(s, _)| *s == style) {
            Some((_, count)) if *count >= 3 => continue,
            Some((_, count)) => *count += 1,
            None => seen.push((style, 1)),
        }
        glyphs.push(GlyphId(u32::try_from(glyph).unwrap()));
    }
    assert!(
        seen.iter().any(|&(s, _)| s == STYLE_UNASSIGNED),
        "no glyph outside the cmap"
    );
    glyphs
}

/// The load of a step: `None` is `load_auto_hinted`, `Some` is
/// `load_auto_hinted_with_properties`.
type Step = Option<HintProperties>;

/// The load before root ADR 0172, with a copy of the new cache `fresh`
/// for this load alone.
fn reference_load(
    outlines: &Outlines<'_, '_, '_>,
    fresh: &AutoHintCache,
    step: Step,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
) -> Loaded {
    let mut scratch = Scratch::default();
    let properties = step.unwrap_or_default();
    let result = (|| {
        properties
            .validate()
            .map_err(|_| OutlineError::InvalidHintProperties)?;
        let fallback_style = match properties.fallback_script {
            Some(script) => AutoHintCache::default_style_for_script(script)
                .ok_or(OutlineError::InvalidHintProperties)?,
            None => 86,
        };
        let default_style = properties.default_script.map_or(57, |script| {
            AutoHintCache::default_style_for_script(script).unwrap_or(u16::MAX)
        });
        let mut configured = if fresh.has_shaping()
            && (fallback_style != fresh.fallback_style() || default_style != fresh.default_style())
        {
            fresh
                .with_script_styles(fallback_style, default_style)
                .ok_or(OutlineError::InvalidHintProperties)?
        } else if fallback_style != fresh.fallback_style() {
            AutoHintCache::new_with_properties(outlines, &properties)
                .map_err(|_| OutlineError::InvalidHintProperties)?
        } else {
            fresh.clone()
        };
        load(
            outlines,
            glyph,
            ppem,
            target,
            &mut configured,
            &mut scratch,
            &properties,
        )
    })();
    if result.is_err() {
        scratch.clear();
    }
    loaded(result, &scratch)
}

/// The ppem and the target of the `index`th step of a sequence.
fn size_of(index: usize) -> (u16, HintTarget) {
    if index.is_multiple_of(2) {
        (13, HintTarget::Normal)
    } else {
        (20, HintTarget::Light)
    }
}

/// Loads `glyphs` with each step of `steps` in turn through one cache,
/// checks each load against the reference with a new cache (I1), then
/// checks the styles of the cache against a cache that loaded without
/// properties the same glyphs of the steps that read the cache itself
/// (ADR 0174 I1).
fn check_steps(
    outlines: &Outlines<'_, '_, '_>,
    fresh: &AutoHintCache,
    glyphs: &[GlyphId],
    steps: &[Step],
    label: &str,
) {
    let mut cache = fresh.clone();
    let mut plain = fresh.clone();
    let mut scratch = Scratch::default();
    let mut memo: Vec<((Step, GlyphId, usize), Loaded)> = Vec::new();
    for (index, &step) in steps.iter().enumerate() {
        let (ppem, target) = size_of(index);
        for &glyph in glyphs {
            let result = match step {
                None => outlines.load_auto_hinted(glyph, ppem, target, &mut cache, &mut scratch),
                Some(properties) => outlines.load_auto_hinted_with_properties(
                    glyph,
                    ppem,
                    target,
                    &mut cache,
                    &mut scratch,
                    &properties,
                ),
            };
            let actual = loaded(result, &scratch);
            let key = (step, glyph, index % 2);
            let expected = match memo.iter().find(|(k, _)| *k == key) {
                Some((_, expected)) => expected.clone(),
                None => {
                    let expected = reference_load(outlines, fresh, step, glyph, ppem, target);
                    memo.push((key, expected.clone()));
                    expected
                }
            };
            assert!(
                actual == expected,
                "{label}: step {index} {step:?} glyph {}",
                glyph.0
            );
            if reads_cache_itself(fresh, step) {
                let _ = outlines.load_auto_hinted(glyph, ppem, target, &mut plain, &mut scratch);
            }
        }
    }
    assert_eq!(cache.glyph_styles, plain.glyph_styles, "{label}: styles");
}

#[test]
fn adr0172_i1_adr0174_i1_property_loads_match_fresh_caches() {
    let p0 = Some(HintProperties::default());
    let p1 = Some(fallback(b"Cyrl"));
    let p2 = Some(fallback(b"Grek"));
    let cyrillic = Some(default_script(b"Cyrl"));
    let ten = [p1; 10];
    let sequences: [&[Step]; 7] = [
        &[p0],
        &[p1],
        &ten,
        &[p0, p1, p0],
        &[p1, None, p1],
        &[p1, p2, p1],
        &[cyrillic, p1, cyrillic, p0, cyrillic],
    ];
    for path in ADR0171_FONTS {
        let Some(data) = testdata_font(path) else {
            return;
        };
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let glyphs = sample_glyphs(&outlines);
        let plain = AutoHintCache::new(&outlines);
        let shaped = AutoHintCache::new(&outlines)
            .with_shaping_data(shaping_data(&outlines))
            .unwrap();
        for steps in sequences {
            check_steps(&outlines, &plain, &glyphs, steps, path);
            check_steps(&outlines, &shaped, &glyphs, steps, path);
        }
    }
}

#[test]
fn adr0172_i3_new_with_properties_matches_reference() {
    for path in ADR0171_FONTS {
        let Some(data) = testdata_font(path) else {
            return;
        };
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        for tag in [b"Cyrl", b"Grek", b"Latn", b"Hani"] {
            let properties = fallback(tag);
            let style = AutoHintCache::default_style_for_script(script(tag)).unwrap();
            // The steps before root ADR 0172.
            let mut reference = AutoHintCache::new(&outlines);
            reference.glyph_styles =
                compute_style_coverage(&Face::new(&outlines).with_unicode_cmap(), style);
            reference.fallback_style = style;
            let before = builds::counts();
            let cache = AutoHintCache::new_with_properties(&outlines, &properties).unwrap();
            let after = builds::counts();
            assert_eq!(after.0 - before.0, 1, "{path}: one style assignment");
            assert_eq!(cache.fallback_style, reference.fallback_style);
            for glyph in 0..font.num_glyphs() {
                assert_eq!(
                    cache.glyph_style(GlyphId(glyph)),
                    reference.glyph_style(GlyphId(glyph)),
                    "{path}: glyph {glyph}"
                );
            }
        }
    }
}

/// Loads `glyphs` with `step` and returns how many style assignments and
/// style metrics the loads built.
fn builds_of(
    outlines: &Outlines<'_, '_, '_>,
    cache: &mut AutoHintCache,
    glyphs: &[GlyphId],
    step: Step,
) -> (usize, usize) {
    let mut scratch = Scratch::default();
    let before = builds::counts();
    for &glyph in glyphs {
        let result = match step {
            None => outlines.load_auto_hinted(glyph, 13, HintTarget::Normal, cache, &mut scratch),
            Some(properties) => outlines.load_auto_hinted_with_properties(
                glyph,
                13,
                HintTarget::Normal,
                cache,
                &mut scratch,
                &properties,
            ),
        };
        assert!(result.is_ok(), "glyph {}", glyph.0);
    }
    let after = builds::counts();
    (after.0 - before.0, after.1 - before.1)
}

#[test]
fn adr0172_i4_same_properties_rebuild_once() {
    let p0 = Some(HintProperties::default());
    let p1 = Some(fallback(b"Cyrl"));
    let cyrillic = Some(default_script(b"Cyrl"));
    for path in ADR0171_FONTS {
        let Some(data) = testdata_font(path) else {
            return;
        };
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let glyphs = sample_glyphs(&outlines);
        let plain = AutoHintCache::new(&outlines);
        let shaped = AutoHintCache::new(&outlines)
            .with_shaping_data(shaping_data(&outlines))
            .unwrap();
        for (fresh, step) in [(&plain, p1), (&shaped, p1), (&shaped, cyrillic)] {
            // P0 alone builds no style assignment.
            let mut cache = fresh.clone();
            assert_eq!(builds_of(&outlines, &mut cache, &glyphs, p0).0, 0, "{path}");

            // P1 ten times: one assignment, and no metrics after the first.
            let mut cache = fresh.clone();
            let first = builds_of(&outlines, &mut cache, &glyphs, step);
            assert_eq!(first.0, 1, "{path}: {step:?}");
            for _ in 1..10 {
                assert_eq!(
                    builds_of(&outlines, &mut cache, &glyphs, step),
                    (0, 0),
                    "{path}: {step:?}"
                );
            }

            // P1, a load without properties, P1: the third does not rebuild.
            let mut cache = fresh.clone();
            builds_of(&outlines, &mut cache, &glyphs, step);
            builds_of(&outlines, &mut cache, &glyphs, None);
            assert_eq!(
                builds_of(&outlines, &mut cache, &glyphs, step),
                (0, 0),
                "{path}: {step:?} after a plain load"
            );
        }
    }
}

#[test]
fn adr0172_i1_i5_adr0174_i1_failed_rebuild_leaves_cache_usable() {
    let p1 = Some(fallback(b"Cyrl"));
    // The Greek default style has no map in the shaping data.
    let unmapped = default_script(b"Grek");
    for path in ADR0171_FONTS {
        let Some(data) = testdata_font(path) else {
            return;
        };
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let glyphs = sample_glyphs(&outlines);
        let shaped = AutoHintCache::new(&outlines)
            .with_shaping_data(shaping_data(&outlines))
            .unwrap();
        let mut scratch = Scratch::default();
        let glyph = glyphs[0];

        // The failed load returns the error and leaves the scratch empty.
        let mut cache = shaped.clone();
        let failed = outlines.load_auto_hinted_with_properties(
            glyph,
            13,
            HintTarget::Normal,
            &mut cache,
            &mut scratch,
            &unmapped,
        );
        assert_eq!(failed, Err(OutlineError::InvalidHintProperties));
        assert!(scratch.points.is_empty());
        check_steps(&outlines, &shaped, &glyphs, &[Some(unmapped), p1], path);

        // After P1, the failure keeps the slot of P1.
        let mut cache = shaped.clone();
        builds_of(&outlines, &mut cache, &glyphs, p1);
        let failed = outlines.load_auto_hinted_with_properties(
            glyph,
            13,
            HintTarget::Normal,
            &mut cache,
            &mut scratch,
            &unmapped,
        );
        assert_eq!(failed, Err(OutlineError::InvalidHintProperties));
        assert_eq!(builds_of(&outlines, &mut cache, &glyphs, p1), (0, 0));
        check_steps(&outlines, &shaped, &glyphs, &[p1, Some(unmapped), p1], path);
    }
}

#[test]
fn adr0172_i6_adr0174_i2_face_loads_reuse_the_slot() {
    let Some(data) = testdata_font("extra-fonts/fonts/cmr10.pfb") else {
        return;
    };
    let data = sofel_font::FaceData::new(&data).unwrap();
    let opened = data.open(0).unwrap();
    let face = opened.as_face();
    let p0 = HintProperties::default();
    let p1 = fallback(b"Cyrl");
    let p2 = fallback(b"Grek");
    let fresh = AutoHintCache::for_face(face, &p0).unwrap();
    let glyphs: Vec<GlyphId> = (1..face.glyph_count().min(40)).map(GlyphId).collect();
    // The load before root ADR 0172, with a new cache.
    let reference = |properties: &HintProperties, glyph: GlyphId| {
        let mut scratch = Scratch::default();
        let mut cache = AutoHintCache::for_face(face, properties).unwrap();
        let result = load_legacy(
            face,
            glyph,
            13,
            HintTarget::Normal,
            &mut cache,
            &mut scratch,
            properties,
        );
        loaded(result, &scratch)
    };
    let mut scratch = Scratch::default();
    let mut load = |cache: &mut AutoHintCache, properties: &HintProperties| {
        let mut built = (0, 0);
        for &glyph in &glyphs {
            let before = builds::counts();
            let result = crate::load_face_auto_hinted(
                face,
                glyph,
                13,
                HintTarget::Normal,
                cache,
                properties,
                &mut scratch,
            );
            let after = builds::counts();
            built = (built.0 + after.0 - before.0, built.1 + after.1 - before.1);
            assert!(
                loaded(result, &scratch) == reference(properties, glyph),
                "glyph {} {properties:?}",
                glyph.0
            );
        }
        built
    };
    let mut cache = fresh.clone();
    // P1 ten times builds the slot once (I4, I1).
    assert_eq!(load(&mut cache, &p1).0, 1);
    for _ in 1..10 {
        assert_eq!(load(&mut cache, &p1), (0, 0));
    }
    // P0 reads the cache itself; P2 and then P1 rebuild the slot (I1).
    load(&mut cache, &p0);
    assert_eq!(load(&mut cache, &p2).0, 1);
    assert_eq!(load(&mut cache, &p1).0, 1);
    // The failure of a load leaves the slot as it was (I5).
    let invalid = HintProperties {
        fallback_script: Some(u32::MAX),
        ..HintProperties::default()
    };
    let failed = crate::load_face_auto_hinted(
        face,
        glyphs[0],
        13,
        HintTarget::Normal,
        &mut cache,
        &invalid,
        &mut Scratch::default(),
    );
    assert_eq!(failed, Err(OutlineError::InvalidHintProperties));
    assert_eq!(load(&mut cache, &p1), (0, 0));
    // The styles of the cache are those of its one load of P0 (ADR 0174 I2).
    let mut plain = fresh.clone();
    load(&mut plain, &p0);
    assert_eq!(cache.glyph_styles, plain.glyph_styles);
}

/// `data`, an sfnt, with its `cmap` table replaced by `cmap`.
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
fn with_cmap(data: &[u8], cmap: &[u8]) -> Vec<u8> {
    let be32 = |at: usize| u32::from_be_bytes(data[at..at + 4].try_into().unwrap());
    let count = usize::from(u16::from_be_bytes([data[4], data[5]]));
    let mut out = data[..12 + 16 * count].to_vec();
    for i in 0..count {
        let record = 12 + 16 * i;
        let table = if &data[record..record + 4] == b"cmap" {
            cmap
        } else {
            let offset = usize::try_from(be32(record + 8)).unwrap();
            let length = usize::try_from(be32(record + 12)).unwrap();
            &data[offset..offset + length]
        };
        let offset = u32::try_from(out.len()).unwrap();
        let length = u32::try_from(table.len()).unwrap();
        out[record + 8..record + 12].copy_from_slice(&offset.to_be_bytes());
        out[record + 12..record + 16].copy_from_slice(&length.to_be_bytes());
        out.extend_from_slice(table);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}

/// A `cmap` table with one (3, 10) record of format 12 with `groups`.
#[allow(clippy::arithmetic_side_effects)]
fn format12_cmap(groups: &[(u32, u32, u32)]) -> Vec<u8> {
    let length = u32::try_from(16 + 12 * groups.len()).unwrap();
    let mut table = alloc::vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
    table.extend_from_slice(&length.to_be_bytes());
    table.extend_from_slice(&0u32.to_be_bytes());
    table.extend_from_slice(&u32::try_from(groups.len()).unwrap().to_be_bytes());
    for (s, e, g) in groups {
        for v in [s, e, g] {
            table.extend_from_slice(&v.to_be_bytes());
        }
    }
    table
}

/// Root ADR 0175 I1 and I2: on a cmap whose one group of format 12 maps
/// 2^31 codes, the style assignment looks up at most 135,202 codes and
/// makes `Vec`s whose lengths add up to at most the glyph count plus
/// 135,202. A cmap with no mapping and one with a single character are
/// read the same way.
#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0175_i1_i2_huge_group() {
    let Some(data) = roboto() else {
        return;
    };
    let ranges: u64 = SCRIPTS
        .iter()
        .flat_map(|s| s.ranges.iter().chain(s.nonbase_ranges))
        .map(|&(first, last)| u64::from(last - first) + 1)
        .sum();
    let count = SCRIPTS
        .iter()
        .map(|s| s.ranges.len() + s.nonbase_ranges.len())
        .sum::<usize>();
    assert_eq!((ranges, count), (134_829, 363));
    for (name, cmap) in [
        ("huge", format12_cmap(&[(0, 0x7FFF_FFFF, 1)])),
        ("empty", format12_cmap(&[])),
        ("one", format12_cmap(&[(0x41, 0x41, 36)])),
    ] {
        let bytes = with_cmap(&data, &cmap);
        let font = sofel_font::Font::new(&bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let n = usize::try_from(font.num_glyphs()).unwrap();
        let before = builds::cmap_counts();
        let styles =
            compute_style_coverage(&Face::new(&outlines).with_unicode_cmap(), STYLE_UNASSIGNED);
        let after = builds::cmap_counts();
        let lookups = after.0 - before.0;
        let lengths = after.1 - before.1;
        assert!(lookups <= 135_202, "{name}: {lookups} lookups");
        assert!(lengths <= n + 135_202, "{name}: {lengths} elements");
        let assigned: Vec<usize> = styles
            .iter()
            .enumerate()
            .filter(|(_, w)| **w & STYLE_MASK != STYLE_UNASSIGNED)
            .map(|(g, _)| g)
            .collect();
        match name {
            "huge" => assert!(assigned.len() > 100, "{name}: {}", assigned.len()),
            "empty" => assert!(assigned.is_empty(), "{name}: {assigned:?}"),
            _ => {
                assert_eq!(assigned, alloc::vec![36], "{name}");
                assert_eq!(styles[36] & STYLE_MASK, 57, "{name}: Latin");
            }
        }
    }
}
