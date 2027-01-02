//! Integration tests for root ADR 0496 I1 (`Font::shaping_tables` and `ShapingTables::table`).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{head, hhea, hmtx, maxp05, sfnt};
use sofel_font::Font;
use sofel_font::read::Tag;

#[test]
fn adr0496_i1_shaping_tables_and_table_u32_dispatch() {
    let gdef_valid = vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let gsub_valid = vec![0, 1, 0, 0, 0, 10, 0, 12, 0, 14, 0, 0, 0, 0, 0, 0];
    let gpos_valid = vec![0, 1, 0, 0, 0, 10, 0, 12, 0, 14, 0, 0, 0, 0, 0, 0];
    // Duplicate GSUB where the first record wins (valid) over a broken second GSUB.
    let bytes = sfnt(&[
        (b"head", head(build::HeadSpec::default())),
        (b"maxp", maxp05(2)),
        (b"hhea", hhea(2)),
        (b"hmtx", hmtx(&[(500, 10); 2], &[])),
        (b"GDEF", gdef_valid.clone()),
        (b"GSUB", gsub_valid.clone()),
        (b"GSUB", vec![0, 99, 0, 0]),
        (b"GPOS", gpos_valid.clone()),
    ]);
    let font = Font::new(&bytes, 0).expect("font opens");
    let tables = font.shaping_tables();
    assert_eq!(tables.gdef(), Some(gdef_valid.as_slice()));
    assert_eq!(tables.gsub(), Some(gsub_valid.as_slice()));
    assert_eq!(tables.gpos(), Some(gpos_valid.as_slice()));
    assert_eq!(tables.table(Tag::new(b"GDEF")), Some(gdef_valid.as_slice()));
    assert_eq!(tables.table(Tag::new(b"GSUB")), Some(gsub_valid.as_slice()));
    assert_eq!(tables.table(Tag::new(b"GPOS")), Some(gpos_valid.as_slice()));
    assert_eq!(tables.table(Tag::new(b"head")), None);
    assert_eq!(tables.table(Tag::new(b"kern")), None);

    let cached = font.with_shaping_tables();
    assert_eq!(cached.shaping_tables(), tables);
    assert_eq!(
        cached.shaping_table(Tag::new(b"GSUB")),
        Some(gsub_valid.as_slice())
    );
    assert_eq!(cached.shaping_table(Tag::new(b"head")), None);
}
