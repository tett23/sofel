//! Root ADR 0195: whether glyf or GLYF writes the output `head` is decided
//! by the presence of the table's record, not by whether its bytes lie
//! inside the file. With a glyf or GLYF record that is kept, an output
//! `head` is the one the outline table wrote (I1); without one, `head` is
//! the copy of the source (I2); and the output loca's length matches
//! maxp's `numGlyphs` and head's `indexToLocFormat` (I3).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::Font;
use sofel_font::read::sfnt::Sfnt;
use sofel_font::read::{Severity, Tag, validate};
use sofel_subset::{Flags, Input, SetKind, subset};

/// The font of the `subset` fuzz target's input in PR #515's CI
/// (`crash-5a9c5dd471176f916089573d795f8ff07827eee3`, 1663 bytes) without
/// its first six bytes of flags and sets: a glyf and a GLYF record whose
/// ranges lie outside the file, no loca, and a `head` whose
/// `indexToLocFormat` is 1.
const FUZZ_GLYF_OUTSIDE: &[u8] =
    include_bytes!("fuzz-inputs/adr0195-fuzz-glyf-record-outside-file.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x00, 0x01, 0x00, 0x00, 0x2b, 0x3b];

const HEAD: Tag = Tag::new(b"head");
const LOCA: Tag = Tag::new(b"loca");
const MAXP: Tag = Tag::new(b"maxp");

/// The input the fuzz target builds from `FUZZ_CONFIG`: flags 0x1, glyphs
/// 0 to 43 and Unicode 0x20 to 0x5B, both ends included.
fn fuzz_input() -> Input {
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let count = u32::from(FUZZ_CONFIG[4] & 0x7F);
    let chars = u32::from(FUZZ_CONFIG[5]);
    assert_eq!((flags, first, count, chars), (1, 0, 43, 59));
    Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first + count))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars))
}

fn glyphs() -> Input {
    Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, 3))
}

/// Rewrites the offset and length of the first record with `tag`.
fn set_record(font: &mut [u8], tag: &[u8; 4], offset: u32, length: u32) {
    let n = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let at = (0..n)
        .map(|i| 12 + 16 * i)
        .find(|&at| &font[at..at + 4] == tag)
        .unwrap();
    font[at + 8..at + 12].copy_from_slice(&offset.to_be_bytes());
    font[at + 12..at + 16].copy_from_slice(&length.to_be_bytes());
}

/// The sample font with an empty glyf and a short loca of 28 glyphs, a
/// `head` whose `indexToLocFormat` is 1, and the glyf record rewritten to
/// `offset` and `length`.
fn glyf_record_at(offset: u32, length: u32) -> Vec<u8> {
    let mut t = sample_tables_with_glyf();
    let head = &mut t.iter_mut().find(|(t, _)| *t == b"head").unwrap().1;
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let mut font = sfnt(&t);
    set_record(&mut font, b"glyf", offset, length);
    font
}

/// The sample font with a GLYF record outside the file and no glyf.
fn glyf_wide_record_outside() -> Vec<u8> {
    let mut t = sample_tables();
    let head = &mut t.iter_mut().find(|(t, _)| *t == b"head").unwrap().1;
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    t.push((b"GLYF", vec![0; 4]));
    t.sort_by_key(|(t, _)| **t);
    let mut font = sfnt(&t);
    let len = font.len() as u32;
    set_record(&mut font, b"GLYF", len - 2, 0x1000);
    font
}

fn loc_format(head: &[u8]) -> i16 {
    i16::from_be_bytes([head[50], head[51]])
}

/// Checks I3 on `out` and that the validator reports no `Error`.
fn check_output(out: &[u8]) {
    let s = Sfnt::new(out).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&s, &mut |d| {
        if d.severity == Severity::Error {
            errors.push(format!("{d:?}"));
        }
    });
    assert!(errors.is_empty(), "{errors:?}");
    if let (Some(head), Some(loca), Some(maxp)) = (s.table(HEAD), s.table(LOCA), s.table(MAXP)) {
        let n = usize::from(u16::from_be_bytes([maxp[4], maxp[5]]));
        let size = match loc_format(head) {
            0 => 2,
            1 => 4,
            v => panic!("indexToLocFormat {v}"),
        };
        assert_eq!(loca.len(), (n + 1) * size);
    }
}

/// The `indexToLocFormat` that matches the output loca's length.
fn loca_format_of(out: &[u8]) -> i16 {
    let s = Sfnt::new(out).unwrap();
    let maxp = s.table(MAXP).unwrap();
    let n = usize::from(u16::from_be_bytes([maxp[4], maxp[5]]));
    let len = s.table(LOCA).unwrap().len();
    match len / (n + 1) {
        2 => 0,
        4 => 1,
        _ => panic!("loca of {len} bytes for {n} glyphs"),
    }
}

fn output_head(out: &[u8]) -> Option<Vec<u8>> {
    Sfnt::new(out).unwrap().table(HEAD).map(<[u8]>::to_vec)
}

/// The output `head` with `checksumAdjustment`, which the sfnt writer
/// sets, zeroed.
fn output_head_without_adjustment(out: &[u8]) -> Option<Vec<u8>> {
    output_head(out).map(|mut h| {
        h[8..12].fill(0);
        h
    })
}

#[test]
fn adr0195_i1_i3_fuzz_input_head_matches_loca() {
    let font = Font::new(FUZZ_GLYF_OUTSIDE, 0).unwrap();
    let src = font.sfnt();
    let glyf = src.record(Tag::new(b"glyf")).unwrap();
    assert_eq!((glyf.offset, glyf.length), (18252, 1_497_759_744));
    assert!(src.table(Tag::new(b"glyf")).is_none());
    let glyf_wide = src.record(Tag::new(b"GLYF")).unwrap();
    assert_eq!((glyf_wide.offset, glyf_wide.length), (2597, 174_016_272));
    assert!(src.table(Tag::new(b"GLYF")).is_none());
    assert!(src.record(LOCA).is_none());
    let head = src.record(HEAD).unwrap();
    assert_eq!((head.offset, head.length), (0, 71));
    assert_eq!(loc_format(src.table(HEAD).unwrap()), 1);

    let out = subset(&font, &fuzz_input()).unwrap();
    let s = Sfnt::new(&out).unwrap();
    // The head is the one glyf wrote: the source head (71 bytes) with
    // the format of its loca. Before ADR 0195, the function `head`
    // overwrote it with the source's first 54 bytes.
    let lens: Vec<_> = s.records().map(|r| (r.tag, r.length)).collect();
    assert_eq!(
        lens,
        vec![(Tag::new(b"glyf"), 1), (HEAD, 71), (LOCA, 90), (MAXP, 32),]
    );
    let maxp = s.table(MAXP).unwrap();
    assert_eq!(u16::from_be_bytes([maxp[4], maxp[5]]), 44);
    let head = output_head(&out).unwrap();
    assert_eq!(loc_format(&head), loca_format_of(&out));
    check_output(&out);
}

#[test]
fn adr0195_i1_i3_glyf_record_outside_file_writes_head() {
    let font = glyf_record_at(0x100, 0x7FFF_0000);
    let out = subset(&Font::new(&font, 0).unwrap(), &glyphs()).unwrap();
    let head = output_head(&out).unwrap();
    assert_eq!(loc_format(&head), loca_format_of(&out));
    check_output(&out);
}

#[test]
fn adr0195_i1_i3_glyf_record_past_end_with_zero_length_writes_head() {
    let mut font = glyf_record_at(0, 0);
    let len = font.len() as u32;
    set_record(&mut font, b"glyf", len + 4, 0);
    let f = Font::new(&font, 0).unwrap();
    assert!(f.table(Tag::new(b"glyf")).is_none());
    let out = subset(&f, &glyphs()).unwrap();
    let head = output_head(&out).unwrap();
    assert_eq!(loc_format(&head), loca_format_of(&out));
    check_output(&out);
}

#[test]
fn adr0195_i1_glyf_wide_record_outside_file_leaves_no_head() {
    let font = glyf_wide_record_outside();
    let f = Font::new(&font, 0).unwrap();
    assert!(f.sfnt().record(Tag::new(b"GLYF")).is_some());
    assert!(f.table(Tag::new(b"GLYF")).is_none());
    let out = subset(&f, &glyphs()).unwrap();
    assert_eq!(output_head(&out), None);
    check_output(&out);
}

#[test]
fn adr0195_i1_i3_readable_glyf_writes_head() {
    // A glyf of one byte: subsetting a glyf of length 0 is `Malformed`
    // (root ADR 0223).
    let mut t = sample_tables_with_glyf();
    t.iter_mut().find(|(t, _)| *t == b"glyf").unwrap().1 = vec![0];
    let font = sfnt(&t);
    let out = subset(&Font::new(&font, 0).unwrap(), &glyphs()).unwrap();
    let head = output_head(&out).unwrap();
    assert_eq!(loc_format(&head), loca_format_of(&out));
    check_output(&out);
}

#[test]
fn adr0195_i2_dropped_glyf_outside_file_copies_head() {
    let font = glyf_record_at(0x100, 0x7FFF_0000);
    let f = Font::new(&font, 0).unwrap();
    let input = glyphs().map_set(SetKind::DropTables, |s| {
        s.add(Tag::new(b"glyf").to_u32());
    });
    let out = subset(&f, &input).unwrap();
    let src = f.table(HEAD).unwrap();
    assert_eq!(
        output_head_without_adjustment(&out).as_deref(),
        Some(&src[..54])
    );
    assert_eq!(loc_format(src), 1);
}

#[test]
fn adr0195_i2_no_glyf_copies_head() {
    let font = sample_font();
    let f = Font::new(&font, 0).unwrap();
    let out = subset(&f, &glyphs()).unwrap();
    let src = f.table(HEAD).unwrap();
    assert_eq!(
        output_head_without_adjustment(&out).as_deref(),
        Some(&src[..54])
    );
}
