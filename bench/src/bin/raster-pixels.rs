use sofel_font::{Font, read::GlyphId};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::Rasterizer;
use std::io::{self, Write};

const FONTS: [(&str, &str); 5] = [
    (
        "RobotoFlex-Variable",
        "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
    ),
    (
        "SourceSerifVariable-Roman",
        "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
    ),
    ("Roboto-Regular", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
    (
        "NotoNastaliqUrdu-Regular",
        "harfbuzz/perf/fonts/NotoNastaliqUrdu-Regular.ttf",
    ),
    (
        "AdobeVFPrototype",
        "harfbuzz/test/subset/data/fonts/AdobeVFPrototype.otf",
    ),
];

fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (name, path) in FONTS {
        let bytes = std::fs::read(std::path::Path::new("target/testdata").join(path))?;
        let font = Font::new(&bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();
        for ppem in [12u16, 24, 48, 96] {
            writeln!(out, "{name} {ppem} {}", font.num_glyphs())?;
            for glyph in 0..font.num_glyphs() {
                match sofel_glyph_render::render(
                    &outlines,
                    GlyphId(glyph),
                    ppem,
                    &mut scratch,
                    &mut raster,
                ) {
                    Ok(bitmap) => {
                        writeln!(
                            out,
                            "{glyph}: {} {} {} {} {}",
                            bitmap.left,
                            bitmap.top,
                            bitmap.width,
                            bitmap.rows,
                            bitmap.pixels.len()
                        )?;
                        out.write_all(bitmap.pixels)?;
                    }
                    Err(error) => writeln!(out, "{glyph}: {error:?}")?,
                }
            }
        }
    }
    out.flush()
}
