//! Variation arithmetic and location identity (ADR 0027, ADR 0030).

#![allow(clippy::unwrap_used)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{
    Buf, Cff2Spec, base11, cff2, item_variation_store, name, otto_font, sample_tables,
    sample_tables_with_glyf, sfnt, simple_axis, utf16be,
};
use sofel_font::read::cff::dict::BlendWeights;
use sofel_font::read::{Fixed, GlyphId, Tag};
use sofel_font::var::{
    AdvanceCache, Ft, FtLocationError, HbF32, HbF64, Location, StoreKind, VarError, Variation,
};
use sofel_font::{Font, FtAdvanceScratch, GlyphScratch};

#[test]
fn adr0027_zero_normalized_coordinates_disable_ft_gvar_blending() {
    let gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 0, // version and one axis
        0, 0, 0, 24, 0, 1, 0, 0, // shared tuple offset and one glyph
        0, 0, 0, 24, 0, 0, 0, 8, // glyph data offset and 16-byte glyph
        0, 1, 0, 10, // one tuple and serialized data at 10
        0, 6, 0x80, 0, 0, 0, // embedded zero peak
        3, 10, 20, 30, 40, 0x83, // x deltas and zero y deltas
    ];
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_axis()));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_normalized_16_16(&font, &[Fixed(0)]);
    let mut points = [sofel_font::var::gvar::Point::default(); 4];
    assert_eq!(
        font.instance(&location).apply_gvar_ft(
            0,
            &mut points,
            &mut sofel_font::var::gvar::FtScratch::default()
        ),
        Ok(false)
    );
    assert_eq!(points, [sofel_font::var::gvar::Point::default(); 4]);
}

fn fvar_one_axis() -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    fvar
}

fn adr0048_phantom_width_font(base: u16, delta: i8) -> Vec<u8> {
    let gvar = vec![
        0,
        1,
        0,
        0,
        0,
        1,
        0,
        0, // version and one axis
        0,
        0,
        0,
        24,
        0,
        1,
        0,
        0, // shared tuple offset and one glyph
        0,
        0,
        0,
        24,
        0,
        0,
        0,
        8, // glyph data offset and 16-byte glyph
        0,
        1,
        0,
        10, // one tuple and serialized data at 10
        0,
        6,
        0x80,
        0,
        0x40,
        0, // embedded peak at maximum weight
        3,
        0,
        delta.cast_unsigned(),
        0,
        0,
        0x83, // four x deltas, four zero y deltas
    ];
    let mut tables = sample_tables_with_glyf();
    for (tag, bytes) in &mut tables {
        if *tag == b"hmtx" {
            bytes
                .get_mut(0..2)
                .unwrap()
                .copy_from_slice(&base.to_be_bytes());
        }
    }
    tables.push((b"fvar", fvar_one_axis()));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[test]
fn adr0048_i1_i4_phantom_width_is_order_independent_and_checked() {
    for (base, delta, expected) in [(0, -1, None), (u16::MAX, 1, None)] {
        let bytes = adr0048_phantom_width_font(base, delta);
        let font = Font::new(&bytes, 0).unwrap();
        let max = Location::from_design(&font, &[1.0]);
        let instance = font.instance(&max);
        let first = instance.ft_h_advance(GlyphId(0));
        let _ = instance.ft_v_advance(GlyphId(0));
        assert_eq!(instance.ft_h_advance(GlyphId(0)), first);
        assert_eq!(first, expected);
        assert_eq!(font.default_instance().ft_h_advance(GlyphId(0)), Some(base));
        assert_eq!(instance.ft_h_advance(GlyphId(28)), None);
    }
}

#[test]
fn adr0027_duplicate_axis_tags_keep_hb_and_ft_design_coordinates_separate() {
    let axis = fvar_one_axis().get(16..36).unwrap().to_vec();
    let mut fvar = fvar_one_axis();
    fvar.get_mut(8..10)
        .unwrap()
        .copy_from_slice(&3u16.to_be_bytes());
    fvar.get_mut(14..16)
        .unwrap()
        .copy_from_slice(&16u16.to_be_bytes());
    fvar.extend_from_slice(&axis);
    fvar.extend_from_slice(&axis);
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::new(
        &font,
        None,
        &[Variation {
            tag: sofel_font::read::Tag::new(b"wght"),
            value: 0.75,
        }],
    );
    assert_eq!(location.coords_design(), &[0.75, 0.75, 0.75]);
    assert_eq!(
        location.ft_design_coords(),
        &[Fixed(49152), Fixed(0), Fixed(0)]
    );
}

fn font_with_hvar(first_advance: u16, include_hmtx: bool) -> Vec<u8> {
    let store = Buf::new()
        .u16(1)
        .u32(12)
        .u16(1)
        .u32(22)
        .u16(1)
        .u16(1)
        .i16(0)
        .i16(16384)
        .i16(16384)
        .u16(2)
        .u16(1)
        .u16(1)
        .u16(0)
        .i16(21)
        .i16(-31)
        .done();
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    let mut tables = sample_tables_with_glyf();
    if !include_hmtx {
        tables.retain(|(tag, _)| **tag != *b"hmtx");
    }
    if let Some(data) = tables
        .iter_mut()
        .find(|(tag, _)| **tag == *b"hmtx")
        .and_then(|(_, data)| data.get_mut(..2))
    {
        data.copy_from_slice(&first_advance.to_be_bytes());
    }
    tables.push((b"fvar", fvar_one_axis()));
    tables.push((b"HVAR", hvar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

fn font_with_vvar() -> Vec<u8> {
    let store = Buf::new()
        .u16(1)
        .u32(12)
        .u16(1)
        .u32(22)
        .u16(1)
        .u16(1)
        .i16(0)
        .i16(16384)
        .i16(16384)
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(0)
        .i16(21)
        .done();
    let vvar = Buf::new()
        .u32(0x0001_0000)
        .u32(24)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(56)
        .bytes(&store)
        .u8(0)
        .u8(0)
        .u16(1)
        .u8(0)
        .done();
    let mut tables = sample_tables_with_glyf();
    tables.push((b"vhea", build::hhea(1)));
    tables.push((b"vmtx", build::hmtx(&[(500, 0)], &[])));
    tables.push((b"VORG", Buf::new().u16(1).u16(0).i16(700).u16(0).done()));
    tables.push((b"fvar", fvar_one_axis()));
    tables.push((b"VVAR", vvar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[test]
fn adr0049_i1_cache_matches_uncached_hvar_boundaries() {
    let bytes = font_with_hvar(500, true);
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_design(&font, &[1.0]);
    let instance = font.instance(&location);
    let mut cache = AdvanceCache::new(instance);
    let mut scratch = sofel_font::GlyphScratch::default();
    for glyph in [0, 0, 1, 127, 128, 0, u32::MAX, u32::MAX] {
        assert_eq!(
            cache.advance_with_scratch(GlyphId(glyph), &mut scratch),
            instance.advance_with_scratch(GlyphId(glyph), &mut scratch),
            "glyph {glyph}"
        );
    }
    for glyph in 0..128 {
        assert_eq!(
            cache.advance_with_scratch(GlyphId(glyph), &mut scratch),
            instance.advance(GlyphId(glyph))
        );
    }
}

#[test]
fn adr0049_i2_cache_owns_one_instance() {
    let first = font_with_hvar(500, true);
    let second = font_with_hvar(700, true);
    let first = Font::new(&first, 0).unwrap();
    let second = Font::new(&second, 0).unwrap();
    let default = Location::default_ref();
    let varied = Location::from_design(&first, &[1.0]);
    let mut scratch = sofel_font::GlyphScratch::default();
    let mut first_default = AdvanceCache::new(first.instance(default));
    let mut first_varied = AdvanceCache::new(first.instance(&varied));
    let mut second_varied = AdvanceCache::new(second.instance(&varied));
    assert_eq!(
        first_default.advance_with_scratch(GlyphId(0), &mut scratch),
        500
    );
    assert_eq!(
        first_varied.advance_with_scratch(GlyphId(0), &mut scratch),
        521
    );
    assert_eq!(
        second_varied.advance_with_scratch(GlyphId(0), &mut scratch),
        721
    );
}

#[test]
#[allow(clippy::indexing_slicing)] // The synthetic sfnt directory and table offsets are fixed here.
fn adr0049_i3_hvar_vvar_single_table_view_preserves_values_and_fallbacks() {
    let change_offset = |bytes: &mut [u8], tag: &[u8; 4], field: usize, value: u32| {
        let count = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
        let record = (0..count)
            .map(|i| 12 + i * 16)
            .find(|&i| &bytes[i..i + 4] == tag)
            .unwrap();
        let start = u32::from_be_bytes(bytes[record + 8..record + 12].try_into().unwrap()) as usize;
        bytes[start + field..start + field + 4].copy_from_slice(&value.to_be_bytes());
    };
    let mut scratch = sofel_font::GlyphScratch::default();
    let hvar = font_with_hvar(500, true);
    let font = Font::new(&hvar, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(
        font.default_instance()
            .advance_with_scratch(GlyphId(0), &mut scratch),
        500
    );
    assert_eq!(
        font.instance(&max)
            .advance_with_scratch(GlyphId(0), &mut scratch),
        521
    );
    let mut bad_map = hvar.clone();
    change_offset(&mut bad_map, b"HVAR", 8, u32::MAX);
    let font = Font::new(&bad_map, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(
        font.instance(&max)
            .advance_with_scratch(GlyphId(0), &mut scratch),
        500
    );
    let mut bad_store = hvar;
    change_offset(&mut bad_store, b"HVAR", 4, 0);
    let font = Font::new(&bad_store, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(
        font.instance(&max)
            .advance_with_scratch(GlyphId(0), &mut scratch),
        500
    );

    let vvar = font_with_vvar();
    let font = Font::new(&vvar, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(
        font.default_instance()
            .v_advance_with_scratch(GlyphId(0), &mut scratch),
        -500
    );
    assert_eq!(
        font.instance(&max)
            .v_advance_with_scratch(GlyphId(0), &mut scratch),
        -521
    );
    let mut bad_map = vvar.clone();
    change_offset(&mut bad_map, b"VVAR", 8, u32::MAX);
    let font = Font::new(&bad_map, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(
        font.instance(&max)
            .v_advance_with_scratch(GlyphId(0), &mut scratch),
        -500
    );
    let mut bad_store = vvar;
    change_offset(&mut bad_store, b"VVAR", 4, 0);
    let font = Font::new(&bad_store, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(
        font.instance(&max)
            .v_advance_with_scratch(GlyphId(0), &mut scratch),
        -500
    );
}

fn font_with_metric_mvar(default_region: bool, tag: &[u8; 4], delta: i16) -> Vec<u8> {
    let peak = if default_region { 0 } else { 16384 };
    let store = Buf::new()
        .u16(1)
        .u32(12)
        .u16(1)
        .u32(22)
        .u16(1)
        .u16(1)
        .i16(0)
        .i16(peak)
        .i16(peak)
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(0)
        .i16(delta)
        .done();
    let mvar = Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(8)
        .u16(1)
        .u16(20)
        .bytes(tag)
        .u16(0)
        .u16(0)
        .bytes(&store)
        .done();
    let mut tables = sample_tables_with_glyf();
    tables.push((b"vhea", build::hhea(1)));
    tables.push((
        b"post",
        Buf::new()
            .u32(0x0003_0000)
            .i32(0)
            .i16(-100)
            .i16(20)
            .bytes(&[0; 20])
            .done(),
    ));
    tables.push((b"fvar", fvar_one_axis()));
    tables.push((b"MVAR", mvar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[test]
fn i03_freetype_mvar_does_not_create_metrics_without_outline() {
    let bytes = font_with_metric_mvar(false, b"hasc", 21);
    let mut tables = sample_tables();
    let mvar_font = Font::new(&bytes, 0).unwrap();
    let mvar = mvar_font
        .table(sofel_font::read::Tag::new(b"MVAR"))
        .unwrap();
    tables.push((b"MVAR", mvar.to_vec()));
    tables.push((b"fvar", fvar_one_axis()));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_normalized_2_14(&font, &[8192]);
    assert_eq!(font.instance(&location).ft_face_metrics().ascender, 0);
}

#[test]
fn i03_hvar_advance_uses_implicit_map_and_harfbuzz_roundf() {
    let bytes = font_with_hvar(500, true);
    let font = Font::new(&bytes, 0).unwrap();
    let default = font.default_instance();
    assert_eq!(default.advance(GlyphId(0)), 500);
    assert_eq!(default.advance(GlyphId(1)), 501);
    let half = Location::from_design(&font, &[0.5]);
    let instance = font.instance(&half);
    assert_eq!(
        instance.item_delta::<HbF32>(StoreKind::Hvar, 0, 0),
        Ok(10.5)
    );
    assert_eq!(instance.advance(GlyphId(0)), 511);
    assert_eq!(instance.advance(GlyphId(1)), 486);
    let max = Location::from_design(&font, &[1.0]);
    let instance = font.instance(&max);
    assert_eq!(
        instance.item_delta::<HbF32>(StoreKind::Hvar, 0, 0),
        Ok(21.0)
    );
    assert_eq!(instance.advance(GlyphId(0)), 521);
    assert_eq!(instance.advance(GlyphId(1)), 470);
}

#[test]
fn i03_hvar_advance_retains_unsigned_range_above_u16() {
    let bytes = font_with_hvar(u16::MAX, true);
    let font = Font::new(&bytes, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    let value: u32 = font.instance(&max).advance(GlyphId(0));
    assert_eq!(value, 65_556);
}

#[test]
fn adr0027_i07_freetype_phantom_metrics_use_hvar_and_vmtx() {
    let bytes = font_with_hvar(500, true);
    let font = Font::new(&bytes, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(font.default_instance().ft_h_advance(GlyphId(0)), Some(500));
    assert_eq!(font.instance(&max).ft_h_advance(GlyphId(0)), Some(521));

    let bytes = font_with_vvar();
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        font.default_instance().ft_top_side_bearing(GlyphId(0), 123),
        Some(0)
    );
}

#[test]
fn i03_hvar_does_not_adjust_missing_horizontal_metrics() {
    let bytes = font_with_hvar(500, false);
    let font = Font::new(&bytes, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(font.instance(&max).advance(GlyphId(0)), 500);
}

#[test]
fn i03_vvar_advance_uses_implicit_map_and_negative_harfbuzz_result() {
    let bytes = font_with_vvar();
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.default_instance().v_advance(GlyphId(0)), -500);
    let half = Location::from_design(&font, &[0.5]);
    assert_eq!(font.instance(&half).v_advance(GlyphId(0)), -511);
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(font.instance(&max).v_advance(GlyphId(0)), -521);
    assert_eq!(font.default_instance().ft_v_advance(GlyphId(0)), Some(500));
    assert_eq!(font.instance(&max).ft_v_advance(GlyphId(0)), Some(521));
}

#[test]
fn i03_vorg_uses_vvar_origin_map_before_scaling() {
    let bytes = font_with_vvar();
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        font.default_instance().v_origin(GlyphId(0), |_| None),
        (250, 700)
    );
    let half = Location::from_design(&font, &[0.5]);
    assert_eq!(
        font.instance(&half).v_origin(GlyphId(0), |_| None),
        (250, 711)
    );
}

#[test]
fn i03_mvar_adds_float_delta_before_metric_scaling() {
    let bytes = font_with_metric_mvar(false, b"hasc", 21);
    let font = Font::new(&bytes, 0).unwrap();
    let tag = sofel_font::MetricsTag::HorizontalAscender;
    assert_eq!(font.default_instance().metrics_position(tag), Some(800));
    let half = Location::from_design(&font, &[0.5]);
    assert_eq!(font.instance(&half).metrics_position(tag), Some(811));
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(font.instance(&max).metrics_position(tag), Some(821));
    assert_eq!(font.instance(&max).h_extents().ascender, 821);
    assert_eq!(
        font.instance(&max)
            .metrics_position_with_fallback(tag, |_| None),
        821
    );
}

#[test]
fn i03_mvar_static_default_region_still_applies() {
    let bytes = font_with_metric_mvar(true, b"hasc", 21);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        font.default_instance()
            .metrics_position(sofel_font::MetricsTag::HorizontalAscender),
        Some(821)
    );
}

#[test]
fn i03_mvar_vertical_extents_follow_the_horizontal_scale() {
    let bytes = font_with_metric_mvar(false, b"vasc", 21);
    let font = Font::new(&bytes, 0).unwrap();
    let half = Location::from_design(&font, &[0.5]);
    let tag = sofel_font::MetricsTag::VerticalAscender;
    assert_eq!(font.instance(&half).metrics_position(tag), Some(811));
    assert_eq!(font.instance(&half).v_extents().ascender, 811);
}

#[test]
fn i03_mvar_zero_underline_size_uses_the_fallback() {
    let bytes = font_with_metric_mvar(false, b"unds", -20);
    let font = Font::new(&bytes, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    let instance = font.instance(&max);
    let tag = sofel_font::MetricsTag::UnderlineSize;
    assert_eq!(instance.metrics_position(tag), Some(0));
    assert_eq!(instance.metrics_position_with_fallback(tag, |_| None), 55);
}

#[test]
fn i03_freetype_mvar_adjusts_derived_face_height() {
    let bytes = font_with_metric_mvar(false, b"hasc", 21);
    let font = Font::new(&bytes, 0).unwrap();
    let original = font.default_instance().ft_face_metrics();
    let max = Location::from_design(&font, &[1.0]);
    let varied = font.instance(&max).ft_face_metrics();
    assert_eq!(
        i32::from(varied.ascender),
        i32::from(original.ascender) + 21
    );
    assert_eq!(i32::from(varied.height), i32::from(original.height) + 21);
}

#[test]
fn i03_freetype_mvar_recomputes_underline_center() {
    let bytes = font_with_metric_mvar(false, b"unds", -20);
    let font = Font::new(&bytes, 0).unwrap();
    let max = Location::from_design(&font, &[1.0]);
    let varied = font.instance(&max).ft_face_metrics();
    assert_eq!(varied.underline_thickness, 0);
    assert_eq!(varied.underline_position, -100);
}

#[test]
fn i03_default_instance_keeps_existing_metric_values() {
    let bytes = sfnt(&sample_tables_with_glyf());
    let font = Font::new(&bytes, 0).unwrap();
    let instance = font.default_instance();
    assert_eq!(
        instance.advance(GlyphId(0)),
        font.default_instance().advance(GlyphId(0))
    );
    assert_eq!(instance.h_extents(), font.default_instance().h_extents());
    assert_eq!(
        instance.v_advance(GlyphId(0)),
        font.default_instance().v_advance(GlyphId(0))
    );
    assert_eq!(
        instance.ft_left_side_bearing(GlyphId(0)),
        font.default_instance().ft_left_side_bearing(GlyphId(0))
    );
}

fn fvar_one_named() -> Vec<u8> {
    let mut fvar = fvar_one_axis();
    *fvar.get_mut(13).unwrap() = 1;
    fvar.extend_from_slice(&[1, 1, 0, 0]);
    fvar.extend_from_slice(&0x0000_c000i32.to_be_bytes());
    fvar
}

fn fvar_one_named_with_psid() -> Vec<u8> {
    let mut fvar = fvar_one_named();
    *fvar.get_mut(15).unwrap() = 10;
    fvar.extend_from_slice(&258u16.to_be_bytes());
    fvar
}

fn font_with_mvar() -> Vec<u8> {
    sfnt(&mvar_tables(0))
}

fn mvar_tables(peak: u8) -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let store = [
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0, peak, 0, 16, 0, 1, 0, 1, 0, 1,
        0, 0, 0, 7,
    ];
    let mut mvar = vec![0, 1, 0, 0, 0, 0, 0, 8, 0, 0, 0, 12];
    mvar.extend_from_slice(&store);
    let mut tables = sample_tables();
    tables.push((b"MVAR", mvar));
    tables.push((b"fvar", fvar_one_axis()));
    tables.sort_by_key(|(tag, _)| **tag);
    tables
}

fn font_with_avar() -> Vec<u8> {
    let mut tables = sample_tables();
    tables.push((b"fvar", fvar_one_axis()));
    // -1 -> -1, 0 -> 0, 1/2 -> 1/4, 1 -> 1.
    let mut avar = vec![0, 1, 0, 0, 0, 0, 0, 1, 0, 4];
    for (from, to) in [(-16384i16, -16384i16), (0, 0), (8192, 4096), (16384, 16384)] {
        avar.extend_from_slice(&from.to_be_bytes());
        avar.extend_from_slice(&to.to_be_bytes());
    }
    tables.push((b"avar", avar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

fn font_with_avar2() -> Vec<u8> {
    let mut tables = sample_tables();
    tables.push((b"fvar", fvar_one_axis()));
    // Version 2, one empty segment map, no index map, store at byte 18.
    let mut avar = vec![0, 2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 18];
    avar.extend_from_slice(&[
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 1, 0, 0,
        0x20, 0,
    ]);
    tables.push((b"avar", avar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

fn font_with_avar2_map() -> Vec<u8> {
    let mut tables = sample_tables();
    tables.push((b"fvar", fvar_one_axis()));
    // Axis 0 maps to item 1; item 0 has a zero delta.
    let mut avar = vec![0, 2, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 18, 0, 0, 0, 23];
    avar.extend_from_slice(&[0, 0, 0, 1, 1]);
    avar.extend_from_slice(&[
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 1, 0, 0,
        0, 0, 0x20, 0,
    ]);
    tables.push((b"avar", avar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[test]
fn adr0030_i3_source_identity_uses_target_regions_for_distinct_collection_faces() {
    let bytes = build::ttc(false, &[mvar_tables(8), mvar_tables(16)]);
    let first = Font::new(&bytes, 0).unwrap();
    let second = Font::new(&bytes, 1).unwrap();
    let location = Location::from_normalized_2_14(&first, &[4]);
    assert_eq!(
        first
            .instance(&location)
            .item_delta::<HbF32>(StoreKind::Mvar, 0, 0),
        Ok(3.5)
    );
    assert_eq!(
        second
            .instance(&location)
            .item_delta::<HbF32>(StoreKind::Mvar, 0, 0),
        Ok(1.75)
    );
    assert_eq!(
        second
            .instance(&location)
            .item_delta::<Ft>(StoreKind::Mvar, 0, 0),
        Ok(2)
    );
}

#[test]
fn adr0030_i3_location_borrow_outlives_font_handle() {
    let bytes = font_with_mvar();
    let location = {
        let font = Font::new(&bytes, 0).unwrap();
        Location::from_normalized_2_14(&font, &[4])
    };
    let reopened = Font::new(&bytes, 0).unwrap();
    assert_eq!(
        reopened.instance(&location).location().coords_normalized(),
        &[4]
    );
}

#[test]
fn adr0030_i2_cached_and_copied_font_use_equal_deltas() {
    let mut bytes = font_with_mvar();
    let mvar = bytes
        .windows(4)
        .position(|window| window == b"MVAR")
        .unwrap();
    let table_offset =
        u32::from_be_bytes(bytes.get(mvar + 8..mvar + 12).unwrap().try_into().unwrap()) as usize;
    bytes
        .get_mut(table_offset + 12 + 18..table_offset + 12 + 20)
        .unwrap()
        .copy_from_slice(&8i16.to_be_bytes());
    let original = Font::new(&bytes, 0).unwrap();
    let location = Location::from_normalized_2_14(&original, &[4]);
    assert_eq!(location.ft_design_coords(), &[Fixed(16)]);
    let copy = bytes.clone();
    let other = Font::new(&copy, 0).unwrap();
    let cached = original.instance(&location);
    let live = other.instance(&location);
    assert_eq!(cached.item_delta::<HbF32>(StoreKind::Mvar, 0, 0), Ok(3.5));
    assert_eq!(
        cached.item_delta::<HbF32>(StoreKind::Mvar, 0, 0),
        live.item_delta::<HbF32>(StoreKind::Mvar, 0, 0)
    );
    assert_eq!(
        cached.item_delta::<Ft>(StoreKind::Mvar, 0, 0),
        live.item_delta::<Ft>(StoreKind::Mvar, 0, 0)
    );
}

#[test]
fn adr0030_i3_location_from_another_font_uses_the_target_regions() {
    let source_bytes = sfnt(&mvar_tables(4));
    let source = Font::new(&source_bytes, 0).unwrap();
    let mut seed = 29u32;
    for _ in 0..1000 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [a, b, c, _] = seed.to_be_bytes();
        let target_bytes = sfnt(&mvar_tables(1 + a % 16));
        let target = Font::new(&target_bytes, 0).unwrap();
        // The region ends at 16 in 2.14. Include fractional 16.16
        // coordinates between the 2.14 values, as well as the limits.
        let coordinate = match b % 5 {
            0 => -65536,
            1 => 0,
            2 => 65536,
            _ => i32::from(c % 65),
        };
        let coords = [Fixed(coordinate)];
        let foreign = Location::from_normalized_16_16(&source, &coords);
        let local = Location::from_normalized_16_16(&target, &coords);
        let live = target.instance(&foreign);
        let cached = target.instance(&local);
        assert_eq!(
            live.item_delta::<HbF32>(StoreKind::Mvar, 0, 0)
                .unwrap()
                .to_bits(),
            cached
                .item_delta::<HbF32>(StoreKind::Mvar, 0, 0)
                .unwrap()
                .to_bits()
        );
        assert_eq!(
            live.item_delta::<HbF64>(StoreKind::Mvar, 0, 0)
                .unwrap()
                .to_bits(),
            cached
                .item_delta::<HbF64>(StoreKind::Mvar, 0, 0)
                .unwrap()
                .to_bits()
        );
        assert_eq!(
            live.item_delta::<Ft>(StoreKind::Mvar, 0, 0),
            cached.item_delta::<Ft>(StoreKind::Mvar, 0, 0)
        );
    }
}

#[test]
fn i05_invalid_ft_normalized_location_precedes_store_lookup() {
    let bytes = font_with_mvar();
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_normalized_2_14(&font, &[0x4001]);
    let instance = font.instance(&location);
    assert_eq!(location.ft_error(), Some(FtLocationError::InvalidArgument));
    assert_eq!(
        instance.item_delta::<Ft>(StoreKind::Hvar, 0, 0),
        Err(VarError::FtLocation(FtLocationError::InvalidArgument))
    );
    assert_eq!(instance.item_delta::<HbF32>(StoreKind::Hvar, 0, 0), Ok(0.0));
}

#[test]
fn i04_normalized_16_16_rounds_hb_coordinate() {
    let bytes = font_with_mvar();
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_normalized_16_16(&font, &[Fixed(2)]);
    assert_eq!(location.coords_normalized(), &[1]);
    assert_eq!(location.ft_coords(), &[Fixed(2)]);
    assert_eq!(location.ft_design_coords(), &[Fixed(2)]);
    let invalid = Location::from_normalized_16_16(&font, &[Fixed(0x10001)]);
    assert_eq!(invalid.ft_error(), Some(FtLocationError::InvalidArgument));
}

#[test]
fn i04_design_coordinate_normalizes_in_both_precisions() {
    let bytes = font_with_mvar();
    let font = Font::new(&bytes, 0).unwrap();
    let middle = Location::from_design(&font, &[0.5]);
    assert_eq!(middle.coords_normalized(), &[8192]);
    assert_eq!(middle.coords_design(), &[0.5]);
    assert_eq!(middle.ft_coords(), &[Fixed(32768)]);
    assert_eq!(middle.ft_design_coords(), &[Fixed(32768)]);
    let outside = Location::from_design(&font, &[2.0]);
    assert_eq!(outside.coords_normalized(), &[16384]);
    assert_eq!(outside.ft_coords(), &[Fixed(65536)]);
}

#[test]
fn i04_design_avar1_maps_both_precisions() {
    let bytes = font_with_avar();
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_design(&font, &[0.5]);
    assert_eq!(location.coords_normalized(), &[4096]);
    assert_eq!(location.ft_coords(), &[Fixed(16384)]);
    assert_eq!(location.ft_design_coords(), &[Fixed(32768)]);
}

#[test]
fn i04_named_location_then_later_variation_wins() {
    let mut tables = sample_tables();
    tables.push((b"fvar", fvar_one_named()));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let named = Location::named_instance(&font, 0);
    assert_eq!(named.coords_design(), &[0.75]);
    let named_instance = font.instance(&named);
    assert_eq!(named_instance.coords_design(), &[0.75]);
    assert_eq!(
        named_instance.coords_normalized(),
        named.coords_normalized()
    );
    assert_eq!(named_instance.ft_coords(), named.ft_coords());
    assert_eq!(named_instance.ft_design_coords(), named.ft_design_coords());
    assert_eq!(named.named_instance_index(), Some(0));
    assert!(!named.ft_default());
    let variations = [
        Variation {
            tag: sofel_font::read::Tag::new(b"wght"),
            value: 0.5,
        },
        Variation {
            tag: sofel_font::read::Tag::new(b"wght"),
            value: 0.25,
        },
    ];
    let overridden = Location::new(&font, Some(0), &variations);
    assert_eq!(overridden.coords_design(), &[0.25]);
    assert_eq!(overridden.ft_design_coords(), &[Fixed(16384)]);
    assert_eq!(overridden.named_instance_index(), Some(0));
    let first_missing = u16::try_from(font.ft_mm_var().unwrap().named_styles().count()).unwrap();
    let missing = Location::named_instance(&font, first_missing);
    assert_eq!(missing.coords_design(), &[0.0]);
    assert_eq!(missing.ft_error(), Some(FtLocationError::InvalidArgument));
}

#[test]
fn axis_and_named_instance_queries_use_fvar_records() {
    let mut tables = sample_tables();
    tables.push((b"fvar", fvar_one_named()));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let axes: Vec<_> = font.var_axes().collect();
    assert_eq!(axes.len(), 1);
    assert_eq!(axes.first().map(|a| a.index), Some(0));
    assert_eq!(
        axes.first().map(|a| a.tag),
        Some(sofel_font::read::Tag::new(b"wght"))
    );
    assert_eq!(
        axes.first().map(|a| (a.min, a.default, a.max)),
        Some((0.0, 0.0, 1.0))
    );
    assert_eq!(axes.first().map(|a| a.name_id), Some(256));
    assert_eq!(axes.first().map(|a| a.hidden), Some(false));
    assert_eq!(
        font.find_var_axis(sofel_font::read::Tag::new(b"wght")),
        axes.first().copied()
    );
    assert_eq!(
        font.find_var_axis(sofel_font::read::Tag::new(b"xxxx")),
        None
    );
    let instances: Vec<_> = font.named_instances().collect();
    assert_eq!(instances.len(), 1);
    assert_eq!(instances.first().map(|n| n.subfamily_name_id), Some(257));
    assert_eq!(instances.first().map(|n| n.postscript_name_id), Some(None));
    assert_eq!(
        instances
            .first()
            .map(|n| n.design_coords().collect::<Vec<_>>()),
        Some(vec![0.75])
    );
}

#[test]
fn variable_queries_on_static_font_are_empty() {
    let bytes = sfnt(&sample_tables());
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.var_axes().count(), 0);
    assert_eq!(font.named_instances().count(), 0);
    assert_eq!(
        font.find_var_axis(sofel_font::read::Tag::new(b"wght")),
        None
    );
    assert!(font.ft_mm_var().is_none());
    assert_eq!(font.ft_default_named_instance(), None);
}

#[test]
fn freetype_mm_var_synthesizes_missing_default_named_style() {
    let subfamily = utf16be("Regular");
    let postscript = utf16be("Demo-Regular");
    let names = name(
        0,
        &[(3, 1, 0x409, 2, &subfamily), (3, 1, 0x409, 6, &postscript)],
        &[],
    );
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_named()));
    tables.push((b"name", names));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let mm = font.ft_mm_var().unwrap();
    assert_eq!(mm.axes().count(), 1);
    assert_eq!(mm.named_styles().count(), 2);
    let original = mm.named_styles().next().unwrap();
    assert_eq!((original.strid, original.psid), (257, 0xFFFF));
    assert_eq!(
        original.design_coords().collect::<Vec<_>>(),
        vec![Fixed(0xC000)]
    );
    let synthesized = mm.named_styles().nth(1).unwrap();
    assert_eq!((synthesized.strid, synthesized.psid), (2, 6));
    assert_eq!(
        synthesized.design_coords().collect::<Vec<_>>(),
        vec![Fixed(0)]
    );
    assert_eq!(mm.default_named_instance(), Some(2));
    assert_eq!(font.ft_default_named_instance(), Some(2));
    let default = Location::named_instance(&font, 1);
    assert_eq!(default.coords_design(), &[0.0]);
    assert_eq!(default.ft_error(), None);
    assert!(!default.ft_default());
}

#[test]
fn adr0036_i1_missing_default_counts_tail_without_names() {
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_named()));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.ft_mm_var().unwrap().named_styles().count(), 2);

    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_axis()));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.ft_mm_var().unwrap().named_styles().count(), 1);
}

#[test]
fn adr0036_i2_missing_names_leave_zero_tail() {
    let mut fvar = fvar_one_named();
    fvar.get_mut(24..28)
        .unwrap()
        .copy_from_slice(&0x4000i32.to_be_bytes());
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let tail = font.ft_mm_var().unwrap().named_styles().nth(1).unwrap();
    assert_eq!((tail.strid, tail.psid), (0, 0));
    assert_eq!(tail.design_coords().collect::<Vec<_>>(), vec![Fixed(0)]);
    let location = Location::named_instance(&font, 1);
    assert_eq!(location.ft_error(), None);
    assert_eq!(location.ft_design_coords(), &[Fixed(0)]);
    assert_eq!(location.coords_design(), &[0.25]);
    let weight = Variation::parse("wght=0.5").unwrap();
    let overridden = Location::new(&font, Some(1), &[weight]);
    assert_eq!(overridden.ft_design_coords(), &[Fixed(32768)]);
    assert_eq!(overridden.coords_design(), &[0.5]);
}

#[test]
fn adr0036_i2_zero_length_and_unsupported_platform_leave_zero_tail() {
    for names in [
        vec![(3, 1, 0x409, 2, &[][..]), (3, 1, 0x409, 6, &[][..])],
        vec![
            (0, 1, 0x409, 2, &b"Regular"[..]),
            (0, 1, 0x409, 6, &b"Demo"[..]),
        ],
    ] {
        let mut tables = sample_tables_with_glyf();
        tables.push((b"fvar", fvar_one_named()));
        tables.push((b"name", name(0, &names, &[])));
        tables.sort_by_key(|(tag, _)| **tag);
        let bytes = sfnt(&tables);
        let font = Font::new(&bytes, 0).unwrap();
        let tail = font.ft_mm_var().unwrap().named_styles().nth(1).unwrap();
        assert_eq!((tail.strid, tail.psid), (0, 0));
        assert_eq!(tail.design_coords().collect::<Vec<_>>(), vec![Fixed(0)]);
    }
}

#[test]
fn adr0036_i3_default_named_instance_uses_one_based_tail() {
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_named()));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.ft_default_named_instance(), Some(2));

    let mut fvar = fvar_one_named();
    fvar.get_mut(40..44)
        .unwrap()
        .copy_from_slice(&0i32.to_be_bytes());
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.ft_default_named_instance(), Some(1));
}

#[test]
fn adr0036_i2_named_default_uses_name_ids() {
    let subfamily = utf16be("Regular");
    let typographic = utf16be("Text");
    let postscript = utf16be("Demo-Regular");
    let names = name(
        0,
        &[
            (3, 1, 0x409, 2, &subfamily),
            (3, 1, 0x409, 6, &postscript),
            (3, 1, 0x409, 17, &typographic),
        ],
        &[],
    );
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_named()));
    tables.push((b"name", names));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let tail = font.ft_mm_var().unwrap().named_styles().nth(1).unwrap();
    assert_eq!((tail.strid, tail.psid), (17, 6));
    assert_eq!(tail.design_coords().collect::<Vec<_>>(), vec![Fixed(0)]);
}

#[test]
fn freetype_mm_var_uses_existing_default_named_style() {
    let mut fvar = fvar_one_named();
    fvar.get_mut(40..44)
        .unwrap()
        .copy_from_slice(&0i32.to_be_bytes());
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let mm = font.ft_mm_var().unwrap();
    assert_eq!(mm.named_styles().count(), 1);
    assert_eq!(mm.default_named_instance(), Some(1));
}

#[test]
fn freetype_mm_var_requires_exact_fvar_version() {
    let mut fvar = fvar_one_axis();
    *fvar.get_mut(3).unwrap() = 1;
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.var_axes().count(), 1);
    assert!(font.ft_mm_var().is_none());
}

#[test]
fn freetype_mm_var_rejects_zero_axes_and_nonstandard_instance_size() {
    let mut zero_axes = fvar_one_axis();
    zero_axes
        .get_mut(8..10)
        .unwrap()
        .copy_from_slice(&0u16.to_be_bytes());
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", zero_axes));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert!(font.ft_mm_var().is_none());

    let mut nonstandard = fvar_one_named();
    nonstandard
        .get_mut(14..16)
        .unwrap()
        .copy_from_slice(&9u16.to_be_bytes());
    nonstandard.push(0);
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", nonstandard));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    assert_eq!(font.named_instances().count(), 1);
    assert!(font.ft_mm_var().is_none());
}

#[test]
fn freetype_mm_var_collapses_invalid_axis_range_while_harfbuzz_orders_it() {
    let mut fvar = fvar_one_axis();
    for (at, value) in [(20, 0x10000i32), (24, 0x8000), (28, 0)] {
        fvar.get_mut(at..at + 4)
            .unwrap()
            .copy_from_slice(&value.to_be_bytes());
    }
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let hb = font.var_axes().next().unwrap();
    assert_eq!((hb.min, hb.default, hb.max), (0.5, 0.5, 0.5));
    let ft = font.ft_mm_var().unwrap().axes().next().unwrap();
    assert_eq!(
        (ft.min, ft.default, ft.max),
        (Fixed(0x8000), Fixed(0x8000), Fixed(0x8000))
    );
    assert_eq!(ft.flags, 0);
}

#[test]
fn postscript_name_uses_named_psid_or_variation_axis_values() {
    let family = utf16be("Demo");
    let subfamily = utf16be("Semibold");
    let base_ps = utf16be("Demo-Regular");
    let named_ps = utf16be("Demo-Semibold");
    let names = name(
        0,
        &[
            (3, 1, 0x409, 6, &base_ps),
            (3, 1, 0x409, 25, &family),
            (3, 1, 0x409, 257, &subfamily),
            (3, 1, 0x409, 258, &named_ps),
        ],
        &[],
    );
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_named_with_psid()));
    tables.push((b"name", names));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let ps = |location: &Location<'_>| {
        let mut out = [0u8; 128];
        let len = font.instance(location).postscript_name(&mut out).unwrap();
        String::from_utf8(out.get(..len).unwrap().to_vec()).unwrap()
    };
    assert_eq!(ps(Location::default_ref()), "Demo-Regular");
    assert_eq!(ps(&Location::named_instance(&font, 0)), "Demo-Semibold");
    assert_eq!(ps(&Location::from_design(&font, &[0.5])), "Demo_.5wght");
}

#[test]
fn postscript_name_hashes_long_variation_name_as_freetype() {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 8, 0, 20, 0, 0, 0, 36];
    for index in 0..8u16 {
        let tag = format!("AX{index:02}");
        fvar.extend_from_slice(tag.as_bytes());
        for value in [0i32, 0, 65536] {
            fvar.extend_from_slice(&value.to_be_bytes());
        }
        fvar.extend_from_slice(&0u16.to_be_bytes());
        fvar.extend_from_slice(&(256 + index).to_be_bytes());
    }
    let prefix = utf16be(&"ABCDEFGHIJ".repeat(9));
    let subfamily = utf16be("Regular");
    let postscript = utf16be("Test-Regular");
    let names = name(
        0,
        &[
            (3, 1, 0x409, 2, &subfamily),
            (3, 1, 0x409, 6, &postscript),
            (3, 1, 0x409, 25, &prefix),
        ],
        &[],
    );
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"name", names));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_design(&font, &[1.0; 8]);
    let mut out = [0u8; 256];
    let len = font.instance(&location).postscript_name(&mut out).unwrap();
    assert_eq!(
        out.get(..len),
        Some(b"ABCDEFGHIJABCDEFGHIJABCDEFGHIJABCDEFGHIJABCDEFGHIJABCDEFGHIJABCDEFGHIJABCDEFGHIJABCDEFGHIJ-2601C9791E88535C01098898186549F1...".as_slice())
    );
}

#[test]
fn postscript_name_formats_fixed_fraction_as_freetype() {
    let mut fvar = fvar_one_axis();
    fvar.get_mut(28..32)
        .unwrap()
        .copy_from_slice(&21845i32.to_be_bytes());
    let prefix = utf16be("Demo");
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"name", name(0, &[(3, 1, 0x409, 25, &prefix)], &[])));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_normalized_16_16(&font, &[Fixed(65536)]);
    let mut out = [0u8; 128];
    let len = font.instance(&location).postscript_name(&mut out).unwrap();
    assert_eq!(out.get(..len), Some(b"Demo_.33333wght".as_slice()));
}

#[test]
fn i04_variation_parse_and_format_css_and_hb_forms() {
    let expected = Variation {
        tag: sofel_font::read::Tag::new(b"wght"),
        value: 500.0,
    };
    assert_eq!(Variation::parse("wght=500"), Some(expected));
    assert_eq!(Variation::parse("'wght' 500"), Some(expected));
    assert_eq!(expected.format(), "wght=500");
    assert_eq!(Variation::parse("wght"), None);
    assert_eq!(Variation::parse("'wgt' 500"), None);
    assert_eq!(
        Variation {
            value: 0.00001,
            ..expected
        }
        .format(),
        "wght=1e-05"
    );
    assert_eq!(
        Variation {
            value: 1_000_000.0,
            ..expected
        }
        .format(),
        "wght=1e+06"
    );
    assert_eq!(
        Variation {
            value: 1.234567,
            ..expected
        }
        .format(),
        "wght=1.23457"
    );
}

#[test]
fn i04_avar2_uses_pre_delta_coordinates() {
    let bytes = font_with_avar2();
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_design(&font, &[0.0]);
    assert_eq!(location.coords_normalized(), &[8192]);
    assert_eq!(location.ft_coords(), &[Fixed(32768)]);
}

#[test]
fn i04_avar2_uses_index_map_item() {
    let bytes = font_with_avar2_map();
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_design(&font, &[0.0]);
    assert_eq!(location.coords_normalized(), &[8192]);
    assert_eq!(location.ft_coords(), &[Fixed(32768)]);
}

#[test]
fn adr0030_i4_explicit_zero_enables_ft_region_evaluation() {
    let bytes = font_with_mvar();
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_normalized_2_14(&font, &[0]);
    let instance = font.instance(&location);
    assert_eq!(location.coords_normalized(), &[0]);
    assert_eq!(instance.item_delta::<Ft>(StoreKind::Mvar, 0, 0), Ok(7));
}

#[test]
fn adr0030_i4_static_default_keeps_hb_mvar_but_ft_unsupplied_is_zero() {
    let bytes = font_with_mvar();
    let font = Font::new(&bytes, 0).unwrap();
    let instance = font.default_instance();
    assert_eq!(instance.item_delta::<HbF32>(StoreKind::Mvar, 0, 0), Ok(7.0));
    assert_eq!(instance.item_delta::<Ft>(StoreKind::Mvar, 0, 0), Ok(0));
}

#[test]
fn adr0030_i3_foreign_faces_recompute_shared_gvar_scalars() {
    use sofel_font::var::gvar::{FtScratch, HbScratch, Point};

    let tables = |peak: u16| {
        let mut gvar = vec![
            0, 1, 0, 0, 0, 1, 0, 1, // version, one axis, one shared peak
            0, 0, 0, 24, 0, 1, 0, 0, // peak offset, one glyph, short offsets
            0, 0, 0, 26, 0, 0, 0, 7, // glyph data starts at 26, length 14
        ];
        gvar.extend(peak.to_be_bytes());
        gvar.extend([0, 1, 0, 8, 0, 6, 0, 0, 3, 10, 20, 30, 40, 0x83]);
        let mut tables = sample_tables_with_glyf();
        tables.push((b"fvar", fvar_one_axis()));
        tables.push((b"gvar", gvar));
        tables.sort_by_key(|(tag, _)| **tag);
        tables
    };
    let first = tables(0x2000);
    let second = tables(0x4000);
    let collection = build::ttc(false, &[first, second.clone()]);
    let separate = sfnt(&second);
    let source = Font::new(&collection, 0).unwrap();
    let location = Location::from_normalized_2_14(&source, &[0x2000]);
    for (font, expected) in [
        (&source, [10i16, 20, 30, 40]),
        (&Font::new(&collection, 1).unwrap(), [5, 10, 15, 20]),
        (&Font::new(&separate, 0).unwrap(), [5, 10, 15, 20]),
    ] {
        let instance = font.instance(&location);
        let mut hb = [Point::default(); 4];
        assert_eq!(
            instance.apply_gvar_hb(0, &mut hb, &mut HbScratch::default(), false, &mut 4),
            Ok(true)
        );
        assert_eq!(hb.map(|p| p.x), expected.map(f32::from));
        let mut ft = [Point::default(); 4];
        assert_eq!(
            instance.apply_gvar_ft(0, &mut ft, &mut FtScratch::default()),
            Ok(true)
        );
        assert_eq!(ft.map(|p| p.x), expected.map(|x| i32::from(x) << 16));
    }
}

fn adr0248_fvar_two_axes() -> Vec<u8> {
    let mut b = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(1)
        .u16(8);
    for (tag, min, def, max) in [
        (b"wght", 100 << 16, 400 << 16, 900 << 16),
        (b"wdth", 75 << 16, 100 << 16, 125 << 16),
    ] {
        b = b.tag(tag).i32(min).i32(def).i32(max).u16(0).u16(256);
    }
    b.u16(257).u16(0).i32(600 << 16).i32(110 << 16).done()
}

#[allow(clippy::arithmetic_side_effects, clippy::cast_sign_loss)]
fn adr0248_rich_store(delta_scale: i16) -> Vec<u8> {
    // 3 regions: axis0 positive, peak==0 (MVAR special case), and invalid for FT (start > peak).
    let header = 8 + 4 * 2;
    let region_list = 4 + 3 * 2 * 6;
    let data0_at = header + region_list;
    let data1_at = data0_at + 6 + 6 + 4;
    Buf::new()
        .u16(1)
        .u32(header as u32)
        .u16(2)
        .u32(data0_at as u32)
        .u32(data1_at as u32)
        // VarRegionList: axisCount=2, regionCount=3
        .u16(2)
        .u16(3)
        // Region 0: [(0, 0x4000, 0x4000), (0, 0x2000, 0x4000)]
        .i16(0)
        .i16(0x4000)
        .i16(0x4000)
        .i16(0)
        .i16(0x2000)
        .i16(0x4000)
        // Region 1: [(0, 0, 0), (0, 0, 0)] (all-zero peak: nonzero for supplied 0!)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        // Region 2: [(-1, 0x2000, 0x4000), (0, 0, 0)] (invalid FT start/end sign -> FT peak=0)
        .i16(-1)
        .i16(0x2000)
        .i16(0x4000)
        .i16(0)
        .i16(0)
        .i16(0)
        // ItemVariationData 0: 1 item, 3 regionIndices [0, 1, 2], 16-bit deltas
        .u16(1)
        .u16(3)
        .u16(3)
        .u16(0)
        .u16(1)
        .u16(2)
        .i16(20 * delta_scale)
        .i16(7 * delta_scale)
        .i16(11 * delta_scale)
        // ItemVariationData 1: 1 item, 1 regionIndex [0], 16-bit delta
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(0)
        .i16(15 * delta_scale)
        .done()
}

#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing
)]
fn adr0248_glyf_font(delta_scale: i16) -> Vec<u8> {
    let store = adr0248_rich_store(delta_scale);
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    let vvar = Buf::new()
        .u32(0x0001_0000)
        .u32(24)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    let mvar = Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(8)
        .u16(2)
        .u16(28)
        .tag(b"hasc")
        .u16(0)
        .u16(0)
        .tag(b"hdsc")
        .u16(1)
        .u16(0)
        .bytes(&store)
        .done();
    let gdef = Buf::new()
        .u32(0x0001_0003)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u32(16)
        .bytes(&store)
        .done();
    let mut base_horiz = simple_axis(b"latn", &[(*b"romn", 0)]);
    base_horiz.scripts.as_mut().unwrap()[0]
        .1
        .as_mut()
        .unwrap()
        .values
        .as_mut()
        .unwrap()
        .1[0] = Some(build::Coord::F3(
        10,
        Some(Buf::new().u16(0).u16(0).u16(0x8000).done()),
    ));
    let base = base11(Some(&base_horiz), None, Some(&store));
    // gvar with 2 shared tuples (axisCount=2) and 1 glyph with 2 tuples:
    // tuple 0 uses shared tuple 0; tuple 1 uses embedded peak + intermediate tuple.
    let gvar = Buf::new()
        .u32(0x0001_0000)
        .u16(2)
        .u16(2)
        .u32(24)
        .u16(1)
        .u16(0)
        .u32(32)
        .u16(0)
        .u16(26)
        // shared tuple 0: (0x4000, 0x2000)
        .i16(0x4000)
        .i16(0x2000)
        // shared tuple 1: (-0x4000, 0)
        .i16(-0x4000)
        .i16(0)
        // glyph 0: 2 tuples, data at 4 + 4 + 16 = 24
        .u16(2)
        .u16(24)
        // tuple 0: size=6, index=0 (shared 0, all points)
        .u16(6)
        .u16(0)
        // tuple 1: size=6, index=0xC000 (embedded peak + intermediate, all points)
        .u16(6)
        .u16(0xC000)
        .i16(0x2000)
        .i16(0x2000)
        .i16(0x1000)
        .i16(0x1000)
        .i16(0x4000)
        .i16(0x4000)
        // tuple 0 deltas
        .u8(3)
        .u8((10 * delta_scale) as u8)
        .u8((20 * delta_scale) as u8)
        .u8((30 * delta_scale) as u8)
        .u8((40 * delta_scale) as u8)
        .u8(0x83)
        // tuple 1 deltas
        .u8(3)
        .u8((4 * delta_scale) as u8)
        .u8((8 * delta_scale) as u8)
        .u8((12 * delta_scale) as u8)
        .u8((16 * delta_scale) as u8)
        .u8(0x83)
        .done();
    let mut tables = sample_tables_with_glyf();
    tables.push((b"BASE", base));
    tables.push((b"GDEF", gdef));
    tables.push((b"HVAR", hvar));
    tables.push((b"MVAR", mvar));
    tables.push((b"VVAR", vvar));
    tables.push((b"fvar", adr0248_fvar_two_axes()));
    tables.push((b"gvar", gvar));
    tables.push((b"vhea", build::hhea(1)));
    tables.push((b"vmtx", build::hmtx(&[(500, 0)], &[])));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

fn adr0248_cff2_font() -> Vec<u8> {
    let store = item_variation_store(
        2,
        &[
            vec![(0, 0x4000, 0x4000), (0, 0x2000, 0x4000)],
            vec![(0, 0, 0), (0, 0, 0)],
        ],
        &[vec![0, 1, 0]],
    );
    let table = cff2(&Cff2Spec {
        charstrings: vec![Vec::new()],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(store.clone()),
        ..Cff2Spec::default()
    });
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    otto_font(
        1,
        vec![
            (b"CFF2", table),
            (b"HVAR", hvar),
            (b"fvar", adr0248_fvar_two_axes()),
        ],
    )
}

#[test]
fn adr0248_i1_i2_unprepared_and_prepared_location_match_all_queries() {
    use sofel_font::var::gvar::{FtScratch, HbScratch, Point};

    let glyf_bytes = adr0248_glyf_font(1);
    let glyf_font = Font::new(&glyf_bytes, 0).unwrap();
    let cff2_bytes = adr0248_cff2_font();
    let cff2_font = Font::new(&cff2_bytes, 0).unwrap();
    let cff = sofel_font::Cff::new(&cff2_font).unwrap();
    let cff_store = cff.variation_store().unwrap();

    fn locations<'d>(font: &Font<'d>) -> Vec<Location<'d>> {
        vec![
            Location::new(
                font,
                None,
                &[
                    Variation {
                        tag: Tag::new(b"wght"),
                        value: 650.0,
                    },
                    Variation {
                        tag: Tag::new(b"wdth"),
                        value: 112.5,
                    },
                ],
            ),
            Location::named_instance(font, 0),
            Location::from_design(font, &[400.0, 100.0]),
            Location::from_normalized_16_16(font, &[Fixed(0), Fixed(0)]),
            Location::from_normalized_2_14(font, &[0x2000, 0x2000]),
            Location::from_normalized_2_14(font, &[0x4001, 0]),
        ]
    }

    for (unprepared, mut hvar_only, mut gvar_only, mut full) in locations(&glyf_font)
        .into_iter()
        .zip(locations(&glyf_font))
        .zip(locations(&glyf_font))
        .zip(locations(&glyf_font))
        .map(|(((a, b), c), d)| (a, b, c, d))
    {
        hvar_only.prepare_store(&glyf_font, StoreKind::Hvar);
        gvar_only.prepare_gvar(&glyf_font);
        full.prepare(&glyf_font);

        for loc in [&unprepared, &hvar_only, &gvar_only] {
            assert_eq!(loc.coords_normalized(), full.coords_normalized());
            assert_eq!(
                loc.coords_design()
                    .iter()
                    .map(|v| if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() })
                    .collect::<Vec<_>>(),
                full.coords_design()
                    .iter()
                    .map(|v| if v.is_nan() { 0x7fc0_0000 } else { v.to_bits() })
                    .collect::<Vec<_>>()
            );
            assert_eq!(loc.ft_coords(), full.ft_coords());
            assert_eq!(loc.ft_design_coords(), full.ft_design_coords());
            assert_eq!(loc.ft_error(), full.ft_error());
            assert_eq!(loc.hb_nonzero(), full.hb_nonzero());
            assert_eq!(loc.ft_default(), full.ft_default());

            let inst = glyf_font.instance(loc);
            let ref_inst = glyf_font.instance(&full);
            assert_eq!(inst.advance(GlyphId(0)), ref_inst.advance(GlyphId(0)));
            assert_eq!(
                inst.advance_with_scratch(GlyphId(0), &mut GlyphScratch::default()),
                ref_inst.advance_with_scratch(GlyphId(0), &mut GlyphScratch::default())
            );
            assert_eq!(inst.v_advance(GlyphId(0)), ref_inst.v_advance(GlyphId(0)));
            assert_eq!(
                inst.v_advance_with_scratch(GlyphId(0), &mut GlyphScratch::default()),
                ref_inst.v_advance_with_scratch(GlyphId(0), &mut GlyphScratch::default())
            );
            assert_eq!(
                inst.glyf_extents(GlyphId(0)),
                ref_inst.glyf_extents(GlyphId(0))
            );
            assert_eq!(
                inst.ft_h_advance(GlyphId(0)),
                ref_inst.ft_h_advance(GlyphId(0))
            );
            assert_eq!(
                inst.ft_h_advance_with_scratch(GlyphId(0), &mut FtAdvanceScratch::default()),
                ref_inst.ft_h_advance_with_scratch(GlyphId(0), &mut FtAdvanceScratch::default())
            );
            assert_eq!(
                inst.ft_v_advance_with_scratch(GlyphId(0), &mut FtAdvanceScratch::default()),
                ref_inst.ft_v_advance_with_scratch(GlyphId(0), &mut FtAdvanceScratch::default())
            );
            assert_eq!(inst.ft_face_metrics(), ref_inst.ft_face_metrics());
            assert_eq!(
                inst.metrics_variation(Tag::new(b"hasc")).to_bits(),
                ref_inst.metrics_variation(Tag::new(b"hasc")).to_bits()
            );
            assert_eq!(
                inst.baseline(
                    Tag::new(b"romn"),
                    sofel_font::Direction::Horizontal,
                    Tag::new(b"latn")
                ),
                ref_inst.baseline(
                    Tag::new(b"romn"),
                    sofel_font::Direction::Horizontal,
                    Tag::new(b"latn")
                )
            );
            for kind in [
                StoreKind::Hvar,
                StoreKind::Vvar,
                StoreKind::Mvar,
                StoreKind::Gdef,
                StoreKind::Base,
            ] {
                for outer in [0u16, 1] {
                    assert_eq!(
                        inst.item_delta::<HbF32>(kind, outer, 0).map(f32::to_bits),
                        ref_inst
                            .item_delta::<HbF32>(kind, outer, 0)
                            .map(f32::to_bits)
                    );
                    assert_eq!(
                        inst.item_delta::<HbF64>(kind, outer, 0).map(f64::to_bits),
                        ref_inst
                            .item_delta::<HbF64>(kind, outer, 0)
                            .map(f64::to_bits)
                    );
                    assert_eq!(
                        inst.item_delta::<Ft>(kind, outer, 0),
                        ref_inst.item_delta::<Ft>(kind, outer, 0)
                    );
                }
            }

            let mut hb = [Point::default(); 4];
            let mut ref_hb = [Point::default(); 4];
            let mut b1 = 16;
            let mut b2 = 16;
            assert_eq!(
                inst.apply_gvar_hb(0, &mut hb, &mut HbScratch::default(), false, &mut b1),
                ref_inst.apply_gvar_hb(0, &mut ref_hb, &mut HbScratch::default(), false, &mut b2)
            );
            assert_eq!(
                hb.map(|p| (p.x.to_bits(), p.y.to_bits())),
                ref_hb.map(|p| (p.x.to_bits(), p.y.to_bits()))
            );

            let mut ft = [Point::default(); 4];
            let mut ref_ft = [Point::default(); 4];
            assert_eq!(
                inst.apply_gvar_ft(0, &mut ft, &mut FtScratch::default()),
                ref_inst.apply_gvar_ft(0, &mut ref_ft, &mut FtScratch::default())
            );
            assert_eq!(ft, ref_ft);
        }
    }

    for (unprepared, mut full) in locations(&cff2_font).into_iter().zip(locations(&cff2_font)) {
        full.prepare(&cff2_font);
        let inst = cff2_font.instance(&unprepared);
        let ref_inst = cff2_font.instance(&full);
        assert_eq!(
            inst.blend_scalars::<HbF64>(0)
                .map(|b| b.iter().map(f32::to_bits).collect::<Vec<_>>()),
            ref_inst
                .blend_scalars::<HbF64>(0)
                .map(|b| b.iter().map(f32::to_bits).collect::<Vec<_>>())
        );
        assert_eq!(
            inst.blend_scalars::<Ft>(0)
                .map(|b| b.iter().collect::<Vec<_>>()),
            ref_inst
                .blend_scalars::<Ft>(0)
                .map(|b| b.iter().collect::<Vec<_>>())
        );
        assert_eq!(
            inst.cff2_hb_region_scalars(&cff_store)
                .iter()
                .map(|s| s.to_bits())
                .collect::<Vec<_>>(),
            ref_inst
                .cff2_hb_region_scalars(&cff_store)
                .iter()
                .map(|s| s.to_bits())
                .collect::<Vec<_>>()
        );
        let b1 = inst.ft_blend_weights(&cff);
        let b2 = ref_inst.ft_blend_weights(&cff);
        assert_eq!(b1.regions(0), b2.regions(0));
        for col in 0..3 {
            assert_eq!(b1.weight(0, col), b2.weight(0, col));
        }
    }

    // Static default boundary: HB MVAR peak==0 still applies while FT !supplied stays 0.
    let def_inst = glyf_font.default_instance();
    assert_eq!(def_inst.item_delta::<HbF32>(StoreKind::Mvar, 0, 0), Ok(7.0));
    assert_eq!(def_inst.item_delta::<Ft>(StoreKind::Mvar, 0, 0), Ok(0));
}

#[test]
fn adr0248_i4_foreign_font_and_idempotent_prepare() {
    let bytes_a = adr0248_glyf_font(1);
    let bytes_b = adr0248_glyf_font(3);
    let copy_a = bytes_a.clone();
    let font_a = Font::new(&bytes_a, 0).unwrap();
    let font_b = Font::new(&bytes_b, 0).unwrap();
    let font_copy = Font::new(&copy_a, 0).unwrap();

    let mut loc_a = Location::new(
        &font_a,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    // Preparing with foreign or copied fonts must not overwrite loc_a's source or populate wrong scalars.
    loc_a.prepare_store(&font_b, StoreKind::Hvar);
    loc_a.prepare_gvar(&font_b);
    loc_a.prepare(&font_copy);
    assert_eq!(
        font_a
            .instance(&loc_a)
            .item_delta::<HbF32>(StoreKind::Hvar, 0, 0),
        font_a
            .instance(&Location::new(
                &font_a,
                None,
                &[Variation {
                    tag: Tag::new(b"wght"),
                    value: 650.0,
                }],
            ))
            .item_delta::<HbF32>(StoreKind::Hvar, 0, 0)
    );

    // Prepare in different orders and repeatedly (idempotency).
    let mut loc_order_1 = loc_a.clone();
    loc_order_1.prepare_store(&font_a, StoreKind::Hvar);
    loc_order_1.prepare_store(&font_a, StoreKind::Hvar);
    loc_order_1.prepare_gvar(&font_a);
    loc_order_1.prepare_gvar(&font_a);
    loc_order_1.prepare(&font_a);
    loc_order_1.prepare(&font_a);

    let mut loc_order_2 = Location::new(
        &font_a,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    loc_order_2.prepare_gvar(&font_a);
    loc_order_2.prepare_store(&font_a, StoreKind::Mvar);
    loc_order_2.prepare(&font_a);

    for (f, name) in [
        (&font_a, "source"),
        (&font_copy, "copy"),
        (&font_b, "foreign"),
    ] {
        let i1 = f.instance(&loc_order_1);
        let i2 = f.instance(&loc_order_2);
        let i_raw = f.instance(&loc_a);
        assert_eq!(i1.advance(GlyphId(0)), i2.advance(GlyphId(0)), "{name}");
        assert_eq!(i1.advance(GlyphId(0)), i_raw.advance(GlyphId(0)), "{name}");
        assert_eq!(
            i1.item_delta::<Ft>(StoreKind::Mvar, 0, 0),
            i_raw.item_delta::<Ft>(StoreKind::Mvar, 0, 0),
            "{name}"
        );
        assert_eq!(
            i1.ft_h_advance(GlyphId(0)),
            i_raw.ft_h_advance(GlyphId(0)),
            "{name}"
        );
    }

    // Reusing GlyphScratch and FtAdvanceScratch across source, copied, and foreign fonts.
    let mut glyph_scratch = GlyphScratch::default();
    let mut ft_scratch = FtAdvanceScratch::default();
    let loc_zero = Location::from_normalized_2_14(&font_a, &[0, 0]);
    for f in [&font_a, &font_copy, &font_b] {
        for loc in [&loc_order_1, &loc_a, &loc_zero] {
            let inst = f.instance(loc);
            assert_eq!(
                inst.advance_with_scratch(GlyphId(0), &mut glyph_scratch),
                inst.advance(GlyphId(0))
            );
            assert_eq!(
                inst.v_advance_with_scratch(GlyphId(0), &mut glyph_scratch),
                inst.v_advance(GlyphId(0))
            );
            assert_eq!(
                inst.ft_h_advance_with_scratch(GlyphId(0), &mut ft_scratch),
                inst.ft_h_advance(GlyphId(0))
            );
            assert_eq!(
                inst.ft_v_advance_with_scratch(GlyphId(0), &mut ft_scratch),
                inst.ft_v_advance(GlyphId(0))
            );
        }
    }

    // Zero-axis font (!supplied) with prepare must remain safe and return zero deltas.
    let static_bytes = sfnt(&sample_tables_with_glyf());
    let static_font = Font::new(&static_bytes, 0).unwrap();
    let mut static_loc = Location::new(&static_font, None, &[]);
    static_loc.prepare(&static_font);
    assert_eq!(
        static_font
            .instance(&static_loc)
            .item_delta::<Ft>(StoreKind::Mvar, 0, 0),
        Ok(0)
    );
}

#[test]
fn adr0254_i1_i2_gvar_zero_alloc_matches_reference() {
    use sofel_font::var::gvar::{FtScratch, HbScratch, Point};

    // Multi-contour glyph with both shared all-points tuple and private sparse tuple.
    let tuple0_data = [0u8, 7, 10, 0, 10, 0, 10, 0, 10, 0, 0x87];
    let tuple1_data = [
        4u8, 3, 0, 2, 2, 2, // points 0, 2, 4, 6
        3, 5, 6, 7, 8, // x deltas
        3, 1, 2, 3, 4, // y deltas
    ];
    let data_offset = 14usize; // 4-byte header + 4-byte tuple0 + 6-byte tuple1
    let glyph_len = data_offset + tuple0_data.len() + tuple1_data.len();
    // 14 + 11 + 16 = 41 -> pad 1 byte to 42
    let gvar = Buf::new()
        .u32(0x0001_0000)
        .u16(1)
        .u16(1)
        .u32(24)
        .u16(1)
        .u16(0)
        .u32(26)
        .u16(0)
        .u16(u16::try_from(glyph_len.div_ceil(2)).unwrap())
        .i16(0x4000)
        .u16(2)
        .u16(u16::try_from(data_offset).unwrap())
        .u16(u16::try_from(tuple0_data.len()).unwrap())
        .u16(0x2000)
        .u16(u16::try_from(tuple1_data.len()).unwrap())
        .u16(0x8000 | 0x2000)
        .i16(0x4000)
        .bytes(&tuple0_data)
        .bytes(&tuple1_data)
        .u8(0)
        .done();
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_one_axis()));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let raw_loc = Location::from_normalized_16_16(&font, &[Fixed(0x8000)]);
    let mut prep_loc = raw_loc.clone();
    prep_loc.prepare(&font);

    let base_ft = [
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 100 << 16,
            y: 0,
            end: false,
        },
        Point {
            x: 100 << 16,
            y: 100 << 16,
            end: true,
        },
        Point {
            x: 200 << 16,
            y: 200 << 16,
            end: false,
        },
        Point {
            x: 300 << 16,
            y: 200 << 16,
            end: false,
        },
        Point {
            x: 300 << 16,
            y: 300 << 16,
            end: true,
        },
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 500 << 16,
            y: 0,
            end: false,
        },
    ];
    let base_hb = [
        Point {
            x: 0.0,
            y: 0.0,
            end: false,
        },
        Point {
            x: 100.0,
            y: 0.0,
            end: false,
        },
        Point {
            x: 100.0,
            y: 100.0,
            end: true,
        },
        Point {
            x: 200.0,
            y: 200.0,
            end: false,
        },
        Point {
            x: 300.0,
            y: 200.0,
            end: false,
        },
        Point {
            x: 300.0,
            y: 300.0,
            end: true,
        },
        Point {
            x: 0.0,
            y: 0.0,
            end: false,
        },
        Point {
            x: 500.0,
            y: 0.0,
            end: false,
        },
    ];

    let mut ft_scratch = FtScratch::default();
    let mut hb_scratch = HbScratch::default();
    let mut expected_ft = base_ft;
    assert_eq!(
        font.instance(&raw_loc)
            .apply_gvar_ft(0, &mut expected_ft, &mut FtScratch::default()),
        Ok(true)
    );
    let mut expected_hb = base_hb;
    let mut budget = 10_000;
    assert_eq!(
        font.instance(&raw_loc).apply_gvar_hb(
            0,
            &mut expected_hb,
            &mut HbScratch::default(),
            false,
            &mut budget
        ),
        Ok(true)
    );
    for _ in 0..4 {
        let mut got_ft = base_ft;
        assert_eq!(
            font.instance(&prep_loc)
                .apply_gvar_ft(0, &mut got_ft, &mut ft_scratch),
            Ok(true)
        );
        assert_eq!(got_ft, expected_ft);
        let mut got_hb = base_hb;
        let mut b = 10_000;
        assert_eq!(
            font.instance(&prep_loc)
                .apply_gvar_hb(0, &mut got_hb, &mut hb_scratch, false, &mut b),
            Ok(true)
        );
        assert_eq!(got_hb, expected_hb);
    }
}

#[test]
fn adr0254_i1_i2_var_tables_and_active_cols_advance_parity() {
    // Two-axis store with sparse active columns (region 0 active, region 1 zero) and outer > 0.
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(0)
        .u16(12)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .tag(b"wdth")
        .i32(75 << 16)
        .i32(100 << 16)
        .i32(125 << 16)
        .u16(0)
        .u16(256)
        .done();
    let regions = vec![
        vec![(0, 0x4000, 0x4000), (0, 0, 0)],
        vec![(0, 0, 0), (0, 0x4000, 0x4000)],
        vec![(0, 0x2000, 0x4000), (0, 0x2000, 0x4000)],
    ];
    let store = item_variation_store(2, &regions, &[vec![0, 1], vec![1, 2]]);
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"HVAR", hvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let foreign_font = Font::new(&bytes, 0).unwrap();

    let raw_loc = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    let mut prep_loc = raw_loc.clone();
    prep_loc.prepare(&font);
    let foreign_loc = Location::new(
        &foreign_font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );

    let mut scratch = GlyphScratch::default();
    let mut ft_scratch = FtAdvanceScratch::default();
    for g in 0..font.num_glyphs() {
        let gid = GlyphId(g);
        let a_raw = font.instance(&raw_loc).advance(gid);
        let a_prep = font.instance(&prep_loc).advance(gid);
        let a_scratch = font
            .instance(&prep_loc)
            .advance_with_scratch(gid, &mut scratch);
        let a_foreign = font.instance(&foreign_loc).advance(gid);
        assert_eq!(a_raw, a_prep);
        assert_eq!(a_raw, a_scratch);
        assert_eq!(a_raw, a_foreign);

        assert_eq!(
            font.instance(&raw_loc).ft_h_advance(gid),
            font.instance(&prep_loc)
                .ft_h_advance_with_scratch(gid, &mut ft_scratch)
        );
    }
}

#[test]
fn adr0405_i1_gvar_tuples_shared_all_and_zero_scalar_match_reference() {
    use sofel_font::var::gvar::{FtScratch, HbScratch, Point, apply_ft, apply_hb};
    use sofel_read::gvar::Gvar;

    // 1. Two-axis gvar: shared points, private points, all-points tuple, and zero-scalar tuple.
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(0)
        .u16(12)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .tag(b"wdth")
        .i32(75 << 16)
        .i32(100 << 16)
        .i32(125 << 16)
        .u16(0)
        .u16(256)
        .done();

    // Shared tuple 0: (1.0, 0.0), shared tuple 1: (0.0, 1.0)
    // Glyph 0 (8 points: 4 outline + 4 phantom) has shared points [0, 2] and 3 tuples:
    // - tuple 0 (shared 0, uses shared points): dx=[10, 20], dy=[5, 15]
    // - tuple 1 (shared 1, private all-points [0]): dx=[0;8], dy=[3;8]
    // - tuple 2 (embedded [0.5, 0.0], private points [1, 3]): dx=[4, 8], dy=[-4, -8]
    let shared_pts = [2u8, 1, 0, 2]; // count=2, control=1 (2 pts), point 0, +2 -> [0, 2]
    let t0_data = [1u8, 10, 20, 1, 5, 15];
    let t1_data = [0u8, 0x87, 0x07, 3, 3, 3, 3, 3, 3, 3, 3];
    let t2_data = [2u8, 1, 1, 2, 1, 4, 8, 1, 0xfc, 0xf8]; // count=2, control=1 (2 pts), pt 1, +2 -> [1, 3]
    let header_len = 4 + 4 + (4 + 4); // 16
    let data_at = 4 + header_len; // 20
    let mut g_data = Vec::new();
    g_data.extend_from_slice(&0x8003u16.to_be_bytes()); // shared_points | 3 tuples
    g_data.extend_from_slice(&u16::try_from(data_at).unwrap().to_be_bytes());
    // tuple 0: shared 0
    g_data.extend_from_slice(&u16::try_from(t0_data.len()).unwrap().to_be_bytes());
    g_data.extend_from_slice(&0u16.to_be_bytes());
    // tuple 1: shared 1 + private points
    g_data.extend_from_slice(&u16::try_from(t1_data.len()).unwrap().to_be_bytes());
    g_data.extend_from_slice(&0x2000u16.to_be_bytes());
    // tuple 2: embedded peak + private points
    g_data.extend_from_slice(&u16::try_from(t2_data.len()).unwrap().to_be_bytes());
    g_data.extend_from_slice(&0xA000u16.to_be_bytes());
    g_data.extend_from_slice(&0x2000i16.to_be_bytes()); // wght = 0.5
    g_data.extend_from_slice(&0i16.to_be_bytes()); // wdth = 0.0
    g_data.extend_from_slice(&shared_pts);
    g_data.extend_from_slice(&t0_data);
    g_data.extend_from_slice(&t1_data);
    g_data.extend_from_slice(&t2_data);
    if g_data.len() % 2 == 1 {
        g_data.push(0);
    }
    let mut gvar = vec![
        0, 1, 0, 0, // v1.0
        0, 2, // 2 axes
        0, 2, // 2 shared tuples
        0, 0, 0, 24, // shared tuples at 24
        0, 1, 0, 0, // 1 glyph, short offsets
        0, 0, 0, 32, // glyph data at 32
        0, 0,
    ];
    gvar.extend_from_slice(&u16::try_from(g_data.len() / 2).unwrap().to_be_bytes());
    gvar.extend_from_slice(&0x4000i16.to_be_bytes());
    gvar.extend_from_slice(&0i16.to_be_bytes());
    gvar.extend_from_slice(&0i16.to_be_bytes());
    gvar.extend_from_slice(&0x4000i16.to_be_bytes());
    gvar.extend_from_slice(&g_data);

    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();

    let base_ft = [
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 100 << 16,
            y: 0,
            end: false,
        },
        Point {
            x: 100 << 16,
            y: 100 << 16,
            end: false,
        },
        Point {
            x: 0,
            y: 100 << 16,
            end: true,
        },
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 500 << 16,
            y: 0,
            end: false,
        },
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 0,
            y: 0,
            end: false,
        },
    ];
    let base_hb = base_ft.map(|p| Point {
        x: (p.x >> 16) as f32,
        y: (p.y >> 16) as f32,
        end: p.end,
    });

    // Zero-scalar / default location applies no deltas.
    let def_loc = Location::new(&font, None, &[]);
    let mut ft_def = base_ft;
    assert_eq!(
        font.instance(&def_loc)
            .apply_gvar_ft(0, &mut ft_def, &mut FtScratch::default()),
        Ok(false)
    );
    assert_eq!(ft_def, base_ft);

    // Location where tuple 0 (wght=1) is active, tuple 1 (wdth=1) has zero scalar, tuple 2 is active.
    let mut loc = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    loc.prepare(&font);
    let mut ft_pts = base_ft;
    let mut ft_scratch = FtScratch::default();
    assert_eq!(
        font.instance(&loc)
            .apply_gvar_ft(0, &mut ft_pts, &mut ft_scratch),
        Ok(true)
    );
    assert_eq!(ft_scratch.deltas().len(), 8);
    for (got, (orig, delta)) in ft_pts.iter().zip(base_ft.iter().zip(ft_scratch.deltas())) {
        assert_eq!(got.x, orig.x.wrapping_add(delta[0]));
        assert_eq!(got.y, orig.y.wrapping_add(delta[1]));
    }
    // Check ft_gvar_deltas directly matches apply_gvar_ft.
    let mut direct_scratch = FtScratch::default();
    assert_eq!(
        font.instance(&loc).ft_gvar_deltas(
            0,
            8,
            || core::iter::once(3),
            |i| base_ft.get(i).map_or([0; 2], |p| [p.x, p.y]),
            &mut direct_scratch,
        ),
        Ok(true)
    );
    assert_eq!(direct_scratch.deltas(), ft_scratch.deltas());

    // Zero-scalar-only location on raw Gvar table: tuple 1 is skipped, tuple 0 & 2 have 0 scalar.
    let gvar_table = Gvar::new(font.table(Tag::new(b"gvar")).unwrap(), Tag::new(b"gvar")).unwrap();
    let mut zero_ft = base_ft;
    let mut zero_hb = base_hb;
    assert_eq!(
        apply_ft(&gvar_table, 0, &[0, 0], &[], &mut zero_ft, &mut ft_scratch),
        Ok(true)
    );
    assert_eq!(zero_ft, base_ft);
    let mut budget = 10_000;
    assert_eq!(
        apply_hb(
            &gvar_table,
            0,
            &[0, 0],
            &[],
            &mut zero_hb,
            &mut HbScratch::default(),
            false,
            &mut budget
        ),
        Ok(true)
    );
    assert_eq!(zero_hb, base_hb);
}

#[test]
fn adr0421_i4_item_delta_prepared_mixed_widths() {
    use sofel_read::item_variation::ItemVariationStore;

    // 10 regions along 2 axes: regions 0..=4 active at wght=650, regions 5..=9 zero.
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(0)
        .u16(12)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .tag(b"wdth")
        .i32(75 << 16)
        .i32(100 << 16)
        .i32(125 << 16)
        .u16(0)
        .u16(256)
        .done();

    let mut store = Buf::new()
        .u16(1) // format
        .u32(28) // regions_at: 8 + 5 * 4 = 28
        .u16(5); // 5 data subtables
    let mut data_off = 28 + 4 + 10 * 12; // 152
    let mut data_blocks: Vec<Vec<u8>> = Vec::new();

    // outer 0: <= 8 cols, short (2 words = i16, 2 tail = i8), 4 cols, 2 active (cols 0, 2)
    data_blocks.push(
        Buf::new()
            .u16(2)
            .u16(2)
            .u16(4)
            .u16(0)
            .u16(5)
            .u16(1)
            .u16(6)
            .i16(120)
            .i16(-30)
            .u8(12)
            .u8((-9i8).cast_unsigned())
            .i16(-45)
            .i16(80)
            .u8((-17i8).cast_unsigned())
            .u8(25)
            .done(),
    );
    // outer 1: > 8 cols (10 cols, 6 active), long (3 words = i32, 7 tail = i16)
    {
        let mut d = Buf::new().u16(1).u16(0x8003).u16(10);
        for r in [0u16, 5, 1, 2, 6, 3, 7, 4, 8, 0] {
            d = d.u16(r);
        }
        d = d.i32(100_000).i32(-200_000).i32(50_000);
        for v in [300i16, -400, 500, -600, 700, -800, 900] {
            d = d.i16(v);
        }
        data_blocks.push(d.done());
    }
    // outer 2: > 8 cols (2 active), short (2 words = i16, 8 tail = i8)
    {
        let mut d = Buf::new().u16(1).u16(2).u16(10);
        for r in [5u16, 0, 6, 7, 8, 9, 5, 1, 6, 7] {
            d = d.u16(r);
        }
        d = d.i16(111).i16(222);
        for v in [10i8, 20, 30, 40, 50, -60, 70, 80] {
            d = d.u8(v.cast_unsigned());
        }
        data_blocks.push(d.done());
    }
    // outer 3: > 8 cols (2 active), long (2 words = i32, 8 tail = i16)
    {
        let mut d = Buf::new().u16(1).u16(0x8002).u16(10);
        for r in [0u16, 5, 6, 7, 8, 9, 5, 6, 1, 7] {
            d = d.u16(r);
        }
        d = d.i32(70_000).i32(-12_345);
        for v in [1i16, 2, 3, 4, 5, 6, -320, 8] {
            d = d.i16(v);
        }
        data_blocks.push(d.done());
    }
    // outer 4: truncated row (item_count = 1, missing last byte)
    data_blocks.push(Buf::new().u16(1).u16(1).u16(2).u16(0).u16(1).i16(10).done());

    for blk in &data_blocks {
        store = store.u32(u32::try_from(data_off).unwrap());
        data_off += blk.len();
    }
    store = store.u16(2).u16(10); // 2 axes, 10 regions
    // regions 0..=4 active along wght, regions 5..=9 active only along wdth (=0)
    for _ in 0..5 {
        store = store.i16(0).i16(0x4000).i16(0x4000).i16(0).i16(0).i16(0);
    }
    for _ in 0..5 {
        store = store.i16(0).i16(0).i16(0).i16(0).i16(0x4000).i16(0x4000);
    }
    for blk in data_blocks {
        store = store.bytes(&blk);
    }
    let store_bytes = store.done();
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store_bytes)
        .done();
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"HVAR", hvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let ivs = ItemVariationStore::new(&store_bytes).unwrap();

    let raw_loc = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    let mut prep_loc = raw_loc.clone();
    prep_loc.prepare(&font);
    let inst_raw = font.instance(&raw_loc);
    let inst_prep = font.instance(&prep_loc);

    for (outer, inner) in [
        (0u16, 0u16),
        (0, 1),
        (0, 2),
        (1, 0),
        (2, 0),
        (3, 0),
        (4, 0),
        (5, 0),
    ] {
        assert_eq!(
            inst_prep.item_delta_with_store::<HbF32>(StoreKind::Hvar, &ivs, outer, inner),
            inst_raw.item_delta_with_store::<HbF32>(StoreKind::Hvar, &ivs, outer, inner),
            "HbF32 outer={outer} inner={inner}"
        );
        assert_eq!(
            inst_prep.item_delta_with_store::<HbF64>(StoreKind::Hvar, &ivs, outer, inner),
            inst_raw.item_delta_with_store::<HbF64>(StoreKind::Hvar, &ivs, outer, inner),
            "HbF64 outer={outer} inner={inner}"
        );
        assert_eq!(
            inst_prep.item_delta_with_store::<Ft>(StoreKind::Hvar, &ivs, outer, inner),
            inst_raw.item_delta_with_store::<Ft>(StoreKind::Hvar, &ivs, outer, inner),
            "Ft outer={outer} inner={inner}"
        );
    }
    let _ = GlyphScratch::default();
}

#[test]
fn adr0421_i6_ft_gvar_deltas_caches_unprepared_location() {
    use sofel_font::var::gvar::{FtScratch, Point};

    let fvar = fvar_one_axis();
    let gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 24, 0, 1, 0, 0, // shared tuple at 24, 1 glyph
        0, 0, 0, 26, // data at 26
        0, 0, 0, 9, // glyph 0: 18 bytes
        0x40, 0x00, // shared tuple 0: 1.0
        0, 1, 0, 8, // 1 tuple, data at 8
        0, 10, 0, 0, // size 10, shared peak 0
        3, 10, 20, 30, 40, // x deltas
        3, 0xf6, 0xec, 0xe2, 0xd8, // y deltas
    ];
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();

    let loc1 = Location::from_normalized_16_16(&font, &[Fixed(0x8000)]);
    let mut prep1 = loc1.clone();
    prep1.prepare(&font);
    let loc2 = Location::from_normalized_16_16(&font, &[Fixed(0x4000)]);
    let mut prep2 = loc2.clone();
    prep2.prepare(&font);

    let pts = [
        Point {
            x: 0,
            y: 0,
            end: true,
        },
        Point {
            x: 100 << 16,
            y: 0,
            end: false,
        },
        Point {
            x: 200 << 16,
            y: 0,
            end: false,
        },
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 0,
            y: 0,
            end: false,
        },
    ];
    let mut raw_scratch = FtScratch::default();
    let mut prep_scratch = FtScratch::default();

    for (raw, prep) in [(&loc1, &prep1), (&loc1, &prep1), (&loc2, &prep2)] {
        assert_eq!(
            font.instance(raw).ft_gvar_deltas(
                0,
                4,
                || core::iter::once(0),
                |i| pts.get(i).map_or([0; 2], |p| [p.x, p.y]),
                &mut raw_scratch,
            ),
            Ok(true)
        );
        assert_eq!(
            font.instance(prep).ft_gvar_deltas(
                0,
                4,
                || core::iter::once(0),
                |i| pts.get(i).map_or([0; 2], |p| [p.x, p.y]),
                &mut prep_scratch,
            ),
            Ok(true)
        );
        assert_eq!(raw_scratch.deltas(), prep_scratch.deltas());
    }
}

#[test]
fn adr0421_i5_shared_points_shrink_across_reused_scratch() {
    use sofel_font::var::gvar::{FtScratch, HbScratch, Point};

    let fvar = fvar_one_axis();
    #[rustfmt::skip]
    let gvar = vec![
        // header (20 bytes)
        0, 1, 0, 0, // v1.0
        0, 1, 0, 1, // 1 axis, 1 shared tuple
        0, 0, 0, 36, // sharedTuplesOffset
        0, 3, 0, 1, // 3 glyphs, flags=1 (u32 offsets)
        0, 0, 0, 38, // glyphVariationDataArrayOffset
        // offsets (4 * 4 = 16 bytes)
        0, 0, 0, 0, // glyph 0 start
        0, 0, 0, 30, // glyph 1 start (30 bytes)
        0, 0, 0, 48, // glyph 2 start (18 bytes)
        0, 0, 0, 66, // glyph 2 end (18 bytes)
        // shared tuple 0 at 36: peak = 1.0
        0x40, 0x00,
        // glyph 0 at array+0 (30 bytes): 6 shared points [0, 1, 2, 3, 6, 7]
        0x80, 1, 0, 8, // shared points + 1 tuple, data at 8
        0, 14, 0, 0, // size 14, shared peak 0
        6, 5, 0, 1, 1, 1, 3, 1, // shared points [0, 1, 2, 3, 6, 7]
        5, 10, 20, 30, 40, 50, 60, // x deltas
        5, 1, 2, 3, 4, 5, 6, // y deltas
        // glyph 1 at array+30 (18 bytes): 2 shared points [0, 1]
        0x80, 1, 0, 8, // shared points + 1 tuple, data at 8
        0, 6, 0, 0, // size 6, shared peak 0
        2, 1, 0, 1, // shared points [0, 1]
        1, 12, 24, // x deltas
        1, 3, 6, // y deltas
        // glyph 2 at array+48 (18 bytes): 2 shared points [0, 1]
        0x80, 1, 0, 8,
        0, 6, 0, 0,
        2, 1, 0, 1,
        1, 12, 24,
        1, 3, 6,
    ];
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();

    let loc = Location::from_normalized_16_16(&font, &[Fixed(0x4000)]);
    let inst = font.instance(&loc);

    let pts8 = [Point {
        x: 0i32,
        y: 0i32,
        end: false,
    }; 8];
    let pts5 = [Point {
        x: 0i32,
        y: 0i32,
        end: false,
    }; 5];
    let pts10 = [Point {
        x: 0i32,
        y: 0i32,
        end: false,
    }; 10];

    let mut ft_reused = FtScratch::default();
    assert_eq!(
        inst.ft_gvar_deltas(
            0,
            8,
            || core::iter::once(3),
            |i| pts8.get(i).map_or([0; 2], |p| [p.x, p.y]),
            &mut ft_reused,
        ),
        Ok(true)
    );
    assert_eq!(
        inst.ft_gvar_deltas(
            1,
            5,
            || core::iter::once(0),
            |i| pts5.get(i).map_or([0; 2], |p| [p.x, p.y]),
            &mut ft_reused,
        ),
        Ok(true)
    );
    let mut ft_fresh = FtScratch::default();
    assert_eq!(
        inst.ft_gvar_deltas(
            1,
            5,
            || core::iter::once(0),
            |i| pts5.get(i).map_or([0; 2], |p| [p.x, p.y]),
            &mut ft_fresh,
        ),
        Ok(true)
    );
    assert_eq!(ft_reused.deltas(), ft_fresh.deltas());

    assert_eq!(
        inst.ft_gvar_deltas(
            2,
            10,
            || core::iter::once(5),
            |i| pts10.get(i).map_or([0; 2], |p| [p.x, p.y]),
            &mut ft_reused,
        ),
        Ok(true)
    );
    assert_eq!(
        inst.ft_gvar_deltas(
            2,
            10,
            || core::iter::once(5),
            |i| pts10.get(i).map_or([0; 2], |p| [p.x, p.y]),
            &mut ft_fresh,
        ),
        Ok(true)
    );
    assert_eq!(ft_reused.deltas(), ft_fresh.deltas());

    let mut hb_pts8 = vec![
        Point {
            x: 0.0_f32,
            y: 0.0_f32,
            end: false,
        };
        8
    ];
    let mut hb_pts5_reused = vec![
        Point {
            x: 0.0_f32,
            y: 0.0_f32,
            end: false,
        };
        5
    ];
    let mut hb_pts5_fresh = hb_pts5_reused.clone();
    let mut hb_reused = HbScratch::default();
    let mut hb_fresh = HbScratch::default();
    let mut budget = i64::MAX;
    assert_eq!(
        inst.apply_gvar_hb(0, &mut hb_pts8, &mut hb_reused, false, &mut budget),
        Ok(true)
    );
    assert_eq!(
        inst.apply_gvar_hb(1, &mut hb_pts5_reused, &mut hb_reused, false, &mut budget),
        Ok(true)
    );
    assert_eq!(
        inst.apply_gvar_hb(1, &mut hb_pts5_fresh, &mut hb_fresh, false, &mut budget),
        Ok(true)
    );
    assert_eq!(hb_pts5_reused, hb_pts5_fresh);
}

#[test]
fn adr0433_i2_ft_gvar_deltas_points_matches_closure_and_iup_wrap() {
    use sofel_font::read::gvar::Gvar;
    use sofel_font::var::gvar::{FtScratch, ft_deltas_at, ft_deltas_at_points};

    let fvar = fvar_one_axis();
    // 6 contour points (0..=5) + 4 phantoms (6..=9) = 10 total.
    // Private point list [1, 4]: IUP interpolates gap [5, 0] (wrapping around end)
    // and gap [2, 3], with coordinates near 32768 where `<< 16` wraps in i32.
    let gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 24, 0, 1, 0, 0, // shared tuple at 24, 1 glyph
        0, 0, 0, 26, // data at 26
        0, 0, 0, 9, // glyph 0: 18 bytes
        0x40, 0x00, // shared tuple 0: 1.0
        0, 1, 0, 8, // 1 tuple, data at 8
        0, 10, 0x20, 0, // size 10, private points, shared peak 0
        2, 1, 1, 3, // private points: 1, 4
        1, 20, 80, // x deltas: +20, +80
        1, 0xf6, 0x32, // y deltas: -10, +50
    ];
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();

    let pts = [
        sofel_geom::Point { x: 32767, y: 10 },
        sofel_geom::Point { x: 32760, y: 20 },
        sofel_geom::Point { x: 32768, y: 60 },
        sofel_geom::Point { x: 32775, y: 80 },
        sofel_geom::Point { x: 32780, y: 100 },
        sofel_geom::Point { x: 32770, y: 50 },
    ];
    let phantoms = [
        sofel_geom::Point { x: -12, y: 0 },
        sofel_geom::Point { x: 600, y: 0 },
        sofel_geom::Point { x: 0, y: 800 },
        sofel_geom::Point { x: 0, y: -200 },
    ];
    let closure_orig = |i: usize| {
        let p = pts
            .get(i)
            .or_else(|| phantoms.get(i.wrapping_sub(pts.len())))
            .copied()
            .unwrap_or_default();
        [p.x.wrapping_shl(16), p.y.wrapping_shl(16)]
    };

    let loc = Location::from_normalized_16_16(&font, &[Fixed(0x8000)]);
    let mut prep = loc.clone();
    prep.prepare(&font);
    let mut closure_scratch = FtScratch::default();
    let mut points_scratch = FtScratch::default();
    for location in [&loc, &prep] {
        assert_eq!(
            font.instance(location).ft_gvar_deltas(
                0,
                10,
                || core::iter::once(5),
                closure_orig,
                &mut closure_scratch,
            ),
            Ok(true)
        );
        assert_eq!(
            font.instance(location).ft_gvar_deltas_points(
                0,
                &pts,
                &phantoms,
                || core::iter::once(5),
                &mut points_scratch,
            ),
            Ok(true)
        );
        assert_eq!(points_scratch.deltas(), closure_scratch.deltas());
    }

    let gvar_table = Gvar::new(font.table(Tag::new(b"gvar")).unwrap(), Tag::new(b"gvar")).unwrap();
    assert_eq!(
        ft_deltas_at(
            &gvar_table,
            0,
            &[0x8000],
            &[],
            10,
            || core::iter::once(5),
            closure_orig,
            &mut closure_scratch,
        ),
        Ok(true)
    );
    assert_eq!(
        ft_deltas_at_points(
            &gvar_table,
            0,
            &[0x8000],
            &[],
            &pts,
            &phantoms,
            || core::iter::once(5),
            &mut points_scratch,
        ),
        Ok(true)
    );
    assert_eq!(points_scratch.deltas(), closure_scratch.deltas());
}

#[test]
fn adr0433_i4_single_pass_ft_gvar_deltas_parity_and_errors() {
    use sofel_font::read::gvar::Gvar;
    use sofel_font::var::gvar::{FtScratch, GvarError, ft_deltas_at_points};

    let fvar = fvar_one_axis();
    // 2 glyphs: glyph 0 has 3 tuples (shared zero, shared+inter non-zero, embedded+inter zero),
    // glyph 1 is empty.
    let mut gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 26, 0, 2, 0, 0, // shared tuple at 26, 2 glyphs
        0, 0, 0, 28, // data at 28
        0, 0, 0, 0, 0, 0, // glyph offsets
        0x40, 0x00, // shared tuple 0: 1.0
    ];
    let start = gvar.len();
    // 3 tuples: 4 + 4 + 8 + 10 = 26 -> data_at = 26
    gvar.extend_from_slice(&[
        0, 3, 0, 26, // 3 tuples, no shared points, data at 26
        0, 4, 0, 0, // tuple 0: shared 0 (zero at 0x4000? no, skipped when shared=[0])
        0, 4, 0x40, 0, 0x10, 0x00, 0x40, 0x00, // tuple 1: shared 0 + intermediate [0.25, 1.0]
        0, 4, 0xc0, 0, 0x40, 0x00, 0x30, 0x00, 0x40,
        0x00, // tuple 2: embedded+inter [0.75, 1.0]
        3, 1, 2, 3, 4, 0x83, // tuple 0 data (4 bytes, actually 6! unused if skipped)
    ]);
    // Fix tuple sizes to 6 bytes each and valid packed deltas.
    gvar.truncate(start);
    gvar.extend_from_slice(&[
        0, 3, 0, 26, // 3 tuples, data at 26
        0, 6, 0, 0, // tuple 0: shared 0
        0, 6, 0x40, 0, 0x10, 0x00, 0x40, 0x00, // tuple 1: shared 0 + inter [0.25, 1.0]
        0, 6, 0xc0, 0, 0x40, 0x00, 0x30, 0x00, 0x40,
        0x00, // tuple 2: embedded+inter [0.75, 1.0]
        3, 5, 5, 5, 5, 0x83, // tuple 0 deltas
        3, 10, 20, 30, 40, 0x83, // tuple 1 deltas
        3, 1, 1, 1, 1, 0x83, // tuple 2 deltas
    ]);
    let glen = gvar.len().saturating_sub(start);
    let half = u16::try_from(glen / 2).unwrap().to_be_bytes();
    gvar.get_mut(22..24).unwrap().copy_from_slice(&half);
    gvar.get_mut(24..26).unwrap().copy_from_slice(&half);

    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let table = Gvar::new(font.table(Tag::new(b"gvar")).unwrap(), Tag::new(b"gvar")).unwrap();

    let phantoms = [sofel_geom::Point::default(); 4];
    let mut scratch = FtScratch::default();

    // Empty glyph (glyph 1) returns Ok(false) even when count < 4.
    assert_eq!(
        ft_deltas_at_points(
            &table,
            1,
            &[0x8000],
            &[],
            &[],
            &phantoms,
            core::iter::empty,
            &mut scratch
        ),
        Ok(false)
    );
    // At coord 0.5 (0x8000), with shared=[0]: tuple 0 skipped, tuple 1 active ((0.5-0.25)/(1.0-0.25)=1/3), tuple 2 skipped.
    assert_eq!(
        ft_deltas_at_points(
            &table,
            0,
            &[0x8000],
            &[0],
            &[],
            &phantoms,
            core::iter::empty,
            &mut scratch
        ),
        Ok(true)
    );
    assert_ne!(scratch.deltas(), &[[0; 2]; 4]);

    // At coord 0.0: every tuple has scalar 0 -> Ok(true) with zero deltas.
    assert_eq!(
        ft_deltas_at_points(
            &table,
            0,
            &[0],
            &[0],
            &[],
            &phantoms,
            core::iter::empty,
            &mut scratch
        ),
        Ok(true)
    );
    assert_eq!(scratch.deltas(), &[[0; 2]; 4]);

    // Non-empty glyph with count < 4 fails with InvalidData.
    let mut small_scratch = FtScratch::default();
    assert_eq!(
        sofel_font::var::gvar::ft_deltas_at(
            &table,
            0,
            &[0],
            &[0],
            3,
            core::iter::empty,
            |_| [0; 2],
            &mut small_scratch
        ),
        Err(GvarError::InvalidData)
    );
}

#[test]
#[allow(clippy::indexing_slicing)]
fn adr0440_i2_single_pass_hb_tuples_and_control_box_parity() {
    // 1-axis font with 2 glyphs (g0: empty, g1: 4-point simple triangle/quad + composite g2):
    // g1 has 3 tuples in gvar:
    //   tuple 0: All points (shared 0, peak 1.0), delta x = 10, y = 20
    //   tuple 1: Inactive (shared 1, peak -1.0) with private flag 0x2000 (tests lazy private check!)
    //   tuple 2: Active Private points (embedded peak 0.5) on point 0 only, delta x = 30, y = 40
    // Also test a glyph with All points followed by inactive 0x2000 only (no active private).
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let head = Buf::new()
        .u32(0x0001_0000)
        .u32(0x0001_0000)
        .u32(0)
        .u32(0x5F0F_3CF5)
        .u16(0)
        .u16(1000)
        .i64(0)
        .i64(0)
        .i16(0)
        .i16(0)
        .i16(200)
        .i16(200)
        .u16(0)
        .u16(8)
        .i16(2)
        .i16(1)
        .i16(0)
        .done();
    let maxp = Buf::new()
        .u32(0x0001_0000)
        .u16(4)
        .u16(4)
        .u16(1)
        .u16(4)
        .u16(1)
        .u16(1)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(1)
        .u16(0)
        .done();
    let hhea = Buf::new()
        .u32(0x0001_0000)
        .i16(800)
        .i16(-200)
        .i16(0)
        .u16(1000)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(1)
        .i16(0)
        .i16(0)
        .i64(0)
        .i16(0)
        .u16(4)
        .done();
    let mut hmtx = Buf::new();
    for lsb in [0i16, 10, 15, 20] {
        hmtx = hmtx.u16(600).i16(lsb);
    }
    let hmtx = hmtx.done();

    // g1: 4 points (10,0), (100,0), (100,100), (10,100)
    let g1 = vec![
        0, 1, 0, 10, 0, 0, 0, 100, 0, 100, // header
        0, 3, // endPts = [3]
        0, 0, // instrLen = 0
        0x01, 0x01, 0x01, 0x01, // flags: all i16
        0, 10, 0, 90, 0, 0, 0xff, 0xa6, // dx: +10, +90, 0, -90
        0, 0, 0, 0, 0, 100, 0, 0, // dy: 0, 0, +100, 0
    ];
    // g2: same simple glyph for All + inactive 0x2000 test.
    let g2 = g1.clone();
    // g3: composite referencing g1 with USE_MY_METRICS (0x0200 | 0x0002 = 0x0202) and offset (20, 30)
    let g3 = vec![
        0xff, 0xff, 0, 0, 0, 0, 0, 120, 0, 130, // header
        0x02, 0x02, // flags: ARGS_ARE_XY_VALUES | USE_MY_METRICS
        0, 1, // glyph 1
        20, 30, // i8 dx=20, dy=30
    ];
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in [&[][..], &g1[..], &g2[..], &g3[..]] {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

    let mut gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 2, // v1.0, 1 axis, 2 shared tuples
        0, 0, 0, 30, 0, 4, 0, 0, // shared at 30, 4 glyphs, short offsets
        0, 0, 0, 34, // data at 34
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 5 offsets
        0x40, 0x00, // shared 0 = +1.0
        0xc0, 0x00, // shared 1 = -1.0
    ];
    let data_base = gvar.len();
    let mut add_glyph = |glyph_idx: usize, chunk: &[u8]| {
        let off = (gvar.len() - data_base) / 2;
        gvar[20 + glyph_idx * 2..22 + glyph_idx * 2]
            .copy_from_slice(&u16::try_from(off).unwrap().to_be_bytes());
        gvar.extend_from_slice(chunk);
        if (gvar.len() - data_base) % 2 != 0 {
            gvar.push(0);
        }
        let end = (gvar.len() - data_base) / 2;
        gvar[22 + glyph_idx * 2..24 + glyph_idx * 2]
            .copy_from_slice(&u16::try_from(end).unwrap().to_be_bytes());
    };

    // g1: 3 tuples:
    //  t0: shared 0, all 8 pts, dx=10, dy=20 (8*2=16 -> header: 4+4+4+6 = 18)
    //  t1: shared 1 (inactive), private flag 0x2000, size=6
    //  t2: embedded 0x4000, private [0], dx=30, dy=40 (data: [1,0,0, 0,30, 0,40] = 7 bytes)
    let mut g1_var = vec![
        0, 3, 0, 18, // 3 tuples, data at 18
        0, 18, 0, 0, // t0: size 18, shared 0
        0, 6, 0x20, 1, // t1: size 6, shared 1 + 0x2000
        0, 7, 0xa0, 0, 0x40, 0x00, // t2: size 7, embedded 1.0 + private
    ];
    g1_var.extend_from_slice(&[7, 10, 10, 10, 10, 10, 10, 10, 10]); // t0 x
    g1_var.extend_from_slice(&[7, 20, 20, 20, 20, 20, 20, 20, 20]); // t0 y
    g1_var.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // t1 unused (inactive)
    g1_var.extend_from_slice(&[1, 0, 0, 0, 30, 0, 40]); // t2 private [0]
    add_glyph(1, &g1_var);

    // g2: All (shared 0) followed by inactive 0x2000 (shared 1)
    let mut g2_var = vec![
        0, 2, 0, 12, // 2 tuples, data at 12
        0, 18, 0, 0, // t0: size 18, shared 0
        0, 6, 0x20, 1, // t1: size 6, shared 1 + 0x2000
    ];
    g2_var.extend_from_slice(&[7, 10, 10, 10, 10, 10, 10, 10, 10]);
    g2_var.extend_from_slice(&[7, 20, 20, 20, 20, 20, 20, 20, 20]);
    g2_var.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    add_glyph(2, &g2_var);

    // g3: composite 1 component + 4 phantoms = 5 points, All (shared 0) delta=(5, 7)
    let mut g3_var = vec![
        0, 1, 0, 8, // 1 tuple, data at 8
        0, 12, 0, 0, // t0: size 12, shared 0
    ];
    g3_var.extend_from_slice(&[4, 5, 5, 5, 5, 5]);
    g3_var.extend_from_slice(&[4, 7, 7, 7, 7, 7]);
    add_glyph(3, &g3_var);
    let end_off = (gvar.len() - data_base) / 2;
    gvar[28..30].copy_from_slice(&u16::try_from(end_off).unwrap().to_be_bytes());

    let mut tables = vec![
        (b"head", head),
        (b"maxp", maxp),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"glyf", glyf),
        (b"fvar", fvar),
        (b"gvar", gvar),
    ];
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let loc = Location::from_normalized_2_14(&font, &[0x2000]); // 0.5
    let inst = font.instance(&loc);

    let mut hb_pts = [
        sofel_font::var::gvar::Point {
            x: 10.0,
            y: 0.0,
            end: false,
        },
        sofel_font::var::gvar::Point {
            x: 100.0,
            y: 0.0,
            end: false,
        },
        sofel_font::var::gvar::Point {
            x: 100.0,
            y: 100.0,
            end: false,
        },
        sofel_font::var::gvar::Point {
            x: 10.0,
            y: 100.0,
            end: true,
        },
        sofel_font::var::gvar::Point::default(),
        sofel_font::var::gvar::Point::default(),
        sofel_font::var::gvar::Point::default(),
        sofel_font::var::gvar::Point::default(),
    ];
    let mut hb_scratch = sofel_font::var::gvar::HbScratch::default();
    let mut budget = 1000i64;
    assert_eq!(
        inst.apply_gvar_hb(1, &mut hb_pts, &mut hb_scratch, false, &mut budget),
        Ok(true)
    );
    // Expected: t0 moves all points by (5.0, 10.0); t2 moves point 0 by (15.0, 20.0),
    // and IUP interpolates points 1..3 cleanly without t0 corrupting original points!
    assert_eq!(hb_pts[0].x, 30.0);
    assert_eq!(hb_pts[0].y, 30.0);

    let mut gs = GlyphScratch::default();
    let ext1 = inst.glyf_extents_with_scratch(GlyphId(1), &mut gs);
    let cb1 = inst.varied_glyf_control_box(GlyphId(1), &mut gs);
    assert!(ext1.is_some());
    assert!(cb1.is_some());

    let ext2 = inst.glyf_extents_with_scratch(GlyphId(2), &mut gs);
    let cb2 = inst.varied_glyf_control_box(GlyphId(2), &mut gs);
    assert!(ext2.is_some());
    assert!(cb2.is_some());

    let ext3 = inst.glyf_extents_with_scratch(GlyphId(3), &mut gs);
    assert!(ext3.is_some());

    // Budget exceeded check
    let mut tiny_budget = 1i64;
    assert_eq!(
        inst.apply_gvar_hb(1, &mut hb_pts, &mut hb_scratch, false, &mut tiny_budget),
        Err(sofel_font::var::gvar::GvarError::BudgetExceeded)
    );
}

#[test]
#[allow(clippy::indexing_slicing)]
fn adr0440_i3_tuple_work_shared_within_cache_boundaries() {
    use sofel_font::read::gvar::Gvar;
    use sofel_font::var::gvar::{FtScratch, GvarError, ft_deltas_at_points};

    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let mut gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 26, 0, 2, 0, 0, // shared at 26, 2 glyphs
        0, 0, 0, 28, // data at 28
        0, 0, 0, 0, 0, 0, // 3 offsets
        0x40, 0x00, // shared 0 = 1.0
    ];
    let data_base = gvar.len();
    let mut add = |idx: usize, chunk: &[u8]| {
        let s = (gvar.len() - data_base) / 2;
        gvar[20 + idx * 2..22 + idx * 2].copy_from_slice(&u16::try_from(s).unwrap().to_be_bytes());
        gvar.extend_from_slice(chunk);
        if (gvar.len() - data_base) % 2 != 0 {
            gvar.push(0);
        }
        let e = (gvar.len() - data_base) / 2;
        gvar[22 + idx * 2..24 + idx * 2].copy_from_slice(&u16::try_from(e).unwrap().to_be_bytes());
    };
    // Glyph 0: shared points [1, 4], 2 active tuples using shared points.
    let g0 = [
        0x80, 2, 0, 12, // shared pts, 2 tuples, data at 12
        0, 4, 0, 0, // t0
        0, 4, 0, 0, // t1
        2, 1, 1, 3, // shared [1, 4]
        1, 10, 20, 0x81, // t0 deltas
        1, 3, 4, 0x81, // t1 deltas
    ];
    add(0, &g0);
    // Glyph 1: shared points [1, 2], 1 active tuple.
    let g1 = [
        0x80, 1, 0, 8, // shared pts, 1 tuple, data at 8
        0, 4, 0, 0, // t0
        2, 1, 1, 1, // shared [1, 2]
        1, 5, 6, 0x81,
    ];
    add(1, &g1);

    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let table = Gvar::new(font.table(Tag::new(b"gvar")).unwrap(), Tag::new(b"gvar")).unwrap();

    let pts2 = [
        sofel_geom::Point { x: 0, y: 0 },
        sofel_geom::Point { x: 50, y: 0 },
    ];
    let pts0 = [];
    let phantoms = [sofel_geom::Point::default(); 4];
    let mut scratch = FtScratch::default();

    // Glyph 0 with count = 6 (2 pts + 4 phantoms): point 4 is in bounds, 2 tuples sum cleanly.
    assert_eq!(
        ft_deltas_at_points(
            &table,
            0,
            &[0x1_0000],
            &[0x1_0000],
            &pts2,
            &phantoms,
            || core::iter::once(1),
            &mut scratch
        ),
        Ok(true)
    );
    assert_eq!(scratch.deltas()[1], [13 << 16, 0]);
    assert_eq!(scratch.deltas()[4], [24 << 16, 0]);

    // Glyph 0 with count = 4 (0 pts + 4 phantoms): point 4 is out of bounds -> InvalidData.
    assert_eq!(
        ft_deltas_at_points(
            &table,
            0,
            &[0x1_0000],
            &[0x1_0000],
            &pts0,
            &phantoms,
            core::iter::empty,
            &mut scratch
        ),
        Err(GvarError::InvalidData)
    );

    // Reusing same scratch for Glyph 1 (shared shrinks to [1, 2]) must succeed cleanly.
    assert_eq!(
        ft_deltas_at_points(
            &table,
            1,
            &[0x1_0000],
            &[0x1_0000],
            &pts0,
            &phantoms,
            core::iter::empty,
            &mut scratch
        ),
        Ok(true)
    );
    assert_eq!(scratch.deltas()[1], [5 << 16, 0]);
    assert_eq!(scratch.deltas()[2], [6 << 16, 0]);
}

#[test]
#[allow(clippy::indexing_slicing)]
fn adr0440_i4_location_avar_onthefly_and_index_map_parity() {
    use sofel_font::read::avar::{Avar, TAG as AVAR_TAG};
    use sofel_font::read::delta_set_index_map::DeltaSetIndexMap;
    use sofel_font::var::{map_float, unmap_float};

    // 1. Test 17-axis (> 16 inline limit) Location::new with named instance & multiple variations.
    let mut fvar17 = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(17)
        .u16(20)
        .u16(1)
        .u16(4 + 17 * 4);
    let mut avar17 = Buf::new().u16(1).u16(0).u16(0).u16(17);
    for i in 0..17u8 {
        let tag = if i == 0 {
            *b"wght"
        } else if i == 1 {
            // duplicate tag to test FT first-axis-only vs HB all-axes rule
            *b"wght"
        } else {
            [b'a' + (i % 26), b'x', b'0' + (i / 10), b'0' + (i % 10)]
        };
        fvar17 = fvar17
            .tag(&tag)
            .i32(100 << 16)
            .i32(400 << 16)
            .i32(900 << 16)
            .u16(0)
            .u16(256);
        // Duplicate endpoints (-1,-1) and (1,1) plus non-trivial segment
        avar17 = avar17
            .u16(5)
            .i16(-0x4000)
            .i16(-0x4000)
            .i16(-0x4000)
            .i16(-0x4000)
            .i16(0)
            .i16(0)
            .i16(0x4000)
            .i16(0x4000)
            .i16(0x4000)
            .i16(0x4000);
    }
    // Named instance 0: all 400 except axis 2 = 650.
    fvar17 = fvar17.u16(256).u16(0);
    for i in 0..17u8 {
        fvar17 = fvar17.i32(if i == 2 { 650 << 16 } else { 400 << 16 });
    }
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar17.done()));
    tables.push((b"avar", avar17.done()));
    tables.sort_by_key(|(t, _)| **t);
    let bytes17 = sfnt(&tables);
    let font17 = Font::new(&bytes17, 0).unwrap();

    let loc17 = Location::new(
        &font17,
        Some(0),
        &[
            Variation {
                tag: Tag::new(b"wght"),
                value: 650.0,
            },
            Variation {
                tag: Tag::new(b"wght"),
                value: 525.0,
            },
        ],
    );
    assert_eq!(loc17.coords_normalized().len(), 17);
    assert_eq!(loc17.ft_coords().len(), 17);
    assert_eq!(loc17.coords_normalized()[0], 0x1000); // 0.25 -> 0x1000
    assert_eq!(loc17.coords_normalized()[1], 0x1000); // HB updates duplicate tag
    assert_eq!(loc17.ft_coords()[0].0, 0x4000); // FT updates first axis only
    assert_eq!(loc17.ft_coords()[1].0, 0);
    assert_eq!(loc17.coords_normalized()[2], 0x2000); // from named instance

    // 2. Test map_float / unmap_float with duplicate endpoints & exact/in-between values.
    let avar_bytes = font17.table(AVAR_TAG).unwrap();
    let avar = Avar::new(avar_bytes).unwrap();
    let seg = avar.segment_map(0).unwrap();
    assert_eq!(map_float(&seg, -1.0), -1.0);
    assert_eq!(map_float(&seg, 0.0), 0.0);
    assert_eq!(map_float(&seg, 0.5), 0.5);
    assert_eq!(map_float(&seg, 1.0), 1.0);
    assert_eq!(unmap_float(&seg, 0.25), 0.25);

    // 3. Test OnTheFly item_delta with zero/non-zero columns & 1..4B DeltaSetIndexMap.
    let ivs = Buf::new()
        .u16(1) // format
        .u32(12) // regionListOffset
        .u16(1) // itemVariationDataCount
        .u32(12 + 4 + 3 * 6) // itemVariationDataOffsets[0]
        // regionList: axisCount=1, regionCount=3
        .u16(1)
        .u16(3)
        .i16(-0x4000)
        .i16(-0x4000)
        .i16(0)
        .i16(0)
        .i16(0x4000)
        .i16(0x4000)
        .i16(-0x4000)
        .i16(0x4000)
        .i16(0x4000)
        // itemVariationData[0]: itemCount=1, wordDeltaCount=1, regionIndexCount=3
        .u16(1)
        .u16(1)
        .u16(3)
        .u16(0)
        .u16(1)
        .u16(2)
        // row 0: i16(300), i8(0), i8(-10)
        .i16(300)
        .bytes(&[0, (-10i8).to_be_bytes()[0]])
        .done();
    let mut hvar = Buf::new().u32(0x0001_0000).u32(20).u32(0).u32(0).u32(0);
    hvar = hvar.bytes(&ivs);
    let mut h_tables = sample_tables_with_glyf();
    h_tables.push((b"fvar", fvar_one_axis()));
    h_tables.push((b"HVAR", hvar.done()));
    h_tables.sort_by_key(|(t, _)| **t);
    let h_bytes = sfnt(&h_tables);
    let h_font = Font::new(&h_bytes, 0).unwrap();
    let unprep = Location::from_normalized_2_14(&h_font, &[0x2000]); // 0.5
    let mut prep = unprep.clone();
    prep.prepare_store(&h_font, StoreKind::Hvar);
    assert_eq!(
        h_font
            .instance(&unprep)
            .item_delta::<HbF32>(StoreKind::Hvar, 0, 0),
        h_font
            .instance(&prep)
            .item_delta::<HbF32>(StoreKind::Hvar, 0, 0)
    );
    assert_eq!(
        h_font
            .instance(&unprep)
            .item_delta::<Ft>(StoreKind::Hvar, 0, 0),
        h_font
            .instance(&prep)
            .item_delta::<Ft>(StoreKind::Hvar, 0, 0)
    );

    // DeltaSetIndexMap width 1..=4 + inner_bits 1..=16 + 0xFFFF_FFFF
    let dsim_bytes = [
        0, 0x3f, // format 0, width 4, inner_bits 16
        0, 2, // count 2
        0x00, 0x02, 0x00, 0x05, // (2, 5)
        0xff, 0xff, 0xff, 0xff, // (u16::MAX, u16::MAX)
    ];
    let dsim = DeltaSetIndexMap::new(&dsim_bytes).unwrap();
    assert_eq!(dsim.map_pair(0), (2, 5));
    assert_eq!(dsim.map_pair(1), (u16::MAX, u16::MAX));
    assert_eq!(dsim.map_pair(99), (u16::MAX, u16::MAX));
}

#[test]
fn adr0446_i2_glyf_points_padding_and_write_parity() {
    use sofel_font::GlyfPoints;
    use sofel_font::read::glyf::{Glyph, ON_CURVE, X_SHORT, Y_SHORT};

    let mut gp = GlyfPoints::default();
    // Test point counts 1..=7 (covering len % 4 == 0, 1, 2, 3) plus shrinking reuse.
    for n_pts in [7usize, 6, 5, 4, 3, 2, 1] {
        let mut g = Vec::new();
        g.extend_from_slice(&1i16.to_be_bytes());
        g.extend_from_slice(&[0u8; 8]);
        g.extend_from_slice(&u16::try_from(n_pts - 1).unwrap().to_be_bytes());
        g.extend_from_slice(&0u16.to_be_bytes());
        let flags: Vec<u8> = (0..n_pts)
            .map(|i| ON_CURVE | X_SHORT | Y_SHORT | (if i % 2 == 0 { 0x10 } else { 0x20 }))
            .collect();
        g.extend_from_slice(&flags);
        for i in 0..n_pts {
            g.push(u8::try_from(i + 1).unwrap());
        }
        for i in 0..n_pts {
            g.push(u8::try_from((i + 1) * 2).unwrap());
        }
        let parsed = Glyph::new(&g).unwrap();
        let header = parsed.simple_header().unwrap();
        assert!(gp.read(&header).is_some());
        assert_eq!(gp.flags(), flags.as_slice());

        let expected: Vec<(i32, i32)> = gp.points().collect();
        assert_eq!(expected.len(), n_pts);
        let mut out = vec![[-1i32; 2]; n_pts];
        gp.write(&mut out, |x, y| [x, y]);
        let expected_arr: Vec<[i32; 2]> = expected.iter().map(|&(x, y)| [x, y]).collect();
        assert_eq!(out, expected_arr);

        // Shorter output slice must write only out.len() elements without panicking.
        if n_pts > 1 {
            let mut short = vec![[-1i32; 2]; n_pts - 1];
            gp.write(&mut short, |x, y| [x, y]);
            assert_eq!(short.as_slice(), expected_arr.get(..n_pts - 1).unwrap());
        }
        // Zero-length output slice.
        let mut empty: [[i32; 2]; 0] = [];
        gp.write(&mut empty, |x, y| [x, y]);
    }
}

#[test]
fn adr0446_i3_hb_glyf_resolved_control_box_and_listed_all_parity() {
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let head = Buf::new()
        .u32(0x0001_0000)
        .u32(0x0001_0000)
        .u32(0)
        .u32(0x5F0F_3CF5)
        .u16(0)
        .u16(1000)
        .i64(0)
        .i64(0)
        .i16(0)
        .i16(0)
        .i16(300)
        .i16(300)
        .u16(0)
        .u16(8)
        .i16(2)
        .i16(1)
        .i16(0)
        .done();
    let maxp = Buf::new()
        .u32(0x0001_0000)
        .u16(4)
        .u16(8)
        .u16(2)
        .u16(8)
        .u16(2)
        .u16(2)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(2)
        .u16(0)
        .done();
    let hhea = Buf::new()
        .u32(0x0001_0000)
        .i16(800)
        .i16(-200)
        .i16(0)
        .u16(1000)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(1)
        .i16(0)
        .i16(0)
        .i64(0)
        .i16(0)
        .u16(4)
        .done();
    let mut hmtx = Buf::new();
    for lsb in [0i16, 10, 15, 20] {
        hmtx = hmtx.u16(600).i16(lsb);
    }
    let hmtx = hmtx.done();
    // g1: simple 4-point quad
    let g1 = vec![
        0, 1, 0, 10, 0, 0, 0, 100, 0, 100, // header
        0, 3, // endPts
        0, 0, // instrLen
        0x01, 0x01, 0x01, 0x01, // flags
        0, 10, 0, 90, 0, 0, 0xff, 0xa6, // dx
        0, 0, 0, 0, 0, 100, 0, 0, // dy
    ];
    // g2: composite of g1 (no USE_MY_METRICS) + g1 (with USE_MY_METRICS)
    let g2 = vec![
        0xff, 0xff, 0, 0, 0, 0, 0, 200, 0, 200, // header
        0x00, 0x22, // MORE_COMPONENTS | ARGS_ARE_XY_VALUES
        0, 1, // glyph 1
        0, 0, // dx=0, dy=0
        0x02, 0x02, // ARGS_ARE_XY_VALUES | USE_MY_METRICS
        0, 1, // glyph 1
        50, 60, // dx=50, dy=60
    ];
    // g3: recursive composite referencing g2 and g1
    let g3 = vec![
        0xff, 0xff, 0, 0, 0, 0, 0, 250, 0, 250, // header
        0x00, 0x02, // ARGS_ARE_XY_VALUES
        0, 2, // glyph 2
        10, 10, // dx=10, dy=10
    ];
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in [&[][..], &g1[..], &g2[..], &g3[..]] {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

    let mut gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 30, 0, 4, 0, 0, // shared at 30, 4 glyphs, short offsets
        0, 0, 0, 32, // data at 32
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 5 offsets
        0x40, 0x00, // shared 0 = +1.0
    ];
    let data_base = gvar.len();
    let mut add_glyph = |idx: usize, chunk: &[u8]| {
        let off = (gvar.len() - data_base) / 2;
        gvar.get_mut(20 + idx * 2..22 + idx * 2)
            .unwrap()
            .copy_from_slice(&u16::try_from(off).unwrap().to_be_bytes());
        gvar.extend_from_slice(chunk);
        if (gvar.len() - data_base) % 2 != 0 {
            gvar.push(0);
        }
        let end = (gvar.len() - data_base) / 2;
        gvar.get_mut(20 + (idx + 1) * 2..22 + (idx + 1) * 2)
            .unwrap()
            .copy_from_slice(&u16::try_from(end).unwrap().to_be_bytes());
    };
    // g1: Listed::All (shared 0), 8 points: dx=+20, dy=+10
    add_glyph(
        1,
        &[
            0, 1, 0, 8, 0, 18, 0, 0, 7, 20, 20, 20, 20, 20, 20, 20, 20, 7, 10, 10, 10, 10, 10, 10,
            10, 10,
        ],
    );
    // g2: Listed::All (shared 0), 6 points (2 components + 4 phantoms)
    add_glyph(
        2,
        &[
            0, 1, 0, 8, 0, 14, 0, 0, 5, 4, 4, 4, 4, 4, 4, 5, 8, 8, 8, 8, 8, 8,
        ],
    );
    // g3: Listed::All (shared 0), 5 points (1 component + 4 phantoms)
    add_glyph(
        3,
        &[0, 1, 0, 8, 0, 12, 0, 0, 4, 6, 6, 6, 6, 6, 4, 2, 2, 2, 2, 2],
    );

    let mut tables = vec![
        (b"fvar", fvar),
        (b"glyf", glyf),
        (b"gvar", gvar),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    tables.sort_by_key(|(t, _)| **t);
    let font_bytes = sfnt(&tables);
    let font = Font::new(&font_bytes, 0).unwrap();
    let mut loc = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    loc.prepare(&font);
    let unprep = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );

    let mut s_prep = GlyphScratch::default();
    let mut s_unprep = GlyphScratch::default();
    for gid in [0u32, 1, 2, 3] {
        let e1 = font
            .instance(&loc)
            .glyf_extents_with_scratch(GlyphId(gid), &mut s_prep);
        let e2 = font
            .instance(&unprep)
            .glyf_extents_with_scratch(GlyphId(gid), &mut s_unprep);
        assert_eq!(e1, e2, "extents gid={gid}");
        assert_eq!(
            font.instance(&loc)
                .varied_glyf_control_box(GlyphId(gid), &mut s_prep),
            font.instance(&unprep)
                .varied_glyf_control_box(GlyphId(gid), &mut s_unprep),
            "cbox gid={gid}"
        );
    }

    // Verify Listed::All apply_gvar_hb & ft_gvar_deltas_points match uncached reference.
    let mut hb_pts = [sofel_font::var::gvar::Point::default(); 8];
    let mut hb_scratch = sofel_font::var::gvar::HbScratch::default();
    let mut budget = 1 << 20;
    assert_eq!(
        font.instance(&loc)
            .apply_gvar_hb(1, &mut hb_pts, &mut hb_scratch, false, &mut budget),
        Ok(true)
    );
    assert_eq!(hb_pts[0].x, 10.0);
    assert_eq!(hb_pts[0].y, 5.0);

    let pts = [sofel_geom::Point { x: 10, y: 0 }; 4];
    let ph = [sofel_geom::Point::default(); 4];
    let mut ft_scratch = sofel_font::var::gvar::FtScratch::default();
    assert_eq!(
        font.instance(&loc).ft_gvar_deltas_points(
            1,
            &pts,
            &ph,
            || core::iter::once(3usize),
            &mut ft_scratch
        ),
        Ok(true)
    );
    assert_eq!(
        ft_scratch.deltas().first().copied(),
        Some([10 << 16, 5 << 16])
    );
}

#[test]
fn adr0446_i4_prepared_item_data_and_advance_parity() {
    let mut tables = sample_tables();
    tables.push((
        b"fvar",
        Buf::new()
            .u32(0x0001_0000)
            .u16(16)
            .u16(2)
            .u16(1)
            .u16(20)
            .u16(0)
            .u16(8)
            .tag(b"wght")
            .i32(100 << 16)
            .i32(400 << 16)
            .i32(900 << 16)
            .u16(0)
            .u16(256)
            .done(),
    ));
    // HVAR with width-2 DeltaSetIndexMap and 4-byte/2-byte/1-byte delta rows,
    // plus truncated trailing item row to verify safe fallback to 0.
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(30) // store offset
        .u32(20) // advance map offset
        .u32(0)
        .u32(0)
        // DeltaSetIndexMap at 20 (len 10): format 0, width 2, inner_bits 8 (0x17), count 3: (0,0), (0,1), (0,2)
        .u8(0)
        .u8(0x17)
        .u16(3)
        .u16(0)
        .u16(1)
        .u16(2)
        // Store at 30 (len 35): format 1, reg_list_off 12, data_count 1, data_off 22
        .u16(1)
        .u32(12)
        .u16(1)
        .u32(22)
        // Region list at 42 (len 10): axis_count 1, region_count 1, start=0.0, peak=1.0, end=1.0
        .u16(1)
        .u16(1)
        .i16(0)
        .i16(0x4000)
        .i16(0x4000)
        // ItemVariationData at 52 (EOF after 5B rows): item_count 3, word_delta_count 1, reg_idx_count 1, idx 0,
        // rows (2B each * 3 = 6B, but only 5B provided so inner=2 is truncated!).
        .u16(3)
        .u16(1)
        .u16(1)
        .u16(0)
        .i16(-15)
        .i16(40)
        .u8(0x12)
        .done();
    tables.push((b"HVAR", hvar));
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let mut prep = Location::from_normalized_2_14(&font, &[0x2000]); // 0.5
    prep.prepare(&font);
    let unprep = Location::from_normalized_2_14(&font, &[0x2000]);
    for gid in [0u32, 1, 2] {
        assert_eq!(
            font.instance(&prep).advance(GlyphId(gid)),
            font.instance(&unprep).advance(GlyphId(gid)),
            "advance gid={gid}"
        );
    }
    // Truncated inner=2 falls back to 0 delta.
    assert_eq!(
        font.instance(&prep)
            .item_delta::<HbF32>(StoreKind::Hvar, 0, 2),
        Ok(0.0)
    );
    assert_eq!(
        font.instance(&prep).item_delta::<Ft>(StoreKind::Hvar, 0, 2),
        Ok(0)
    );
}

#[test]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]
fn adr0448_i1_fused_all_points_hb_and_ft_parity() {
    let mut tables = sample_tables_with_glyf();
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    tables.push((b"fvar", fvar));

    // Build gvar with 4 glyphs:
    //  g1: 2 all-points tuples (shared 0 all-points + private-header 0 all-points) with zero, i8, and i16 runs (12 pts total = 8 outline + 4 phantom).
    //  g2: 1 all-points tuple followed by 1 private-points IUP tuple (only pt 0 explicit).
    //  g3: 1 all-points tuple with truncated y-deltas (invalid).
    let mut gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 30, // shared tuple at 30
        0, 4, 0, 0, // 4 glyphs, short offsets
        0, 0, 0, 32, // glyph data at 32
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 5 offsets
        0x40, 0x00, // shared 0 = +1.0
    ];
    let data_base = gvar.len();
    let mut add_glyph = |idx: usize, chunk: &[u8]| {
        let off = (gvar.len() - data_base) / 2;
        gvar[20 + idx * 2..22 + idx * 2]
            .copy_from_slice(&u16::try_from(off).unwrap().to_be_bytes());
        gvar.extend_from_slice(chunk);
        if (gvar.len() - data_base) % 2 != 0 {
            gvar.push(0);
        }
        let end = (gvar.len() - data_base) / 2;
        gvar[20 + (idx + 1) * 2..22 + (idx + 1) * 2]
            .copy_from_slice(&u16::try_from(end).unwrap().to_be_bytes());
    };

    // g1 tuple 1 (shared 0, shared points sentinel 0x00):
    //   x: zero x4 (0x83), i8 x4 (3, 10, -20, 30, 40), i16 x4 (0x43, 300, -400, 500, -600)
    //   y: i8 x4 (3, 1, 2, 3, 4), zero x4 (0x83), i8 x4 (3, -5, 6, -7, 8)
    let mut t1_data = vec![0x83, 3, 10, (-20i8).cast_unsigned(), 30, 40, 0x43];
    for v in [300i16, -400, 500, -600] {
        t1_data.extend_from_slice(&v.to_be_bytes());
    }
    t1_data.extend_from_slice(&[
        3,
        1,
        2,
        3,
        4,
        0x83,
        3,
        (-5i8).cast_unsigned(),
        6,
        (-7i8).cast_unsigned(),
        8,
    ]);
    // g1 tuple 2 (shared 0 + private points header 0x00):
    //   x: zero x8 (0x87), i8 x4 (3, 2, 4, 6, 8)
    //   y: zero x12 (0x8b)
    let t2_data = vec![0x00, 0x87, 3, 2, 4, 6, 8, 0x8b];
    let mut g1_bytes = Vec::new();
    g1_bytes.extend_from_slice(&[0x80, 0x02]); // shared points + 2 tuples
    let sdo1 = 4 + 4 + 4;
    g1_bytes.extend_from_slice(&u16::try_from(sdo1).unwrap().to_be_bytes());
    g1_bytes.extend_from_slice(&u16::try_from(t1_data.len()).unwrap().to_be_bytes());
    g1_bytes.extend_from_slice(&0u16.to_be_bytes());
    g1_bytes.extend_from_slice(&u16::try_from(t2_data.len()).unwrap().to_be_bytes());
    g1_bytes.extend_from_slice(&0x2000u16.to_be_bytes());
    g1_bytes.push(0x00); // shared points all
    g1_bytes.extend_from_slice(&t1_data);
    g1_bytes.extend_from_slice(&t2_data);
    add_glyph(1, &g1_bytes);

    // g2: 2 tuples: tuple 1 all-points (x: i8 x12 = +10, y: zero x12),
    //   tuple 2 private point [0, 8] (pt 0 and pt 8 phantom0): x=[20, 4], y=[0, 0].
    let g2_t1: Vec<u8> = [11u8]
        .into_iter()
        .chain(core::iter::repeat_n(10u8, 12))
        .chain([0x8b])
        .collect();
    let g2_t2 = vec![2, 1, 0, 8, 1, 20, 4, 0x81];
    let mut g2_bytes = Vec::new();
    g2_bytes.extend_from_slice(&[0x80, 0x02]);
    g2_bytes.extend_from_slice(&u16::try_from(12).unwrap().to_be_bytes());
    g2_bytes.extend_from_slice(&u16::try_from(g2_t1.len()).unwrap().to_be_bytes());
    g2_bytes.extend_from_slice(&0u16.to_be_bytes());
    g2_bytes.extend_from_slice(&u16::try_from(g2_t2.len()).unwrap().to_be_bytes());
    g2_bytes.extend_from_slice(&0x2000u16.to_be_bytes());
    g2_bytes.push(0x00);
    g2_bytes.extend_from_slice(&g2_t1);
    g2_bytes.extend_from_slice(&g2_t2);
    add_glyph(2, &g2_bytes);

    // g3: truncated all-points tuple (missing y deltas).
    let g3_t1 = vec![0x8b]; // x only
    let mut g3_bytes = Vec::new();
    g3_bytes.extend_from_slice(&[0x80, 0x01, 0, 8]);
    g3_bytes.extend_from_slice(&u16::try_from(g3_t1.len()).unwrap().to_be_bytes());
    g3_bytes.extend_from_slice(&0u16.to_be_bytes());
    g3_bytes.push(0x00);
    g3_bytes.extend_from_slice(&g3_t1);
    add_glyph(3, &g3_bytes);

    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let mut loc = Location::from_normalized_2_14(&font, &[0x2000]); // 0.5
    loc.prepare(&font);
    let inst = font.instance(&loc);

    // Expected deltas for g1 at scalar 0.5:
    let exp_x = [0, 0, 0, 0, 10, -20, 30, 40, 302, -396, 506, -592];
    let exp_y = [1, 2, 3, 4, 0, 0, 0, 0, -5, 6, -7, 8];

    let mut hb_full = [sofel_font::var::gvar::Point::default(); 12];
    hb_full[7].end = true;
    let mut hb_only = hb_full;
    let mut hb_scratch = sofel_font::var::gvar::HbScratch::default();
    let mut budget = 1 << 20;
    assert_eq!(
        inst.apply_gvar_hb(1, &mut hb_full, &mut hb_scratch, false, &mut budget),
        Ok(true)
    );
    assert_eq!(
        inst.apply_gvar_hb(1, &mut hb_only, &mut hb_scratch, true, &mut budget),
        Ok(true)
    );
    for i in 0..12 {
        assert_eq!(hb_full[i].x, exp_x[i] as f32 * 0.5, "hb_full x[{i}]");
        assert_eq!(hb_full[i].y, exp_y[i] as f32 * 0.5, "hb_full y[{i}]");
    }
    assert_eq!(hb_full[8..], hb_only[8..]);

    let pts = [sofel_geom::Point { x: 10, y: 20 }; 8];
    let ph = [sofel_geom::Point::default(); 4];
    let mut ft_scratch = sofel_font::var::gvar::FtScratch::default();
    assert_eq!(
        inst.ft_gvar_deltas_points(1, &pts, &ph, || core::iter::once(7usize), &mut ft_scratch),
        Ok(true)
    );
    for i in 0..12 {
        assert_eq!(
            ft_scratch.deltas()[i],
            [exp_x[i] * 0x8000, exp_y[i] * 0x8000],
            "ft g1[{i}]"
        );
    }

    // Glyph 2: all-points followed by private-points IUP (unreferenced contour points 1..8 get IUP delta 20*0.5 = 10 on top of all-points 10*0.5 = 5).
    let mut hb2 = [sofel_font::var::gvar::Point::default(); 12];
    hb2[7].end = true;
    let mut hb2_only = hb2;
    assert_eq!(
        inst.apply_gvar_hb(2, &mut hb2, &mut hb_scratch, false, &mut budget),
        Ok(true)
    );
    assert_eq!(
        inst.apply_gvar_hb(2, &mut hb2_only, &mut hb_scratch, true, &mut budget),
        Ok(true)
    );
    for (i, pt) in hb2.iter().enumerate().take(8) {
        assert_eq!(pt.x, 15.0, "hb2 x[{i}]");
    }
    assert_eq!(hb2[8..], hb2_only[8..]);
    assert_eq!(hb2[8].x, 7.0);

    assert_eq!(
        inst.ft_gvar_deltas_points(2, &pts, &ph, || core::iter::once(7usize), &mut ft_scratch),
        Ok(true)
    );
    for (i, d) in ft_scratch.deltas().iter().enumerate().take(8) {
        assert_eq!(d[0], 15 << 16, "ft g2[{i}]");
    }
    assert_eq!(ft_scratch.deltas()[8][0], 7 << 16);

    // Glyph 3: truncated y deltas must return InvalidData.
    let mut hb3 = [sofel_font::var::gvar::Point::default(); 12];
    assert_eq!(
        inst.apply_gvar_hb(3, &mut hb3, &mut hb_scratch, false, &mut budget),
        Err(sofel_font::var::gvar::GvarError::InvalidData)
    );
    assert_eq!(
        inst.ft_gvar_deltas_points(3, &pts, &ph, || core::iter::once(7usize), &mut ft_scratch),
        Err(sofel_font::var::gvar::GvarError::InvalidData)
    );
}

#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0448_i2_intermediate_zero_coord_scalar_parity() {
    let mut tables = sample_tables_with_glyf();
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .tag(b"wdth")
        .i32(75 << 16)
        .i32(100 << 16)
        .i32(125 << 16)
        .u16(0)
        .u16(256)
        .done();
    let mut fvar = fvar;
    fvar[14..16].copy_from_slice(&12u16.to_be_bytes());
    tables.push((b"fvar", fvar));

    // 2 axes, 1 glyph (g1, 8 points = 4 outline + 4 phantom), 2 intermediate tuples:
    //   tuple 0: peak=(0.5, 1.0), start=(0.25, 0.5), end=(1.0, 1.0) -> coord=(0.5, 0.0) gives scalar=0!
    //   tuple 1: peak=(0.5, 0.0), start=(0.0, 0.0), end=(1.0, 0.0) -> coord=(0.5, 0.0) gives scalar=1.0!
    let t0_data = [3u8, 99, 99, 99, 99, 3, 99, 99, 99, 99, 0x83];
    let t1_data = [7u8, 10, 20, 30, 40, 0, 0, 0, 0, 0x87];
    let mut g1 = Vec::new();
    g1.extend_from_slice(&[0x80, 0x02]);
    let sdo = 4 + 2 * (4 + 4 + 8);
    g1.extend_from_slice(&u16::try_from(sdo).unwrap().to_be_bytes());
    // tuple 0 header (embedded + intermediate)
    g1.extend_from_slice(&u16::try_from(t0_data.len()).unwrap().to_be_bytes());
    g1.extend_from_slice(&0xC000u16.to_be_bytes());
    for v in [0x2000i16, 0x4000, 0x1000, 0x2000, 0x4000, 0x4000] {
        g1.extend_from_slice(&v.to_be_bytes());
    }
    // tuple 1 header (embedded + intermediate)
    g1.extend_from_slice(&u16::try_from(t1_data.len()).unwrap().to_be_bytes());
    g1.extend_from_slice(&0xC000u16.to_be_bytes());
    for v in [0x2000i16, 0, 0, 0, 0x4000, 0] {
        g1.extend_from_slice(&v.to_be_bytes());
    }
    g1.push(0x00);
    g1.extend_from_slice(&t0_data);
    g1.extend_from_slice(&t1_data);
    if g1.len() % 2 != 0 {
        g1.push(0);
    }

    let mut gvar = vec![
        0, 1, 0, 0, 0, 2, 0, 0, // v1.0, 2 axes, 0 shared
        0, 0, 0, 26, // shared at 26
        0, 2, 0, 0, // 2 glyphs, short offsets
        0, 0, 0, 26, // glyph data at 26
        0, 0, 0, 0, 0, 0, // 3 offsets
    ];
    let g1_words = u16::try_from(g1.len() / 2).unwrap();
    gvar[24..26].copy_from_slice(&g1_words.to_be_bytes());
    gvar.extend_from_slice(&g1);
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(t, _)| **t);

    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let mut loc = Location::from_normalized_2_14(&font, &[0x2000, 0]);
    loc.prepare(&font);
    let inst = font.instance(&loc);

    let pts = [sofel_geom::Point { x: 0, y: 0 }; 4];
    let ph = [sofel_geom::Point::default(); 4];
    let mut ft_scratch = sofel_font::var::gvar::FtScratch::default();
    assert_eq!(
        inst.ft_gvar_deltas_points(1, &pts, &ph, || core::iter::once(3usize), &mut ft_scratch),
        Ok(true)
    );
    assert_eq!(ft_scratch.deltas()[0], [10 << 16, 0]);
    assert_eq!(ft_scratch.deltas()[3], [40 << 16, 0]);

    let mut hb_pts = [sofel_font::var::gvar::Point::default(); 8];
    hb_pts[3].end = true;
    let mut hb_scratch = sofel_font::var::gvar::HbScratch::default();
    let mut budget = 1 << 20;
    assert_eq!(
        inst.apply_gvar_hb(1, &mut hb_pts, &mut hb_scratch, false, &mut budget),
        Ok(true)
    );
    assert_eq!(hb_pts[0].x, 10.0);
    assert_eq!(hb_pts[3].x, 40.0);
}

#[test]
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn adr0448_i3_hb_glyf_metrics_and_unscaled_component_parity() {
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let head = Buf::new()
        .u32(0x0001_0000)
        .u32(0x0001_0000)
        .u32(0)
        .u32(0x5F0F_3CF5)
        .u16(0)
        .u16(1000)
        .i64(0)
        .i64(0)
        .i16(0)
        .i16(0)
        .i16(500)
        .i16(500)
        .u16(0)
        .u16(8)
        .i16(2)
        .i16(1)
        .i16(0)
        .done();
    let maxp = Buf::new()
        .u32(0x0001_0000)
        .u16(3)
        .u16(8)
        .u16(2)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .done();
    let hhea = Buf::new()
        .u32(0x0001_0000)
        .i16(800)
        .i16(-200)
        .i16(0)
        .u16(600)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(1)
        .i16(0)
        .i16(0)
        .i64(0)
        .i16(0)
        .u16(3)
        .done();
    // g1 has lsb=10 while xMin=30 (shift=20); g2 has lsb=50 while xMin=0 (shift=-50).
    let hmtx = Buf::new()
        .u16(500)
        .i16(0)
        .u16(600)
        .i16(10)
        .u16(600)
        .i16(50)
        .done();
    // g1: rectangle [30..130, 0..100]
    let g1 = vec![
        0,
        1,
        0,
        30,
        0,
        0,
        0,
        130,
        0,
        100, // header
        0,
        3, // endPts
        0,
        0, // instrLen
        0x01 | 0x02 | 0x10 | 0x20,
        0x01 | 0x02 | 0x10 | 0x20,
        0x01 | 0x04 | 0x10 | 0x20,
        0x01 | 0x02 | 0x20,
        30,
        100,
        100, // x: +30, +100, same, -100
        100, // y: same, same, +100, same
    ];
    // g2: 3 components of g1:
    //  c0: USE_MY_METRICS, unscaled, dx=20, dy=10
    //  c1: no USE_MY_METRICS, unscaled, dx=0, dy=0
    //  c2: no USE_MY_METRICS, scale=0.5 (0x2000), dx=200, dy=50
    let g2 = Buf::new()
        .i16(-1)
        .i16(0)
        .i16(0)
        .i16(300)
        .i16(300)
        // c0
        .u16(0x0200 | 0x0002 | 0x0020) // USE_MY_METRICS | ARGS_ARE_XY | MORE
        .u16(1)
        .u8(20)
        .u8(10)
        // c1
        .u16(0x0002 | 0x0020) // ARGS_ARE_XY | MORE
        .u16(1)
        .u8(0)
        .u8(0)
        // c2
        .u16(0x0001 | 0x0002 | 0x0008) // WORDS | ARGS_ARE_XY | WE_HAVE_A_SCALE
        .u16(1)
        .i16(200)
        .i16(50)
        .i16(0x2000) // 0.5
        .done();
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in [&[][..], &g1[..], &g2[..]] {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

    let mut gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared
        0, 0, 0, 28, // shared at 28
        0, 3, 0, 0, // 3 glyphs
        0, 0, 0, 30, // data at 30
        0, 0, 0, 0, 0, 0, 0, 0, // 4 offsets
        0x40, 0x00, // shared 0 = +1.0
    ];
    let data_base = gvar.len();
    let mut add_glyph = |idx: usize, chunk: &[u8]| {
        let off = (gvar.len() - data_base) / 2;
        gvar[20 + idx * 2..22 + idx * 2]
            .copy_from_slice(&u16::try_from(off).unwrap().to_be_bytes());
        gvar.extend_from_slice(chunk);
        if (gvar.len() - data_base) % 2 != 0 {
            gvar.push(0);
        }
        let end = (gvar.len() - data_base) / 2;
        gvar[20 + (idx + 1) * 2..22 + (idx + 1) * 2]
            .copy_from_slice(&u16::try_from(end).unwrap().to_be_bytes());
    };
    // g1: all 8 points dx=+10, dy=+4
    add_glyph(
        1,
        &[
            0, 1, 0, 8, 0, 18, 0, 0, 7, 10, 10, 10, 10, 10, 10, 10, 10, 7, 4, 4, 4, 4, 4, 4, 4, 4,
        ],
    );
    // g2: all 7 points (3 components + 4 phantoms) zero x, zero y except phantom0 x=+8
    add_glyph(2, &[0, 1, 0, 8, 0, 5, 0, 0, 0x82, 0, 8, 0x82, 0x86]);

    let mut tables = vec![
        (b"fvar", fvar),
        (b"glyf", glyf),
        (b"gvar", gvar),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    tables.sort_by_key(|(t, _)| **t);
    let font_bytes = sfnt(&tables);
    let font = Font::new(&font_bytes, 0).unwrap();
    let mut prep = Location::from_normalized_2_14(&font, &[0x2000]); // 0.5
    prep.prepare(&font);
    let unprep = Location::from_normalized_2_14(&font, &[0x2000]);

    let mut s1 = GlyphScratch::default();
    let mut s2 = GlyphScratch::default();
    for gid in [1u32, 2] {
        let e1 = font
            .instance(&prep)
            .glyf_extents_with_scratch(GlyphId(gid), &mut s1);
        let e2 = font
            .instance(&unprep)
            .glyf_extents_with_scratch(GlyphId(gid), &mut s2);
        assert_eq!(e1, e2, "extents gid={gid}");
        assert_eq!(
            font.instance(&prep)
                .varied_glyf_control_box(GlyphId(gid), &mut s1),
            font.instance(&unprep)
                .varied_glyf_control_box(GlyphId(gid), &mut s2),
            "cbox gid={gid}"
        );
    }
    // At 0.5: g1 varied points are [35..135, 2..102], g1 pp1_x = (30 - 10) + 5 = 25.
    // For g2:
    //  c0 (USE_MY_METRICS): [35..135, 2..102] + (20, 10) = [55..155, 12..112]
    //  c1 (dx=0, dy=0): [35..135, 2..102]
    //  c2 (scale=0.5, dx=200, dy=50): [17.5..67.5, 1..51] + (200, 50) = [217.5..267.5, 51..101]
    //  union = [35..267.5, 2..112], shifted left by USE_MY_METRICS pp1_x=25 -> [10..242.5, 2..112].
    let cbox = font
        .instance(&prep)
        .varied_glyf_control_box(GlyphId(2), &mut s1)
        .unwrap();
    assert_eq!(cbox.x_min, 10.0);
    assert_eq!(cbox.x_max, 242.5);
    assert_eq!(cbox.y_min, 2.0);
    assert_eq!(cbox.y_max, 112.0);
}

#[test]
#[allow(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::arithmetic_side_effects
)]
fn adr0450_i4_hb_child_cache_parity_and_boundaries() {
    use std::path::PathBuf;

    // Build a variable glyf font with:
    // - 36 simple glyphs of 500 points each (> 16,384 total points to wrap HbChildCache ring)
    // - composites testing delayed USE_MY_METRICS, 2-way collisions, >64 depth, and budget exhaustion
    let make_simple = |pts: usize| {
        let mut g = Buf::new()
            .i16(1)
            .i16(10)
            .i16(0)
            .i16(1000)
            .i16(100)
            .u16((pts - 1) as u16)
            .u16(0);
        for _ in 0..pts {
            g = g.u8(0x01 | 0x02 | 0x10 | 0x20);
        }
        for i in 0..pts {
            g = g.u8(if i == 0 { 10 } else { 2 });
        }
        g.done()
    };
    let composite = |c0: u16, m0: bool, c1: u16, m1: bool| {
        let f0 = 0x0002 | 0x0020 | if m0 { 0x0200 } else { 0 };
        let f1 = 0x0002 | if m1 { 0x0200 } else { 0 };
        Buf::new()
            .i16(-1)
            .i16(0)
            .i16(0)
            .i16(1000)
            .i16(200)
            .u16(f0)
            .u16(c0)
            .u8(5)
            .u8(7)
            .u16(f1)
            .u16(c1)
            .u8(15)
            .u8(25)
            .done()
    };

    // GIDs 30, 263, 640 all map to bucket 277 under `(g * 0x9E37_79B1 >> 23) & 0x1ff`.
    let mut glyphs = vec![Vec::new()];
    for _ in 1..=36 {
        glyphs.push(make_simple(500));
    }
    glyphs.resize(641, Vec::new());
    glyphs[263] = make_simple(500);
    glyphs[640] = make_simple(500);
    let comp_start = glyphs.len() as u16;
    // comp_start: (1 without USE_MY_METRICS, 2 without)
    glyphs.push(composite(1, false, 2, false));
    // comp_start + 1: (1 WITH USE_MY_METRICS, 3 without) -> tests delayed USE_MY_METRICS
    glyphs.push(composite(1, true, 3, false));
    // comp_start + 2..4: genuine 2-way collision & eviction on bucket 277 (30, 263, 640)
    glyphs.push(composite(30, false, 263, false));
    glyphs.push(composite(640, true, 30, false));
    // Ring wrap across 1..=36
    for pair in 0..18u16 {
        let a = 1 + (pair * 2) % 36;
        let b = 1 + (pair * 2 + 1) % 36;
        glyphs.push(composite(a, pair % 2 == 0, b, false));
    }
    let comp_end = glyphs.len() as u16;
    // Deep chain (> 64 depth = MAX_DEPTH) ending at simple glyph 1
    let deep_start = glyphs.len() as u16;
    for d in 0..68u16 {
        let target = if d == 0 { 1 } else { deep_start + d - 1 };
        glyphs.push(
            Buf::new()
                .i16(-1)
                .i16(0)
                .i16(0)
                .i16(100)
                .i16(100)
                .u16(0x0002)
                .u16(target)
                .u8(0)
                .u8(0)
                .done(),
        );
    }
    let deep_gid = glyphs.len() as u32 - 1;

    let n_glyphs = glyphs.len() as u16;
    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let mut maxp = vec![0u8; 32];
    maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&n_glyphs.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea[34..36].copy_from_slice(&n_glyphs.to_be_bytes());
    let mut hmtx = Vec::new();
    for g in 0..n_glyphs {
        hmtx.extend_from_slice(&(500u16 + g).to_be_bytes());
        hmtx.extend_from_slice(&((g as i16) * 2 - 10).to_be_bytes());
    }
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in &glyphs {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(400 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let mut gvar = vec![0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0];
    let shared_off = 20 + (usize::from(n_glyphs) + 1) * 4;
    gvar[8..12].copy_from_slice(&(shared_off as u32).to_be_bytes());
    gvar[12..14].copy_from_slice(&n_glyphs.to_be_bytes());
    gvar[14..16].copy_from_slice(&1u16.to_be_bytes());
    let data_off = shared_off + 2;
    gvar[16..20].copy_from_slice(&(data_off as u32).to_be_bytes());
    gvar.resize(data_off, 0);
    gvar[shared_off..shared_off + 2].copy_from_slice(&0x4000i16.to_be_bytes());
    for g in 0..n_glyphs {
        let off = gvar.len() - data_off;
        gvar[20 + usize::from(g) * 4..24 + usize::from(g) * 4]
            .copy_from_slice(&(off as u32).to_be_bytes());
        if (1..=36).contains(&g) || g == 263 || g == 640 {
            let mut deltas = Vec::new();
            let mut rem = 504usize;
            while rem > 0 {
                let n = rem.min(64);
                deltas.push((n - 1) as u8);
                deltas.extend(core::iter::repeat_n(4u8, n));
                rem -= n;
            }
            let mut rem = 504usize;
            while rem > 0 {
                let n = rem.min(64);
                deltas.push((n - 1) as u8);
                deltas.extend(core::iter::repeat_n(2u8, n));
                rem -= n;
            }
            let mut chunk = vec![0, 1, 0, 8];
            chunk.extend_from_slice(&(deltas.len() as u16).to_be_bytes());
            chunk.extend_from_slice(&0u16.to_be_bytes());
            chunk.extend_from_slice(&deltas);
            gvar.extend_from_slice(&chunk);
        }
    }
    let end = gvar.len() - data_off;
    gvar[20 + usize::from(n_glyphs) * 4..24 + usize::from(n_glyphs) * 4]
        .copy_from_slice(&(end as u32).to_be_bytes());

    let mut tables = vec![
        (b"fvar", fvar),
        (b"glyf", glyf),
        (b"gvar", gvar),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let font1 = Font::new(&bytes, 0).unwrap();
    let copy_bytes = bytes.clone();
    let font2 = Font::new(&copy_bytes, 0).unwrap();

    let mut loc500 = Location::new(
        &font1,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 500.0,
        }],
    );
    loc500.prepare(&font1);
    let mut loc750 = Location::new(
        &font1,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 750.0,
        }],
    );
    loc750.prepare(&font1);
    let loc_f2 = Location::new(
        &font2,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 600.0,
        }],
    );

    let mut reused = GlyphScratch::default();
    for inst in [
        font1.instance(&loc500),
        font1.instance(&loc750),
        font2.instance(&loc_f2),
        font1.instance(&loc500),
    ] {
        for _ in 0..2 {
            for gid in u32::from(comp_start)..u32::from(comp_end) {
                let mut fresh = GlyphScratch::default();
                assert_eq!(
                    inst.glyf_extents_with_scratch(GlyphId(gid), &mut reused),
                    inst.glyf_extents_with_scratch(GlyphId(gid), &mut fresh),
                    "extents mismatch gid={gid}"
                );
                assert_eq!(
                    inst.varied_glyf_control_box(GlyphId(gid), &mut reused),
                    inst.varied_glyf_control_box(GlyphId(gid), &mut fresh),
                    "cbox mismatch gid={gid}"
                );
            }
        }
        reused.clear();
    }

    // Exceeding MAX_DEPTH (64) must still return None even after child gid 1 is cached.
    let inst = font1.instance(&loc500);
    inst.glyf_extents_with_scratch(GlyphId(u32::from(comp_start) + 1), &mut reused)
        .unwrap();
    assert_eq!(
        inst.glyf_extents_with_scratch(GlyphId(deep_gid), &mut reused),
        None
    );
    assert_eq!(
        inst.glyf_extents_with_scratch(GlyphId(deep_gid), &mut GlyphScratch::default()),
        None
    );

    // Real variable fonts parity check (wght=500).
    let root = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"));
    for rel in [
        "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
        "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
    ] {
        let path = root.join(rel);
        let Ok(data) = std::fs::read(&path) else {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "missing {}",
                path.display()
            );
            continue;
        };
        let font = Font::new(&data, 0).unwrap();
        let mut loc = Location::new(
            &font,
            None,
            &[Variation {
                tag: Tag::new(b"wght"),
                value: 500.0,
            }],
        );
        loc.prepare(&font);
        let inst = font.instance(&loc);
        let mut reused = GlyphScratch::default();
        for pass in 0..2 {
            for gid in 0..font.num_glyphs() {
                let mut fresh = GlyphScratch::default();
                assert_eq!(
                    inst.glyf_extents_with_scratch(GlyphId(gid), &mut reused),
                    inst.glyf_extents_with_scratch(GlyphId(gid), &mut fresh),
                    "{rel} pass={pass} gid={gid}"
                );
            }
        }
    }
}
