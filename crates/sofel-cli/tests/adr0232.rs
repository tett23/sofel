//! Root ADR 0232 I4: `sofel-validate` writes the diagnostics of all files
//! sorted by kind name first, then by file, and the summaries after them.
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[allow(dead_code)]
#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use std::path::PathBuf;
use std::process::Command;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let base = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("sofel-adr0232-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&std::ffi::OsStr]) -> (i32, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_sofel-validate"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code().unwrap(),
        String::from_utf8(o.stdout).unwrap(),
    )
}

/// `head` with a bad magic number, unitsPerEm 0 and indexToLocFormat 2.
fn broken_head_tables() -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let mut tables = sample_tables();
    for (t, d) in tables.iter_mut() {
        if *t == b"head" {
            *d = head(HeadSpec {
                magic: 1,
                units_per_em: 0,
                index_to_loc_format: 2,
                ..Default::default()
            });
        }
    }
    tables
}

/// The value of the first `key` in a JSON line written by `sofel-validate`.
fn field(line: &str, key: &str) -> String {
    let start = line.find(&format!("\"{key}\":")).unwrap() + key.len() + 3;
    let rest = &line[start..];
    if let Some(s) = rest.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => out.push(chars.next().unwrap()),
                '"' => break,
                c => out.push(c),
            }
        }
        out
    } else {
        rest.split([',', '}']).next().unwrap().to_string()
    }
}

#[test]
fn adr0232_i4_validate_cli_orders_across_files() {
    let d = Dir::new("order");
    // The first argument sorts after the second by name, and has GSUB and
    // GPOS damage so that it has a layout damage summary.
    let mut first_tables = broken_head_tables();
    first_tables.push((b"GSUB", vec![0, 1, 0, 0, 0, 255, 0, 254, 0, 0]));
    first_tables.push((b"GPOS", vec![0, 1, 0, 0, 0, 253, 0, 0, 0, 0]));
    first_tables.sort_by_key(|(tag, _)| **tag);
    let first = d.file("z-first.ttf", &sfnt(&first_tables));
    let second = d.file(
        "a-second.ttc",
        &ttc(false, &[broken_head_tables(), broken_head_tables()]),
    );
    let paths = [first.display().to_string(), second.display().to_string()];
    let args = [first.as_os_str(), second.as_os_str()];

    let (code, json) = run(&[&["--json".as_ref()], &args[..]].concat());
    assert_eq!(code, 1);
    let lines: Vec<&str> = json.lines().collect();
    let is_summary = |l: &&str| field(l, "kind").starts_with("layout_damage_");
    let diagnostics: Vec<&str> = lines
        .iter()
        .copied()
        .take_while(|l| !is_summary(l))
        .collect();
    let summaries: Vec<&str> = lines[diagnostics.len()..].to_vec();
    assert!(!summaries.is_empty(), "{json}");
    assert!(summaries.iter().all(is_summary), "{json}");
    assert!(
        summaries.iter().all(|l| field(l, "path") == paths[0]),
        "{json}"
    );

    let keys: Vec<(String, usize, i64, String, u64)> = diagnostics
        .iter()
        .map(|l| {
            let path = field(l, "path");
            let file = paths.iter().position(|p| *p == path).unwrap();
            let font = field(l, "font");
            let font = if font == "null" {
                -1
            } else {
                font.parse().unwrap()
            };
            (
                field(l, "kind"),
                file,
                font,
                field(l, "table"),
                field(l, "offset").parse().unwrap(),
            )
        })
        .collect();
    for pair in keys.windows(2) {
        assert!(pair[0] <= pair[1], "out of order: {pair:?}\n{json}");
    }
    // The kind name comes before the file: one kind from both files, then
    // the next kind.
    let magic: Vec<_> = keys
        .iter()
        .filter(|k| k.0 == "bad_magic_number")
        .map(|k| (k.1, k.2))
        .collect();
    assert_eq!(magic, [(0, -1), (1, 0), (1, 1)], "{json}");

    // The text lines are in the same order as the JSON lines.
    let (code, text) = run(&args);
    assert_eq!(code, 1);
    let text: Vec<&str> = text.lines().collect();
    assert_eq!(text.len(), lines.len(), "{text:?}");
    for (t, j) in text.iter().zip(&diagnostics) {
        let font = field(j, "font");
        let font = if font == "null" {
            String::new()
        } else {
            format!("#{font}")
        };
        let offset: u64 = field(j, "offset").parse().unwrap();
        let prefix = format!(
            "{}{font}: {}+{offset:#x}: {}: {}",
            field(j, "path"),
            field(j, "table"),
            field(j, "severity"),
            field(j, "message")
        );
        assert_eq!(*t, prefix);
    }
    for t in &text[diagnostics.len()..] {
        assert!(
            t.starts_with(&format!("{}: layout damage", paths[0])),
            "{t}"
        );
    }
}
