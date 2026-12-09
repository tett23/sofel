//! sofel's AAT validators against FreeType's gxvalid (ADR 0192). Every
//! table of `feat bsln trak just mort morx kern opbd prop lcar` that
//! HarfBuzz's test fonts, the extra fonts (ADR 0031) and the boundary
//! tables of `aat_fixture` have is validated with `ft-dump --gxvalid`,
//! and the result is compared in both directions:
//!
//! - `<font>#<face>:gxvalid:<tag>`: gxvalid rejects the table (or does
//!   not finish), and sofel must report an `Error` for it (I1).
//! - `<font>#<face>:gxvalid-accepts:<tag>`: gxvalid accepts the table,
//!   and sofel must report no `Error` for it (I2).
//!
//! Failures not listed in conformance/expected-failures-gxvalid.txt, and
//! listed items that pass, fail the test.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

#[path = "../../sofel-read/tests/support/aat_fixture.rs"]
mod aat_fixture;
#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use sofel_conformance::extra::Corpus;
use sofel_conformance::{expect, fonts, paths};
use sofel_read::sfnt::FontFile;
use sofel_read::{Severity, Tag, validate};

const LIST: &str = "expected-failures-gxvalid.txt";

/// What gxvalid says about one table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// `FT_TrueTypeGX_Validate` returned this error (0: accepted).
    Error(i32),
    /// It did not return in time, or the process died.
    Unfinished,
}

/// `(face, tag, outcome)` for every `gxvalid` line of `ft-dump
/// --gxvalid`; the `ckern` lines are only recorded.
fn parse(out: &str) -> Vec<(u32, String, Outcome)> {
    let mut face = 0;
    let mut tables = Vec::new();
    for line in out.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["face", i] => face = i.parse().unwrap(),
            ["gxvalid", tag, result] => {
                let outcome = match *result {
                    "timeout" | "crash" => Outcome::Unfinished,
                    n => Outcome::Error(n.parse().unwrap()),
                };
                tables.push((face, tag.to_string(), outcome));
            }
            _ => {}
        }
    }
    tables
}

#[test]
fn parses_ft_dump_output() {
    let out = "face 0\ngxvalid morx 8\ngxvalid kern 0\nckern 0\nend\nface 1\ngxvalid bsln crash\ngxvalid morx timeout\nend\n";
    assert_eq!(
        parse(out),
        vec![
            (0, "morx".to_string(), Outcome::Error(8)),
            (0, "kern".to_string(), Outcome::Error(0)),
            (1, "bsln".to_string(), Outcome::Unfinished),
            (1, "morx".to_string(), Outcome::Unfinished),
        ]
    );
}

/// Whether sofel reports an `Error` for `tag` in face `face`.
fn sofel_rejects(bytes: &[u8], face: u32, tag: &str) -> bool {
    let tag = Tag(tag.as_bytes().try_into().unwrap());
    let mut error = false;
    let mut report = |d: sofel_read::Diagnostic| {
        error |= d.table == tag && d.severity == Severity::Error;
    };
    match FontFile::new(bytes) {
        Ok(FontFile::Sfnt(s)) => validate::sfnt(&s, &mut report),
        Ok(FontFile::Collection(c)) => {
            if let Ok(s) = c.font(face) {
                validate::sfnt(&s, &mut report);
            }
        }
        Ok(FontFile::Dfont(d)) => {
            if let Ok(s) = d.font(face) {
                validate::sfnt(&s, &mut report);
            }
        }
        Err(_) => {}
    }
    error
}

/// The counts of the pull request: tables per tag, and those gxvalid
/// rejects.
#[derive(Default)]
struct Counts(BTreeMap<String, (usize, usize)>);

/// `(id, passed)` for every table of `font`; `None` when ft-dump cannot
/// open it.
fn items(
    ft_dump: &Path,
    font: &Path,
    id: &str,
    counts: &mut Counts,
) -> Option<Vec<(String, bool)>> {
    let out = Command::new(ft_dump)
        .arg("--gxvalid")
        .arg(font)
        .output()
        .unwrap();
    if !out.status.success() {
        return None;
    }
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.lines().next().is_some_and(|l| l.starts_with("face")),
        "ft-dump does not support --gxvalid; rebuild it with tools/ft-dump/build.sh"
    );
    let bytes = std::fs::read(font).unwrap();
    Some(
        parse(&out)
            .into_iter()
            .map(|(face, tag, outcome)| {
                let rejected = outcome != Outcome::Error(0);
                let count = counts.0.entry(tag.clone()).or_default();
                count.0 += 1;
                count.1 += usize::from(rejected);
                let sofel = sofel_rejects(&bytes, face, &tag);
                if rejected {
                    (format!("{id}#{face}:gxvalid:{tag}"), sofel)
                } else {
                    (format!("{id}#{face}:gxvalid-accepts:{tag}"), !sofel)
                }
            })
            .collect(),
    )
}

/// The extra fonts of ADR 0031 that are sfnt files.
fn extra_fonts(testdata: &Path) -> Vec<PathBuf> {
    let corpus = Corpus::parse(
        include_str!("../../../fonts.lock"),
        include_str!("../../../conformance/fonts.tsv"),
    )
    .unwrap();
    let root = testdata.join("extra-fonts");
    let mut out: Vec<PathBuf> = corpus
        .fonts
        .iter()
        .filter(|f| !f.features.iter().any(|x| x == "legacy"))
        .map(|f| root.join(&f.path))
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn adr0192_i1_i2_gxvalid_agrees_in_both_directions() {
    let testdata = paths::testdata();
    let ft_dump = paths::ft_dump();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data")
        .unwrap_or_else(|e| panic!("{e}"));
    paths::require(&ft_dump, "ft-dump").unwrap_or_else(|e| panic!("{e}"));
    let extra = extra_fonts(&testdata);
    for f in &extra {
        paths::require(f, "the extra fonts (scripts/fetch-fonts.sh)")
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let all: Vec<PathBuf> = fonts::harfbuzz_fonts(&testdata)
        .into_iter()
        .chain(extra)
        .collect();
    let mut counts = Counts::default();
    let mut items = Vec::new();
    for font in &all {
        let id = fonts::id(font, &testdata);
        items.extend(self::items(&ft_dump, font, &id, &mut counts).unwrap_or_default());
    }
    let base = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let mut fixtures = 0;
    for (name, tag, table) in aat_fixture::cases() {
        let path = base.join(format!("sofel-gxvalid-{name}-{}.ttf", std::process::id()));
        std::fs::write(&path, aat_fixture::font(tag, table)).unwrap();
        let found = self::items(&ft_dump, &path, &format!("aat_fixture/{name}"), &mut counts);
        std::fs::remove_file(&path).ok();
        let found = found.unwrap_or_else(|| panic!("FreeType cannot open {name}"));
        assert_eq!(found.len(), 1, "{name}");
        fixtures += 1;
        items.extend(found);
    }
    for (tag, (n, rejected)) in &counts.0 {
        eprintln!("{tag}: {n} tables, gxvalid rejects {rejected}");
    }
    eprintln!(
        "{} fonts and {fixtures} fixtures, {} tables, {} disagreements",
        all.len(),
        items.len(),
        items.iter().filter(|i| !i.1).count()
    );
    assert!(
        counts.0.get("morx").is_some_and(|c| c.0 > 50),
        "too few morx tables"
    );

    let list = std::fs::read_to_string(paths::conformance_file(LIST)).unwrap_or_default();
    let expected = expect::parse(&list);
    let problems = expect::judge(items.iter().map(|(id, ok)| (id.as_str(), *ok)), &expected);
    assert!(problems.is_empty(), "{}", expect::report(&problems, LIST));
}
