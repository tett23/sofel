//! Root ADR 0224: a null Ligature offset of a GSUB LigatureSet gets a
//! `Warning` (`null_ligature_offset`) at the offset's field; the other
//! reports do not change.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_read::sfnt::Sfnt;
use sofel_read::{Diagnostic, Kind, Severity, Tag, gsub, validate};

/// `gsub-null-ligature-offset.bin` of the ADR without its first six
/// bytes: two CFF2 glyphs and the 80-byte GSUB below.
const NULL_LIGATURE_OFFSET: &[u8] =
    include_bytes!("fuzz-inputs/adr0224-gsub-null-ligature-offset.bin");

/// The 80-byte GSUB of the ADR: one `liga` lookup of type 4 whose
/// LigatureSubst (format 1, at 56) has one LigatureSet (at 64) of one
/// Ligature offset, 0 (at 66).
const GSUB_HEX: &str = "00010000000a001e002c000144464c540008000400000000ffff0001000000016c6967610008000000010000000100040004000000010008000100120001000800010000000200020002000100010001";

/// The offset of the subtable in [`GSUB_HEX`]; the GSUBs below keep its
/// first 56 bytes and put their own subtable there.
const SUBTABLE: usize = 56;

fn gsub_bytes() -> Vec<u8> {
    (0..GSUB_HEX.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&GSUB_HEX[i..i + 2], 16).unwrap())
        .collect()
}

/// One Ligature offset of a LigatureSet.
#[derive(Clone, Copy)]
enum Entry {
    /// A null offset.
    Null,
    /// A ligature of glyph 2 with one more component, glyph 2.
    Ligature,
    /// A ligature of glyph 2 with no components.
    NoComponents,
    /// An offset past the end of the table.
    Outside,
}

fn uint(out: &mut Vec<u8>, value: usize, width: usize) {
    out.extend_from_slice(&(value as u32).to_be_bytes()[4 - width..]);
}

/// The GSUB of [`GSUB_HEX`] with a LigatureSubst of `format` (1, or 2 for
/// 24-bit ids and offsets) covering glyph 1, whose LigatureSet has
/// `entries`; with `null_set` the LigatureSet offset is 0 instead.
fn gsub_with(format: u16, entries: &[Entry], null_set: bool) -> Vec<u8> {
    let (cw, gw) = if format == 1 { (2, 2) } else { (4, 3) };
    let set_at = 2 + cw + gw + gw;
    let set_len = 2 + entries.len() * gw;
    let size = |e: &Entry| match e {
        Entry::Ligature => gw + 2 + gw,
        Entry::NoComponents => gw + 2,
        Entry::Null | Entry::Outside => 0,
    };
    let ligs: Vec<usize> = entries
        .iter()
        .scan(set_len, |at, e| {
            let this = *at;
            *at += size(e);
            Some(this)
        })
        .collect();
    let coverage_at = set_at + set_len + entries.iter().map(size).sum::<usize>();
    let mut sub = Vec::new();
    uint(&mut sub, usize::from(format), 2);
    uint(&mut sub, coverage_at, cw);
    uint(&mut sub, 1, gw);
    uint(&mut sub, if null_set { 0 } else { set_at }, gw);
    // The LigatureSet.
    uint(&mut sub, entries.len(), 2);
    for (e, &lig) in entries.iter().zip(&ligs) {
        match e {
            Entry::Null => uint(&mut sub, 0, gw),
            Entry::Outside => uint(&mut sub, 0x7000, gw),
            Entry::Ligature | Entry::NoComponents => uint(&mut sub, lig, gw),
        }
    }
    for e in entries {
        match e {
            Entry::Ligature => {
                uint(&mut sub, 2, gw);
                uint(&mut sub, 2, 2);
                uint(&mut sub, 2, gw);
            }
            Entry::NoComponents => {
                uint(&mut sub, 2, gw);
                uint(&mut sub, 0, 2);
            }
            Entry::Null | Entry::Outside => {}
        }
    }
    sub.resize(coverage_at, 0);
    sub.extend_from_slice(&[0, 1, 0, 1, 0, 1]);
    let mut out = gsub_bytes()[..SUBTABLE].to_vec();
    out.extend_from_slice(&sub);
    out
}

fn gsub_diagnostics(data: &[u8]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    gsub::validate(data, None, &mut |d| out.push(d));
    out
}

fn font_diagnostics(font: &[u8]) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    validate::sfnt(&Sfnt::new(font).unwrap(), &mut |d| out.push(d));
    out
}

/// The offsets of the new diagnostics, all `Warning`s in GSUB.
fn null_offsets(diagnostics: &[Diagnostic]) -> Vec<u32> {
    diagnostics
        .iter()
        .filter(|d| d.kind == Kind::NullLigatureOffset)
        .map(|d| {
            assert_eq!(d.table, gsub::TAG);
            assert_eq!(d.severity, Severity::Warning);
            assert_eq!(d.kind.id(), "null_ligature_offset");
            d.offset
        })
        .collect()
}

/// The diagnostics other than the new ones, as table, offset and id.
type Reports = Vec<(Tag, u32, &'static str)>;

fn others(diagnostics: &[Diagnostic]) -> Reports {
    diagnostics
        .iter()
        .filter(|d| d.kind != Kind::NullLigatureOffset)
        .map(|d| (d.table, d.offset, d.kind.id()))
        .collect()
}

fn errors(diagnostics: &[Diagnostic]) -> Reports {
    diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.table, d.offset, d.kind.id()))
        .collect()
}

/// The fixture with GSUB's offset 66 set to `value`.
fn font_with_ligature_offset(value: u16) -> Vec<u8> {
    let mut font = NULL_LIGATURE_OFFSET.to_vec();
    let at = Sfnt::new(NULL_LIGATURE_OFFSET)
        .unwrap()
        .record(gsub::TAG)
        .unwrap()
        .offset as usize;
    font[at + 66..at + 68].copy_from_slice(&value.to_be_bytes());
    font
}

#[test]
fn adr0224_i1_null_ligature_offset_is_a_warning() {
    assert_eq!(NULL_LIGATURE_OFFSET.len(), 932);
    let d = gsub_diagnostics(&gsub_bytes());
    assert_eq!(null_offsets(&d), vec![66]);
    assert_eq!(others(&d), Reports::new());
    assert_eq!(
        Kind::NullLigatureOffset.to_string(),
        "a ligature offset is null; HarfBuzz reads it as a ligature of no components"
    );
    let d = gsub_diagnostics(&gsub_with(1, &[Entry::Null], false));
    assert_eq!(null_offsets(&d), vec![66]);
    assert_eq!(others(&d), Reports::new());
}

#[test]
fn adr0224_i1_null_ligature_offset_in_font_is_a_warning() {
    let d = font_diagnostics(NULL_LIGATURE_OFFSET);
    assert_eq!(null_offsets(&d), vec![66]);
    assert_eq!(errors(&d), Reports::new());
}

#[test]
fn adr0224_i1_null_ligature_offset_in_format_2_is_a_warning() {
    let data = gsub_with(2, &[Entry::Null], false);
    let d = gsub_diagnostics(&data);
    // The LigatureSet is at 12 of the subtable, and its first offset at 14.
    assert_eq!(null_offsets(&d), vec![(SUBTABLE + 12 + 2) as u32]);
    assert_eq!(others(&d), Reports::new());
}

#[test]
fn adr0224_i1_i2_only_the_null_offset_of_two_is_reported() {
    for (entries, at) in [
        ([Entry::Null, Entry::Ligature], 66),
        ([Entry::Ligature, Entry::Null], 68),
    ] {
        let d = gsub_diagnostics(&gsub_with(1, &entries, false));
        assert_eq!(null_offsets(&d), vec![at]);
        assert_eq!(others(&d), Reports::new());
    }
}

#[test]
fn adr0224_i1_two_null_offsets_are_two_warnings() {
    let d = gsub_diagnostics(&gsub_with(1, &[Entry::Null, Entry::Null], false));
    assert_eq!(null_offsets(&d), vec![66, 68]);
    assert_eq!(others(&d), Reports::new());
}

#[test]
fn adr0224_i2_valid_ligature_offset_reports_nothing() {
    // The control of the ADR: the offset 0 made 4.
    let mut data = gsub_bytes();
    data[66..68].copy_from_slice(&4u16.to_be_bytes());
    assert_eq!(gsub_diagnostics(&data), Vec::new());
    assert_eq!(
        gsub_diagnostics(&gsub_with(1, &[Entry::Ligature], false)),
        Vec::new()
    );
    let d = font_diagnostics(&font_with_ligature_offset(4));
    assert_eq!(null_offsets(&d), Vec::<u32>::new());
    assert_eq!(errors(&d), Reports::new());
}

#[test]
fn adr0224_i2_empty_ligature_set_reports_nothing() {
    assert_eq!(gsub_diagnostics(&gsub_with(1, &[], false)), Vec::new());
}

#[test]
fn adr0224_i2_empty_ligature_stays_an_error() {
    let d = gsub_diagnostics(&gsub_with(1, &[Entry::NoComponents], false));
    assert_eq!(null_offsets(&d), Vec::<u32>::new());
    // The Ligature is at 4 of the LigatureSet at 64; its componentCount
    // at 2 of it.
    assert_eq!(others(&d), vec![(gsub::TAG, 70, "empty_input_sequence")]);
}

#[test]
fn adr0224_i2_ligature_offset_outside_keeps_its_report() {
    let d = gsub_diagnostics(&gsub_with(1, &[Entry::Outside], false));
    assert_eq!(null_offsets(&d), Vec::<u32>::new());
    assert_eq!(others(&d), vec![(gsub::TAG, 66, "offset_out_of_bounds")]);
}

#[test]
fn adr0224_i3_null_ligature_set_offset_reports_nothing() {
    let d = gsub_diagnostics(&gsub_with(1, &[Entry::Null], true));
    assert_eq!(null_offsets(&d), Vec::<u32>::new());
    assert_eq!(d, Vec::new());
}

#[test]
fn adr0224_i5_no_new_error() {
    // The Error diagnostics of each row of the ADR's boundary table, as
    // recorded before the ADR was implemented.
    let empty = vec![(gsub::TAG, 70, "empty_input_sequence")];
    let outside = vec![(gsub::TAG, 66, "offset_out_of_bounds")];
    let rows: Vec<(Vec<Diagnostic>, Reports)> = vec![
        (gsub_diagnostics(&gsub_with(1, &[], false)), Reports::new()),
        (gsub_diagnostics(&gsub_bytes()), Reports::new()),
        (font_diagnostics(NULL_LIGATURE_OFFSET), Reports::new()),
        (
            font_diagnostics(&font_with_ligature_offset(4)),
            Reports::new(),
        ),
        (
            gsub_diagnostics(&gsub_with(1, &[Entry::Null, Entry::Ligature], false)),
            Reports::new(),
        ),
        (
            gsub_diagnostics(&gsub_with(1, &[Entry::Null, Entry::Null], false)),
            Reports::new(),
        ),
        (
            gsub_diagnostics(&gsub_with(2, &[Entry::Null], false)),
            Reports::new(),
        ),
        (
            gsub_diagnostics(&gsub_with(1, &[Entry::NoComponents], false)),
            empty,
        ),
        (
            gsub_diagnostics(&gsub_with(1, &[Entry::Outside], false)),
            outside,
        ),
        (
            gsub_diagnostics(&gsub_with(1, &[Entry::Null], true)),
            Reports::new(),
        ),
    ];
    for (i, (d, expected)) in rows.iter().enumerate() {
        assert_eq!(&errors(d), expected, "row {i}: {d:?}");
    }
}
