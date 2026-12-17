use std::cell::RefCell;
use std::fs;
use std::path::Path;

use sofel_color::{PaintOptions, Palette, Scratch as PaintScratch, scaled_glyph_extents, svg_document};
use sofel_font::{Face, Font, HbScale};
use sofel_font::inspect::FontInspection;
use sofel_font::read::GlyphId;
use sofel_glyph_render::{
    ColorScratch, RenderedImage, render as render_glyph, render_face, render_glyph_color,
    render_glyph_color_with, render_text_color, render_text_gray_sfnt,
};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::Rasterizer;
use sofel_shape::{Scale as ShapeScale, SegmentProperties, ShapePlan, UnicodeBuffer, shape_with_extents};

use super::Case;
use crate::bench_util::{leak_td, shape_checksum};

pub fn register(td: &Path, cases: &mut Vec<Case>) {
    register_validate_and_inspect(td, cases);
    register_shape_probe(td, cases);
    register_render_paths(td, cases);
    register_png_and_inflate(td, cases);
}

fn register_validate_and_inspect(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();
    for (tag, rel) in [
        ("roboto", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
        ("gulzar", "harfbuzz/perf/fonts/Gulzar-Regular.ttf"),
        ("sourcehansans", "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf"),
        ("colrv1_noto", "extra-fonts/fonts/color-noto-colrv1.ttf"),
        ("spleen_woff2", "extra-fonts/fonts/spleen-8x16.woff2"),
    ] {
        if !td.join(rel).exists() {
            continue;
        }
        cases.push(Case {
            name: format!("ktav/validate/{tag}"),
            category: "ktav",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    Box::new(move || {
                        let v = sofel_validate::validate(bytes);
                        (v.diagnostics.len() as u64) ^ (v.layout_damage.len() as u64)
                    })
                })
            },
        });

        if tag != "spleen_woff2" {
            cases.push(Case {
                name: format!("ktav/inspect/{tag}"),
                category: "ktav",
                unit_desc: "calls",
                units_per_iter: 1,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        Box::new(move || {
                            let file = FontInspection::new(bytes).unwrap();
                            let info = file.inspect_face(0).unwrap();
                            (info.full_name.len() as u64)
                                .wrapping_add(info.gsub.scripts.len() as u64)
                                .wrapping_add(info.gpos.scripts.len() as u64)
                        })
                    })
                },
            });
        }
    }
}

fn register_shape_probe(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();
    for (tag, rel, text) in [
        ("roboto_line", "harfbuzz/perf/fonts/Roboto-Regular.ttf", "The quick brown fox jumps over the lazy dog 0123456789."),
        (
            "gulzar_line",
            "harfbuzz/perf/fonts/Gulzar-Regular.ttf",
            "\u{0627}\u{06cc}\u{06a9} \u{0634}\u{0627}\u{0646}\u{062f}\u{0627}\u{0631} \u{067e}\u{0631}\u{0627}\u{0646}\u{0627} \u{062c}\u{0646}\u{06af}\u{0644} \u{062a}\u{06be}\u{0627}\u{06d4}",
        ),
        (
            "noto_colrv1_emoji",
            "extra-fonts/fonts/color-noto-colrv1.ttf",
            "\u{1F469}\u{200D}\u{1F52C}\u{1F3F3}\u{FE0F}\u{200D}\u{1F308}\u{1F600}\u{1F680}",
        ),
    ] {
        if !td.join(rel).exists() {
            continue;
        }
        let cp_count = text.chars().count() as u64;
        // Mirrors ktav/src/probe.rs::shape (lines 794-869): open_font (FontInspection + Font::new) + Outlines::new + ShapePlan::new + shape_with_extents + trailing glyph_extents
        cases.push(Case {
            name: format!("ktav/shape_probe/{tag}"),
            category: "ktav",
            unit_desc: "chars",
            units_per_iter: cp_count,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let cps: Vec<u32> = text.chars().map(u32::from).collect();
                    Box::new(move || {
                        let _inspection = FontInspection::new(bytes).unwrap().inspect_face(0).unwrap();
                        let font = Font::new(bytes, 0).unwrap();
                        let instance = font.default_instance();
                        let outlines = Outlines::new(instance);
                        let upem = i32::from(font.units_per_em());
                        let scale = ShapeScale::new(HbScale::for_font(&font, upem, upem), 0, 0);
                        let mut buffer = UnicodeBuffer::new();
                        buffer.push_utf32(&cps, 0, None);
                        let props = SegmentProperties::default().guess(&buffer, None);
                        let plan = ShapePlan::new(instance, props, &[]);
                        let unscaled = HbScale::unscaled(&font);
                        let color_scratch = RefCell::new(PaintScratch::default());
                        let shaped = shape_with_extents(instance, &scale, &plan, buffer, &|glyph| {
                            instance
                                .glyf_extents(glyph)
                                .or_else(|| {
                                    scaled_glyph_extents(
                                        &outlines,
                                        glyph.0,
                                        &unscaled,
                                        &mut color_scratch.borrow_mut(),
                                    )
                                })
                                .or_else(|| outlines.glyph_extents(glyph))
                        });
                        let mut acc = shape_checksum(&shaped);
                        for info in shaped.glyph_infos() {
                            if let Some(ext) = outlines.glyph_extents(GlyphId(info.glyph)) {
                                acc = acc.wrapping_add(ext.width as u64 ^ ext.height as u64);
                            }
                        }
                        acc
                    })
                })
            },
        });
    }
}

fn register_render_paths(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();

    // render_text_gray_sfnt (+ PNG mirror of ktav probe::render)
    for (tag, rel, text) in [
        ("roboto_sentence", "harfbuzz/perf/fonts/Roboto-Regular.ttf", "The quick brown fox jumps over the lazy dog."),
        (
            "gulzar_line",
            "harfbuzz/perf/fonts/Gulzar-Regular.ttf",
            "\u{0627}\u{06cc}\u{06a9} \u{0634}\u{0627}\u{0646}\u{062f}\u{0627}\u{0631} \u{067e}\u{0631}\u{0627}\u{0646}\u{0627} \u{062c}\u{0646}\u{06af}\u{0644}",
        ),
    ] {
        let cp_count = text.chars().count() as u64;
        cases.push(Case {
            name: format!("ktav/render_text_gray/{tag}"),
            category: "ktav",
            unit_desc: "chars",
            units_per_iter: cp_count,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    Box::new(move || {
                        let img = render_text_gray_sfnt(outlines, 32, text, &[], None).unwrap();
                        (img.width as u64).wrapping_add(img.pixels.len() as u64)
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("ktav/render_text_gray/{tag}_plus_png"),
            category: "ktav",
            unit_desc: "chars",
            units_per_iter: cp_count,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    Box::new(move || {
                        let img = render_text_gray_sfnt(outlines, 32, text, &[], None).unwrap();
                        let gray: Vec<u8> = img.pixels.iter().map(|c| 255 - c).collect();
                        let png = sofel_png::encode_gray(img.width, img.rows, &gray).unwrap();
                        png.len() as u64
                    })
                })
            },
        });
    }

    // render_text_color
    for (tag, rel, text) in [
        ("twemoji_seq", "harfbuzz/test/subset/data/fonts/TwemojiMozilla.subset.ttf", "\u{1F600}\u{1F60E}\u{1F680}\u{2764}\u{FE0F}"),
        (
            "noto_colrv1_seq",
            "extra-fonts/fonts/color-noto-colrv1.ttf",
            "\u{1F469}\u{200D}\u{1F52C}\u{1F600}\u{1F680}",
        ),
    ] {
        if !td.join(rel).exists() {
            continue;
        }
        let cp_count = text.chars().count() as u64;
        cases.push(Case {
            name: format!("ktav/render_text_color/{tag}"),
            category: "ktav",
            unit_desc: "chars",
            units_per_iter: cp_count,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let opts: &'static PaintOptions<'static> = Box::leak(Box::new(PaintOptions {
                        palette: Palette::Font(0),
                        ppem: 32,
                        ..PaintOptions::default()
                    }));
                    Box::new(move || {
                        let img = render_text_color(outlines, 32, opts, true, text, &[], None).unwrap();
                        (img.width as u64).wrapping_add(img.pixels.len() as u64)
                    })
                })
            },
        });
    }

    // render_glyph_color (fresh ColorScratch inside) vs render_glyph_color_with (reused ColorScratch)
    {
        let rel = "extra-fonts/fonts/color-noto-colrv1.ttf";
        if td.join(rel).exists() {
            cases.push(Case {
                name: "ktav/render_glyph_color/noto_colrv1_200_uncached".into(),
                category: "ktav",
                unit_desc: "glyphs",
                units_per_iter: 200,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                        let outlines: &'static Outlines<'static, 'static, 'static> =
                            Box::leak(Box::new(Outlines::new(font.default_instance())));
                        let opts: &'static PaintOptions<'static> = Box::leak(Box::new(PaintOptions {
                            palette: Palette::Font(0),
                            ppem: 32,
                            ..PaintOptions::default()
                        }));
                        let ng = font.num_glyphs();
                        let step = (ng as usize / 200).max(1);
                        let gids: Vec<u32> = (0..ng).step_by(step).take(200).collect();
                        let gids: &'static [u32] = Box::leak(gids.into_boxed_slice());
                        let mut scratch = Scratch::default();
                        let mut raster = Rasterizer::new();
                        Box::new(move || {
                            let mut acc = 0u64;
                            for &g in gids {
                                if let Ok(img) = render_glyph_color(
                                    outlines,
                                    GlyphId(g),
                                    32,
                                    opts,
                                    true,
                                    &mut scratch,
                                    &mut raster,
                                ) {
                                    match img {
                                        RenderedImage::Gray(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                                        RenderedImage::Rgba(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                                    }
                                }
                            }
                            acc
                        })
                    })
                },
            });

            cases.push(Case {
                name: "ktav/render_glyph_color/noto_colrv1_200_cached".into(),
                category: "ktav",
                unit_desc: "glyphs",
                units_per_iter: 200,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                        let outlines: &'static Outlines<'static, 'static, 'static> =
                            Box::leak(Box::new(Outlines::new(font.default_instance())));
                        let opts: &'static PaintOptions<'static> = Box::leak(Box::new(PaintOptions {
                            palette: Palette::Font(0),
                            ppem: 32,
                            ..PaintOptions::default()
                        }));
                        let ng = font.num_glyphs();
                        let step = (ng as usize / 200).max(1);
                        let gids: Vec<u32> = (0..ng).step_by(step).take(200).collect();
                        let gids: &'static [u32] = Box::leak(gids.into_boxed_slice());
                        let mut scratch = Scratch::default();
                        let mut color = ColorScratch::default();
                        let mut raster = Rasterizer::new();
                        Box::new(move || {
                            let mut acc = 0u64;
                            for &g in gids {
                                if let Ok(img) = render_glyph_color_with(
                                    outlines,
                                    GlyphId(g),
                                    32,
                                    opts,
                                    true,
                                    &mut scratch,
                                    &mut color,
                                    &mut raster,
                                ) {
                                    match img {
                                        RenderedImage::Gray(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                                        RenderedImage::Rgba(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                                    }
                                }
                            }
                            acc
                        })
                    })
                },
            });
        }
    }

    // render_face vs direct render (Roboto SFNT + Spleen BDF)
    cases.push(Case {
        name: "ktav/render_face/roboto_200_32px".into(),
        category: "ktav",
        unit_desc: "glyphs",
        units_per_iter: 200,
        init: {
            let td = td_buf.clone();
            Box::new(move || {
                let bytes = leak_td(&td, "harfbuzz/perf/fonts/Roboto-Regular.ttf");
                let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                let limit = font.num_glyphs().min(200);
                let mut scratch = Scratch::default();
                let mut raster = Rasterizer::new();
                Box::new(move || {
                    let mut acc = 0u64;
                    for g in 0..limit {
                        if let Ok(im) = render_face(Face::Sfnt(font), GlyphId(g), 32, None, &mut scratch, &mut raster) {
                            acc = acc.wrapping_add(im.pixels.len() as u64);
                        }
                    }
                    acc
                })
            })
        },
    });

    cases.push(Case {
        name: "ktav/render_direct/roboto_200_32px".into(),
        category: "ktav",
        unit_desc: "glyphs",
        units_per_iter: 200,
        init: {
            let td = td_buf.clone();
            Box::new(move || {
                let bytes = leak_td(&td, "harfbuzz/perf/fonts/Roboto-Regular.ttf");
                let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                let outlines: &'static Outlines<'static, 'static, 'static> =
                    Box::leak(Box::new(Outlines::new(font.default_instance())));
                let limit = font.num_glyphs().min(200);
                let mut scratch = Scratch::default();
                let mut raster = Rasterizer::new();
                Box::new(move || {
                    let mut acc = 0u64;
                    for g in 0..limit {
                        if let Ok(bm) = render_glyph(outlines, GlyphId(g), 32, &mut scratch, &mut raster) {
                            acc = acc.wrapping_add(bm.pixels.len() as u64);
                        }
                    }
                    acc
                })
            })
        },
    });

    if td.join("extra-fonts/fonts/spleen-8x16.bdf").exists() {
        cases.push(Case {
            name: "ktav/render_face/spleen_bdf_200".into(),
            category: "ktav",
            unit_desc: "glyphs",
            units_per_iter: 200,
            init: {
                let td = td_buf;
                Box::new(move || {
                    let bytes = leak_td(&td, "extra-fonts/fonts/spleen-8x16.bdf");
                    let bm = Box::leak(Box::new(Font::from_bitmap(bytes, 0).unwrap()));
                    let limit = (bm.glyph_count() as u32).min(200);
                    let mut scratch = Scratch::default();
                    let mut raster = Rasterizer::new();
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..limit {
                            if let Ok(im) = render_face(Face::Bitmap(bm), GlyphId(g), 16, None, &mut scratch, &mut raster) {
                                acc = acc.wrapping_add(im.pixels.len() as u64);
                            }
                        }
                        acc
                    })
                })
            },
        });
    }
}

fn register_png_and_inflate(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();

    cases.push(Case {
        name: "ktav/png_encode/gray_256x256".into(),
        category: "ktav",
        unit_desc: "bytes_in",
        units_per_iter: 256 * 256,
        init: Box::new(|| {
            let mut pixels = vec![0u8; 256 * 256];
            for (i, p) in pixels.iter_mut().enumerate() {
                *p = ((i.wrapping_mul(37) ^ (i >> 8)) & 0xff) as u8;
            }
            Box::new(move || sofel_png::encode_gray(256, 256, &pixels).unwrap().len() as u64)
        }),
    });

    cases.push(Case {
        name: "ktav/png_encode/rgba_256x256".into(),
        category: "ktav",
        unit_desc: "bytes_in",
        units_per_iter: 256 * 256 * 4,
        init: Box::new(|| {
            let mut pixels = vec![0u8; 256 * 256 * 4];
            for (i, p) in pixels.iter_mut().enumerate() {
                *p = ((i.wrapping_mul(29) ^ (i >> 6)) & 0xff) as u8;
            }
            Box::new(move || sofel_png::encode_rgba(256, 256, &pixels).unwrap().len() as u64)
        }),
    });

    cases.push(Case {
        name: "ktav/png_encode/gray_1024x64".into(),
        category: "ktav",
        unit_desc: "bytes_in",
        units_per_iter: 1024 * 64,
        init: Box::new(|| {
            let mut pixels = vec![255u8; 1024 * 64];
            for (i, p) in pixels.iter_mut().enumerate() {
                if (i % 13) < 5 {
                    *p = (i & 0xff) as u8;
                }
            }
            Box::new(move || sofel_png::encode_gray(1024, 64, &pixels).unwrap().len() as u64)
        }),
    });

    let svgz_rel = "harfbuzz/test/fuzzing/fonts/noto_handwriting-picosvgz.ttf";
    if td.join(svgz_rel).exists() {
        let raw_b = fs::read(td.join(svgz_rel)).unwrap();
        let f_tmp = Font::new(&raw_b, 0).unwrap();
        let mut doc_count = 0u64;
        let mut seen = u32::MAX;
        for g in 0..f_tmp.num_glyphs() {
            if let Some(doc) = svg_document(&f_tmp, g)
                && doc.index != seen
                && doc.data.starts_with(&[0x1f, 0x8b])
            {
                seen = doc.index;
                doc_count += 1;
            }
        }
        drop(raw_b);
        cases.push(Case {
            name: "ktav/inflate/svgz_noto_picosvg".into(),
            category: "ktav",
            unit_desc: "docs",
            units_per_iter: doc_count.max(1),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, svgz_rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let mut docs: Vec<&'static [u8]> = Vec::new();
                    let mut seen_idx = u32::MAX;
                    for g in 0..font.num_glyphs() {
                        if let Some(doc) = svg_document(&font, g)
                            && doc.index != seen_idx
                            && doc.data.starts_with(&[0x1f, 0x8b])
                        {
                            seen_idx = doc.index;
                            docs.push(doc.data);
                        }
                    }
                    let docs: &'static [&'static [u8]] = Box::leak(docs.into_boxed_slice());
                    Box::new(move || {
                        let mut acc = 0u64;
                        for &d in docs {
                            if let Ok(out) = sofel_inflate::gzip(d, 4 * 1024 * 1024) {
                                acc = acc.wrapping_add(out.len() as u64);
                            }
                        }
                        acc
                    })
                })
            },
        });
    }
}
