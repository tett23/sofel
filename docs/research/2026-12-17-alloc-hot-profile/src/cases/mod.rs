mod color_raster;
mod ktav;
mod outlines_other;
mod shaping;
mod subsetting;

use std::fs;
use std::path::Path;

use sofel_color::color_formats;
use sofel_font::Font;

use crate::bench_util::{lines_of, read_td};

pub struct Case {
    pub name: String,
    pub category: &'static str,
    pub unit_desc: &'static str,
    pub units_per_iter: u64,
    pub init: Box<dyn FnOnce() -> Box<dyn FnMut() -> u64>>,
}

pub fn build_all_cases(td: &Path) -> Vec<Case> {
    let mut cases = Vec::new();
    shaping::register(td, &mut cases);
    subsetting::register(td, &mut cases);
    color_raster::register(td, &mut cases);
    outlines_other::register(td, &mut cases);
    ktav::register(td, &mut cases);
    cases
}

pub fn inspect_fonts(td: &Path) {
    let fonts = [
        ("Gulzar-Regular", "harfbuzz/perf/fonts/Gulzar-Regular.ttf"),
        ("Mplus1p-Regular", "harfbuzz/test/api/fonts/Mplus1p-Regular.ttf"),
        (
            "SourceSerifVariable-Roman",
            "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
        ),
        ("Roboto-Regular", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
        (
            "NotoSansDuployan-Regular",
            "harfbuzz/perf/fonts/NotoSansDuployan-Regular.otf",
        ),
        (
            "SourceHanSans-Regular_subset",
            "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf",
        ),
        (
            "RobotoFlex-Variable",
            "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
        ),
        (
            "AdobeVFPrototype",
            "harfbuzz/test/subset/data/fonts/AdobeVFPrototype.otf",
        ),
        (
            "SourceSansPro-Regular",
            "harfbuzz/test/subset/data/fonts/SourceSansPro-Regular.otf",
        ),
        (
            "TwemojiMozilla.subset",
            "harfbuzz/test/subset/data/fonts/TwemojiMozilla.subset.ttf",
        ),
        (
            "NotoColorEmoji.subset",
            "harfbuzz/test/subset/data/fonts/NotoColorEmoji.subset.ttf",
        ),
        (
            "test_glyphs-glyf_colr_1",
            "harfbuzz/test/api/fonts/test_glyphs-glyf_colr_1.ttf",
        ),
        (
            "noto_handwriting-glyf_colr_1",
            "harfbuzz/test/fuzzing/fonts/noto_handwriting-glyf_colr_1.ttf",
        ),
        (
            "noto_handwriting-sbix",
            "harfbuzz/test/fuzzing/fonts/noto_handwriting-sbix.ttf",
        ),
        ("extra/color-cff", "extra-fonts/fonts/color-cff.otf"),
        ("extra/color-sbix", "extra-fonts/fonts/color-sbix.ttf"),
        ("extra/color-noto-colrv1", "extra-fonts/fonts/color-noto-colrv1.ttf"),
        ("extra/color-noto-cbdt", "extra-fonts/fonts/color-noto-cbdt.ttf"),
    ];
    println!("name\tbytes\tnum_glyphs\tupem\tformats\ttables");
    for (name, rel) in fonts {
        let p = td.join(rel);
        if !p.exists() {
            println!("{name}\tMISSING");
            continue;
        }
        let bytes = fs::read(&p).unwrap();
        let font = Font::new(&bytes, 0).unwrap();
        let tables: Vec<String> = font.sfnt().records().map(|r| format!("{}", r.tag)).collect();
        let cf = color_formats(&font);
        println!(
            "{name}\t{}\t{}\t{}\t{:#04x}\t{}",
            bytes.len(),
            font.num_glyphs(),
            font.units_per_em(),
            cf.0,
            tables.join(",")
        );
    }

    let texts = [
        ("fa-thelittleprince.txt", "harfbuzz/perf/texts/fa-thelittleprince.txt"),
        ("ja-runs.txt", "harfbuzz/perf/texts/ja-runs.txt"),
        ("react-dom.txt", "harfbuzz/perf/texts/react-dom.txt"),
        ("en-thelittleprince.txt", "harfbuzz/perf/texts/en-thelittleprince.txt"),
        ("duployan.txt", "harfbuzz/perf/texts/duployan.txt"),
    ];
    println!("\ntext\tbytes\tlines\tchars");
    for (name, rel) in texts {
        let raw = read_td(td, rel);
        let s = String::from_utf8_lossy(&raw);
        let lines = lines_of(&raw);
        println!("{name}\t{}\t{}\t{}", raw.len(), lines.len(), s.chars().count());
    }
}
