//! Root ADR 0223: subsetting returns `Malformed` for a glyf (or GLYF) of
//! length 0, as HarfBuzz fails on a source table of length 0 (I1), before
//! the head check of root ADR 0215 (I3); a glyf of length 1 or more keeps
//! its output (I2).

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

/// The font of the `diff_subset` target's input
/// `crash-7392c2e8df0fc1ba91957f75d26e01eabefdbd09` (322 bytes) without
/// its first six bytes: glyf's record has length 0, and loca is three 0s.
const FUZZ_ZERO_LENGTH_GLYF: &[u8] =
    include_bytes!("fuzz-inputs/adr0223-fuzz-zero-length-glyf.bin");

/// The font of `crash-7ae746d7d604e0ae7c776717e2245ed501272b4e`: glyf of
/// length 0, loca two 0s.
const FUZZ_TWO_LOCA: &[u8] =
    include_bytes!("fuzz-inputs/adr0223-fuzz-zero-length-glyf-two-loca.bin");

/// The font of `crash-f90bf7f85640b00c4e6f7241f70943d225179a25`: glyf of
/// length 0, loca three 0s.
const FUZZ_THREE_LOCA: &[u8] =
    include_bytes!("fuzz-inputs/adr0223-fuzz-zero-length-glyf-three-loca.bin");

/// The six bytes that the fuzz target read before the fonts.
const FUZZ_CONFIG: [u8; 6] = [0x00, 0x00, 0x00, 0x00, 0x7f, 0x5f];

const GLYF: Tag = Tag::new(b"glyf");
const GLYF_WIDE: Tag = Tag::new(b"GLYF");
const HEAD: Tag = Tag::new(b"head");
const HDMX: Tag = Tag::new(b"hdmx");

/// The output for the fuzz font with glyf's length 1 or 2, as written
/// before this ADR (the same as for length 0 then).
const I2_OUTPUT: &str = "000100000007004000020030636d6170000c0073000000d400000034676c7966000000000000007c00000001686561640a7c16010000010800000036686865610fe10756000000b000000024686d747804e4002d00000088000000086c6f63610000000000000080000000066d61787000160130000000900000002000000000000000000000000002b4002d0230000000010000000200bc000b007100060001000000010000000000000000000200010001000005a5fbc700000ee2fb52fcaa0ee7000100000000000000000000000000000002000000020000000300000014000300010000001400040020000000040004000100000020ffff00000020ffffffe1000100000000000100000006000094fa79bb5f0f3cf5000b080000000000d08f67cc00000000d08f67ccfb52fbc70ee705a5000000080002000000000000";

/// The output for the fuzz font with glyf in `DropTables`, as written
/// before this ADR.
const DROP_OUTPUT: &str = "000100000005004000020010636d6170000c0073000000a800000034686561640a7c1601000000dc00000036686865610fe107560000008400000024686d747804e4002d0000005c000000086d61787000160130000000640000002002b4002d0230000000010000000200bc000b007100060001000000010000000000000000000200010001000005a5fbc700000ee2fb52fcaa0ee7000100000000000000000000000000000002000000020000000300000014000300010000001400040020000000040004000100000020ffff00000020ffffffe1000100000000000100000006000068d858815f0f3cf5000b080000000000d08f67cc00000000d08f67ccfb52fbc70ee705a5000000080002000000000000";

/// The output for the fuzz font with glyf in `NoSubsetTables`, as
/// written before this ADR.
const PASSTHROUGH_OUTPUT: &str = "000100000005004000020010636d6170000c0073000000a800000034676c7966000000000000005c00000000686865610fe107560000008400000024686d747804e4002d0000005c000000086d61787000160130000000640000002002b4002d0230000000010000000200bc000b007100060001000000010000000000000000000200010001000005a5fbc700000ee2fb52fcaa0ee7000100000000000000000000000000000002000000020000000300000014000300010000001400040020000000040004000100000020ffff00000020ffffffe1000100000000";

/// The request of the fuzz target: flags 0, glyphs 0 to 127, U+0020 to
/// U+007F.
fn fuzz_input() -> Input {
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let count = u32::from(FUZZ_CONFIG[4] & 0x7F);
    let chars = u32::from(FUZZ_CONFIG[5]);
    Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first + count))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars))
}

fn run_with(font: &[u8], input: &Input) -> Result<Vec<u8>, SubsetError> {
    subset(&Font::new(font, 0).unwrap(), input)
}

fn run(font: &[u8]) -> Result<Vec<u8>, SubsetError> {
    run_with(font, &fuzz_input())
}

fn malformed(tag: Tag) -> Result<Vec<u8>, SubsetError> {
    Err(SubsetError::Malformed { tag })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The offset of the directory record of `tag` in `font`.
fn record_at(font: &[u8], tag: Tag) -> usize {
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    (0..count)
        .map(|i| 12 + 16 * i)
        .find(|&r| font[r..r + 4] == tag.0)
        .unwrap()
}

/// The offset of the table `tag` in `font`.
fn table_at(font: &[u8], tag: Tag) -> usize {
    Sfnt::new(font).unwrap().record(tag).unwrap().offset as usize
}

/// The fuzz font with glyf's record length set to `len`.
fn with_glyf_length(len: u32) -> Vec<u8> {
    let mut font = FUZZ_ZERO_LENGTH_GLYF.to_vec();
    let r = record_at(&font, GLYF);
    font[r + 12..r + 16].copy_from_slice(&len.to_be_bytes());
    font
}

/// A head of 54 bytes: version 1.0, the magic number, `unitsPerEm` 1000
/// and short loca.
fn head() -> Vec<u8> {
    let mut h = vec![0u8; 54];
    h[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    h[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    h[18..20].copy_from_slice(&1000u16.to_be_bytes());
    h
}

/// Glyph 0 empty and glyph 1 a simple glyph of one contour, with its
/// short loca.
fn glyf_and_loca() -> (Vec<u8>, Vec<u8>) {
    let mut glyf = vec![0u8; 10];
    glyf.extend_from_slice(&[
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x64, 0x00, 0x64, // header
        0x00, 0x01, // endPtsOfContours
        0x00, 0x00, // instructionLength
        0x01, 0x01, // flags
        0x00, 0x00, 0x00, 0x64, // x
        0x00, 0x00, 0x00, 0x64, // y
    ]);
    let loca = [0u16, 5, 17].iter().flat_map(|o| o.to_be_bytes()).collect();
    (glyf, loca)
}

/// A font of GLYF, LOCA, MAXP and head of two glyphs, with a glyf of
/// length 0.
fn wide_font_with_empty_glyf() -> Vec<u8> {
    let (glyf, loca) = glyf_and_loca();
    build_sfnt(&[
        (GLYF_WIDE, &glyf),
        (Tag::new(b"LOCA"), &loca),
        (
            Tag::new(b"MAXP"),
            &[0x00, 0x00, 0x50, 0x00, 0x00, 0x00, 0x02],
        ),
        (HEAD, &head()),
        (GLYF, &[]),
    ])
    .unwrap()
}

/// A font of glyf, loca, maxp and head of two glyphs, plus `extra`.
fn narrow_font_with(extra: (Tag, &[u8])) -> Vec<u8> {
    let (glyf, loca) = glyf_and_loca();
    build_sfnt(&[
        (GLYF, &glyf),
        (Tag::new(b"loca"), &loca),
        (Tag::new(b"maxp"), &[0x00, 0x00, 0x50, 0x00, 0x00, 0x02]),
        (HEAD, &head()),
        extra,
    ])
    .unwrap()
}

#[test]
fn adr0223_i1_zero_length_glyf_is_malformed() {
    assert_eq!(FUZZ_ZERO_LENGTH_GLYF.len(), 316);
    let s = Sfnt::new(FUZZ_ZERO_LENGTH_GLYF).unwrap();
    assert_eq!(s.table(GLYF), Some(&[][..]));
    assert_eq!(s.table(Tag::new(b"loca")), Some(&[0u8; 6][..]));
    assert_eq!(run(FUZZ_ZERO_LENGTH_GLYF), malformed(GLYF));
}

#[test]
fn adr0223_i1_other_fuzz_inputs_are_malformed() {
    for font in [FUZZ_TWO_LOCA, FUZZ_THREE_LOCA] {
        assert_eq!(Sfnt::new(font).unwrap().table(GLYF), Some(&[][..]));
        assert_eq!(run(font), malformed(GLYF));
    }
}

#[test]
fn adr0223_i1_zero_length_glyf_with_nonzero_loca_is_malformed() {
    let mut font = FUZZ_ZERO_LENGTH_GLYF.to_vec();
    let loca = table_at(&font, Tag::new(b"loca"));
    font[loca..loca + 6].copy_from_slice(&[0, 0, 0, 1, 0, 1]);
    let mut error = false;
    validate::sfnt(&Sfnt::new(&font).unwrap(), &mut |d| {
        error |= d.severity == Severity::Error;
    });
    assert!(error);
    assert_eq!(run(&font), malformed(GLYF));
}

#[test]
fn adr0223_i1_zero_length_glyf_wide_is_malformed() {
    // GLYF and LOCA are used, and glyf has length 0.
    let font = wide_font_with_empty_glyf();
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(1, 1));
    assert_eq!(run_with(&font, &input), malformed(GLYF));
}

#[test]
fn adr0223_i1_zero_length_glyf_wide_tag_is_malformed() {
    // glyf and loca are used, and GLYF has length 0.
    let font = narrow_font_with((GLYF_WIDE, &[]));
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(1, 1));
    assert_eq!(run_with(&font, &input), malformed(GLYF_WIDE));
}

#[test]
fn adr0223_i2_one_byte_glyf_keeps_output() {
    let out = run(&with_glyf_length(1)).unwrap();
    assert_eq!(hex(&out), I2_OUTPUT);
}

#[test]
fn adr0223_i2_two_byte_glyf_keeps_output() {
    let out = run(&with_glyf_length(2)).unwrap();
    assert_eq!(hex(&out), I2_OUTPUT);
}

#[test]
fn adr0223_i3_zero_length_glyf_comes_before_head_check() {
    let mut font = FUZZ_ZERO_LENGTH_GLYF.to_vec();
    let head = table_at(&font, HEAD);
    font[head + 12..head + 16].copy_from_slice(&0x0328_100Au32.to_be_bytes());
    assert_eq!(run(&font), malformed(GLYF));
    // With glyf of length 1, the head check of root ADR 0215 still fails.
    let r = record_at(&font, GLYF);
    font[r + 12..r + 16].copy_from_slice(&1u32.to_be_bytes());
    assert_eq!(run(&font), malformed(HEAD));
}

#[test]
fn adr0223_a2_out_of_scope_rows_keep_their_results() {
    let glyf = GLYF.to_u32();
    let drop = fuzz_input().map_set(SetKind::DropTables, |s| s.add_range(glyf, glyf));
    assert_eq!(
        hex(&run_with(FUZZ_ZERO_LENGTH_GLYF, &drop).unwrap()),
        DROP_OUTPUT
    );
    let keep = fuzz_input().map_set(SetKind::NoSubsetTables, |s| s.add_range(glyf, glyf));
    assert_eq!(
        hex(&run_with(FUZZ_ZERO_LENGTH_GLYF, &keep).unwrap()),
        PASSTHROUGH_OUTPUT
    );
    let font = narrow_font_with((HDMX, &[]));
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(1, 1));
    assert_eq!(run_with(&font, &input), malformed(HDMX));
}
