//! Synthetic fonts for the table queries of ADR 0189 (`meta`, GPOS
//! `size`, GDEF classes and attachment points, `ssXX` and `cvXX`
//! FeatureParams, GSUB alternates, GPOS optical bounds and `feat`), built
//! as ADR 0007 builds fixtures. The sofel-font tests, the comparison with
//! `hb-dump --layout-queries` and the C ABI test share them.
//!
//! Every font is `sample_tables_with_glyf` (28 glyphs) and the tables of
//! its case.

#![allow(
    dead_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]

use super::build::*;

/// The number of glyphs of every font.
pub const NUM_GLYPHS: u16 = 28;

/// A font of the sample tables and `tables`.
pub fn font(tables: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    let mut all = sample_tables_with_glyf();
    all.extend(tables);
    all.sort_by_key(|(tag, _)| **tag);
    sfnt(&all)
}

/// A `meta` table of `(tag, data)` records, the data after the records.
pub fn meta(records: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut at = 16 + 12 * records.len();
    let mut b = Buf::new()
        .u32(1)
        .u32(0)
        .u32(at as u32)
        .u32(records.len() as u32);
    for (tag, data) in records {
        b = b.tag(tag).u32(at as u32).u32(data.len() as u32);
        at += data.len();
    }
    records.iter().fold(b, |b, (_, data)| b.bytes(data)).done()
}

/// A `meta` table whose one record's data runs one byte past the table.
pub fn meta_out_of_range() -> Vec<u8> {
    let mut table = meta(&[(b"dlng", b"Latn")]);
    let length = 16 + 8;
    table[length..length + 4].copy_from_slice(&5u32.to_be_bytes());
    table
}

/// A FeatureList of `(tag, FeatureParams (empty for none), lookups)`.
pub fn feature_list_with_params(features: &[(&[u8; 4], Vec<u8>, &[u16])]) -> Vec<u8> {
    let n = features.len();
    let head = features
        .iter()
        .fold(Buf::new().u16(n as u16), |b, (t, _, _)| b.tag(t).u16(0))
        .done();
    let kids = features
        .iter()
        .enumerate()
        .map(|(i, (_, params, lookups))| {
            let f = lookups
                .iter()
                .fold(Buf::new().u16(0).u16(lookups.len() as u16), |b, x| {
                    b.u16(*x)
                })
                .done();
            (2 + 6 * i + 4, 2, link(f, vec![(0, 2, params.clone())]))
        })
        .collect();
    link(head, kids)
}

/// A GSUB or GPOS 1.0 table with a `DFLT` script using every feature.
pub fn layout(features: &[(&[u8; 4], Vec<u8>, &[u16])], lookups: Vec<Vec<u8>>) -> Vec<u8> {
    let indices: Vec<u16> = (0..features.len() as u16).collect();
    gsubgpos(
        0x0001_0000,
        script_list(vec![(b"DFLT", script(lang_sys(0xFFFF, &indices), vec![]))]),
        feature_list_with_params(features),
        lookup_list(lookups, false),
    )
}

/// `size` FeatureParams.
pub fn size(design: u16, family: u16, name: u16, start: u16, end: u16) -> Vec<u8> {
    Buf::new()
        .u16(design)
        .u16(family)
        .u16(name)
        .u16(start)
        .u16(end)
        .done()
}

/// `ssXX` FeatureParams.
pub fn stylistic_set(ui_name: u16) -> Vec<u8> {
    Buf::new().u16(0).u16(ui_name).done()
}

/// `cvXX` FeatureParams.
pub fn character_variants(names: [u16; 3], params: u16, first: u16, chars: &[u32]) -> Vec<u8> {
    let b = Buf::new()
        .u16(0)
        .u16(names[0])
        .u16(names[1])
        .u16(names[2])
        .u16(params)
        .u16(first)
        .u16(chars.len() as u16);
    chars.iter().fold(b, |b, c| b.u24(*c)).done()
}

/// A GPOS SinglePos format 1 lookup moving glyph 1 by 10 units, which
/// shows whether HarfBuzz keeps the GPOS of a `size` case.
fn marker_lookup() -> Vec<u8> {
    let subtable = Buf::new()
        .u16(1)
        .u16(8)
        .u16(0x0001)
        .i16(10)
        .bytes(&coverage1(&[1]))
        .done();
    lookup(1, 0, vec![subtable], None)
}

/// A GPOS of `size` features and a SinglePos lookup.
pub fn size_gpos(params: Vec<Vec<u8>>) -> Vec<u8> {
    let features: Vec<(&[u8; 4], Vec<u8>, &[u16])> = params
        .into_iter()
        .map(|p| (b"size", p, &[][..]))
        .chain([(b"kern", Vec::new(), &[0u16][..])])
        .collect();
    layout(&features, vec![marker_lookup()])
}

/// A GDEF 1.0 table with a GlyphClassDef and an AttachList of
/// `(glyph, points)`, ascending.
pub fn gdef(class_def: Vec<u8>, attach: &[(u16, &[u16])]) -> Vec<u8> {
    let head = Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .done();
    let attach_list = if attach.is_empty() {
        Vec::new()
    } else {
        let glyphs: Vec<u16> = attach.iter().map(|(g, _)| *g).collect();
        let n = attach.len();
        let list = zeros(Buf::new().u16(0).u16(n as u16), 2 * n).done();
        let mut kids = vec![(0, 2, coverage1(&glyphs))];
        kids.extend(attach.iter().enumerate().map(|(i, (_, points))| {
            let p = points
                .iter()
                .fold(Buf::new().u16(points.len() as u16), |b, x| b.u16(*x))
                .done();
            (4 + 2 * i, 2, p)
        }));
        link(list, kids)
    };
    link(head, vec![(4, 2, class_def), (6, 2, attach_list)])
}

/// A GSUB SingleSubst format 1 subtable.
pub fn single1(glyphs: &[u16], delta: i16) -> Vec<u8> {
    link(
        Buf::new().u16(1).u16(0).i16(delta).done(),
        vec![(2, 2, coverage1(glyphs))],
    )
}

/// A GSUB SingleSubst format 2 subtable.
pub fn single2(glyphs: &[u16], substitutes: &[u16]) -> Vec<u8> {
    let head = substitutes
        .iter()
        .fold(
            Buf::new().u16(2).u16(0).u16(substitutes.len() as u16),
            |b, g| b.u16(*g),
        )
        .done();
    link(head, vec![(2, 2, coverage1(glyphs))])
}

/// A GSUB AlternateSubst format 1 subtable.
pub fn alternate(glyphs: &[u16], sets: &[&[u16]]) -> Vec<u8> {
    let n = sets.len();
    let head = zeros(Buf::new().u16(1).u16(0).u16(n as u16), 2 * n).done();
    let mut kids = vec![(2, 2, coverage1(glyphs))];
    kids.extend(sets.iter().enumerate().map(|(i, set)| {
        let s = set
            .iter()
            .fold(Buf::new().u16(set.len() as u16), |b, g| b.u16(*g))
            .done();
        (6 + 2 * i, 2, s)
    }));
    link(head, kids)
}

/// A GSUB LigatureSubst format 1 subtable: glyphs 1 and 2 to 20.
fn ligature() -> Vec<u8> {
    let lig = Buf::new().u16(20).u16(2).u16(2).done();
    let set = link(zeros(Buf::new().u16(1), 2).done(), vec![(2, 2, lig)]);
    link(
        zeros(Buf::new().u16(1).u16(0).u16(1), 2).done(),
        vec![(2, 2, coverage1(&[1])), (6, 2, set)],
    )
}

/// The GSUB of the FeatureParams and alternates cases: features `ss01`
/// (UI name 256), `cv01` (names 257 to 259, 2 parameters from 260, and
/// the characters A, 0x110000 and 0xFFFFFF), `liga` (no FeatureParams)
/// and `ss02` (no FeatureParams); with `truncated`, also `cv02`, whose
/// characters run past the table's end, for which HarfBuzz drops the
/// whole table. The lookups are
///
/// 0. Single format 1: glyphs 1 and 2 to 11 and 12,
/// 1. Single format 2: glyph 3 to 13, glyph 4 to 0 (past the array),
/// 2. Alternate: glyph 4 to 14, 15 and 16,
/// 3. a Single that covers glyph 20,
/// 4. an extension of an Alternate: glyph 6 to 19,
/// 5. a Ligature (no alternates).
pub fn features_gsub(truncated: bool) -> Vec<u8> {
    let truncated_cv = Buf::new()
        .u16(0)
        .u16(1)
        .u16(2)
        .u16(3)
        .u16(0)
        .u16(0)
        .u16(500)
        .done();
    let mut features: Vec<(&[u8; 4], Vec<u8>, &[u16])> = vec![
        (b"ss01", stylistic_set(256), &[0]),
        (
            b"cv01",
            character_variants([257, 258, 259], 2, 260, &[0x41, 0x11_0000, 0xFF_FFFF]),
            &[2],
        ),
        (b"liga", Vec::new(), &[5]),
        (b"ss02", Vec::new(), &[1]),
    ];
    if truncated {
        features.push((b"cv02", truncated_cv, &[3]));
    }
    layout(
        &features,
        vec![
            lookup(1, 0, vec![single1(&[1, 2], 10)], None),
            lookup(1, 0, vec![single2(&[3, 4], &[13])], None),
            lookup(3, 0, vec![alternate(&[4], &[&[14, 15, 16]])], None),
            lookup(1, 0, vec![single1(&[20], 1)], None),
            lookup(7, 0, vec![extension(3, alternate(&[6], &[&[19]]))], None),
            lookup(4, 0, vec![ligature()], None),
        ],
    )
}

/// A GSUB whose one lookup has a Single subtable covering glyph 20 and
/// a Single format 2 subtable covering glyph 5 (to 17): HarfBuzz writes
/// no alternate of glyph 5, only the total (ADR 0189 I9). The subtables
/// of a lookup share their type, so no Alternate can follow the Single.
pub fn mixed_gsub() -> Vec<u8> {
    layout(
        &[(b"salt", Vec::new(), &[0])],
        vec![lookup(
            1,
            0,
            vec![single1(&[20], 1), single2(&[5], &[17])],
            None,
        )],
    )
}

/// A Device table (format 1) of `delta` pixels at 12 ppem.
fn device12(delta: u16) -> Vec<u8> {
    Buf::new()
        .u16(12)
        .u16(12)
        .u16(1)
        .u16((delta & 3) << 14)
        .done()
}

/// The GPOS of the optical bound cases:
///
/// 0. SinglePos format 1 for glyphs 1 and 2: x placement 10, y placement
///    -20, x advance 30, y advance -40, and a Device of 1 pixel at 12
///    ppem on the x placement,
/// 1. SinglePos format 2 for glyphs 3 and 4: x placement and x advance
///    (-5, 7) and (6, -8),
/// 2. a PairPos (no bound),
/// 3. an extension of SinglePos format 1 for glyph 5: y placement 12
///    and y advance 24, with a Device of 1 pixel at 12 ppem on the y
///    advance.
pub fn bounds_gpos() -> Vec<u8> {
    let single1 = link(
        Buf::new()
            .u16(1)
            .u16(0)
            .u16(0x001F)
            .i16(10)
            .i16(-20)
            .i16(30)
            .i16(-40)
            .u16(0)
            .done(),
        vec![(2, 2, coverage1(&[1, 2])), (14, 2, device12(1))],
    );
    let single2 = link(
        Buf::new()
            .u16(2)
            .u16(0)
            .u16(0x0005)
            .u16(2)
            .i16(-5)
            .i16(7)
            .i16(6)
            .i16(-8)
            .done(),
        vec![(2, 2, coverage1(&[3, 4]))],
    );
    let pair = link(
        Buf::new()
            .u16(1)
            .u16(0)
            .u16(0x0004)
            .u16(0)
            .u16(1)
            .u16(0)
            .done(),
        vec![
            (2, 2, coverage1(&[1])),
            (10, 2, Buf::new().u16(1).u16(2).i16(-50).done()),
        ],
    );
    let single3 = link(
        Buf::new()
            .u16(1)
            .u16(0)
            .u16(0x008A)
            .i16(12)
            .i16(24)
            .u16(0)
            .done(),
        vec![(2, 2, coverage1(&[5])), (10, 2, device12(1))],
    );
    layout(
        &[(b"kern", Vec::new(), &[0, 1, 2, 3])],
        vec![
            lookup(1, 0, vec![single1], None),
            lookup(1, 0, vec![single2], None),
            lookup(2, 0, vec![pair], None),
            lookup(9, 0, vec![extension(1, single3)], None),
        ],
    )
}

/// A GPOS 1.1 of the `size` features of `size_gpos(params)` whose
/// FeatureVariations has one record, without conditions, substituting
/// feature 0 with a Feature of no lookups and the `size` FeatureParams
/// `substitute` (ADR 0196 I1).
pub fn size_variations_gpos(params: Vec<Vec<u8>>, substitute: Vec<u8>) -> Vec<u8> {
    let plain = size_gpos(params);
    // The 1.0 header is 10 bytes; a 1.1 header adds the 32-bit
    // FeatureVariations offset, so the three list offsets move by 4.
    let shift = |at: usize| {
        let v = u16::from_be_bytes([plain[at], plain[at + 1]]);
        v + 4
    };
    let head = Buf::new()
        .u32(0x0001_0001)
        .u16(shift(4))
        .u16(shift(6))
        .u16(shift(8))
        .u32(0)
        .done();
    let mut gpos = head;
    gpos.extend_from_slice(&plain[10..]);
    let feature = link(Buf::new().u16(0).u16(0).done(), vec![(0, 2, substitute)]);
    let substitution = link(
        Buf::new().u32(0x0001_0000).u16(1).u16(0).u32(0).done(),
        vec![(8, 4, feature)],
    );
    let variations = link(
        Buf::new().u32(0x0001_0000).u32(1).u32(0).u32(0).done(),
        vec![(12, 4, substitution)],
    );
    let at = gpos.len() as u32;
    gpos[10..14].copy_from_slice(&at.to_be_bytes());
    gpos.extend_from_slice(&variations);
    gpos
}

/// A GSUB of one Extension lookup whose first subtable is a Single
/// (glyph 20 to 21) and whose second is an Alternate (glyph 5 to 17 or
/// 18): the subtable types do not agree (ADR 0196 I3).
pub fn mismatched_extension_gsub() -> Vec<u8> {
    simple_layout(vec![lookup(
        7,
        0,
        vec![
            extension(1, single1(&[20], 1)),
            extension(3, alternate(&[5], &[&[17, 18]])),
        ],
        None,
    )])
}

/// One `feat` FeatureName: type, flags, name index and settings of
/// `(value, name)`.
pub struct FeatName<'a> {
    pub kind: u16,
    pub flags: u16,
    pub name: u16,
    pub settings: &'a [(u16, u16)],
}

/// A `feat` table of `names`, in the order given.
pub fn feat(names: &[FeatName<'_>]) -> Vec<u8> {
    let mut at = 12 + 12 * names.len();
    let mut b = Buf::new()
        .u32(0x0001_0000)
        .u16(names.len() as u16)
        .u16(0)
        .u32(0);
    for n in names {
        b = b
            .u16(n.kind)
            .u16(n.settings.len() as u16)
            .u32(at as u32)
            .u16(n.flags)
            .u16(n.name);
        at += 4 * n.settings.len();
    }
    names
        .iter()
        .flat_map(|n| n.settings.iter())
        .fold(b, |b, (value, name)| b.u16(*value).u16(*name))
        .done()
}

/// The `feat` of the selector cases: type 1 exclusive with default 0,
/// type 3 exclusive with NotDefault index 1 and name index 0x8000, type 5
/// exclusive with NotDefault index 7 past its one setting, and type 10
/// not exclusive.
pub fn sample_feat() -> Vec<u8> {
    feat(&[
        FeatName {
            kind: 1,
            flags: 0x8000,
            name: 300,
            settings: &[(0, 256), (1, 257)],
        },
        FeatName {
            kind: 3,
            flags: 0xC001,
            name: 0x8000,
            settings: &[(2, 258), (5, 259)],
        },
        FeatName {
            kind: 5,
            flags: 0xC007,
            name: 301,
            settings: &[(4, 260)],
        },
        FeatName {
            kind: 10,
            flags: 0,
            name: 302,
            settings: &[(0, 261), (2, 262)],
        },
    ])
}

/// The `feat` of the null default selector (ADR 0196 I2): type 2
/// exclusive with default 0 of settings 2 and 3, type 4 not exclusive,
/// type 6 exclusive with the one setting 0xFFFF as its default, and
/// type 8 exclusive with the default 0xFFFF and a setting 3.
pub fn null_default_feat() -> Vec<u8> {
    feat(&[
        FeatName {
            kind: 2,
            flags: 0x8000,
            name: 303,
            settings: &[(2, 260), (3, 261)],
        },
        FeatName {
            kind: 4,
            flags: 0,
            name: 304,
            settings: &[(2, 262)],
        },
        FeatName {
            kind: 6,
            flags: 0x8000,
            name: 305,
            settings: &[(0xFFFF, 263)],
        },
        FeatName {
            kind: 8,
            flags: 0x8000,
            name: 306,
            settings: &[(0xFFFF, 264), (3, 265)],
        },
    ])
}

/// The cases of the boundary tables of ADR 0189 and ADR 0196, by name.
pub fn cases() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("none", font(vec![])),
        (
            "meta-one",
            font(vec![(b"meta", meta(&[(b"dlng", b"Latn")]))]),
        ),
        (
            "meta-three",
            font(vec![(
                b"meta",
                meta(&[
                    (b"dlng", b"Latn"),
                    (b"slng", b"Latn,Cyrl"),
                    (b"dlng", b"Grek"),
                ]),
            )]),
        ),
        (
            "meta-out-of-range",
            font(vec![(b"meta", meta_out_of_range())]),
        ),
        (
            "size-none",
            font(vec![(
                b"GPOS",
                layout(&[(b"kern", Vec::new(), &[0])], vec![marker_lookup()]),
            )]),
        ),
        (
            "size-zero-then-nonzero",
            font(vec![(
                b"GPOS",
                size_gpos(vec![size(0, 0, 0, 0, 0), size(100, 0, 0, 0, 0)]),
            )]),
        ),
        (
            "size-name-255",
            font(vec![(b"GPOS", size_gpos(vec![size(100, 1, 255, 80, 120)]))]),
        ),
        (
            "size-null-then-range",
            font(vec![(
                b"GPOS",
                size_gpos(vec![Vec::new(), size(100, 1, 256, 80, 120)]),
            )]),
        ),
        (
            "size-variations-valid",
            font(vec![(
                b"GPOS",
                size_variations_gpos(vec![size(100, 1, 256, 80, 120)], size(90, 1, 256, 80, 120)),
            )]),
        ),
        (
            "size-variations-failing",
            font(vec![(
                b"GPOS",
                size_variations_gpos(vec![size(100, 1, 256, 80, 120)], size(0, 1, 256, 80, 120)),
            )]),
        ),
        (
            "size-range",
            font(vec![(b"GPOS", size_gpos(vec![size(100, 1, 256, 80, 120)]))]),
        ),
        (
            "gdef-ranges",
            font(vec![(
                b"GDEF",
                gdef(
                    class_def2(&[(1, 3, 1), (5, 5, 3), (6, 6, 3), (7, 7, 7), (9, 10, 0)]),
                    &[(2, &[1, 4, 9]), (8, &[])],
                ),
            )]),
        ),
        (
            "gdef-array",
            font(vec![(b"GDEF", gdef(class_def1(3, &[2, 0, 4, 4]), &[]))]),
        ),
        ("features", font(vec![(b"GSUB", features_gsub(false))])),
        (
            "features-truncated-cv",
            font(vec![(b"GSUB", features_gsub(true))]),
        ),
        ("mixed-alternates", font(vec![(b"GSUB", mixed_gsub())])),
        (
            "mismatched-extension",
            font(vec![(b"GSUB", mismatched_extension_gsub())]),
        ),
        ("bounds", font(vec![(b"GPOS", bounds_gpos())])),
        ("feat", font(vec![(b"feat", sample_feat())])),
        (
            "feat-null-default",
            font(vec![(b"feat", null_default_feat())]),
        ),
    ]
}
