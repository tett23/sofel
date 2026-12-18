//! Root ADR 0236: GDEF subsetting sanitizes the table's subtables as
//! HarfBuzz 15.1.0's `GDEF::sanitize` does and returns
//! `Malformed { tag: GDEF }` for any broken subtable (I1), instead of
//! copying truncated `AttachPoint` arrays or passing out-of-bounds
//! subtable offsets. Valid GDEF tables subset without validator `Error`
//! (I2, I3).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::panic,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "support/adr0109_fonts.rs"]
mod fonts;

use build::*;
use fonts::font_with;
use sofel_font::Font;
use sofel_font::read::sfnt::Sfnt;
use sofel_font::read::{Severity, Tag, gdef, validate};
use sofel_subset::{Flags, Input, SetKind, SubsetError, subset};

/// The font of the `subset` fuzz target's input
/// `crash-a56606ecc2bea8d87b690df4cbf5581d59f87029` (227 bytes) without
/// its first six bytes of flags and sets: a 200-byte GDEF at offset 0
/// with out-of-bounds `LigCaretList` / `MarkAttachClassDef` offsets and
/// an `AttachList` whose `attachPointCount` (21333) does not fit.
const FUZZ_GDEF_SUBTABLE: &[u8] = include_bytes!("fuzz-inputs/adr0236-fuzz-gdef-subtable.bin");

/// `crash-784ad86461d437b014a7249e49181117fe5dd590` (531 bytes).
const CRASH_784AD864: &str = "05eYtLS0AAEAAAAGAGUBAIRgR0xZRtmXmgAAAAAAAAAALbQvtAEAAAAAAAQAAEdTVUJtYXhw9gAAAAAAAAAAAAA6R0RFRgBBCQAAAAAAAAAAyGhlYWQA9/8AAAAAAAAAAFW0AQAAAAAABAAAR1NVQm1heHD2AAAAAAAAAAAAAE1HREVGAEEJAAAAAAAAAADIaGVhZAD3//z8bWF4cPwAAAAAAAAAAAAAL01WU1RBVAkAAAABQ0ZGILS0AAEAAAAGTVYAAAAAJmhlYWQAAABBUjv8R2dseWb8YGNvegEAAAAAAGVhZWgA/v///wQAYgBP/PxtYXhw/AAAAAAAAAAAAAAvR1NVQgAACQAAAAEAAAAAJmhlYWQAAAAAAAAAAAAAADZTVkcgLBEAALi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLh0AP////9GSVNE////UgAAAABmcGdtZe4ASkRURgAAAAAAL2hlYWS0AAG4AAAEAAAAAC9oZWFktAABAAAABAAAAABB//8EAEAAAAAAAAAAAAAvaGVhZDdFQkQ2LLQAAQAAAAQAAAAAEQD//////////////////wC4bXR4dWUAAEpEVEZ0";

/// `crash-284bd8151df91b41e3e45794027e6f16b65fc644` (217 bytes).
const CRASH_284BD815: &str = "05eYtLS0AAEAAAAGAGUBAIRgR0xZRtmXmgAAAAAAAAAALbQvtAEAAAAAAAQAAEdTVUJtYXhw9gAAAAAAAAAAAAA6R0RFRgBBCQAAAAAAAAAAyGhlYWQA9/8AAAAAAAAAAFW0AQAAAAAABAAAR1NVQm1heHD2AAAAAAAAAAAAQVQJAABGAEEJAAAAAAAAAADIaGVhZAD3//z8bWF4cPwAAAAAAAAAAAAAL01WU1RBVAkAAAABAENPTFIAZWFkAAAAAAAAAAAAADdFQkQ9AAAAAAAAADYsEQAAdA==";

/// The six bytes that the fuzz target read before the fonts.
const FUZZ_CONFIG: [u8; 6] = [0xd3, 0x97, 0x98, 0xb4, 0xb4, 0xb4];

const GDEF: Tag = Tag::new(b"GDEF");

fn base64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => u32::from(c - b'A'),
        b'a'..=b'z' => u32::from(c - b'a') + 26,
        b'0'..=b'9' => u32::from(c - b'0') + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not Base64: {c}"),
    };
    let digits: Vec<u32> = text.bytes().filter(|&c| c != b'=').map(value).collect();
    let mut out = Vec::new();
    for chunk in digits.chunks(4) {
        let n = chunk.iter().fold(0u32, |a, &d| a << 6 | d) << (6 * (4 - chunk.len()));
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    out
}

fn fuzz_input(font: &Font<'_>, head: &[u8; 6]) -> Input {
    let flags = u32::from(u16::from_be_bytes([head[0], head[1]]));
    let first = u32::from(u16::from_be_bytes([head[2], head[3]]));
    let pdf = if head[4] & 0x80 != 0 {
        Flags::PDF_REQUIRED_TABLES
    } else {
        Flags::DEFAULT
    };
    let count = u32::from(head[4] & 0x7F);
    let chars = u32::from(head[5]);
    let input = Input::new()
        .with_flags(Flags(flags & 0x7FFF) | pdf)
        .map_set(SetKind::Glyphs, |s| {
            s.add_range(first, first.saturating_add(count))
        })
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars));
    if flags & 0x8000 != 0 {
        input.with_all_axes_pinned_to_default(font).unwrap_or(input)
    } else {
        input
    }
}

fn malformed() -> Result<Vec<u8>, SubsetError> {
    Err(SubsetError::Malformed { tag: GDEF })
}

fn glyphs(ids: &[u32]) -> Input {
    Input::new().map_set(SetKind::Glyphs, |s| {
        for &g in ids {
            s.add(g);
        }
    })
}

fn with_gdef(gdef: Vec<u8>) -> Vec<u8> {
    font_with(vec![(b"GDEF", gdef)])
}

fn gdef_header(version: u32) -> Vec<u8> {
    let mut b = Buf::new().u32(version).u16(0).u16(0).u16(0).u16(0);
    if version >= 0x0001_0002 {
        b = b.u16(0);
    }
    if version >= 0x0001_0003 {
        b = b.u32(0);
    }
    if version >= 0x0001_0004 {
        for _ in 0..5 {
            b = b.u32(0);
        }
    }
    b.done()
}

fn attach_list(glyph: u16, points: &[u16]) -> Vec<u8> {
    let mut pt = Buf::new().u16(points.len() as u16);
    for &p in points {
        pt = pt.u16(p);
    }
    link(
        Buf::new().u16(0).u16(1).u16(0).done(),
        vec![(0, 2, coverage1(&[glyph])), (4, 2, pt.done())],
    )
}

fn lig_caret_list_valid(wide: bool) -> Vec<u8> {
    let dev = device(10, 10, 3, &[0x0300]);
    let carets = link(
        Buf::new().u16(3).u16(0).u16(0).u16(0).done(),
        vec![
            (2, 2, Buf::new().u16(1).i16(-40).done()),
            (4, 2, Buf::new().u16(2).u16(5).done()),
            (
                6,
                2,
                link(Buf::new().u16(3).i16(300).u16(0).done(), vec![(4, 2, dev)]),
            ),
        ],
    );
    if wide {
        link(
            Buf::new().u32(0).u24(1).u24(0).done(),
            vec![(0, 4, coverage1(&[2])), (7, 3, carets)],
        )
    } else {
        link(
            Buf::new().u16(0).u16(1).u16(0).done(),
            vec![(0, 2, coverage1(&[2])), (4, 2, carets)],
        )
    }
}

fn mark_sets_valid() -> Vec<u8> {
    link(
        Buf::new().u16(1).u16(1).u32(0).done(),
        vec![(4, 4, coverage1(&[1]))],
    )
}

fn assert_valid_output(font_bytes: &[u8], input: &Input) -> Vec<u8> {
    let out = subset(&Font::new(font_bytes, 0).unwrap(), input).unwrap();
    let sfnt = Sfnt::new(&out).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&sfnt, &mut |d| {
        if d.severity == Severity::Error {
            errors.push(format!("{d:?}"));
        }
    });
    assert!(errors.is_empty(), "{errors:?}");
    if let Some(table) = sfnt.table(GDEF) {
        let mut gdef_errors = Vec::new();
        gdef::validate(table, &mut |d| {
            if d.severity == Severity::Error {
                gdef_errors.push(format!("{d:?}"));
            }
        });
        assert!(gdef_errors.is_empty(), "{gdef_errors:?}");
    }
    out
}

fn hb_subset_gids(font: &[u8], gids: &str, name: &str) -> Option<Option<Vec<u8>>> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let hb_dump = std::env::var_os("SOFEL_HB_DUMP").map_or_else(
        || root.join("target/hb-dump/hb-dump"),
        std::path::PathBuf::from,
    );
    if !hb_dump.exists() {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_HB_DUMP").is_none(),
            "missing {}; run tools/hb-dump/build.sh",
            hb_dump.display()
        );
        return None;
    }
    let dir = std::env::temp_dir().join(format!(
        "sofel-adr0236-{}-{}-{name}",
        std::process::id(),
        font.len()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let input = dir.join("in.ttf");
    let output = dir.join("out.ttf");
    std::fs::write(&input, font).unwrap();
    let status = std::process::Command::new(&hb_dump)
        .arg("--subset")
        .arg(format!("--font-file={}", input.display()))
        .arg(format!("--output-file={}", output.display()))
        .arg(format!("--gids={gids}"))
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    let result = status.success().then(|| std::fs::read(&output).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    Some(result)
}

#[test]
fn adr0236_i1_fuzz_inputs_return_malformed() {
    let raw_784 = base64(CRASH_784AD864);
    let raw_284 = base64(CRASH_284BD815);
    let cases: [(&str, [u8; 6], &[u8]); 3] = [
        ("crash-a56606ec", FUZZ_CONFIG, FUZZ_GDEF_SUBTABLE),
        (
            "crash-784ad864",
            raw_784[..6].try_into().unwrap(),
            &raw_784[6..],
        ),
        (
            "crash-284bd815",
            raw_284[..6].try_into().unwrap(),
            &raw_284[6..],
        ),
    ];
    for (name, head, font_bytes) in cases {
        let font = Font::new(font_bytes, 0).unwrap();
        let input = fuzz_input(&font, &head);
        assert_eq!(subset(&font, &input), malformed(), "{name}");
    }
}

#[test]
fn adr0236_i1_broken_gdef_subtables_return_malformed() {
    let mut cases: Vec<(&str, Vec<u8>)> = Vec::new();

    // ClassDef (GlyphClassDef & MarkAttachClassDef): OOB offset and truncated ClassDef.
    for (name, at) in [
        ("glyph-class-def", 4usize),
        ("mark-attach-class-def", 10usize),
    ] {
        let mut oob = gdef_header(0x0001_0000);
        oob[at..at + 2].copy_from_slice(&0xffffu16.to_be_bytes());
        cases.push((name, oob));

        let mut trunc = link(
            gdef_header(0x0001_0000),
            vec![(at, 2, class_def1(1, &[1, 2]))],
        );
        trunc.pop();
        cases.push((name, trunc));
    }

    // AttachList: OOB header offset, truncated AttachList, OOB AttachPoint,
    // AttachPoint whose pointCount exceeds table end (last byte stripped).
    {
        let mut oob = gdef_header(0x0001_0000);
        oob[6..8].copy_from_slice(&0x100u16.to_be_bytes());
        cases.push(("attach-list-oob", oob));

        let trunc_list = link(
            gdef_header(0x0001_0000),
            vec![(6, 2, Buf::new().u16(0).u16(5).done())],
        );
        cases.push(("attach-list-count-oob", trunc_list));

        let mut al_oob_cov = attach_list(1, &[3]);
        al_oob_cov[0..2].copy_from_slice(&0x200u16.to_be_bytes());
        cases.push((
            "attach-list-cov-oob",
            link(gdef_header(0x0001_0000), vec![(6, 2, al_oob_cov)]),
        ));

        let mut al_oob_pt = attach_list(1, &[3]);
        al_oob_pt[4..6].copy_from_slice(&0x200u16.to_be_bytes());
        cases.push((
            "attach-point-oob",
            link(gdef_header(0x0001_0000), vec![(6, 2, al_oob_pt)]),
        ));

        // AttachPoint claims 3 contour points (8 bytes), truncated to 4 bytes.
        let mut trunc_pt = link(
            gdef_header(0x0001_0000),
            vec![(6, 2, attach_list(1, &[10, 20, 30]))],
        );
        trunc_pt.truncate(trunc_pt.len() - 4);
        cases.push(("attach-point-len-exceeds-end", trunc_pt));

        // AttachPoint with pointCount = 1 (needs 4 bytes), 1 byte short (3 bytes).
        let mut one_short = link(
            gdef_header(0x0001_0000),
            vec![(6, 2, attach_list(1, &[10]))],
        );
        one_short.pop();
        cases.push(("attach-point-one-byte-short", one_short));
    }

    // LigCaretList (v1.0 narrow and v1.4 wide): OOB offset, truncated CaretValue / Device.
    {
        let mut oob = gdef_header(0x0001_0000);
        oob[8..10].copy_from_slice(&0x100u16.to_be_bytes());
        cases.push(("lig-caret-oob", oob));

        let mut trunc_dev = link(
            gdef_header(0x0001_0000),
            vec![(8, 2, lig_caret_list_valid(false))],
        );
        trunc_dev.pop();
        cases.push(("lig-caret-device-truncated", trunc_dev));

        let mut wide = link(
            gdef_header(0x0001_0004),
            vec![(26, 4, lig_caret_list_valid(true))],
        );
        wide.pop();
        cases.push(("lig-caret-v14-device-truncated", wide));

        let mut wide_oob = gdef_header(0x0001_0004);
        wide_oob[26..30].copy_from_slice(&0x1000u32.to_be_bytes());
        cases.push(("lig-caret-v14-oob", wide_oob));
    }

    // MarkGlyphSetsDef (v1.2 and v1.4 wide): OOB offset, OOB coverage offset, truncated coverage.
    {
        let mut oob = gdef_header(0x0001_0002);
        oob[12..14].copy_from_slice(&0x100u16.to_be_bytes());
        cases.push(("mark-sets-oob", oob));

        let bad_cov_off = Buf::new().u16(1).u16(1).u32(0x100).done();
        cases.push((
            "mark-sets-cov-oob",
            link(gdef_header(0x0001_0002), vec![(12, 2, bad_cov_off)]),
        ));

        let mut trunc_cov = link(gdef_header(0x0001_0002), vec![(12, 2, mark_sets_valid())]);
        trunc_cov.pop();
        cases.push(("mark-sets-cov-truncated", trunc_cov));

        let mut wide_oob = gdef_header(0x0001_0004);
        wide_oob[34..38].copy_from_slice(&0x1000u32.to_be_bytes());
        cases.push(("mark-sets-v14-oob", wide_oob));
    }

    // ItemVariationStore (v1.3): OOB store, bad format, truncated VarData.
    {
        let mut oob = gdef_header(0x0001_0003);
        oob[14..18].copy_from_slice(&0x1000u32.to_be_bytes());
        cases.push(("var-store-oob", oob));

        let bad_fmt = Buf::new().u16(2).u32(0).u16(0).done();
        cases.push((
            "var-store-bad-format",
            link(gdef_header(0x0001_0003), vec![(14, 4, bad_fmt)]),
        ));

        let mut bad_vardata = fonts::store3();
        bad_vardata.pop();
        cases.push((
            "var-store-truncated-vardata",
            link(gdef_header(0x0001_0003), vec![(14, 4, bad_vardata)]),
        ));
    }

    for (name, gdef) in cases {
        let font_bytes = with_gdef(gdef);
        let font = Font::new(&font_bytes, 0).unwrap();
        // Even if the broken subtable covers a glyph that is not kept,
        // HarfBuzz sanitizes the entire GDEF table up front.
        assert_eq!(subset(&font, &glyphs(&[0, 1, 2])), malformed(), "{name}");
        assert_eq!(subset(&font, &glyphs(&[3])), malformed(), "{name} (unkept)");
        if let Some(hb) = hb_subset_gids(&font_bytes, "0,1,2", name) {
            assert_eq!(hb, None, "hb-subset accepted {name}");
        }
    }
}

#[test]
fn adr0236_i2_i3_valid_gdef_subsets_without_error() {
    // Empty headers from 1.0 to 1.5 with null subtable offsets.
    for version in [
        0x0001_0000,
        0x0001_0001,
        0x0001_0002,
        0x0001_0003,
        0x0001_0004,
        0x0001_0005,
    ] {
        let font = with_gdef(gdef_header(version));
        let out = assert_valid_output(&font, &glyphs(&[0, 1, 2]));
        if let Some(hb) = hb_subset_gids(&font, "0,1,2", &format!("empty-{version:x}")) {
            assert_eq!(Some(out), hb, "version {version:#x}");
        }
    }

    // Valid GDEF 1.2 with ClassDef, AttachList (exact-fit AttachPoint + null offset),
    // LigCaretList (formats 1, 2, 3 with exact-fit Device), MarkAttachClassDef, MarkGlyphSetsDef.
    let al_with_null = {
        let pt = Buf::new().u16(2).u16(5).u16(9).done();
        link(
            Buf::new().u16(0).u16(2).u16(0).u16(0).done(),
            vec![(0, 2, coverage1(&[1, 2])), (4, 2, pt)],
        )
    };
    let gdef12 = link(
        gdef_header(0x0001_0002),
        vec![
            (4, 2, class_def2(&[(1, 3, 1)])),
            (6, 2, al_with_null),
            (8, 2, lig_caret_list_valid(false)),
            (10, 2, class_def1(1, &[1, 2])),
            (12, 2, mark_sets_valid()),
        ],
    );
    let font12 = with_gdef(gdef12);
    let out12 = assert_valid_output(&font12, &glyphs(&[1, 2]));
    assert!(Sfnt::new(&out12).unwrap().table(GDEF).is_some());
    if let Some(hb) = hb_subset_gids(&font12, "1,2", "gdef12") {
        assert_eq!(Some(out12), hb, "gdef12");
    }

    // Valid GDEF 1.4 with wide LigCaretList and MarkGlyphSetsDef2.
    let gdef14 = link(
        gdef_header(0x0001_0004),
        vec![
            (18, 4, class_def2(&[(1, 3, 1)])),
            (22, 4, attach_list(1, &[4, 8])),
            (26, 4, lig_caret_list_valid(true)),
            (30, 4, class_def1(1, &[1])),
            (34, 4, mark_sets_valid()),
        ],
    );
    let font14 = with_gdef(gdef14);
    let out14 = assert_valid_output(&font14, &glyphs(&[1, 2]));
    assert!(Sfnt::new(&out14).unwrap().table(GDEF).is_some());
    if let Some(hb) = hb_subset_gids(&font14, "1,2", "gdef14") {
        assert_eq!(Some(out14), hb, "gdef14");
    }

    // Unknown subtable formats accepted by HarfBuzz's GDEF::sanitize
    // (Coverage format 5, CaretValue format 4, MarkGlyphSets format 2).
    let unknown_cov_al = link(
        Buf::new().u16(0).u16(0).done(),
        vec![(0, 2, Buf::new().u16(5).done())],
    );
    let unknown_caret_lig = link(
        Buf::new().u16(0).u16(1).u16(0).done(),
        vec![
            (0, 2, coverage1(&[1])),
            (
                4,
                2,
                link(
                    Buf::new().u16(1).u16(0).done(),
                    vec![(2, 2, Buf::new().u16(4).done())],
                ),
            ),
        ],
    );
    let unknown_mark_sets = Buf::new().u16(2).done();
    let gdef_unknown = link(
        gdef_header(0x0001_0002),
        vec![
            (4, 2, Buf::new().u16(5).done()),
            (6, 2, unknown_cov_al),
            (8, 2, unknown_caret_lig),
            (12, 2, unknown_mark_sets),
        ],
    );
    let font_unknown = with_gdef(gdef_unknown);
    let out_unknown = assert_valid_output(&font_unknown, &glyphs(&[1, 2]));
    if let Some(hb) = hb_subset_gids(&font_unknown, "1,2", "gdef-unknown") {
        assert_eq!(Some(out_unknown), hb, "gdef-unknown");
    }
}
