//! ADR 0189 I1, I4 to I9 and ADR 0196 I1 to I3: the table queries of `meta`, GPOS `size`,
//! GDEF, the `ssXX` and `cvXX` FeatureParams, GSUB alternates, GPOS
//! optical bounds and `feat` on the synthetic fonts of
//! `table_query_fixture` (the comparison with HarfBuzz, I2 and I3, is in
//! sofel-conformance).

#![allow(
    clippy::all,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "support/table_query_fixture.rs"]
mod fixture;

use build::{class_def1, class_def2};
use sofel_font::layout_query::TextDirection;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::{
    AatSelector, AatSelectors, FeatureNameIds, Font, GlyphClass, HbScale, LayoutTable, SizeParams,
};

fn case(name: &str) -> Vec<u8> {
    fixture::cases()
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap()
        .1
}

/// I1 for one list: every start from 0 to past the total and every
/// capacity from 0 to past the total give the same total and
/// `min(capacity, total - min(start, total))` values, which are those
/// of the full list from `start`.
fn check_pages<T: Copy + PartialEq + core::fmt::Debug>(
    fill: T,
    query: impl Fn(u32, &mut [T]) -> (usize, usize),
) -> usize {
    let (_, total) = query(0, &mut []);
    let mut full = vec![fill; total];
    assert_eq!(query(0, &mut full), (total, total));
    for start in (0..=total + 2).map(|s| s as u32).chain([u32::MAX]) {
        for capacity in 0..=total + 2 {
            let mut out = vec![fill; capacity];
            let (written, t) = query(start, &mut out);
            assert_eq!(t, total, "start {start} capacity {capacity}");
            let from = (start as usize).min(total);
            assert_eq!(written, capacity.min(total - from));
            assert_eq!(&out[..written], &full[from..from + written]);
        }
    }
    total
}

#[test]
fn adr0189_i1_i5_meta_pages_and_entries() {
    let none = Font::new(&case("none"), 0).unwrap().meta_tags(0, &mut []);
    assert_eq!(none, (0, 0));
    let bytes = case("meta-three");
    let font = Font::new(&bytes, 0).unwrap();
    let total = check_pages(Tag::new(b"    "), |s, out| font.meta_tags(s, out));
    assert_eq!(total, 3);
    let mut tags = [Tag::new(b"    "); 3];
    font.meta_tags(0, &mut tags);
    assert_eq!(
        tags,
        [Tag::new(b"dlng"), Tag::new(b"slng"), Tag::new(b"dlng")]
    );
    // The first record with a tag.
    assert_eq!(font.meta_entry(Tag::new(b"dlng")), Some(&b"Latn"[..]));
    assert_eq!(font.meta_entry(Tag::new(b"slng")), Some(&b"Latn,Cyrl"[..]));
    assert_eq!(font.meta_entry(Tag::new(b"xxxx")), None);
    let one = case("meta-one");
    let one = Font::new(&one, 0).unwrap();
    assert_eq!(one.meta_tags(0, &mut [Tag::new(b"    ")]), (1, 1));
    // I5: data past the table drops the table.
    let out = case("meta-out-of-range");
    let out = Font::new(&out, 0).unwrap();
    assert_eq!(out.meta_tags(0, &mut []), (0, 0));
    assert_eq!(out.meta_entry(Tag::new(b"dlng")), None);
}

#[test]
fn adr0189_i2_size_params() {
    let size = |name: &str| Font::new(&case(name), 0).unwrap().size_params();
    assert_eq!(size("none"), None);
    assert_eq!(size("size-none"), None);
    assert_eq!(
        size("size-range"),
        Some(SizeParams {
            design_size: 100,
            subfamily_id: 1,
            subfamily_name_id: 256,
            range_start: 80,
            range_end: 120,
        })
    );
    // A `size` without FeatureParams is skipped (ADR 0196).
    assert_eq!(size("size-null-then-range"), size("size-range"));
}

#[test]
fn adr0189_a4_opsz_style_value_uses_size_params() {
    let bytes = case("size-range");
    let font = Font::new(&bytes, 0).unwrap();
    let query = font
        .default_instance()
        .layout_queries(HbScale::unscaled(&font), 0, 0);
    assert_eq!(query.style_value(Tag::new(b"opsz")), 10.0);
    let bytes = case("size-name-255");
    let font = Font::new(&bytes, 0).unwrap();
    let query = font
        .default_instance()
        .layout_queries(HbScale::unscaled(&font), 0, 0);
    assert_eq!(query.style_value(Tag::new(b"opsz")), 12.0);
}

/// The glyphs of `glyphs_in_class(class)`, expanded.
fn members(font: &Font<'_>, class: u16) -> Vec<u32> {
    font.glyphs_in_class(GlyphClass(class))
        .flat_map(|r| r.start().0..=r.end().0)
        .collect()
}

#[test]
fn adr0189_i4_i8_glyph_classes() {
    let bytes = case("gdef-ranges");
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.glyph_class(GlyphId(2)), GlyphClass::BASE);
    assert_eq!(font.glyph_class(GlyphId(5)), GlyphClass::MARK);
    assert_eq!(font.glyph_class(GlyphId(7)), GlyphClass(7));
    assert_eq!(font.glyph_class(GlyphId(4)), GlyphClass::UNCLASSIFIED);
    // Adjacent ranges of a class merge; ranges ascend.
    let ranges: Vec<_> = font.glyphs_in_class(GlyphClass::MARK).collect();
    assert_eq!(ranges, vec![GlyphId(5)..=GlyphId(6)]);
    // I8: class 0 holds only glyphs listed with 0, not glyph 4 or 20.
    assert_eq!(members(&font, 0), vec![9, 10]);
    for class in 0..=8u16 {
        let listed = members(&font, class);
        // I4: every listed glyph has the class, and with a class other
        // than 0 every glyph of the class is listed.
        for &g in &listed {
            assert_eq!(font.glyph_class(GlyphId(g)), GlyphClass(class));
        }
        if class != 0 {
            let of_class: Vec<u32> = (0..=0xFFFF)
                .filter(|&g| font.glyph_class(GlyphId(g)) == GlyphClass(class))
                .collect();
            assert_eq!(listed, of_class, "class {class}");
        }
    }
    let array = case("gdef-array");
    let array = Font::new(&array, 0).unwrap();
    assert_eq!(members(&array, 4), vec![5, 6]);
    assert_eq!(members(&array, 0), vec![4]);
    assert_eq!(array.glyph_class(GlyphId(2)), GlyphClass::UNCLASSIFIED);
    // No GDEF: every glyph has class 0, every class is empty.
    let none = case("none");
    let none = Font::new(&none, 0).unwrap();
    assert_eq!(none.glyph_class(GlyphId(1)), GlyphClass::UNCLASSIFIED);
    for class in [0u16, 1, 3, 0xFFFF] {
        assert_eq!(none.glyphs_in_class(GlyphClass(class)).count(), 0);
    }
}

#[test]
fn adr0189_i8_range_past_its_end_ends_the_collection() {
    // HarfBuzz stops at a range of the class whose first glyph is past
    // its last; earlier ranges stay.
    let gdef = fixture::gdef(class_def2(&[(1, 2, 1), (6, 4, 1), (8, 9, 1)]), &[]);
    let bytes = fixture::font(vec![(b"GDEF", gdef)]);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(members(&font, 1), vec![1, 2]);
    let gdef = fixture::gdef(class_def1(0, &[1, 1, 0]), &[]);
    let bytes = fixture::font(vec![(b"GDEF", gdef)]);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(members(&font, 0), vec![2]);
}

#[test]
fn adr0189_i1_attach_points() {
    let bytes = case("gdef-ranges");
    let font = Font::new(&bytes, 0).unwrap();
    let total = check_pages(0u16, |s, out| font.attach_points(GlyphId(2), s, out));
    assert_eq!(total, 3);
    let mut points = [0u16; 3];
    font.attach_points(GlyphId(2), 0, &mut points);
    assert_eq!(points, [1, 4, 9]);
    assert_eq!(font.attach_points(GlyphId(8), 0, &mut points), (0, 0));
    assert_eq!(font.attach_points(GlyphId(3), 0, &mut points), (0, 0));
}

#[test]
fn adr0189_i1_i7_feature_names_and_characters() {
    let bytes = case("features");
    let font = Font::new(&bytes, 0).unwrap();
    let gsub = LayoutTable::Gsub;
    assert_eq!(
        font.feature_name_ids(gsub, 0),
        Some(FeatureNameIds {
            label: Some(256),
            ..FeatureNameIds::default()
        })
    );
    assert_eq!(
        font.feature_name_ids(gsub, 1),
        Some(FeatureNameIds {
            label: Some(257),
            tooltip: Some(258),
            sample: Some(259),
            first_param_label: Some(260),
            num_named_parameters: 2,
        })
    );
    // liga, ss02 without FeatureParams, past the features, and GPOS.
    for index in [2, 3, 4, 1000, u32::MAX] {
        assert_eq!(font.feature_name_ids(gsub, index), None, "{index}");
    }
    assert_eq!(font.feature_name_ids(LayoutTable::Gpos, 0), None);
    let total = check_pages(0u32, |s, out| font.feature_characters(gsub, 1, s, out));
    assert_eq!(total, 3);
    let mut chars = [0u32; 3];
    font.feature_characters(gsub, 1, 0, &mut chars);
    assert_eq!(chars, [0x41, 0x11_0000, 0xFF_FFFF]);
    for index in [0, 2, 3, 4, u32::MAX] {
        assert_eq!(font.feature_characters(gsub, index, 0, &mut chars), (0, 0));
    }
}

#[test]
fn adr0189_i1_i6_i7_glyph_alternates() {
    let bytes = case("features");
    let font = Font::new(&bytes, 0).unwrap();
    let alternates = |lookup: u32, glyph: u32, start: u32, capacity: usize| {
        let mut out = vec![GlyphId(0); capacity];
        let (written, total) = font.glyph_alternates(lookup, GlyphId(glyph), start, &mut out);
        (
            out[..written].iter().map(|g| g.0).collect::<Vec<_>>(),
            total,
        )
    };
    // An Alternate subtable pages its AlternateSet (I1).
    let total = check_pages(GlyphId(0), |s, out| {
        font.glyph_alternates(2, GlyphId(4), s, out)
    });
    assert_eq!(total, 3);
    assert_eq!(alternates(2, 4, 1, 1), (vec![15], 3));
    // I6: a Single subtable writes its substitute whatever the start.
    assert_eq!(alternates(0, 1, 0, 4), (vec![11], 1));
    assert_eq!(alternates(0, 1, 5, 4), (vec![11], 1));
    assert_eq!(alternates(0, 2, 5, 1), (vec![12], 1));
    assert_eq!(alternates(0, 2, 0, 0), (vec![], 1));
    assert_eq!(alternates(1, 3, 0, 1), (vec![13], 1));
    // A coverage index past the substitutes gives glyph 0, as in HarfBuzz.
    assert_eq!(alternates(1, 4, 0, 1), (vec![0], 1));
    // Through an extension.
    assert_eq!(alternates(4, 6, 0, 2), (vec![19], 1));
    // Not covered, another lookup type, and I7 lookups past the lookups.
    assert_eq!(alternates(0, 3, 0, 2), (vec![], 0));
    assert_eq!(alternates(5, 1, 0, 2), (vec![], 0));
    assert_eq!(alternates(6, 1, 0, 2), (vec![], 0));
    assert_eq!(alternates(u32::MAX, 1, 0, 2), (vec![], 0));
}

#[test]
fn adr0189_i9_single_after_an_uncovering_single_writes_nothing() {
    let bytes = case("mixed-alternates");
    let font = Font::new(&bytes, 0).unwrap();
    let mut out = [GlyphId(99); 2];
    assert_eq!(font.glyph_alternates(0, GlyphId(5), 0, &mut out), (0, 1));
    assert_eq!(out, [GlyphId(99); 2]);
    assert_eq!(font.glyph_alternates(0, GlyphId(20), 0, &mut out), (1, 1));
    assert_eq!(out[0], GlyphId(21));
}

#[test]
fn adr0189_i7_optical_bounds_out_of_range_are_zero() {
    let bytes = case("bounds");
    let font = Font::new(&bytes, 0).unwrap();
    let query = font
        .default_instance()
        .layout_queries(HbScale::unscaled(&font), 0, 0);
    let bound = |lookup: u32, direction: TextDirection, glyph: u32| {
        query.optical_bound(lookup, direction, GlyphId(glyph))
    };
    assert_eq!(bound(0, TextDirection::Ltr, 1), 10);
    assert_eq!(bound(0, TextDirection::Rtl, 1), 20);
    assert_eq!(bound(0, TextDirection::Ttb, 1), -20);
    assert_eq!(bound(0, TextDirection::Btt, 1), 60);
    assert_eq!(bound(1, TextDirection::Rtl, 4), -14);
    // A PairPos, an uncovered glyph, lookups past the lookups.
    assert_eq!(bound(2, TextDirection::Rtl, 1), 0);
    assert_eq!(bound(0, TextDirection::Ltr, 9), 0);
    assert_eq!(bound(4, TextDirection::Ltr, 1), 0);
    assert_eq!(bound(u32::MAX, TextDirection::Ltr, 1), 0);
    // A font without GPOS.
    let none = case("none");
    let none = Font::new(&none, 0).unwrap();
    let query = none
        .default_instance()
        .layout_queries(HbScale::unscaled(&none), 12, 12);
    assert_eq!(query.optical_bound(0, TextDirection::Ltr, GlyphId(1)), 0);
}

#[test]
fn adr0189_i1_i7_adr0196_i2_feat_types_and_selectors() {
    let bytes = case("feat");
    let font = Font::new(&bytes, 0).unwrap();
    let total = check_pages(0u16, |s, out| font.aat_feature_types(s, out));
    assert_eq!(total, 4);
    let mut types = [0u16; 4];
    font.aat_feature_types(0, &mut types);
    assert_eq!(types, [1, 3, 5, 10]);
    assert_eq!(font.aat_feature_name_id(1), 300);
    // The 16 bits as stored (HarfBuzz sign-extends them).
    assert_eq!(font.aat_feature_name_id(3), 0x8000);
    let selectors = |kind: u16| {
        let mut out = [AatSelector::default(); 4];
        let page = font.aat_feature_selectors(kind, 0, &mut out);
        (page, out[..page.written].to_vec())
    };
    let s = |name_id, enable, disable| AatSelector {
        name_id,
        enable,
        disable,
    };
    let page = |written, total, default_index| AatSelectors {
        written,
        total,
        default_index,
    };
    assert_eq!(
        selectors(1),
        (page(2, 2, Some(0)), vec![s(256, 0, 0), s(257, 1, 0)])
    );
    // NotDefault: the default is setting 1, of value 5.
    assert_eq!(
        selectors(3),
        (page(2, 2, Some(1)), vec![s(258, 2, 5), s(259, 5, 5)])
    );
    // Not exclusive.
    assert_eq!(
        selectors(10),
        (page(2, 2, None), vec![s(261, 0, 1), s(262, 2, 3)])
    );
    // I7: a type the table does not have.
    assert_eq!(font.aat_feature_name_id(2), 0);
    assert_eq!(selectors(2), (page(0, 0, None), vec![]));
    assert_eq!(selectors(0xFFFF), (page(0, 0, None), vec![]));
    let mut out = [AatSelector::default(); 1];
    assert_eq!(
        font.aat_feature_selectors(10, 1, &mut out),
        page(1, 2, None)
    );
    assert_eq!(out[0], s(262, 2, 3));
    let none = case("none");
    let none = Font::new(&none, 0).unwrap();
    assert_eq!(none.aat_feature_types(0, &mut types), (0, 0));
}

/// What a font gives for the queries that read GSUB: the FeatureParams
/// of features 0 to 3 and the alternates of every glyph in lookups 0 to 2.
fn gsub_view(font: &Font<'_>) -> Vec<String> {
    let gsub = LayoutTable::Gsub;
    let mut chars = [0u32; 4];
    let params = (0..4).map(|i| {
        format!(
            "{:?} {:?}",
            font.feature_name_ids(gsub, i),
            font.feature_characters(gsub, i, 0, &mut chars)
        )
    });
    let alternates = (0..3).flat_map(|lookup| {
        (0..u32::from(fixture::NUM_GLYPHS)).map(move |glyph| {
            let mut out = [GlyphId(0); 4];
            let (written, total) = font.glyph_alternates(lookup, GlyphId(glyph), 0, &mut out);
            format!("{lookup} {glyph} {:?} {total}", &out[..written])
        })
    });
    params.chain(alternates).collect()
}

/// What a font gives for the queries that read GPOS: `size`, the
/// FeatureParams of features 0 to 3 and the optical bounds of every
/// glyph in lookups 0 and 1.
fn gpos_view(font: &Font<'_>) -> Vec<String> {
    let gpos = LayoutTable::Gpos;
    let query = font
        .default_instance()
        .layout_queries(HbScale::unscaled(font), 0, 0);
    let params = (0..4).map(|i| format!("{:?}", font.feature_name_ids(gpos, i)));
    let bounds = (0..2).flat_map(|lookup| {
        (0..u32::from(fixture::NUM_GLYPHS)).map(move |glyph| {
            format!(
                "{lookup} {glyph} {}",
                query.optical_bound(lookup, TextDirection::Ltr, GlyphId(glyph))
            )
        })
    });
    std::iter::once(format!("{:?}", font.size_params()))
        .chain(params)
        .chain(bounds)
        .collect()
}

#[test]
fn adr0196_i1_failing_size_params_drop_the_gpos() {
    let none = case("none");
    let none = gpos_view(&Font::new(&none, 0).unwrap());
    for name in ["size-zero-then-nonzero", "size-name-255"] {
        let bytes = case(name);
        let font = Font::new(&bytes, 0).unwrap();
        assert_eq!(font.size_params(), None, "{name}");
        assert_eq!(gpos_view(&font), none, "{name}");
    }
    // The GPOS of the cases above is kept with a `size` that passes.
    let range = case("size-range");
    assert_ne!(gpos_view(&Font::new(&range, 0).unwrap()), none);
}

#[test]
fn adr0196_i1_truncated_cv_drops_the_gsub() {
    let none = case("none");
    let none = gsub_view(&Font::new(&none, 0).unwrap());
    let truncated = case("features-truncated-cv");
    assert_eq!(gsub_view(&Font::new(&truncated, 0).unwrap()), none);
    let features = case("features");
    assert_ne!(gsub_view(&Font::new(&features, 0).unwrap()), none);
}

#[test]
fn adr0196_i1_failing_substitute_size_drops_the_gpos() {
    let none = case("none");
    let none = gpos_view(&Font::new(&none, 0).unwrap());
    let failing = case("size-variations-failing");
    assert_eq!(gpos_view(&Font::new(&failing, 0).unwrap()), none);
    // The same GPOS with a substitute `size` that passes is kept, and
    // `size_params` reads the FeatureList, not the substitute.
    let valid = case("size-variations-valid");
    let valid = Font::new(&valid, 0).unwrap();
    assert_eq!(
        valid.size_params(),
        Some(SizeParams {
            design_size: 100,
            subfamily_id: 1,
            subfamily_name_id: 256,
            range_start: 80,
            range_end: 120,
        })
    );
    assert_ne!(gpos_view(&valid), none);
}

#[test]
fn adr0196_i2_disable_follows_the_default_selector() {
    let s = |name_id, enable, disable| AatSelector {
        name_id,
        enable,
        disable,
    };
    let page = |written, total, default_index| AatSelectors {
        written,
        total,
        default_index,
    };
    let selectors = |font: &Font<'_>, kind: u16| {
        let mut out = [AatSelector::default(); 4];
        let page = font.aat_feature_selectors(kind, 0, &mut out);
        (page, out[..page.written].to_vec())
    };
    // A default index past the settings: the default selector is 0xFFFF,
    // so each setting is turned off with its value plus 1.
    let bytes = case("feat");
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        selectors(&font, 5),
        (page(1, 1, Some(7)), vec![s(260, 4, 5)])
    );
    let bytes = case("feat-null-default");
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        selectors(&font, 2),
        (page(2, 2, Some(0)), vec![s(260, 2, 2), s(261, 3, 2)])
    );
    assert_eq!(selectors(&font, 4), (page(1, 1, None), vec![s(262, 2, 3)]));
    // A default setting of 0xFFFF: the low 16 bits of 0xFFFF + 1, where
    // HarfBuzz gives 0x10000.
    assert_eq!(
        selectors(&font, 6),
        (page(1, 1, Some(0)), vec![s(263, 0xFFFF, 0)])
    );
    assert_eq!(
        selectors(&font, 8),
        (page(2, 2, Some(0)), vec![s(264, 0xFFFF, 0), s(265, 3, 4)])
    );
}

#[test]
fn adr0196_i3_mismatched_extension_drops_the_gsub() {
    let none = case("none");
    let none = gsub_view(&Font::new(&none, 0).unwrap());
    let bytes = case("mismatched-extension");
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(gsub_view(&font), none);
    let mut out = [GlyphId(99); 2];
    assert_eq!(font.glyph_alternates(0, GlyphId(5), 0, &mut out), (0, 0));
    assert_eq!(font.glyph_alternates(0, GlyphId(20), 0, &mut out), (0, 0));
}
