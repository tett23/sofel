//! Root ADR 0022: the subset matches HarfBuzz 15.1.0's `hb-subset` and
//! has no validator `Error`. A GSUB or GPOS whose header or ScriptList,
//! FeatureList or LookupList array does not fit fails HarfBuzz's
//! sanitizer (`GSUBGPOS::sanitize`, which neuters nothing), and
//! `_hb_subset_table` then fails the subset; sofel returns `Malformed`.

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
use sofel_font::read::{Severity, Tag, validate};
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

/// The font of the `subset` fuzz target's input
/// `crash-dbee9c4dc8339b1fb42efff0ad240990db597786` (265 bytes) without
/// its first six bytes of flags and sets: a GSUB of 110 bytes whose
/// ScriptList (at offset 15) has a count of 99.
const FUZZ_TRUNCATED_SCRIPT_LIST: &[u8] =
    include_bytes!("fuzz-inputs/adr0022-fuzz-truncated-script-list.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x69, 0xc7, 0x00, 0x8c, 0x00, 0x00];

const GSUB: Tag = Tag::new(b"GSUB");
const GPOS: Tag = Tag::new(b"GPOS");

/// The input the fuzz target builds from `FUZZ_CONFIG`: flags 0x69C7,
/// glyph 140 and U+0020.
fn fuzz_input() -> Input {
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    assert_eq!(
        (flags, first, FUZZ_CONFIG[4], FUZZ_CONFIG[5]),
        (0x69c7, 140, 0, 0)
    );
    Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20))
}

fn be16(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

/// A GSUB or GPOS 1.0 whose ScriptList, FeatureList and LookupList follow
/// the header and have the counts `counts` but no records.
fn layout10(counts: [u16; 3]) -> Vec<u8> {
    [0x0001, 0x0000, 10, 12, 14]
        .into_iter()
        .chain(counts)
        .flat_map(be16)
        .collect()
}

/// A GSUB 1.2 whose 16-bit ScriptList offset leads to a list of
/// `count16` scripts without records and whose 32-bit ScriptList offset
/// leads to an empty list.
fn layout12(count16: u16) -> Vec<u8> {
    let mut t = Vec::new();
    t.extend_from_slice(&[0, 1, 0, 2]);
    t.extend_from_slice(&be16(26)); // ScriptList (16-bit)
    t.extend_from_slice(&be16(30)); // FeatureList
    t.extend_from_slice(&be16(32)); // LookupList
    t.extend_from_slice(&0u32.to_be_bytes()); // FeatureVariations
    t.extend_from_slice(&28u32.to_be_bytes()); // ScriptList (32-bit)
    t.extend_from_slice(&0u32.to_be_bytes());
    t.extend_from_slice(&0u32.to_be_bytes());
    t.extend_from_slice(&be16(count16));
    t.extend_from_slice(&be16(0));
    t.extend_from_slice(&be16(0));
    t.extend_from_slice(&be16(0));
    t
}

fn font_with(tag: &'static [u8; 4], table: Vec<u8>) -> Vec<u8> {
    let mut t = sample_tables();
    t.push((tag, table));
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

fn run(font: &[u8]) -> Result<Vec<u8>, SubsetError> {
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, 3));
    subset(&Font::new(font, 0).unwrap(), &input)
}

/// The validator's `Error`s on `out`.
fn errors(out: &[u8]) -> Vec<String> {
    let s = Sfnt::new(out).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&s, &mut |d| {
        if d.severity == Severity::Error {
            errors.push(format!("{d:?}"));
        }
    });
    errors
}

#[test]
fn adr0022_i1_fuzz_input_truncated_script_list_fails_like_harfbuzz() {
    let font = Font::new(FUZZ_TRUNCATED_SCRIPT_LIST, 0).unwrap();
    assert_eq!(
        subset(&font, &fuzz_input()),
        Err(SubsetError::Malformed { tag: GSUB })
    );
}

#[test]
fn adr0022_i1_truncated_layout_lists_fail_like_harfbuzz() {
    for (tag, t) in [(b"GSUB", GSUB), (b"GPOS", GPOS)] {
        for counts in [[1, 0, 0], [0, 1, 0], [0, 0, 1], [99, 0, 0]] {
            assert_eq!(
                run(&font_with(tag, layout10(counts))),
                Err(SubsetError::Malformed { tag: t }),
                "{t:?} {counts:?}"
            );
        }
    }
}

#[test]
fn adr0022_i1_layout_header_harfbuzz_rejects_fails() {
    let mut v2 = layout10([0, 0, 0]);
    v2[1] = 2;
    let short = layout10([0, 0, 0])[..8].to_vec();
    let short11 = {
        let mut t = layout10([0, 0, 0]);
        t[3] = 1;
        t[..12].to_vec()
    };
    for table in [v2, short, short11] {
        assert_eq!(
            run(&font_with(b"GSUB", table)),
            Err(SubsetError::Malformed { tag: GSUB })
        );
    }
}

#[test]
fn adr0022_i1_fitting_layout_lists_subset_without_error() {
    let fonts = [
        font_with(b"GSUB", layout10([0, 0, 0])),
        font_with(b"GPOS", layout10([0, 0, 0])),
        // Version 1.2: the 32-bit ScriptList alone decides.
        font_with(b"GSUB", layout12(99)),
    ];
    for font in fonts {
        let out = run(&font).unwrap();
        assert_eq!(errors(&out), Vec::<String>::new());
    }
}
