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
    assert!(cache.hints.cur.iter().all(|c| c.capacity() > 0));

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

#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn fnv1a_step(mut hash: u64, value: u64) -> u64 {
    for b in value.to_le_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0423_i1_cbox_and_loaded_outlines_match_control_box() {
    use crate::{HintMode, OutlineInfo};
    let paths = [
        "harfbuzz/test/subset/data/fonts/Comfortaa-Regular-new.ttf",
        "harfbuzz/perf/fonts/Roboto-Regular.ttf",
    ];
    let targets = [
        HintTarget::Normal,
        HintTarget::Light,
        HintTarget::Mono,
        HintTarget::Lcd,
        HintTarget::VerticalLcd,
    ];
    let mut overall_hash = 0xcbf2_9ce4_8422_2325u64;
    for path in paths {
        let Some(data) = testdata_font(path) else {
            return;
        };
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let mut cache = AutoHintCache::new(&outlines);
        let mut scratch = Scratch::default();
        let count = font.num_glyphs().min(120);
        for ppem in [12u16, 16, 24] {
            for target in targets {
                for gid in 0..count {
                    let (info, adv): (OutlineInfo, i32) = outlines
                        .load_auto_hinted(GlyphId(gid), ppem, target, &mut cache, &mut scratch)
                        .unwrap();
                    let expected_cbox = crate::control_box(scratch.points());
                    assert_eq!(info.cbox, expected_cbox, "{path}: gid={gid} ppem={ppem}");
                    overall_hash = fnv1a_step(overall_hash, u64::from(adv.cast_unsigned()));
                    overall_hash = fnv1a_step(overall_hash, u64::from(info.overlap));
                    overall_hash = fnv1a_step(overall_hash, scratch.points().len() as u64);
                    for p in scratch.points() {
                        overall_hash = fnv1a_step(overall_hash, u64::from(p.x.cast_unsigned()));
                        overall_hash = fnv1a_step(overall_hash, u64::from(p.y.cast_unsigned()));
                    }
                    for &t in scratch.point_tags() {
                        overall_hash = fnv1a_step(overall_hash, u64::from(t));
                    }
                    for &e in scratch.contour_ends() {
                        overall_hash = fnv1a_step(overall_hash, e as u64);
                    }
                }
            }
        }
        // Also verify uncached load_with_hint(..., HintMode::Auto, ...).
        let (info_auto, adv_auto) = outlines
            .load_with_hint(
                GlyphId(36.min(count - 1)),
                16,
                HintMode::Auto,
                HintTarget::Normal,
                &mut scratch,
            )
            .unwrap();
        assert_eq!(info_auto.cbox, crate::control_box(scratch.points()));
        overall_hash = fnv1a_step(overall_hash, u64::from(adv_auto.cast_unsigned()));
    }
    assert_eq!(overall_hash, 0x8b82_4f43_98cc_401b);
}

#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0423_i2_reload_and_analyze_contour_ignore_stale_buffers() {
    let mut dirty = hints::GlyphHints {
        x_scale: 1 << 16,
        y_scale: 1 << 16,
        units_per_em: 2048,
        ..Default::default()
    };
    let mut fresh = dirty.clone();

    let run_both = |dirty: &mut hints::GlyphHints,
                    fresh: &mut hints::GlyphHints,
                    pts: &[Point],
                    tags: &[u8],
                    ends: &[usize]| {
        let outline = hints::OutlineRef {
            points: pts,
            tags,
            ends,
        };
        dirty.reload(&outline, false);
        let mut f = fresh.clone();
        f.reload(&outline, false);
        assert_eq!(dirty.points.len(), f.points.len());
        for (a, b) in dirty.points.iter().zip(&f.points) {
            assert_eq!(
                (a.flags, a.in_dir, a.out_dir, a.fx, a.fy, a.next, a.prev),
                (b.flags, b.in_dir, b.out_dir, b.fx, b.fy, b.next, b.prev)
            );
        }
        assert_eq!(dirty.org, f.org);
        assert_eq!(dirty.cur, f.cur);
        assert_eq!(dirty.contours, f.contours);
        assert_eq!(dirty.contour_y_minima, f.contour_y_minima);
        assert_eq!(dirty.contour_y_maxima, f.contour_y_maxima);
    };

    // 1. Long contour first to grow buffers, then pollute far/org/cur/minima/maxima.
    let long_pts: Vec<Point> = (0..12)
        .map(|i| Point {
            x: (i % 4) * 200,
            y: (i / 4) * 200,
        })
        .collect();
    let long_tags = alloc::vec![1u8; long_pts.len()];
    run_both(&mut dirty, &mut fresh, &long_pts, &long_tags, &[11]);

    dirty.far.fill([123_456, -654_321]);
    for v in dirty.org.iter_mut().chain(&mut dirty.cur) {
        v.fill(999_999);
    }
    dirty.contour_y_minima.fill(-777_777);
    dirty.contour_y_maxima.fill(-777_777);

    // 2. Empty outline (0 points).
    run_both(&mut dirty, &mut fresh, &[], &[], &[]);

    // 3. Single point contour.
    run_both(
        &mut dirty,
        &mut fresh,
        &[Point { x: 100, y: 200 }],
        &[1],
        &[0],
    );

    // 4. All-near contour (every edge < near_limit = 20).
    let near_pts = [
        Point { x: 0, y: 0 },
        Point { x: 3, y: 2 },
        Point { x: 5, y: 0 },
        Point { x: 2, y: -2 },
    ];
    run_both(&mut dirty, &mut fresh, &near_pts, &[1, 1, 1, 1], &[3]);
    assert!(
        dirty
            .points
            .iter()
            .all(|p| p.flags & hints::FLAG_WEAK_INTERPOLATION != 0)
    );

    // 5. Shorter mixed contour reusing dirty far/org/cur.
    let short_pts = [
        Point { x: 0, y: 0 },
        Point { x: 100, y: 0 },
        Point { x: 100, y: 300 },
        Point { x: 102, y: 301 },
        Point { x: 0, y: 300 },
    ];
    run_both(&mut dirty, &mut fresh, &short_pts, &[1, 1, 0, 1, 1], &[4]);
}

#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0423_i3_find_segments_wrap_and_single_point() {
    let seg_tuple = |s: &hints::Segment| {
        (
            s.flags,
            s.dir,
            s.pos,
            s.delta,
            s.min_coord,
            s.max_coord,
            s.height,
            s.first(),
            s.last(),
        )
    };
    let collect = |pts: &[Point], tags: &[u8], ends: &[usize], dim: usize| {
        let mut h = hints::GlyphHints {
            x_scale: 1 << 16,
            y_scale: 1 << 16,
            units_per_em: 2048,
            ..Default::default()
        };
        h.reload(
            &hints::OutlineRef {
                points: pts,
                tags,
                ends,
            },
            false,
        );
        latin::compute_segments(&mut h, dim, 2048);
        h.axis[dim]
            .segments
            .iter()
            .map(seg_tuple)
            .collect::<Vec<_>>()
    };

    // Single-point contour produces one zero-height segment.
    let single = collect(&[Point { x: 50, y: 80 }], &[1], &[0], hints::HORZ);
    assert_eq!(
        single,
        alloc::vec![(0, hints::DIR_NONE, 50, 0, 80, 80, 0, 0, 0)]
    );

    // All points moving vertically along major_dir (DIR_UP / DIR_DOWN): rewind loops around
    // back to point 0, then the second equal-height segment replaces the first.
    let all_vert = [
        Point { x: 100, y: 0 },
        Point { x: 100, y: 200 },
        Point { x: 100, y: 400 },
        Point { x: 100, y: 200 },
    ];
    let segs_all = collect(&all_vert, &[1, 1, 1, 1], &[3], hints::HORZ);
    assert_eq!(
        segs_all,
        alloc::vec![(0, hints::DIR_DOWN, 100, 0, 0, 400, 400, 2, 0)]
    );

    // Segment wrapping around contour end (point 4 -> 0 -> 1) and join/replace case.
    let wrap_pts = [
        Point { x: 100, y: 200 },
        Point { x: 100, y: 400 },
        Point { x: 300, y: 400 },
        Point { x: 300, y: 0 },
        Point { x: 100, y: 0 },
    ];
    let segs_wrap = collect(&wrap_pts, &[1, 1, 1, 1, 1], &[4], hints::HORZ);
    assert_eq!(
        segs_wrap,
        alloc::vec![
            (0, hints::DIR_UP, 100, 0, 0, 400, 400, 4, 1),
            (0, hints::DIR_DOWN, 300, 0, 0, 400, 400, 2, 3),
        ]
    );

    // Segment merge/replace with diagonal intermediate (in_dir == pt.in_dir and !=).
    let join_pts = [
        Point { x: 0, y: 0 },
        Point { x: 100, y: 0 },
        Point { x: 100, y: 200 },
        Point { x: 100, y: 400 },
        Point { x: 200, y: 400 },
        Point { x: 200, y: 100 },
        Point { x: 210, y: 50 },
        Point { x: 210, y: 0 },
    ];
    let segs_join = collect(&join_pts, &[1; 8], &[7], hints::HORZ);
    assert_eq!(
        segs_join,
        alloc::vec![
            (0, hints::DIR_UP, 100, 0, 0, 400, 400, 1, 3),
            (0, hints::DIR_DOWN, 200, 0, 100, 400, 325, 4, 5),
            (0, hints::DIR_DOWN, 210, 0, 0, 50, 75, 6, 7),
        ]
    );
}

#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0423_i4_link_segments_preserves_tie_order_and_extremes() {
    let make_seg = |dir: i8, pos: i16, min: i16, max: i16| {
        let mut s = hints::Segment::new(dir, 0);
        s.pos = pos;
        s.min_coord = min;
        s.max_coord = max;
        s
    };

    // 1. Tie-breaking order: s1 (pos=250) precedes s2 (pos=150), both within max_width=200
    //    and equal overlap len=500 => dist_demerit=0 for both, same score => s0 must pick s1.
    let mut h = hints::GlyphHints::default();
    h.axis[hints::HORZ].major_dir = hints::DIR_UP;
    h.axis[hints::HORZ].segments = alloc::vec![
        make_seg(hints::DIR_UP, 100, 0, 500),
        make_seg(hints::DIR_DOWN, 250, 0, 500),
        make_seg(hints::DIR_DOWN, 150, 0, 500),
    ];
    let widths = [hints::Width {
        org: 200,
        cur: 200,
        fit: 200,
    }];
    latin::link_segments(&mut h, &widths, hints::HORZ, 2048);
    assert_eq!(h.axis[hints::HORZ].segments[0].link(), Some(1));
    assert_eq!(h.axis[hints::HORZ].segments[1].link(), Some(0));
    assert_eq!(h.axis[hints::HORZ].segments[2].link(), None);
    assert_eq!(h.axis[hints::HORZ].segments[2].serif(), Some(1));

    // 2. Far segments where delta > 10000 (dist_demerit = 32000) must not link.
    let mut h_far = hints::GlyphHints::default();
    h_far.axis[hints::HORZ].major_dir = hints::DIR_UP;
    h_far.axis[hints::HORZ].segments = alloc::vec![
        make_seg(hints::DIR_UP, 0, 0, 500),
        make_seg(hints::DIR_DOWN, 500, 0, 500),
    ];
    let narrow = [hints::Width {
        org: 10,
        cur: 10,
        fit: 10,
    }];
    latin::link_segments(&mut h_far, &narrow, hints::HORZ, 2048);
    assert_eq!(h_far.axis[hints::HORZ].segments[0].link(), None);
    assert_eq!(h_far.axis[hints::HORZ].segments[0].score, 32000);

    // 3. max_width == 0 and large units_per_em (within i16 span range and i64 fallback).
    let mut h_zero_w = hints::GlyphHints::default();
    h_zero_w.axis[hints::HORZ].major_dir = hints::DIR_UP;
    h_zero_w.axis[hints::HORZ].segments = alloc::vec![
        make_seg(hints::DIR_UP, 100, -32000, 32000),
        make_seg(hints::DIR_DOWN, 220, -32000, 32000),
    ];
    latin::link_segments(&mut h_zero_w, &[], hints::HORZ, 10_000_000);
    assert_eq!(h_zero_w.axis[hints::HORZ].segments[0].link(), Some(1));
    assert_eq!(h_zero_w.axis[hints::HORZ].segments[1].link(), Some(0));

    let mut h_huge = hints::GlyphHints::default();
    h_huge.axis[hints::HORZ].major_dir = hints::DIR_UP;
    h_huge.axis[hints::HORZ].segments = alloc::vec![
        make_seg(hints::DIR_UP, 100, 0, 1_000),
        make_seg(hints::DIR_DOWN, 220, 0, 1_000),
    ];
    latin::link_segments(&mut h_huge, &[], hints::HORZ, i64::from(i32::MAX));
    assert_eq!(h_huge.axis[hints::HORZ].segments[0].link(), None);
}

#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0423_i5_iup_align_strong_link_edges_and_adjustment_type() {
    // 1. iup_interp: empty, flat, no-middle, with-middle.
    let org = [100, 150, 250, 300, 400];
    let mut cur_empty = [110, 0, 0, 0, 420];
    hints::iup_interp(&org, &mut cur_empty, 2..2, 0, 4);
    assert_eq!(cur_empty, [110, 0, 0, 0, 420]);

    let mut cur_flat = [110, 0, 0, 0, 110];
    hints::iup_interp(&org, &mut cur_flat, 1..4, 0, 4);
    assert_eq!(cur_flat, [110, 110, 110, 110, 110]);

    let org_nomid = [200, 50, 150, 450, 300];
    let mut cur_nomid = [210, 0, 0, 0, 320];
    hints::iup_interp(&org_nomid, &mut cur_nomid, 1..4, 0, 4);
    assert_eq!(cur_nomid, [210, 60, 160, 470, 320]);

    let mut cur_mid = [110, 0, 0, 0, 420];
    hints::iup_interp(&org, &mut cur_mid, 1..4, 0, 4);
    let expected_scale = calc::div_fix(310, 300);
    assert_eq!(
        cur_mid,
        [
            110,
            110 + calc::mul_fix(50, expected_scale),
            110 + calc::mul_fix(150, expected_scale),
            110 + calc::mul_fix(200, expected_scale),
            420
        ]
    );

    // 2. align_strong_points: 0, 1, <= 8, > 8 edges, and descending (top_to_bottom) edges.
    let make_edge = |fpos: i16, opos: i64, pos: i64| {
        let mut e = hints::Edge::default();
        e.fpos = fpos;
        e.opos = opos;
        e.pos = pos;
        e
    };
    let make_pt = |fx: i16, fy: i16| hints::HintPoint {
        fx,
        fy,
        ..Default::default()
    };
    for edge_list in [
        alloc::vec![],
        alloc::vec![make_edge(200, 200, 220)],
        alloc::vec![
            make_edge(100, 100, 128),
            make_edge(300, 300, 320),
            make_edge(500, 500, 512),
        ],
        (0..10)
            .map(|i| make_edge(i * 100, i64::from(i) * 100, i64::from(i) * 100 + 32))
            .collect::<Vec<_>>(),
        alloc::vec![
            make_edge(500, 500, 512),
            make_edge(300, 300, 320),
            make_edge(100, 100, 128),
        ],
    ] {
        for dim in [hints::HORZ, hints::VERT] {
            let mut h = hints::GlyphHints::default();
            h.points = alloc::vec![
                make_pt(50, 50),
                make_pt(100, 100),
                make_pt(250, 250),
                make_pt(450, 450),
                make_pt(950, 950),
            ];
            h.org = [
                alloc::vec![50, 100, 250, 450, 950],
                alloc::vec![50, 100, 250, 450, 950],
            ];
            h.cur = h.org.clone();
            h.axis[dim].edges = edge_list.clone();
            h.align_strong_points(dim);
            if edge_list.is_empty() {
                assert_eq!(h.cur[dim], [50, 100, 250, 450, 950]);
            } else if edge_list.len() == 1 {
                assert_eq!(h.cur[dim], [70, 120, 270, 470, 970]);
            } else if edge_list[0].fpos > edge_list[1].fpos {
                // Descending top_to_bottom edges: first=500 >= fu holds for 50..450, last=100 <= fu for 950.
                assert_eq!(h.cur[dim], [62, 112, 262, 462, 978]);
            } else if edge_list.len() == 3 {
                assert_eq!(h.cur[dim][0], 78);
                assert_eq!(h.cur[dim][1], 128);
                assert_eq!(h.cur[dim][4], 962);
            } else {
                assert_eq!(h.cur[dim], [82, 132, 282, 482, 982]);
            }
        }
    }

    // 3. link_edges: serif and link resolution for both latin=true and latin=false.
    for latin_mode in [true, false] {
        let mut axis = hints::Axis::default();
        let mut s0 = hints::Segment::new(hints::DIR_UP, 0);
        s0.pos = 100;
        s0.set_edge_next(0);
        s0.set_link(Some(1));
        let mut s1 = hints::Segment::new(hints::DIR_DOWN, 1);
        s1.pos = 200;
        s1.flags = hints::EDGE_ROUND;
        s1.set_edge_next(1);
        s1.set_link(Some(0));
        let mut s2 = hints::Segment::new(hints::DIR_UP, 2);
        s2.pos = 120;
        s2.set_edge_next(2);
        s2.set_serif(Some(0));
        axis.segments = alloc::vec![s0, s1, s2];
        let mut e0 = make_edge(100, 100, 100);
        e0.set_first(0);
        e0.set_last(0);
        let mut e1 = make_edge(200, 200, 200);
        e1.set_first(1);
        e1.set_last(1);
        let mut e2 = make_edge(120, 120, 120);
        e2.set_first(2);
        e2.set_last(2);
        axis.edges = alloc::vec![e0, e1, e2];
        latin::link_edges(&mut axis, latin_mode);
        assert_eq!(axis.edges[0].link(), Some(1));
        assert_eq!(axis.edges[1].link(), Some(0));
        assert_eq!(axis.edges[1].flags & hints::EDGE_ROUND, hints::EDGE_ROUND);
        assert_eq!(axis.edges[2].serif(), Some(0));
        assert_eq!(axis.edges[0].flags & hints::EDGE_SERIF, hints::EDGE_SERIF);
    }

    // 4. adjustment_type: empty, out-of-range, unmapped, and mapped glyphs.
    let empty_metrics = latin::LatinMetrics::default();
    assert_eq!(latin::adjustment_type(&empty_metrics, 0), 0);
    assert_eq!(latin::adjustment_type(&empty_metrics, 42), 0);

    if let Some(data) = roboto() {
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let face = Face::new(&outlines).with_unicode_cmap();
        let map = latin::reverse_character_map(&face, 57);
        assert!(!map.is_empty());
        let mut metrics = latin::LatinMetrics {
            reverse_charmap: map,
            ..Default::default()
        };
        let min_g = metrics.reverse_charmap[0].0;
        let max_g = metrics.reverse_charmap[metrics.reverse_charmap.len() - 1].0;
        if min_g > 0 {
            assert_eq!(latin::adjustment_type(&metrics, min_g - 1), 0);
        }
        assert_eq!(latin::adjustment_type(&metrics, max_g + 1), 0);
        let sample_gid = face.char_index(0x00C1); // Á -> ADJUST_UP (0x01)
        assert_ne!(sample_gid, 0);
        assert_eq!(latin::adjustment_type(&metrics, sample_gid), 0x01);
        // Clear to verify non-empty vs empty consistently returns 0 when empty.
        metrics.reverse_charmap.clear();
        assert_eq!(latin::adjustment_type(&metrics, sample_gid), 0);
    }

    // 5. Binary search (> 8 edges) with duplicate `fpos` entries must probe the same `mid` as
    //    `min = 0`, matching FreeType on SourceSerifVariable-Roman glyphs 615 and 618.
    let mut h_dup = hints::GlyphHints::default();
    h_dup.points = alloc::vec![make_pt(126, 0)];
    h_dup.org = [alloc::vec![129], alloc::vec![0]];
    h_dup.cur = h_dup.org.clone();
    h_dup.axis[hints::HORZ].edges = alloc::vec![
        make_edge(32, 33, 32),
        make_edge(90, 92, 91),
        make_edge(126, 129, 155),
        make_edge(126, 129, 128),
        make_edge(160, 164, 190),
        make_edge(300, 307, 319),
        make_edge(318, 326, 338),
        make_edge(367, 376, 388),
        make_edge(389, 398, 410),
    ];
    h_dup.align_strong_points(hints::HORZ);
    // `min = 0, max = 9` -> mid=4 (160 > 126) -> `min = 0, max = 4` -> mid=2 -> pos=155.
    assert_eq!(h_dup.cur[hints::HORZ][0], 155);

    if let Some(data) =
        testdata_font("harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf")
    {
        let font = sofel_font::Font::new(&data, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let mut cache = AutoHintCache::new(&outlines);
        let mut scratch = Scratch::default();
        for (gid, expected_sum) in [(615u32, 45868i64), (618, 33735)] {
            let (_, adv) = outlines
                .load_auto_hinted(
                    GlyphId(gid),
                    16,
                    HintTarget::Normal,
                    &mut cache,
                    &mut scratch,
                )
                .unwrap();
            let sum: i64 = scratch
                .points()
                .iter()
                .map(|p| i64::from(p.x) + i64::from(p.y))
                .sum::<i64>()
                + i64::from(adv);
            assert_eq!(sum, expected_sum, "SourceSerifVariable-Roman gid={gid}");
        }
    }
}
