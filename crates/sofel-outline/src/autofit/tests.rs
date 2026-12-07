//! Root ADR 0167: the scaled style metrics and the coordinate work area
//! that an `AutoHintCache` keeps across glyph loads. Root ADR 0171: the
//! work area of the unscaled loads of the style metrics.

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
