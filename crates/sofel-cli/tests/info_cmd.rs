#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::inspect::{
    Admission, FaceError, FaceInfo, Feature, FontInspection, FsType, Language, LayoutInfo,
    NameEntry, NameTable, NameText, TableStatus,
};
use sofel_font::read::{DetailValue, Diagnostic, Severity, Tag, layout::damage::DamageEvent};
use sofel_font::{Font, LayoutTable};
use std::collections::BTreeMap;
use std::process::{Command, Output};

type Tables = Vec<(&'static [u8; 4], Vec<u8>)>;

fn rich_tables(label: &str, flags: u16) -> Tables {
    let mut tables = sample_tables();
    tables.retain(|(tag, _)| !matches!(*tag, b"name" | b"OS/2"));
    let n = name(
        1,
        &[
            (0, 4, 0x8000, 0, &utf16be("Copyright 🦊")),
            (0, 4, 0x8002, 13, &utf16be("invalid language tag")),
            (0, 4, 0x8003, 13, &utf16be("missing language tag")),
            (1, 0, 0, 13, b"Caf\x8e"),
            (3, 1, 0x409, 4, &utf16be(label)),
            (3, 1, 0x409, 5, &utf16be("Version 1.2")),
            (3, 1, 0x409, 13, &utf16be("First \"license\"\n\u{1b}")),
            (3, 1, 0x409, 13, &utf16be("Second \\ license")),
            (3, 1, 0x409, 14, &utf16be("https://example.invalid/license")),
        ],
        &[&utf16be("en-US"), &utf16be("ja"), b"\xD8\0"],
    );
    tables.extend([
        (b"name", n),
        (
            b"OS/2",
            os2(Os2Spec {
                fs_type: flags,
                ..Default::default()
            }),
        ),
        (b"GSUB", substitution()),
        (b"GPOS", positioning(0xffff)),
    ]);
    tables
}

fn substitution() -> Vec<u8> {
    gsubgpos(
        0x10000,
        script_list(vec![
            (b"kana", script(lang_sys(2, &[]), vec![])),
            (
                b"latn",
                script(
                    lang_sys(0xffff, &[0]),
                    vec![(b"TRK ", lang_sys(1, &[1, 0]))],
                ),
            ),
        ]),
        feature_list(&[
            (b"liga", &[0]),
            (b"liga", &[0]),
            (b"vert", &[0]),
            (b"xtra", &[]),
        ]),
        lookup_list(vec![lookup(1, 0, vec![], None)], false),
    )
}

fn positioning(invalid_feature: u16) -> Vec<u8> {
    let features: &[u16] = if invalid_feature == 0xffff {
        &[0]
    } else {
        &[0, invalid_feature]
    };
    gsubgpos(
        0x10000,
        script_list(vec![(b"latn", script(lang_sys(1, features), vec![]))]),
        feature_list(&[(b"kern", &[]), (b"palt", &[])]),
        lookup_list(vec![], false),
    )
}

fn replace(tables: &mut Tables, tag: &[u8; 4], bytes: Vec<u8>) {
    tables.iter_mut().find(|(t, _)| *t == tag).unwrap().1 = bytes;
}

fn broken_substitution() -> Vec<u8> {
    let mut data = substitution();
    let offset = usize::from(u16::from_be_bytes([data[8], data[9]]));
    data[offset + 2..offset + 4].copy_from_slice(&u16::MAX.to_be_bytes());
    data
}

fn assert_text(entry: &NameEntry, value: &str) {
    assert_eq!(entry.text, NameText::Decoded(value.into()));
}

#[test]
fn adr0134_i1_preserves_every_name_record() {
    let file = sfnt(&rich_tables("Family One", 0));
    let face = FontInspection::new(&file).unwrap().inspect_face(0).unwrap();
    assert_text(&face.full_name[0], "Family One");
    assert_text(&face.version[0], "Version 1.2");
    assert_text(&face.license.copyright[0], "Copyright 🦊");
    assert_eq!(
        face.license.copyright[0].language_tag,
        Some(NameText::Decoded("en-US".into()))
    );
    assert_text(&face.license.url[0], "https://example.invalid/license");
    let texts = &face.license.description;
    assert_eq!(
        texts.iter().map(|t| t.record_index).collect::<Vec<_>>(),
        [1, 2, 3, 6, 7]
    );
    assert_eq!(texts[0].language_tag, Some(NameText::InvalidString));
    assert_text(&texts[0], "invalid language tag");
    assert_eq!(texts[1].language_tag, Some(NameText::UnreadableString));
    assert_text(&texts[2], "Café");
    assert_eq!(texts[3].language_id, texts[4].language_id);
    assert_text(&texts[3], "First \"license\"\n\u{1b}");
    assert_text(&texts[4], "Second \\ license");
}

#[test]
fn adr0134_i2_name_failures_are_local_and_distinct() {
    let mut encoded = name(
        0,
        &[
            (0, 4, 0, 13, &[0, b'A', 0]),
            (0, 4, 0, 13, &[0xd8, 0]),
            (0, 4, 0, 13, &[0xdc, 0]),
            (2, 0, 0, 13, b"unsupported"),
            (3, 4, 0, 13, b"Big5"),
            (3, 10, 0, 13, &utf16be("🦊")),
            (3, 1, 0, 13, b""),
            (3, 1, 0, 13, b"\0 "),
            (3, 4, 0, 13, b"x"),
        ],
        &[],
    );
    let record = 6 + 12 * 8;
    encoded[record + 8..record + 10].copy_from_slice(&2u16.to_be_bytes());
    let data = sfnt(&[
        (b"name", encoded.clone()),
        (b"OS/2", os2(Os2Spec::default())),
    ]);
    let license = FontInspection::new(&data)
        .unwrap()
        .inspect_license(0)
        .unwrap();
    use NameText::*;
    assert_eq!(license.name_table, NameTable::Readable);
    assert_eq!(
        license
            .description
            .iter()
            .map(|t| t.text.clone())
            .collect::<Vec<_>>(),
        [
            InvalidString,
            InvalidString,
            InvalidString,
            UnsupportedEncoding,
            UnsupportedEncoding,
            Decoded("🦊".into()),
            Decoded(String::new()),
            Decoded(" ".into()),
            UnreadableString,
        ]
    );
    assert_eq!(license.fs_type, FsType::Value(8));

    encoded[4..6].copy_from_slice(&0u16.to_be_bytes());
    let data = sfnt(&[(b"name", encoded)]);
    let overlapped = FontInspection::new(&data)
        .unwrap()
        .inspect_license(0)
        .unwrap();
    assert!(
        overlapped
            .description
            .iter()
            .all(|r| r.text == UnreadableString)
    );

    for (tables, expected) in [
        (vec![], NameTable::Missing),
        (
            vec![(b"name", name(0, &[(1, 0, 0, 0, b"copyright only")], &[]))],
            NameTable::Readable,
        ),
        (
            vec![(b"name", vec![0, 0, 0, 1, 0, 6])],
            NameTable::Unreadable,
        ),
    ] {
        let data = sfnt(&tables);
        let info = FontInspection::new(&data)
            .unwrap()
            .inspect_license(0)
            .unwrap();
        assert_eq!(info.name_table, expected);
        assert!(info.description.is_empty() && info.url.is_empty());
    }
}

#[test]
fn adr0134_i3_a1_fs_type_and_license_only() {
    let mut short = os2(Os2Spec {
        version: 5,
        ..Default::default()
    });
    short.pop();
    for (bytes, expected) in [
        (None, FsType::Missing),
        (Some(short), FsType::Unreadable),
        (
            Some(os2(Os2Spec {
                version: 0xffff,
                ..Default::default()
            })),
            FsType::Unreadable,
        ),
        (
            Some(os2(Os2Spec {
                fs_type: 0,
                ..Default::default()
            })),
            FsType::Value(0),
        ),
        (
            Some(os2(Os2Spec {
                fs_type: 0xa508,
                ..Default::default()
            })),
            FsType::Value(0xa508),
        ),
    ] {
        let mut tables = vec![(b"GSUB", broken_substitution())];
        tables.extend(bytes.map(|b| (b"OS/2", b)));
        let data = sfnt(&tables);
        let inspection = FontInspection::new(&data).unwrap();
        let license = inspection.inspect_license(0).unwrap();
        assert_eq!(license.fs_type, expected);
        assert_eq!(license, inspection.inspect_face(0).unwrap().license);
    }
}

#[test]
fn adr0134_i4_features_are_indexed_per_script_and_language() {
    let mut tables = rich_tables("Family One", 0);
    replace(&mut tables, b"GPOS", positioning(25));
    let bytes = sfnt(&tables);
    let face = FontInspection::new(&bytes)
        .unwrap()
        .inspect_face(0)
        .unwrap();
    assert_eq!(
        face.gsub.features,
        [b"liga", b"liga", b"vert", b"xtra"]
            .into_iter()
            .enumerate()
            .map(|(index, tag)| Feature {
                index,
                tag: Tag::new(tag)
            })
            .collect::<Vec<_>>()
    );
    let script = |tag| {
        face.gsub
            .scripts
            .iter()
            .find(|s| s.tag == Tag::new(tag))
            .unwrap()
    };
    let kana = &script(b"kana").languages[0];
    assert_eq!(kana.language, Language::Default);
    assert_eq!(kana.required.unwrap().tag, Some(Tag::new(b"vert")));
    assert!(kana.optional.is_empty());
    let latn = &script(b"latn").languages;
    assert_eq!(latn[0].required, None);
    assert_eq!(latn[0].optional[0].index, 0);
    assert_eq!(latn[1].language, Language::Tagged(Tag::new(b"TRK ")));
    assert_eq!(latn[1].required.unwrap(), latn[1].optional[0]);
    assert_eq!(
        latn[1].optional.iter().map(|r| r.index).collect::<Vec<_>>(),
        [1, 0]
    );
    let gpos = &face.gpos.scripts[0].languages[0];
    assert_eq!(gpos.required.unwrap().tag, Some(Tag::new(b"palt")));
    assert_eq!(gpos.optional[1].index, 25);
    assert_eq!(gpos.optional[1].tag, None);
    assert!(face.gpos.damage.iter().any(|d| matches!(d,
        DamageEvent::Diagnostic(d) if d.kind.id() == "feature_index_out_of_range")));
}

#[test]
fn adr0134_i5_discarded_missing_and_unreadable_are_distinct() {
    let mut tables = rich_tables("Family One", 0);
    let valid = sfnt(&tables);
    let api = FontInspection::new(&valid)
        .unwrap()
        .inspect_face(0)
        .unwrap();
    let font = Font::new(&valid, 0).unwrap();
    for (table, info) in [
        (LayoutTable::Gsub, &api.gsub),
        (LayoutTable::Gpos, &api.gpos),
    ] {
        let mut tags = [Tag::new(b"    "); 8];
        let (written, total) = font.feature_tags(table, 0, &mut tags);
        assert_eq!((written, total), (info.features.len(), info.features.len()));
        assert_eq!(info.admission, Some(Admission::Accepted));
        assert_eq!(
            info.accepted_features()
                .iter()
                .map(|f| f.tag)
                .collect::<Vec<_>>(),
            tags[..written]
        );
    }

    replace(&mut tables, b"GSUB", broken_substitution());
    let broken = sfnt(&tables);
    let face = FontInspection::new(&broken)
        .unwrap()
        .inspect_face(0)
        .unwrap();
    assert_eq!(face.gsub.admission, Some(Admission::Discarded));
    assert_eq!(face.gsub.features, api.gsub.features);
    assert!(face.gsub.accepted_features().is_empty() && !face.gsub.damage.is_empty());
    assert_eq!(face.gpos, api.gpos);

    // Unknown GPOS lookup format is ignored on load but still diagnosed.
    let lazy = gsubgpos(
        0x10000,
        vec![0, 0],
        feature_list(&[(b"kern", &[0])]),
        lookup_list(vec![lookup(1, 0, vec![vec![0, 99]], None)], false),
    );
    let lazy = sfnt(&[(b"GPOS", lazy)]);
    let lazy = FontInspection::new(&lazy).unwrap().inspect_face(0).unwrap();
    assert_eq!(lazy.gpos.admission, Some(Admission::Accepted));
    assert!(!lazy.gpos.damage.is_empty());
    assert_eq!(lazy.gpos.accepted_features(), lazy.gpos.features);

    let mut missing = sfnt(&[(b"GSUB", broken_substitution())]);
    let report = FontInspection::new(&missing)
        .unwrap()
        .inspect_face(0)
        .unwrap();
    assert_eq!(report.gpos.table_status, TableStatus::Missing);
    assert_eq!(report.gpos.admission, None);
    missing[20..24].copy_from_slice(&u32::MAX.to_be_bytes());
    let report = FontInspection::new(&missing)
        .unwrap()
        .inspect_face(0)
        .unwrap();
    assert_eq!(report.gsub.table_status, TableStatus::Unreadable);
    assert_eq!(report.gsub.admission, None);
}

fn invoke(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sofel"))
        .args(args)
        .output()
        .unwrap()
}

fn with_file(bytes: &[u8], extension: &str, label: &str, args: &[&str]) -> Output {
    let file = std::env::temp_dir().join(format!(
        "sofel-info-{}-{label}.{extension}",
        std::process::id()
    ));
    std::fs::write(&file, bytes).unwrap();
    let mut command = vec!["info"];
    command.extend_from_slice(args);
    command.push(file.to_str().unwrap());
    let result = invoke(&command);
    std::fs::remove_file(file).unwrap();
    result
}

fn collection(otc: bool, damage: bool) -> Vec<u8> {
    let first = rich_tables("Family One", 0);
    let mut second = rich_tables("Family Two", 0x108);
    replace(&mut second, b"GSUB", broken_substitution());
    let mut bytes = ttc(otc, &[first, second]);
    if otc {
        for field in [12, 16] {
            let offset = u32::from_be_bytes(bytes[field..field + 4].try_into().unwrap()) as usize;
            bytes[offset..offset + 4].copy_from_slice(b"OTTO");
        }
    }
    if damage {
        bytes[12..16].copy_from_slice(&u32::MAX.to_be_bytes());
    }
    bytes
}

#[test]
fn adr0134_i6_a2_adr0135_a1_json_matches_the_full_rust_result() {
    let zero = ttc(false, &[]);
    assert!(FontInspection::new(&zero).is_err());
    let malformed_names = name(0, &[(0, 4, 0, 13, b"\0"), (3, 4, 0x409, 14, b"Big5")], &[]);
    let partial = sfnt(&[(b"name", malformed_names), (b"OS/2", vec![0])]);
    let cases = [
        (sfnt(&[]), "ttf", "single"),
        (partial, "ttf", "malformed-names"),
        (collection(false, false), "ttc", "all"),
        (collection(true, false), "otc", "otto"),
        (collection(true, true), "otc", "damaged-face"),
    ];
    for (bytes, extension, label) in cases {
        let font = FontInspection::new(&bytes).unwrap();
        let expected: Vec<_> = (0..font.face_count())
            .map(|index| match font.inspect_face(index) {
                Ok(face) => face_value(face),
                Err(error @ FaceError::Unreadable(_)) => obj([
                    ("face_index", int(index)),
                    ("error", string("unreadable_face")),
                    ("message", string(&error.to_string())),
                ]),
                Err(e) => panic!("unexpected face error: {e:?}"),
            })
            .collect();
        let all = with_file(&bytes, extension, label, &["--json"]);
        assert!(all.status.success() && all.stderr.is_empty(), "{all:?}");
        assert_eq!(
            parse(&all.stdout),
            obj([("faces", Json::Array(expected.clone()))])
        );
        for index in [0, font.face_count() - 1] {
            let selected = with_file(
                &bytes,
                extension,
                label,
                &["--face-index", &index.to_string(), "--json"],
            );
            assert!(
                selected.status.success() && selected.stderr.is_empty(),
                "{selected:?}"
            );
            assert_eq!(
                parse(&selected.stdout),
                obj([("faces", Json::Array(vec![expected[index as usize].clone()]))])
            );
        }
        let index = font.face_count();
        assert_eq!(font.inspect_face(index), Err(FaceError::IndexOutOfRange));
        let invalid = with_file(
            &bytes,
            extension,
            label,
            &["--json", "--face-index", &index.to_string()],
        );
        assert!(
            !invalid.status.success() && invalid.stdout.is_empty() && !invalid.stderr.is_empty()
        );
    }
}

#[test]
fn adr0134_a3_text_identifies_features_and_diagnostics() {
    let data = collection(false, false);
    let report = with_file(&data, "ttc", "text", &[]);
    assert!(report.status.success() && report.stderr.is_empty());
    let text = String::from_utf8(report.stdout).unwrap();
    for expected in [
        "Face 0",
        "Family One",
        "Version 1.2",
        "Copyright 🦊",
        r#"First \"license\"\n\u{1b}"#,
        "Café",
        "https://example.invalid/license",
        "0x0000",
        "Face 1",
        "Family Two",
        "0x0108",
        "GSUB",
        "discarded",
        "GPOS",
        "accepted",
        "kana",
        "latn",
        "TRK ",
        "required",
        "optional",
        "liga",
        "vert",
        "kern",
        "palt",
        "offset_out_of_bounds",
    ] {
        assert!(text.contains(expected), "missing {expected:?} in {text}");
    }
    assert!(!text.contains('\u{1b}'));
}

#[test]
fn adr0135_i1_unified_help_discovers_info() {
    let top = invoke(&["help"]);
    assert!(top.status.success() && top.stderr.is_empty());
    assert!(
        String::from_utf8_lossy(&top.stdout)
            .lines()
            .any(|l| l.trim_start().starts_with("info "))
    );
    let detail = invoke(&["help", "info"]);
    assert!(detail.status.success() && detail.stderr.is_empty());
    assert_eq!(invoke(&["info", "-h"]), detail);
    assert_eq!(invoke(&["info", "--help"]), detail);
    let text = String::from_utf8(detail.stdout).unwrap();
    assert!(text.contains("usage: sofel info ") && text.contains("sofel info --json font.ttc"));
}

fn face_value(face: FaceInfo) -> Json {
    let names =
        |entries: Vec<NameEntry>| Json::Array(entries.into_iter().map(entry_value).collect());
    obj([
        ("face_index", int(face.face_index)),
        ("full_name", names(face.full_name)),
        ("version", names(face.version)),
        (
            "license",
            obj([
                (
                    "name_table",
                    string(match face.license.name_table {
                        NameTable::Readable => "readable",
                        NameTable::Missing => "missing",
                        NameTable::Unreadable => "unreadable",
                    }),
                ),
                ("copyright", names(face.license.copyright)),
                ("description", names(face.license.description)),
                ("url", names(face.license.url)),
                (
                    "fs_type",
                    match face.license.fs_type {
                        FsType::Value(n) => obj([("status", string("value")), ("value", int(n))]),
                        FsType::Missing => obj([("status", string("missing"))]),
                        FsType::Unreadable => obj([("status", string("unreadable"))]),
                    },
                ),
            ]),
        ),
        ("gsub", layout_value(face.gsub)),
        ("gpos", layout_value(face.gpos)),
    ])
}

fn entry_value(entry: NameEntry) -> Json {
    fn text(value: NameText) -> Json {
        match value {
            NameText::Decoded(value) => obj([
                ("status", string("decoded")),
                ("value", Json::String(value)),
            ]),
            NameText::InvalidString => obj([("status", string("invalid_string"))]),
            NameText::UnsupportedEncoding => obj([("status", string("unsupported_encoding"))]),
            NameText::UnreadableString => obj([("status", string("unreadable_string"))]),
        }
    }
    obj([
        ("record_index", int(entry.record_index as u64)),
        ("platform_id", int(entry.platform_id)),
        ("encoding_id", int(entry.encoding_id)),
        ("language_id", int(entry.language_id)),
        ("text", text(entry.text)),
        ("language_tag", entry.language_tag.map_or(Json::Null, text)),
    ])
}

fn layout_value(layout: LayoutInfo) -> Json {
    let feature_ref = |f: sofel_font::inspect::FeatureRef| {
        obj([
            ("index", int(f.index as u64)),
            ("tag", f.tag.map_or(Json::Null, tag_value)),
        ])
    };
    obj([
        (
            "table_status",
            string(match layout.table_status {
                TableStatus::Present => "present",
                TableStatus::Missing => "missing",
                TableStatus::Unreadable => "unreadable",
            }),
        ),
        (
            "admission",
            match layout.admission {
                Some(Admission::Accepted) => string("accepted"),
                Some(Admission::Discarded) => string("discarded"),
                None => Json::Null,
            },
        ),
        (
            "features",
            Json::Array(
                layout
                    .features
                    .into_iter()
                    .map(|f| obj([("index", int(f.index as u64)), ("tag", tag_value(f.tag))]))
                    .collect(),
            ),
        ),
        (
            "scripts",
            Json::Array(
                layout
                    .scripts
                    .into_iter()
                    .map(|s| {
                        obj([
                            ("tag", tag_value(s.tag)),
                            (
                                "languages",
                                Json::Array(
                                    s.languages
                                        .into_iter()
                                        .map(|l| {
                                            obj([
                                                (
                                                    "language",
                                                    match l.language {
                                                        Language::Default => Json::Null,
                                                        Language::Tagged(tag) => tag_value(tag),
                                                    },
                                                ),
                                                (
                                                    "required",
                                                    l.required.map_or(Json::Null, feature_ref),
                                                ),
                                                (
                                                    "optional",
                                                    Json::Array(
                                                        l.optional
                                                            .into_iter()
                                                            .map(feature_ref)
                                                            .collect(),
                                                    ),
                                                ),
                                            ])
                                        })
                                        .collect(),
                                ),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "damage",
            Json::Array(
                layout
                    .damage
                    .into_iter()
                    .map(|event| match event {
                        DamageEvent::Diagnostic(d) => diagnostic_value(d, "diagnostic"),
                        DamageEvent::Unchecked {
                            table,
                            source,
                            reason,
                        } => diagnostic_value(
                            Diagnostic {
                                table,
                                offset: source,
                                severity: reason.severity(),
                                kind: reason,
                            },
                            "unchecked",
                        ),
                        DamageEvent::WorkLimit { table } => {
                            obj([("type", string("work_limit")), ("table", tag_value(table))])
                        }
                    })
                    .collect(),
            ),
        ),
        (
            "enumeration_complete",
            Json::Bool(layout.enumeration_complete),
        ),
    ])
}

fn diagnostic_value(d: Diagnostic, ty: &str) -> Json {
    let mut details = BTreeMap::new();
    d.kind.details(&mut |k, v| {
        details.insert(
            k.to_string(),
            match v {
                DetailValue::Uint(n) => int(n),
                DetailValue::Int(n) => int(n),
                DetailValue::Tag(t) => tag_value(t),
            },
        );
    });
    obj([
        ("type", string(ty)),
        ("table", tag_value(d.table)),
        ("offset", int(d.offset)),
        (
            "severity",
            string(match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            }),
        ),
        ("kind", string(d.kind.id())),
        ("message", Json::String(d.kind.to_string())),
        ("details", Json::Object(details)),
    ])
}

fn tag_value(t: Tag) -> Json {
    Json::String(t.0.into_iter().map(char::from).collect())
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Json {
    Null,
    Bool(bool),
    Int(i128),
    String(String),
    Object(BTreeMap<String, Json>),
    Array(Vec<Json>),
}

fn int(value: impl Into<i128>) -> Json {
    Json::Int(value.into())
}
fn string(value: &str) -> Json {
    Json::String(value.to_owned())
}
fn obj<const N: usize>(entries: [(&str, Json); N]) -> Json {
    Json::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect(),
    )
}

// Test-only reader for the JSON types emitted by info. Parse independently of
// the CLI writer, including its escaping, without adding a crate dependency.
fn parse(input: &[u8]) -> Json {
    let mut chars = std::str::from_utf8(input).unwrap().chars().peekable();
    let result = value(&mut chars);
    whitespace(&mut chars);
    assert_eq!(chars.next(), None);
    result
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn whitespace(chars: &mut Chars<'_>) {
    while chars
        .next_if(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
        .is_some()
    {}
}

fn list<T>(chars: &mut Chars<'_>, close: char, item: impl Fn(&mut Chars<'_>) -> T) -> Vec<T> {
    let mut items = Vec::new();
    whitespace(chars);
    if chars.next_if_eq(&close).is_some() {
        return items;
    }
    loop {
        items.push(item(chars));
        whitespace(chars);
        match chars.next() {
            Some(c) if c == close => return items,
            Some(',') => whitespace(chars),
            token => panic!("invalid JSON separator: {token:?}"),
        }
    }
}

fn literal(chars: &mut Chars<'_>, tail: &str) {
    for c in tail.chars() {
        assert_eq!(chars.next(), Some(c));
    }
}

fn value(chars: &mut Chars<'_>) -> Json {
    whitespace(chars);
    match chars.next().unwrap() {
        'n' => {
            literal(chars, "ull");
            Json::Null
        }
        't' => {
            literal(chars, "rue");
            Json::Bool(true)
        }
        'f' => {
            literal(chars, "alse");
            Json::Bool(false)
        }
        '"' => Json::String(read_string(chars)),
        '[' => Json::Array(list(chars, ']', value)),
        '{' => {
            let pairs = list(chars, '}', |chars| {
                assert_eq!(chars.next(), Some('"'));
                let key = read_string(chars);
                whitespace(chars);
                assert_eq!(chars.next(), Some(':'));
                (key, value(chars))
            });
            let count = pairs.len();
            let object: BTreeMap<_, _> = pairs.into_iter().collect();
            assert_eq!(object.len(), count, "duplicate key");
            Json::Object(object)
        }
        c @ ('-' | '0'..='9') => {
            let mut digits = String::from(c);
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                digits.push(d);
            }
            Json::Int(digits.parse().unwrap())
        }
        token => panic!("invalid JSON token: {token:?}"),
    }
}

fn read_string(chars: &mut Chars<'_>) -> String {
    let mut out = String::new();
    loop {
        out.push(match chars.next().unwrap() {
            '"' => return out,
            '\\' => match chars.next().unwrap() {
                c @ ('"' | '\\' | '/') => c,
                'b' => '\u{8}',
                'f' => '\u{c}',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'u' => {
                    let mut cp = 0;
                    for _ in 0..4 {
                        cp = cp * 16 + chars.next().unwrap().to_digit(16).unwrap();
                    }
                    if (0xd800..=0xdbff).contains(&cp) {
                        literal(chars, "\\u");
                        let mut complement = 0;
                        for _ in 0..4 {
                            complement =
                                complement * 16 + chars.next().unwrap().to_digit(16).unwrap();
                        }
                        assert!((0xdc00..=0xdfff).contains(&complement));
                        cp = 0x10000 + (cp - 0xd800) * 0x400 + complement - 0xdc00;
                    }
                    char::from_u32(cp).unwrap()
                }
                escape => panic!("invalid JSON escape: {escape:?}"),
            },
            c if c >= ' ' => c,
            c => panic!("unescaped control character: {c:?}"),
        });
    }
}

#[path = "../../sofel-type1/tests/support/type1_triangle.rs"]
mod triangle;

/// A dfont of three `sfnt` resources whose IDs are out of file order. The
/// HarfBuzz `DFONT.dfont` check lives in `sofel-conformance`
/// (`adr0194_post_type1.rs`), which runs with the fetched test data.
fn built_dfont() -> Vec<u8> {
    let mut second = rich_tables("Family Two", 0x108);
    replace(&mut second, b"GSUB", broken_substitution());
    dfont(&[(
        b"sfnt",
        vec![
            (130, sfnt(&second)),
            (128, sample_font()),
            (129, sfnt(&rich_tables("Family One", 0))),
        ],
    )])
}

#[test]
fn adr0194_i4_info_on_dfont_matches_each_standalone_sfnt() {
    let bytes = built_dfont();
    let sofel_font::read::sfnt::FontFile::Dfont(dfont) =
        sofel_font::read::sfnt::FontFile::new(&bytes).unwrap()
    else {
        panic!("not a dfont");
    };
    assert_eq!(dfont.num_fonts(), 3);
    let mut all_text = Vec::new();
    let mut all_json = Vec::new();
    for index in 0..dfont.num_fonts() {
        let body = dfont.font(index).unwrap().file();
        let label = format!("adr0194-i4-{index}");
        let face = index.to_string();
        let text = with_file(&bytes, "dfont", &label, &["--face-index", &face]);
        let alone = with_file(body, "ttf", &label, &[]);
        assert!(text.status.success() && text.stderr.is_empty(), "{text:?}");
        assert!(alone.status.success(), "{alone:?}");
        let alone_text = String::from_utf8(alone.stdout).unwrap();
        let expected = alone_text.replacen("Face 0\n", &format!("Face {index}\n"), 1);
        assert_eq!(String::from_utf8(text.stdout).unwrap(), expected);
        all_text.push(expected);

        let json = with_file(&bytes, "dfont", &label, &["--json", "--face-index", &face]);
        let alone_json = with_file(body, "ttf", &label, &["--json"]);
        assert!(json.status.success() && json.stderr.is_empty(), "{json:?}");
        let Json::Object(mut wrapper) = parse(&alone_json.stdout) else {
            panic!("not an object");
        };
        let Some(Json::Array(mut faces)) = wrapper.remove("faces") else {
            panic!("no faces");
        };
        let Json::Object(face_value) = &mut faces[0] else {
            panic!("face is not an object");
        };
        face_value.insert("face_index".to_owned(), int(index));
        assert_eq!(
            parse(&json.stdout),
            obj([("faces", Json::Array(faces.clone()))])
        );
        all_json.extend(faces);
    }
    let text = with_file(&bytes, "dfont", "adr0194-i4-all", &[]);
    assert!(text.status.success(), "{text:?}");
    assert_eq!(String::from_utf8(text.stdout).unwrap(), all_text.concat());
    let json = with_file(&bytes, "dfont", "adr0194-i4-all", &["--json"]);
    assert_eq!(parse(&json.stdout), obj([("faces", Json::Array(all_json))]));
}

#[test]
fn adr0194_i5_info_rejects_post_resource_forks() {
    let (_, pfb) = triangle::sample();
    let body = sample_font();
    let sfnt_resource = Buf::new().u32(body.len() as u32).bytes(&body).done();
    for (label, types) in [
        ("post", vec![(b"POST", pfb_to_post(&pfb, 64, 501))]),
        (
            "post-sfnt",
            vec![
                (b"sfnt", vec![(1, sfnt_resource.clone())]),
                (b"POST", pfb_to_post(&pfb, 64, 501)),
            ],
        ),
    ] {
        let file = dfont_raw(&types);
        assert_eq!(
            FontInspection::new(&file).map(|_| ()),
            Err(sofel_font::inspect::FileError::Unsupported)
        );
        let output = with_file(&file, "dfont", label, &[]);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains(&sofel_font::inspect::FileError::Unsupported.to_string()),
            "{stderr}"
        );
    }
}
