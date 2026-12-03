//! ADR 0114 I4, I5: sofel's JSTF queries agree with HarfBuzz's internal
//! `OT::JSTF` (`hb-dump --jstf`) on the synthetic JSTF tables of
//! `jstf_fixture` (no font of the test data has JSTF), and read no table
//! without JSTF or of another version than 1.0. The tables compared are
//! those HarfBuzz keeps: its sanitizer drops a whole table with an
//! offset past its end, which sofel still reads.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "../../sofel-font/tests/support/jstf_fixture.rs"]
mod jstf_fixture;

use std::path::PathBuf;
use std::process::Command;

use sofel_conformance::jstf::{HbJstf, parse_jstf, sofel_lines};
use sofel_conformance::paths;
use sofel_font::Font;

fn hb_jstf(name: &str, bytes: &[u8]) -> Vec<HbJstf> {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    let base = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let path = base.join(format!("sofel-hb-jstf-{name}-{}.ttf", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let out = Command::new(exe).arg("--jstf").arg(&path).output().unwrap();
    std::fs::remove_file(&path).ok();
    assert!(out.status.success(), "hb-dump --jstf {name}");
    parse_jstf(&String::from_utf8(out.stdout).unwrap()).unwrap()
}

#[test]
fn adr0114_i4_synthetic_tables_agree_with_harfbuzz() {
    let mut compared = 0;
    let mut skipped = Vec::new();
    for (name, table) in jstf_fixture::cases() {
        let bytes = jstf_fixture::font(table);
        let faces = hb_jstf(name, &bytes);
        assert_eq!(faces.len(), 1, "{name}");
        let hb = &faces[0];
        if !hb.has_version_1_0() {
            // HarfBuzz's sanitizer drops a whole table whose offset
            // points past it; sofel reads such a table as far as it can
            // and its validator reports the offset as an Error.
            if hb.version == (1, 0) {
                skipped.push(name);
            }
            continue;
        }
        let font = Font::new(&bytes, 0).unwrap();
        assert!(font.jstf().is_some(), "{name}: sofel reads no JSTF");
        assert_eq!(sofel_lines(&font), hb.lines, "{name}");
        compared += 1;
    }
    // sample, minimal, lookup-out-of-range and extender-out-of-range.
    assert_eq!(compared, 4, "compared only {compared} tables");
    assert_eq!(skipped, vec!["script-out-of-bounds"]);
}

#[test]
fn adr0114_i4_sample_has_two_scripts_two_languages_and_three_priorities() {
    let bytes = jstf_fixture::font(Some(jstf_fixture::sample()));
    let hb = &hb_jstf("sample-shape", &bytes)[0];
    let count = |prefix: &str| hb.lines.iter().filter(|l| l.starts_with(prefix)).count();
    assert_eq!(count("script "), 2);
    // Each script's default and its two languages.
    assert_eq!(count("language "), 6);
    assert!(hb.lines.iter().any(|l| l.starts_with("language arab - 3")));
}

#[test]
fn adr0114_i5_no_table_and_other_versions_read_as_none() {
    for (name, table) in [
        ("none", None),
        ("version-1.1", Some(jstf_fixture::version_1_1())),
    ] {
        let bytes = jstf_fixture::font(table);
        let font = Font::new(&bytes, 0).unwrap();
        assert!(font.jstf().is_none(), "{name}");
        assert!(sofel_lines(&font).is_empty(), "{name}");
        let hb = &hb_jstf(name, &bytes)[0];
        assert!(!hb.has_version_1_0(), "{name}: {hb:?}");
    }
}
