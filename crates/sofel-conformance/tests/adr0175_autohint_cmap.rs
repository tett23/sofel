//! The style assignment of the automatic hinter reads the Unicode cmap
//! range by range and skips the subtables FreeType's validator rejects
//! (root ADR 0175): the style of every glyph against `ft-dump
//! --auto-styles` on the fuzzing fonts of the ADR's table, on fonts built
//! with an empty cmap and with a cmap of one character, and on the fonts
//! of the FreeType comparison of the automatic hinter.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::fmt::Write;
use std::path::Path;
use std::process::Command;

use build::*;
use sofel_conformance::paths;
use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_outline::{AutoHintCache, Outlines};

/// The `style G S` lines of `ft-dump --auto-styles`, or `None` when
/// FreeType does not open the font.
fn freetype_styles(path: &Path) -> Option<String> {
    let exe = paths::ft_dump();
    paths::require(&exe, "ft-dump").unwrap();
    let out = Command::new(exe)
        .arg("--auto-styles")
        .arg(path)
        .output()
        .unwrap();
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap())
}

/// The same lines from `AutoHintCache::new`.
fn sofel_styles(bytes: &[u8]) -> String {
    let font = Font::new(bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let cache = AutoHintCache::new(&outlines);
    let mut out = String::new();
    for glyph in 0..font.num_glyphs() {
        let style = cache.glyph_style(GlyphId(glyph)).unwrap();
        writeln!(out, "style {glyph} {style}").unwrap();
    }
    out
}

/// A glyf font of `glyphs` glyphs whose `cmap` is `cmap_table`.
fn built(glyphs: usize, cmap_table: Vec<u8>) -> Vec<u8> {
    let outline = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(0, 700), Pt::On(500, 0)]],
        false,
        &[],
    );
    let list: Vec<Vec<u8>> = (0..glyphs)
        .map(|g| if g == 0 { Vec::new() } else { outline.clone() })
        .collect();
    let bytes = glyph_font_with(&list, false, false, Vec::new());
    let font = sofel_font::read::sfnt::Sfnt::new(&bytes).unwrap();
    let mut tables: Vec<(&'static [u8; 4], Vec<u8>)> = vec![(b"cmap", cmap_table)];
    for tag in [b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp"] {
        tables.push((
            tag,
            font.table(sofel_font::read::Tag::new(tag))
                .unwrap()
                .to_vec(),
        ));
    }
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[test]
fn adr0175_i3_matches_freetype() {
    let testdata = paths::testdata();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data").unwrap();
    let fuzzing = "harfbuzz/test/fuzzing/fonts";
    let files: Vec<(String, Vec<u8>)> = [
        // Groups of format 12 out of order: FreeType uses format 4.
        format!("{fuzzing}/1746cad6bc3fb2b355db50a5af37c9b58d9ad376"),
        // Groups of format 12 with `start > end`.
        format!("{fuzzing}/clusterfuzz-testcase-minimized-hb-raster-fuzzer-6344015149858816"),
        // A group of format 12 above 2^30.
        format!("{fuzzing}/375d6ae32a3cbe52fbf81a4e5777e3377675d5a3"),
        "harfbuzz/test/api/fonts/Roboto-Regular.abcAE.ttf".into(),
        "harfbuzz/test/api/fonts/Mplus1p-Regular.660E.ttf".into(),
        "harfbuzz/perf/fonts/Roboto-Regular.ttf".into(),
        "harfbuzz/perf/fonts/Amiri-Regular.ttf".into(),
        "extra-fonts/fonts/devanagari.ttf".into(),
        "extra-fonts/fonts/khmer.ttf".into(),
        "extra-fonts/fonts/myanmar.ttf".into(),
        "extra-fonts/fonts/hebrew.ttf".into(),
        "extra-fonts/fonts/source-serif.otf".into(),
        "extra-fonts/fonts/stix-math.otf".into(),
    ]
    .into_iter()
    .map(|relative| {
        let bytes = std::fs::read(testdata.join(&relative)).unwrap();
        (relative, bytes)
    })
    .chain([
        (
            "empty cmap".to_string(),
            built(3, cmap(&[(3, 1, cmap4(&[seg(0xFFFF, 0xFFFF, 1)]))])),
        ),
        (
            "one character".to_string(),
            built(
                3,
                cmap(&[(
                    3,
                    1,
                    cmap4(&[seg(0x41, 0x41, 2 - 0x41), seg(0xFFFF, 0xFFFF, 1)]),
                )]),
            ),
        ),
    ])
    .collect();
    let dir = std::env::temp_dir();
    let mut compared = 0;
    for (name, bytes) in &files {
        let path = dir.join(format!(
            "sofel-adr0175-{}-{compared}.ttf",
            std::process::id()
        ));
        std::fs::write(&path, bytes).unwrap();
        let expected = freetype_styles(&path);
        std::fs::remove_file(&path).unwrap();
        let expected = expected.unwrap_or_else(|| panic!("{name}: FreeType does not open it"));
        assert_eq!(sofel_styles(bytes), expected, "{name}");
        compared += 1;
        match name.as_str() {
            "empty cmap" => assert!(expected.lines().all(|l| l.ends_with(" 86")), "{expected}"),
            // Glyph 2 takes the Latin style with the cmap entry bit.
            "one character" => assert!(expected.contains("style 2 8249\n"), "{expected}"),
            _ => {}
        }
    }
    assert_eq!(compared, files.len());
}
