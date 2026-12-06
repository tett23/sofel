use sofel_font::{Font, read::GlyphId};
use sofel_outline::{Outlines, Scale, Scratch};
use sofel_raster::Rasterizer;
use std::io::{self, Write};

const FONTS: [(&str, &str); 3] = [
    (
        "RobotoFlex-Variable",
        "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
    ),
    (
        "SourceSerifVariable-Roman",
        "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
    ),
    ("Roboto-Regular", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
];

fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (name, path) in FONTS {
        let bytes = std::fs::read(std::path::Path::new("target/testdata").join(path))?;
        let font = Font::new(&bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();
        for ppem in [24u16, 96] {
            writeln!(out, "{name} {ppem} {}", font.num_glyphs())?;
            let scale = Scale::pixels(&font, ppem, ppem);
            for glyph in 0..font.num_glyphs() {
                match outlines.load(GlyphId(glyph), scale, &mut scratch) {
                    Ok(mut info) => {
                        for overlap in [false, true] {
                            info.overlap = overlap;
                            match sofel_glyph_render::render_loaded(
                                info,
                                ppem,
                                &mut scratch,
                                &mut raster,
                            ) {
                                Ok(bitmap) => {
                                    writeln!(
                                        out,
                                        "{glyph} {overlap}: {} {} {} {} {}",
                                        bitmap.left,
                                        bitmap.top,
                                        bitmap.width,
                                        bitmap.rows,
                                        bitmap.pixels.len()
                                    )?;
                                    out.write_all(bitmap.pixels)?;
                                }
                                Err(error) => writeln!(out, "{glyph} {overlap}: {error:?}")?,
                            }
                        }
                    }
                    Err(error) => writeln!(out, "{glyph}: {error:?}")?,
                }
            }
        }
    }
    out.flush()
}
