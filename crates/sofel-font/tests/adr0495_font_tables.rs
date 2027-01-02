//! Integration tests for root ADR 0495 I3 (`FontTables::collect` `u32` tag switch).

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
fn adr0495_i3_font_tables_collect_wide_and_duplicate_tags() {
    // Wide tables (`MAXP`, `HHEA`, `HMTX`) alongside narrow tables, plus duplicate `hhea`
    // and `HHEA` records (different offsets and lengths) where the first record wins.
    let mut hhea_wide = hhea(0);
    hhea_wide[6..8].copy_from_slice(&900i16.to_be_bytes());
    hhea_wide.pop();
    hhea_wide.pop();
    hhea_wide.extend_from_slice(&6u32.to_be_bytes());

    let mut hhea_wide_dup = hhea_wide.clone();
    hhea_wide_dup[4..6].copy_from_slice(&321i16.to_be_bytes());
    let wide_len = hhea_wide_dup.len();
    hhea_wide_dup[wide_len - 4..].copy_from_slice(&1u32.to_be_bytes());
    hhea_wide_dup.extend_from_slice(&[0u8; 4]);

    let hhea_narrow = hhea(4);
    let mut hhea_narrow_dup = hhea(1);
    hhea_narrow_dup[4..6].copy_from_slice(&333i16.to_be_bytes());
    hhea_narrow_dup.extend_from_slice(&[0u8; 4]);

    let maxp_wide = [0, 0, 0x50, 0, 0, 0, 6]; // version 0.5, 24-bit numGlyphs = 6
    let hmtx_wide = hmtx(&[(720, 15); 6], &[]);
    let bytes = sfnt(&[
        (b"HHEA", hhea_wide.clone()),
        (b"HHEA", hhea_wide_dup),
        (b"HMTX", hmtx_wide),
        (b"MAXP", maxp_wide.to_vec()),
        (b"head", head(build::HeadSpec::default())),
        (b"hhea", hhea_narrow.clone()),
        (b"hhea", hhea_narrow_dup.clone()),
        (b"hmtx", hmtx(&[(500, 10); 4], &[])),
        (b"maxp", maxp05(4)),
    ]);
    let font = Font::new(&bytes, 0).expect("font opens");
    assert_eq!(font.num_glyphs(), 6);
    assert_eq!(font.default_instance().h_extents().ascender, 800);
    assert_eq!(
        font.default_instance()
            .advance(sofel_font::read::GlyphId(5)),
        720
    );
    assert_eq!(font.table(Tag::new(b"HHEA")), Some(hhea_wide.as_slice()));
    assert_eq!(font.table(Tag::new(b"hhea")), Some(hhea_narrow.as_slice()));
    assert!(font.table(Tag::new(b"MAXP")).is_some());
    assert!(font.table(Tag::new(b"HMTX")).is_some());

    // Narrow-only font with duplicate `hhea` verifies `FontTables::collect` keeps the first `hhea`.
    let narrow_bytes = sfnt(&[
        (b"head", head(build::HeadSpec::default())),
        (b"hhea", hhea_narrow.clone()),
        (b"hhea", hhea_narrow_dup),
        (
            b"hmtx",
            hmtx(&[(500, 10), (510, 10), (520, 10), (530, 10)], &[]),
        ),
        (b"maxp", maxp05(4)),
    ]);
    let narrow_font = Font::new(&narrow_bytes, 0).expect("narrow font opens");
    assert_eq!(narrow_font.default_instance().h_extents().ascender, 800);
    assert_eq!(
        narrow_font
            .default_instance()
            .advance(sofel_font::read::GlyphId(3)),
        530
    );
    assert_eq!(
        narrow_font.table(Tag::new(b"hhea")),
        Some(hhea_narrow.as_slice())
    );
}
