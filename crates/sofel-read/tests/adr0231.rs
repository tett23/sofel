//! Root ADR 0231: a VARC Coverage entry that is not above the one before
//! it gets one `Warning` (`varc_coverage_not_sorted`) at the entry; a
//! Coverage in ascending order gets none. The tables are built with
//! `tests/support/build.rs`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

mod support;
use support::build::*;

use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, validate, varc};

const VARC: Tag = Tag::new(b"VARC");

/// `crash-d44a488c732cae8baa55a7d2fb8dec33b7d687e5` without its first six
/// bytes: its VARC Coverage (at VARC+0x18) has the glyphArray
/// [1, 2, 219, 7].
const NOT_SORTED: &[u8] = include_bytes!("fuzz-inputs/adr0231-varc-coverage-not-sorted.bin");

/// A component of glyph 2 with a translateX of 10.
fn component() -> Vec<u8> {
    vec![1 << 4, 0, 2, 0, 10]
}

/// A VARC table of `coverage` and `records` glyph records, and the
/// position of the Coverage in it.
fn varc_table(coverage: Vec<u8>, records: usize) -> (Vec<u8>, usize) {
    let head = Buf::new()
        .u32(0x0001_0000)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(0)
        .done();
    let records = cff_index(&vec![component(); records], 1, true);
    let t = link(head, vec![(4, 4, coverage), (20, 4, records)]);
    let at = u32::from_be_bytes(t[4..8].try_into().unwrap()) as usize;
    (t, at)
}

fn varc_diags(t: &[u8]) -> Vec<Diagnostic> {
    let mut v = Vec::new();
    varc::validate(t, &mut |d| v.push(d));
    v
}

/// The offsets and indices of the `varc_coverage_not_sorted`
/// diagnostics, checking that they are `Warning`s.
fn not_sorted(diags: &[Diagnostic]) -> Vec<(u32, u32)> {
    diags
        .iter()
        .filter_map(|d| match d.kind {
            Kind::VarcCoverageNotSorted { index } => {
                assert_eq!(d.severity, Severity::Warning);
                assert_eq!(d.kind.id(), "varc_coverage_not_sorted");
                Some((d.offset, index))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn adr0231_i1_unsorted_varc_coverage() {
    // Format 1: entry `i` is at the Coverage + 4 + 2i.
    for (glyphs, index) in [(vec![1, 2, 219, 7], 3u32), (vec![1, 1, 2], 1)] {
        let (t, at) = varc_table(coverage1(&glyphs), glyphs.len());
        let diags = varc_diags(&t);
        assert_eq!(
            not_sorted(&diags),
            vec![((at + 4 + 2 * index as usize) as u32, index)],
            "{glyphs:?}"
        );
        assert_eq!(diags.len(), 1, "{glyphs:?}: {diags:?}");
    }
    // Format 2: the startGlyphIDs 5 and 3; range `i` is at the
    // Coverage + 4 + 6i.
    let (t, at) = varc_table(coverage2(&[(5, 5, 0), (3, 3, 1)]), 2);
    let diags = varc_diags(&t);
    assert_eq!(not_sorted(&diags), vec![((at + 4 + 6) as u32, 1)]);
    assert_eq!(diags.len(), 1, "{diags:?}");
    // Two entries each not above the one before them.
    let (t, at) = varc_table(coverage1(&[3, 2, 1]), 3);
    assert_eq!(
        not_sorted(&varc_diags(&t)),
        vec![((at + 6) as u32, 1), ((at + 8) as u32, 2)]
    );
}

#[test]
fn adr0231_i2_sorted_varc_coverage_is_quiet() {
    let (t, _) = varc_table(coverage1(&[1, 2, 3, 7]), 4);
    assert_eq!(varc_diags(&t), vec![]);
    let (t, _) = varc_table(coverage1(&[1, 2, 7, 219]), 4);
    assert_eq!(varc_diags(&t), vec![]);
    let (t, _) = varc_table(coverage2(&[(3, 4, 0), (5, 5, 2)]), 3);
    assert_eq!(varc_diags(&t), vec![]);
    let (t, _) = varc_table(coverage1(&[]), 0);
    assert_eq!(varc_diags(&t), vec![]);
}

#[test]
fn adr0231_i1_fuzz_input() {
    let sfnt = Sfnt::new(NOT_SORTED).unwrap();
    let mut diags = Vec::new();
    validate::sfnt(&sfnt, &mut |d| diags.push(d));
    let varc: Vec<Diagnostic> = diags.iter().copied().filter(|d| d.table == VARC).collect();
    // Entry 3 of the glyphArray at VARC+0x18: 0x18 + 4 + 2 * 3.
    assert_eq!(not_sorted(&varc), vec![(0x18 + 10, 3)]);
    assert_eq!(varc.len(), 1, "{varc:?}");
    assert!(
        diags.iter().all(|d| d.severity != Severity::Error),
        "{diags:?}"
    );
}
