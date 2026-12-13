//! Shaping with a plan whose chained context rules were prepared (root
//! ADR 0127 and root ADR 0123) gives the output of the plan before
//! preparation: hand-built fonts here, and the real fonts of the
//! HarfBuzz comparison line by line.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

mod support;

use std::path::PathBuf;

use sofel_font::Font;
use sofel_font::var::{Location, Variation};
use sofel_shape::{
    BufferFlags, Direction, Feature, GlyphBuffer, ResolvedProperties, Scale, Script,
    SegmentProperties, ShapePlan, UnicodeBuffer, shape,
};
use support::{coverage, lang, layout, lookup, single_pos, single_subst};

fn u16be(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

/// A chained rule of 16-bit values: backtrack, the input after its first
/// value, lookahead and `(sequence index, lookup index)` records.
fn rule(backtrack: &[u16], input: &[u16], lookahead: &[u16], records: &[(u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(backtrack.len() as u16));
    backtrack.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(input.len() as u16 + 1));
    input.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(lookahead.len() as u16));
    lookahead.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(records.len() as u16));
    for &(s, l) in records {
        b.extend(u16be(s));
        b.extend(u16be(l));
    }
    b
}

/// A rule set; `None` records are null offsets.
fn set(records: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 2 + 2 * records.len();
    let mut body = Vec::new();
    let mut b = Vec::new();
    b.extend(u16be(records.len() as u16));
    for r in records {
        match r {
            Some(bytes) => {
                b.extend(u16be((header + body.len()) as u16));
                body.extend_from_slice(bytes);
            }
            None => b.extend(u16be(0)),
        }
    }
    b.extend(body);
    b
}

/// Appends the tables after a header of `header` bytes and returns their
/// offsets (0 for `None`).
fn place(header: usize, body: &mut Vec<u8>, tables: &[Option<&[u8]>]) -> Vec<u16> {
    tables
        .iter()
        .map(|t| match t {
            Some(bytes) => {
                let at = header + body.len();
                body.extend_from_slice(bytes);
                at as u16
            }
            None => 0,
        })
        .collect()
}

/// ChainedSequenceContextFormat1.
fn chain_glyphs(glyphs: &[u16], sets: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 6 + 2 * sets.len();
    let cov = coverage(glyphs);
    let mut tables: Vec<Option<&[u8]>> = vec![Some(&cov)];
    tables.extend(sets.iter().map(|s| s.as_deref()));
    let mut body = Vec::new();
    let offsets = place(header, &mut body, &tables);
    let mut b = Vec::new();
    b.extend(u16be(1));
    b.extend(u16be(offsets[0]));
    b.extend(u16be(sets.len() as u16));
    offsets[1..].iter().for_each(|&o| b.extend(u16be(o)));
    b.extend(body);
    b
}

/// ClassDef format 2 from `(first, last, class)` ranges.
fn class_def(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(ranges.len() as u16));
    for &(first, last, class) in ranges {
        b.extend(u16be(first));
        b.extend(u16be(last));
        b.extend(u16be(class));
    }
    b
}

/// ChainedSequenceContextFormat2 with one ClassDef for backtrack, input
/// and lookahead.
fn chain_classes(glyphs: &[u16], classes: &[u8], sets: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 12 + 2 * sets.len();
    let cov = coverage(glyphs);
    let mut tables: Vec<Option<&[u8]>> = vec![Some(&cov), Some(classes)];
    tables.extend(sets.iter().map(|s| s.as_deref()));
    let mut body = Vec::new();
    let offsets = place(header, &mut body, &tables);
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(offsets[0]));
    for _ in 0..3 {
        b.extend(u16be(offsets[1]));
    }
    b.extend(u16be(sets.len() as u16));
    offsets[2..].iter().for_each(|&o| b.extend(u16be(o)));
    b.extend(body);
    b
}

fn r(
    backtrack: &[u16],
    input: &[u16],
    lookahead: &[u16],
    records: &[(u16, u16)],
) -> Option<Vec<u8>> {
    Some(rule(backtrack, input, lookahead, records))
}

// Glyphs 1 to 6 are 'a' to 'f'; 7 to 12 are what the lookups give.
const A: u16 = 1;
const B: u16 = 2;
const C: u16 = 3;
const D: u16 = 4;
const E: u16 = 5;
const F: u16 = 6;

/// The `GSUB` lookups. 0 and 1 are `calt`; 2 to 5 are single
/// substitutions; 6 is a chained context reached only by nesting; 7 is
/// the `calt` lookup of the FeatureVariations record. `variant` changes
/// one rule of the set of 'a' so that two faces differ in the same set.
fn gsub_lookups(variant: u16) -> Vec<support::LookupSpec> {
    // The set of 'a': six records with a null one; more than four, so
    // the first two glyphs pick the candidates.
    let set_a = set(&[
        r(&[], &[C], &[D + variant], &[(0, 2)]),
        r(&[], &[B], &[], &[(0, 2), (1, 3)]),
        r(&[], &[B], &[C], &[(0, 4)]),
        None,
        r(&[E], &[], &[], &[(0, 4)]),
        r(&[], &[], &[F], &[(0, 6)]),
        r(&[], &[], &[], &[(0, 3)]),
    ]);
    // The set of 'b': five records, four readable; one applies the
    // nested chained context.
    let set_b = set(&[
        r(&[], &[A], &[], &[(1, 2)]),
        None,
        r(&[], &[C], &[A], &[(0, 3), (1, 4)]),
        r(&[A], &[], &[], &[(0, 6)]),
        r(&[], &[D], &[], &[(0, 5)]),
    ]);
    // The set of 'c': four rules, the slow path.
    let set_c = set(&[
        r(&[], &[D], &[], &[(1, 5)]),
        r(&[], &[E], &[], &[(0, 4)]),
        r(&[A], &[], &[], &[(0, 4)]),
        r(&[], &[], &[], &[(0, 5)]),
    ]);
    let ctx0 = chain_glyphs(&[A, B, C], &[Some(set_a), Some(set_b), Some(set_c)]);
    // Classes: a, b are 1; c, d are 2; e, f are 3.
    let classes = class_def(&[(A, B, 1), (C, D, 2), (E, F, 3)]);
    let set_class2 = set(&[
        r(&[], &[2], &[], &[(0, 5)]),
        r(&[1], &[3], &[], &[(1, 4)]),
        r(&[], &[3], &[1], &[(0, 2)]),
        r(&[3], &[], &[], &[(0, 5)]),
        r(&[], &[], &[2], &[(0, 3)]),
        r(&[], &[], &[], &[(0, 4)]),
    ]);
    let set_class3 = set(&[r(&[], &[1], &[], &[(0, 3)]), None]);
    let ctx1 = chain_classes(
        &[C, D, E, F],
        &classes,
        &[None, None, Some(set_class2), Some(set_class3)],
    );
    let nested = chain_glyphs(
        &[A, B],
        &[
            Some(set(&[
                r(&[], &[], &[C], &[(0, 3)]),
                r(&[], &[], &[], &[(0, 5)]),
            ])),
            Some(set(&[r(&[], &[], &[], &[(0, 2)])])),
        ],
    );
    let varied = chain_glyphs(
        &[A, B],
        &[
            Some(set(&[
                r(&[], &[B], &[], &[(1, 5)]),
                r(&[], &[], &[], &[(0, 5)]),
            ])),
            None,
        ],
    );
    vec![
        lookup(6, 0, vec![ctx0]),
        lookup(6, 0, vec![ctx1]),
        lookup(1, 0, vec![single_subst(&[(A, 7), (B, 8), (D, 9)])]),
        lookup(
            1,
            0,
            vec![single_subst(&[(A, 9), (B, 10), (C, 11), (E, 12)])],
        ),
        lookup(1, 0, vec![single_subst(&[(A, 11), (C, 12), (F, 7)])]),
        lookup(1, 0, vec![single_subst(&[(B, 12), (D, 7), (E, 8)])]),
        lookup(6, 0, vec![nested]),
        lookup(6, 0, vec![varied]),
    ]
}

/// The `GPOS` table: `kern` is a chained context over 'a' and 'b' that
/// moves glyphs through a single positioning lookup.
fn gpos() -> Vec<u8> {
    let ctx = chain_glyphs(
        &[A, B, 7],
        &[
            Some(set(&[
                r(&[], &[B], &[], &[(1, 1)]),
                r(&[], &[C], &[], &[(0, 1)]),
                r(&[], &[], &[D], &[(0, 1)]),
                r(&[F], &[], &[], &[(0, 1)]),
                r(&[], &[], &[], &[(0, 1)]),
            ])),
            Some(set(&[r(&[], &[A], &[], &[(0, 1), (1, 1)])])),
            Some(set(&[r(&[], &[], &[], &[(0, 1)])])),
        ],
    );
    layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[
            lookup(8, 0, vec![ctx]),
            lookup(1, 0, vec![single_pos(&[A, B, C, 7, 8], 30, -20)]),
        ],
    )
}

fn gsub(variant: u16) -> Vec<u8> {
    layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"calt", vec![0, 1])],
        &gsub_lookups(variant),
    )
}

fn cmap() -> Vec<(u32, u16)> {
    (0..6)
        .map(|i| (u32::from(b'a') + i, i as u16 + 1))
        .collect()
}

fn make_font(tables: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    support::font(13, &cmap(), &[500, 510, 520, 530, 540, 550, 560], tables)
}

fn props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

/// Every string over `a`..`f` of up to four letters, and the empty one.
fn inputs() -> Vec<String> {
    let mut all = vec![String::new()];
    let mut last = vec![String::new()];
    for _ in 0..4 {
        last = last
            .iter()
            .flat_map(|s| (b'a'..=b'f').map(move |c| format!("{s}{}", c as char)))
            .collect();
        all.extend(last.iter().cloned());
    }
    all
}

fn shape_text(
    font: &Font<'_>,
    location: &Location,
    plan: &ShapePlan<'_>,
    text: &str,
) -> GlyphBuffer {
    let mut b = UnicodeBuffer::new();
    b.push_utf8(text.as_bytes(), 0, None);
    b.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    shape(font.instance(location), &Scale::unscaled(font), plan, b)
}

/// Shapes every input with the plan and its prepared copy and compares
/// glyphs, clusters, flags and positions; returns the outputs.
fn compare(font: &Font<'_>, location: &Location) -> Vec<Vec<(u32, u32)>> {
    let plan = ShapePlan::new(font.instance(location), props(), &[]);
    let prepared = plan.clone().with_prepared_chain_rules();
    let twice = prepared.clone().with_prepared_chain_rules();
    inputs()
        .iter()
        .map(|text| {
            let want = shape_text(font, location, &plan, text);
            for p in [&prepared, &twice] {
                let got = shape_text(font, location, p, text);
                assert_eq!(got.glyph_infos(), want.glyph_infos(), "{text:?}");
                assert_eq!(got.glyph_positions(), want.glyph_positions(), "{text:?}");
            }
            want.glyph_infos()
                .iter()
                .map(|i| (i.glyph, i.flags.0))
                .collect()
        })
        .collect()
}

#[test]
fn adr0127_i2_i3_a2_prepared_plans_shape_as_the_plan() {
    // No chained rules at all: no layout tables, and a `GSUB` of one
    // single substitution.
    for tables in [
        vec![],
        vec![(
            b"GSUB",
            layout(
                &[(b"DFLT", vec![lang(None, &[0])])],
                &[(b"calt", vec![0])],
                &[lookup(1, 0, vec![single_subst(&[(A, 7)])])],
            ),
        )],
    ] {
        let data = make_font(tables);
        let font = Font::new(&data, 0).unwrap();
        compare(&font, &Location::new(&font, None, &[]));
    }
    // Two faces whose set of 'a' differs in one rule.
    let faces: Vec<Vec<u8>> = (0..2)
        .map(|v| make_font(vec![(b"GSUB", gsub(v)), (b"GPOS", gpos())]))
        .collect();
    let outputs: Vec<_> = faces
        .iter()
        .map(|data| {
            let font = Font::new(data, 0).unwrap();
            compare(&font, &Location::new(&font, None, &[]))
        })
        .collect();
    let inputs = inputs();
    // The rules apply, and each face keeps its own.
    let changed = inputs
        .iter()
        .zip(&outputs[0])
        .filter(|(text, out)| {
            out.iter().map(|g| g.0).collect::<Vec<_>>()
                != text
                    .bytes()
                    .map(|c| u32::from(c - b'a') + 1)
                    .collect::<Vec<_>>()
        })
        .count();
    assert!(changed > inputs.len() / 2, "{changed}");
    assert_ne!(outputs[0], outputs[1]);
}

/// A `GSUB` 1.1 table whose FeatureVariations record replaces `calt`
/// with lookups 7 and 1 for `wght` in [0.5, 1].
fn varied_gsub() -> Vec<u8> {
    let mut gsub = gsub(0);
    let old_len = gsub.len();
    for at in [4usize, 6, 8] {
        let offset = u16::from_be_bytes([gsub[at], gsub[at + 1]]) + 4;
        gsub[at..at + 2].copy_from_slice(&offset.to_be_bytes());
    }
    gsub[0..4].copy_from_slice(&0x0001_0001u32.to_be_bytes());
    gsub.splice(10..10, (old_len as u32 + 4).to_be_bytes());
    gsub.extend_from_slice(&[
        0, 1, 0, 0, 0, 0, 0, 1, // FeatureVariations 1.0, one record
        0, 0, 0, 16, 0, 0, 0, 30, // condition set and substitution offsets
        0, 1, 0, 0, 0, 6, // one condition
        0, 1, 0, 0, 0x20, 0, 0x40, 0, // format 1, axis 0 in [0.5, 1]
        0, 1, 0, 0, 0, 1, // FeatureTableSubstitution 1.0, one record
        0, 0, 0, 0, 0, 12, // feature 0, alternate Feature table
        0, 0, 0, 2, 0, 7, 0, 1, // lookups 7 and 1
    ]);
    gsub
}

fn fvar() -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    fvar
}

#[test]
fn adr0127_i2_i3_feature_variations_keep_their_own_rules() {
    let data = make_font(vec![(b"GSUB", varied_gsub()), (b"fvar", fvar())]);
    let font = Font::new(&data, 0).unwrap();
    let at = |value: &str| Location::new(&font, None, &[Variation::parse(value).unwrap()]);
    let (light, heavy) = (at("wght=0"), at("wght=1"));
    let lookups = |location: &Location| {
        ShapePlan::new(font.instance(location), props(), &[])
            .stage_lookups(0)
            .concat()
            .iter()
            .map(|(i, _)| *i)
            .collect::<Vec<_>>()
    };
    assert_eq!(lookups(&light), [0, 1]);
    assert_eq!(lookups(&heavy), [1, 7]);
    assert_ne!(compare(&font, &light), compare(&font, &heavy));
}

/// The real fonts of the HarfBuzz comparison: every line shaped with a
/// prepared plan equals the line shaped with the plan, which
/// `harfbuzz_shape_dump.rs` compares with HarfBuzz. Skipped without the
/// test data, and in debug builds, unless `SOFEL_REQUIRE_TESTDATA` is
/// set; `SOFEL_TESTDATA` points to it (default: the repository's
/// `target/testdata`).
#[test]
fn adr0127_i2_i3_a2_real_fonts_shape_as_the_plan() {
    const PAIRS: &[(&str, &str, &[&str])] = &[
        (
            "perf/fonts/Gulzar-Regular.ttf",
            "perf/texts/fa-thelittleprince.txt",
            &["auto"],
        ),
        (
            "perf/fonts/NotoSansDuployan-Regular.otf",
            "perf/texts/duployan.txt",
            &["auto"],
        ),
        (
            "perf/fonts/Roboto-Regular.ttf",
            "perf/texts/en-thelittleprince.txt",
            &["auto"],
        ),
        (
            "test/subset/data/fonts/Mplus1p-Regular.ttf",
            "perf/texts/ja-runs.txt",
            &["ltr", "ttb"],
        ),
    ];
    let required = std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_some();
    if cfg!(debug_assertions) && !required {
        eprintln!("a debug build; skipped");
        return;
    }
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"))
        .join("harfbuzz");
    for &(font, text, dirs) in PAIRS {
        let (Ok(bytes), Ok(text)) = (
            std::fs::read(dir.join(font)),
            std::fs::read_to_string(dir.join(text)),
        ) else {
            assert!(!required, "{font}: missing");
            eprintln!("{font}: no test data; skipped");
            return;
        };
        let face = Font::new(&bytes, 0).unwrap();
        let instance = face.default_instance();
        let scale = Scale::unscaled(&face);
        let features: [Feature; 0] = [];
        for &d in dirs {
            let mut plans: Vec<(ShapePlan<'_>, ShapePlan<'_>)> = Vec::new();
            for line in text.lines() {
                let mut buffer = UnicodeBuffer::new();
                buffer.push_utf8(line.as_bytes(), 0, None);
                buffer.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
                let props = SegmentProperties {
                    direction: Direction::from_bytes(d.as_bytes()).filter(|_| d != "auto"),
                    ..SegmentProperties::default()
                }
                .guess(&buffer, None);
                let i = match plans.iter().position(|(p, _)| p.key().0 == props) {
                    Some(i) => i,
                    None => {
                        let plan = ShapePlan::new(instance, props, &features);
                        let prepared = plan.clone().with_prepared_chain_rules();
                        plans.push((plan, prepared));
                        plans.len() - 1
                    }
                };
                let (plan, prepared) = &plans[i];
                let want = shape(instance, &scale, plan, buffer.clone());
                let got = shape(instance, &scale, prepared, buffer);
                assert_eq!(got.glyph_infos(), want.glyph_infos(), "{font} {d} {line}");
                assert_eq!(
                    got.glyph_positions(),
                    want.glyph_positions(),
                    "{font} {d} {line}"
                );
            }
        }
    }
}
