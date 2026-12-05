use std::{
    hint::black_box,
    io::{self, Write},
    path::Path,
};

use sofel_color::{PaintOptions, Palette};
use sofel_font::{Font, geom::Color, read::GlyphId};
use sofel_glyph_render::{ColorGlyph, render_colr_v0};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::{BgraImage, Rasterizer};

const FONTS: [&str; 3] = [
    "harfbuzz/test/subset/data/fonts/TwemojiMozilla.subset.ttf",
    "harfbuzz/test/api/fonts/test_glyphs-glyf_colr_1.ttf",
    "harfbuzz/perf/fonts/Roboto-Regular.ttf",
];

fn dump_image(
    out: &mut impl Write,
    left: i32,
    top: i32,
    width: u32,
    rows: u32,
    pixels: &[u8],
) -> io::Result<()> {
    writeln!(out, "{left} {top} {width} {rows} {}", pixels.len())?;
    out.write_all(pixels)?;
    out.write_all(b"\n")
}

fn pixels() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let custom = [Color::new(120, 210, 20, 180)];
    for path in FONTS {
        let data = std::fs::read(Path::new("target/testdata").join(path))?;
        let font = Font::new(&data, 0).expect("font");
        assert_ne!(font.num_glyphs(), 0);
        let outlines = Outlines::new((&font).into());
        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();
        let mut image = BgraImage::default();
        for (i, palette) in [
            Palette::Font(0),
            Palette::Font(u16::MAX),
            Palette::Custom(&custom),
        ]
        .into_iter()
        .enumerate()
        {
            let options = PaintOptions {
                palette,
                ..PaintOptions::default()
            };
            for ppem in [12, 24, 48] {
                for glyph in 0..font.num_glyphs() {
                    writeln!(out, "{path} {i} {ppem} {glyph}")?;
                    match render_colr_v0(
                        &outlines,
                        GlyphId(glyph),
                        ppem,
                        &options,
                        &mut scratch,
                        &mut raster,
                        &mut image,
                    ) {
                        Ok(ColorGlyph::Color) => {
                            out.write_all(b"Color ")?;
                            dump_image(
                                &mut out,
                                image.left,
                                image.top,
                                image.width,
                                image.rows,
                                &image.pixels,
                            )?;
                        }
                        Ok(ColorGlyph::Gray(bm)) => {
                            out.write_all(b"Gray ")?;
                            dump_image(&mut out, bm.left, bm.top, bm.width, bm.rows, bm.pixels)?;
                        }
                        Err(e) => writeln!(out, "{e:?}")?,
                    }
                }
            }
        }
    }
    out.flush()
}

#[cfg(adr0130_profile)]
fn profile() -> io::Result<()> {
    for path in [FONTS[0], FONTS[2]] {
        let data = std::fs::read(Path::new("target/testdata").join(path))?;
        let font = Font::new(&data, 0).expect("font");
        let outlines = Outlines::new((&font).into());
        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();
        let mut image = BgraImage::default();
        let options = PaintOptions::default();
        for ppem in [12, 24, 48] {
            for _ in 0..300 {
                for glyph in 0..font.num_glyphs() {
                    let _ = black_box(render_colr_v0(
                        &outlines,
                        GlyphId(glyph),
                        ppem,
                        &options,
                        &mut scratch,
                        &mut raster,
                        &mut image,
                    ));
                }
            }
            let [(color, cn), (load, ln), (raster, rn), (blend, bn)] =
                sofel_glyph_render::adr0130_take_profile();
            println!(
                "{path}, {ppem} ppem, ns/count: colors={color}/{cn} outline={load}/{ln} raster={raster}/{rn} blend={blend}/{bn}"
            );
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("pixels") {
        return pixels();
    }
    #[cfg(adr0130_profile)]
    {
        profile()
    }
    #[cfg(not(adr0130_profile))]
    {
        let _ = black_box(());
        Err(io::Error::other(
            "pixel output requested without profile support",
        ))
    }
}
