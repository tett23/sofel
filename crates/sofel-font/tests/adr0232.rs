//! Root ADR 0232 tests: the diagnostics of `sofel_font::validate` are
//! sorted by kind name, font, table, offset, message, and the rest.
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
// wasm32-wasip1 runs these tests without a preopened directory, so the
// tests that read the committed fuzz inputs are left out there.
#![cfg_attr(target_os = "wasi", allow(unused_imports, dead_code))]

#[allow(dead_code)]
#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::fmt::Write as _;
use std::path::Path;

use build::*;
use sofel_font::read::{Severity, Tag};
use sofel_font::validate::{FontDiagnostic, sort_diagnostics, validate_unwrapped};

/// The ADR 0232 key, written out independently of the implementation.
fn key(d: &FontDiagnostic) -> (&'static str, Option<u32>, [u8; 4], u32, String, String) {
    (
        d.diagnostic.kind.id(),
        d.font,
        d.diagnostic.table.0,
        d.diagnostic.offset,
        d.diagnostic.kind.to_string(),
        format!("{:?}", d.diagnostic.kind),
    )
}

fn assert_sorted(diagnostics: &[FontDiagnostic]) {
    for pair in diagnostics.windows(2) {
        assert!(
            key(&pair[0]) <= key(&pair[1]),
            "out of order:\n{:?}\n{:?}",
            pair[0],
            pair[1]
        );
    }
}

fn position(diagnostics: &[FontDiagnostic], f: impl Fn(&FontDiagnostic) -> bool) -> usize {
    diagnostics
        .iter()
        .position(f)
        .unwrap_or_else(|| panic!("missing diagnostic in {diagnostics:?}"))
}

fn with_table(
    mut tables: Vec<(&'static [u8; 4], Vec<u8>)>,
    tag: &[u8; 4],
    data: Vec<u8>,
) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    for (t, d) in tables.iter_mut() {
        if *t == tag {
            *d = data.clone();
        }
    }
    tables
}

/// `head` with a bad magic number and unitsPerEm 0 (warnings) and
/// indexToLocFormat 2 (an error). The validator finds them in field order,
/// which is not the order of their kind names.
fn broken_head_tables() -> Vec<(&'static [u8; 4], Vec<u8>)> {
    with_table(
        sample_tables(),
        b"head",
        head(HeadSpec {
            magic: 1,
            units_per_em: 0,
            index_to_loc_format: 2,
            ..Default::default()
        }),
    )
}

/// `cmap` and `head` cut short. The validator checks `head` first, but
/// `cmap` has the smaller tag.
fn truncated_cmap_and_head() -> Vec<u8> {
    let tables = with_table(sample_tables(), b"head", vec![0, 1, 0, 0, 0, 0]);
    sfnt(&with_table(tables, b"cmap", vec![0, 0, 0, 1]))
}

#[test]
fn adr0232_i1_diagnostics_are_sorted_by_kind_name_first() {
    // Two kinds of different names, regardless of severity.
    let single = validate_unwrapped(&sfnt(&broken_head_tables())).diagnostics;
    assert_sorted(&single);
    let magic = position(&single, |d| d.diagnostic.kind.id() == "bad_magic_number");
    let loca = position(&single, |d| {
        d.diagnostic.kind.id() == "invalid_index_to_loc_format"
    });
    let upem = position(&single, |d| {
        d.diagnostic.kind.id() == "units_per_em_out_of_range"
    });
    assert_eq!(single[magic].diagnostic.severity, Severity::Warning);
    assert_eq!(single[loca].diagnostic.severity, Severity::Error);
    assert!(magic < loca && loca < upem, "{single:?}");

    // The same kind in two tables: the smaller tag first.
    let two_tables = validate_unwrapped(&truncated_cmap_and_head()).diagnostics;
    assert_sorted(&two_tables);
    let truncated = |tag: &'static [u8; 4]| {
        move |d: &FontDiagnostic| {
            d.diagnostic.kind.id() == "truncated" && d.diagnostic.table == Tag::new(tag)
        }
    };
    assert!(
        position(&two_tables, truncated(b"cmap")) < position(&two_tables, truncated(b"head")),
        "{two_tables:?}"
    );

    // The same kind in two fonts of a collection: the smaller index first,
    // and both before a kind with a larger name.
    let collection =
        validate_unwrapped(&ttc(false, &[broken_head_tables(), broken_head_tables()])).diagnostics;
    assert_sorted(&collection);
    let at = |id: &'static str, font: u32| {
        move |d: &FontDiagnostic| d.diagnostic.kind.id() == id && d.font == Some(font)
    };
    let order = [
        position(&collection, at("bad_magic_number", 0)),
        position(&collection, at("bad_magic_number", 1)),
        position(&collection, at("invalid_index_to_loc_format", 0)),
        position(&collection, at("invalid_index_to_loc_format", 1)),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{collection:?}");
}

#[test]
fn adr0232_i1_same_kind_and_table_sorts_by_offset() {
    // Every font here sorts; where one kind repeats in one table and font,
    // the offsets ascend.
    for bytes in [
        damaged_gsub(),
        sfnt(&broken_head_tables()),
        truncated_cmap_and_head(),
        ttc(false, &[broken_head_tables(), sample_tables()]),
    ]
    .iter()
    .chain(fuzz_inputs().iter().map(|(_, b)| b))
    {
        let diagnostics = validate_unwrapped(bytes).diagnostics;
        assert_sorted(&diagnostics);
        for pair in diagnostics.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if a.diagnostic.kind.id() == b.diagnostic.kind.id()
                && a.font == b.font
                && a.diagnostic.table == b.diagnostic.table
            {
                assert!(a.diagnostic.offset <= b.diagnostic.offset, "{a:?} {b:?}");
            }
        }
    }
    let gsub: Vec<u32> = validate_unwrapped(&damaged_gsub())
        .diagnostics
        .iter()
        .filter(|d| d.diagnostic.kind.id() == "offset_out_of_bounds")
        .map(|d| d.diagnostic.offset)
        .collect();
    assert_eq!(gsub, [4, 6]);
}

fn fuzz_inputs() -> Vec<(String, Vec<u8>)> {
    if cfg!(target_os = "wasi") {
        return Vec::new();
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sofel-read/tests/fuzz-inputs");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "bin"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read(&p).unwrap())
        })
        .collect()
}

fn render(name: &str, diagnostics: &[FontDiagnostic]) -> String {
    let mut out = String::new();
    for d in diagnostics {
        let font = d.font.map(|n| format!("#{n}")).unwrap_or_default();
        let severity = match d.diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        writeln!(
            out,
            "{name}{font}: {}: {}+{:#x}: {severity}: {}",
            d.diagnostic.kind.id(),
            d.diagnostic.table,
            d.diagnostic.offset,
            d.diagnostic.kind
        )
        .unwrap();
    }
    out
}

#[test]
#[cfg(not(target_os = "wasi"))]
fn adr0232_i1_i2_fuzz_inputs_match_expected() {
    let mut actual = String::new();
    for (name, bytes) in fuzz_inputs() {
        let first = validate_unwrapped(&bytes);
        let second = validate_unwrapped(&bytes);
        assert_eq!(first, second, "{name}");
        assert_sorted(&first.diagnostics);
        actual.push_str(&render(&name, &first.diagnostics));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/adr0232-expected.txt");
    if std::env::var_os("SOFEL_UPDATE_FIXTURE").is_some() {
        std::fs::write(&path, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        expected == actual,
        "{} is out of date; run SOFEL_UPDATE_FIXTURE=1 cargo test -p sofel-font --test adr0232\n{actual}",
        path.display()
    );
}

#[test]
fn adr0232_i3_order_ignores_discovery_order() {
    let mut inputs: Vec<Vec<u8>> = vec![
        sfnt(&broken_head_tables()),
        truncated_cmap_and_head(),
        ttc(false, &[broken_head_tables(), broken_head_tables()]),
    ];
    inputs.extend(fuzz_inputs().into_iter().map(|(_, b)| b));
    for bytes in inputs {
        let sorted = validate_unwrapped(&bytes).diagnostics;
        let mut reversed: Vec<FontDiagnostic> = sorted.iter().rev().cloned().collect();
        sort_diagnostics(&mut reversed);
        assert_eq!(reversed, sorted);
        let mut rotated = sorted.clone();
        if !rotated.is_empty() {
            let half = rotated.len() / 2;
            rotated.rotate_left(half);
        }
        sort_diagnostics(&mut rotated);
        assert_eq!(rotated, sorted);
    }
}

/// `GSUB` whose script and feature list offsets both point past its end:
/// the validator finds the one at offset 6 before the one at offset 4.
fn damaged_gsub() -> Vec<u8> {
    let mut tables = sample_tables();
    tables.push((b"GSUB", vec![0, 1, 0, 0, 0, 255, 0, 254, 0, 0]));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}
