//! Root ADR 0022: the subset matches HarfBuzz 15.1.0's `hb-subset` and
//! has no validator `Error`. HarfBuzz's sanitizer rejects a post table
//! shorter than its 32-byte header, of a version other than 1.0, 2.0 and
//! 3.0, or of version 2.0 whose glyph name index does not fit
//! (`post::sanitize`, `postV2Tail::sanitize`), and `_hb_subset_table`
//! then fails the subset, with or without `GLYPH_NAMES`; sofel returns
//! `Malformed`.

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

/// The font of the `subset` fuzz target's input in PR #531's CI (run
/// 48306078473, `crash-b41e4b01518cdcbd79b11b76e35d1460c4cc6346`, 424
/// bytes) without its first six bytes of flags and sets: a post table
/// whose version is 0xFFFFFFFF.
const FUZZ_POST_VERSION: &[u8] = include_bytes!("fuzz-inputs/adr0022-fuzz-post-version.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0xf6, 0x00, 0x00, 0x00, 0x00, 0x00];

const POST: Tag = Tag::new(b"post");

/// The input the fuzz target builds from `FUZZ_CONFIG`: flags 0x7600,
/// glyph 0 and U+0020, with every axis pinned when the font has axes.
fn fuzz_input(font: &Font<'_>) -> Input {
    let flags = u32::from(u16::from_be_bytes([FUZZ_CONFIG[0], FUZZ_CONFIG[1]]));
    assert_eq!(flags, 0xf600);
    let input = Input::new()
        .with_flags(Flags(flags & 0x7FFF))
        .map_set(SetKind::Glyphs, |s| s.add_range(0, 0))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20));
    input
        .clone()
        .with_all_axes_pinned_to_default(font)
        .unwrap_or(input)
}

fn font_with_post(post: Vec<u8>) -> Vec<u8> {
    let mut t = sample_tables();
    t.push((b"post", post));
    t.sort_by_key(|(t, _)| **t);
    sfnt(&t)
}

fn run(font: &[u8], flags: Flags) -> Result<Vec<u8>, SubsetError> {
    let input = Input::new()
        .with_flags(flags)
        .map_set(SetKind::Glyphs, |s| s.add_range(0, 3));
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

/// A version 2.0 post whose glyph name index claims `count` entries but
/// holds none.
fn post2_truncated(count: u16) -> Vec<u8> {
    post_header(0x0002_0000).u16(count).done()
}

#[test]
fn adr0022_fuzz_input_post_version_fails_like_harfbuzz() {
    let font = Font::new(FUZZ_POST_VERSION, 0).unwrap();
    assert!(subset(&font, &fuzz_input(&font)).is_err());
}

#[test]
fn adr0022_post_harfbuzz_rejects_fails() {
    let posts = [
        post_header(0xFFFF_FFFF).done(),
        post_header(0x0002_5000).done(),
        post_header(0x0004_0000).done(),
        post_header(0).done(),
        post_header(0x0003_0000).done()[..31].to_vec(),
        post2_truncated(4),
    ];
    for post in posts {
        for flags in [Flags::DEFAULT, Flags::GLYPH_NAMES] {
            assert_eq!(
                run(&font_with_post(post.clone()), flags),
                Err(SubsetError::Malformed { tag: POST }),
                "{:08x} {flags:?}",
                u32::from_be_bytes([post[0], post[1], post[2], post[3]])
            );
        }
    }
}

#[test]
fn adr0022_post_harfbuzz_accepts_subsets_without_error() {
    let posts = [
        post_header(0x0001_0000).done(),
        post_header(0x0003_0000).done(),
        post2(&[0, 258, 259, 3], &["A", "B"]),
    ];
    for post in posts {
        for flags in [Flags::DEFAULT, Flags::GLYPH_NAMES] {
            let out = run(&font_with_post(post.clone()), flags).unwrap();
            assert_eq!(errors(&out), Vec::<String>::new());
        }
    }
}
