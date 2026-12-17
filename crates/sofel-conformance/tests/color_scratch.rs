//! One color work area carried across fonts and glyphs (sofel ADR 0165).
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]
use sofel_color::PaintOptions;
use sofel_conformance::paths;
use sofel_font::Font;
use sofel_glyph_render::{ColorGlyph, ColorScratch, RenderError, render_color, render_color_with};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::{BgraImage, Rasterizer};
use sofel_read::GlyphId;
use sofel_read::colr::{Colr, TAG as COLR};

/// What one call drew: the kind, the box and the pixels, or the error.
#[derive(Debug, PartialEq, Eq)]
enum Shot {
    Color(i32, i32, u32, u32, Vec<u8>),
    Gray(i32, i32, u32, u32, Vec<u8>),
    Error(RenderError),
}

fn shot(result: Result<ColorGlyph<'_>, RenderError>, image: &BgraImage) -> Shot {
    match result {
        Ok(ColorGlyph::Color) => Shot::Color(
            image.left,
            image.top,
            image.width,
            image.rows,
            image.pixels.clone(),
        ),
        Ok(ColorGlyph::Gray(b)) => Shot::Gray(b.left, b.top, b.width, b.rows, b.pixels.to_vec()),
        Err(e) => Shot::Error(e),
    }
}

fn fresh(font: &Font<'_>, glyph: u32, ppem: u16) -> Shot {
    let mut image = BgraImage::default();
    let mut raster = Rasterizer::new();
    let result = render_color(
        &Outlines::new(font.default_instance()),
        GlyphId(glyph),
        ppem,
        &PaintOptions::default(),
        &mut Scratch::default(),
        &mut raster,
        &mut image,
    );
    shot(result, &image)
}

struct Shared {
    color: ColorScratch,
    scratch: Scratch,
    raster: Rasterizer,
    image: BgraImage,
}

impl Shared {
    fn new() -> Self {
        Self {
            color: ColorScratch::default(),
            scratch: Scratch::default(),
            raster: Rasterizer::new(),
            image: BgraImage::default(),
        }
    }
    fn draw(&mut self, font: &Font<'_>, glyph: u32, ppem: u16) -> Shot {
        let result = render_color_with(
            &Outlines::new(font.default_instance()),
            GlyphId(glyph),
            ppem,
            &PaintOptions::default(),
            &mut self.scratch,
            &mut self.color,
            &mut self.raster,
            &mut self.image,
        );
        shot(result, &self.image)
    }
}

const FONTS: [&str; 5] = [
    "harfbuzz/test/api/fonts/test_glyphs-glyf_colr_1.ttf",
    "harfbuzz/test/subset/data/fonts/NotoColorEmoji.subset.ttf",
    "extra-fonts/fonts/color-sbix.ttf",
    "harfbuzz/test/api/fonts/chromacheck-svg.ttf",
    "harfbuzz/test/fuzzing/fonts/noto_handwriting-glyf_colr_1.ttf",
];

#[test]
fn adr0165_i1_shared_work_area_matches_fresh_across_formats() {
    let data: Vec<Vec<u8>> = FONTS
        .iter()
        .map(|p| std::fs::read(paths::testdata().join(p)).unwrap())
        .collect();
    let fonts: Vec<Font<'_>> = data.iter().map(|b| Font::new(b, 0).unwrap()).collect();
    let most = fonts.iter().map(Font::num_glyphs).max().unwrap().min(80);
    let mut shared = Shared::new();
    let mut colors = 0usize;
    // Interleave the fonts glyph by glyph, twice, at two sizes.
    for ppem in [31u16, 64] {
        for _ in 0..2 {
            for glyph in 0..most {
                for (font, path) in fonts.iter().zip(FONTS) {
                    if glyph >= font.num_glyphs() {
                        continue;
                    }
                    let expected = fresh(font, glyph, ppem);
                    colors += usize::from(matches!(expected, Shot::Color(..)));
                    assert_eq!(
                        shared.draw(font, glyph, ppem),
                        expected,
                        "{path} glyph {glyph} at {ppem}"
                    );
                }
            }
        }
    }
    assert!(colors > 100, "only {colors} color images");
}

/// The first byte of `bytes`' COLR table that, set to 0xff, makes
/// HarfBuzz drop the version 1 lists while the table still opens.
fn breaking_byte(bytes: &[u8]) -> usize {
    let font = Font::new(bytes, 0).unwrap();
    let table = font.table(COLR).unwrap();
    let start = table.as_ptr() as usize - bytes.as_ptr() as usize;
    let len = table.len();
    let mut copy = bytes[start..start + len].to_vec();
    (0..len)
        .find(|&i| {
            let old = copy[i];
            copy[i] = 0xff;
            let broken = Colr::new(&copy)
                .is_ok_and(|c| c.version() >= 1 && c.num_base_glyph_paints() > 0 && !c.v1_fits());
            copy[i] = old;
            broken
        })
        .map(|i| start + i)
        .unwrap()
}

#[test]
fn adr0165_i2_checks_are_keyed_by_table_and_dropped_by_clear() {
    let good = std::fs::read(paths::testdata().join(FONTS[0])).unwrap();
    let at = breaking_byte(&good);
    let mut buffer = good.clone();
    buffer[at] = 0xff;
    let good_font = Font::new(&good, 0).unwrap();
    let n = good_font.num_glyphs().min(40);
    let expected_good: Vec<Shot> = (0..n).map(|g| fresh(&good_font, g, 40)).collect();
    let expected_broken: Vec<Shot> = {
        let broken = Font::new(&buffer, 0).unwrap();
        (0..n).map(|g| fresh(&broken, g, 40)).collect()
    };
    assert_ne!(
        expected_good, expected_broken,
        "the corruption changes nothing"
    );

    let mut shared = Shared::new();
    // A broken table after a correct one, and back, by glyph.
    {
        let broken = Font::new(&buffer, 0).unwrap();
        for g in 0..n {
            assert_eq!(shared.draw(&good_font, g, 40), expected_good[g as usize]);
            assert_eq!(shared.draw(&broken, g, 40), expected_broken[g as usize]);
        }
        for g in 0..n {
            assert_eq!(shared.draw(&broken, g, 40), expected_broken[g as usize]);
        }
    }
    // The same address and length now hold the correct table: after
    // clear, the old result is not used.
    buffer[at] = good[at];
    let restored = Font::new(&buffer, 0).unwrap();
    shared.color.clear();
    for g in 0..n {
        assert_eq!(shared.draw(&restored, g, 40), expected_good[g as usize]);
    }
    // The same table before and after clear.
    for g in 0..n {
        assert_eq!(shared.draw(&good_font, g, 40), expected_good[g as usize]);
        shared.color.clear();
        assert_eq!(shared.draw(&good_font, g, 40), expected_good[g as usize]);
    }
}

#[test]
fn adr0165_a3_work_areas_are_send_and_sync() {
    fn check<T: Send + Sync + Default>() -> T {
        T::default()
    }
    let _: ColorScratch = check();
    let _: sofel_png::Scratch = check();
    let _: sofel_png::Image = check();
    let _: sofel_raster::MaskCells = check();
    let _: sofel_color::Scratch = check();
}

#[test]
fn adr0241_i1_i2_i3_bitmap_color_glyphs_match_fresh_at_32_and_96() {
    let bitmap_fonts = [
        "harfbuzz/test/subset/data/fonts/NotoColorEmoji.subset.ttf",
        "extra-fonts/fonts/color-sbix.ttf",
        "harfbuzz/test/fuzzing/fonts/noto_handwriting-sbix.ttf",
    ];
    let data: Vec<Vec<u8>> = bitmap_fonts
        .iter()
        .map(|p| std::fs::read(paths::testdata().join(p)).unwrap())
        .collect();
    let fonts: Vec<Font<'_>> = data.iter().map(|b| Font::new(b, 0).unwrap()).collect();
    let mut shared = Shared::new();
    let mut rendered_color = 0usize;
    for ppem in [32u16, 96] {
        for (font, path) in fonts.iter().zip(bitmap_fonts) {
            for glyph in 0..font.num_glyphs() {
                let expected = fresh(font, glyph, ppem);
                rendered_color += usize::from(matches!(expected, Shot::Color(..)));
                assert_eq!(
                    shared.draw(font, glyph, ppem),
                    expected,
                    "{path} glyph {glyph} at {ppem}"
                );
            }
        }
    }
    assert!(rendered_color >= 20, "only {rendered_color} color glyphs");
}
