#![allow(clippy::expect_used)]

use super::pair_index::{ClassValues, CoverageBits};
use alloc::{vec, vec::Vec};
use sofel_font::read::{
    GlyphId,
    layout::{ClassDef, Coverage},
};

#[test]
fn adr0210_i1_formats_match_direct_membership() {
    let empty = [0, 1, 0, 0];
    let single = [0, 1, 0, 1, 0, 1];
    let format1 = [0, 1, 0, 4, 0, 1, 0, 64, 0, 65, 1, 21];
    let format2 = [0, 2, 0, 2, 0, 1, 0, 4, 0, 0, 0, 60, 0, 70, 0, 4];
    for bytes in [&empty[..], &single, &format1, &format2] {
        let direct = Coverage::new(bytes).expect("valid coverage");
        let index = CoverageBits::new(&direct, &mut 1024);
        assert_eq!(index.is_some(), bytes != empty);
        for glyph in (0..=65537).chain([u32::MAX]).map(GlyphId) {
            assert_eq!(
                index
                    .as_ref()
                    .map_or_else(|| direct.get(glyph).is_some(), |index| index.has(glyph),),
                direct.get(glyph).is_some()
            );
        }
    }
}

#[test]
fn adr0210_i2_ranges_match_direct_classes() {
    let bytes = [
        0, 2, 0, 3, 0, 5, 0, 20, 0, 1, 0, 38, 0, 40, 255, 255, 0, 42, 0, 42, 0, 0,
    ];
    let direct = ClassDef::new(&bytes).expect("valid class definition");
    let index = ClassValues::new(&direct, &mut 1024).expect("bounded index");
    for glyph in (0..=65537).chain([u32::MAX]).map(GlyphId) {
        assert_eq!(index.get(glyph), direct.get(glyph));
    }
}

#[test]
fn adr0210_i4_table_bounds_and_fallback() {
    let boundary = [0, 2, 0, 1, 0, 5, 16, 4, 0, 0];
    let too_wide = [0, 2, 0, 1, 0, 5, 16, 5, 0, 1];
    let duplicate = [0, 1, 0, 2, 0, 1, 0, 1];
    let reversed = [0, 1, 0, 2, 0, 2, 0, 1];
    let reversed_range = [0, 2, 0, 1, 0, 5, 0, 2, 0, 1];
    let overlap = [0, 2, 0, 2, 0, 1, 0, 4, 0, 0, 0, 4, 0, 5, 0, 4];
    let wide_array = [0, 3, 0, 0, 1, 0, 0, 5];
    let wide_range = [0, 4, 0, 0, 1, 0, 0, 1, 0, 0, 5, 0, 0, 0];
    let direct = Coverage::new(&boundary).expect("bounded coverage");
    let mut budget = 512;
    let index = CoverageBits::new(&direct, &mut budget).expect("exact bitmap budget");
    assert_eq!(budget, 0);
    for id in [4, 5, 68, 69, 4100, 4101] {
        assert_eq!(index.has(GlyphId(id)), direct.get(GlyphId(id)).is_some());
    }
    assert!(CoverageBits::new(&direct, &mut 511).is_none());

    let direct = ClassDef::new(&boundary).expect("bounded classes");
    let mut budget = 8192;
    assert!(ClassValues::new(&direct, &mut budget).is_some());
    assert_eq!(budget, 0);
    assert!(ClassValues::new(&direct, &mut 8191).is_none());
    for bytes in [
        &too_wide[..],
        &duplicate,
        &reversed,
        &reversed_range,
        &overlap,
        &wide_array,
        &wide_range,
    ] {
        let table = Coverage::new(bytes).expect("readable coverage");
        assert!(CoverageBits::new(&table, &mut 512).is_none());
    }
    let class_array = [0, 1, 0, 1, 0, 1, 0, 2];
    let wide_classes = [0, 3, 0, 0, 1, 0, 0, 1, 1, 0, 0];
    let wide_class_range = [0, 4, 0, 0, 1, 0, 0, 1, 0, 0, 5, 0, 2];
    for bytes in [
        &too_wide[..],
        &overlap,
        &reversed_range,
        &class_array,
        &wide_classes,
        &wide_class_range,
    ] {
        let table = ClassDef::new(bytes).expect("readable classes");
        assert!(ClassValues::new(&table, &mut 8192).is_none());
    }
}

#[test]
fn adr0210_i4_selected_order_spends_budget_once() {
    use super::{
        Layout, LookupAccel, LookupSlot, Sub,
        map::LookupMap,
        pair_index::{Index, PairIndex},
    };
    use alloc::{vec, vec::Vec};
    use sofel_font::read::{Tag, layout::Lookup};

    // A pair lookup containing identical class tables in narrow and wide
    // subtables. Only the narrow subtable may use the available budget.
    let narrow = [0, 2, 0, 16, 0, 0, 0, 0, 0, 22, 0, 32, 0, 2, 0, 2];
    let wide = [
        0, 4, 0, 0, 0, 22, 0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 38, 0, 2, 0, 2,
    ];
    let tables = [
        0, 1, 0, 1, 0, 1, // Coverage
        0, 2, 0, 1, 0, 1, 0, 1, 0, 1, // ClassDef 1
        0, 2, 0, 1, 0, 2, 0, 2, 0, 1, // ClassDef 2
    ];
    let bytes = [
        &[0, 2, 0, 0, 0, 2, 0, 10, 0, 52][..],
        &narrow,
        &tables,
        &wide,
        &tables,
    ]
    .concat();
    let lookup = Lookup::new(&bytes).expect("readable lookup");
    let subtables = (0..lookup.num_subtables())
        .map(|i| {
            let (table, index) = Index::read(&lookup, i).expect("readable pair");
            Sub {
                table,
                index,
                digest: Default::default(),
                digest_second: Default::default(),
                context: None,
            }
        })
        .collect::<Vec<_>>();
    assert!(matches!(
        subtables.first().expect("narrow").index,
        Index::Eligible
    ));
    assert!(matches!(
        subtables.last().expect("wide").index,
        Index::Direct
    ));
    let lookup = LookupAccel {
        props: 0,
        reverse: false,
        subtables,
        digest: Default::default(),
        digest_second: Default::default(),
    };
    let mut layout = Layout {
        font_serial: 0,
        gdef: super::Gdef::empty(),
        gsub: super::Table::empty(),
        gpos: super::Table::empty(),
        context_coverages: Default::default(),
    };
    layout.gpos.lookups = vec![LookupSlot::Prepared(lookup); 3];
    let entry = |index| LookupMap {
        index,
        auto_zwj: false,
        auto_zwnj: false,
        random: false,
        per_syllable: false,
        mask: 0,
        feature_tag: Tag(*b"kern"),
    };
    let mut budget = core::mem::size_of::<PairIndex>().saturating_add(12);
    layout.prepare_gpos_indexes(&[entry(2), entry(2), entry(0)], &mut budget);
    assert_eq!(budget, 0);
    let indexed = layout
        .gpos
        .lookups
        .iter()
        .filter_map(|slot| match slot {
            LookupSlot::Prepared(lookup) => Some(lookup),
            LookupSlot::Deferred => None,
        })
        .map(|lookup| {
            lookup
                .subtables
                .first()
                .expect("narrow")
                .index
                .as_deref()
                .is_some()
        })
        .collect::<Vec<_>>();
    assert_eq!(indexed, [false, false, true]);
    assert!(matches!(
        layout
            .gpos
            .lookup(1)
            .and_then(|l| l.subtables.first())
            .expect("unselected")
            .index,
        Index::Eligible
    ));
}

/// A format 2 ClassDef with `ranges` of `(first, last, class)`.
fn class_def2(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let count = u16::try_from(ranges.len()).expect("few ranges");
    let mut bytes = [2u16, count]
        .iter()
        .flat_map(|v| v.to_be_bytes())
        .collect::<Vec<_>>();
    for &(first, last, class) in ranges {
        for v in [first, last, class] {
            bytes.extend(v.to_be_bytes());
        }
    }
    bytes
}

/// GDEF data with `classes` as GlyphClassDef, its index prepared.
fn gdef_with(classes: &[u8]) -> super::Gdef<'_> {
    let mut gdef = super::Gdef::empty();
    gdef.glyph_classes = Some(ClassDef::new(classes).expect("valid class definition"));
    gdef.prepare_glyph_class_index();
    gdef
}

fn assert_same_classes(gdef: &super::Gdef<'_>, what: &str) {
    let direct = gdef.glyph_classes;
    let mut plain = gdef.clone();
    plain.glyph_class_index = None;
    for glyph in (0..=65537).chain([u32::MAX]) {
        assert_eq!(
            gdef.glyph_class(GlyphId(glyph)),
            direct.map_or(0, |c| c.get(GlyphId(glyph))),
            "{what}: glyph {glyph}"
        );
        assert_eq!(
            gdef.glyph_props(glyph),
            plain.glyph_props(glyph),
            "{what}: glyph {glyph}"
        );
    }
}

#[test]
fn adr0211_i1_indexed_glyph_classes_match_class_def() {
    let cases: [(&str, Vec<u8>, bool); 6] = [
        ("single", class_def2(&[(7, 7, 3)]), true),
        ("continuous", class_def2(&[(1, 9, 1), (10, 20, 2)]), true),
        (
            "holes and class 0",
            class_def2(&[(5, 8, 1), (12, 12, 0), (30, 31, 3)]),
            true,
        ),
        (
            "class 65535 at the largest glyph id",
            class_def2(&[(65_000, 65_534, 2), (65_535, 65_535, 65_535)]),
            true,
        ),
        ("format 1", vec![0, 1, 0, 3, 0, 2, 0, 1, 0, 2, 0, 3], false),
        ("format 2 without ranges", class_def2(&[]), false),
    ];
    for (what, bytes, indexed) in cases {
        let gdef = gdef_with(&bytes);
        assert_eq!(gdef.glyph_class_index.is_some(), indexed, "{what}");
        assert_same_classes(&gdef, what);
    }
    let mut none = super::Gdef::empty();
    none.prepare_glyph_class_index();
    assert!(none.glyph_class_index.is_none());
    assert_same_classes(&none, "no GlyphClassDef");
}

#[test]
fn adr0211_i1_formats_3_and_4_keep_the_class_def() {
    // Format 3: glyphs 1 and 2 with classes 1 and 3. Format 4: glyphs 2
    // to 9 with class 2. Both use 24-bit glyph ids.
    let format3 = [0, 3, 0, 0, 1, 0, 0, 2, 0, 0, 1, 0, 0, 3];
    let format4 = [0, 4, 0, 0, 1, 0, 0, 2, 0, 0, 9, 0, 2];
    for bytes in [&format3[..], &format4] {
        let classes = ClassDef::new(bytes).expect("valid class definition");
        assert_ne!(classes.get(GlyphId(2)), 0);
        let mut gdef = super::Gdef::empty();
        gdef.glyph_classes = Some(classes);
        gdef.prepare_glyph_class_index();
        assert!(gdef.glyph_class_index.is_none());
        assert_same_classes(&gdef, "format 3 or 4");
    }
}

#[test]
fn adr0211_i3_bounds_and_malformed_ranges_use_the_class_def() {
    // 16,384 glyph ids: indexed in exactly 32 KiB.
    let widest = class_def2(&[(100, 100, 1), (16_483, 16_483, 2)]);
    let gdef = gdef_with(&widest);
    let index = gdef.glyph_class_index.as_ref().expect("16,384 glyph ids");
    assert_eq!(index.len(), 16_384);
    assert!(index.len() * core::mem::size_of::<u16>() <= 32 * 1024);
    assert_same_classes(&gdef, "16,384");
    // 16,385 glyph ids: the ClassDef.
    let too_wide = class_def2(&[(100, 100, 1), (16_484, 16_484, 2)]);
    let gdef = gdef_with(&too_wide);
    assert!(gdef.glyph_class_index.is_none());
    assert_same_classes(&gdef, "16,385");
    for (what, ranges) in [
        ("duplicate", &[(5u16, 9u16, 1u16), (5, 9, 2)][..]),
        ("overlapping", &[(5, 9, 1), (9, 12, 2)]),
        ("reversed order", &[(20, 30, 1), (5, 9, 2)]),
        ("start after end", &[(5, 9, 1), (14, 12, 2)]),
    ] {
        let bytes = class_def2(ranges);
        let gdef = gdef_with(&bytes);
        assert!(gdef.glyph_class_index.is_none(), "{what}");
        assert_same_classes(&gdef, what);
    }
}
