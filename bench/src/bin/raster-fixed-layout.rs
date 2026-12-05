#[allow(dead_code)]
#[path = "../ffi.rs"]
mod ffi;

use ffi::FtFace;
use sofel_bench::harness::median;
use sofel_font::{Font, read::GlyphId};
use sofel_glyph_render::render as render_glyph;
use sofel_outline::{Outlines, Scale, Scratch};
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
        let ns = samples(&mut || render(old), 1, 15);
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
    for (sample, delay) in samples(freetype, 1, 15).into_iter().enumerate() {
        println!("{name}\t{ppem}\t{block}\t0\tft\t{sample}\t{delay}");
    }
}

fn main() {
    let verify_only = std::env::args().nth(1).as_deref() == Some("verify");
    println!("font\tppem\tblock\tslot\tkernel\tsample\tnanoseconds");
    for (name, path) in CASES {
        let bytes = std::fs::read(std::path::Path::new("target/testdata").join(path)).unwrap();
        let font = Font::new(&bytes, 0).unwrap();
        let out = Outlines::new(font.default_instance());
        let ft = FtFace::open(&bytes).unwrap();
        assert_eq!(font.num_glyphs(), ft.num_glyphs());
        let mut raster = Rasterizer::new();
        let mut scratch = Scratch::default();
        for ppem in PPEM {
            ft.set_ppem(u32::from(ppem));
            raster.set_probe_old_samples(false);
            let mut old_raster = Rasterizer::new();
            old_raster.set_probe_old_samples(true);
            let mut old_scratch = Scratch::default();
            let mut pixels = 0u64;
            let mut glyphs = 0u32;
            let mut overlap = 0u32;
            let mut load_failures = 0u32;
            let mut outline_scratch = Scratch::default();
            for gid in 0..font.num_glyphs() {
                match out.load(
                    GlyphId(gid),
                    Scale::pixels(&font, ppem, ppem),
                    &mut outline_scratch,
                ) {
                    Ok(info) => overlap += u32::from(info.overlap),
                    Err(_) => load_failures += 1,
                }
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
            eprintln!(
                "{name} {ppem}: {overlap} overlap outlines, {load_failures} outline load failures"
            );
            raster.set_probe_old_samples(true);
            let old_addr = raster.probe_entry_addresses();
            raster.set_probe_old_samples(false);
            let new_addr = raster.probe_entry_addresses();
            assert_eq!(old_addr, new_addr);
            eprintln!(
                "{name} {ppem}: render_placed {:#x}, render_box {:#x} in both modes",
                old_addr.0, old_addr.1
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
            if verify_only {
                continue;
            }
            run_block(
                name,
                ppem,
                "aa-before",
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
            run_block(
                name,
                ppem,
                "aa-after",
                &[true, true, true, true],
                &mut painted,
                &mut freetype,
            );
        }
    }
}
