//! sofel ADR 0109: the `Unsupported` left after ADR 0022. Broken Device
//! and VariationIndex tables are `Malformed` (I1); valid fonts that
//! reached `Unsupported` match HarfBuzz 15.1.0 where it writes a font
//! (I3, the outputs in `data/`) and stay `Unsupported` where it fails
//! (I4, checked against `hb-dump` by `sofel-conformance`'s
//! `adr0109_harfbuzz`).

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
mod fonts;

use std::collections::BTreeMap;

use build::device;
use fonts::*;
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

fn glyphs(ids: &[u32]) -> Input {
    Input::new().map_set(SetKind::Glyphs, |set| ids.iter().for_each(|&g| set.add(g)))
}

/// Subsets `input` of `font` and compares the bytes with HarfBuzz's
/// output for the same arguments, `expected` (see `data/README.md`).
fn assert_harfbuzz(name: &str, font: &[u8], input: &Input, expected: &[u8]) {
    fixture_input::export(name, font).unwrap();
    let source = Font::new(font, 0).unwrap();
    let output = subset(&source, input).unwrap();
    assert!(output == expected, "{name} differs from HarfBuzz's output");
}

fn unsupported(font: &[u8], input: &Input) -> Option<Tag> {
    match subset(&Font::new(font, 0).unwrap(), input) {
        Err(SubsetError::Unsupported { tag, .. }) => Some(tag),
        _ => None,
    }
}

#[test]
fn adr0109_i1_base_unknown_device_format_is_malformed() {
    let data = font_with(vec![(b"BASE", base_with_device(device(0, 0, 4, &[])))]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        subset(&font, &glyphs(&[1])),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"BASE")
        })
    );
}

#[test]
fn adr0109_i1_base_index_without_row_is_malformed() {
    let data = font_with(vec![(b"BASE", base_with_device(device(0, 5, 0x8000, &[])))]);
    let font = Font::new(&data, 0).unwrap();
    assert_eq!(
        subset(&font, &glyphs(&[1])),
        Err(SubsetError::Malformed {
            tag: Tag::new(b"BASE")
        })
    );
    // A row that exists is kept.
    let data = font_with(vec![(b"BASE", base_with_device(device(0, 2, 0x8000, &[])))]);
    assert!(subset(&Font::new(&data, 0).unwrap(), &glyphs(&[1])).is_ok());
}

#[test]
fn adr0109_i3_later_minor_versions_are_read_as_the_last_known() {
    assert_harfbuzz(
        "adr0109-gsub13-hb15.ttf",
        &font_with(vec![(b"GSUB", gsub_minor(0x0001_0003))]),
        &glyphs(&[1, 2, 3, 4, 5]),
        include_bytes!("data/adr0109-gsub13-hb15.ttf"),
    );
    assert_harfbuzz(
        "adr0109-gdef15-hb15.ttf",
        &font_with(vec![(b"GDEF", gdef_minor(0x0001_0005))]),
        &glyphs(&[1, 2, 3, 4, 5]),
        include_bytes!("data/adr0109-gdef15-hb15.ttf"),
    );
    assert_harfbuzz(
        "adr0109-fv12-hb15.ttf",
        &font_with(vec![(
            b"GSUB",
            gsub_condition(0x0001_0002, axis_condition(0x2000, 0x4000)),
        )]),
        &glyphs(&[1, 2, 3, 4, 5]),
        include_bytes!("data/adr0109-fv12-hb15.ttf"),
    );
}

#[test]
fn adr0109_i3_narrow_context_rule_with_wide_mapped_glyph() {
    // HarfBuzz keeps format 1 and stores the low 16 bits of glyph 70000.
    let input = glyphs(&[1, 2, 3]).with_glyph_mapping(BTreeMap::from([(3, 70000)]));
    assert_harfbuzz(
        "adr0109-context1-hb15.ttf",
        &bare_font(vec![(b"GSUB", gsub_context1(3))]),
        &input,
        include_bytes!("data/adr0109-context1-hb15.ttf"),
    );
}

#[test]
fn adr0109_i3_pinned_conditions_other_than_format_1() {
    let cases: [(&str, Vec<u8>, &[u8]); 4] = [
        (
            "adr0109-cond-value-pin-hb15.ttf",
            value_condition(-7, 2),
            include_bytes!("data/adr0109-cond-value-pin-hb15.ttf"),
        ),
        (
            "adr0109-cond-and-pin-hb15.ttf",
            boolean_condition(3, value_condition(-7, 2)),
            include_bytes!("data/adr0109-cond-and-pin-hb15.ttf"),
        ),
        (
            "adr0109-cond-or-pin-hb15.ttf",
            boolean_condition(4, value_condition(3, 1)),
            include_bytes!("data/adr0109-cond-or-pin-hb15.ttf"),
        ),
        (
            "adr0109-cond-not-pin-hb15.ttf",
            boolean_condition(5, value_condition(-7, 2)),
            include_bytes!("data/adr0109-cond-not-pin-hb15.ttf"),
        ),
    ];
    for (name, condition, expected) in cases {
        let font = condition_font(condition);
        let input = glyphs(&[1, 2, 3])
            .with_all_axes_pinned_to_default(&Font::new(&font, 0).unwrap())
            .unwrap();
        assert_harfbuzz(name, &font, &input, expected);
    }
}

#[test]
fn pinning_value_conditions_away_from_the_default_is_deferred() {
    let font = condition_font(value_condition(-7, 2));
    let input = glyphs(&[1, 2, 3])
        .with_axis_pinned(Tag::new(b"wght"), 500.0, &Font::new(&font, 0).unwrap())
        .unwrap();
    assert_eq!(unsupported(&font, &input), Some(Tag::new(b"GSUB")));
}

#[test]
fn adr0109_i3_base_paint_retained_through_paint_glyph() {
    let cases: [(&str, Vec<u8>, Vec<u8>, &[u8]); 4] = [
        (
            "adr0109-colr-pg-nov-hb15.ttf",
            paint_solid(),
            paint_var_solid(u32::MAX),
            include_bytes!("data/adr0109-colr-pg-nov-hb15.ttf"),
        ),
        (
            "adr0109-colr-pg-static-hb15.ttf",
            paint_solid(),
            paint_solid(),
            include_bytes!("data/adr0109-colr-pg-static-hb15.ttf"),
        ),
        (
            "adr0109-colr-pg-shared-hb15.ttf",
            paint_var_solid(1),
            paint_var_solid(1),
            include_bytes!("data/adr0109-colr-pg-shared-hb15.ttf"),
        ),
        (
            // HarfBuzz drops COLR: the base paint of 'B' has an index
            // that its plan does not map.
            "adr0109-colr-pg-other-hb15.ttf",
            paint_var_solid(0),
            paint_var_solid(1),
            include_bytes!("data/adr0109-colr-pg-other-hb15.ttf"),
        ),
    ];
    for (name, a, b, expected) in cases {
        assert_harfbuzz(name, &colr_font(a, b), &glyphs(&[1]), expected);
    }
}

#[test]
fn base_paint_retained_through_paint_glyph_with_an_unmapped_palette_entry_fails() {
    // HarfBuzz's closure maps no palette entry of the paint of 'B' either
    // and fails (`sofel-conformance`'s `adr0109_harfbuzz`).
    let entry_0 = build::Buf::new().u8(2).u16(0).u16(0x4000).done();
    let font = colr_font(entry_0, paint_var_solid(1));
    assert_eq!(
        subset(&Font::new(&font, 0).unwrap(), &glyphs(&[1])),
        Err(SubsetError::Failed {
            tag: Tag::new(b"COLR")
        })
    );
}

#[test]
fn adr0109_i3_cid_global_subroutine_called_from_two_font_dicts() {
    let cases: [(&str, bool, &[u32], Flags, &[u8]); 6] = [
        (
            "adr0109-cff1-cid-hb15.otf",
            true,
            &[1, 2],
            Flags::DEFAULT,
            include_bytes!("data/adr0109-cff1-cid-hb15.otf"),
        ),
        (
            "adr0109-cff1-cid-gid2-hb15.otf",
            true,
            &[2],
            Flags::DEFAULT,
            include_bytes!("data/adr0109-cff1-cid-gid2-hb15.otf"),
        ),
        (
            "adr0109-cff1-cid-no-hinting-hb15.otf",
            true,
            &[1, 2],
            Flags::NO_HINTING,
            include_bytes!("data/adr0109-cff1-cid-no-hinting-hb15.otf"),
        ),
        (
            "adr0109-cff1-cid-gid2-no-hinting-hb15.otf",
            true,
            &[2],
            Flags::NO_HINTING,
            include_bytes!("data/adr0109-cff1-cid-gid2-no-hinting-hb15.otf"),
        ),
        (
            "adr0109-cff1-cid-equal-hb15.otf",
            false,
            &[1, 2],
            Flags::DEFAULT,
            include_bytes!("data/adr0109-cff1-cid-equal-hb15.otf"),
        ),
        (
            "adr0109-cff1-cid-equal-no-hinting-hb15.otf",
            false,
            &[1, 2],
            Flags::NO_HINTING,
            include_bytes!("data/adr0109-cff1-cid-equal-no-hinting-hb15.otf"),
        ),
    ];
    for (name, fd1_local0, ids, flags, expected) in cases {
        let font = cff1_cid_shared_global(fd1_local0);
        assert_harfbuzz(name, &font, &glyphs(ids).with_flags(flags), expected);
    }
}

#[test]
fn adr0109_i4_cff2_call_operand_from_the_caller() {
    for second in [-107, -106] {
        let font = cff2_caller_operand(second);
        for flags in [Flags::DEFAULT, Flags::NO_HINTING] {
            let input = glyphs(&[1, 2]).with_flags(flags);
            assert_eq!(unsupported(&font, &input), Some(Tag::new(b"CFF2")));
        }
    }
}
