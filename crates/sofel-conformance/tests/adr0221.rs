//! Root ADR 0221 on HarfBuzz's fonts: the seven reproductions of the
//! `diff_subset` findings, made by applying the ADR's byte changes to
//! fonts of `test/api/fonts` and `test/subset/data/fonts`, report the
//! new diagnostics (I1 to I8), the unchanged fonts report none of them
//! (I9), and subsetting and drawing give the results recorded before
//! the ADR was implemented (I10).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use sofel_conformance::paths;
use sofel_font::Font;
use sofel_geom::FnPen;
use sofel_outline::{Outlines, Scale, Scratch};
use sofel_read::{Diagnostic, GlyphId, Kind, Severity, Tag, validate};
use sofel_subset::{Input, SetKind, subset};

/// A reproduction: its name, its font and the bytes to change
/// (position in the file, value before, value after).
struct Reproduction {
    name: &'static str,
    font: &'static str,
    changes: &'static [(usize, u8, u8)],
}

const REPRODUCTIONS: [Reproduction; 7] = [
    Reproduction {
        name: "colr_varidx",
        font: "api/fonts/colr-negative-radii.ttf",
        changes: &[(1799, 0xFF, 0x9D)],
    },
    Reproduction {
        name: "gsub_cond",
        font: "api/fonts/feature-variation-precision-GSUB-legacy-large-third.ttf",
        changes: &[(1258, 0x00, 0x09)],
    },
    Reproduction {
        name: "gdef_caret",
        font: "subset/data/fonts/AnekBangla-subset.ttf",
        changes: &[(2025, 0x00, 0xFF)],
    },
    Reproduction {
        name: "varc_region",
        font: "api/fonts/varc-6868.ttf",
        changes: &[(2826, 0x00, 0x30)],
    },
    Reproduction {
        name: "varc_index1",
        font: "api/fonts/varc-condition-no-variation-index.ttf",
        changes: &[(1105, 0x0F, 0x14)],
    },
    Reproduction {
        name: "varc_cov",
        font: "api/fonts/varc-coverage-longer.ttf",
        changes: &[],
    },
    Reproduction {
        name: "varc_region_offsets",
        font: "api/fonts/varc-condition-no-variation-index.ttf",
        changes: &[(1011, 0x04, 0x00), (1042, 0x00, 0x64), (1043, 0x16, 0x6D)],
    },
];

fn original(r: &Reproduction) -> Vec<u8> {
    std::fs::read(paths::testdata().join("harfbuzz/test").join(r.font))
        .unwrap_or_else(|e| panic!("{}: {e} (run sh scripts/fetch-testdata.sh)", r.font))
}

fn reproduction(r: &Reproduction) -> Vec<u8> {
    let mut data = original(r);
    for &(at, before, after) in r.changes {
        assert_eq!(data[at], before, "{} at {at}", r.name);
        data[at] = after;
    }
    data
}

fn by_name(name: &str) -> &'static Reproduction {
    REPRODUCTIONS.iter().find(|r| r.name == name).unwrap()
}

fn is_new(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::MissingVariationRow { .. }
            | Kind::SparseRegionIndexOutOfRange { .. }
            | Kind::VarcIndexFirstOffsetNotOne { .. }
            | Kind::VarcIndexOffsetsNotSorted { .. }
            | Kind::VarcCoverageExceedsRecords { .. }
            | Kind::VarcStoreOutOfBounds { .. }
            | Kind::VarcDataSetUnknownFormat { .. }
            | Kind::VarcDeltaUnreadable { .. }
    )
}

fn diagnostics(data: &[u8]) -> Vec<Diagnostic> {
    let font = Font::new(data, 0).unwrap();
    let mut v = Vec::new();
    validate::sfnt(&font.sfnt(), &mut |d| v.push(d));
    v
}

fn new_kinds(data: &[u8]) -> Vec<(Tag, Kind)> {
    diagnostics(data)
        .into_iter()
        .filter(|d| is_new(&d.kind))
        .map(|d| (d.table, d.kind))
        .collect()
}

fn has_error(data: &[u8]) -> bool {
    diagnostics(data)
        .iter()
        .any(|d| d.severity == Severity::Error)
}

#[test]
fn adr0221_i1_i2_i3_i4_i6_i9_reproductions_report_warnings() {
    let cases = [
        (
            "colr_varidx",
            Tag::new(b"COLR"),
            Kind::MissingVariationRow {
                outer: 0x9DFF,
                inner: 0xFFFF,
            },
        ),
        (
            "gsub_cond",
            Tag::new(b"GSUB"),
            Kind::MissingVariationRow { outer: 9, inner: 0 },
        ),
        (
            "gdef_caret",
            Tag::new(b"GDEF"),
            Kind::MissingVariationRow {
                outer: 0xFF,
                inner: 3,
            },
        ),
        (
            "varc_region",
            Tag::new(b"VARC"),
            Kind::SparseRegionIndexOutOfRange {
                index: 12292,
                count: 39,
            },
        ),
        (
            "varc_cov",
            Tag::new(b"VARC"),
            Kind::VarcCoverageExceedsRecords {
                coverage: 8,
                count: 7,
            },
        ),
    ];
    for (name, tag, kind) in cases {
        let data = reproduction(by_name(name));
        let found = new_kinds(&data);
        assert!(found.contains(&(tag, kind)), "{name}: {found:?}");
        assert!(
            found
                .iter()
                .all(|(t, k)| *t == tag && k.severity() == Severity::Warning),
            "{name}: {found:?}"
        );
        assert!(!has_error(&data), "{name}: {:?}", diagnostics(&data));
    }
}

#[test]
fn adr0221_i5_i8_varc_index1_reports_the_unreadable_delta() {
    let data = reproduction(by_name("varc_index1"));
    let found = new_kinds(&data);
    let varc = Tag::new(b"VARC");
    assert!(
        found.contains(&(varc, Kind::VarcIndexOffsetsNotSorted { index: 2 })),
        "{found:?}"
    );
    assert!(
        found.contains(&(varc, Kind::VarcDeltaUnreadable { outer: 0, inner: 1 })),
        "{found:?}"
    );
    assert!(has_error(&data));
}

#[test]
fn adr0221_i7_i8_varc_region_offsets_reports_a_warning() {
    let data = reproduction(by_name("varc_region_offsets"));
    let found = new_kinds(&data);
    assert!(
        found
            .iter()
            .any(|(_, k)| matches!(k, Kind::VarcStoreOutOfBounds { .. })),
        "{found:?}"
    );
    assert!(!has_error(&data), "{:?}", diagnostics(&data));
}

#[test]
fn adr0221_i9_unchanged_fonts_report_nothing_new() {
    for r in &REPRODUCTIONS {
        if r.name == "varc_cov" {
            continue;
        }
        let data = original(r);
        assert_eq!(new_kinds(&data), vec![], "{}", r.font);
    }
}

/// FNV-1a over `bytes`.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The result of subsetting: the output's length and hash, or the error.
fn subset_result(data: &[u8], input: &Input) -> String {
    let font = Font::new(data, 0).unwrap();
    match subset(&font, input) {
        Ok(out) => format!("{} bytes {:016x}", out.len(), fnv(&out)),
        Err(e) => format!("error: {e}"),
    }
}

fn all_glyphs(data: &[u8]) -> Input {
    let n = Font::new(data, 0).unwrap().num_glyphs();
    Input::new().map_set(SetKind::Glyphs, |s| s.add_range(0, n - 1))
}

/// The glyphs of the LigCaretList's Coverage of GDEF.
fn caret_glyphs(data: &[u8]) -> Vec<u32> {
    let font = Font::new(data, 0).unwrap();
    let gdef = sofel_read::gdef::Gdef::new(font.table(Tag::new(b"GDEF")).unwrap()).unwrap();
    let list = gdef.lig_caret_list().unwrap().unwrap();
    let coverage = list.coverage().unwrap().unwrap();
    coverage
        .ranges()
        .flat_map(|(first, last)| first.0..=last.0)
        .collect()
}

/// The drawing of every glyph the VARC Coverage covers, with
/// `Outlines::draw` and `Outlines::load`, as one hash.
fn drawing(data: &[u8]) -> String {
    let font = Font::new(data, 0).unwrap();
    let varc = sofel_read::varc::Varc::new(font.table(Tag::new(b"VARC")).unwrap()).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut text = String::new();
    let mut glyphs = 0;
    for (first, last) in varc.coverage().ranges() {
        for g in first.0..=last.0 {
            glyphs += 1;
            let mut scratch = Scratch::default();
            let mut commands = Vec::new();
            let drawn = outlines.draw(
                GlyphId(g),
                Scale::Unscaled,
                &mut scratch,
                &mut FnPen(|c| commands.push(c)),
            );
            text.push_str(&format!("{g} draw {drawn:?} {commands:?}\n"));
            let mut scratch = Scratch::default();
            let loaded = outlines.load(GlyphId(g), Scale::Unscaled, &mut scratch);
            text.push_str(&format!(
                "{g} load {loaded:?} {:?} {:?}\n",
                scratch.points(),
                scratch.contour_ends()
            ));
        }
    }
    format!("{glyphs} glyphs {:016x}", fnv(text.as_bytes()))
}

/// What subsetting and drawing give: the seven reproductions subset
/// with every glyph, `gdef_caret` without the ligatures of the
/// LigCaretList, and the VARC glyphs of `varc_index1` and
/// `varc_region` drawn and loaded.
fn results() -> Vec<String> {
    let mut v = Vec::new();
    for r in &REPRODUCTIONS {
        let data = reproduction(r);
        v.push(format!(
            "{} {}",
            r.name,
            subset_result(&data, &all_glyphs(&data))
        ));
    }
    let data = reproduction(by_name("gdef_caret"));
    let carets = caret_glyphs(&data);
    assert!(!carets.is_empty());
    let n = Font::new(&data, 0).unwrap().num_glyphs();
    let input = Input::new().map_set(SetKind::Glyphs, |s| {
        (0..n)
            .filter(|g| !carets.contains(g))
            .for_each(|g| s.add(g))
    });
    v.push(format!(
        "gdef_caret without ligatures {}",
        subset_result(&data, &input)
    ));
    for name in ["varc_index1", "varc_region"] {
        v.push(format!(
            "{name} drawing {}",
            drawing(&reproduction(by_name(name)))
        ));
    }
    v
}

/// The results of [`results`] before root ADR 0221 was implemented
/// (sofel at commit 698c4ee6).
const RECORDED: [&str; 10] = [
    "colr_varidx error: malformed table COLR",
    "gsub_cond error: malformed table GSUB",
    "gdef_caret error: malformed table GDEF",
    "varc_region error: malformed table VARC",
    "varc_index1 error: malformed table VARC",
    "varc_cov error: malformed table VARC",
    "varc_region_offsets 2228 bytes d3958fd2d401a131",
    "gdef_caret without ligatures error: malformed table GDEF",
    "varc_index1 drawing 4 glyphs d6512f9d75fd8e10",
    "varc_region drawing 4 glyphs c6804ccb9adf9091",
];

#[test]
fn adr0221_i10_subsetting_and_drawing_are_unchanged() {
    assert_eq!(results(), RECORDED);
}
