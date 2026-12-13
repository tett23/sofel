//! Root ADR 0204 A2: fonts whose `hhea` or `vhea` has a major version
//! other than 1 or is one byte short subset and shape in sofel as in the
//! pinned HarfBuzz (`hb-dump --subset`, `hb-dump --shape`). The fonts are
//! built in the test from three of HarfBuzz's `test/api/fonts` and are
//! not kept in the repository.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use sofel_conformance::{paths, subset};
use sofel_read::Tag;
use sofel_read::sfnt::Sfnt;

const SEEDS: [&str; 3] = [
    "Mplus1p-Regular.660E.ttf",
    "SourceHanSans-Regular.41,4C2E.otf",
    "SourceSerifVariable-Roman-VVAR.ac.ttf",
];

/// The position of the table record of `tag` in the table directory.
fn record(font: &[u8], tag: &[u8; 4]) -> usize {
    let n = u16::from_be_bytes([font[4], font[5]]) as usize;
    (0..n)
        .map(|i| 12 + 16 * i)
        .find(|&at| &font[at..at + 4] == tag)
        .unwrap_or_else(|| panic!("no {}", String::from_utf8_lossy(tag)))
}

fn offset(font: &[u8], tag: &[u8; 4]) -> usize {
    let at = record(font, tag) + 8;
    u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize
}

/// The changes of the ADR's measurements: the major version set to 0, 2
/// or 0xFFFF, the length in the directory set to 35, or the minor
/// version set to 1. `None` is the unchanged font.
#[derive(Clone, Copy, Debug)]
enum Change {
    None,
    Major(&'static [u8; 4], u16),
    Short(&'static [u8; 4]),
    Minor(&'static [u8; 4]),
}

const CHANGES: [Change; 11] = [
    Change::None,
    Change::Major(b"hhea", 0),
    Change::Major(b"hhea", 2),
    Change::Major(b"hhea", 0xFFFF),
    Change::Short(b"hhea"),
    Change::Minor(b"hhea"),
    Change::Major(b"vhea", 0),
    Change::Major(b"vhea", 2),
    Change::Major(b"vhea", 0xFFFF),
    Change::Short(b"vhea"),
    Change::Minor(b"vhea"),
];

impl Change {
    fn apply(self, seed: &[u8]) -> Vec<u8> {
        let mut font = seed.to_vec();
        match self {
            Change::None => {}
            Change::Major(tag, v) => {
                let at = offset(&font, tag);
                font[at..at + 2].copy_from_slice(&v.to_be_bytes());
            }
            Change::Short(tag) => {
                let at = record(&font, tag) + 12;
                font[at..at + 4].copy_from_slice(&35u32.to_be_bytes());
            }
            Change::Minor(tag) => {
                let at = offset(&font, tag) + 2;
                font[at..at + 2].copy_from_slice(&1u16.to_be_bytes());
            }
        }
        font
    }

    /// The tables that the change makes invalid, with their metrics
    /// table: HarfBuzz drops both.
    fn dropped(self) -> Option<[Tag; 2]> {
        match self {
            Change::Major(b"hhea", _) | Change::Short(b"hhea") => {
                Some([Tag::new(b"hhea"), Tag::new(b"hmtx")])
            }
            Change::Major(_, _) | Change::Short(_) => Some([Tag::new(b"vhea"), Tag::new(b"vmtx")]),
            _ => None,
        }
    }

    fn name(self) -> String {
        match self {
            Change::None => "unchanged".into(),
            Change::Major(t, v) => format!("{}-major-{v}", String::from_utf8_lossy(t)),
            Change::Short(t) => format!("{}-35", String::from_utf8_lossy(t)),
            Change::Minor(t) => format!("{}-minor-1", String::from_utf8_lossy(t)),
        }
    }
}

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temp_dir(name: &str) -> Dir {
    let dir = std::env::temp_dir().join(format!("sofel-adr0204-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Dir(dir)
}

fn harfbuzz_subset(exe: &Path, args: &[String], out: &Path) -> Result<Vec<u8>, String> {
    let _ = std::fs::remove_file(out);
    let r = Command::new(exe)
        .arg("--subset")
        .args(args)
        .arg(format!("--output-file={}", out.display()))
        .output()
        .map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(String::from_utf8_lossy(&r.stderr).trim().to_string());
    }
    std::fs::read(out).map_err(|e| e.to_string())
}

fn seeds() -> Vec<(&'static str, Vec<u8>)> {
    let dir = paths::testdata().join("harfbuzz/test/api/fonts");
    paths::require(&dir, "HarfBuzz API test fonts").unwrap_or_else(|e| panic!("{e}"));
    SEEDS
        .iter()
        .map(|name| (*name, std::fs::read(dir.join(name)).unwrap()))
        .collect()
}

#[test]
fn adr0204_a2_subset_matches_harfbuzz() {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    let dir = temp_dir("subset");
    let mut checked = 0;
    for (seed_name, seed) in seeds() {
        let variable = seed_name.starts_with("SourceSerifVariable");
        for change in CHANGES {
            let path = dir.0.join(format!("{}-{seed_name}", change.name()));
            std::fs::write(&path, change.apply(&seed)).unwrap();
            let mut runs = vec![vec!["--gids=*".to_string()], vec!["--gids=0-1".to_string()]];
            if variable {
                runs.push(vec![
                    "--gids=*".to_string(),
                    "--variations=wght=400".to_string(),
                ]);
            }
            for run in runs {
                let mut args = vec![format!("--font-file={}", path.display())];
                args.extend(run.iter().cloned());
                let what = format!("{seed_name} {} {run:?}", change.name());
                let theirs = harfbuzz_subset(&exe, &args, &dir.0.join("reference.bin"))
                    .unwrap_or_else(|e| panic!("{what}: HarfBuzz failed: {e}"));
                let ours = subset::run_sofel(&args).unwrap_or_else(|e| panic!("{what}: {e}"));
                assert!(ours == theirs, "{what}: the outputs differ");
                if let Some(dropped) = change.dropped() {
                    let out = Sfnt::new(&ours).unwrap();
                    for tag in dropped {
                        assert!(out.table(tag).is_none(), "{what}: {tag:?} kept");
                    }
                }
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 3 * 11 * 2 + 11);
}

/// Shapes "A" and U+4C2E with `hb-dump --shape` and with sofel-shape.
fn compare_shape(exe: &Path, font: &Path, text: &Path, direction: &str, what: &str) {
    let out = Command::new(exe)
        .args([
            OsString::from("--shape"),
            font.into(),
            text.into(),
            direction.into(),
            "".into(),
        ])
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(out.status.success(), "{what}: hb-dump --shape failed");
    let want = String::from_utf8(out.stdout).unwrap();
    let mut args: Vec<OsString> = vec![
        font.into(),
        "--text-file".into(),
        text.into(),
        "--utf8-clusters".into(),
        "--no-glyph-names".into(),
        "--show-flags".into(),
    ];
    if direction != "auto" {
        args.push(format!("--direction={direction}").into());
    }
    let (mut got, mut err) = (Vec::new(), Vec::new());
    let status = sofel_cli::shape::run_with_input(&args, &mut &b""[..], &mut got, &mut err);
    assert_eq!(status, 0, "{what}: {}", String::from_utf8_lossy(&err));
    assert_eq!(String::from_utf8(got).unwrap(), want, "{what}");
}

#[test]
fn adr0204_a2_shape_matches_harfbuzz() {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    let dir = temp_dir("shape");
    let text = dir.0.join("text.txt");
    std::fs::write(&text, "A\u{4C2E}\n").unwrap();
    for (seed_name, seed) in seeds() {
        let mut fonts: Vec<(String, Vec<u8>)> =
            CHANGES.iter().map(|c| (c.name(), c.apply(&seed))).collect();
        // No hhea but an hmtx: the tag of hhea's record becomes xhea. The
        // ADR measured this font horizontally only; vertically, the glyph
        // origin also depends on the ascender that hhea would give.
        let mut renamed = seed.clone();
        let at = record(&renamed, b"hhea");
        renamed[at..at + 4].copy_from_slice(b"xhea");
        fonts.push(("no-hhea".into(), renamed));
        for (name, bytes) in fonts {
            let path = dir.0.join(format!("{name}-{seed_name}"));
            std::fs::write(&path, bytes).unwrap();
            let directions: &[&str] = if name == "no-hhea" {
                &["ltr"]
            } else {
                &["ltr", "ttb"]
            };
            for &direction in directions {
                compare_shape(
                    &exe,
                    &path,
                    &text,
                    direction,
                    &format!("{seed_name} {name} {direction}"),
                );
            }
        }
    }
}
