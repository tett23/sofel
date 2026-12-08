//! ADR 0173: `Flags::PDF_REQUIRED_TABLES` adds the missing `cvt `, `prep`
//! and `fpgm` tables of a glyf output as zero-length tables, and leaves
//! every other output as it was.
//!
//! The cases are the fonts and inputs of the ADR's boundary table, all
//! under `target/testdata/harfbuzz/`. The "original output" of a case is
//! its output without the flag.

#![allow(
    clippy::all,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::arithmetic_side_effects
)]

use std::process::Command;

use sofel_conformance::paths;
use sofel_font::Font;
use sofel_font::var::Location;
use sofel_outline::{HintMode, HintTarget, OutlineError, Outlines, Scratch};
use sofel_read::GlyphId;
use sofel_read::sfnt::Sfnt;
use sofel_subset::Flags;

const HINT_TABLES: [&[u8; 4]; 3] = [b"cvt ", b"fpgm", b"prep"];
const NINE: [&[u8; 4]; 9] = [
    b"cvt ", b"fpgm", b"glyf", b"head", b"hhea", b"hmtx", b"loca", b"maxp", b"prep",
];

/// A case of the boundary table: its name, the font under
/// `target/testdata/harfbuzz/`, the `hb-subset` options besides the font,
/// and the hint tables the flag adds.
struct Case {
    name: &'static str,
    font: &'static str,
    options: &'static [&'static str],
    added: &'static [&'static [u8; 4]],
}

const SERIF: &str = "test/subset/data/fonts/SourceSerifVariable-Roman.ttf";
const AMIRI: &str = "perf/fonts/Amiri-Regular.ttf";
const ALL_THREE: &[&[u8; 4]] = &[b"cvt ", b"fpgm", b"prep"];

/// The glyf cases that get tables (I2 to I5).
const ADDING: &[Case] = &[
    Case {
        name: "serif",
        font: SERIF,
        options: &["--gids=0-19"],
        added: ALL_THREE,
    },
    Case {
        name: "roboto",
        font: "perf/fonts/Roboto-Regular.ttf",
        options: &["--gids=0-19"],
        added: ALL_THREE,
    },
    Case {
        name: "amiri",
        font: AMIRI,
        options: &["--gids=0-19"],
        added: &[b"fpgm"],
    },
    Case {
        name: "twemoji",
        font: "test/api/fonts/TwemojiMozilla.subset.default.32.ttf",
        options: &["--gids=0-19"],
        added: &[b"fpgm", b"prep"],
    },
    Case {
        name: "serif-pinned",
        font: SERIF,
        options: &["--gids=0-19", "--instance=*=drop"],
        added: ALL_THREE,
    },
    Case {
        name: "serif-retain-gids",
        font: SERIF,
        options: &["--gids=0-19", "--retain-gids"],
        added: ALL_THREE,
    },
    Case {
        name: "amiri-no-hinting",
        font: AMIRI,
        options: &["--gids=0-19", "--no-hinting"],
        added: ALL_THREE,
    },
];

/// The cases whose output the flag does not change (I6, I8, I9).
const UNCHANGED: &[Case] = &[
    Case {
        name: "noto-nastaliq",
        font: "test/subset/data/fonts/NotoNastaliqUrdu-Bold.ttf",
        options: &["--gids=0-19"],
        added: &[],
    },
    Case {
        name: "source-sans-cff",
        font: "test/subset/data/fonts/SourceSansPro-Regular.otf",
        options: &["--gids=0-19"],
        added: &[],
    },
    Case {
        name: "adobe-vf-cff2",
        font: "test/subset/data/fonts/AdobeVFPrototype.otf",
        options: &["--gids=0-19"],
        added: &[],
    },
    Case {
        name: "amiri-without-glyf",
        font: AMIRI,
        options: &["--gids=0-19", "--drop-tables+=glyf"],
        added: &[],
    },
];

impl Case {
    fn path(&self) -> std::path::PathBuf {
        paths::testdata().join("harfbuzz").join(self.font)
    }

    /// The `hb-subset` arguments of the case.
    fn args(&self) -> Vec<String> {
        std::iter::once(format!("--font-file={}", self.path().display()))
            .chain(self.options.iter().map(|o| (*o).to_string()))
            .collect()
    }

    fn bytes(&self) -> Vec<u8> {
        let path = self.path();
        paths::require(&path, "HarfBuzz test data").unwrap_or_else(|e| panic!("{e}"));
        std::fs::read(path).unwrap()
    }

    /// sofel's output of the case, with `extra` added to the flags.
    fn subset(&self, extra: Flags) -> Vec<u8> {
        let bytes = self.bytes();
        let font = Font::new(&bytes, 0).unwrap();
        let opts = sofel_cli::subset::parse(&self.args()).unwrap();
        let input = sofel_cli::subset::resolve(&opts, &font).unwrap();
        let input = input.clone().with_flags(input.flags() | extra);
        sofel_cli::subset::subset_once(&font, &input, None)
            .unwrap_or_else(|e| panic!("{}: {e}", self.name))
    }

    fn original(&self) -> Vec<u8> {
        self.subset(Flags::DEFAULT)
    }

    fn flagged(&self) -> Vec<u8> {
        self.subset(Flags::PDF_REQUIRED_TABLES)
    }
}

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// A table record: tag, checksum, offset and length.
struct Record {
    tag: [u8; 4],
    checksum: u32,
    offset: usize,
    length: usize,
}

/// The table records, read without sofel's readers.
fn records(font: &[u8]) -> Vec<Record> {
    let n = usize::from(be16(font, 4));
    (0..n)
        .map(|i| {
            let at = 12 + 16 * i;
            Record {
                tag: font[at..at + 4].try_into().unwrap(),
                checksum: be32(font, at + 4),
                offset: be32(font, at + 8) as usize,
                length: be32(font, at + 12) as usize,
            }
        })
        .collect()
}

/// OpenType's "Calculating checksums": the sum of the uint32 values of
/// `data` padded with zeros to a multiple of four bytes.
fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn table<'a>(font: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    records(font)
        .into_iter()
        .find(|r| &r.tag == tag)
        .map(|r| &font[r.offset..r.offset + r.length])
}

/// I3: sorted records, checksums, `checkSumAdjustment`, offsets on four
/// byte boundaries inside the file.
fn check_directory(name: &str, font: &[u8]) {
    let recs = records(font);
    let len = font.len();
    assert!(
        recs.windows(2).all(|w| w[0].tag < w[1].tag),
        "{name}: records not in tag order"
    );
    for r in &recs {
        let tag = String::from_utf8_lossy(&r.tag);
        assert_eq!(r.offset % 4, 0, "{name} {tag}: offset {}", r.offset);
        assert!(r.offset < len, "{name} {tag}: offset {} of {len}", r.offset);
        assert!(r.offset + r.length <= len, "{name} {tag}: past the end");
        let data = &font[r.offset..r.offset + r.length];
        let data = if &r.tag == b"head" {
            let mut d = data.to_vec();
            d[8..12].fill(0);
            d
        } else {
            data.to_vec()
        };
        assert_eq!(r.checksum, checksum(&data), "{name} {tag}: checksum");
    }
    let head = recs.iter().find(|r| &r.tag == b"head").unwrap();
    let mut whole = font.to_vec();
    whole[head.offset + 8..head.offset + 12].fill(0);
    assert_eq!(
        be32(font, head.offset + 8),
        0xB1B0_AFBAu32.wrapping_sub(checksum(&whole)),
        "{name}: checkSumAdjustment"
    );
}

/// HarfBuzz's output for `args`.
fn harfbuzz(args: &[String], name: &str) -> Vec<u8> {
    let exe = paths::hb_dump();
    paths::require(&exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    let out = std::env::temp_dir().join(format!("sofel-adr0173-{}-{name}.ttf", std::process::id()));
    let r = Command::new(&exe)
        .arg("--subset")
        .args(args)
        .arg(format!("--output-file={}", out.display()))
        .output()
        .unwrap();
    assert!(
        r.status.success(),
        "{name}: hb-dump exited with {}: {}",
        r.status,
        String::from_utf8_lossy(&r.stderr)
    );
    let bytes = std::fs::read(&out).unwrap();
    std::fs::remove_file(&out).unwrap();
    bytes
}

#[test]
fn adr0173_i1_unflagged_output_matches_harfbuzz() {
    for case in ADDING.iter().chain(UNCHANGED) {
        let theirs = harfbuzz(&case.args(), case.name);
        assert!(
            case.original() == theirs,
            "{}: sofel and hb-dump differ",
            case.name
        );
    }
}

#[test]
fn adr0173_i2_i3_adr0174_i3_glyf_output_has_nine_tables() {
    for case in ADDING {
        let original = case.original();
        let flagged = case.flagged();
        let name = case.name;
        // I2: the hint tables are there; with the six others, all nine.
        for tag in HINT_TABLES {
            assert!(table(&flagged, tag).is_some(), "{name}: no {tag:?}");
        }
        if NINE
            .iter()
            .filter(|t| !HINT_TABLES.contains(t))
            .all(|t| table(&original, t).is_some())
        {
            for tag in NINE {
                assert!(table(&flagged, tag).is_some(), "{name}: no {tag:?}");
            }
        }
        // I3.
        check_directory(name, &flagged);
        // ADR 0174 I3: the original tables unchanged, the added ones empty.
        // `head`'s checkSumAdjustment covers the whole file, so it is
        // left out of the comparison (I3 checks it).
        let orig = records(&original);
        let without_adjustment = |tag: &[u8; 4], data: &[u8]| {
            let mut d = data.to_vec();
            if tag == b"head" {
                d[8..12].fill(0);
            }
            d
        };
        for r in &orig {
            assert_eq!(
                table(&flagged, &r.tag).map(|d| without_adjustment(&r.tag, d)),
                Some(without_adjustment(
                    &r.tag,
                    &original[r.offset..r.offset + r.length]
                )),
                "{name}: {:?} changed",
                String::from_utf8_lossy(&r.tag)
            );
        }
        let added: Vec<[u8; 4]> = records(&flagged)
            .iter()
            .filter(|r| !orig.iter().any(|o| o.tag == r.tag))
            .map(|r| {
                assert_eq!(r.length, 0, "{name}: added table not empty");
                r.tag
            })
            .collect();
        let expected: Vec<[u8; 4]> = case.added.iter().map(|t| **t).collect();
        assert_eq!(added, expected, "{name}: added tables");
        // RETAIN_GIDS keeps the glyph count.
        assert_eq!(
            Font::new(&flagged, 0).unwrap().num_glyphs(),
            Font::new(&original, 0).unwrap().num_glyphs(),
            "{name}: glyph count"
        );
    }
}

/// Every glyph's outline and advance with `mode` at ppem 12 to 14 and the
/// normal target, or the error.
fn outlines(font: &[u8], mode: HintMode) -> Vec<String> {
    let font = Font::new(font, 0).unwrap();
    let location = Location::new(&font, None, &[]);
    let outlines = Outlines::new(font.instance(&location));
    let mut scratch = Scratch::default();
    let mut lines = Vec::new();
    for ppem in 12..=14 {
        for gid in 0..font.num_glyphs() {
            let loaded: Result<_, OutlineError> =
                outlines.load_with_hint(GlyphId(gid), ppem, mode, HintTarget::Normal, &mut scratch);
            lines.push(match loaded {
                Err(e) => format!("{ppem} {gid} error {e:?}"),
                Ok((_, advance)) => format!(
                    "{ppem} {gid} advance {advance} points {:?} tags {:?} ends {:?}",
                    scratch.points(),
                    scratch.point_tags(),
                    scratch.contour_ends()
                ),
            });
        }
    }
    lines
}

#[test]
fn adr0173_i5_outlines_and_advances_unchanged() {
    for case in ADDING {
        let original = case.original();
        let flagged = case.flagged();
        for mode in [HintMode::None, HintMode::NativeV40, HintMode::Auto] {
            let expected = outlines(&original, mode);
            // Twemoji's glyf table has no outline.
            assert!(
                case.name == "twemoji" || expected.iter().any(|l| l.contains("points [P")),
                "{}: {mode:?} loads no outline",
                case.name
            );
            assert!(
                expected == outlines(&flagged, mode),
                "{}: {mode:?} outlines differ",
                case.name
            );
        }
    }
}

#[test]
fn adr0173_i6_cff_output_unchanged() {
    for case in UNCHANGED.iter().filter(|c| c.font.ends_with(".otf")) {
        let original = case.original();
        let sfnt = Sfnt::new(&original).unwrap();
        assert!(
            sfnt.table(sofel_read::Tag::new(b"CFF ")).is_some()
                || sfnt.table(sofel_read::Tag::new(b"CFF2")).is_some(),
            "{}: no CFF",
            case.name
        );
        assert!(original == case.flagged(), "{}: changed", case.name);
    }
}

#[test]
fn adr0173_i7_output_is_deterministic() {
    for case in ADDING {
        assert!(case.flagged() == case.flagged(), "{}", case.name);
    }
}

#[test]
fn adr0173_i8_complete_hint_tables_unchanged() {
    let case = &UNCHANGED[0];
    let original = case.original();
    for tag in HINT_TABLES {
        assert!(table(&original, tag).is_some(), "no {tag:?}");
    }
    assert!(original == case.flagged());
}

#[test]
fn adr0173_i9_output_without_glyf_unchanged() {
    let case = &UNCHANGED[3];
    let original = case.original();
    assert!(table(&original, b"glyf").is_none());
    assert!(original == case.flagged());
}

#[test]
fn adr0173_a3_flag_value_is_in_all() {
    assert_eq!(Flags::PDF_REQUIRED_TABLES, Flags(0x8000_0000));
    assert_eq!(Flags::ALL, Flags(0x8000_FFFF));
}
