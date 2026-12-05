use sofel_bench::harness::{Config, SystemClock, measure};
use sofel_font::{Font, read::GlyphId};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::Rasterizer;
use std::hint::black_box;
use std::io::{self, Write};

include!("adr0128_kernels.inc");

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

fn pixels(histogram: bool) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (name, path) in FONTS {
        let bytes = std::fs::read(std::path::Path::new("target/testdata").join(path))?;
        let font = Font::new(&bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let mut scratch = Scratch::default();
        let mut raster = Rasterizer::new();
        for ppem in [12u16, 24, 48, 96] {
            if histogram && !cfg!(target_os = "wasi") {
                writeln!(io::stderr(), "{name} {ppem}")?;
            }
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
            #[cfg(adr0128_histogram)]
            if histogram {
                writeln!(io::stderr(), "{:?}", sofel_raster::adr0128_take_histogram())?;
            }
        }
    }
    out.flush()
}

fn spans() {
    for len in [1usize, 4, 16, 64, 256] {
        let run = |kernel: fn(&mut [u16], usize, usize, u16)| {
            let mut sums = [0u16; 128];
            let mut body = || {
                sums.fill(0);
                for offset in 0..16 {
                    kernel(black_box(&mut sums), offset, offset + len, black_box(16));
                }
                sums.iter().map(|&x| u64::from(x)).sum()
            };
            measure(&mut SystemClock::default(), &mut body, &Config::default())
        };
        let stats = [run(base), run(trial), run(trial), run(base)];
        print!("{len} samples");
        for s in stats {
            print!(" | {:.1} ±{:.1} ns", s.median_ns, s.mad_ns);
        }
        println!();
    }
}

fn main() -> io::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("pixels") => pixels(false),
        Some("histogram") => pixels(true),
        Some("spans") => {
            spans();
            Ok(())
        }
        _ => panic!("use pixels, histogram or spans"),
    }
}
