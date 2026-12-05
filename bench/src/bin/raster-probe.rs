#[allow(dead_code)]
#[path = "../ffi.rs"]
mod ffi;

use ffi::FtFace;
use sofel_bench::harness::median;
use sofel_font::{Font, read::GlyphId};
use sofel_glyph_render::render as render_glyph;
use sofel_outline::{Outlines, Scratch};
use sofel_raster::Rasterizer;
use std::hint::black_box;
use std::time::Instant;

const CASES: [(&str, &str); 3] = [
    (
        "RobotoFlex",
        "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
    ),
    (
        "SourceSerif",
        "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
    ),
    ("Roboto", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
];
const PPEM: [u16; 4] = [12, 24, 48, 96];

fn samples(body: &mut dyn FnMut() -> u64, n: u32, count: usize) -> Vec<u64> {
    let run = || {
        let start = Instant::now();
        for _ in 0..n {
            black_box(body());
        }
        start.elapsed().as_nanos() as u64
    };
    let mut run = run;
    black_box(run());
    (0..count).map(|_| run()).collect()
}

fn run_block(
    name: &str,
    ppem: u16,
    block: &str,
    slots: &[bool],
    render: &mut dyn FnMut(bool) -> u64,
    freetype: &mut dyn FnMut() -> u64,
) {
    for (slot, &old) in slots.iter().enumerate() {
        let ns = samples(&mut || render(old), 1, 7);
        let sample_ns: Vec<_> = ns.iter().map(|&time| time as f64).collect();
        eprintln!(
            "{name} {ppem} {block} slot {slot}: {:.1} µs",
            median(&sample_ns) / 1000.0
        );
        for (sample, delay) in ns.into_iter().enumerate() {
            println!(
                "{name}\t{ppem}\t{block}\t{slot}\t{}\t{sample}\t{delay}",
                if old { "old" } else { "new" }
            );
        }
    }
    for (sample, delay) in samples(freetype, 1, 7).into_iter().enumerate() {
        println!("{name}\t{ppem}\t{block}\t0\tft\t{sample}\t{delay}");
    }
}

fn main() {
    let selector = std::env::args().nth(1);
    println!("font\tppem\tblock\tslot\tkernel\tsample\tnanoseconds");
    for (name, path) in CASES {
        if selector
            .as_ref()
            .is_some_and(|select| select.split_once(':').map(|(font, _)| font) != Some(name))
        {
            continue;
        }
        let bytes = std::fs::read(std::path::Path::new("target/testdata").join(path)).unwrap();
        let font = Font::new(&bytes, 0).unwrap();
        let out = Outlines::new(font.default_instance());
        let ft = FtFace::open(&bytes).unwrap();
        assert_eq!(font.num_glyphs(), ft.num_glyphs());
        let mut raster = Rasterizer::new();
        let mut scratch = Scratch::default();
        for ppem in PPEM {
            if let Some(selection) = selector.as_ref() {
                if ppem != 96 {
                    continue;
                }
                raster.set_probe_old_samples(selection.ends_with(":old"));
                for _ in 0..24 {
                    for g in 0..font.num_glyphs() {
                        let b = render_glyph(&out, GlyphId(g), ppem, &mut scratch, &mut raster);
                        black_box(b.ok().map(|bitmap| {
                            bitmap.pixels.iter().map(|&v| u64::from(v)).sum::<u64>()
                        }));
                    }
                }
                continue;
            }
            ft.set_ppem(u32::from(ppem));
            let mut old_raster = Rasterizer::new();
            old_raster.set_probe_old_samples(true);
            let mut old_scratch = Scratch::default();
            let mut pixels = 0u64;
            let mut glyphs = 0u32;
            for gid in 0..font.num_glyphs() {
                let a = render_glyph(&out, GlyphId(gid), ppem, &mut old_scratch, &mut old_raster);
                let b = render_glyph(&out, GlyphId(gid), ppem, &mut scratch, &mut raster);
                match (a, b) {
                    (Ok(a), Ok(b)) => {
                        assert_eq!(
                            (a.left, a.top, a.width, a.rows),
                            (b.left, b.top, b.width, b.rows),
                            "{name} {ppem} glyph {gid}"
                        );
                        assert_eq!(a.pixels, b.pixels, "{name} {ppem} glyph {gid}");
                        pixels += b.pixels.len() as u64;
                        glyphs += 1;
                    }
                    (Err(a), Err(b)) => assert_eq!(
                        format!("{a:?}"),
                        format!("{b:?}"),
                        "{name} {ppem} glyph {gid}"
                    ),
                    (a, b) => panic!("{name} {ppem} glyph {gid}: {} != {}", a.is_ok(), b.is_ok()),
                }
            }
            eprintln!(
                "{name} {ppem}: {glyphs}/{} glyph bitmaps, {pixels} pixels and placements equal",
                font.num_glyphs()
            );
            let mut painted = |old| {
                raster.set_probe_old_samples(old);
                (0..font.num_glyphs())
                    .map(|g| {
                        render_glyph(&out, GlyphId(g), ppem, &mut scratch, &mut raster)
                            .map_or(u64::MAX, |bitmap| {
                                bitmap.pixels.iter().map(|&x| u64::from(x)).sum()
                            })
                    })
                    .fold(0u64, u64::wrapping_add)
            };
            let mut freetype = || {
                (0..font.num_glyphs())
                    .map(|g| ft.render(g) as u64)
                    .fold(0u64, u64::wrapping_add)
            };
            assert_eq!(
                painted(true),
                freetype(),
                "{name} {ppem}: FreeType pixel sum"
            );
            run_block(
                name,
                ppem,
                "aa",
                &[true, true, true, true],
                &mut painted,
                &mut freetype,
            );
            run_block(
                name,
                ppem,
                "abba",
                &[true, false, false, true],
                &mut painted,
                &mut freetype,
            );
            run_block(
                name,
                ppem,
                "baab",
                &[false, true, true, false],
                &mut painted,
                &mut freetype,
            );
        }
    }
}
