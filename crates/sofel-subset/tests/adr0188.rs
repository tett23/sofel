//! Root ADR 0188: the output `head` must have an `indexToLocFormat` of 0
//! or 1. When the output `head` copies a source value that is neither,
//! subsetting is `Malformed { tag: head }` (I2); otherwise the output
//! value is 0 or 1 (I1), and a copied 0 or 1 is kept (I3).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::Font;
use sofel_font::read::sfnt::Sfnt;
use sofel_font::read::{Kind, Tag, validate};
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

/// The font of the `subset` fuzz target's input in PR #501's CI
/// (`crash-668d8dc0c6f7a6e3f7a97d301823f34d99e6ef99`, 251 bytes) without
/// its first six bytes of flags and sets: no `glyf`, and a `head` whose
/// `indexToLocFormat` is 0xF600 (-2560).
const FUZZ_HEAD_LOC_FORMAT: &[u8] = include_bytes!("fuzz-inputs/adr0188-fuzz-head-loc-format.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x86, 0x5d, 0x0a, 0xe8, 0x00, 0x00];

const HEAD: Tag = Tag::new(b"head");

fn malformed_head() -> Result<Vec<u8>, SubsetError> {
    Err(SubsetError::Malformed { tag: HEAD })
}

/// Writes `loc` at offset 50 and `data_format` at offset 52 of the `head`
/// of `tables`.
fn patch_head(tables: &mut [(&'static [u8; 4], Vec<u8>)], loc: i16, data_format: i16) {
    let head = &mut tables.iter_mut().find(|(t, _)| *t == b"head").unwrap().1;
    head[50..52].copy_from_slice(&loc.to_be_bytes());
    head[52..54].copy_from_slice(&data_format.to_be_bytes());
}

/// The sample font of `sofel-read`'s builders (head, hhea, hmtx, maxp,
/// cmap and others, no glyf) with `indexToLocFormat` `loc`.
fn no_glyf(loc: i16) -> Vec<u8> {
    let mut t = sample_tables();
    patch_head(&mut t, loc, 0);
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

/// The sample font with a glyf and a short loca of 28 glyphs, and with
/// `indexToLocFormat` `loc` and `glyphDataFormat` `data_format`.
fn with_glyf(loc: i16, data_format: i16) -> Vec<u8> {
    let a = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(100, 0), Pt::On(100, 100)]],
        false,
        &[1, 2],
    );
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in 0..28 {
        loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());
        if g < 2 {
            glyf.extend_from_slice(&a);
            if glyf.len() % 2 == 1 {
                glyf.push(0);
            }
        }
    }
    loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());
    let mut t = sample_tables();
    t.push((b"glyf", glyf));
    t.push((b"loca", loca));
    patch_head(&mut t, loc, data_format);
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

fn glyphs() -> Input {
    Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, 3))
}

fn with_tables(input: Input, kind: SetKind, tags: &[&[u8; 4]]) -> Input {
    input.map_set(kind, |s| {
        tags.iter().for_each(|t| s.add(Tag::new(t).to_u32()));
    })
}

fn run(font: &[u8], input: &Input) -> Result<Vec<u8>, SubsetError> {
    subset(&Font::new(font, 0).unwrap(), input)
}

/// The output `indexToLocFormat`, or `None` without a `head`, after
/// checking that the validator reports no `InvalidIndexToLocFormat`.
fn output_loc_format(out: &[u8]) -> Option<i16> {
    let s = Sfnt::new(out).unwrap();
    validate::sfnt(&s, &mut |d| {
        assert!(
            !matches!(d.kind, Kind::InvalidIndexToLocFormat { .. }),
            "{d:?}"
        );
    });
    s.table(HEAD).map(|h| i16::from_be_bytes([h[50], h[51]]))
}

#[test]
fn adr0188_i2_fuzz_input_head_loc_format_is_malformed() {
    let font = Font::new(FUZZ_HEAD_LOC_FORMAT, 0).unwrap();
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let input = Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20));
    // Bit 15 of the flags pins every axis.
    let input = input
        .with_all_axes_pinned_to_default(&font)
        .unwrap_or(input);
    assert_eq!(subset(&font, &input), malformed_head());
    assert_eq!(subset(&font, &Input::new()), malformed_head());
}

#[test]
fn adr0188_i2_no_glyf_invalid_loc_format_is_malformed() {
    for loc in [2, -1, -2560] {
        assert_eq!(run(&no_glyf(loc), &glyphs()), malformed_head(), "{loc}");
    }
}

#[test]
fn adr0188_i2_no_subset_head_invalid_loc_format_is_malformed() {
    let input = with_tables(glyphs(), SetKind::NoSubsetTables, &[b"head"]);
    assert_eq!(run(&no_glyf(2), &input), malformed_head());
    assert_eq!(run(&with_glyf(-1, 0), &input), malformed_head());
}

#[test]
fn adr0188_i2_dropped_glyf_invalid_loc_format_is_malformed() {
    let input = with_tables(glyphs(), SetKind::DropTables, &[b"glyf"]);
    assert_eq!(run(&with_glyf(2, 0), &input), malformed_head());
}

#[test]
fn adr0188_i2_no_subset_glyf_loca_head_invalid_loc_format_is_malformed() {
    let input = with_tables(
        glyphs(),
        SetKind::NoSubsetTables,
        &[b"glyf", b"loca", b"head"],
    );
    assert_eq!(run(&with_glyf(2, 0), &input), malformed_head());
}

#[test]
fn adr0188_i1_i3_no_glyf_valid_loc_format_is_kept() {
    for loc in [0, 1] {
        let out = run(&no_glyf(loc), &glyphs()).unwrap();
        assert_eq!(output_loc_format(&out), Some(loc));
    }
}

#[test]
fn adr0188_i1_no_subset_head_valid_loc_format_is_kept() {
    let input = with_tables(glyphs(), SetKind::NoSubsetTables, &[b"head"]);
    let out = run(&no_glyf(1), &input).unwrap();
    assert_eq!(output_loc_format(&out), Some(1));
}

#[test]
fn adr0188_i1_glyf_writes_its_loca_format() {
    // Root ADR 0215: a negative `indexToLocFormat` is over 1 as unsigned
    // and leaves no head, so the source here is 1 over a short loca.
    let out = run(&with_glyf(1, 0), &glyphs()).unwrap();
    let loc = output_loc_format(&out);
    assert!(matches!(loc, Some(0 | 1)), "{loc:?}");
}

#[test]
fn adr0188_i1_glyf_over_one_formats_leave_no_head() {
    // Root ADR 0215: -1 is 0xFFFF as unsigned.
    for (loc, data_format) in [(2, 0), (0, 2), (-1, 0), (0, -1)] {
        let out = run(&with_glyf(loc, data_format), &glyphs()).unwrap();
        assert_eq!(output_loc_format(&out), None, "{loc} {data_format}");
    }
}
