//! FreeType's glyph slot metrics and charmaps (sofel ADR 0103): sofel's
//! values against `ft-dump --glyph-metrics` and the `cmap` lines of
//! `ft-dump` on the fonts of the FreeType comparison (I1, I3) and on
//! fonts built for the cases of the ADR's table. A1 is in sofel-capi's
//! `tests/ft_metrics.rs`, I2 in `cff_random.rs`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::path::{Path, PathBuf};
use std::process::Command;

use build::*;
use sofel_conformance::dump::parse_ft_dump;
use sofel_conformance::{fonts, paths};
use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_font::var::Location;
use sofel_outline::{OutlineError, Outlines, Scratch};

/// One face of `ft-dump --glyph-metrics`: the glyph count and, per
/// glyph, the eight values or FreeType's error.
#[derive(Debug, Default)]
struct FtFace {
    index: u32,
    error: Option<i32>,
    glyphs: Vec<Result<[i32; 8], i32>>,
}

fn parse_glyph_metrics(text: &str) -> Vec<FtFace> {
    let mut faces: Vec<FtFace> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "face" => faces.push(FtFace {
                index: words[1].parse().unwrap(),
                ..FtFace::default()
            }),
            "error" => faces.last_mut().unwrap().error = Some(words[1].parse().unwrap()),
            "num_glyphs" | "end" => {}
            "glyph_metrics" => {
                let glyph: usize = words[1].parse().unwrap();
                let error: i32 = words[2].parse().unwrap();
                let face = faces.last_mut().unwrap();
                assert_eq!(face.glyphs.len(), glyph, "{line}");
                face.glyphs.push(if error != 0 {
                    Err(error)
                } else {
                    let v: Vec<i32> = words[3..].iter().map(|w| w.parse().unwrap()).collect();
                    Ok(v.try_into().unwrap())
                });
            }
            other => panic!("unknown line {other}: {line}"),
        }
    }
    faces
}

fn ft_dump() -> PathBuf {
    let exe = paths::ft_dump();
    paths::require(&exe, "ft-dump").unwrap();
    exe
}

fn ft_glyph_metrics(exe: &Path, font: &Path, named: Option<u16>) -> Option<Vec<FtFace>> {
    let mut cmd = Command::new(exe);
    cmd.arg("--glyph-metrics");
    if let Some(n) = named {
        cmd.arg(format!("--named-instance={n}"));
    }
    let out = cmd.arg(font).output().unwrap();
    out.status
        .success()
        .then(|| parse_glyph_metrics(&String::from_utf8(out.stdout).unwrap()))
}

fn sofel_glyph_metrics(
    font: &Font<'_>,
    location: &Location<'_>,
    glyph: u32,
) -> Result<[i32; 8], OutlineError> {
    let outlines = Outlines::new(font.instance(location));
    outlines
        .ft_glyph_metrics(GlyphId(glyph), &mut Scratch::default())
        .map(|m| m.to_array())
}

/// What the comparison of one font covered.
#[derive(Default, Debug, Clone, Copy)]
struct Coverage {
    glyphs: usize,
    empty: usize,
    no_vmtx: usize,
    named: usize,
    errors: usize,
    cff: usize,
}

impl Coverage {
    fn add(&mut self, o: Coverage) {
        self.glyphs += o.glyphs;
        self.empty += o.empty;
        self.no_vmtx += o.no_vmtx;
        self.named += o.named;
        self.errors += o.errors;
        self.cff += o.cff;
    }
}

/// Compares every face and glyph of `path` at the default location and
/// at every named instance; returns the differences and the coverage.
fn compare_glyph_metrics(exe: &Path, path: &Path, id: &str) -> (Vec<String>, Coverage) {
    let bytes = std::fs::read(path).unwrap();
    let mut problems = Vec::new();
    let mut cov = Coverage::default();
    let Some(defaults) = ft_glyph_metrics(exe, path, None) else {
        return (problems, cov);
    };
    for ft_face in &defaults {
        if ft_face.error.is_some() {
            continue;
        }
        let font = match Font::new(&bytes, ft_face.index) {
            Ok(f) => f,
            Err(e) => {
                problems.push(format!("{id}#{}: sofel cannot open: {e}", ft_face.index));
                continue;
            }
        };
        let named = font.ft_mm_var().map_or(0, |m| m.named_styles().count());
        let vertical = font.table(sofel_font::read::Tag::new(b"vmtx")).is_some();
        let cff = font.sfnt().version() == u32::from_be_bytes(*b"OTTO");
        let mut runs: Vec<(Option<u16>, Vec<Result<[i32; 8], i32>>)> =
            vec![(None, ft_face.glyphs.clone())];
        for n in 0..named {
            let n = n as u16;
            let Some(faces) = ft_glyph_metrics(exe, path, Some(n)) else {
                problems.push(format!("{id}#{}:named-{n}: ft-dump fails", ft_face.index));
                continue;
            };
            if let Some(f) = faces.into_iter().find(|f| f.index == ft_face.index) {
                runs.push((Some(n), f.glyphs));
            }
        }
        for (named, glyphs) in runs {
            let location = match named {
                Some(n) => Location::named_instance(&font, n),
                None => Location::default_ref().clone(),
            };
            let at = named.map_or("default".to_string(), |n| format!("named-{n}"));
            for (g, ft) in glyphs.iter().enumerate() {
                let ours = sofel_glyph_metrics(&font, &location, g as u32);
                cov.glyphs += 1;
                cov.named += usize::from(named.is_some());
                cov.no_vmtx += usize::from(!vertical);
                cov.cff += usize::from(cff);
                let same = match (ft, &ours) {
                    (Err(_), Err(_)) => {
                        cov.errors += 1;
                        true
                    }
                    (Ok(a), Ok(b)) => {
                        cov.empty += usize::from(a[0] == 0 && a[1] == 0);
                        a == b
                    }
                    _ => false,
                };
                if !same {
                    problems.push(format!(
                        "{id}#{}:{at}:{g}: FreeType {ft:?}, sofel {ours:?}",
                        ft_face.index
                    ));
                }
            }
        }
    }
    (problems, cov)
}

/// Runs `f` over `items` on all cores and collects the results in order.
fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<R>>> =
        items.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..n {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    *results[i].lock().unwrap() = Some(f(item));
                }
            });
        }
    });
    results
        .into_iter()
        .map(|r| r.into_inner().unwrap().unwrap())
        .collect()
}

#[test]
fn adr0103_i1_glyph_metrics_match_freetype() {
    let exe = ft_dump();
    let testdata = paths::testdata();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data").unwrap();
    let fonts = fonts::freetype_fonts(&testdata);
    assert!(fonts.len() > 600, "found only {} fonts", fonts.len());
    let results = parallel(&fonts, |path| {
        compare_glyph_metrics(&exe, path, &fonts::id(path, &testdata))
    });
    let mut cov = Coverage::default();
    let mut problems = Vec::new();
    for (p, c) in results {
        problems.extend(p);
        cov.add(c);
    }
    eprintln!(
        "{} fonts, {cov:?}, {} differences",
        fonts.len(),
        problems.len()
    );
    // The cases of the ADR's table that the corpus holds.
    assert!(cov.empty > 0, "no glyph without an outline was compared");
    assert!(cov.no_vmtx > 0, "no font without vmtx was compared");
    assert!(cov.named > 0, "no named instance was compared");
    assert!(cov.cff > 0, "no CFF glyph was compared");
    assert!(
        problems.is_empty(),
        "{} differences:\n{}",
        problems.len(),
        problems
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn adr0103_i1_glyph_count_is_invalid_glyph() {
    let bytes = sfnt(&sample_tables_with_glyf());
    let font = Font::new(&bytes, 0).unwrap();
    let n = font.num_glyphs();
    assert_eq!(
        sofel_glyph_metrics(&font, Location::default_ref(), n),
        Err(OutlineError::InvalidGlyphIndex)
    );
    assert!(sofel_glyph_metrics(&font, Location::default_ref(), n - 1).is_ok());
}

/// A font of three glyphs without vmtx: an empty glyph (a space), a
/// triangle and a composite of the triangle moved up.
fn small_glyf_font(extra: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    use Pt::On;
    let triangle = simple_glyph(&[&[On(50, -20), On(300, 700), On(550, -20)]], false, &[]);
    let moved = composite_glyph(&[comp(1, Args::Xy(0, 100))], [50, 80, 550, 800], false);
    glyph_font_with(&[Vec::new(), triangle, moved], false, false, extra)
}

fn write_temp(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sofel-adr0103-{}-{name}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn adr0103_i1_built_fonts_match_freetype() {
    let exe = ft_dump();
    let os2_table = os2(Os2Spec::default());
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("hhea-only.ttf", small_glyf_font(Vec::new())),
        ("os2.ttf", small_glyf_font(vec![(b"OS/2", os2_table)])),
    ];
    for (name, bytes) in cases {
        let path = write_temp(name, &bytes);
        let (problems, cov) = compare_glyph_metrics(&exe, &path, name);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(cov.glyphs, 3, "{name}");
        assert!(cov.empty > 0 && cov.no_vmtx > 0, "{name}: {cov:?}");
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}

// ------------------------------------------------------------------- I3

/// `(platform, encoding, format)` of FreeType's charmaps, per face.
fn ft_charmaps(exe: &Path, path: &Path) -> Option<Vec<(u32, Vec<(u16, u16, i64)>)>> {
    let out = Command::new(exe).arg(path).output().unwrap();
    if !out.status.success() {
        return None;
    }
    let faces = parse_ft_dump(&String::from_utf8(out.stdout).unwrap()).unwrap();
    Some(
        faces
            .into_iter()
            .filter(|f| f.error.is_none())
            .map(|f| {
                let maps = f
                    .charmaps
                    .iter()
                    .map(|c| (c.platform, c.encoding, c.format))
                    .collect();
                (f.index, maps)
            })
            .collect(),
    )
}

fn sofel_charmaps(font: &Font<'_>) -> Vec<(u16, u16, i64)> {
    font.ft_charmaps()
        .iter()
        .map(|c| (c.platform_id, c.encoding_id, i64::from(c.format)))
        .collect()
}

/// What the charmap comparison of one font covered: charmaps FreeType
/// made itself, of platform 7, and records FreeType dropped.
#[derive(Default, Debug, Clone, Copy)]
struct CmapCoverage {
    faces: usize,
    made: usize,
    adobe: usize,
    dropped: usize,
    none: usize,
}

fn compare_charmaps(exe: &Path, path: &Path, id: &str) -> (Vec<String>, CmapCoverage) {
    let mut cov = CmapCoverage::default();
    let mut problems = Vec::new();
    let Some(ft) = ft_charmaps(exe, path) else {
        return (problems, cov);
    };
    let bytes = std::fs::read(path).unwrap();
    for (index, maps) in ft {
        let Ok(font) = Font::new(&bytes, index) else {
            problems.push(format!("{id}#{index}: sofel cannot open the face"));
            continue;
        };
        let ours = sofel_charmaps(&font);
        cov.faces += 1;
        cov.made += maps.iter().filter(|m| m.2 == -1).count();
        cov.adobe += maps.iter().filter(|m| m.0 == 7).count();
        cov.none += usize::from(maps.is_empty());
        let records = font
            .table(sofel_font::read::cmap::TAG)
            .and_then(|t| sofel_font::read::be::u16_at(t, 2))
            .map_or(0, usize::from);
        let from_cmap = maps.iter().filter(|m| m.2 != -1).count();
        cov.dropped += records.saturating_sub(from_cmap);
        if ours != maps {
            problems.push(format!("{id}#{index}: FreeType {maps:?}, sofel {ours:?}"));
        }
    }
    (problems, cov)
}

#[test]
fn adr0103_i3_charmaps_match_freetype_in_order() {
    let exe = ft_dump();
    let testdata = paths::testdata();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data").unwrap();
    let fonts = fonts::freetype_fonts(&testdata);
    assert!(fonts.len() > 600, "found only {} fonts", fonts.len());
    let results = parallel(&fonts, |path| {
        compare_charmaps(&exe, path, &fonts::id(path, &testdata))
    });
    let mut cov = CmapCoverage::default();
    let mut problems = Vec::new();
    for (p, c) in results {
        problems.extend(p);
        cov.faces += c.faces;
        cov.made += c.made;
        cov.adobe += c.adobe;
        cov.dropped += c.dropped;
        cov.none += c.none;
    }
    eprintln!(
        "{} fonts, {cov:?}, {} differences",
        fonts.len(),
        problems.len()
    );
    assert!(cov.adobe > 0, "no charmap of the CFF Encoding was compared");
    // The corpus has no encoding record FreeType drops; the built fonts
    // below have one.
    assert!(
        problems.is_empty(),
        "{} differences:\n{}",
        problems.len(),
        problems
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The fonts of the ADR's charmap cases, with the charmaps FreeType must
/// give.
fn charmap_cases() -> Vec<(&'static str, Vec<u8>, Vec<(u16, u16, i64)>)> {
    use Pt::On;
    let glyphs = || {
        vec![
            Vec::new(),
            simple_glyph(&[&[On(0, 0), On(0, 700), On(500, 0)]], false, &[]),
        ]
    };
    let without_cmap = |extra: Vec<(&'static [u8; 4], Vec<u8>)>| {
        let bytes = glyph_font_with(&glyphs(), false, false, extra);
        let font = sofel_font::read::sfnt::Sfnt::new(&bytes).unwrap();
        let mut tables: Vec<(&'static [u8; 4], Vec<u8>)> = Vec::new();
        for tag in [
            b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp", b"post", b"cmap", b"DMAP",
        ] {
            if let Some(t) = font.table(sofel_font::read::Tag::new(tag)) {
                tables.push((tag, t.to_vec()));
            }
        }
        tables
    };
    let strip = |tables: Vec<(&'static [u8; 4], Vec<u8>)>, drop: &[u8; 4]| {
        let mut t: Vec<_> = tables.into_iter().filter(|(tag, _)| *tag != drop).collect();
        t.sort_by_key(|(tag, _)| **tag);
        sfnt(&t)
    };
    let names = post2(&[0, 36], &[]);
    let mac_roman = cmap(&[(1, 0, cmap6(0x41, &[1]))]);
    let mut broken_record = cmap(&[(
        3,
        1,
        cmap4(&[seg(0x41, 0x41, 1 - 0x41), seg(0xFFFF, 0xFFFF, 1)]),
    )]);
    // A second record whose offset leaves the table.
    broken_record[3] = 2;
    broken_record.splice(12..12, [0u8, 0, 0, 3, 0, 0, 0xFF, 0xF0]);
    let fixed = u32::from_be_bytes([
        broken_record[8],
        broken_record[9],
        broken_record[10],
        broken_record[11],
    ]) + 8;
    broken_record[8..12].copy_from_slice(&fixed.to_be_bytes());
    let dmap = cmap(&[(1, 0, cmap6(0x41, &[1]))]);
    vec![
        (
            "no-cmap-no-names.ttf",
            strip(without_cmap(Vec::new()), b"cmap"),
            vec![],
        ),
        (
            "names-without-unicode.ttf",
            strip(without_cmap(vec![(b"post", names.clone())]), b"cmap"),
            vec![(3, 1, -1)],
        ),
        (
            "mac-roman-and-names.ttf",
            {
                let mut t = without_cmap(vec![(b"post", names)]);
                t.retain(|(tag, _)| *tag != b"cmap");
                t.push((b"cmap", mac_roman));
                strip(t, b"none")
            },
            vec![(1, 0, 6), (3, 1, -1)],
        ),
        (
            "broken-record.ttf",
            {
                let mut t = without_cmap(Vec::new());
                t.retain(|(tag, _)| *tag != b"cmap");
                t.push((b"cmap", broken_record));
                strip(t, b"none")
            },
            vec![(3, 1, 4)],
        ),
        (
            "dmap.ttf",
            strip(without_cmap(vec![(b"DMAP", dmap)]), b"none"),
            vec![(3, 1, 4), (1, 0, 6)],
        ),
    ]
}

#[test]
fn adr0103_i3_built_fonts_match_freetype() {
    let exe = ft_dump();
    for (name, bytes, expected) in charmap_cases() {
        let font = Font::new(&bytes, 0).unwrap();
        let path = write_temp(name, &bytes);
        let ft = ft_charmaps(&exe, &path);
        std::fs::remove_file(&path).unwrap();
        let ft = ft.unwrap_or_else(|| panic!("{name}: FreeType cannot open the font"));
        assert_eq!(ft[0].1, expected, "{name}: FreeType");
        assert_eq!(sofel_charmaps(&font), expected, "{name}: sofel");
    }
}
