//! The AAT validators of ADR 0192 on boundary tables.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "support/aat_fixture.rs"]
mod aat_fixture;
#[path = "support/build.rs"]
mod build;

use build::Buf;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, kerx, validate};

/// The diagnostics of `tag` when the whole font is validated.
fn diagnostics(font: &[u8], tag: &[u8; 4]) -> Vec<Diagnostic> {
    let sfnt = Sfnt::new(font).unwrap();
    let mut out = Vec::new();
    validate::sfnt(&sfnt, &mut |d| {
        if d.table == Tag::new(tag) {
            out.push(d)
        }
    });
    out
}

fn severities(d: &[Diagnostic]) -> Vec<Severity> {
    d.iter().map(|d| d.severity).collect()
}

#[test]
fn adr0192_i1_i2_boundary_tables() {
    use Severity::{Error, Warning};
    let expected: &[(&str, &[Severity])] = &[
        ("feat-version-1", &[]),
        ("feat-version-2", &[Error]),
        // gxvalid rejects it; the settings of an exclusive feature count
        // from 0 (conformance/expected-failures-gxvalid.txt).
        ("feat-exclusive-even-setting", &[]),
        ("trak-format-0", &[]),
        ("trak-format-1", &[Error]),
        ("bsln-default-31", &[]),
        ("bsln-default-32", &[Error]),
        ("bsln-control-point-2", &[]),
        ("bsln-control-point-3", &[Error]),
        ("prop-glyph-count", &[]),
        ("prop-glyph-count-plus-1", &[Warning]),
        ("prop-glyph-ffff", &[]),
        ("prop-reserved", &[Error]),
        ("opbd-format-0", &[]),
        ("lcar-control-point-2", &[]),
        ("lcar-control-point-3", &[Error]),
        ("just-version-1", &[]),
        ("just-format-1", &[Error]),
        ("mort-rearrangement", &[]),
        ("mort-version-2", &[Error]),
        ("morx-subtable-type-5", &[]),
        ("morx-subtable-type-6", &[Error]),
        // gxvalid rejects version 3, which HarfBuzz reads.
        ("morx-version-3", &[]),
        ("morx-reserved-flags", &[Error]),
        ("kern-format-0", &[]),
        ("kern-format-0-unsorted", &[Error]),
        ("kern-format-0-empty-search", &[Error]),
    ];
    let cases = aat_fixture::cases();
    for (name, want) in expected {
        let (_, tag, table) = cases.iter().find(|c| c.0 == *name).unwrap();
        let got = diagnostics(&aat_fixture::font(tag, table.clone()), tag);
        assert_eq!(severities(&got), *want, "{name}: {got:?}");
    }
}

#[test]
fn adr0192_i5_lookup_glyph_ids_above_the_count_are_warnings() {
    let n = aat_fixture::GLYPHS;
    for (glyph, warned) in [(n, false), (n + 1, true), (0xFFFF, false)] {
        let font = aat_fixture::font(b"prop", aat_fixture::prop(&[(glyph, 0)]));
        let got = diagnostics(&font, b"prop");
        let want: Vec<Kind> = if warned {
            vec![Kind::GlyphIdOutOfRange {
                glyph: u32::from(glyph),
                num_glyphs: u32::from(n),
            }]
        } else {
            vec![]
        };
        assert_eq!(
            got.iter().map(|d| d.kind).collect::<Vec<_>>(),
            want,
            "{glyph}"
        );
        assert!(got.iter().all(|d| d.severity == Severity::Warning));
    }
}

#[test]
fn adr0192_i2_i3_zero_length_tables_are_missing() {
    for tag in [
        b"feat", b"trak", b"bsln", b"opbd", b"prop", b"lcar", b"kerx", b"just", b"mort", b"morx",
        b"kern",
    ] {
        let font = aat_fixture::font(tag, Vec::new());
        assert!(diagnostics(&font, tag).is_empty(), "{tag:?}");
    }
}

#[test]
fn adr0192_i3_long_lookup_chains_stop_at_the_budget() {
    // An opbd table whose format 4 lookup has 200 segments that each
    // cover glyphs 0 to 0xFFFE: about 13 million value records, each in
    // the table, for a table of 64 KiB.
    let segments = 200u16;
    let mut b = Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(4)
        .u16(6)
        .u16(segments)
        .u16(6 * 128)
        .u16(7)
        .u16(6 * (segments - 128));
    for _ in 0..segments {
        b = b.u16(0xFFFE).u16(0).u16(0);
    }
    let mut table = b.u16(0xFFFF).u16(0xFFFF).u16(0).done();
    table.resize(0x10000 + 16, 0);
    let font = aat_fixture::font(b"opbd", table);
    let start = std::time::Instant::now();
    let got = diagnostics(&font, b"opbd");
    assert!(
        got.iter().any(|d| d.kind == Kind::WorkLimitExceeded),
        "{got:?}"
    );
    assert!(got.len() < 1000, "{}", got.len());
    assert!(start.elapsed().as_secs() < 10);
}

#[test]
fn adr0192_i3_self_referencing_state_table_stops() {
    // A morx rearrangement subtable of 2000 states whose every cell uses
    // entry 0, which goes back to state 0.
    let body = aat_fixture::xstate(4, 2000, &[(0, 0, &[])], None);
    let font = aat_fixture::font(b"morx", aat_fixture::morx(0x0002_0000, 0, &body));
    let start = std::time::Instant::now();
    let got = diagnostics(&font, b"morx");
    assert!(got.iter().all(|d| d.severity != Severity::Error), "{got:?}");
    assert!(start.elapsed().as_secs() < 10);
    // The same with a classic mort state table that points to itself.
    let font = aat_fixture::font(b"mort", aat_fixture::mort(0x0001_0000));
    assert!(diagnostics(&font, b"mort").is_empty());
}

#[test]
fn adr0192_i6_kerx_reports_every_short_subtable() {
    // Version 2, two subtables of 8 bytes.
    let mut table = Buf::new().u32(0x0002_0000).u32(2);
    for _ in 0..2 {
        table = table.u32(8).u32(0);
    }
    let table = table.done();
    let mut got = Vec::new();
    kerx::validate(&table, 28, &mut |d| got.push(d));
    assert_eq!(
        severities(&got),
        [Severity::Error, Severity::Error],
        "{got:?}"
    );
    assert!(kerx::Kerx::new(&table, 28).is_err());
    let font = aat_fixture::font(b"kerx", table);
    assert_eq!(diagnostics(&font, b"kerx").len(), 2);
}
