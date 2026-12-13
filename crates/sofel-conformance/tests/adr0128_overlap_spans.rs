//! Root ADR 0128 I2 and A2: the 4x4 supersampled (overlap) rasterization
//! gives the same origin, size and pixels after the span accumulation of
//! `add_samples` is split into partial ends and a full middle.
//!
//! The expected hashes come from this same file run against the code
//! before the change (the per-pixel loop of `add_samples`).

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_conformance::paths;
use sofel_font::Font;
use sofel_geom::{Pen, Point};
use sofel_glyph_render as glyph;
use sofel_outline::{Outlines, Scratch};
use sofel_raster::{FillRule, Rasterizer, RenderOptions};
use sofel_read::GlyphId;

struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn eat(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}

/// The hash of every glyph of `path` rendered at the four sizes.
fn font_hash(path: &str) -> u64 {
    let file = paths::testdata().join(path);
    paths::require(&file, "HarfBuzz test fonts").unwrap();
    let data = std::fs::read(file).unwrap();
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut h = Fnv::new();
    for ppem in [12, 24, 48, 96] {
        for g in 0..font.num_glyphs() {
            let r = glyph::render(&outlines, GlyphId(g), ppem, &mut scratch, &mut raster);
            h.eat(format!("{r:?}").as_bytes());
        }
    }
    h.0
}

#[test]
fn adr0128_i2_a2_real_fonts_keep_their_pixels() {
    let roboto = font_hash("harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf");
    let serif = font_hash("harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf");
    assert_eq!(
        (roboto, serif),
        (0x8205_6039_6bb3_5083, 0x0aaa_2e1d_24f5_7a02),
        "{roboto:#018x} {serif:#018x}"
    );
}

fn p(x: i32, y: i32) -> Point {
    Point { x, y }
}

fn rect(raster: &mut Rasterizer, x0: i32, y0: i32, x1: i32, y1: i32) {
    raster.move_to(p(x0, y0));
    raster.line_to(p(x1, y0));
    raster.line_to(p(x1, y1));
    raster.line_to(p(x0, y1));
    raster.close();
}

#[test]
fn adr0128_i2_boundary_outlines_keep_their_pixels() {
    // In 26.6 units: two overlapping rectangles, one narrower than a
    // supersample, rectangles that start at every quarter pixel, and an
    // outline left of and below the origin.
    let shapes: Vec<Vec<(i32, i32, i32, i32)>> = vec![
        vec![(0, 0, 640, 320), (320, 160, 960, 640)],
        vec![(100, 0, 105, 400)],
        (0..8)
            .map(|i| (i * 16 + 3, i * 70, 700 + i * 16, i * 70 + 60))
            .collect(),
        vec![(-500, -300, -20, 200), (-260, -100, 300, 50)],
        vec![(0, 0, 64 * 900, 64)],
    ];
    let mut raster = Rasterizer::new();
    let mut h = Fnv::new();
    for shape in &shapes {
        for fill in [FillRule::NonZero, FillRule::EvenOdd] {
            raster.clear();
            for &(x0, y0, x1, y1) in shape {
                rect(&mut raster, x0, y0, x1, y1);
            }
            let r = raster.render(RenderOptions {
                fill,
                overlap: true,
                ppem: None,
            });
            h.eat(format!("{r:?}").as_bytes());
        }
    }
    assert_eq!(h.0, 0x26d3_cd33_6c12_e6cc, "{:#018x}", h.0);
}
