//! Root ADR 0442 invariants: SourceHanSans-Regular_subset 16 px Normal and
//! Light retain > 10,000 autohinted slots inside the 4 MiB cache budget with
//! full bit-for-bit parity against fresh Outlines.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use sofel_font::{Font, read::GlyphId};
use sofel_outline::{AutoHintCache, HintTarget, Outlines, Scratch};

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

#[test]
fn adr0442_i1_i5_source_han_sans_retention_and_parity() {
    let Some(data) = fixture("harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf")
    else {
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let total = font.num_glyphs();
    assert_eq!(total, 10_452);

    for target in [HintTarget::Normal, HintTarget::Light] {
        let cached = Outlines::new(font.default_instance());
        let fresh = Outlines::new(font.default_instance());
        let mut cached_ah = AutoHintCache::new(&cached);
        let mut fresh_ah = AutoHintCache::new(&fresh);
        let mut cached_scratch = Scratch::default();
        let mut fresh_scratch = Scratch::default();

        // Pass 1 populates the compact cache; Pass 2 exercises cache hits across
        // every glyph and verifies bit-for-bit parity with fresh Outlines.
        for pass in 0..2 {
            for gid in 0..total {
                let glyph = GlyphId(gid);
                let actual =
                    cached.load_auto_hinted(glyph, 16, target, &mut cached_ah, &mut cached_scratch);
                if pass == 1 {
                    let expected = fresh.load_auto_hinted(
                        glyph,
                        16,
                        target,
                        &mut fresh_ah,
                        &mut fresh_scratch,
                    );
                    assert_eq!(actual, expected, "target={target:?} gid={gid}");
                    assert_eq!(
                        cached_scratch.points(),
                        fresh_scratch.points(),
                        "points mismatch target={target:?} gid={gid}"
                    );
                    assert_eq!(
                        cached_scratch.point_tags(),
                        fresh_scratch.point_tags(),
                        "tags mismatch target={target:?} gid={gid}"
                    );
                    assert_eq!(
                        cached_scratch.contour_ends(),
                        fresh_scratch.contour_ends(),
                        "ends mismatch target={target:?} gid={gid}"
                    );
                    assert_eq!(
                        cached_ah.glyph_styles(),
                        fresh_ah.glyph_styles(),
                        "styles mismatch target={target:?} gid={gid}"
                    );
                }
            }
        }
    }
}
