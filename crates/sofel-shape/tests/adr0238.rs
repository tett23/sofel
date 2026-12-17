//! Root ADR 0238: shaping with `crash-4fcea902` discards `GSUB` and returns
//! `[gid 1]`, matching HarfBuzz 15.1.0.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::layout::sanitize::{Admission, assess};
use sofel_shape::{Scale, SegmentProperties, ShapePlan, UnicodeBuffer, shape};

const CRASH_FONT: &[u8] = include_bytes!("fuzz-inputs/adr0238-single-subst-null-coverage.bin");

fn shape_glyph_ids(font_bytes: &[u8], text: &[u8]) -> Vec<u32> {
    let font = Font::new(font_bytes, 0).unwrap();
    let mut buffer = UnicodeBuffer::new();
    buffer.push_utf8(text, 0, None);
    let props = SegmentProperties::default().guess(&buffer, None);
    let plan = ShapePlan::new(font.default_instance(), props, &[]);
    let out = shape(
        font.default_instance(),
        &Scale::unscaled(&font),
        &plan,
        buffer,
    );
    out.glyph_infos().iter().map(|g| g.glyph).collect()
}

#[test]
fn adr0238_i3_discarded_gsub_with_null_single_coverage() {
    let font = Font::new(CRASH_FONT, 0).unwrap();
    let gsub = Tag::new(b"GSUB");
    assert_eq!(assess(gsub, font.table(gsub)), Admission::Discarded);
    assert!(font.shaping_table(gsub).is_none());
    assert_eq!(shape_glyph_ids(CRASH_FONT, b"A"), vec![1]);

    // Control 1: patching lookup 4's coverage offset at GSUB+190 from 0 to 26
    // (pointing to the valid format-1 Coverage at GSUB+214) accepts GSUB and
    // yields [gid 2].
    let mut patched_valid = CRASH_FONT.to_vec();
    let gsub_off = font
        .sfnt()
        .records()
        .find(|r| r.tag == gsub)
        .unwrap()
        .offset as usize;
    assert_eq!(
        &patched_valid[gsub_off + 188..gsub_off + 194],
        &[0, 1, 0, 0, 0, 0]
    );
    patched_valid[gsub_off + 190..gsub_off + 192].copy_from_slice(&26u16.to_be_bytes());
    let valid_font = Font::new(&patched_valid, 0).unwrap();
    assert_eq!(assess(gsub, valid_font.table(gsub)), Admission::Accepted);
    assert_eq!(shape_glyph_ids(&patched_valid, b"A"), vec![2]);

    // Control 2: changing that Coverage's format at GSUB+214 from 1 to 5
    // discards GSUB again and yields [gid 1].
    let mut patched_fmt5 = patched_valid;
    assert_eq!(&patched_fmt5[gsub_off + 214..gsub_off + 216], &[0, 1]);
    patched_fmt5[gsub_off + 215] = 5;
    let fmt5_font = Font::new(&patched_fmt5, 0).unwrap();
    assert_eq!(assess(gsub, fmt5_font.table(gsub)), Admission::Discarded);
    assert_eq!(shape_glyph_ids(&patched_fmt5, b"A"), vec![1]);
}
