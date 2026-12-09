//! Root ADR 0022: the subset matches HarfBuzz 15.1.0's `hb-subset` and
//! has no validator `Error`. HarfBuzz's sanitizer rejects a GDEF or BASE
//! whose major version is not 1 or whose header does not fit
//! (`GDEF::sanitize`, `BASE::sanitize`), and `_hb_subset_table` then
//! fails the subset; sofel returns `Malformed`. A BASE whose axes and
//! ItemVariationStore are all null is not written (`BASE::subset`
//! returns false outside instancing).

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

/// The font of the `subset` fuzz target's input in PR #532's CI (run
/// 48312773993, `crash-4f805bfd80e9c169ace1df231d471fa3ef833108`, 166
/// bytes) without its first six bytes of flags and sets: a BASE whose
/// version is 0xFFFF0000.
const FUZZ_BASE_VERSION: &[u8] = include_bytes!("fuzz-inputs/adr0022-fuzz-base-version.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x00, 0x00, 0x40, 0x00, 0x00, 0x09];

const GDEF: Tag = Tag::new(b"GDEF");
const BASE: Tag = Tag::new(b"BASE");

/// The input the fuzz target builds from `FUZZ_CONFIG`: no flags, glyph
/// 0x4000 and U+0020 to U+0029.
fn fuzz_input() -> Input {
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    let first = u32::from(u16::from_be_bytes([FUZZ_CONFIG[2], FUZZ_CONFIG[3]]));
    let chars = u32::from(FUZZ_CONFIG[5]);
    assert_eq!((flags, first, FUZZ_CONFIG[4], chars), (0, 0x4000, 0, 9));
    Input::new()
        .with_flags(Flags(flags))
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars))
}

/// A table of `len` bytes that starts with `version` and is zero after it.
fn table(version: u32, len: usize) -> Vec<u8> {
    version
        .to_be_bytes()
        .into_iter()
        .chain(core::iter::repeat(0))
        .take(len)
        .collect()
}

fn font_with(tag: &'static [u8; 4], body: Vec<u8>) -> Vec<u8> {
    let mut t = sample_tables();
    t.push((tag, body));
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

fn run(font: &[u8]) -> Result<Vec<u8>, SubsetError> {
    let input = Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, 3));
    subset(&Font::new(font, 0).unwrap(), &input)
}

/// The output and the validator's `Error`s on it.
fn checked(font: &[u8]) -> (Vec<u8>, Vec<String>) {
    let out = run(font).unwrap();
    let s = Sfnt::new(&out).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&s, &mut |d| {
        if d.severity == Severity::Error {
            errors.push(format!("{d:?}"));
        }
    });
    (out, errors)
}

fn has_table(out: &[u8], tag: Tag) -> bool {
    Sfnt::new(out).unwrap().table(tag).is_some()
}

#[test]
fn adr0022_fuzz_input_base_version_fails_like_harfbuzz() {
    let font = Font::new(FUZZ_BASE_VERSION, 0).unwrap();
    assert_eq!(
        subset(&font, &fuzz_input()),
        Err(SubsetError::Malformed { tag: BASE })
    );
}

#[test]
fn adr0022_gdef_harfbuzz_rejects_fails() {
    let tables = [
        table(0xFFFF_0000, 64),
        table(0x0002_0000, 64),
        table(0, 64),
        table(0x0001_0000, 11),
        table(0x0001_0002, 13),
        table(0x0001_0003, 17),
        table(0x0001_0004, 37),
    ];
    for body in tables {
        let version = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
        assert_eq!(
            run(&font_with(b"GDEF", body)),
            Err(SubsetError::Malformed { tag: GDEF }),
            "{version:08x}"
        );
    }
}

#[test]
fn adr0022_gdef_harfbuzz_accepts_subsets_without_error() {
    let tables = [
        table(0x0001_0000, 12),
        table(0x0001_0002, 14),
        table(0x0001_0003, 18),
        table(0x0001_0004, 38),
        table(0x0001_0009, 38),
    ];
    for body in tables {
        assert_eq!(checked(&font_with(b"GDEF", body)).1, Vec::<String>::new());
    }
}

#[test]
fn adr0022_base_harfbuzz_rejects_fails() {
    let tables = [
        table(0xFFFF_0000, 64),
        table(0x0002_0000, 64),
        table(0, 64),
        table(0x0001_0000, 7),
        table(0x0001_0001, 11),
        table(0x0001_0009, 8),
    ];
    for body in tables {
        let version = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
        assert_eq!(
            run(&font_with(b"BASE", body)),
            Err(SubsetError::Malformed { tag: BASE }),
            "{version:08x}"
        );
    }
}

#[test]
fn adr0022_empty_base_is_not_written() {
    for body in [
        table(0x0001_0000, 8),
        table(0x0001_0001, 12),
        table(0x0001_0009, 12),
    ] {
        let (out, errors) = checked(&font_with(b"BASE", body));
        assert_eq!(errors, Vec::<String>::new());
        assert!(!has_table(&out, BASE));
    }
}
