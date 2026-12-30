use std::io::{BufWriter, Write};
use std::path::PathBuf;

use sofel_font::{
    Font,
    read::GlyphId,
    var::{Location, Variation},
};
use sofel_geom::FnPen;
use sofel_outline::{Outlines, Scale, Scratch};

fn main() -> std::io::Result<()> {
    let testdata = PathBuf::from(std::env::args_os().nth(1).expect("testdata"));
    let mut output = BufWriter::new(std::io::stdout().lock());
    for name in ["RobotoFlex-Variable.ttf", "SourceSerifVariable-Roman.ttf"] {
        let bytes = std::fs::read(testdata.join("harfbuzz/test/subset/data/fonts").join(name))?;
        let font = Font::new(&bytes, 0).expect("font");
        let mut scratch = Scratch::default();
        for value in ["wght=350", "wght=500", "wght=700"] {
            let variation = Variation::parse(value).expect("variation");
            let location = Location::new(&font, None, &[variation]);
            let outlines = Outlines::new(font.instance(&location));
            for (size, scale) in [(0, Scale::Unscaled), (48, Scale::pixels(&font, 48, 48))] {
                for glyph in 0..font.num_glyphs() {
                    let mut commands = Vec::new();
                    let info = outlines.draw(
                        GlyphId(glyph),
                        scale,
                        &mut scratch,
                        &mut FnPen(|command| commands.push(command)),
                    );
                    writeln!(
                        output,
                        "{name} {value} {size} {glyph} D {info:?} {commands:?}"
                    )?;
                    match outlines.load(GlyphId(glyph), scale, &mut scratch) {
                        Ok(info) => writeln!(
                            output,
                            "{name} {value} {size} {glyph} L {info:?} {:?} {:?} {:?}",
                            scratch.points(),
                            scratch.point_tags(),
                            scratch.contour_ends(),
                        )?,
                        Err(err) => writeln!(output, "{name} {value} {size} {glyph} L {err:?}")?,
                    }
                }
            }
        }
    }
    output.flush()
}
