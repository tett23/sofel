//! Root ADR 0212: a BASE whose header passes `header_sanitizes` but whose
//! Axis tree HarfBuzz 15.1.0's `BASE::sanitize` rejects is
//! `Malformed { tag: BASE }` (I2). When the source BASE passes the check
//! and has no validator `Error`, the output BASE has none either (I1),
//! and its bytes are those written before ADR 0212 (I3).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "support/fixture_input.rs"]
mod fixture_input;
#[path = "support/adr0109_fonts.rs"]
mod fonts;

use build::*;
use fonts::font_with;
use sofel_font::Font;
use sofel_font::read::sfnt::Sfnt;
use sofel_font::read::{Severity, Tag, validate};
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

/// The font of the `subset` fuzz target's input
/// `crash-8bf1378bca19c1b1efb739c93725120825a9790f` (586 bytes, its
/// Base64 is in ADR 0212) without its first six bytes of flags and sets:
/// a BASE whose BaseTagList count of 70 does not fit in the table.
const FUZZ_BASE_TAG_LIST: &[u8] = include_bytes!("fuzz-inputs/adr0212-fuzz-base-tag-list.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0xf6, 0x50, 0x50, 0xf8, 0x00, 0x00];

const BASE: Tag = Tag::new(b"BASE");

/// The smallest reproduction of ADR 0212: version 1.0, a horizontal Axis
/// at offset 8 whose BaseTagList at offset 12 counts 5 tags and has none,
/// and a null BaseScriptList.
const TAGS_WITHOUT_ARRAY: [u8; 14] = [
    0x00, 0x01, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00, 0x05,
];

fn malformed() -> Result<Vec<u8>, SubsetError> {
    Err(SubsetError::Malformed { tag: BASE })
}

fn glyphs() -> Input {
    Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, 3))
}

fn with_base(base: &[u8]) -> Vec<u8> {
    font_with(vec![(b"BASE", base.to_vec())])
}

fn run(base: &[u8], input: &Input) -> Result<Vec<u8>, SubsetError> {
    subset(&Font::new(&with_base(base), 0).unwrap(), input)
}

/// The output BASE after checking that the validator reports no `Error`
/// on it (I1).
fn output_base(name: &str, base: &[u8]) -> Option<Vec<u8>> {
    let font = with_base(base);
    fixture_input::export(name, &font).unwrap();
    let out = subset(&Font::new(&font, 0).unwrap(), &glyphs()).unwrap();
    let s = Sfnt::new(&out).unwrap();
    validate::sfnt(&s, &mut |d| {
        assert!(
            !(d.table == BASE && d.severity == Severity::Error),
            "{name}: {d:?}"
        );
    });
    s.table(BASE).map(<[u8]>::to_vec)
}

/// The source BASE passes the validator with no `Error`.
fn assert_source_valid(name: &str, base: &[u8]) {
    let font = with_base(base);
    let s = Sfnt::new(&font).unwrap();
    validate::sfnt(&s, &mut |d| {
        assert!(
            !(d.table == BASE && d.severity == Severity::Error),
            "{name}: {d:?}"
        );
    });
}

fn coord_axis(script: ScriptSpec) -> AxisSpec {
    AxisSpec {
        tags: Some(vec![*b"romn"]),
        scripts: Some(vec![(*b"latn", Some(script))]),
    }
}

/// One BaseValues coordinate, the last structure of the table.
fn last_coord(coord: Coord) -> Vec<u8> {
    base(
        Some(&coord_axis(ScriptSpec {
            values: Some((0, vec![Some(coord)])),
            ..ScriptSpec::default()
        })),
        None,
    )
}

/// The valid BASE of the boundary table: BaseTagList of one tag, a
/// BaseScriptList, the default MinMax and format 1 coordinates.
fn valid_base() -> Vec<u8> {
    base(
        Some(&coord_axis(ScriptSpec {
            values: Some((0, vec![Some(Coord::F1(-120))])),
            default_min_max: Some(MinMaxSpec {
                min: Some(Coord::F1(-200)),
                max: Some(Coord::F1(800)),
                features: vec![],
            }),
            lang_sys: vec![],
        })),
        None,
    )
}

/// Version 1.0 with a horizontal Axis whose BaseTagList, the last
/// structure, is `tags` and whose BaseScriptList is null.
fn tag_list_base(tags: &[u8]) -> Vec<u8> {
    let mut t = vec![0, 1, 0, 0, 0, 8, 0, 0, 0, 4, 0, 0];
    t.extend_from_slice(tags);
    t
}

/// `t` with the 16-bit value at `at` set to `v`.
fn patch(mut t: Vec<u8>, at: usize, v: u16) -> Vec<u8> {
    t[at..at + 2].copy_from_slice(&v.to_be_bytes());
    t
}

/// The valid rows of the boundary table, by name.
fn valid_rows() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("adr0212-valid.ttf", valid_base()),
        ("adr0212-tags0-fit.ttf", tag_list_base(&[0, 0])),
        (
            "adr0212-tags1-fit.ttf",
            tag_list_base(&[0, 1, b'r', b'o', b'm', b'n']),
        ),
        ("adr0212-coord1-fit.ttf", last_coord(Coord::F1(-120))),
        (
            "adr0212-device1-fit.ttf",
            last_coord(Coord::F3(-120, Some(device(12, 12, 1, &[0x1000])))),
        ),
    ]
}

/// The rows of the boundary table that are `Malformed`, by name.
fn malformed_rows() -> Vec<(&'static str, Vec<u8>)> {
    let coord1 = last_coord(Coord::F1(-120));
    // The Axis is at offset 8, its BaseScriptList offset at 10.
    let with_scripts = base(
        Some(&AxisSpec {
            tags: None,
            scripts: coord_axis(ScriptSpec::default()).scripts,
        }),
        None,
    );
    let mut tags_after_scripts = with_scripts.clone();
    let tags_at = (tags_after_scripts.len() - 8) as u16;
    tags_after_scripts.extend_from_slice(&[0, 5]);
    let tags_after_scripts = patch(tags_after_scripts, 8, tags_at);
    let with_tags = tag_list_base(&[0, 0]);
    let len = with_tags.len() as u16;
    // The empty MinMax and the empty BaseScript are the last 6 bytes;
    // their counts are the last 2.
    let empty_min_max = base(
        Some(&coord_axis(ScriptSpec {
            default_min_max: Some(MinMaxSpec::default()),
            ..ScriptSpec::default()
        })),
        None,
    );
    let empty_script = base(Some(&coord_axis(ScriptSpec::default())), None);
    vec![
        ("tags1-short", tag_list_base(&[0, 1, b'r', b'o', b'm'])),
        ("tags5-no-array", TAGS_WITHOUT_ARRAY.to_vec()),
        ("tags5-with-scripts", tags_after_scripts),
        ("scripts-outside", patch(with_tags.clone(), 10, 0x100)),
        ("scripts-at-end", patch(with_tags, 10, len - 8)),
        ("coord1-short", coord1[..coord1.len() - 1].to_vec()),
        ("coord-format5", last_coord(Coord::Raw(vec![0, 5, 0, 0]))),
        (
            "device1-short",
            last_coord(Coord::F3(-120, Some(device(12, 12, 1, &[])))),
        ),
        ("feat-min-max-count", {
            let at = empty_min_max.len() - 2;
            patch(empty_min_max, at, 1)
        }),
        ("lang-sys-count", {
            let at = empty_script.len() - 2;
            patch(empty_script, at, 1)
        }),
    ]
}

#[test]
fn adr0212_i2_fuzz_input_base_tag_list_is_malformed() {
    let font = Font::new(FUZZ_BASE_TAG_LIST, 0).unwrap();
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    assert_eq!((flags, first), (0xf650, 20728));
    assert_eq!((FUZZ_CONFIG[4], FUZZ_CONFIG[5]), (0, 0));
    let input = Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20));
    // Bit 15 of the flags pins every axis; the font has no fvar.
    let input = input
        .with_all_axes_pinned_to_default(&font)
        .unwrap_or(input);
    assert_eq!(subset(&font, &input), malformed());
}

#[test]
fn adr0212_i2_axis_tree_harfbuzz_rejects_is_malformed() {
    for (name, body) in malformed_rows() {
        let font = with_base(&body);
        fixture_input::export(&format!("adr0212-{name}.ttf"), &font).unwrap();
        let result = subset(&Font::new(&font, 0).unwrap(), &glyphs());
        assert_eq!(result, malformed(), "{name}");
    }
}

#[test]
fn adr0212_i2_vertical_axis_is_checked() {
    // The 14-byte reproduction with its Axis moved to the vertical slot.
    let body = patch(patch(TAGS_WITHOUT_ARRAY.to_vec(), 4, 0), 6, 8);
    assert_eq!(run(&body, &glyphs()), malformed());
}

#[test]
fn adr0212_i2_records_of_scripts_not_kept_are_checked() {
    // The broken coordinate is under a script the plan drops.
    let input = glyphs().map_set(SetKind::LayoutScripts, |s| {
        s.clear();
        s.add(Tag::new(b"cyrl").to_u32());
    });
    let body = last_coord(Coord::Raw(vec![0, 5, 0, 0]));
    assert_eq!(run(&body, &input), malformed());
}

#[test]
fn adr0212_i1_valid_axis_tree_has_no_error() {
    for (name, body) in valid_rows() {
        assert_source_valid(name, &body);
        output_base(name, &body);
    }
}

#[test]
fn adr0212_i3_valid_base_keeps_its_bytes() {
    let expected: Vec<(&str, Option<&[u8]>)> = vec![
        ("adr0212-valid.ttf", Some(EXPECTED_VALID)),
        ("adr0212-tags0-fit.ttf", Some(EXPECTED_TAGS0)),
        ("adr0212-tags1-fit.ttf", Some(EXPECTED_TAGS1)),
        ("adr0212-coord1-fit.ttf", Some(EXPECTED_COORD1)),
        ("adr0212-device1-fit.ttf", Some(EXPECTED_DEVICE1)),
    ];
    for ((name, body), (expected_name, expected)) in valid_rows().into_iter().zip(expected) {
        assert_eq!(name, expected_name);
        assert_eq!(output_base(name, &body).as_deref(), expected, "{name}");
    }
}

/// Outside the inputs of I1 to I3: a dropped BASE is not checked.
#[test]
fn adr0212_i2_scope_dropped_base_is_not_checked() {
    let input = glyphs().map_set(SetKind::DropTables, |s| s.add(BASE.to_u32()));
    let out = run(&TAGS_WITHOUT_ARRAY, &input).unwrap();
    assert!(Sfnt::new(&out).unwrap().table(BASE).is_none());
}

/// Outside the inputs of I1 to I3: a BASE in `NoSubsetTables` is copied
/// as before.
#[test]
fn adr0212_i2_scope_no_subset_base_is_copied() {
    let input = glyphs().map_set(SetKind::NoSubsetTables, |s| s.add(BASE.to_u32()));
    let out = run(&TAGS_WITHOUT_ARRAY, &input).unwrap();
    assert_eq!(
        Sfnt::new(&out).unwrap().table(BASE),
        Some(&TAGS_WITHOUT_ARRAY[..])
    );
}

/// The output BASE of each valid row, recorded with the implementation
/// before ADR 0212.
const EXPECTED_VALID: &[u8] = &[
    0, 1, 0, 0, 0, 8, 0, 0, 0, 42, 0, 4, 0, 1, 108, 97, 116, 110, 0, 8, 0, 20, 0, 6, 0, 0, 0, 10,
    0, 6, 0, 0, 0, 1, 3, 32, 0, 1, 255, 56, 0, 0, 0, 1, 0, 6, 0, 1, 255, 136, 0, 1, 114, 111, 109,
    110,
];
const EXPECTED_TAGS0: &[u8] = &[0, 1, 0, 0, 0, 8, 0, 0, 0, 4, 0, 0, 0, 0];
const EXPECTED_TAGS1: &[u8] = &[0, 1, 0, 0, 0, 8, 0, 0, 0, 4, 0, 0, 0, 1, 114, 111, 109, 110];
const EXPECTED_COORD1: &[u8] = &[
    0, 1, 0, 0, 0, 8, 0, 0, 0, 28, 0, 4, 0, 1, 108, 97, 116, 110, 0, 8, 0, 6, 0, 0, 0, 0, 0, 0, 0,
    1, 0, 6, 0, 1, 255, 136, 0, 1, 114, 111, 109, 110,
];
const EXPECTED_DEVICE1: &[u8] = &[
    0, 1, 0, 0, 0, 8, 0, 0, 0, 38, 0, 4, 0, 1, 108, 97, 116, 110, 0, 8, 0, 6, 0, 0, 0, 0, 0, 0, 0,
    1, 0, 6, 0, 3, 255, 136, 0, 6, 0, 12, 0, 12, 0, 1, 16, 0, 0, 1, 114, 111, 109, 110,
];
