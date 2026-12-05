//! GSUB and GPOS mark filtering through a prepared ShapePlan.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

mod support;

use sofel_font::Font;
use sofel_shape::{shape, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer};
use support::{font, gdef, lookup, simple_layout, single_pos, single_subst};

#[derive(Debug, PartialEq)]
struct Shaped {
    info: Vec<(u32, u32, u32)>,
    positions: Vec<(i32, i32, i32, i32)>,
}

fn gdef_with_set(mark: u16) -> Vec<u8> {
    let mut table = gdef(&[(1, 1), (2, 3)]);
    table[0..4].copy_from_slice(&0x0001_0002u32.to_be_bytes());
    table[4..6].copy_from_slice(&14u16.to_be_bytes());
    table.splice(12..12, [0, 0]);
    let mark_set_offset = u16::try_from(table.len()).unwrap();
    table[12..14].copy_from_slice(&mark_set_offset.to_be_bytes());
    let coverage = support::coverage(&[mark]);
    table.extend([0, 1, 0, 1, 0, 0, 0, 8]);
    table.extend(coverage);
    table
}

fn run(data: &[u8]) -> Shaped {
    let font = Font::new(data, 0).unwrap();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let plan = ShapePlan::new(font.default_instance(), props, &[]);
    let mut input = UnicodeBuffer::new();
    input.push_utf8("a\u{301}".as_bytes(), 0, None);
    let output = shape(
        font.default_instance(),
        &Scale::unscaled(&font),
        &plan,
        input,
    );
    let info = output
        .glyph_infos()
        .iter()
        .map(|g| (g.glyph, g.cluster, g.flags.0))
        .collect();
    let pos = output
        .glyph_positions()
        .iter()
        .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
        .collect();
    Shaped {
        info,
        positions: pos,
    }
}

fn data(mark_set: u16, filtering: bool, gpos: bool) -> Vec<u8> {
    let mut l = if gpos {
        lookup(1, 0, vec![single_pos(&[2], 30, 0)])
    } else {
        lookup(1, 0, vec![single_subst(&[(2, 3)])])
    };
    l.mark_set = filtering.then_some(0);
    let tag = if gpos { b"GPOS" } else { b"GSUB" };
    let feature = if gpos { b"mark" } else { b"ccmp" };
    font(
        4,
        &[(0x61, 1), (0x301, 2)],
        &[500, 500, 0, 500],
        vec![
            (b"GDEF", gdef_with_set(mark_set)),
            (tag, simple_layout(&[feature], vec![l])),
        ],
    )
}

#[test]
fn adr0122_i3_gsub_mark_filter_preserves_glyph_cluster_position_and_flags() {
    let included = run(&data(2, true, false));
    let excluded = run(&data(3, true, false));
    let no_filter = run(&data(3, false, false));
    assert_eq!(
        included.info.iter().map(|g| g.0).collect::<Vec<_>>(),
        [1, 3]
    );
    assert_eq!(
        excluded.info.iter().map(|g| g.0).collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(included, no_filter);
    assert_eq!(
        included.info.iter().map(|g| g.1).collect::<Vec<_>>(),
        excluded.info.iter().map(|g| g.1).collect::<Vec<_>>()
    );
}

#[test]
fn adr0122_i3_gpos_mark_filter_preserves_glyph_cluster_position_and_flags() {
    let included = run(&data(2, true, true));
    let excluded = run(&data(3, true, true));
    let no_filter = run(&data(3, false, true));
    assert_eq!(included.info, excluded.info);
    assert_eq!(included.info, no_filter.info);
    assert_eq!(included.positions, no_filter.positions);
    assert_eq!(included.positions[1].2 - excluded.positions[1].2, 30);
}
