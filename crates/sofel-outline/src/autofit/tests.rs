//! Root ADR 0167: the scaled style metrics and the coordinate work area
//! that an `AutoHintCache` keeps across glyph loads.

#![allow(clippy::unwrap_used)]

extern crate std;

use super::*;
use std::path::PathBuf;

fn roboto() -> Option<Vec<u8>> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"));
    let path = dir.join("harfbuzz/perf/fonts/Roboto-Regular.ttf");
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
