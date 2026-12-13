//! Root ADR 0214: the round-trip check of the `subset` fuzz target
//! compares only the advances when the source lacks the outline table
//! pair that `sofel-outline` picks (rule P). Inputs L and G are the
//! Base64 reproducers recorded in the ADR; the other inputs are built
//! here from the same tables, so no testdata is needed.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_font::Font;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Severity, Tag, validate};
use sofel_read_fuzz::{
    Compared, Mismatch, check_subset, compare_advance, compare_subset, outline_tables_incomplete,
};
use sofel_subset::{Flags, Input, SetKind};

/// Input L of the ADR: `loca` only, default flags, glyph 0.
const INPUT_L: &str = "AAAAAAAAAAEAAAAFAAAAAAAAaGVhZAAAAAAAAABcAAAANmhoZWEAAAAAAAAAlAAAACRobXR4AAAAAAAAALgAAAAEbG9jYQAAAAAAAAC8AAAABG1heHAAAAAAAAAAwAAAAAYAAQAAAAAAAAAAAABfDzz1AAAD6AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAgAAgAAAAAAAAABAAADIP84AAAB9AAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQH0AAAAAAAAAABQAAABAAA=";

/// Input G of the ADR: `glyf` only, `NOTDEF_OUTLINE`, glyph 0.
const INPUT_G: &str = "AEAAAAAAAAEAAAAFAAAAAAAAZ2x5ZgAAAAAAAABcAAAAAWhlYWQAAAAAAAAAYAAAADZoaGVhAAAAAAAAAJgAAAAkaG10eAAAAAAAAAC8AAAABG1heHAAAAAAAAAAwAAAAAYAAAAAAAEAAAAAAAAAAAAAXw889QAAA+gAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAAIAAAAAAAAAAQAAAyD/OAAAAfQAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEB9AAAAABQAAABAAA=";

fn base64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => u32::from(c - b'A'),
        b'a'..=b'z' => u32::from(c - b'a') + 26,
        b'0'..=b'9' => u32::from(c - b'0') + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not Base64: {c}"),
    };
    let digits: Vec<u32> = text.bytes().filter(|&c| c != b'=').map(value).collect();
    let mut out = Vec::new();
    for chunk in digits.chunks(4) {
        let n = chunk.iter().fold(0u32, |a, &d| a << 6 | d) << (6 * (4 - chunk.len()));
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    out
}

/// The font of a reproducer, without the six bytes of `check_subset`.
fn reproducer(text: &str) -> Vec<u8> {
    base64(text)[6..].to_vec()
}

/// `head` with `magicNumber` set and `indexToLocFormat` 0.
fn head() -> Vec<u8> {
    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[46..48].copy_from_slice(&8u16.to_be_bytes());
    head[48..50].copy_from_slice(&2u16.to_be_bytes());
    head
}

/// `hhea` with one long metric of advance 500.
fn hhea() -> Vec<u8> {
    let mut hhea = vec![0u8; 36];
    hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea[4..6].copy_from_slice(&800u16.to_be_bytes());
    hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
    hhea[10..12].copy_from_slice(&500u16.to_be_bytes());
    hhea[18..20].copy_from_slice(&1u16.to_be_bytes());
    hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
    hhea
}

/// `maxp` 0.5 with `glyphs` glyphs.
fn maxp(glyphs: u16) -> Vec<u8> {
    let mut maxp = vec![0, 0, 0x50, 0];
    maxp.extend_from_slice(&glyphs.to_be_bytes());
    maxp
}

/// `hmtx` with advance 500 for every glyph.
fn hmtx(glyphs: u16) -> Vec<u8> {
    let mut hmtx = vec![0x01, 0xF4, 0, 0];
    hmtx.extend(std::iter::repeat_n(0u8, 2 * usize::from(glyphs - 1)));
    hmtx
}

/// A triangle as a simple glyph, padded to an even length.
fn triangle() -> Vec<u8> {
    let mut g = Vec::new();
    for v in [1i16, 0, 0, 500, 700, 2, 0] {
        g.extend_from_slice(&v.to_be_bytes());
    }
    g.extend_from_slice(&[1, 1, 1]);
    for v in [0i16, 500, -250, 0, 0, 700] {
        g.extend_from_slice(&v.to_be_bytes());
    }
    g.push(0);
    g
}

/// An sfnt of `extra` and the common tables, for `glyphs` glyphs.
fn font(glyphs: u16, extra: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let common = [
        (b"head", head()),
        (b"hhea", hhea()),
        (b"hmtx", hmtx(glyphs)),
        (b"maxp", maxp(glyphs)),
    ];
    let tables: Vec<(Tag, &[u8])> = common
        .iter()
        .chain(extra)
        .map(|(tag, data)| (Tag::new(tag), data.as_slice()))
        .collect();
    sofel_write::build_sfnt(&tables).unwrap()
}

/// Input B: both `glyf` and `loca`, one empty glyph.
fn input_b() -> Vec<u8> {
    font(1, &[(b"glyf", vec![0]), (b"loca", vec![0; 4])])
}

/// Input W: a triangle in `glyf` and `GLYF`, `loca`, and `LOCA` when
/// `with_wide_loca`.
fn input_w(with_wide_loca: bool) -> Vec<u8> {
    let loca = vec![0, 0, 0, 15];
    let mut extra = vec![
        (b"glyf", triangle()),
        (b"GLYF", triangle()),
        (b"loca", loca.clone()),
    ];
    if with_wide_loca {
        extra.push((b"LOCA", loca));
    }
    font(1, &extra)
}

/// Input L with three glyphs.
fn input_l3() -> Vec<u8> {
    font(3, &[(b"loca", vec![0; 8])])
}

/// Opens `data`, checks that it has no validator `Error`, and gives
/// `compare_subset` for `glyphs` with `flags`.
fn compare(data: &[u8], glyphs: &[u32], flags: Flags) -> Result<Compared, Mismatch> {
    let font = Font::new(data, 0).unwrap();
    let mut error = false;
    validate::sfnt(&font.sfnt(), &mut |d| {
        error |= d.severity == Severity::Error
    });
    assert!(!error, "the input has a validator Error");
    let input = Input::new()
        .with_flags(flags)
        .map_set(SetKind::Glyphs, |s| {
            for &g in glyphs {
                s.add_range(g, g);
            }
        });
    compare_subset(&font, &input)
}

fn incomplete(data: &[u8]) -> bool {
    outline_tables_incomplete(&Sfnt::new(data).unwrap())
}

#[test]
fn adr0214_i1_loca_only_compares_advances() {
    let l = reproducer(INPUT_L);
    assert!(incomplete(&l));
    assert_eq!(compare(&l, &[0], Flags::DEFAULT), Ok(Compared::Same));
    assert_eq!(compare(&l, &[0], Flags::NOTDEF_OUTLINE), Ok(Compared::Same));
    check_subset(&base64(INPUT_L));
}

#[test]
fn adr0214_i1_loca_only_with_retain_gids() {
    let l3 = input_l3();
    assert!(incomplete(&l3));
    assert_eq!(
        compare(&l3, &[0, 2], Flags::RETAIN_GIDS),
        Ok(Compared::Same)
    );
}

#[test]
fn adr0214_i1_glyf_only_with_notdef_outline() {
    let g = reproducer(INPUT_G);
    assert!(incomplete(&g));
    assert_eq!(compare(&g, &[0], Flags::NOTDEF_OUTLINE), Ok(Compared::Same));
    check_subset(&base64(INPUT_G));
}

#[test]
fn adr0214_i1_wide_glyf_without_wide_loca() {
    let w = input_w(false);
    assert!(incomplete(&w));
    assert_eq!(compare(&w, &[0], Flags::NOTDEF_OUTLINE), Ok(Compared::Same));
}

#[test]
fn adr0214_i2_complete_pair_unchanged() {
    let b = input_b();
    assert!(!incomplete(&b));
    assert_eq!(compare(&b, &[0], Flags::DEFAULT), Ok(Compared::Same));
    assert_eq!(compare(&b, &[0], Flags::NOTDEF_OUTLINE), Ok(Compared::Same));
}

#[test]
fn adr0214_i3_wide_pair_is_complete() {
    assert!(!incomplete(&input_w(true)));
}

#[test]
fn adr0214_i3_empty_loca_is_incomplete() {
    assert!(incomplete(&font(
        1,
        &[(b"glyf", vec![0]), (b"loca", Vec::new())]
    )));
}

#[test]
fn adr0214_i3_empty_glyf_is_incomplete() {
    assert!(incomplete(&font(
        1,
        &[(b"glyf", Vec::new()), (b"loca", vec![0; 4])]
    )));
}

#[test]
fn adr0214_i3_otto_without_outline_tables_is_complete() {
    let mut otto = sofel_write::build_sfnt(&[]).unwrap();
    otto[0..4].copy_from_slice(b"OTTO");
    assert!(!incomplete(&otto));
}

#[test]
fn adr0214_i3_truetype_without_tables_is_incomplete() {
    let empty = sofel_write::build_sfnt(&[]).unwrap();
    assert_eq!(Sfnt::new(&empty).unwrap().version(), 0x0001_0000);
    assert!(incomplete(&empty));
}

#[test]
fn adr0214_i4_advance_only() {
    let empty: sofel_read_fuzz::GlyphData = (Ok(Vec::new()), 500);
    let error: sofel_read_fuzz::GlyphData = (Err("NoGlyphData".into()), 500);
    assert_eq!(compare_advance(0, 0, &empty, &error), Ok(()));
    let wider: sofel_read_fuzz::GlyphData = (Ok(Vec::new()), 501);
    assert!(compare_advance(0, 0, &empty, &wider).is_err());
}
