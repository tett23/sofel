//! Root ADR 0204 I3 and I4: with no horizontal header, or one whose
//! major version is not 1 or that is shorter than its fixed size,
//! `Instance::advance` is half of `hb_units_per_em()` for every glyph, as
//! HarfBuzz's `hb_ot_get_glyph_h_advances` gives and ADR 0010 decides.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::Font;
use sofel_font::read::GlyphId;

const NUM_GLYPHS: u32 = 28;

/// `sample_tables()` with hhea replaced by `hhea` (or removed for
/// `None`) and the head's unitsPerEm set to `upem`.
fn font_with(hhea: Option<Vec<u8>>, upem: u16) -> Vec<u8> {
    let mut tables: Vec<_> = sample_tables()
        .into_iter()
        .filter(|(t, _)| *t != b"hhea" && *t != b"head")
        .collect();
    if let Some(h) = hhea {
        tables.push((b"hhea", h));
    }
    tables.push((
        b"head",
        head(HeadSpec {
            units_per_em: upem,
            ..Default::default()
        }),
    ));
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

fn advances(data: &[u8]) -> Vec<u32> {
    let font = Font::new(data, 0).unwrap();
    let instance = font.default_instance();
    (0..NUM_GLYPHS + 2)
        .map(|g| instance.advance(GlyphId(g)))
        .collect()
}

fn with_major(major: u16) -> Vec<u8> {
    let mut h = hhea(20);
    h[0..2].copy_from_slice(&major.to_be_bytes());
    h
}

#[test]
fn adr0204_i3_invalid_or_missing_hhea_gives_half_em() {
    let short = hhea(20)[..35].to_vec();
    let cases = [
        ("major 0", Some(with_major(0))),
        ("major 2", Some(with_major(2))),
        ("major 0xFFFF", Some(with_major(0xFFFF))),
        ("35 bytes", Some(short)),
        ("no hhea", None),
    ];
    for (upem, half) in [(1000, 500), (2048, 1024), (10, 500)] {
        for (what, h) in cases.clone() {
            let data = font_with(h, upem);
            let font = Font::new(&data, 0).unwrap();
            assert_eq!(u32::from(font.hb_units_per_em()) / 2, half, "{what}");
            assert!(
                advances(&data).iter().all(|&a| a == half),
                "{what} upem {upem}: {:?}",
                advances(&data)
            );
        }
    }
}

#[test]
fn adr0204_i4_valid_hhea_keeps_advances() {
    // sample_tables: glyphs 0..20 advance 500 + g, the rest repeat the
    // last long metric, and past the glyph count the advance is 0.
    let want: Vec<u32> = (0..NUM_GLYPHS + 2)
        .map(|g| match g {
            0..20 => 500 + g,
            20..NUM_GLYPHS => 519,
            _ => 0,
        })
        .collect();
    let exact = hhea(20);
    assert_eq!(exact.len(), 36);
    let mut minor = hhea(20);
    minor[2..4].copy_from_slice(&1u16.to_be_bytes());
    for (what, h) in [("36 bytes", exact), ("minor 1", minor)] {
        assert_eq!(advances(&font_with(Some(h), 1000)), want, "{what}");
    }
}
