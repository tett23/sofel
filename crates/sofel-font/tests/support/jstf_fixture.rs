//! Synthetic JSTF tables and the fonts that hold them (ADR 0114), built
//! as ADR 0007 builds fixtures. No font of the test data has a JSTF
//! table, so the sofel-read and sofel-font tests, the comparisons with
//! `hb-dump --jstf` and `ft-dump --otvalid`, and the C ABI fixture share
//! these.
//!
//! [`font`] adds a GSUB of [`GSUB_LOOKUPS`] lookups and a GPOS of
//! [`GPOS_LOOKUPS`] lookups to `sample_tables_with_glyf` (28 glyphs), so
//! that the lookup indices of a JSTF table can be checked.

#![allow(
    dead_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]

use super::build::*;

/// The number of lookups of the GSUB of [`font`].
pub const GSUB_LOOKUPS: u16 = 4;
/// The number of lookups of the GPOS of [`font`].
pub const GPOS_LOOKUPS: u16 = 3;
/// The number of glyphs of [`font`].
pub const NUM_GLYPHS: u16 = 28;

/// A JstfModList (lookup indices).
pub fn mod_list(indices: &[u16]) -> Vec<u8> {
    indices
        .iter()
        .fold(Buf::new().u16(indices.len() as u16), |b, i| b.u16(*i))
        .done()
}

/// A GPOS SinglePos format 1 lookup that moves glyph 1 by `dx`.
pub fn single_pos(dx: i16) -> Vec<u8> {
    let subtable = Buf::new()
        .u16(1)
        .u16(8)
        .u16(0x0004)
        .i16(dx)
        .bytes(&coverage1(&[1]))
        .done();
    lookup(1, 0, vec![subtable], None)
}

/// A GSUB SingleSubst format 1 lookup that adds `delta` to glyph 1.
pub fn single_subst(delta: i16) -> Vec<u8> {
    let subtable = Buf::new()
        .u16(1)
        .u16(6)
        .i16(delta)
        .bytes(&coverage1(&[1]))
        .done();
    lookup(1, 0, vec![subtable], None)
}

/// A JstfMax of `n` GPOS lookups.
pub fn jstf_max(n: usize) -> Vec<u8> {
    let head = zeros(Buf::new().u16(n as u16), 2 * n).done();
    let kids = (0..n)
        .map(|i| (2 + 2 * i, 2, single_pos(i as i16 + 1)))
        .collect();
    link(head, kids)
}

/// The lists of one side (shrinkage or extension) of a JstfPriority:
/// enable GSUB, disable GSUB, enable GPOS and disable GPOS (`None` for a
/// null offset), and the number of JstfMax lookups (`None` for none).
#[derive(Clone, Copy, Default)]
pub struct Side<'a> {
    pub lists: [Option<&'a [u16]>; 4],
    pub max: Option<usize>,
}

/// A JstfPriority of the shrinkage and the extension sides.
pub fn priority(shrinkage: Side<'_>, extension: Side<'_>) -> Vec<u8> {
    let head = zeros(Buf::new(), 20).done();
    let mut kids = Vec::new();
    for (side, base) in [(shrinkage, 0usize), (extension, 10)] {
        for (i, list) in side.lists.iter().enumerate() {
            kids.push((base + 2 * i, 2, list.map(mod_list).unwrap_or_default()));
        }
        kids.push((base + 8, 2, side.max.map(jstf_max).unwrap_or_default()));
    }
    link(head, kids)
}

/// A JstfLangSys of `priorities`.
pub fn lang_sys(priorities: Vec<Vec<u8>>) -> Vec<u8> {
    let n = priorities.len();
    let head = zeros(Buf::new().u16(n as u16), 2 * n).done();
    let kids = priorities
        .into_iter()
        .enumerate()
        .map(|(i, p)| (2 + 2 * i, 2, p))
        .collect();
    link(head, kids)
}

/// A JstfScript: the extender glyphs (`None` for a null offset), the
/// default JstfLangSys (empty for none) and the tagged ones.
pub fn script(
    extender: Option<&[u16]>,
    default: Vec<u8>,
    languages: Vec<(&[u8; 4], Vec<u8>)>,
) -> Vec<u8> {
    let n = languages.len();
    let mut b = Buf::new().u16(0).u16(0).u16(n as u16);
    for (t, _) in &languages {
        b = b.tag(t).u16(0);
    }
    let extender = extender.map(mod_list).unwrap_or_default();
    let mut kids = vec![(0, 2, extender), (2, 2, default)];
    kids.extend(
        languages
            .into_iter()
            .enumerate()
            .map(|(i, (_, l))| (6 + 6 * i + 4, 2, l)),
    );
    link(b.done(), kids)
}

/// A JSTF table of `version` with `scripts` in the given order.
pub fn jstf(version: u32, scripts: Vec<(&[u8; 4], Vec<u8>)>) -> Vec<u8> {
    let n = scripts.len();
    let mut b = Buf::new().u32(version).u16(n as u16);
    for (t, _) in &scripts {
        b = b.tag(t).u16(0);
    }
    let kids = scripts
        .into_iter()
        .enumerate()
        .map(|(i, (_, s))| (6 + 6 * i + 4, 2, s))
        .collect();
    link(b.done(), kids)
}

/// One side of a priority with every list.
fn full<'a>(lists: [&'a [u16]; 4], max: usize) -> Side<'a> {
    Side {
        lists: lists.map(Some),
        max: Some(max),
    }
}

/// Version 1.0 with the scripts `arab` (extender glyphs 5, 7 and 9, a
/// default JstfLangSys of three priorities, `ARA ` of one and `URD ` of
/// two) and `latn` (no extender glyphs, no default, `DEU ` of one and
/// `ENG ` of three), with null, empty and filled lists and JstfMax
/// tables of zero to two lookups.
///
/// FreeType's otvalid rejects it although it is valid: after a
/// JstfPriority with a JstfMax, it validates the next JstfPriority of
/// the JstfLangSys, and the next JstfLangSys of the script, as JstfMax
/// lookups. [`minimal_with`] avoids that.
pub fn sample() -> Vec<u8> {
    let p = |a: Side<'_>, b: Side<'_>| priority(a, b);
    let arab_default = lang_sys(vec![
        p(full([&[0, 1], &[2], &[0], &[1, 2]], 1), Side::default()),
        p(
            Side {
                lists: [None, Some(&[]), Some(&[2]), None],
                max: None,
            },
            full([&[3], &[], &[], &[0]], 2),
        ),
        p(
            Side::default(),
            Side {
                lists: [Some(&[1, 3]), None, None, Some(&[2, 1])],
                max: Some(0),
            },
        ),
    ]);
    let arab_ara = lang_sys(vec![p(full([&[3], &[], &[1], &[]], 0), Side::default())]);
    let arab_urd = lang_sys(vec![
        p(Side::default(), Side::default()),
        p(
            full([&[2, 0], &[3], &[], &[2]], 1),
            full([&[], &[1], &[0, 2], &[]], 0),
        ),
    ]);
    let latn_deu = lang_sys(vec![p(
        Side {
            lists: [Some(&[0]), None, None, None],
            max: None,
        },
        Side::default(),
    )]);
    let latn_eng = lang_sys(vec![
        p(
            full([&[1], &[0], &[2], &[1]], 2),
            full([&[3], &[2], &[1], &[0]], 1),
        ),
        p(Side::default(), full([&[], &[], &[], &[]], 0)),
        p(
            Side {
                lists: [None, None, None, Some(&[0, 1, 2])],
                max: Some(1),
            },
            Side::default(),
        ),
    ]);
    jstf(
        VERSION_1_0,
        vec![
            (
                b"arab",
                script(
                    Some(&[5, 7, 9]),
                    arab_default,
                    vec![(b"ARA ", arab_ara), (b"URD ", arab_urd)],
                ),
            ),
            (
                b"latn",
                script(
                    None,
                    Vec::new(),
                    vec![(b"DEU ", latn_deu), (b"ENG ", latn_eng)],
                ),
            ),
        ],
    )
}

/// Version 1.0.
pub const VERSION_1_0: u32 = 0x0001_0000;

/// A table of `version` that FreeType's otvalid accepts when it is
/// valid: `arab` with the extender glyphs `extender`, a default
/// JstfLangSys whose one priority has a JstfMax of one lookup, and `ARA `
/// with one priority that enables the GPOS lookup `gpos_index`; `latn`
/// with `DEU ` of one priority. Only the last JstfLangSys validated has
/// a JstfMax, and the GPOS index is checked although an ExtenderGlyph
/// table precedes it (FreeType then checks GSUB indices against the glyph
/// count).
pub fn minimal_with(version: u32, gpos_index: u16, extender: &[u16]) -> Vec<u8> {
    let arab_default = lang_sys(vec![priority(
        full([&[0, 1], &[2], &[0], &[1, 2]], 1),
        Side::default(),
    )]);
    let arab_ara = lang_sys(vec![priority(
        Side {
            lists: [Some(&[3]), None, Some(&[gpos_index]), None],
            max: None,
        },
        Side {
            lists: [None, Some(&[]), None, Some(&[0])],
            max: None,
        },
    )]);
    let latn_deu = lang_sys(vec![priority(
        Side::default(),
        Side {
            lists: [Some(&[2]), None, None, None],
            max: None,
        },
    )]);
    jstf(
        version,
        vec![
            (
                b"arab",
                script(Some(extender), arab_default, vec![(b"ARA ", arab_ara)]),
            ),
            (b"latn", script(None, Vec::new(), vec![(b"DEU ", latn_deu)])),
        ],
    )
}

/// [`minimal_with`] version 1.0, GPOS index 2 and extender glyphs 5, 7
/// and 9.
pub fn minimal() -> Vec<u8> {
    minimal_with(VERSION_1_0, 2, &[5, 7, 9])
}

/// [`minimal`] with version 1.1, which sofel and FreeType do not read.
pub fn version_1_1() -> Vec<u8> {
    minimal_with(0x0001_0001, 2, &[5, 7, 9])
}

/// [`minimal`] with a GPOS lookup index equal to [`GPOS_LOOKUPS`].
pub fn lookup_out_of_range() -> Vec<u8> {
    minimal_with(VERSION_1_0, GPOS_LOOKUPS, &[5, 7, 9])
}

/// [`minimal`] with the extender glyph [`NUM_GLYPHS`].
pub fn extender_out_of_range() -> Vec<u8> {
    minimal_with(VERSION_1_0, 2, &[5, 7, NUM_GLYPHS])
}

/// [`minimal`] with the offset of the `latn` JstfScript past the table.
pub fn script_out_of_bounds() -> Vec<u8> {
    let mut t = minimal();
    t[16..18].copy_from_slice(&0xFFF0u16.to_be_bytes());
    t
}

/// A GSUB or GPOS with a DFLT script, no features and `lookups`.
fn layout(lookups: Vec<Vec<u8>>) -> Vec<u8> {
    gsubgpos(
        0x0001_0000,
        script_list(vec![(b"DFLT", script_table())]),
        feature_list(&[]),
        lookup_list(lookups, false),
    )
}

fn script_table() -> Vec<u8> {
    super::build::script(super::build::lang_sys(0xFFFF, &[]), vec![])
}

/// `sample_tables_with_glyf`, a GSUB of [`GSUB_LOOKUPS`] lookups, a GPOS
/// of [`GPOS_LOOKUPS`] lookups and `jstf` as JSTF (none for `None`).
pub fn font(jstf: Option<Vec<u8>>) -> Vec<u8> {
    let mut tables = sample_tables_with_glyf();
    tables.push((
        b"GSUB",
        layout(
            (0..GSUB_LOOKUPS)
                .map(|i| single_subst(i as i16 + 1))
                .collect(),
        ),
    ));
    tables.push((
        b"GPOS",
        layout(
            (0..GPOS_LOOKUPS)
                .map(|i| single_pos(i as i16 + 1))
                .collect(),
        ),
    ));
    if let Some(jstf) = jstf {
        tables.push((b"JSTF", jstf));
    }
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

/// The fixtures by name, for the comparisons with the tools.
pub fn cases() -> Vec<(&'static str, Option<Vec<u8>>)> {
    vec![
        ("none", None),
        ("sample", Some(sample())),
        ("minimal", Some(minimal())),
        ("version-1.1", Some(version_1_1())),
        ("lookup-out-of-range", Some(lookup_out_of_range())),
        ("extender-out-of-range", Some(extender_out_of_range())),
        ("script-out-of-bounds", Some(script_out_of_bounds())),
    ]
}
