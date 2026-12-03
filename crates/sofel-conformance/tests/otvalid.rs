//! sofel's GDEF, GSUB and GPOS validators against FreeType's otvalid
//! (ADR 0020, ADR 0008): whenever `FT_OpenType_Validate` rejects a
//! table of one of HarfBuzz's test fonts, sofel's validator must report
//! an `Error` for that table. Items are `<font>#<face>:otvalid:<tag>`;
//! failures not listed in conformance/expected-failures-otvalid.txt, and
//! listed items that pass, fail the test.
//!
//! The MATH and JSTF validators likewise (ADR 0114 I3, ADR 0116 I1), on the fonts
//! that may have MATH and on the synthetic JSTF fonts of `jstf_fixture`
//! (items `jstf_fixture/<case>#0:otvalid:JSTF`), and on a synthetic MATH
//! table with every subtable and a copy whose variant glyph id is not
//! below the glyph count (items `math_fixture/<case>#0:otvalid:MATH`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "../../sofel-font/tests/support/jstf_fixture.rs"]
mod jstf_fixture;
#[path = "../../sofel-font/tests/support/layout_query_fixture.rs"]
#[allow(dead_code)]
mod layout_query_fixture;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use sofel_conformance::{expect, fonts, paths};
use sofel_read::sfnt::FontFile;
use sofel_read::{Severity, Tag, validate};

const LIST: &str = "expected-failures-otvalid.txt";

/// `(face, tag, FreeType error)` for every table in the output of
/// `ft-dump --otvalid`.
fn parse(out: &str) -> Vec<(u32, String, i32)> {
    let mut face = 0;
    let mut tables = Vec::new();
    for line in out.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["face", i] => face = i.parse().unwrap(),
            ["otvalid", tag, error] => tables.push((face, tag.to_string(), error.parse().unwrap())),
            _ => {}
        }
    }
    tables
}

#[test]
fn parses_ft_dump_output() {
    let out = "face 0\notvalid GSUB 0\notvalid GDEF 8\nend\nface 1\nerror 3\nend\n";
    assert_eq!(
        parse(out),
        vec![(0, "GSUB".to_string(), 0), (0, "GDEF".to_string(), 8)]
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

/// The tables of ADR 0020 and of ADR 0114.
const LAYOUT_TAGS: [&str; 3] = ["GSUB", "GPOS", "GDEF"];
const MATH_JSTF_TAGS: [&str; 2] = ["MATH", "JSTF"];

/// `(id, sofel reports an Error)` for every table of `tags` that
/// FreeType rejects in `font`, and the number of tables of `tags`
/// validated; `None` when ft-dump cannot open the font.
fn items(
    ft_dump: &Path,
    font: &Path,
    id: &str,
    tags: &[&str],
) -> Option<(Vec<(String, bool)>, usize)> {
    let out = Command::new(ft_dump)
        .arg("--otvalid")
        .arg(font)
        .output()
        .unwrap();
    if !out.status.success() {
        return None;
    }
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.lines().next().is_some_and(|l| l.starts_with("face")),
        "ft-dump does not support --otvalid; rebuild it with tools/ft-dump/build.sh"
    );
    let bytes = std::fs::read(font).unwrap();
    let mut items = Vec::new();
    let mut tables = 0;
    for (face, tag, error) in parse(&out) {
        if !tags.contains(&tag.as_str()) {
            continue;
        }
        tables += 1;
        if error == 0 {
            continue;
        }
        items.push((
            format!("{id}#{face}:otvalid:{tag}"),
            sofel_rejects(&bytes, face, &tag),
        ));
    }
    Some((items, tables))
}

/// The expected failures of `tags`.
fn expected(tags: &[&str]) -> BTreeSet<String> {
    let list = std::fs::read_to_string(paths::conformance_file(LIST)).unwrap_or_default();
    expect::parse(&list)
        .into_iter()
        .filter(|id| tags.iter().any(|t| id.ends_with(&format!(":otvalid:{t}"))))
        .collect()
}

#[test]
fn rejects_what_freetype_rejects() {
    let testdata = paths::testdata();
    let ft_dump = paths::ft_dump();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data")
        .unwrap_or_else(|e| panic!("{e}"));
    paths::require(&ft_dump, "ft-dump").unwrap_or_else(|e| panic!("{e}"));

    let all = fonts::harfbuzz_fonts(&testdata);
    assert!(all.len() > 600, "found only {} fonts", all.len());
    let mut items = Vec::new();
    let mut tables = 0;
    for font in &all {
        let id = fonts::id(font, &testdata);
        if let Some((found, n)) = self::items(&ft_dump, font, &id, &LAYOUT_TAGS) {
            items.extend(found);
            tables += n;
        }
    }
    eprintln!(
        "{} fonts, {tables} tables, FreeType rejects {}, sofel agrees on {}",
        all.len(),
        items.len(),
        items.iter().filter(|i| i.1).count()
    );
    assert!(tables > 1000, "only {tables} tables validated");

    let expected = expected(&LAYOUT_TAGS);
    let problems = expect::judge(items.iter().map(|(id, ok)| (id.as_str(), *ok)), &expected);
    assert!(problems.is_empty(), "{}", expect::report(&problems, LIST));
}

#[test]
fn adr0116_i1_math_and_jstf_rejections_are_errors() {
    let testdata = paths::testdata();
    let ft_dump = paths::ft_dump();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data")
        .unwrap_or_else(|e| panic!("{e}"));
    paths::require(&ft_dump, "ft-dump").unwrap_or_else(|e| panic!("{e}"));
    let mut items = Vec::new();
    let mut tables = 0;
    let fonts = fonts::math_candidate_fonts(&testdata);
    for font in &fonts {
        let id = fonts::id(font, &testdata);
        if let Some((found, n)) = self::items(&ft_dump, font, &id, &MATH_JSTF_TAGS) {
            items.extend(found);
            tables += n;
        }
    }
    let base = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let synthetic = |id: String, bytes: Vec<u8>| {
        let path = base.join(format!(
            "sofel-otvalid-{}-{}.ttf",
            id.replace('/', "-"),
            std::process::id()
        ));
        std::fs::write(&path, bytes).unwrap();
        let found = self::items(&ft_dump, &path, &id, &MATH_JSTF_TAGS);
        std::fs::remove_file(&path).ok();
        found.unwrap_or_else(|| panic!("FreeType cannot open {id}"))
    };
    let mut jstf_tables = 0;
    for (name, table) in jstf_fixture::cases() {
        let (found, n) = synthetic(format!("jstf_fixture/{name}"), jstf_fixture::font(table));
        items.extend(found);
        jstf_tables += n;
    }
    // The last variant glyph of the MATH sample (16) is at its end - 4.
    let math = layout_query_fixture::sample();
    let mut out_of_range = math.clone();
    let at = out_of_range.len() - 4;
    out_of_range[at..at + 2].copy_from_slice(&40u16.to_be_bytes());
    for (name, table) in [("sample", math), ("variant-out-of-range", out_of_range)] {
        let mut tables = build::sample_tables_with_glyf();
        tables.push((b"MATH", table));
        tables.sort_by_key(|(tag, _)| **tag);
        let (found, n) = synthetic(format!("math_fixture/{name}"), build::sfnt(&tables));
        assert_eq!(n, 1, "{name}");
        items.extend(found);
    }
    eprintln!(
        "{} fonts, {tables} MATH and JSTF tables, {jstf_tables} synthetic JSTF tables, FreeType rejects {}, sofel agrees on {}",
        fonts.len(),
        items.len(),
        items.iter().filter(|i| i.1).count()
    );
    assert!(tables >= 12, "only {tables} MATH tables validated");
    assert_eq!(jstf_tables, 6, "the synthetic fonts with JSTF");
    // FreeType rejects every synthetic JSTF table but the minimal one.
    let rejected: Vec<&str> = items
        .iter()
        .filter_map(|(id, _)| id.strip_prefix("jstf_fixture/"))
        .collect();
    assert_eq!(rejected.len(), 5, "{rejected:?}");
    let expected = expected(&MATH_JSTF_TAGS);
    let problems = expect::judge(items.iter().map(|(id, ok)| (id.as_str(), *ok)), &expected);
    assert!(problems.is_empty(), "{}", expect::report(&problems, LIST));
}
