//! Root ADR 0216: the glyf and GLYF path validates the glyf and loca it
//! writes with `sofel_read::glyf::validate` and the glyph count the
//! validator uses for the output, and returns `Malformed` for glyf (or
//! GLYF) when a kept glyph fails (I2). Output that passes is unchanged
//! (I1, I3); broken glyphs that are not kept do not matter (I4); the head
//! check of root ADR 0215 comes first (I5).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_font::Font;
use sofel_font::read::sfnt::Sfnt;
use sofel_font::read::{Severity, Tag, validate};
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};
use sofel_write::build_sfnt;

/// The font of the `subset` fuzz target's input
/// `crash-9fae70de7236cc110e9640c034acb276730dc27d` (2138 bytes) without
/// its first six bytes of flags and sets. Glyphs 1 and 2 are broken.
const FUZZ_TRUNCATED: &[u8] = include_bytes!("fuzz-inputs/adr0216-fuzz-truncated-glyphs.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x00, 0x00, 0x00, 0x01, 0x01, 0x10];

const GLYF: Tag = Tag::new(b"glyf");
const GLYF_WIDE: Tag = Tag::new(b"GLYF");
const HEAD: Tag = Tag::new(b"head");

/// The output of the clean 1.0 font of root ADR 0215 (I3), as written
/// before this ADR and by `hb-dump --subset --gids=1 --unicodes=20`.
const CLEAN_OUTPUT: &str = "000100000004004000020000676c79660065022e0000005c00000018686561645f1040dd00000074000000366c6f6361000c00000000004c000000066d61787000025000000000540000000600000000000c00000000500000020000000100000000006400640001000001010000006400000064000100000000000048ffd0ff5f0f3cf5000003e8000000000000000000000000000000000000000000000000000000000000000000000000";

/// A simple glyph with one contour of two on-curve points, its
/// coordinates as 16-bit values (24 bytes).
const SIMPLE_GLYPH: [u8; 24] = [
    0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x64, 0x00, 0x64, // header
    0x00, 0x01, // endPtsOfContours
    0x00, 0x00, // instructionLength
    0x01, 0x01, // flags
    0x00, 0x00, 0x00, 0x64, // x
    0x00, 0x00, 0x00, 0x64, // y
];

/// M3 of root ADR 0215 cut or completed to `len` bytes: one contour,
/// end point 1, no instructions, flags `00 00` (16-bit deltas). The two
/// points need 4 bytes of x and 4 bytes of y, so the glyph fits in 24
/// bytes; M3 itself is 18 bytes (the validator reports `needed: 20`, the
/// end of the x coordinates).
fn m3(len: usize) -> Vec<u8> {
    let mut g = vec![
        0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, // header
        0x00, 0x01, // endPtsOfContours
        0x00, 0x00, // instructionLength
        0x00, 0x00, // flags
        0x00, 0x00, 0x00, 0x00, // x
        0x00, 0x00, 0x00, 0x00, // y
    ];
    g.truncate(len);
    g
}

/// A composite glyph with one component `gid`.
fn composite(gid: u16) -> Vec<u8> {
    let mut g = vec![0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x00];
    g.extend_from_slice(&gid.to_be_bytes());
    g.extend_from_slice(&[0x00, 0x00]);
    g
}

/// A simple glyph with `contours` contours whose end points are
/// `end(i)`, no instructions, and the flags and 16-bit coordinates of
/// all points.
fn contours(contours: u16, end: impl Fn(u16) -> u16) -> Vec<u8> {
    let mut g = contours.to_be_bytes().to_vec();
    g.extend_from_slice(&[0; 8]);
    let ends: Vec<u16> = (0..contours).map(end).collect();
    ends.iter()
        .for_each(|e| g.extend_from_slice(&e.to_be_bytes()));
    g.extend_from_slice(&[0x00, 0x00]);
    let points = usize::from(ends.last().copied().unwrap_or(0)) + 1;
    g.extend(std::iter::repeat_n(0x01u8, points));
    g.extend(std::iter::repeat_n(0u8, points * 4));
    g
}

/// A head of 54 bytes: version 1.0, the magic number, `unitsPerEm`
/// 1000 and the given `indexToLocFormat`.
fn head(loc: u16) -> Vec<u8> {
    let mut h = vec![0u8; 54];
    h[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    h[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    h[18..20].copy_from_slice(&1000u16.to_be_bytes());
    h[50..52].copy_from_slice(&loc.to_be_bytes());
    h
}

/// A font of head, loca, maxp (version 0.5) and glyf with the given
/// glyphs, loca long when `long`; GLYF, LOCA and MAXP when `wide`.
fn font_of(glyphs: &[&[u8]], long: bool, wide: bool, head: &[u8]) -> Vec<u8> {
    let mut glyf = Vec::new();
    let mut offsets = vec![0usize];
    for g in glyphs {
        glyf.extend_from_slice(g);
        if !long && glyf.len() % 2 == 1 {
            glyf.push(0);
        }
        offsets.push(glyf.len());
    }
    let loca: Vec<u8> = if long {
        offsets
            .iter()
            .flat_map(|&o| (o as u32).to_be_bytes())
            .collect()
    } else {
        offsets
            .iter()
            .flat_map(|&o| ((o / 2) as u16).to_be_bytes())
            .collect()
    };
    let n = glyphs.len() as u32;
    if wide {
        let mut maxp = vec![0x00, 0x00, 0x50, 0x00];
        maxp.extend_from_slice(&n.to_be_bytes()[1..]);
        build_sfnt(&[
            (GLYF_WIDE, &glyf),
            (Tag::new(b"LOCA"), &loca),
            (Tag::new(b"MAXP"), &maxp),
            (HEAD, head),
        ])
        .unwrap()
    } else {
        let mut maxp = vec![0x00, 0x00, 0x50, 0x00];
        maxp.extend_from_slice(&(n as u16).to_be_bytes());
        build_sfnt(&[
            (GLYF, &glyf),
            (HEAD, head),
            (Tag::new(b"loca"), &loca),
            (Tag::new(b"maxp"), &maxp),
        ])
        .unwrap()
    }
}

/// Glyph 0 empty and glyph 1 `glyph`, short loca.
fn font(glyph: &[u8]) -> Vec<u8> {
    font_of(&[&[0; 10], glyph], false, false, &head(0))
}

fn input(glyphs: &[u32]) -> Input {
    glyphs
        .iter()
        .fold(Input::new(), |i, &g| {
            i.map_set(SetKind::Glyphs, |s| s.add_range(g, g))
        })
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20))
}

fn run_with(font: &[u8], input: &Input) -> Result<Vec<u8>, SubsetError> {
    subset(&Font::new(font, 0).unwrap(), input)
}

fn run(font: &[u8]) -> Result<Vec<u8>, SubsetError> {
    run_with(font, &input(&[1]))
}

fn malformed(tag: Tag) -> Result<Vec<u8>, SubsetError> {
    Err(SubsetError::Malformed { tag })
}

/// I1: the validator reports no `Error` for glyf or GLYF of the output.
fn assert_valid(out: &[u8], name: &str) {
    let mut errors = Vec::new();
    validate::sfnt(&Sfnt::new(out).unwrap(), &mut |d| {
        if d.severity == Severity::Error && (d.table == GLYF || d.table == GLYF_WIDE) {
            errors.push(d);
        }
    });
    assert!(errors.is_empty(), "{name}: {errors:?}");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fuzz_input(flags: u32) -> Input {
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let count = u32::from(FUZZ_CONFIG[4] & 0x7F);
    let chars = u32::from(FUZZ_CONFIG[5]);
    Input::new()
        .with_flags(Flags(flags))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first + count))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars))
}

#[test]
fn adr0216_i1_i3_clean_glyphs_keep_output() {
    for (name, font) in [
        (
            "short loca",
            font_of(&[&[0; 10], &SIMPLE_GLYPH], false, false, &head(0)),
        ),
        (
            "long loca",
            font_of(&[&[0; 10], &SIMPLE_GLYPH], true, false, &head(1)),
        ),
    ] {
        let out = run(&font).unwrap();
        assert_valid(&out, name);
        assert_eq!(hex(&out), CLEAN_OUTPUT, "{name}");
    }
}

#[test]
fn adr0216_i2_kept_glyph_with_truncated_coordinates_is_malformed() {
    assert_eq!(run(&font(&m3(18))), malformed(GLYF));
}

#[test]
fn adr0216_i1_i3_kept_glyph_whose_coordinates_fit() {
    let out = run(&font(&m3(24))).unwrap();
    assert_valid(&out, "24 bytes");
}

#[test]
fn adr0216_i1_padding_of_short_loca_completes_coordinates() {
    // 23 bytes in a long loca; the output loca is short, so the glyph is
    // padded with a zero byte and its coordinates fit.
    let font = font_of(&[&[0; 10], &m3(23)], true, false, &head(1));
    let out = run(&font).unwrap();
    assert_valid(&out, "23 bytes");
    // 22 bytes stay 2 bytes short after the padding.
    let font = font_of(&[&[0; 10], &m3(22)], true, false, &head(1));
    assert_eq!(run(&font), malformed(GLYF));
}

#[test]
fn adr0216_i2_kept_composite_with_out_of_range_component_is_malformed() {
    assert_eq!(run(&font(&composite(0x5A48))), malformed(GLYF));
}

#[test]
fn adr0216_i1_i3_composite_with_last_glyph_component() {
    // Glyph 1 refers to glyph 2, which the closure keeps as the last
    // output glyph: its new number is numGlyphs - 1.
    let font = font_of(
        &[&[0; 10], &composite(2), &SIMPLE_GLYPH],
        false,
        false,
        &head(0),
    );
    let out = run(&font).unwrap();
    assert_valid(&out, "component numGlyphs - 1");
}

#[test]
fn adr0216_i2_composite_with_short_component_record_is_malformed() {
    // Two bytes short: the padding of the short output loca cannot
    // complete the record.
    let mut g = composite(0);
    g.truncate(g.len() - 2);
    assert_eq!(run(&font(&g)), malformed(GLYF));
    // One byte short in a long loca: the output loca is short and its
    // padding byte completes the record (glyph 0 as the component).
    let mut g = composite(0);
    g.pop();
    let font = font_of(&[&[0; 10], &g], true, false, &head(1));
    let out = run(&font).unwrap();
    assert_valid(&out, "15-byte composite, padded");
}

#[test]
fn adr0216_i2_nine_byte_glyph_is_malformed() {
    // In a long loca, so the source keeps 9 bytes. The subsetter copies
    // a glyph shorter than its header as is; the short output loca pads
    // it to 10 bytes, a header of one contour with no end points.
    let font = font_of(
        &[&[0; 10], &[0x00, 0x01, 0, 0, 0, 0, 0, 0, 0]],
        true,
        false,
        &head(1),
    );
    assert_eq!(run(&font), malformed(GLYF));
}

#[test]
fn adr0216_i1_i3_ten_byte_glyph_without_contours() {
    let out = run(&font(&[0; 10])).unwrap();
    assert_valid(&out, "10 bytes, no contours");
}

#[test]
fn adr0216_i2_end_points_not_sorted_is_malformed() {
    let g = contours(2, |i| if i == 0 { 3 } else { 1 });
    assert_eq!(run(&font(&g)), malformed(GLYF));
}

#[test]
fn adr0216_i2_too_many_contours_is_malformed() {
    assert_eq!(run(&font(&contours(0xFFF, |i| i))), malformed(GLYF));
}

#[test]
fn adr0216_i1_i3_contours_one_below_the_limit() {
    let out = run(&font(&contours(0xFFE, |i| i))).unwrap();
    assert_valid(&out, "0xFFE contours");
}

#[test]
fn adr0216_i1_i3_flag_repeat_overrun_writes_an_empty_glyph() {
    // One contour, end point 1, flags: 0x09 (on curve, repeat) repeated 5
    // times, past the last point.
    let g = [
        0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x01, 0x00, 0x00, 0x09, 0x05, 0, 0, 0, 0,
    ];
    let out = run(&font(&g)).unwrap();
    assert_valid(&out, "flag repeat overrun");
    let s = Sfnt::new(&out).unwrap();
    let loca = s.table(Tag::new(b"loca")).unwrap();
    assert_eq!(loca[2..4], loca[4..6], "glyph 1 is empty");
}

#[test]
fn adr0216_i2_fuzz_input_kept_broken_glyphs_are_malformed() {
    for flags in [0, Flags::RETAIN_GIDS.0, Flags::NO_HINTING.0] {
        assert_eq!(
            run_with(FUZZ_TRUNCATED, &fuzz_input(flags)),
            malformed(GLYF),
            "flags {flags:#x}"
        );
    }
}

#[test]
fn adr0216_i4_broken_glyph_not_kept_keeps_output() {
    let out = run_with(FUZZ_TRUNCATED, &input(&[3])).unwrap();
    assert_valid(&out, "glyph 3");
}

#[test]
fn adr0216_i4_broken_glyph_0_without_notdef_outline() {
    let font = font_of(&[&m3(18), &SIMPLE_GLYPH], false, false, &head(0));
    let out = run(&font).unwrap();
    assert_valid(&out, "glyph 0 emptied");
    let with = input(&[1]).with_flags(Flags::NOTDEF_OUTLINE);
    assert_eq!(run_with(&font, &with), malformed(GLYF));
}

#[test]
fn adr0216_i2_broken_glyph_in_glyf_wide_is_malformed() {
    let font = font_of(&[&[0; 10], &m3(18)], false, true, &head(0));
    assert_eq!(run(&font), malformed(GLYF_WIDE));
    let clean = font_of(&[&[0; 10], &SIMPLE_GLYPH], false, true, &head(0));
    assert!(run(&clean).is_ok());
}

#[test]
fn adr0216_i5_head_check_comes_first() {
    let mut bad = head(0);
    bad[12..16].copy_from_slice(&0x0328_100Au32.to_be_bytes());
    assert_eq!(
        run(&font_of(
            &[&[0; 10], &composite(0x5A48)],
            false,
            false,
            &bad
        )),
        malformed(HEAD)
    );
}

#[test]
fn adr0216_out_of_scope_no_subset_glyf_copies_broken_glyphs() {
    let font = font(&m3(18));
    let copy = input(&[1]).map_set(SetKind::NoSubsetTables, |s| {
        s.add_range(GLYF.to_u32(), GLYF.to_u32())
    });
    assert!(run_with(&font, &copy).is_ok());
    let drop = input(&[1]).map_set(SetKind::DropTables, |s| {
        s.add_range(GLYF.to_u32(), GLYF.to_u32())
    });
    let out = run_with(&font, &drop).unwrap();
    assert!(Sfnt::new(&out).unwrap().table(GLYF).is_none());
}

#[test]
fn adr0216_i1_maxp_copied_as_is_counts_original_glyphs() {
    let font = font_of(
        &[&[0; 10], &SIMPLE_GLYPH, &SIMPLE_GLYPH],
        false,
        false,
        &head(0),
    );
    let maxp = Tag::new(b"maxp");
    let copy = input(&[1]).map_set(SetKind::NoSubsetTables, |s| {
        s.add_range(maxp.to_u32(), maxp.to_u32())
    });
    let out = run_with(&font, &copy).unwrap();
    assert_valid(&out, "maxp copied");
}
