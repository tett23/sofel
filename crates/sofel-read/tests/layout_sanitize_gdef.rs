//! GDEF load-time bounds in HarfBuzz 15.1.0 (ADR 0059).

#![allow(clippy::all, clippy::unwrap_used)]

mod support;
use support::build::Buf;

use sofel_read::gdef;
use sofel_read::layout::sanitize::{Admission, assess};

fn gdef(version: u32) -> Vec<u8> {
    let mut bytes = Buf::new().u32(version).u16(0).u16(0).u16(0).u16(0);
    if version >= 0x0001_0002 {
        bytes = bytes.u16(0);
    }
    if version >= 0x0001_0003 {
        bytes = bytes.u32(0);
    }
    if version >= 0x0001_0004 {
        for _ in 0..5 {
            bytes = bytes.u32(0);
        }
    }
    bytes.done()
}

fn admitted(bytes: &[u8]) -> bool {
    assess(gdef::TAG, Some(bytes)) == Admission::Accepted
}

#[test]
fn adr0059_i1_gdef_header_versions_and_boundaries() {
    for (version, size) in [
        (0x0001_0000, 12),
        (0x0001_0002, 14),
        (0x0001_0003, 18),
        (0x0001_0004, 38),
    ] {
        let bytes = gdef(version);
        assert_eq!(bytes.len(), size);
        assert!(admitted(&bytes), "version {version:#x}");
        assert!(
            !admitted(bytes.get(..size.saturating_sub(1)).unwrap()),
            "version {version:#x}"
        );
    }
}

#[test]
fn adr0059_i1_gdef_attach_list_descendants() {
    let mut bytes = gdef(0x0001_0000);
    bytes
        .get_mut(6..8)
        .unwrap()
        .copy_from_slice(&12u16.to_be_bytes());
    bytes.extend_from_slice(&Buf::new().u16(0).u16(1).u16(6).u16(1).u16(42).done());
    assert!(admitted(&bytes));
    let mut broken = bytes.clone();
    broken
        .get_mut(16..18)
        .unwrap()
        .copy_from_slice(&0xffffu16.to_be_bytes());
    assert!(!admitted(&broken));
}

#[test]
fn adr0059_i1_gdef_lig_caret_and_device_descendants() {
    let mut bytes = gdef(0x0001_0000);
    bytes
        .get_mut(8..10)
        .unwrap()
        .copy_from_slice(&12u16.to_be_bytes());
    bytes.extend_from_slice(
        &Buf::new()
            .u16(0)
            .u16(1)
            .u16(6)
            .u16(1)
            .u16(4)
            .u16(1)
            .u16(0)
            .done(),
    );
    assert!(admitted(&bytes));
    let mut broken = bytes.clone();
    broken
        .get_mut(16..18)
        .unwrap()
        .copy_from_slice(&0xffffu16.to_be_bytes());
    assert!(!admitted(&broken));

    let mut with_device = gdef(0x0001_0000);
    with_device
        .get_mut(8..10)
        .unwrap()
        .copy_from_slice(&12u16.to_be_bytes());
    with_device.extend_from_slice(
        &Buf::new()
            .u16(0)
            .u16(1)
            .u16(6)
            .u16(1)
            .u16(4)
            .u16(3)
            .u16(0)
            .u16(0xffff)
            .done(),
    );
    assert!(!admitted(&with_device));
}

#[test]
fn adr0059_i1_gdef_mark_sets_and_variation_store() {
    let mut mark = gdef(0x0001_0002);
    mark.get_mut(12..14)
        .unwrap()
        .copy_from_slice(&14u16.to_be_bytes());
    mark.extend_from_slice(&Buf::new().u16(1).u16(1).u32(8).u16(1).u16(1).u16(5).done());
    assert!(admitted(&mark));
    let mut broken = mark.clone();
    broken
        .get_mut(18..22)
        .unwrap()
        .copy_from_slice(&0xffffu32.to_be_bytes());
    assert!(!admitted(&broken));

    let mut var = gdef(0x0001_0003);
    var.get_mut(14..18)
        .unwrap()
        .copy_from_slice(&18u32.to_be_bytes());
    var.extend_from_slice(&Buf::new().u16(1).u32(8).u16(0).u16(0).u16(0).done());
    assert!(admitted(&var));
    let mut broken = var.clone();
    broken
        .get_mut(14..18)
        .unwrap()
        .copy_from_slice(&0xffffu32.to_be_bytes());
    assert!(!admitted(&broken));
}

#[test]
fn adr0059_i1_gdef_v14_prefers_nonzero_wide_reference() {
    let mut bytes = gdef(0x0001_0004);
    bytes
        .get_mut(4..6)
        .unwrap()
        .copy_from_slice(&0xffffu16.to_be_bytes());
    bytes
        .get_mut(18..22)
        .unwrap()
        .copy_from_slice(&38u32.to_be_bytes());
    bytes.extend_from_slice(&Buf::new().u16(1).u16(0).u16(0).done());
    assert!(admitted(&bytes));
    let mut broken_wide = bytes.clone();
    broken_wide
        .get_mut(18..22)
        .unwrap()
        .copy_from_slice(&0xffffu32.to_be_bytes());
    assert!(!admitted(&broken_wide));
    let mut narrow_fallback = bytes;
    narrow_fallback
        .get_mut(18..22)
        .unwrap()
        .copy_from_slice(&0u32.to_be_bytes());
    assert!(!admitted(&narrow_fallback));
}

// One MarkGlyphSets array points every entry at the same large Coverage. HarfBuzz
// charges the Coverage's 600 record bytes on every visit, despite sharing bytes.
fn shared_coverage_mark_sets(count: usize) -> Vec<u8> {
    let mut bytes = gdef(0x0001_0002);
    bytes
        .get_mut(12..14)
        .unwrap()
        .copy_from_slice(&14u16.to_be_bytes());
    let coverage_offset =
        u32::try_from(4usize.saturating_add(4usize.saturating_mul(count))).unwrap();
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&u16::try_from(count).unwrap().to_be_bytes());
    for _ in 0..count {
        bytes.extend_from_slice(&coverage_offset.to_be_bytes());
    }
    bytes.extend_from_slice(&1u16.to_be_bytes());
    bytes.extend_from_slice(&300u16.to_be_bytes());
    for glyph in 0..300u16 {
        bytes.extend_from_slice(&glyph.to_be_bytes());
    }
    bytes
}

#[test]
fn adr0059_i1_gdef_budget_charges_repeated_coverage_bytes() {
    let within = shared_coverage_mark_sets(114);
    let beyond = shared_coverage_mark_sets(115);
    assert_eq!(within.len(), 1078);
    assert_eq!(beyond.len(), 1082);
    assert!(admitted(&within));
    assert!(!admitted(&beyond));
}

#[test]
fn adr0059_i1_gdef_unknown_subtable_formats_are_accepted() {
    // Unknown ClassDef (format 5), Coverage (format 5), CaretValue (format 4),
    // Device (format 4), and MarkGlyphSets (format 2) pass GDEF::sanitize.
    let mut bytes = gdef(0x0001_0002);
    let gcd_off = u16::try_from(bytes.len()).unwrap();
    bytes.extend_from_slice(&Buf::new().u16(5).done());

    let al_off = u16::try_from(bytes.len()).unwrap();
    // AttachList: coverage offset 4 (format 5), attachPoint count 0.
    bytes.extend_from_slice(&Buf::new().u16(4).u16(0).u16(5).done());

    let lcl_off = u16::try_from(bytes.len()).unwrap();
    // LigCaretList: coverage offset 6, ligGlyph count 1, ligGlyph[0] at 8.
    bytes.extend_from_slice(&Buf::new().u16(6).u16(1).u16(8).done());
    bytes.extend_from_slice(&Buf::new().u16(5).done()); // unknown coverage format 5 (2 bytes)
    // LigGlyph: count 2, caret[0] at 6 (format 4), caret[1] at 8 (format 3 -> device format 4).
    bytes.extend_from_slice(&Buf::new().u16(2).u16(6).u16(8).done());
    bytes.extend_from_slice(&Buf::new().u16(4).done()); // CaretValue format 4
    bytes.extend_from_slice(&Buf::new().u16(3).i16(0).u16(6).done()); // CaretValue format 3
    bytes.extend_from_slice(&Buf::new().u16(0).u16(0).u16(4).done()); // Device format 4

    let mgs_off = u16::try_from(bytes.len()).unwrap();
    bytes.extend_from_slice(&Buf::new().u16(2).done()); // MarkGlyphSets format 2

    bytes
        .get_mut(4..6)
        .unwrap()
        .copy_from_slice(&gcd_off.to_be_bytes());
    bytes
        .get_mut(6..8)
        .unwrap()
        .copy_from_slice(&al_off.to_be_bytes());
    bytes
        .get_mut(8..10)
        .unwrap()
        .copy_from_slice(&lcl_off.to_be_bytes());
    bytes
        .get_mut(12..14)
        .unwrap()
        .copy_from_slice(&mgs_off.to_be_bytes());
    assert!(admitted(&bytes));

    // Truncated unknown format header (< 2 bytes) is rejected.
    bytes.pop();
    assert!(!admitted(&bytes));
}

#[test]
fn adr0059_i1_gdef_v14_narrow_attach_coverage_charges_budget_before_array() {
    // GDEF 1.4 where narrow attachList has a valid Coverage before a truncated
    // attachPoint array (and attachList2 is valid). Combined with shared
    // markGlyphSetsDef coverages, narrow attachList's Coverage pushes total ops
    // past data.len() * 64, matching HarfBuzz's evaluation order.
    let mut bytes = gdef(0x0001_0004);
    let attach_off = u16::try_from(bytes.len()).unwrap();
    // Narrow AttachList: coverage at +4, attachPointCount = 5000 (does not fit).
    bytes.extend_from_slice(&Buf::new().u16(4).u16(5000).done());
    // Coverage format 1 with 2000 glyphs -> 4000 record bytes (4004 bytes).
    bytes.extend_from_slice(&Buf::new().u16(1).u16(2000).done());
    for g in 0..2000u16 {
        bytes.extend_from_slice(&g.to_be_bytes());
    }
    let attach2_off = u32::try_from(bytes.len()).unwrap();
    // Wide AttachList2: null coverage, 0 attachPoints (valid).
    bytes.extend_from_slice(&Buf::new().u16(0).u16(0).done());

    let mgs_off = u32::try_from(bytes.len()).unwrap();
    let count = 137usize;
    let cov_rel = u32::try_from(4 + 4 * count).unwrap();
    bytes.extend_from_slice(&Buf::new().u16(1).u16(u16::try_from(count).unwrap()).done());
    for _ in 0..count {
        bytes.extend_from_slice(&cov_rel.to_be_bytes());
    }
    bytes.extend_from_slice(&Buf::new().u16(1).u16(2000).done());
    for g in 0..2000u16 {
        bytes.extend_from_slice(&g.to_be_bytes());
    }

    bytes
        .get_mut(6..8)
        .unwrap()
        .copy_from_slice(&attach_off.to_be_bytes());
    bytes
        .get_mut(22..26)
        .unwrap()
        .copy_from_slice(&attach2_off.to_be_bytes());
    bytes
        .get_mut(34..38)
        .unwrap()
        .copy_from_slice(&mgs_off.to_be_bytes());

    assert_eq!(bytes.len(), 8606);
    assert!(!admitted(&bytes));

    // When narrow attachList has null coverage (0), total ops stay within budget.
    bytes
        .get_mut(attach_off as usize..attach_off as usize + 2)
        .unwrap()
        .copy_from_slice(&0u16.to_be_bytes());
    assert!(admitted(&bytes));
}
