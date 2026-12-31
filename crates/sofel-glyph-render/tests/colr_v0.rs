#![allow(clippy::unwrap_used)]

use sofel_color::{PaintOptions, Palette};
use sofel_font::{Font, geom::Color, read::GlyphId};
use sofel_glyph_render::{
    ColorGlyph, ColorScratch, color_layers, render, render_color_with, render_colr_v0,
};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::{BgraImage, Rasterizer, blend_layer};

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{Buf, Pt};

fn fixture(base_layers: Option<u16>, layers: &[(u16, u16)], broken: &[u8]) -> Vec<u8> {
    let cpal = Buf::new()
        .u16(0)
        .u16(2)
        .u16(1)
        .u16(1)
        .u32(14)
        .u16(0)
        .bytes(&[30, 20, 10, 255])
        .done();
    let mut tables = vec![(b"CPAL", cpal)];
    if let Some(count) = base_layers {
        let mut colr = Buf::new()
            .u16(0)
            .u16(1)
            .u32(14)
            .u32(20)
            .u16(u16::try_from(layers.len()).unwrap())
            .u16(0)
            .u16(0)
            .u16(count);
        for &(glyph, color) in layers {
            colr = colr.u16(glyph).u16(color);
        }
        tables.push((b"COLR", colr.done()));
    }
    let left = &[Pt::On(-150, 0), Pt::On(300, 0), Pt::On(100, 450)];
    let right = &[Pt::On(100, 0), Pt::On(500, 0), Pt::On(300, 350)];
    build::glyph_font_with(
        &[
            build::simple_glyph(&[left], false, &[]),
            build::simple_glyph(&[right], false, &[]),
            broken.to_vec(),
        ],
        true,
        false,
        tables,
    )
}

#[test]
fn adr0130_i1_layer_prefix_honors_the_range_and_record_order() {
    for (count, layers, expected) in [
        (None, &[][..], &[][..]),
        (Some(0), &[(1, 0)][..], &[][..]),
        (Some(2), &[(1, 0)][..], &[][..]),
        (
            Some(2),
            &[(1, 0), (0, u16::MAX)][..],
            &[(1, Some(0)), (0, None)][..],
        ),
        (
            Some(3),
            &[(1, 0), (3, 0), (0, u16::MAX)][..],
            &[(1, Some(0))][..],
        ),
        (
            Some(3),
            &[(1, 0), (0, 2), (0, u16::MAX)][..],
            &[(1, Some(0))][..],
        ),
    ] {
        let data = fixture(count, layers, &[]);
        let font = Font::new(&data, 0).unwrap();
        assert_eq!(color_layers(&font, 0), expected);
    }
}

#[test]
fn adr0130_i1_i3_short_palettes_and_foreground_keep_layer_colors() {
    let data = fixture(Some(3), &[(1, 0), (0, 1), (1, u16::MAX)], &[]);
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new((&font).into());
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let foreground = Color::new(80, 120, 60, 128);
    let custom = [Color::new(250, 100, 25, 220)];
    for (palette, first) in [
        (Palette::Font(0), [30, 20, 10, 255]),
        (Palette::Font(1), [30, 20, 10, 255]),
        (Palette::Custom(&custom), [25, 100, 250, 220]),
    ] {
        let mut image = BgraImage::default();
        let mut expected = BgraImage::default();
        for (glyph, bgra) in [(1, first), (0, [0, 0, 0, 0]), (1, [60, 120, 80, 128])] {
            let bitmap = render(&outlines, GlyphId(glyph), 12, &mut scratch, &mut raster).unwrap();
            blend_layer(&mut expected, &bitmap, bgra);
        }
        let options = PaintOptions {
            palette,
            foreground,
            ..PaintOptions::default()
        };
        assert_eq!(
            render_colr_v0(
                &outlines,
                GlyphId(0),
                12,
                &options,
                &mut scratch,
                &mut raster,
                &mut image
            ),
            Ok(ColorGlyph::Color)
        );
        assert_eq!(image, expected);
    }
}

#[test]
fn adr0130_i2_a2_gray_placement_pixels_and_errors_keep_original_results() {
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut original_scratch = Scratch::default();
    let mut original_raster = Rasterizer::new();
    let options = PaintOptions::default();
    for (count, layers) in [
        (None, &[][..]),
        (Some(2), &[(1, 0)][..]),
        (Some(2), &[(1, 0), (2, 0)][..]),
    ] {
        let data = fixture(count, layers, &[0, 1]);
        let font = Font::new(&data, 0).unwrap();
        let outlines = Outlines::new((&font).into());
        assert!(render(&outlines, GlyphId(2), 12, &mut scratch, &mut raster).is_err());
        let mut image = BgraImage {
            pixels: vec![255; 4],
            ..BgraImage::default()
        };
        for glyph in [GlyphId(0), GlyphId(2)] {
            let expected = render(
                &outlines,
                glyph,
                12,
                &mut original_scratch,
                &mut original_raster,
            )
            .map(ColorGlyph::Gray);
            let actual = render_colr_v0(
                &outlines,
                glyph,
                12,
                &options,
                &mut scratch,
                &mut raster,
                &mut image,
            );
            assert_eq!(actual, expected);
            assert_eq!(image, BgraImage::default());
        }
    }
}

#[test]
fn adr0430_i3_render_color_with_matches_colr_v0_and_enforces_base_load() {
    // Valid base outline + COLRv0 layers: render_color_with reuses ColorTables and matches render_colr_v0.
    let cpal = Buf::new()
        .u16(0)
        .u16(1)
        .u16(1)
        .u16(1)
        .u32(14)
        .u16(0)
        .bytes(&[30, 20, 10, 255])
        .done();
    let colr = Buf::new()
        .u16(0)
        .u16(1)
        .u32(14)
        .u32(20)
        .u16(1)
        .u16(0)
        .u16(0)
        .u16(1)
        .u16(1)
        .u16(0)
        .done();
    let base = &[Pt::On(0, 0), Pt::On(300, 0), Pt::On(150, 300)];
    let layer = &[Pt::On(0, 0), Pt::On(400, 0), Pt::On(200, 400)];
    let valid_data = build::glyph_font_with(
        &[
            build::simple_glyph(&[base], false, &[]),
            build::simple_glyph(&[layer], false, &[]),
        ],
        true,
        false,
        vec![(b"CPAL", cpal.clone()), (b"COLR", colr.clone())],
    );
    let font = Font::new(&valid_data, 0).unwrap();
    let outlines = Outlines::new((&font).into());
    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();
    let mut image_with = BgraImage::default();
    let mut image_v0 = BgraImage::default();
    let options = PaintOptions::default();

    assert_eq!(
        render_color_with(
            &outlines,
            GlyphId(0),
            12,
            &options,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut image_with,
        ),
        Ok(ColorGlyph::Color)
    );
    assert_eq!(
        render_colr_v0(
            &outlines,
            GlyphId(0),
            12,
            &options,
            &mut scratch,
            &mut raster,
            &mut image_v0,
        ),
        Ok(ColorGlyph::Color)
    );
    let mut expected = BgraImage::default();
    let bitmap = render(&outlines, GlyphId(1), 12, &mut scratch, &mut raster).unwrap();
    blend_layer(&mut expected, &bitmap, [30, 20, 10, 255]);
    assert_eq!(image_with, expected);
    assert_eq!(image_v0, expected);

    // ADR 0055 I3: corrupt base outline must return Err and clear image even when COLRv0 layers exist.
    let broken_data = build::glyph_font_with(
        &[vec![0, 1], build::simple_glyph(&[layer], false, &[])],
        true,
        false,
        vec![(b"CPAL", cpal), (b"COLR", colr)],
    );
    let broken_font = Font::new(&broken_data, 0).unwrap();
    let broken_outlines = Outlines::new((&broken_font).into());
    image_v0 = BgraImage {
        pixels: vec![55; 4],
        width: 1,
        rows: 1,
        ..Default::default()
    };
    assert!(
        render_colr_v0(
            &broken_outlines,
            GlyphId(0),
            12,
            &options,
            &mut scratch,
            &mut raster,
            &mut image_v0,
        )
        .is_err()
    );
    assert!(image_v0.pixels.is_empty());
}

#[test]
fn adr0439_i3_colr_v0_preserves_adr0055_and_palette_lookup() {
    let cpal = Buf::new()
        .u16(0)
        .u16(2)
        .u16(2)
        .u16(3)
        .u32(16)
        .u16(0)
        .u16(1)
        .bytes(&[10, 20, 30, 255, 40, 50, 60, 200, 70, 80, 90, 255])
        .done();
    let colr = Buf::new()
        .u16(0)
        .u16(1)
        .u32(14)
        .u32(20)
        .u16(2)
        .u16(0)
        .u16(0)
        .u16(2)
        .u16(1)
        .u16(0)
        .u16(1)
        .u16(1)
        .done();
    let layer = &[Pt::On(0, 0), Pt::On(400, 0), Pt::On(200, 400)];
    let broken_data = build::glyph_font_with(
        &[vec![0, 1], build::simple_glyph(&[layer], false, &[])],
        true,
        false,
        vec![(b"CPAL", cpal.clone()), (b"COLR", colr.clone())],
    );
    let broken_font = Font::new(&broken_data, 0).unwrap();
    let broken_outlines = Outlines::new((&broken_font).into());
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut image = BgraImage::default();
    assert!(
        render_colr_v0(
            &broken_outlines,
            GlyphId(0),
            12,
            &PaintOptions::default(),
            &mut scratch,
            &mut raster,
            &mut image,
        )
        .is_err()
    );

    let ok_data = build::glyph_font_with(
        &[
            build::simple_glyph(&[layer], false, &[]),
            build::simple_glyph(&[layer], false, &[]),
        ],
        true,
        false,
        vec![(b"CPAL", cpal), (b"COLR", colr)],
    );
    let ok_font = Font::new(&ok_data, 0).unwrap();
    let ok_outlines = Outlines::new((&ok_font).into());
    let custom = [Color::new(5, 15, 25, 255)];
    for (palette, colors) in [
        (Palette::Font(1), ([40, 50, 60, 200], [70, 80, 90, 255])),
        (Palette::Font(9), ([10, 20, 30, 255], [40, 50, 60, 200])),
        (Palette::Custom(&custom), ([25, 15, 5, 255], [0, 0, 0, 0])),
    ] {
        let opts = PaintOptions {
            palette,
            ..PaintOptions::default()
        };
        assert_eq!(
            render_colr_v0(
                &ok_outlines,
                GlyphId(0),
                12,
                &opts,
                &mut scratch,
                &mut raster,
                &mut image,
            ),
            Ok(ColorGlyph::Color)
        );
        let mut expected = BgraImage::default();
        let bm = render(&ok_outlines, GlyphId(1), 12, &mut scratch, &mut raster).unwrap();
        blend_layer(&mut expected, &bm, colors.0);
        blend_layer(&mut expected, &bm, colors.1);
        assert_eq!(image, expected);
    }

    // Empty loaded outline fast return produces an empty bitmap without touching raster pixels.
    let mut empty_scratch = Scratch::default();
    let empty_bm = sofel_glyph_render::render_loaded(
        sofel_outline::OutlineInfo::default(),
        12,
        &mut empty_scratch,
        &mut raster,
    )
    .unwrap();
    assert_eq!(empty_bm.width, 0);
    assert_eq!(empty_bm.rows, 0);
    assert!(empty_bm.pixels.is_empty());
}
