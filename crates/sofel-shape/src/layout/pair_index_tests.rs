#![allow(clippy::expect_used)]

use super::pair_index::{ClassValues, CoverageBits};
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
        Layout, LookupAccel, Sub,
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
    };
    let mut layout = Layout {
        gdef: super::Gdef::empty(),
        gsub: super::Table::empty(),
        gpos: super::Table::empty(),
    };
    layout.gpos.lookups = vec![lookup; 3];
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
