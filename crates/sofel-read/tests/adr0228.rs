//! Root ADR 0228: an AAT lookup unit that is out of order or reversed
//! gets one `Warning` of its own (`aat_lookup_not_sorted`) instead of
//! `aat_strict_value`; the other `aat_strict_value` reports do not change.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "support/aat_fixture.rs"]
mod aat_fixture;
#[path = "support/build.rs"]
mod build;

use build::Buf;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, validate};

/// The font of `crash-de1a99a4b261823df8e6e2a6ad3b2545b28d4263` without
/// its first three bytes and its text.
const UNSORTED_LOOKUP: &[u8] = include_bytes!("fuzz-inputs/adr0228-morx-unsorted-lookup.bin");

/// The offset of the lookup in the morx of [`aat_fixture::morx`]: the
/// morx header (8), the chain header (16) and the subtable header (12).
const LOOKUP: u32 = 36;

/// The offset of unit `index` of `size` bytes in the lookup at
/// [`LOOKUP`] (format and binary search header, 12 bytes).
fn unit(index: u32, size: u32) -> u32 {
    LOOKUP + 12 + index * size
}

/// The morx diagnostics of `font` when the whole font is validated.
fn morx_diagnostics(font: &[u8]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    validate::sfnt(&Sfnt::new(font).unwrap(), &mut |d| {
        if d.table == Tag::new(b"morx") {
            out.push(d)
        }
    });
    out
}

/// The morx diagnostics of a font whose morx has one noncontextual
/// subtable of `lookup`.
fn noncontextual(lookup: &[u8]) -> Vec<Diagnostic> {
    morx_diagnostics(&aat_fixture::font(
        b"morx",
        aat_fixture::morx(0x0002_0000, 4, lookup),
    ))
}

/// The offsets and indices of the new diagnostics, checking that they
/// are `Warning`s named `aat_lookup_not_sorted`.
fn not_sorted(diagnostics: &[Diagnostic]) -> Vec<(u32, u32)> {
    diagnostics
        .iter()
        .filter_map(|d| match d.kind {
            Kind::AatLookupNotSorted { index } => {
                assert_eq!(d.severity, Severity::Warning);
                assert_eq!(d.kind.id(), "aat_lookup_not_sorted");
                Some((d.offset, index))
            }
            _ => None,
        })
        .collect()
}

/// The offsets of the `aat_strict_value` diagnostics.
fn strict(diagnostics: &[Diagnostic]) -> Vec<u32> {
    diagnostics
        .iter()
        .filter(|d| matches!(d.kind, Kind::AatStrictValue { .. }))
        .map(|d| d.offset)
        .collect()
}

/// A lookup of format 4 with `(last, first)` segments whose values are
/// glyph 1, in arrays after the end marker.
fn lookup4(segments: &[(u16, u16)]) -> Vec<u8> {
    let n = segments.len() as u16;
    let selector = 15 - n.leading_zeros() as u16;
    let range = 6u16 << selector;
    let mut b = Buf::new()
        .u16(4)
        .u16(6)
        .u16(n)
        .u16(range)
        .u16(selector)
        .u16(n * 6 - range);
    let mut at = 12 + 6 * (n + 1);
    for &(last, first) in segments {
        b = b.u16(last).u16(first).u16(at);
        at += 2 * (last.max(first) - last.min(first) + 1);
    }
    b = b.u16(0xFFFF).u16(0xFFFF).u16(0);
    for &(last, first) in segments {
        for _ in 0..=(last.max(first) - last.min(first)) {
            b = b.u16(1);
        }
    }
    b.done()
}

#[test]
fn adr0228_i1_unsorted_segments() {
    let cases: [(&str, Vec<u8>, &[u32]); 6] = [
        (
            "format 2, (3, 2), (1, 0)",
            aat_fixture::lookup2(&[(3, 2, 1), (1, 0, 1)]),
            &[1],
        ),
        (
            "format 2, (1, 0), (2, 3) reversed",
            aat_fixture::lookup2(&[(1, 0, 1), (2, 3, 1)]),
            &[1],
        ),
        (
            "format 2, (5, 4), (2, 3) below and reversed",
            aat_fixture::lookup2(&[(5, 4, 1), (2, 3, 1)]),
            &[1],
        ),
        (
            "format 2, (2, 5) reversed, (4, 4)",
            aat_fixture::lookup2(&[(2, 5, 1), (4, 4, 1)]),
            &[0, 1],
        ),
        ("format 4, (3, 2), (1, 0)", lookup4(&[(3, 2), (1, 0)]), &[1]),
        (
            "format 4, (1, 0), (2, 3) reversed",
            lookup4(&[(1, 0), (2, 3)]),
            &[1],
        ),
    ];
    for (name, lookup, indices) in cases {
        let got = noncontextual(&lookup);
        let want: Vec<(u32, u32)> = indices.iter().map(|&i| (unit(i, 6), i)).collect();
        assert_eq!(not_sorted(&got), want, "{name}: {got:?}");
        assert_eq!(strict(&got), Vec::<u32>::new(), "{name}: {got:?}");
    }
}

#[test]
fn adr0228_i2_unsorted_singles() {
    let got = noncontextual(&aat_fixture::lookup6(&[(2, 1), (1, 1)]));
    assert_eq!(not_sorted(&got), vec![(unit(1, 4), 1)], "{got:?}");
    assert_eq!(strict(&got), Vec::<u32>::new(), "{got:?}");
}

#[test]
fn adr0228_i3_sorted_lookups_are_quiet() {
    for (name, lookup) in [
        (
            "format 2, (1, 0), (3, 2)",
            aat_fixture::lookup2(&[(1, 0, 1), (3, 2, 1)]),
        ),
        ("format 4, (1, 0), (3, 2)", lookup4(&[(1, 0), (3, 2)])),
        ("format 6, 1, 2", aat_fixture::lookup6(&[(1, 1), (2, 1)])),
    ] {
        let got = noncontextual(&lookup);
        assert_eq!(got, Vec::new(), "{name}");
    }
    // A searchRange that does not match the two units.
    let mut lookup = aat_fixture::lookup6(&[(1, 1), (2, 1)]);
    lookup[4..6].copy_from_slice(&16u16.to_be_bytes());
    let got = noncontextual(&lookup);
    assert_eq!(not_sorted(&got), Vec::new(), "{got:?}");
    assert_eq!(strict(&got), vec![LOOKUP + 2], "{got:?}");
}

#[test]
fn adr0228_i6_fuzz_input_diagnostics() {
    let got = morx_diagnostics(UNSORTED_LOOKUP);
    assert!(
        got.iter().all(|d| d.severity == Severity::Warning),
        "{got:?}"
    );
    assert_eq!(not_sorted(&got), vec![(0x36, 1), (0x42, 3)], "{got:?}");
    assert_eq!(strict(&got), vec![0x26], "{got:?}");
}
