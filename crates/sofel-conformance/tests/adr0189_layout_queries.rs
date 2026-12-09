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
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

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

/// The failures of the I2 lines and of the I3 (`bound`) lines, from one
/// `hb-dump` pass per font.
#[derive(Default)]
struct Failures {
    faces: usize,
    i2: Vec<String>,
    i3: Vec<String>,
}

impl Failures {
    fn merge(mut self, other: Failures) -> Failures {
        self.faces += other.faces;
        self.i2.extend(other.i2);
        self.i3.extend(other.i3);
        self
    }
}

/// Compares every face of `path` (whose bytes are `bytes`) for I2 and I3.
fn compare(id: &str, path: &Path, bytes: &[u8]) -> Failures {
    let faces = hb_faces(path);
    let side = |face: &HbFace, bounds: bool| -> Option<String> {
        let hb: Vec<String> = face
            .lines
            .iter()
            .filter(|l| is_bound(l) == bounds)
            .cloned()
            .collect();
        // A face without `head` opens as for shaping, with HarfBuzz's
        // default upem.
        let ours =
            match Font::new(bytes, face.index).or_else(|_| Font::for_shaping(bytes, face.index)) {
                Ok(font) if bounds => bound_lines(&font, face),
                Ok(font) => sofel_lines(&font, face, false),
                Err(e) => {
                    return Some(format!(
                        "{id}#{}: sofel cannot open the face: {e:?}",
                        face.index
                    ));
                }
            };
        first_difference(&hb, &ours).map(|d| format!("{id}#{}: {d}", face.index))
    };
    Failures {
        faces: faces.len(),
        i2: faces.iter().filter_map(|f| side(f, false)).collect(),
        i3: faces.iter().filter_map(|f| side(f, true)).collect(),
    }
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

/// Runs `check` on every item on all cores and merges the results.
fn parallel<T: Sync>(items: &[T], check: impl Fn(&T) -> Failures + Sync) -> Failures {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut all = Failures::default();
                    while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                        all = all.merge(check(item));
                    }
                    all
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .fold(Failures::default(), Failures::merge)
    })
}

/// The test fonts, compared once for both I2 and I3.
fn test_fonts_agree() -> &'static Failures {
    static RESULT: OnceLock<Failures> = OnceLock::new();
    RESULT.get_or_init(|| {
        let testdata = paths::testdata();
        let fonts = test_fonts();
        let started = Instant::now();
        let result = parallel(&fonts, |path| {
            let bytes = std::fs::read(path).unwrap();
            let t = Instant::now();
            let failures = compare(&fonts::id(path, &testdata), path, &bytes);
            if t.elapsed().as_secs() >= 5 {
                eprintln!("slow: {} in {:.1?}", path.display(), t.elapsed());
            }
            failures
        });
        eprintln!(
            "{} fonts, {} faces in {:.1?}",
            fonts.len(),
            result.faces,
            started.elapsed()
        );
        result
    })
}

/// The boundary fonts, compared once for both I2 and I3.
fn fixtures_agree() -> &'static Failures {
    static RESULT: OnceLock<Failures> = OnceLock::new();
    RESULT.get_or_init(|| {
        parallel(&fixture::cases(), |(name, bytes)| {
            let path = temp_font(name, bytes);
            let failures = compare(name, &path, bytes);
            std::fs::remove_file(path).ok();
            failures
        })
    })
}

#[test]
fn adr0189_i2_test_fonts_agree_with_harfbuzz() {
    let r = test_fonts_agree();
    assert!(r.faces >= 300, "found only {} faces", r.faces);
    report("I2 test fonts", r.faces, &r.i2);
}

#[test]
fn adr0189_i3_test_fonts_optical_bounds_agree_with_harfbuzz() {
    let r = test_fonts_agree();
    assert!(r.faces >= 300, "found only {} faces", r.faces);
    report("I3 test fonts", r.faces, &r.i3);
}

#[test]
fn adr0189_i2_boundary_fonts_agree_with_harfbuzz() {
    let r = fixtures_agree();
    assert_eq!(r.faces, fixture::cases().len());
    report("I2 boundary fonts", r.faces, &r.i2);
}

#[test]
fn adr0189_i3_boundary_fonts_optical_bounds_agree_with_harfbuzz() {
    let r = fixtures_agree();
    assert_eq!(r.faces, fixture::cases().len());
    report("I3 boundary fonts", r.faces, &r.i3);
}
