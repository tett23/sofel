//! Integration tests for ADR 0467 I2:
//! `ShapePlan::new` fast paths (`AatTables::collect`, empty `FeatureVariations`
//! skip, `Gdef::from_table` table length reuse, and empty `lookup_bits` skip)
//! match `ShapePlan::new_with_full_layout` / `with_eager_lookups()`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::build::{Buf, sfnt};

fn shape_text(font: &Font<'_>, plan: &ShapePlan<'_>, text: &str) -> Vec<(u32, i32)> {
    let mut buf = UnicodeBuffer::new();
    buf.set_flags(BufferFlags::DEFAULT);
    buf.push_utf8(text.as_bytes(), 0, None);
    let g = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    g.glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| (i.glyph, p.x_advance))
        .collect()
}

#[test]
fn adr0467_i2_plan_fast_paths_match_eager_across_fv_and_aat_boundaries() {
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };

    // 1. GSUB with FeatureVariations v1.0 matching default coordinate 0 (range [-0.5, 0.5]),
    //    no GPOS (empty lookup_bits), plus duplicate out-of-bounds `trak` before a valid `trak`.
    let lookup0 = support::lookup(1, 0, vec![support::single_subst(&[(1, 2)])]);
    let lookup1 = support::lookup(1, 0, vec![support::single_subst(&[(1, 3)])]);
    let no_fv_gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"liga", vec![0])],
        &[lookup0, lookup1],
    );
    let mut gsub = no_fv_gsub.clone();
    // Patch GSUB header to v1.1 with FeatureVariations appended at the end.
    let fv_off = gsub.len() as u32;
    gsub[0..4].copy_from_slice(&0x0001_0001u32.to_be_bytes());
    let mut rest = gsub.split_off(10);
    // Shift ScriptList/FeatureList/LookupList offsets by +4 for the 4-byte FeatureVariations offset.
    for slot in [4usize, 6, 8] {
        let off = u16::from_be_bytes([gsub[slot], gsub[slot + 1]]);
        if off != 0 {
            let shifted = off + 4;
            gsub[slot..slot + 2].copy_from_slice(&shifted.to_be_bytes());
        }
    }
    let fv_off = fv_off + 4;
    gsub.extend_from_slice(&fv_off.to_be_bytes());
    gsub.append(&mut rest);

    // Build FeatureVariations v1.0: 1 record, ConditionSet with 1 ConditionFormat1 (axis 0, [-0.5, 0.5]),
    // FeatureTableSubstitution replacing feature 0 with lookup 1.
    let fv = Buf::new()
        .u32(0x0001_0000)
        .u32(1) // recordCount = 1
        .u32(16) // conditionSetOffset
        .u32(30) // featureTableSubstitutionOffset
        // ConditionSet at +16: count=1, condOffset=6 (at +22)
        .u16(1)
        .u32(6)
        // ConditionFormat1 at +22 (8 bytes): fmt=1, axis=0, min=-0.5 (-8192), max=+0.5 (+8192)
        .u16(1)
        .u16(0)
        .i16(-8192)
        .i16(8192)
        // FeatureTableSubstitution at +30: version=1.0 (4), count=1 (2), featIdx=0 (2), altFeatOff=12 (4)
        .u32(0x0001_0000)
        .u16(1)
        .u16(0)
        .u32(12)
        // Alternate Feature at +42: featureParams=0, lookupCount=1, lookupIndex=1
        .u16(0)
        .u16(1)
        .u16(1)
        .done();
    gsub.extend_from_slice(&fv);

    let trak = Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .done();
    let mut tables = vec![
        (
            b"cmap",
            support::build::cmap(&[(3, 10, support::build::cmap12_13(12, &[(0x61, 0x61, 1)]))]),
        ),
        (
            b"head",
            support::build::head(support::build::HeadSpec::default()),
        ),
        (b"hhea", support::build::hhea(4)),
        (b"hmtx", support::build::hmtx(&[(500, 0); 4], &[])),
        (b"maxp", support::build::maxp05(4)),
        (b"GSUB", gsub),
        (b"trak", trak.clone()),
        (b"trak", trak),
    ];
    // Corrupt first `trak` record offset after building sfnt so AatTables::collect preserves first-match None.
    let mut bytes = sfnt(&tables);
    // Record 6 (index 6) starts at 12 + 6 * 16 = 108; offset is at 108 + 8 = 116.
    assert_eq!(&bytes[108..112], b"trak");
    bytes[116..120].copy_from_slice(&0x7FFF_FFFFu32.to_be_bytes());

    let font = Font::new(&bytes, 0).unwrap();
    let fast = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = fast.clone().with_eager_lookups();
    // FeatureVariations matches default location (0 is in [-0.5, 0.5]) -> glyph 1 + 2 = glyph 3.
    let out_fast = shape_text(&font, &fast, "a");
    let out_eager = shape_text(&font, &eager, "a");
    assert_eq!(out_fast, vec![(3, 500)]);
    assert_eq!(out_fast, out_eager);

    // 2. Font without FeatureVariations and without GPOS (empty lookup_bits).
    tables.retain(|(tag, _)| *tag != b"trak" && *tag != b"GSUB");
    tables.push((b"GSUB", no_fv_gsub));
    let gdef = support::gdef(&[(1, 1)]);
    tables.push((b"GDEF", gdef));
    let no_fv_bytes = sfnt(&tables);
    let no_fv_font = Font::new(&no_fv_bytes, 0).unwrap();
    let p1 = ShapePlan::new(no_fv_font.default_instance(), props, &[]);
    let p2 = p1.clone().with_eager_lookups();
    let out1 = shape_text(&no_fv_font, &p1, "a");
    assert_eq!(out1, vec![(2, 500)]);
    assert_eq!(out1, shape_text(&no_fv_font, &p2, "a"));
}
