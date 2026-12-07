//! Root ADR 0167: an `AutoHintCache` carried across glyph loads, with its
//! scaled style metrics and work area reused, gives the results of loads
//! with a new cache each time (I1), and switching the ppem, the target,
//! the settings or the style never uses the metrics of another key (I2).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use sofel_font::{Font, read::GlyphId};
use sofel_outline::{
    AutoHintCache, HintProperties, HintTarget, OutlineError, OutlineInfo, Outlines, Scratch,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A TrueType font with glyphs of the Latin, CJK and Indic writing systems.
const MIXED: &str =
    "harfbuzz/test/shape/data/in-house/fonts/46669c8860cbfea13562a6ca0d83130ee571137b.ttf";
const ROBOTO: &str = "harfbuzz/perf/fonts/Roboto-Regular.ttf";
/// A CFF font with glyphs of the Latin, CJK and Indic writing systems.
const CFF_MIXED: &str = "harfbuzz/test/shape/data/text-rendering-tests/fonts/FDArrayTest65535.otf";

type Loaded = (
    Result<(OutlineInfo, i32), OutlineError>,
    Vec<(i32, i32)>,
    Vec<u8>,
    Vec<usize>,
);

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

fn load(
    outlines: &Outlines<'_, '_, '_>,
    glyph: u32,
    ppem: u16,
    target: HintTarget,
    properties: &HintProperties,
    cache: &mut AutoHintCache,
    scratch: &mut Scratch,
) -> Loaded {
    let result = outlines.load_auto_hinted_with_properties(
        GlyphId(glyph),
        ppem,
        target,
        cache,
        scratch,
        properties,
    );
    (
        result,
        scratch.points().iter().map(|p| (p.x, p.y)).collect(),
        scratch.point_tags().to_vec(),
        scratch.contour_ends().to_vec(),
    )
}

/// The glyphs of `outlines`, interleaved so that consecutive glyphs take
/// different styles: one glyph of each style in turn, `per_style` of each.
fn interleaved_styles(outlines: &Outlines<'_, '_, '_>, per_style: usize) -> Vec<u32> {
    let cache = AutoHintCache::new(outlines);
    let mut by_style: BTreeMap<u16, Vec<u32>> = BTreeMap::new();
    for (glyph, &style) in cache.glyph_styles().iter().enumerate() {
        let list = by_style.entry(style & 0x1FFF).or_default();
        if list.len() < per_style {
            list.push(u32::try_from(glyph).unwrap());
        }
    }
    let longest = by_style.values().map(Vec::len).max().unwrap_or(0);
    (0..longest)
        .flat_map(|i| {
            by_style
                .values()
                .filter_map(move |list| list.get(i).copied())
        })
        .collect()
}

fn check_against_fresh(path: &str, per_style: usize, ppem: u16, target: HintTarget) {
    let Some(data) = fixture(path) else {
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let glyphs = interleaved_styles(&outlines, per_style);
    let coverage = AutoHintCache::new(&outlines);
    let styles: std::collections::BTreeSet<u16> = glyphs
        .iter()
        .map(|&g| coverage.glyph_style(GlyphId(g)).unwrap() & 0x1FFF)
        .collect();
    assert!(styles.len() >= 3, "{path}: only styles {styles:?}");
    let properties = HintProperties::default();
    let mut kept = AutoHintCache::new(&outlines);
    let mut scratch = Scratch::default();
    for &glyph in &glyphs {
        let reused = load(
            &outlines,
            glyph,
            ppem,
            target,
            &properties,
            &mut kept,
            &mut scratch,
        );
        let fresh = load(
            &outlines,
            glyph,
            ppem,
            target,
            &properties,
            &mut AutoHintCache::new(&outlines),
            &mut Scratch::default(),
        );
        assert_eq!(reused, fresh, "{path}: glyph {glyph}");
    }
}

#[test]
fn adr0167_i1_alternating_latin_cjk_and_indic_glyphs_match_fresh_caches() {
    check_against_fresh(MIXED, usize::MAX, 16, HintTarget::Normal);
    check_against_fresh(MIXED, usize::MAX, 16, HintTarget::Light);
    check_against_fresh(CFF_MIXED, 2, 16, HintTarget::Normal);
}

/// A key of one load: ppem, target and `increase_x_height`.
type Key = (u16, HintTarget, u32);

/// Loads `glyphs` with one cache, switching the key before every glyph,
/// and compares each load with the load of a cache used for that key
/// alone. Returns whether any two keys gave different results for a glyph.
fn check_switching_keys(path: &str, glyphs: &[u32], keys: &[Key]) -> bool {
    let Some(data) = fixture(path) else {
        return true;
    };
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let properties = |ixh: u32| HintProperties {
        increase_x_height: ixh,
        ..HintProperties::default()
    };
    // Each key alone, with its own cache.
    let alone: Vec<Vec<Loaded>> = keys
        .iter()
        .map(|&(ppem, target, ixh)| {
            let mut cache = AutoHintCache::new(&outlines);
            let mut scratch = Scratch::default();
            glyphs
                .iter()
                .map(|&g| {
                    load(
                        &outlines,
                        g,
                        ppem,
                        target,
                        &properties(ixh),
                        &mut cache,
                        &mut scratch,
                    )
                })
                .collect()
        })
        .collect();
    let mut cache = AutoHintCache::new(&outlines);
    let mut scratch = Scratch::default();
    for round in 0..2 {
        for (i, &glyph) in glyphs.iter().enumerate() {
            for step in 0..keys.len() {
                let k = (i + step + round) % keys.len();
                let (ppem, target, ixh) = keys[k];
                let got = load(
                    &outlines,
                    glyph,
                    ppem,
                    target,
                    &properties(ixh),
                    &mut cache,
                    &mut scratch,
                );
                assert_eq!(got, alone[k][i], "{path}: glyph {glyph} key {:?}", keys[k]);
            }
        }
    }
    (0..glyphs.len()).any(|i| alone.iter().any(|per_key| per_key[i] != alone[0][i]))
}

fn roboto_glyphs() -> Vec<u32> {
    (0..3359).step_by(53).collect()
}

#[test]
fn adr0167_i2_alternating_ppems_and_targets_match_each_alone() {
    let keys = [
        (12, HintTarget::Normal, 0),
        (16, HintTarget::Light, 0),
        (12, HintTarget::Light, 0),
        (16, HintTarget::Normal, 0),
        (16, HintTarget::Mono, 0),
        (16, HintTarget::VerticalLcd, 0),
    ];
    assert!(check_switching_keys(ROBOTO, &roboto_glyphs(), &keys));
    assert!(check_switching_keys(
        MIXED,
        &(0..118).collect::<Vec<_>>(),
        &keys
    ));
}

#[test]
fn adr0167_i2_alternating_increase_x_height_matches_each_alone() {
    let keys: Vec<Key> = [6, 8, 9, 13]
        .into_iter()
        .flat_map(|ppem| {
            [
                (ppem, HintTarget::Normal, 0),
                (ppem, HintTarget::Normal, 20),
            ]
        })
        .collect();
    // Each ppem's two settings must give different outlines somewhere, or
    // the alternation would not test the key.
    for pair in keys.chunks(2) {
        assert!(
            check_switching_keys(ROBOTO, &roboto_glyphs(), pair),
            "{pair:?}"
        );
    }
    assert!(check_switching_keys(ROBOTO, &roboto_glyphs(), &keys));
}

#[test]
fn adr0167_i2_more_keys_than_slots_match_each_alone() {
    let keys: Vec<Key> = (8..=40)
        .flat_map(|ppem| {
            [
                (ppem, HintTarget::Normal, 0),
                (ppem, HintTarget::Light, 0),
                (ppem, HintTarget::Normal, 40),
            ]
        })
        .collect();
    let glyphs: Vec<u32> = (0..3359).step_by(331).collect();
    assert!(check_switching_keys(ROBOTO, &glyphs, &keys));
    assert!(check_switching_keys(
        MIXED,
        &(0..118).step_by(7).collect::<Vec<_>>(),
        &keys
    ));
}
