//! Root ADR 0238: differential shaping regression for `crash-4fcea902`.
//! HarfBuzz is the library of `sh fuzz-hb/build-c.sh`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_read_fuzz_hb::{
    Compared, check_diff_shape, compare_shape, hb_shape, parse_shape, shape_with_sofel,
};

const CRASH_FONT: &[u8] = include_bytes!(
    "../../crates/sofel-shape/tests/fuzz-inputs/adr0238-single-subst-null-coverage.bin"
);

fn assembled_crash_input() -> Vec<u8> {
    let len = u16::try_from(CRASH_FONT.len()).unwrap().to_be_bytes();
    [&len[..], &[0], CRASH_FONT, b"A\0"].concat()
}

#[test]
fn adr0238_a3_diff_shape_matches_harfbuzz() {
    let input = assembled_crash_input();
    assert_eq!(parse_shape(&input), Some((CRASH_FONT, &b"A"[..])));
    assert_eq!(compare_shape(CRASH_FONT, b"A"), Ok(Compared::Same));
    check_diff_shape(&input);

    let font = Font::new(CRASH_FONT, 0).unwrap();
    let ours = shape_with_sofel(&font, b"A");
    let theirs = hb_shape(CRASH_FONT, b"A").unwrap();
    assert_eq!(ours, theirs);
    assert_eq!(ours.iter().map(|g| g.glyph).collect::<Vec<_>>(), vec![1]);

    // Control: valid coverage offset 26 yields [gid 2] in both; unknown
    // Coverage format 5 yields [gid 1] in both.
    let gsub_off = font
        .sfnt()
        .records()
        .find(|r| r.tag == Tag::new(b"GSUB"))
        .unwrap()
        .offset as usize;
    let mut patched_valid = CRASH_FONT.to_vec();
    patched_valid[gsub_off + 190..gsub_off + 192].copy_from_slice(&26u16.to_be_bytes());
    assert_eq!(compare_shape(&patched_valid, b"A"), Ok(Compared::Same));
    assert_eq!(
        hb_shape(&patched_valid, b"A")
            .unwrap()
            .iter()
            .map(|g| g.glyph)
            .collect::<Vec<_>>(),
        vec![2]
    );

    let mut patched_fmt5 = patched_valid;
    patched_fmt5[gsub_off + 215] = 5;
    let fmt5_font = Font::new(&patched_fmt5, 0).unwrap();
    let fmt5_ours = shape_with_sofel(&fmt5_font, b"A");
    let fmt5_theirs = hb_shape(&patched_fmt5, b"A").unwrap();
    assert_eq!(fmt5_ours, fmt5_theirs);
    assert_eq!(
        fmt5_ours.iter().map(|g| g.glyph).collect::<Vec<_>>(),
        vec![1]
    );
}
