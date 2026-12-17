use std::fs;
use std::path::Path;

use sofel_bitmap::{draw_bitmap, strikes};
use sofel_color::{
    ColorFormats, PaintCommand, PaintOptions, Painted, Recording, Scratch as ColorScratchRaw,
    color_formats, glyph_color_format, glyph_extents as color_glyph_extents, layers, paint,
    paint_recording, palette_colors,
};
use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_glyph_render::{
    ColorGlyph, ColorScratch, color_layers, render as render_glyph, render_color,
    render_color_with, render_colr_v0,
};
use sofel_outline::{Outlines, Scale, Scratch};
use sofel_raster::{
    BgraImage, Bitmap, FillRule, PixelBox, Rasterizer, RenderOptions, blend_layer, pixel_box,
};

use super::Case;
use crate::bench_util::leak_td;

pub fn register(td: &Path, cases: &mut Vec<Case>) {
    register_colrv0(td, cases);
    register_colrv1_bitmap(td, cases);
    register_overlap_raster(td, cases);
}

fn register_colrv0(td: &Path, cases: &mut Vec<Case>) {
    let rel = "harfbuzz/test/subset/data/fonts/TwemojiMozilla.subset.ttf";
    let bytes = fs::read(td.join(rel)).unwrap();
    let n = Font::new(&bytes, 0).unwrap().num_glyphs();
    drop(bytes);
    let td_buf = td.to_path_buf();

    cases.push(Case {
        name: "color/twemoji/stage_layers_vec_and_palette".into(),
        category: "color_raster",
        unit_desc: "glyphs",
        units_per_iter: u64::from(n),
        init: {
            let td = td_buf.clone();
            Box::new(move || {
                let bytes = leak_td(&td, rel);
                let font = Font::new(bytes, 0).unwrap();
                Box::new(move || {
                    let pal = palette_colors(&font, 0);
                    let mut acc = pal.count() as u64;
                    for g in 0..n {
                        acc = acc.wrapping_add(color_layers(&font, g).len() as u64);
                    }
                    acc
                })
            })
        },
    });

    cases.push(Case {
        name: "color/twemoji/stage_layers_iter_and_palette".into(),
        category: "color_raster",
        unit_desc: "glyphs",
        units_per_iter: u64::from(n),
        init: {
            let td = td_buf.clone();
            Box::new(move || {
                let bytes = leak_td(&td, rel);
                let font = Font::new(bytes, 0).unwrap();
                Box::new(move || {
                    let pal = palette_colors(&font, 0);
                    let mut acc = pal.count() as u64;
                    for g in 0..n {
                        for (lg, entry) in layers(&font, g) {
                            acc = acc
                                .wrapping_add(u64::from(lg))
                                .wrapping_add(u64::from(entry.unwrap_or(0)));
                        }
                    }
                    acc
                })
            })
        },
    });

    for ppem in [12u16, 24, 48] {
        cases.push(Case {
            name: format!("color/twemoji/full_{ppem}px"),
            category: "color_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let options: &'static PaintOptions<'static> =
                        Box::leak(Box::new(PaintOptions::default()));
                    let mut scratch = Scratch::default();
                    let mut raster = Rasterizer::new();
                    let mut image = BgraImage::default();
                    for g in 0..n {
                        let _ = render_colr_v0(
                            outlines,
                            GlyphId(g),
                            ppem,
                            options,
                            &mut scratch,
                            &mut raster,
                            &mut image,
                        );
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for g in 0..n {
                            match render_colr_v0(
                                outlines,
                                GlyphId(g),
                                ppem,
                                options,
                                &mut scratch,
                                &mut raster,
                                &mut image,
                            ) {
                                Ok(ColorGlyph::Gray(bm)) => {
                                    sum = sum.wrapping_add(
                                        bm.pixels.iter().map(|&v| u64::from(v)).sum::<u64>(),
                                    );
                                }
                                Ok(ColorGlyph::Color) => {
                                    sum = sum.wrapping_add(
                                        image.pixels.iter().map(|&v| u64::from(v)).sum::<u64>(),
                                    );
                                }
                                Err(_) => {}
                            }
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("color/twemoji/stage_base_outline_load_{ppem}px"),
            category: "color_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let scale = Scale::pixels(&font, ppem, ppem);
                    let mut scratch = Scratch::default();
                    for g in 0..n {
                        let _ = outlines.load(GlyphId(g), scale, &mut scratch);
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for g in 0..n {
                            if let Ok(info) = outlines.load(GlyphId(g), scale, &mut scratch) {
                                sum = sum.wrapping_add(info.cbox.x_max as u64);
                            }
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("color/twemoji/stage_layer_outlines_{ppem}px"),
            category: "color_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let scale = Scale::pixels(&font, ppem, ppem);
                    let all_layers: Vec<Vec<u32>> = (0..n)
                        .map(|g| color_layers(&font, g).into_iter().map(|(lg, _)| lg).collect())
                        .collect();
                    let all_layers: &'static [Vec<u32>] = Box::leak(all_layers.into_boxed_slice());
                    let mut scratch = Scratch::default();
                    for g in 0..n {
                        let _ = outlines.load(GlyphId(g), scale, &mut scratch);
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for (g, ls) in all_layers.iter().enumerate() {
                            if ls.is_empty() {
                                if let Ok(info) =
                                    outlines.load(GlyphId(g as u32), scale, &mut scratch)
                                {
                                    sum = sum.wrapping_add(info.cbox.x_max as u64);
                                }
                            } else {
                                for &lg in ls {
                                    if let Ok(info) =
                                        outlines.load(GlyphId(lg), scale, &mut scratch)
                                    {
                                        sum = sum.wrapping_add(info.cbox.x_max as u64);
                                    }
                                }
                            }
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("color/twemoji/stage_layer_raster_no_blend_{ppem}px"),
            category: "color_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let all_layers: Vec<Vec<u32>> = (0..n)
                        .map(|g| color_layers(&font, g).into_iter().map(|(lg, _)| lg).collect())
                        .collect();
                    let all_layers: &'static [Vec<u32>] = Box::leak(all_layers.into_boxed_slice());
                    let mut scratch = Scratch::default();
                    let mut raster = Rasterizer::new();
                    for g in 0..n {
                        let _ = render_glyph(outlines, GlyphId(g), ppem, &mut scratch, &mut raster);
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for (g, ls) in all_layers.iter().enumerate() {
                            if ls.is_empty() {
                                if let Ok(bm) = render_glyph(
                                    outlines,
                                    GlyphId(g as u32),
                                    ppem,
                                    &mut scratch,
                                    &mut raster,
                                ) {
                                    sum = sum.wrapping_add(bm.pixels.len() as u64);
                                }
                            } else {
                                for &lg in ls {
                                    if let Ok(bm) = render_glyph(
                                        outlines,
                                        GlyphId(lg),
                                        ppem,
                                        &mut scratch,
                                        &mut raster,
                                    ) {
                                        sum = sum.wrapping_add(bm.pixels.len() as u64);
                                    }
                                }
                            }
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("color/twemoji/stage_blend_only_{ppem}px"),
            category: "color_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    struct PreBm {
                        left: i32,
                        top: i32,
                        width: u32,
                        rows: u32,
                        pixels: Vec<u8>,
                        color: [u8; 4],
                    }
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let options = PaintOptions::default();
                    let pal: Vec<_> = palette_colors(&font, 0).collect();
                    let mut scratch = Scratch::default();
                    let mut raster = Rasterizer::new();
                    let pre_glyphs: Vec<Vec<PreBm>> = (0..n)
                        .map(|g| {
                            color_layers(&font, g)
                                .into_iter()
                                .filter_map(|(lg, entry)| {
                                    let c = entry
                                        .and_then(|e| pal.get(usize::from(e)).copied())
                                        .unwrap_or(options.foreground);
                                    let bm = render_glyph(
                                        outlines,
                                        GlyphId(lg),
                                        ppem,
                                        &mut scratch,
                                        &mut raster,
                                    )
                                    .ok()?;
                                    Some(PreBm {
                                        left: bm.left,
                                        top: bm.top,
                                        width: bm.width,
                                        rows: bm.rows,
                                        pixels: bm.pixels.to_vec(),
                                        color: [c.b, c.g, c.r, c.a],
                                    })
                                })
                                .collect()
                        })
                        .collect();
                    let pre_glyphs: &'static [Vec<PreBm>] =
                        Box::leak(pre_glyphs.into_boxed_slice());
                    let mut image = BgraImage::default();
                    for ls in pre_glyphs {
                        image.clear();
                        for l in ls {
                            let bm = Bitmap {
                                left: l.left,
                                top: l.top,
                                width: l.width,
                                rows: l.rows,
                                pixels: &l.pixels,
                            };
                            blend_layer(&mut image, &bm, l.color);
                        }
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for ls in pre_glyphs {
                            image.clear();
                            for l in ls {
                                let bm = Bitmap {
                                    left: l.left,
                                    top: l.top,
                                    width: l.width,
                                    rows: l.rows,
                                    pixels: &l.pixels,
                                };
                                blend_layer(&mut image, &bm, l.color);
                            }
                            sum = sum.wrapping_add(image.pixels.len() as u64);
                        }
                        sum
                    })
                })
            },
        });
    }
}

fn register_colrv1_bitmap(td: &Path, cases: &mut Vec<Case>) {
    #[derive(Default)]
    struct CountPainter(u64);
    impl sofel_geom::Painter for CountPainter {
        fn push_transform(&mut self, _: sofel_geom::Transform) { self.0 += 1; }
        fn pop_transform(&mut self) { self.0 += 1; }
        fn push_clip_glyph(&mut self, _: u32) { self.0 += 1; }
        fn push_clip_rectangle(&mut self, _: sofel_geom::Rect) { self.0 += 1; }
        fn pop_clip(&mut self) { self.0 += 1; }
        fn fill(&mut self, _: &sofel_geom::Brush<'_>) { self.0 += 1; }
        fn fill_glyph(&mut self, _: u32, _: &sofel_geom::Solid) { self.0 += 1; }
        fn image(&mut self, image: &sofel_geom::Image<'_>) -> bool {
            self.0 += 1 + image.data.len() as u64;
            true
        }
        fn push_group(&mut self, _: sofel_geom::CompositeMode) { self.0 += 1; }
        fn pop_group(&mut self, _: sofel_geom::CompositeMode) { self.0 += 1; }
    }

    let fonts = [
        ("colrv1_test_glyphs", "harfbuzz/test/api/fonts/test_glyphs-glyf_colr_1.ttf"),
        ("colrv1_noto_hw", "harfbuzz/test/fuzzing/fonts/noto_handwriting-glyf_colr_1.ttf"),
        ("colrv1_noto_emoji", "extra-fonts/fonts/color-noto-colrv1.ttf"),
        ("cbdt_noto_subset", "harfbuzz/test/subset/data/fonts/NotoColorEmoji.subset.ttf"),
        ("cbdt_noto_full", "extra-fonts/fonts/color-noto-cbdt.ttf"),
        ("sbix_noto_hw", "harfbuzz/test/fuzzing/fonts/noto_handwriting-sbix.ttf"),
        ("sbix_extra", "extra-fonts/fonts/color-sbix.ttf"),
    ];

    let td_buf = td.to_path_buf();
    for (id, rel) in fonts {
        let p = td.join(rel);
        if !p.exists() {
            continue;
        }
        let bytes = fs::read(&p).unwrap();
        let font = Font::new(&bytes, 0).unwrap();
        let formats = color_formats(&font);
        let n = font.num_glyphs();
        let unit_count = if n > 1000 {
            (0..n)
                .filter(|&g| glyph_color_format(&font, g).is_some())
                .take(512)
                .count() as u64
        } else {
            u64::from(n)
        };
        drop(bytes);

        let select_glyphs = |f: &Font<'static>| -> &'static [u32] {
            let n = f.num_glyphs();
            let v: Vec<u32> = if n > 1000 {
                (0..n)
                    .filter(|&g| glyph_color_format(f, g).is_some())
                    .take(512)
                    .collect()
            } else {
                (0..n).collect()
            };
            Box::leak(v.into_boxed_slice())
        };

        if formats.has(ColorFormats::COLR_V1) {
            for variant in [
                "paint_reused_scratch",
                "paint_recording_reused",
                "paint_fresh_scratch",
                "extents_reused_scratch",
            ] {
                cases.push(Case {
                    name: format!("color/{id}/{variant}"),
                    category: "color_raster",
                    unit_desc: "glyphs",
                    units_per_iter: unit_count,
                    init: {
                        let td = td_buf.clone();
                        Box::new(move || {
                            let bytes = leak_td(&td, rel);
                            let font = Font::new(bytes, 0).unwrap();
                            let active = select_glyphs(&font);
                            let outlines: &'static Outlines<'static, 'static, 'static> =
                                Box::leak(Box::new(Outlines::new(font.default_instance())));
                            let options: &'static PaintOptions<'static> =
                                Box::leak(Box::new(PaintOptions::default()));
                            match variant {
                                "paint_reused_scratch" => {
                                    let mut sc = ColorScratchRaw::default();
                                    let mut painter = CountPainter::default();
                                    for &g in active {
                                        let _ = paint(&font, g, options, &mut sc, &mut painter);
                                    }
                                    Box::new(move || {
                                        let mut sum = 0u64;
                                        for &g in active {
                                            painter.0 = 0;
                                            if paint(&font, g, options, &mut sc, &mut painter)
                                                != Painted::None
                                            {
                                                sum = sum.wrapping_add(painter.0);
                                            }
                                        }
                                        sum
                                    })
                                }
                                "paint_recording_reused" => {
                                    let mut sc = ColorScratchRaw::default();
                                    let mut rec = Recording::new();
                                    for &g in active {
                                        rec.clear();
                                        paint_recording(&font, g, options, &mut sc, &mut rec);
                                    }
                                    Box::new(move || {
                                        let mut sum = 0u64;
                                        for &g in active {
                                            rec.clear();
                                            paint_recording(&font, g, options, &mut sc, &mut rec);
                                            sum = sum.wrapping_add(rec.commands().len() as u64);
                                        }
                                        sum
                                    })
                                }
                                "paint_fresh_scratch" => Box::new(move || {
                                    let mut sum = 0u64;
                                    let mut painter = CountPainter::default();
                                    for &g in active {
                                        let mut sc = ColorScratchRaw::default();
                                        painter.0 = 0;
                                        if paint(&font, g, options, &mut sc, &mut painter)
                                            != Painted::None
                                        {
                                            sum = sum.wrapping_add(painter.0);
                                        }
                                    }
                                    sum
                                }),
                                _ => {
                                    let mut sc = ColorScratchRaw::default();
                                    for &g in active {
                                        let _ = color_glyph_extents(outlines, g, &mut sc);
                                    }
                                    Box::new(move || {
                                        let mut sum = 0u64;
                                        for &g in active {
                                            if let Some(e) =
                                                color_glyph_extents(outlines, g, &mut sc)
                                            {
                                                sum = sum.wrapping_add(i64::from(e.width) as u64);
                                            }
                                        }
                                        sum
                                    })
                                }
                            }
                        })
                    },
                });
            }
        }

        if formats.has(ColorFormats::CBDT) || formats.has(ColorFormats::SBIX) {
            for ppem in [16u16, 109] {
                cases.push(Case {
                    name: format!("color/{id}/bitmap_data_{ppem}px"),
                    category: "color_raster",
                    unit_desc: "glyphs",
                    units_per_iter: unit_count,
                    init: {
                        let td = td_buf.clone();
                        Box::new(move || {
                            let bytes = leak_td(&td, rel);
                            let font = Font::new(bytes, 0).unwrap();
                            let active = select_glyphs(&font);
                            let mut sc = ColorScratchRaw::default();
                            let mut painter = CountPainter::default();
                            let opts = PaintOptions {
                                ppem,
                                ..PaintOptions::default()
                            };
                            Box::new(move || {
                                let mut sum = 0u64;
                                for &g in active {
                                    painter.0 = 0;
                                    if paint(&font, g, &opts, &mut sc, &mut painter)
                                        != Painted::None
                                    {
                                        sum = sum.wrapping_add(painter.0);
                                    }
                                }
                                sum
                            })
                        })
                    },
                });
            }

            cases.push(Case {
                name: format!("color/{id}/stage_png_decode_reused"),
                category: "color_raster",
                unit_desc: "pngs",
                units_per_iter: unit_count,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font = Font::new(bytes, 0).unwrap();
                        let active = select_glyphs(&font);
                        let mut png_blobs: Vec<&'static [u8]> = Vec::new();
                        let mut sc = ColorScratchRaw::default();
                        let mut rec = Recording::new();
                        let opts = PaintOptions {
                            ppem: 109,
                            ..PaintOptions::default()
                        };
                        for &g in active {
                            rec.clear();
                            paint_recording(&font, g, &opts, &mut sc, &mut rec);
                            for cmd in rec.commands() {
                                if let PaintCommand::Image(im) = cmd
                                    && im.format == sofel_geom::ImageFormat::Png
                                {
                                    png_blobs.push(im.data);
                                }
                            }
                        }
                        let png_blobs: &'static [&'static [u8]] =
                            Box::leak(png_blobs.into_boxed_slice());
                        let mut png_sc = sofel_png::Scratch::default();
                        let mut png_img = sofel_png::Image::default();
                        for &blob in png_blobs {
                            let _ = sofel_png::decode_for_paint_into(
                                blob,
                                4096 * 4096,
                                &mut png_sc,
                                &mut png_img,
                            );
                        }
                        Box::new(move || {
                            let mut sum = 0u64;
                            for &blob in png_blobs {
                                if sofel_png::decode_for_paint_into(
                                    blob,
                                    4096 * 4096,
                                    &mut png_sc,
                                    &mut png_img,
                                )
                                .is_ok()
                                {
                                    sum = sum.wrapping_add(png_img.bgra.len() as u64);
                                }
                            }
                            sum
                        })
                    })
                },
            });
        }

        for ppem in [32u16, 96] {
            cases.push(Case {
                name: format!("color/{id}/render_color_with_{ppem}px"),
                category: "color_raster",
                unit_desc: "glyphs",
                units_per_iter: unit_count,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font = Font::new(bytes, 0).unwrap();
                        let active = select_glyphs(&font);
                        let outlines: &'static Outlines<'static, 'static, 'static> =
                            Box::leak(Box::new(Outlines::new(font.default_instance())));
                        let options: &'static PaintOptions<'static> =
                            Box::leak(Box::new(PaintOptions::default()));
                        let mut scratch = Scratch::default();
                        let mut color = ColorScratch::default();
                        let mut raster = Rasterizer::new();
                        let mut image = BgraImage::default();
                        for &g in active {
                            let _ = render_color_with(
                                outlines,
                                GlyphId(g),
                                ppem,
                                options,
                                &mut scratch,
                                &mut color,
                                &mut raster,
                                &mut image,
                            );
                        }
                        Box::new(move || {
                            let mut sum = 0u64;
                            for &g in active {
                                match render_color_with(
                                    outlines,
                                    GlyphId(g),
                                    ppem,
                                    options,
                                    &mut scratch,
                                    &mut color,
                                    &mut raster,
                                    &mut image,
                                ) {
                                    Ok(ColorGlyph::Color) => {
                                        sum = sum.wrapping_add(
                                            image.pixels.iter().map(|&v| u64::from(v)).sum::<u64>(),
                                        );
                                    }
                                    Ok(ColorGlyph::Gray(bm)) => {
                                        sum = sum.wrapping_add(
                                            bm.pixels.iter().map(|&v| u64::from(v)).sum::<u64>(),
                                        );
                                    }
                                    Err(_) => {}
                                }
                            }
                            sum
                        })
                    })
                },
            });
        }

        cases.push(Case {
            name: format!("color/{id}/render_color_fresh_32px"),
            category: "color_raster",
            unit_desc: "glyphs",
            units_per_iter: unit_count,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let active = select_glyphs(&font);
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let options: &'static PaintOptions<'static> =
                        Box::leak(Box::new(PaintOptions::default()));
                    Box::new(move || {
                        let mut scratch = Scratch::default();
                        let mut raster = Rasterizer::new();
                        let mut image = BgraImage::default();
                        let mut sum = 0u64;
                        for &g in active {
                            if let Ok(ColorGlyph::Color) = render_color(
                                outlines,
                                GlyphId(g),
                                32,
                                options,
                                &mut scratch,
                                &mut raster,
                                &mut image,
                            ) {
                                sum = sum.wrapping_add(image.pixels.len() as u64);
                            }
                        }
                        sum
                    })
                })
            },
        });
    }

    // EBDT synthetic 200-glyph bitmap font
    cases.push(Case {
        name: "color/ebdt_200/draw_bitmap_16px".into(),
        category: "color_raster",
        unit_desc: "glyphs",
        units_per_iter: 201,
        init: Box::new(|| {
            let mut seed = 0x1234_5678u32;
            let mut data = vec![0, 2, 0, 0];
            let mut offsets = vec![0u32];
            let n_ebdt = 200u16;
            for _ in 0..n_ebdt {
                data.extend([16, 16, 0, 14, 17]);
                for _ in 0..256 {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    data.push((seed >> 24) as u8);
                }
                offsets.push(data.len() as u32 - 4);
            }
            let mut index = Vec::new();
            index.extend(1u16.to_be_bytes());
            index.extend(1u16.to_be_bytes());
            index.extend(4u32.to_be_bytes());
            for o in &offsets {
                index.extend(o.to_be_bytes());
            }
            let mut eblc = Vec::new();
            eblc.extend([0, 2, 0, 0, 0, 0, 0, 1]);
            eblc.extend((8 + 48u32).to_be_bytes());
            eblc.extend((8 + index.len() as u32).to_be_bytes());
            eblc.extend(1u32.to_be_bytes());
            eblc.extend(0u32.to_be_bytes());
            eblc.extend([14, 0xFE, 16, 1, 0, 0, 0, 0, 14, 0xFE, 0, 0]);
            eblc.extend([14, 0xFE, 16, 1, 0, 0, 0, 0, 14, 0xFE, 0, 0]);
            eblc.extend(1u16.to_be_bytes());
            eblc.extend(n_ebdt.to_be_bytes());
            eblc.extend([16, 16, 8, 1]);
            eblc.extend(1u16.to_be_bytes());
            eblc.extend(n_ebdt.to_be_bytes());
            eblc.extend(8u32.to_be_bytes());
            eblc.extend(index);
            let glyphs = u32::from(n_ebdt) + 1;
            let mut head = vec![0u8; 54];
            head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
            head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
            head[18..20].copy_from_slice(&1000u16.to_be_bytes());
            let mut maxp = vec![0, 0, 0x50, 0];
            maxp.extend((glyphs as u16).to_be_bytes());
            let mut hhea = vec![0u8; 36];
            hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
            hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
            let mut hmtx = vec![0x03, 0xE8, 0, 0];
            hmtx.extend(vec![0u8; 2 * (glyphs as usize - 1)]);
            let tables: [(&[u8; 4], Vec<u8>); 6] = [
                (b"EBDT", data),
                (b"EBLC", eblc),
                (b"head", head),
                (b"hhea", hhea),
                (b"hmtx", hmtx),
                (b"maxp", maxp),
            ];
            let mut out = Vec::new();
            out.extend(0x0001_0000u32.to_be_bytes());
            out.extend((tables.len() as u16).to_be_bytes());
            out.extend([0u8; 6]);
            let mut at = 12 + 16 * tables.len() as u32;
            let mut body = Vec::new();
            for (tag, t) in &tables {
                out.extend(*tag);
                out.extend(0u32.to_be_bytes());
                out.extend(at.to_be_bytes());
                out.extend((t.len() as u32).to_be_bytes());
                body.extend(t);
                while body.len() % 4 != 0 {
                    body.push(0);
                }
                at = 12 + 16 * tables.len() as u32 + body.len() as u32;
            }
            out.extend(body);
            let ebdt_bytes: &'static [u8] = Box::leak(out.into_boxed_slice());
            let ebdt_font = Font::new(ebdt_bytes, 0).unwrap();
            let strike: &'static _ = Box::leak(Box::new(strikes(&ebdt_font).next().unwrap()));
            let n = ebdt_font.num_glyphs();
            let mut buf = vec![0u8; 4096];
            Box::new(move || {
                let mut sum = 0u64;
                for g in 0..n {
                    if let Ok(l) = draw_bitmap(&ebdt_font, strike, g, &mut buf) {
                        sum = sum.wrapping_add(
                            buf[..l.len()].iter().map(|&v| u64::from(v)).sum::<u64>(),
                        );
                    }
                }
                sum
            })
        }),
    });
}

fn register_overlap_raster(td: &Path, cases: &mut Vec<Case>) {
    let rel = "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf";
    let bytes = fs::read(td.join(rel)).unwrap();
    let n = Font::new(&bytes, 0).unwrap().num_glyphs();
    drop(bytes);
    let td_buf = td.to_path_buf();

    for ppem in [12u16, 24, 48, 96] {
        cases.push(Case {
            name: format!("raster/robotoflex/full_{ppem}px"),
            category: "overlap_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let mut scratch = Scratch::default();
                    let mut raster = Rasterizer::new();
                    for g in 0..n {
                        let _ = render_glyph(outlines, GlyphId(g), ppem, &mut scratch, &mut raster);
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for g in 0..n {
                            if let Ok(bm) =
                                render_glyph(outlines, GlyphId(g), ppem, &mut scratch, &mut raster)
                            {
                                sum = sum.wrapping_add(
                                    bm.pixels.iter().map(|&v| u64::from(v)).sum::<u64>(),
                                );
                            }
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("raster/robotoflex/stage_load_{ppem}px"),
            category: "overlap_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let scale = Scale::pixels(&font, ppem, ppem);
                    let mut scratch = Scratch::default();
                    for g in 0..n {
                        let _ = outlines.load(GlyphId(g), scale, &mut scratch);
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for g in 0..n {
                            if let Ok(info) = outlines.load(GlyphId(g), scale, &mut scratch) {
                                sum = sum.wrapping_add(info.cbox.x_max as u64);
                            }
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("raster/robotoflex/stage_load_decompose_{ppem}px"),
            category: "overlap_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let scale = Scale::pixels(&font, ppem, ppem);
                    let mut scratch = Scratch::default();
                    let mut raster = Rasterizer::new();
                    for g in 0..n {
                        if let Ok(info) = outlines.load(GlyphId(g), scale, &mut scratch) {
                            let c = info.cbox;
                            let b = pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
                            raster.clear();
                            let mul = if info.overlap { 4 } else { 1 };
                            let _ = scratch.decompose(b.shift(), mul, &mut raster);
                        }
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for g in 0..n {
                            if let Ok(info) = outlines.load(GlyphId(g), scale, &mut scratch) {
                                let c = info.cbox;
                                let b = pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
                                raster.clear();
                                let mul = if info.overlap { 4 } else { 1 };
                                if scratch.decompose(b.shift(), mul, &mut raster).is_ok() {
                                    sum = sum.wrapping_add(u64::from(b.width));
                                }
                            }
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("raster/robotoflex/stage_sweep_only_{ppem}px"),
            category: "overlap_raster",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    struct PreRaster {
                        raster: Rasterizer,
                        bbox: PixelBox,
                        overlap: bool,
                    }
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let scale = Scale::pixels(&font, ppem, ppem);
                    let mut scratch = Scratch::default();
                    let pre: Vec<PreRaster> = (0..n)
                        .filter_map(|g| {
                            let info = outlines.load(GlyphId(g), scale, &mut scratch).ok()?;
                            let c = info.cbox;
                            let bbox = pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
                            let mut raster = Rasterizer::new();
                            let mul = if info.overlap { 4 } else { 1 };
                            scratch.decompose(bbox.shift(), mul, &mut raster).ok()?;
                            let _ = raster.render_placed(
                                bbox,
                                RenderOptions {
                                    fill: FillRule::NonZero,
                                    overlap: info.overlap,
                                    ppem: Some((ppem, ppem)),
                                },
                            );
                            Some(PreRaster {
                                raster,
                                bbox,
                                overlap: info.overlap,
                            })
                        })
                        .collect();
                    let pre: &'static mut [PreRaster] = Box::leak(pre.into_boxed_slice());
                    Box::new(move || {
                        let mut sum = 0u64;
                        for item in pre.iter_mut() {
                            if let Ok(bm) = item.raster.render_placed(
                                item.bbox,
                                RenderOptions {
                                    fill: FillRule::NonZero,
                                    overlap: item.overlap,
                                    ppem: Some((ppem, ppem)),
                                },
                            ) {
                                sum = sum.wrapping_add(
                                    bm.pixels.iter().map(|&v| u64::from(v)).sum::<u64>(),
                                );
                            }
                        }
                        sum
                    })
                })
            },
        });

        if ppem == 12 || ppem == 96 {
            cases.push(Case {
                name: format!("raster/robotoflex/no_overlap_{ppem}px"),
                category: "overlap_raster",
                unit_desc: "glyphs",
                units_per_iter: u64::from(n),
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font = Font::new(bytes, 0).unwrap();
                        let outlines: &'static Outlines<'static, 'static, 'static> =
                            Box::leak(Box::new(Outlines::new(font.default_instance())));
                        let scale = Scale::pixels(&font, ppem, ppem);
                        let mut scratch = Scratch::default();
                        let mut raster = Rasterizer::new();
                        for g in 0..n {
                            let _ =
                                render_glyph(outlines, GlyphId(g), ppem, &mut scratch, &mut raster);
                        }
                        Box::new(move || {
                            let mut sum = 0u64;
                            for g in 0..n {
                                if let Ok(info) = outlines.load(GlyphId(g), scale, &mut scratch) {
                                    let c = info.cbox;
                                    let b = pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
                                    raster.clear();
                                    if scratch.decompose(b.shift(), 1, &mut raster).is_ok()
                                        && let Ok(bm) = raster.render_placed(
                                            b,
                                            RenderOptions {
                                                fill: FillRule::NonZero,
                                                overlap: false,
                                                ppem: Some((ppem, ppem)),
                                            },
                                        )
                                    {
                                        sum = sum.wrapping_add(
                                            bm.pixels.iter().map(|&v| u64::from(v)).sum::<u64>(),
                                        );
                                    }
                                }
                            }
                            sum
                        })
                    })
                },
            });
        }
    }
}
