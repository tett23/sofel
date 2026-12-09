//! ADR 0189 I2, I3: the table queries of `meta`, GPOS `size`, GDEF,
//! the `ssXX` and `cvXX` FeatureParams, GSUB alternates and `feat`, and
//! the GPOS optical bounds, agree with `hb-dump --layout-queries` on
//! every face of HarfBuzz's test fonts (the shaping, subsetting and API
//! test fonts) and on the synthetic fonts of the ADR's boundary table.
//! There is no list of expected failures.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "../../sofel-font/tests/support/table_query_fixture.rs"]
mod fixture;

use std::path::{Path, PathBuf};
use std::process::Command;

use sofel_conformance::layout_queries::{HbFace, bound_lines, is_bound, parse, sofel_lines};
use sofel_conformance::{fonts, paths};
use sofel_font::Font;

fn hb_faces(font: &Path) -> Vec<HbFace> {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    let out = Command::new(exe)
        .arg("--layout-queries")
        .arg(font)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "hb-dump --layout-queries {}",
        font.display()
    );
    parse(&String::from_utf8(out.stdout).unwrap()).unwrap()
}

fn temp_font(name: &str, bytes: &[u8]) -> PathBuf {
    let base = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let p = base.join(format!("sofel-hb-layout-{name}-{}.ttf", std::process::id()));
    std::fs::write(&p, bytes).unwrap();
    p
}

const SFNT_MAGIC: [[u8; 4]; 5] = [*b"\x00\x01\x00\x00", *b"OTTO", *b"true", *b"typ1", *b"ttcf"];

/// HarfBuzz's test fonts: the shaping and subsetting fonts and the sfnt
/// fonts of the API tests (where the `meta`, `feat` and FeatureParams
/// fonts are).
fn test_fonts() -> Vec<PathBuf> {
    let testdata = paths::testdata();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data")
        .unwrap_or_else(|e| panic!("{e}"));
    let api: Vec<PathBuf> = std::fs::read_dir(testdata.join("harfbuzz/test/api/fonts"))
        .map(|entries| entries.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    let mut all: Vec<PathBuf> = fonts::harfbuzz_fonts(&testdata)
        .into_iter()
        .chain(api.into_iter().filter(|p| {
            std::fs::read(p)
                .is_ok_and(|b| b.first_chunk::<4>().is_some_and(|h| SFNT_MAGIC.contains(h)))
        }))
        .collect();
    all.sort();
    all.dedup();
    all
}

/// The first differing line of two faces, or `None` when they agree.
fn first_difference(hb: &[String], ours: &[String]) -> Option<String> {
    hb.iter()
        .zip(ours.iter())
        .position(|(a, b)| a != b)
        .or_else(|| (hb.len() != ours.len()).then(|| hb.len().min(ours.len())))
        .map(|i| {
            format!(
                "line {i}: hb {:?}, sofel {:?} ({} and {} lines)",
                hb.get(i),
                ours.get(i),
                hb.len(),
                ours.len()
            )
        })
}

/// Compares every face of `path` (whose bytes are `bytes`); `bounds`
/// selects the `bound` lines (I3) instead of the others (I2).
fn compare(id: &str, path: &Path, bytes: &[u8], bounds: bool) -> (usize, Vec<String>) {
    let faces = hb_faces(path);
    let failures = faces
        .iter()
        .filter_map(|face| {
            let hb: Vec<String> = face
                .lines
                .iter()
                .filter(|l| is_bound(l) == bounds)
                .cloned()
                .collect();
            let ours = match Font::new(bytes, face.index) {
                Ok(font) if bounds => bound_lines(&font, face.num_glyphs),
                Ok(font) => sofel_lines(&font, face.num_glyphs, false),
                Err(e) => {
                    return Some(format!(
                        "{id}#{}: sofel cannot open the face: {e:?}",
                        face.index
                    ));
                }
            };
            first_difference(&hb, &ours).map(|d| format!("{id}#{}: {d}", face.index))
        })
        .collect();
    (faces.len(), failures)
}

fn report(what: &str, faces: usize, failures: &[String]) {
    for f in failures {
        eprintln!("{f}");
    }
    eprintln!("{what}: {faces} faces, {} failed", failures.len());
    assert!(
        failures.is_empty(),
        "{} of {faces} faces failed",
        failures.len()
    );
}

fn test_fonts_agree(bounds: bool) -> (usize, Vec<String>) {
    let testdata = paths::testdata();
    test_fonts()
        .iter()
        .fold((0, Vec::new()), |(n, mut all), path| {
            let bytes = std::fs::read(path).unwrap();
            let (faces, failures) = compare(&fonts::id(path, &testdata), path, &bytes, bounds);
            all.extend(failures);
            (n + faces, all)
        })
}

fn fixtures_agree(bounds: bool) -> (usize, Vec<String>) {
    fixture::cases()
        .iter()
        .fold((0, Vec::new()), |(n, mut all), (name, bytes)| {
            let path = temp_font(&format!("{name}-{bounds}"), bytes);
            let (faces, failures) = compare(name, &path, bytes, bounds);
            std::fs::remove_file(path).ok();
            all.extend(failures);
            (n + faces, all)
        })
}

#[test]
fn adr0189_i2_test_fonts_agree_with_harfbuzz() {
    let (faces, failures) = test_fonts_agree(false);
    assert!(faces >= 300, "found only {faces} faces");
    report("I2 test fonts", faces, &failures);
}

#[test]
fn adr0189_i3_test_fonts_optical_bounds_agree_with_harfbuzz() {
    let (faces, failures) = test_fonts_agree(true);
    assert!(faces >= 300, "found only {faces} faces");
    report("I3 test fonts", faces, &failures);
}

#[test]
fn adr0189_i2_boundary_fonts_agree_with_harfbuzz() {
    let (faces, failures) = fixtures_agree(false);
    assert_eq!(faces, fixture::cases().len());
    report("I2 boundary fonts", faces, &failures);
}

#[test]
fn adr0189_i3_boundary_fonts_optical_bounds_agree_with_harfbuzz() {
    let (faces, failures) = fixtures_agree(true);
    assert_eq!(faces, fixture::cases().len());
    report("I3 boundary fonts", faces, &failures);
}
