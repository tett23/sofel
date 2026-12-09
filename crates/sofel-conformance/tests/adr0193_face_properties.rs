//! BDF and PCF properties, charset pairs and charmaps, AFM track kerning,
//! format names and `name` language tags, compared with pinned FreeType
//! through `ft-dump` (root ADR 0193).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-bitmapfont/tests/support/adr0193.rs"]
mod bitmap;
#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code, clippy::all)]
mod build;

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use bitmap::{PcfValue, bdf, pcf};
use sofel_conformance::paths;
use sofel_font::{
    BdfProperty, BitmapFace, BitmapFormat, Font, LangTagError, TrackKerning, Type1Face, Type1Source,
};
use sofel_font::{Face, FaceData};
use sofel_geom::Fixed;

fn legacy(name: &str) -> PathBuf {
    paths::testdata().join("extra-fonts/fonts").join(name)
}

/// Writes `bytes` to a file of its own for `ft-dump`.
fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sofel-adr0193-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn ft_dump(args: &[&Path]) -> String {
    let output = Command::new(paths::ft_dump()).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_string();
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

// ------------------------------------------------------ BDF and PCF (I1, I2)

/// FreeType's `--bdf-props` lines, with errors reduced to `err`, and
/// sofel's lines for the same names.
fn bdf_props(path: &Path) -> (Vec<String>, Vec<String>) {
    let text = ft_dump(&[Path::new("--bdf-props"), path]);
    let bytes = std::fs::read(path).unwrap();
    let face = BitmapFormat::detect(&bytes)
        .unwrap()
        .open(&bytes, 0)
        .unwrap();
    let ours: Vec<String> = text
        .lines()
        .map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            match words[0] {
                "font_format" => format!("font_format {}", bitmap_format(&face)),
                "charset" => match face.bdf_charset_id() {
                    Some((encoding, registry)) => {
                        format!("charset ok {} {}", hex(encoding), hex(registry))
                    }
                    None => "charset err".to_string(),
                },
                "cmap" => String::new(),
                "prop" => prop_line(words[1], face.bdf_property(&unhex(words[1]))),
                _ => panic!("unexpected line {line}"),
            }
        })
        .filter(|line| !line.is_empty())
        .chain(
            face.ft_charmaps()
                .iter()
                .map(|c| format!("cmap {} {} {}", c.platform_id, c.encoding_id, c.format)),
        )
        .collect();
    let mut freetype: Vec<String> = text
        .lines()
        .filter(|line| !line.starts_with("cmap"))
        .map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            match (words[0], words.get(2).copied()) {
                // FreeType succeeds with two NULLs when a BDF face has no
                // pair; sofel gives `None` for both cases.
                ("charset", _) if words[1] != "0" || words[2] == "null" => {
                    "charset err".to_string()
                }
                ("charset", _) => format!("charset ok {} {}", words[2], words[3]),
                ("prop", Some(error)) if error != "0" => format!("prop {} err", words[1]),
                ("prop", _) => format!("prop {} {}", words[1], words[3..].join(" ")),
                _ => line.to_string(),
            }
        })
        .collect();
    freetype.extend(
        text.lines()
            .filter(|l| l.starts_with("cmap"))
            .map(String::from),
    );
    (freetype, ours)
}

fn bitmap_format(face: &BitmapFace) -> &'static str {
    Face::Bitmap(face).font_format()
}

fn prop_line(name: &str, property: Option<BdfProperty<'_>>) -> String {
    match property {
        None => format!("prop {name} err"),
        Some(BdfProperty::Atom(None)) => format!("prop {name} atom null"),
        Some(BdfProperty::Atom(Some(value))) => format!("prop {name} atom {}", hex(value)),
        Some(BdfProperty::Integer(value)) => format!("prop {name} integer {value}"),
        Some(BdfProperty::Cardinal(value)) => format!("prop {name} cardinal {value}"),
    }
}

fn assert_bdf_props(path: &Path) {
    let (freetype, ours) = bdf_props(path);
    assert_eq!(freetype, ours, "{}", path.display());
}

#[test]
fn adr0193_i1_legacy_bdf_and_pcf_properties_match_freetype() {
    for name in ["spleen-8x16.bdf", "spleen-8x16.pcf"] {
        assert_bdf_props(&legacy(name));
    }
}

#[test]
fn adr0193_i1_built_bdf_properties_match_freetype() {
    let faces: [&[&str]; 6] = [
        &[
            "FONT_ASCENT 7",
            "RESOLUTION_X 75",
            "FOUNDRY \"sofel\"",
            "X_UNKNOWN   \"  spaced  \"  ",
            "WEIGHT_NAME",
            "COPYRIGHT \"\"",
        ],
        &[
            "FONT_ASCENT 1",
            "FONT_ASCENT 2",
            "FAMILY_NAME a",
            "FAMILY_NAME b",
        ],
        &[
            "FONT_DESCENT 4294967297",
            "CAP_HEIGHT -2147483649",
            "RELATIVE_WEIGHT 4294967298",
            "X_HEIGHT 99999999999999999999999",
            "WEIGHT -3",
            "QUAD_WIDTH 12abc",
        ],
        &[
            "COMMENT not a property",
            "_XFREE86_GLYPH_RANGES 0-127",
            "CHARSET_REGISTRY \"ISO10646\"",
            "CHARSET_ENCODING \"1\"",
        ],
        &["CHARSET_REGISTRY \"ISO8859\"", "CHARSET_ENCODING \"2\""],
        &["CHARSET_REGISTRY \"iso8859\"", "CHARSET_ENCODING"],
    ];
    for (i, lines) in faces.iter().enumerate() {
        assert_bdf_props(&scratch(&format!("built{i}.bdf"), &bdf(lines)));
    }
    // No pair: Adobe Standard for BDF.
    let bytes = bdf(&["FONT_ASCENT 7"]);
    let face = BitmapFormat::Bdf.open(&bytes, 0).unwrap();
    assert_eq!(face.bdf_charset_id(), None);
    assert_eq!(
        face.ft_charmaps()
            .iter()
            .map(|c| (c.platform_id, c.encoding_id, c.format))
            .collect::<Vec<_>>(),
        [(7, 0, -1)]
    );
    assert_bdf_props(&scratch("nopair.bdf", &bytes));
}

#[test]
fn adr0193_i2_built_pcf_charsets_and_charmaps_match_freetype() {
    let faces: [&[(&[u8], PcfValue<'_>)]; 5] = [
        &[
            (b"CHARSET_REGISTRY", PcfValue::Atom(b"ISO10646")),
            (b"CHARSET_ENCODING", PcfValue::Atom(b"1")),
            (b"RESOLUTION_X", PcfValue::Integer(75)),
        ],
        &[
            (b"CHARSET_REGISTRY", PcfValue::Atom(b"Iso8859")),
            (b"CHARSET_ENCODING", PcfValue::Atom(b"2")),
        ],
        &[
            (b"CHARSET_REGISTRY", PcfValue::Atom(b"")),
            (b"CHARSET_ENCODING", PcfValue::Atom(b"")),
            (b"FOUNDRY", PcfValue::Atom(b"a")),
            (b"FOUNDRY", PcfValue::Atom(b"b")),
        ],
        &[(b"CHARSET_REGISTRY", PcfValue::Atom(b"ISO646.1991"))],
        &[
            (b"CHARSET_REGISTRY", PcfValue::Atom(b"ISO646.1991")),
            (b"CHARSET_ENCODING", PcfValue::Atom(b"IRV")),
        ],
    ];
    for (i, props) in faces.iter().enumerate() {
        assert_bdf_props(&scratch(&format!("built{i}.pcf"), &pcf(props)));
    }
    let names: Vec<Vec<u8>> = (0..257).map(|i| format!("P{i}").into_bytes()).collect();
    let many: Vec<(&[u8], PcfValue<'_>)> = names
        .iter()
        .map(|n| (n.as_slice(), PcfValue::Integer(1)))
        .collect();
    assert_bdf_props(&scratch("many.pcf", &pcf(&many)));
}

// ------------------------------------------------------ track kerning (I3)

const TRACKS: &str = "StartFontMetrics 4.1
FontName CMR10
StartKernData
StartTrackKern 5
TrackKern -1 6 0.5 72 -2.25
TrackKern 0 10 -1 10 3
TrackKern 2 20 1 20 3
TrackKern 1 5 -0.1 50 -4.0
TrackKern 1 8 -1 40 -3 ; extra
EndTrackKern
StartKernPairs 1
KPX A V -80
EndKernPairs
EndKernData
EndFontMetrics
";

/// FreeType's `--track-kerning` lines and sofel's for `afm` on cmr10.
fn track_lines(afm: &[u8], name: &str) -> (String, String) {
    let font = legacy("cmr10.pfb");
    let path = scratch(name, afm);
    let freetype = ft_dump(&[Path::new("--track-kerning"), &font, &path]);
    let bytes = std::fs::read(&font).unwrap();
    let source = Type1Source::parse_pfb(&bytes, bytes.len() * 8).unwrap();
    let mut face = Type1Face::new(&source).unwrap();
    let mut ours = String::new();
    if face.attach_afm(afm).is_err() {
        // FreeType's error is not compared, only that there is one.
        let error = freetype.lines().next().unwrap_or_default();
        assert_ne!(error, "attach 0", "sofel failed to attach {name}");
        return (error.to_string(), error.to_string());
    }
    ours.push_str("attach 0\n");
    for degree in -3..=3 {
        for points in 1..=100 {
            let value = face.track_kerning(Fixed(points << 16), degree);
            match value {
                Some(v) => writeln!(ours, "track {degree} {points} 0 {}", v.0).unwrap(),
                None => writeln!(ours, "track {degree} {points} 0 none").unwrap(),
            }
        }
    }
    // FreeType keeps the result in a 64-bit `long`; sofel's 16.16 `Fixed`
    // saturates a result outside 32 bits.
    let freetype = freetype
        .lines()
        .map(|line| match line.rsplit_once(' ') {
            Some((head, value)) if line.starts_with("track ") && value != "none" => {
                let value = value.parse::<i64>().unwrap();
                format!("{head} {}\n", value.clamp(i32::MIN.into(), i32::MAX.into()))
            }
            _ => format!("{line}\n"),
        })
        .collect();
    (freetype, ours)
}

#[test]
fn adr0193_i3_track_kerning_matches_freetype() {
    let afms: [(&str, String); 6] = [
        ("tracks.afm", TRACKS.to_string()),
        (
            "exponent.afm",
            TRACKS.replace("0.5 72 -2.25", "5e-1 72.0 -225E-2"),
        ),
        (
            "fewer.afm",
            TRACKS.replace("StartTrackKern 5", "StartTrackKern 6"),
        ),
        (
            "negative.afm",
            TRACKS.replace("StartTrackKern 5", "StartTrackKern -1"),
        ),
        (
            "more.afm",
            TRACKS.replace("StartTrackKern 5", "StartTrackKern 3"),
        ),
        (
            "short.afm",
            TRACKS.replace("TrackKern 0 10 -1 10 3", "TrackKern 0 10 -1 10"),
        ),
    ];
    for (name, afm) in &afms {
        let (freetype, ours) = track_lines(afm.as_bytes(), name);
        same_lines(&freetype, &ours, name);
    }
    let real = std::fs::read(legacy("cmr10.afm")).unwrap();
    let (freetype, ours) = track_lines(&real, "cmr10.afm");
    same_lines(&freetype, &ours, "cmr10.afm");
}

/// Fails with the first lines that differ.
fn same_lines(freetype: &str, ours: &str, name: &str) {
    let diff: Vec<String> = freetype
        .lines()
        .zip(ours.lines())
        .filter(|(a, b)| a != b)
        .take(8)
        .map(|(a, b)| format!("FreeType {a} | sofel {b}"))
        .collect();
    assert!(diff.is_empty(), "{name}:\n{}", diff.join("\n"));
    assert_eq!(freetype.lines().count(), ours.lines().count(), "{name}");
}

#[test]
fn adr0193_i3_track_kerning_boundaries() {
    let bytes = std::fs::read(legacy("cmr10.pfb")).unwrap();
    let source = Type1Source::parse_pfb(&bytes, bytes.len() * 8).unwrap();
    let mut face = Type1Face::new(&source).unwrap();
    let at = |points: i32| Fixed(points << 16);
    assert_eq!(face.track_kerning(at(12), -1), None, "no AFM");
    face.attach_afm(TRACKS.as_bytes()).unwrap();
    // Degree -1: 6 points 0.5, 72 points -2.25.
    assert_eq!(face.track_kerning(at(1), -1), Some(Fixed(0x8000)));
    assert_eq!(face.track_kerning(at(6), -1), Some(Fixed(0x8000)));
    assert_eq!(face.track_kerning(at(72), -1), Some(Fixed(-0x2_4000)));
    assert_eq!(face.track_kerning(at(100), -1), Some(Fixed(-0x2_4000)));
    // 39 points: 0.5 + 33 * -2.75 / 66 = -0.875.
    assert_eq!(face.track_kerning(at(39), -1), Some(Fixed(-0xE000)));
    // Degrees 0 and 2 have equal sizes: at that size FreeType's
    // `FT_MulDiv` divides by 0 and gives 0x7FFFFFFF, to which it adds the
    // smallest size's amount in a 64-bit `long`.
    assert_eq!(face.track_kerning(at(10), 0), Some(Fixed(0x7FFE_FFFF)));
    assert_eq!(face.track_kerning(at(20), 2), Some(Fixed(i32::MAX)));
    // Degree 1 twice: the later line counts.
    assert_eq!(face.track_kerning(at(1), 1), Some(Fixed(-0x1_0000)));
    assert_eq!(face.track_kerning(at(12), 3), None);
    let negative = TRACKS.replace("StartTrackKern 5", "StartTrackKern -1");
    assert!(face.attach_afm(negative.as_bytes()).is_err());
}

// ------------------------------------------------------ format names (I4)

#[test]
fn adr0193_i4_font_format_matches_freetype() {
    let harfbuzz = paths::testdata().join("harfbuzz/test/api/fonts");
    let fonts = [
        legacy("spleen-8x16.bdf"),
        legacy("spleen-8x16.pcf"),
        legacy("spleen-8x16.fon"),
        legacy("cmr10.pfb"),
        harfbuzz.join("SourceSansPro-Regular.otf"),
        harfbuzz.join("Roboto-Regular.abc.ttf"),
    ];
    for path in &fonts {
        let text = ft_dump(&[Path::new("--bdf-props"), path]);
        let freetype = text
            .lines()
            .next()
            .unwrap()
            .strip_prefix("font_format ")
            .unwrap();
        let bytes = std::fs::read(path).unwrap();
        let data = FaceData::new(&bytes).unwrap();
        let face = data.open(0).unwrap();
        assert_eq!(face.as_face().font_format(), freetype, "{}", path.display());
    }
}

// ------------------------------------------------------ language tags (I5)

/// A `name` table with no name records and the language tags
/// `(length, offset)`, whose storage holds `storage`.
fn name_format(format: u16, tags: &[(u16, u16)], storage: &[u8]) -> Vec<u8> {
    let records_end = 6 + if format == 1 { 2 + 4 * tags.len() } else { 0 };
    let mut table = Vec::new();
    for v in [format, 0, records_end as u16] {
        table.extend_from_slice(&v.to_be_bytes());
    }
    if format == 1 {
        table.extend_from_slice(&(tags.len() as u16).to_be_bytes());
        for (length, offset) in tags {
            table.extend_from_slice(&length.to_be_bytes());
            table.extend_from_slice(&offset.to_be_bytes());
        }
    }
    table.extend_from_slice(storage);
    table
}

fn lang_tags(name: Vec<u8>, file: &str) {
    let mut tables = build::sample_tables_with_glyf();
    tables.push((b"name", name));
    tables.sort_by_key(|(t, _)| **t);
    let bytes = build::sfnt(&tables);
    let text = ft_dump(&[&scratch(file, &bytes)]);
    let freetype: Vec<String> = text
        .lines()
        .filter(|l| l.starts_with("sfnt_langtag "))
        .map(|l| {
            let w: Vec<&str> = l.split(' ').collect();
            let ok = if w[2] == "0" { "ok" } else { "err" };
            format!("{} {ok} {}", w[1], w[3])
        })
        .collect();
    assert!(!freetype.is_empty(), "{text}");
    let font = Font::new(&bytes, 0).unwrap();
    let ours: Vec<String> = text
        .lines()
        .filter(|l| l.starts_with("sfnt_langtag "))
        .map(|l| {
            let id: u16 = l.split(' ').nth(1).unwrap().parse().unwrap();
            match font.sfnt_lang_tag(id) {
                Ok(bytes) => format!("{id} ok {}", hex(bytes)),
                Err(_) => format!("{id} err -"),
            }
        })
        .collect();
    assert_eq!(freetype, ours, "{file}");
}

#[test]
fn adr0193_i5_sfnt_lang_tags_match_freetype() {
    let storage = build::utf16be("en-USja");
    // Tags: none past 0x8000 for index 0; "ja"; past the table; in the
    // records; "en-US"; empty.
    let tags = [(10, 0), (4, 10), (40, 0), (4, 0xFFF0), (10, 0), (0, 2)];
    lang_tags(name_format(1, &tags, &storage), "format1.ttf");
    lang_tags(name_format(0, &[], &storage), "format0.ttf");
    // A tag that starts in the records: storage offset 0 is the table.
    let mut records = name_format(1, &[(4, 0), (4, 0)], &storage);
    records[4..6].copy_from_slice(&0u16.to_be_bytes());
    lang_tags(records, "records.ttf");
}

#[test]
fn adr0193_i5_sfnt_lang_tag_errors() {
    let storage = build::utf16be("en-USja");
    let tags = [(10, 0), (4, 10)];
    let mut tables = build::sample_tables_with_glyf();
    tables.push((b"name", name_format(1, &tags, &storage)));
    tables.sort_by_key(|(t, _)| **t);
    let bytes = build::sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.sfnt_lang_tag(0x8000), Err(LangTagError::OutOfRange));
    assert_eq!(font.sfnt_lang_tag(0x8001), Ok(&b"\0j\0a"[..]));
    assert_eq!(font.sfnt_lang_tag(0x8002), Err(LangTagError::OutOfRange));
    assert_eq!(font.sfnt_lang_tag(0x7FFF), Err(LangTagError::OutOfRange));
    let mut tables = build::sample_tables_with_glyf();
    tables.push((b"name", name_format(0, &[], &storage)));
    tables.sort_by_key(|(t, _)| **t);
    let bytes = build::sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.sfnt_lang_tag(0x8001), Err(LangTagError::NotFormat1));
}
