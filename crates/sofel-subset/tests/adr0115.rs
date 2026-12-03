//! sofel ADR 0115 (FeatureVariations): conditions of formats 2 to 5 are
//! evaluated at any pinned location and, with axes left variable,
//! classified and rewritten as HarfBuzz 15.1.0 does, ConditionValue
//! through GDEF's variation index map. The outputs in `data/` are
//! HarfBuzz's for the same arguments (see `data/README.md`).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "support/fixture_input.rs"]
mod fixture_input;
#[path = "support/adr0109_fonts.rs"]
#[allow(dead_code)]
mod fonts;

use fonts::*;
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_subset::{Input, SetKind, subset};

fn glyphs(ids: &[u32]) -> Input {
    Input::new().map_set(SetKind::Glyphs, |set| ids.iter().for_each(|&g| set.add(g)))
}

/// The conditions: a ConditionValue of default -7 on the row whose
/// delta is 9 at the maximum, alone and under AND, OR and NOT.
fn conditions() -> [(&'static str, Vec<u8>); 4] {
    [
        ("value", value_condition(-7, 2)),
        ("and", boolean_condition(3, value_condition(-7, 2))),
        ("or", boolean_condition(4, value_condition(-7, 2))),
        ("not", boolean_condition(5, value_condition(-7, 2))),
    ]
}

#[test]
fn adr0115_i1_conditions_other_than_format_1_match_harfbuzz_away_from_the_default() {
    let expected: [(&str, &[u8]); 12] = [
        (
            "adr0115-value-pin900-hb15.ttf",
            include_bytes!("data/adr0115-value-pin900-hb15.ttf"),
        ),
        (
            "adr0115-value-pin500-hb15.ttf",
            include_bytes!("data/adr0115-value-pin500-hb15.ttf"),
        ),
        (
            "adr0115-value-range-hb15.ttf",
            include_bytes!("data/adr0115-value-range-hb15.ttf"),
        ),
        (
            "adr0115-and-pin900-hb15.ttf",
            include_bytes!("data/adr0115-and-pin900-hb15.ttf"),
        ),
        (
            "adr0115-and-pin500-hb15.ttf",
            include_bytes!("data/adr0115-and-pin500-hb15.ttf"),
        ),
        (
            "adr0115-and-range-hb15.ttf",
            include_bytes!("data/adr0115-and-range-hb15.ttf"),
        ),
        (
            "adr0115-or-pin900-hb15.ttf",
            include_bytes!("data/adr0115-or-pin900-hb15.ttf"),
        ),
        (
            "adr0115-or-pin500-hb15.ttf",
            include_bytes!("data/adr0115-or-pin500-hb15.ttf"),
        ),
        (
            "adr0115-or-range-hb15.ttf",
            include_bytes!("data/adr0115-or-range-hb15.ttf"),
        ),
        (
            "adr0115-not-pin900-hb15.ttf",
            include_bytes!("data/adr0115-not-pin900-hb15.ttf"),
        ),
        (
            "adr0115-not-pin500-hb15.ttf",
            include_bytes!("data/adr0115-not-pin500-hb15.ttf"),
        ),
        (
            "adr0115-not-range-hb15.ttf",
            include_bytes!("data/adr0115-not-range-hb15.ttf"),
        ),
    ];
    let wght = Tag::new(b"wght");
    for (kind, condition) in conditions() {
        let font = condition_font(condition);
        for location in ["pin900", "pin500", "range"] {
            fixture_input::export(&format!("adr0115-{kind}-{location}-hb15.ttf"), &font).unwrap();
        }
    }
    let mut checked = 0;
    for (kind, condition) in conditions() {
        let font = condition_font(condition);
        let source = Font::new(&font, 0).unwrap();
        let base = glyphs(&[1, 2, 3]);
        for (location, input) in [
            (
                "pin900",
                base.with_axis_pinned(wght, 900.0, &source).unwrap(),
            ),
            (
                "pin500",
                base.with_axis_pinned(wght, 500.0, &source).unwrap(),
            ),
            (
                "range",
                base.with_axis_range(wght, Some(400.0), Some(900.0), None, &source)
                    .unwrap(),
            ),
        ] {
            let name = format!("adr0115-{kind}-{location}-hb15.ttf");
            let (_, bytes) = expected.iter().find(|(n, _)| *n == name).unwrap();
            let output = subset(&source, &input).unwrap();
            assert!(output == *bytes, "{name} differs from HarfBuzz's output");
            checked += 1;
        }
    }
    assert_eq!(checked, expected.len());
}
