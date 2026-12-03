//! ADR 0091 A1: the MATH table's acceptance (`hb_ot_math_has_data`) and
//! every glyph's extended shape (`hb_ot_math_is_glyph_extended_shape`)
//! agree with `hb-dump --math` on every test font with a MATH table, on
//! copies of them whose MathConstants, MathGlyphInfo or MathVariants
//! offset points out of the table, and on the boundary tables of the
//! ADR's invariant table.
//!
//! ADR 0114 I1, I2: the values of every MATH query (constants, italics
//! corrections, top accent attachments, kernings, variants, assemblies
//! and connector overlaps) agree with `hb-dump --math` on every test font
//! with a MATH table, at the font's units and at twice them with ppem 12,
//! at the default location and at each axis's minimum and maximum; the
//! two constants HarfBuzz swaps for Cambria Math are swapped exactly when
//! HarfBuzz swaps them.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "../../sofel-font/tests/support/math_acceptance_fixture.rs"]
mod fixture;
#[path = "../../sofel-font/tests/support/math_lines.rs"]
mod math_lines;

use std::path::{Path, PathBuf};
use std::process::Command;

use sofel_conformance::compare::Item;
use sofel_conformance::math::{HbMath, compare_math, parse_math, sofel_math};
use sofel_conformance::{fonts, paths};
use sofel_font::{Font, HbScale};

fn hb_math(font: &Path) -> Vec<HbMath> {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    let out = Command::new(exe).arg("--math").arg(font).output().unwrap();
    assert!(out.status.success(), "hb-dump --math {}", font.display());
    parse_math(&String::from_utf8(out.stdout).unwrap()).unwrap()
}

fn temp_font(name: &str, bytes: &[u8]) -> PathBuf {
    let base = std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let p = base.join(format!("sofel-hb-math-{name}-{}.ttf", std::process::id()));
    std::fs::write(&p, bytes).unwrap();
    p
}

/// The items of every face of `bytes`, written to a temporary file when
/// `path` is `None`.
fn face_items(id: &str, path: Option<&Path>, bytes: &[u8]) -> (Vec<Item>, Vec<HbMath>) {
    let temp = path.is_none().then(|| temp_font("case", bytes));
    let faces = hb_math(path.or(temp.as_deref()).unwrap());
    if let Some(t) = temp {
        std::fs::remove_file(t).ok();
    }
    let items = faces
        .iter()
        .map(|face| match Font::new(bytes, face.index) {
            Ok(font) => compare_math(id, face, &sofel_math(&font, face)),
            Err(e) => Item {
                id: format!("{id}#{}:hb:math", face.index),
                ok: false,
                detail: format!("sofel cannot open the face: {e:?}"),
            },
        })
        .collect();
    (items, faces)
}

/// The offset and length of the MATH table of a single-font sfnt file.
fn math_record(bytes: &[u8]) -> Option<(usize, usize)> {
    let be16 = |at: usize| u16::from_be_bytes([bytes[at], bytes[at + 1]]) as usize;
    let be32 = |at: usize| {
        u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize
    };
    if bytes.starts_with(b"ttcf") {
        return None;
    }
    (0..be16(4))
        .map(|i| 12 + 16 * i)
        .find(|&r| &bytes[r..r + 4] == b"MATH")
        .map(|r| (be32(r + 8), be32(r + 12)))
}

fn report(items: &[Item]) {
    let failed: Vec<&Item> = items.iter().filter(|i| !i.ok).collect();
    for i in &failed {
        eprintln!("{}: {}", i.id, i.detail);
    }
    assert!(
        failed.is_empty(),
        "{} of {} items failed",
        failed.len(),
        items.len()
    );
}

#[test]
fn adr0091_a1_test_fonts_and_corrupted_copies_agree_with_harfbuzz() {
    let testdata = paths::testdata();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data")
        .unwrap_or_else(|e| panic!("{e}"));
    let candidates = fonts::math_candidate_fonts(&testdata);
    let mut all: Vec<Item> = Vec::new();
    let (mut with_math, mut corrupted, mut rejected) = (0, 0, 0);
    for path in &candidates {
        let id = fonts::id(path, &testdata);
        let bytes = std::fs::read(path).unwrap();
        let (items, faces) = face_items(&id, Some(path), &bytes);
        all.extend(items);
        with_math += faces.iter().filter(|f| f.has_data).count();
        let Some((offset, length)) = math_record(&bytes) else {
            continue;
        };
        for field in [4usize, 6, 8] {
            let mut copy = bytes.clone();
            let bad = u16::try_from(length).unwrap_or(0xFFFF);
            copy[offset + field..offset + field + 2].copy_from_slice(&bad.to_be_bytes());
            let (items, faces) = face_items(&format!("{id}+offset{field}"), None, &copy);
            all.extend(items);
            corrupted += 1;
            rejected += faces.iter().filter(|f| !f.has_data).count();
        }
    }
    eprintln!(
        "{} fonts, {} faces with MATH, {} corrupted copies ({} rejected by HarfBuzz), {} items",
        candidates.len(),
        with_math,
        corrupted,
        rejected,
        all.len()
    );
    // HarfBuzz's eight MathTestFont* with MATH, math-variations.ttf and
    // the MATH fonts among the shaping, subsetting and extra fonts.
    assert!(with_math >= 12, "found only {with_math} faces with MATH");
    assert!(
        rejected >= 3 * 9,
        "only {rejected} corrupted copies rejected"
    );
    report(&all);
}

#[test]
fn adr0091_a1_boundary_tables_agree_with_harfbuzz() {
    use fixture::*;
    let cases: Vec<(&str, Option<Vec<u8>>, bool, Vec<u32>)> = vec![
        ("none", None, false, vec![]),
        ("nine-bytes", Some(nine_bytes()), false, vec![]),
        ("major-two", Some(major_two()), false, vec![]),
        ("empty", Some(empty()), true, vec![]),
        ("format1", Some(extended(&coverage1(&[3]))), true, vec![3]),
        (
            "format2",
            Some(extended(&coverage2(&[(3, 3)]))),
            true,
            vec![3],
        ),
        (
            "format2-ranges",
            Some(extended(&coverage2(&[(3, 5), (28, 28)]))),
            true,
            vec![3, 4, 5, 28],
        ),
        ("empty-set", Some(extended(&coverage1(&[]))), true, vec![]),
        (
            "unknown-format",
            Some(extended(&coverage_unknown())),
            true,
            vec![],
        ),
        (
            "truncated",
            Some(extended(&coverage_truncated())),
            false,
            vec![],
        ),
        ("constants-out", Some(out_of_range(4)), false, vec![]),
        ("glyph-info-out", Some(out_of_range(6)), false, vec![]),
        ("variants-out", Some(out_of_range(8)), false, vec![]),
        (
            "budget-ok",
            Some(shared_constructions(10, 200)),
            true,
            vec![],
        ),
        (
            "budget-over",
            Some(shared_constructions(200, 200)),
            false,
            vec![],
        ),
    ];
    let mut all = Vec::new();
    for (name, math, has_data, extended) in cases {
        let bytes = font(math);
        let (items, faces) = face_items(name, None, &bytes);
        assert_eq!(faces.len(), 1);
        assert_eq!(
            (faces[0].has_data, &faces[0].extended),
            (has_data, &extended),
            "{name}: HarfBuzz"
        );
        all.extend(items);
    }
    report(&all);
}

/// One item per case of each face with MATH: sofel's lines (Rust) and
/// those of `hb-dump --math` are equal (ADR 0114 I1).
fn value_items(id: &str, bytes: &[u8], faces: &[HbMath]) -> Vec<Item> {
    let mut items = Vec::new();
    for face in faces.iter().filter(|f| f.has_data) {
        let Ok(font) = Font::new(bytes, face.index) else {
            continue;
        };
        let expected = math_lines::Case::all(&font);
        let parsed: Vec<Option<math_lines::Case>> = face
            .cases
            .iter()
            .map(|(words, _)| math_lines::Case::parse(words))
            .collect();
        items.push(Item {
            id: format!("{id}#{}:hb:math:cases", face.index),
            ok: parsed
                .iter()
                .copied()
                .eq(expected.iter().copied().map(Some)),
            detail: format!("HarfBuzz cases {parsed:?}, sofel cases {expected:?}"),
        });
        for ((words, hb_lines), case) in face.cases.iter().zip(&parsed) {
            let Some(case) = case else { continue };
            let ours = math_lines::rust_lines(&font, case, face.num_glyphs);
            let first = hb_lines
                .iter()
                .zip(&ours)
                .position(|(a, b)| a != b)
                .unwrap_or(hb_lines.len().min(ours.len()));
            let ok = *hb_lines == ours;
            items.push(Item {
                id: format!("{id}#{}:hb:math:{words}", face.index),
                ok,
                detail: if ok {
                    String::new()
                } else {
                    format!(
                        "line {first}: HarfBuzz {:?}, sofel {:?}",
                        hb_lines.get(first),
                        ours.get(first)
                    )
                },
            });
        }
    }
    items
}

#[test]
fn adr0114_i1_values_agree_with_harfbuzz() {
    let testdata = paths::testdata();
    paths::require(&testdata.join("harfbuzz"), "the HarfBuzz test data")
        .unwrap_or_else(|e| panic!("{e}"));
    let mut all = Vec::new();
    let mut cases = 0;
    let mut names = Vec::new();
    for path in fonts::math_candidate_fonts(&testdata) {
        let id = fonts::id(&path, &testdata);
        let bytes = std::fs::read(&path).unwrap();
        let faces = hb_math(&path);
        cases += faces.iter().map(|f| f.cases.len()).sum::<usize>();
        if faces.iter().any(|f| f.has_data) {
            names.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
        all.extend(value_items(&id, &bytes, &faces));
    }
    eprintln!("{} items, {cases} cases", all.len());
    for name in [
        "MathTestFontFull.otf",
        "MathTestFontEmpty.otf",
        "MathTestFontPretendToBeCambria.ttf",
        "math-variations.ttf",
        "STIXTwoMath-Regular.ttf",
    ] {
        assert!(names.iter().any(|n| n == name), "{name} has no MATH values");
    }
    report(&all);
}

/// `bytes` with the length of the MATH record set to `length`.
fn with_math_length(bytes: &[u8], length: u32) -> Vec<u8> {
    let mut copy = bytes.to_vec();
    let num = u16::from_be_bytes([copy[4], copy[5]]) as usize;
    let r = (0..num)
        .map(|i| 12 + 16 * i)
        .find(|&r| &copy[r..r + 4] == b"MATH")
        .unwrap();
    copy[r + 12..r + 16].copy_from_slice(&length.to_be_bytes());
    copy
}

#[test]
fn adr0114_i1_i2_cambria_constants_swap_as_harfbuzz_swaps() {
    let testdata = paths::testdata();
    let cambria = testdata.join("harfbuzz/test/api/fonts/MathTestFontPretendToBeCambria.ttf");
    paths::require(&cambria, "the HarfBuzz test data").unwrap_or_else(|e| panic!("{e}"));
    let bytes = std::fs::read(&cambria).unwrap();
    let (offset, length) = math_record(&bytes).unwrap();
    assert_eq!(length, 25722);
    // The raw constants: delimitedSubFormulaMinHeight 3000 at 4 + 2 * 2,
    // displayOperatorMinHeight 2500 at 4 + 3 * 2 of MathConstants.
    let constants = offset + u16::from_be_bytes([bytes[offset + 4], bytes[offset + 5]]) as usize;
    let raw =
        |i: usize| i16::from_be_bytes([bytes[constants + 2 * i], bytes[constants + 2 * i + 1]]);
    assert_eq!((raw(2), raw(3)), (3000, 2500));
    let short = with_math_length(&bytes, 25721);
    for (name, data, swapped) in [
        ("cambria", bytes.clone(), true),
        ("cambria-short", short, false),
    ] {
        let temp = temp_font(name, &data);
        let faces = hb_math(&temp);
        std::fs::remove_file(&temp).ok();
        let font = Font::new(&data, 0).unwrap();
        let query = font
            .default_instance()
            .layout_queries(HbScale::unscaled(&font), 0, 0);
        let ours = (query.math_constant(2), query.math_constant(3));
        let expected = if swapped { (2500, 3000) } else { (3000, 2500) };
        assert_eq!(ours, expected, "{name}: sofel");
        let hb_const: Vec<i32> = faces[0].cases[0].1[0]
            .split(' ')
            .skip(1)
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!((hb_const[2], hb_const[3]), expected, "{name}: HarfBuzz");
        let items = value_items(name, &data, &faces);
        report(&items);
    }
}

/// A MATH table whose only MathKern is the top right one of glyph 3,
/// with the correction heights `heights` in table order and the kern
/// values 1, 2, ... (one more than the heights).
fn kern_math(heights: &[i16]) -> Vec<u8> {
    use build::Buf;
    let n = heights.len() as u16;
    let mut b = fixture::header(1, 0, 10, 0)
        // MathGlyphInfo at 10: only MathKernInfo, at 8 from it.
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(8)
        // MathKernInfo at 18: coverage at 12, one record (top right at 18).
        .u16(12)
        .u16(1)
        .u16(18)
        .u16(0)
        .u16(0)
        .u16(0)
        .bytes(&fixture::coverage1(&[3]))
        .u16(n);
    for h in heights {
        b = b.i16(*h).u16(0);
    }
    for k in 0..=n {
        b = b.i16(k as i16 + 1).u16(0);
    }
    let _: &Buf = &b;
    b.done()
}

#[test]
fn adr0114_i1_kern_heights_agree_with_harfbuzz() {
    let mut all = Vec::new();
    for (name, heights) in [
        ("kern-sorted", vec![10i16, 20, 30]),
        ("kern-equal", vec![10, 10, 20]),
        ("kern-unsorted", vec![30, 10, 20]),
        ("kern-descending", vec![30, 20, 10, -5]),
    ] {
        let bytes = fixture::font(Some(kern_math(&heights)));
        let temp = temp_font(name, &bytes);
        let faces = hb_math(&temp);
        std::fs::remove_file(&temp).ok();
        assert!(faces[0].has_data, "{name}: HarfBuzz rejects the table");
        let items = value_items(name, &bytes, &faces);
        assert_eq!(items.len(), 3, "{name}");
        all.extend(items);
    }
    report(&all);
}
