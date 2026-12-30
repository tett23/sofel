//! HarfBuzz's glyph boxes for CFF and CFF2 (ADR 0021, "HarfBuzzの箱").
//! The expected values follow HarfBuzz 15.1.0; `sofel-conformance`
//! checks the same fonts against `hb-dump`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::{Location, Variation};
use sofel_font::{Font, GlyphExtents, GlyphScratch, HbCff2, HbScale};
use sofel_geom::PointF;
use sofel_outline::{HbExtents, HbOutlineCommand, cff2_extents_at};

pub const RMOVETO: u16 = 21;
pub const RLINETO: u16 = 5;
pub const RRCURVETO: u16 = 8;
pub const ENDCHAR: u16 = 14;
pub const CALLSUBR: u16 = 10;
pub const RETURN: u16 = 11;

fn ext(x_bearing: i32, y_bearing: i32, width: i32, height: i32) -> GlyphExtents {
    GlyphExtents {
        x_bearing,
        y_bearing,
        width,
        height,
    }
}

/// A CFF font whose glyphs are `charstrings`, with local subroutines.
fn cff_font(charstrings: Vec<Vec<u8>>, lsubrs: Vec<Vec<u8>>) -> Vec<u8> {
    let n = charstrings.len() as u16;
    let mut s = Cff1Spec::new(charstrings);
    s.lsubrs = lsubrs;
    otto_font(n, vec![(b"CFF ", cff1(&s))])
}

fn boxes(data: &[u8]) -> Vec<Option<GlyphExtents>> {
    let font = Font::new(data, 0).unwrap();
    let e = HbExtents::new(font.default_instance());
    (0..font.num_glyphs())
        .map(|g| e.glyph_extents(GlyphId(g)))
        .collect()
}

fn one(items: &[Cs]) -> Option<GlyphExtents> {
    boxes(&cff_font(vec![charstring(items)], vec![]))[0]
}

#[test]
fn control_points_are_in_the_box() {
    use Cs::*;
    // From (10, 20) a curve whose control points reach x 110 and y 220.
    let e = one(&[
        I(10),
        I(20),
        Op(RMOVETO),
        I(100),
        I(200),
        I(0),
        I(0),
        I(-50),
        I(-150),
        Op(RRCURVETO),
        Op(ENDCHAR),
    ]);
    assert_eq!(e, Some(ext(10, 220, 100, -200)));
}

#[test]
fn move_only_paths_are_not_in_the_box() {
    use Cs::*;
    let e = one(&[
        I(-500),
        I(-500),
        Op(RMOVETO),
        I(510),
        I(520),
        Op(RMOVETO),
        I(10),
        I(10),
        Op(RLINETO),
        Op(ENDCHAR),
    ]);
    assert_eq!(e, Some(ext(10, 30, 10, -10)));
    // Only moves: an empty box, both axes 0.
    let e = one(&[I(5), I(5), Op(RMOVETO), Op(ENDCHAR)]);
    assert_eq!(e, Some(ext(0, 0, 0, 0)));
}

#[test]
fn an_empty_axis_is_zero() {
    use Cs::*;
    // A horizontal line: no height.
    let e = one(&[
        I(10),
        I(20),
        Op(RMOVETO),
        I(30),
        I(0),
        Op(RLINETO),
        Op(ENDCHAR),
    ]);
    assert_eq!(e, Some(ext(10, 0, 30, 0)));
}

#[test]
fn edges_round_half_up_on_the_double() {
    use Cs::*;
    // x 300 + 0x7FFF/65536 rounds to 300 (through float it would be
    // 300.5 and then 301); y -0.5 rounds up to 0.
    let e = one(&[
        F((300 << 16) | 0x7FFF),
        F(-0x8000),
        Op(RMOVETO),
        I(10),
        I(10),
        Op(RLINETO),
        Op(ENDCHAR),
    ]);
    assert_eq!(e, Some(ext(300, 10, 10, -10)));
}

#[test]
fn seac_merges_base_and_moved_accent() {
    use Cs::*;
    // The ISOAdobe charset: glyph 34 is "A" (code 65), glyph 1 is
    // "space"... use "A" (65) as base and "grave" (code 193, SID 124) as
    // accent: glyph 124.
    let mut cs = vec![charstring(&[Op(ENDCHAR)]); 125];
    cs[34] = charstring(&[
        I(0),
        I(0),
        Op(RMOVETO),
        I(100),
        I(100),
        Op(RLINETO),
        Op(ENDCHAR),
    ]);
    cs[124] = charstring(&[
        I(0),
        I(0),
        Op(RMOVETO),
        I(10),
        I(10),
        Op(RLINETO),
        Op(ENDCHAR),
    ]);
    cs[1] = charstring(&[I(50), I(200), I(65), I(193), Op(ENDCHAR)]);
    // A seac component that is itself a seac fails.
    cs[2] = charstring(&[I(0), I(0), I(65), I(66), Op(ENDCHAR)]);
    cs[35] = charstring(&[I(0), I(0), I(65), I(193), Op(ENDCHAR)]);
    // A code without a glyph fails.
    cs[3] = charstring(&[I(0), I(0), I(65), I(0), Op(ENDCHAR)]);
    let data = cff_font(cs, vec![]);
    let b = boxes(&data);
    assert_eq!(b[1], Some(ext(0, 210, 100, -210)));
    assert_eq!(b[2], None);
    assert_eq!(b[3], None);
    let font = Font::new(&data, 0).unwrap();
    let path = HbExtents::new(font.default_instance())
        .cff_glyph_path(GlyphId(1), &sofel_font::HbScale::unscaled(&font))
        .unwrap();
    assert_eq!(
        path,
        vec![
            HbOutlineCommand::MoveTo(PointF::new(0.0, 0.0)),
            HbOutlineCommand::LineTo(PointF::new(100.0, 100.0)),
            HbOutlineCommand::LineTo(PointF::new(0.0, 0.0)),
            HbOutlineCommand::Close,
            HbOutlineCommand::MoveTo(PointF::new(50.0, 200.0)),
            HbOutlineCommand::LineTo(PointF::new(60.0, 210.0)),
            HbOutlineCommand::LineTo(PointF::new(50.0, 200.0)),
            HbOutlineCommand::Close,
        ]
    );
}

#[test]
fn subroutine_nesting_ten_and_eleven() {
    use Cs::*;
    // Subroutine k calls k + 1; the last draws. Local bias 107.
    let chain = |depth: usize| {
        let mut subrs: Vec<Vec<u8>> = (0..depth - 1)
            .map(|k| charstring(&[I(k as i32 + 1 - 107), Op(CALLSUBR), Op(RETURN)]))
            .collect();
        subrs.push(charstring(&[I(1), I(1), Op(RLINETO), Op(RETURN)]));
        let g = charstring(&[I(0), I(0), Op(RMOVETO), I(-107), Op(CALLSUBR), Op(ENDCHAR)]);
        boxes(&cff_font(vec![g], subrs))[0]
    };
    assert_eq!(chain(10), Some(ext(0, 1, 1, -1)));
    assert_eq!(chain(11), None);
}

#[test]
fn operator_limit() {
    use Cs::*;
    // Each `I(0) I(0) rlineto` is three operators: n of them plus the
    // move (3) and endchar (1).
    let glyph = |n: usize| {
        let mut items = vec![I(0), I(0), Op(RMOVETO)];
        for _ in 0..n {
            items.extend([I(0), I(0), Op(RLINETO)]);
        }
        items.push(Op(ENDCHAR));
        charstring(&items)
    };
    // 3 + 3 * 66665 + 1 = 199999 operators pass; one more line fails.
    let b = boxes(&cff_font(vec![glyph(66665), glyph(66666)], vec![]));
    assert_eq!(b[0], Some(ext(0, 0, 0, 0)));
    assert_eq!(b[1], None);
}

#[test]
fn a_charstring_without_endchar_fails_in_cff() {
    use Cs::*;
    assert_eq!(
        one(&[I(0), I(0), Op(RMOVETO), I(5), I(5), Op(RLINETO)]),
        None
    );
    // Arithmetic operators are unknown: they clear the stack.
    assert_eq!(
        one(&[I(1), I(2), Op(0x0C0A), I(5), I(5), Op(RLINETO), Op(ENDCHAR)]),
        Some(ext(0, 5, 5, -5))
    );
}

fn cff2_font(spec: &Cff2Spec, extra: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    let mut tables = vec![(b"CFF2", cff2(spec))];
    tables.extend(extra);
    otto_font(spec.charstrings.len() as u16, tables)
}

#[test]
fn cff2_blend_keeps_the_default() {
    use Cs::*;
    // Two regions: blend takes 1 default and 2 deltas per value.
    let vs = item_variation_store(1, &[vec![(0, 0, 0)], vec![(-1, 1, 1)]], &[vec![0, 1]]);
    let g = charstring(&[
        I(0),
        I(0),
        Op(RMOVETO),
        I(100),
        I(50),
        I(500),
        I(500),
        I(-70),
        I(70),
        I(2),
        Op(16),
        Op(RLINETO),
    ]);
    let spec = Cff2Spec {
        charstrings: vec![g],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(vs),
        ..Default::default()
    };
    let b = boxes(&cff2_font(&spec, vec![]));
    assert_eq!(b[0], Some(ext(0, 50, 100, -50)));
    // Too few operands for the blend fail.
    let g = charstring(&[I(0), I(0), I(5), I(2), Op(16), Op(RLINETO)]);
    let spec = Cff2Spec {
        charstrings: vec![g],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(item_variation_store(1, &[vec![(0, 0, 0)]], &[vec![0]])),
        ..Default::default()
    };
    assert_eq!(boxes(&cff2_font(&spec, vec![]))[0], None);
}

#[test]
fn cff2_ends_without_endchar_and_falls_back_to_cff() {
    use Cs::*;
    let g = charstring(&[I(0), I(0), Op(RMOVETO), I(7), I(9), Op(RLINETO)]);
    let spec = Cff2Spec {
        charstrings: vec![g.clone()],
        fds: vec![(Vec::new(), Vec::new())],
        ..Default::default()
    };
    assert_eq!(boxes(&cff2_font(&spec, vec![]))[0], Some(ext(0, 9, 7, -9)));
    // A CFF2 table HarfBuzz rejects (no FDArray count match: an FDSelect
    // that is broken) leaves the CFF table.
    let bad = Cff2Spec {
        charstrings: vec![g],
        fds: vec![(Vec::new(), Vec::new()), (Vec::new(), Vec::new())],
        fd_select: vec![3, 0, 1, 0, 0, 0, 0, 9],
        ..Default::default()
    };
    let cff = cff1(&Cff1Spec::new(vec![charstring(&[
        I(0),
        I(0),
        Op(RMOVETO),
        I(3),
        I(4),
        Op(RLINETO),
        Op(ENDCHAR),
    ])]));
    let b = boxes(&cff2_font(&bad, vec![(b"CFF ", cff)]));
    assert_eq!(b[0], Some(ext(0, 4, 3, -4)));
}

#[test]
fn adr0027_i04_cff2_blend_changes_harfbuzz_box() {
    use Cs::*;
    let store = item_variation_store(1, &[vec![(0, 0x4000, 0x4000)]], &[vec![0]]);
    let glyph = charstring(&[
        I(0),
        I(0),
        Op(RMOVETO),
        I(100),
        I(50),
        I(1),
        Op(16),
        I(100),
        Op(RLINETO),
    ]);
    let spec = Cff2Spec {
        charstrings: vec![glyph],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(store),
        ..Default::default()
    };
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let data = cff2_font(&spec, vec![(b"fvar", fvar)]);
    let font = Font::new(&data, 0).unwrap();
    let cff = HbCff2::new(&font).unwrap();
    let default = Location::from_design(&font, &[0.0]);
    let max = Location::from_design(&font, &[1.0]);
    assert_eq!(
        cff2_extents_at(&cff, 0, &font.instance(&default)),
        Some(ext(0, 100, 100, -100))
    );
    assert_eq!(
        cff2_extents_at(&cff, 0, &font.instance(&max)),
        Some(ext(0, 100, 150, -100))
    );
}

#[test]
fn adr0030_i4_cff2_harfbuzz_default_evaluates_zero_peak() {
    use Cs::*;
    let store = item_variation_store(1, &[vec![(0, 0, 0)]], &[vec![0]]);
    let glyph = charstring(&[
        I(0),
        I(0),
        Op(RMOVETO),
        I(100),
        I(50),
        I(1),
        Op(16),
        I(100),
        Op(RLINETO),
    ]);
    let spec = Cff2Spec {
        charstrings: vec![glyph],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(store),
        ..Default::default()
    };
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let data = cff2_font(&spec, vec![(b"fvar", fvar)]);
    let font = Font::new(&data, 0).unwrap();
    let cff = HbCff2::new(&font).unwrap();
    let zero = Location::from_design(&font, &[0.0]);
    assert_eq!(
        cff2_extents_at(&cff, 0, &font.default_instance()),
        Some(ext(0, 100, 150, -100))
    );
    assert_eq!(
        HbExtents::new(font.default_instance()).glyph_extents(GlyphId(0)),
        Some(ext(0, 100, 150, -100))
    );
    assert_eq!(
        cff2_extents_at(&cff, 0, &font.instance(&zero)),
        Some(ext(0, 100, 150, -100))
    );
}

fn var_glyf_test_font(dx: i8) -> Vec<u8> {
    let g1 = simple_glyph(
        &[&[
            Pt::On(10, 0),
            Pt::On(110, 0),
            Pt::On(110, 200),
            Pt::On(10, 200),
        ]],
        false,
        &[],
    );
    let g2 = simple_glyph(
        &[&[Pt::On(0, 50), Pt::On(80, 150), Pt::On(160, 50)]],
        false,
        &[],
    );
    let mut c1 = comp(1, Args::Xy(20, 10));
    c1.flags = USE_MY_METRICS;
    let mut c2 = comp(2, Args::Xy(40, -10));
    c2.flags = SCALED_COMPONENT_OFFSET;
    c2.xf = Xf::Scale(0x2000); // 0.5x
    let g3 = composite_glyph(&[c1, c2], [0, 0, 200, 210], false);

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

    // gvar: 4 glyphs (0 empty, 1 has 8 pts incl phantoms, 2 has 7 pts, 3 has 6 pts incl phantoms)
    let g1_tuple = [2u8, 1, 0, 2, 1, 10, dx.cast_unsigned(), 1, 0, 5]; // private pts 0, 2
    let g2_tuple = [0u8, 6, 0, dx.cast_unsigned(), 0, 0, 0, 0, 0, 0x86]; // all points: pt1 +dx
    let g3_tuple = [0u8, 5, 0, dx.cast_unsigned(), 0, 0, 0, 0, 0x85]; // all points: comp1 +dx

    let make_glyph_var = |tuple: &[u8]| -> Vec<u8> {
        let mut v = Buf::new()
            .u16(1)
            .u16(10)
            .u16(tuple.len() as u16)
            .u16(0x8000 | 0x2000)
            .i16(0x4000)
            .bytes(tuple)
            .done();
        if v.len() % 2 != 0 {
            v.push(0);
        }
        v
    };
    let gv1 = make_glyph_var(&g1_tuple);
    let gv2 = make_glyph_var(&g2_tuple);
    let gv3 = make_glyph_var(&g3_tuple);

    let o0 = 0u32;
    let o1 = 0u32;
    let o2 = (gv1.len() / 2) as u32;
    let o3 = o2 + (gv2.len() / 2) as u32;
    let o4 = o3 + (gv3.len() / 2) as u32;
    let data_offset = 20 + 5 * 2; // header(20) + 5 u16 offsets(10) = 30
    let gvar = Buf::new()
        .u32(0x0001_0000)
        .u16(1)
        .u16(0)
        .u32(data_offset as u32)
        .u16(4)
        .u16(0)
        .u32(data_offset as u32)
        .u16(o0 as u16)
        .u16(o1 as u16)
        .u16(o2 as u16)
        .u16(o3 as u16)
        .u16(o4 as u16)
        .bytes(&gv1)
        .bytes(&gv2)
        .bytes(&gv3)
        .done();

    glyph_font_with(
        &[Vec::new(), g1, g2, g3],
        false,
        false,
        vec![(b"fvar", fvar), (b"gvar", gvar)],
    )
}

#[test]
fn adr0419_i1_i2_with_scratch_matches_glyph_extents_and_scaled() {
    let bytes = var_glyf_test_font(40);
    let font = Font::new(&bytes, 0).unwrap();
    let wght = Variation {
        tag: Tag::new(b"wght"),
        value: 650.0,
    };
    let raw_loc = Location::new(&font, None, &[wght]);
    let mut prep_loc = raw_loc.clone();
    prep_loc.prepare(&font);

    let scales = [
        HbScale::unscaled(&font),
        HbScale::for_font(&font, 16, 16),
        HbScale::for_font(&font, 48, 32),
    ];

    let mut scratch = GlyphScratch::default();
    for boxes in [
        HbExtents::new(font.default_instance()),
        HbExtents::new(font.instance(&raw_loc)),
        HbExtents::new(font.instance(&prep_loc)),
    ] {
        for g in 0..=font.num_glyphs() {
            let gid = GlyphId(g);
            let expected = boxes.glyph_extents(gid);
            let actual = boxes.glyph_extents_with_scratch(gid, &mut scratch);
            assert_eq!(actual, expected, "unscaled glyph {g}");
            let unscaled_scaled = boxes.scaled_glyph_extents_with_scratch(
                gid,
                &HbScale::unscaled(boxes.font()),
                &mut scratch,
            );
            assert_eq!(unscaled_scaled, actual, "unscaled vs scaled glyph {g}");
            for scale in &scales {
                assert_eq!(
                    boxes.scaled_glyph_extents_with_scratch(gid, scale, &mut scratch),
                    boxes.scaled_glyph_extents(gid, scale),
                    "scaled glyph {g}"
                );
            }
        }
    }

    // CFF2 (with variation) and CFF1 fallback parity.
    use Cs::*;
    let store = item_variation_store(1, &[vec![(0, 0x4000, 0x4000)]], &[vec![0]]);
    let cff2_glyph = charstring(&[
        I(0),
        I(0),
        Op(RMOVETO),
        I(100),
        I(50),
        I(1),
        Op(16),
        I(100),
        Op(RLINETO),
    ]);
    let spec = Cff2Spec {
        charstrings: vec![cff2_glyph],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(store),
        ..Default::default()
    };
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let cff2_bytes = cff2_font(&spec, vec![(b"fvar", fvar)]);
    let cff2_font_obj = Font::new(&cff2_bytes, 0).unwrap();
    let cff2_max = Location::from_design(&cff2_font_obj, &[1.0]);
    let cff2_boxes = HbExtents::new(cff2_font_obj.instance(&cff2_max));
    let cff2_scale = HbScale::for_font(&cff2_font_obj, 24, 24);
    for g in [GlyphId(0), GlyphId(1)] {
        assert_eq!(
            cff2_boxes.glyph_extents_with_scratch(g, &mut scratch),
            cff2_boxes.glyph_extents(g)
        );
        assert_eq!(
            cff2_boxes.scaled_glyph_extents_with_scratch(g, &cff2_scale, &mut scratch),
            cff2_boxes.scaled_glyph_extents(g, &cff2_scale)
        );
    }

    let cff1_bytes = cff_font(
        vec![charstring(&[
            I(10),
            I(20),
            Op(RMOVETO),
            I(30),
            I(40),
            Op(RLINETO),
            Op(ENDCHAR),
        ])],
        vec![],
    );
    let cff1_font = Font::new(&cff1_bytes, 0).unwrap();
    let cff1_boxes = HbExtents::new(cff1_font.default_instance());
    let cff1_scale = HbScale::for_font(&cff1_font, 32, 16);
    for g in [GlyphId(0), GlyphId(1)] {
        assert_eq!(
            cff1_boxes.glyph_extents_with_scratch(g, &mut scratch),
            cff1_boxes.glyph_extents(g)
        );
        assert_eq!(
            cff1_boxes.scaled_glyph_extents_with_scratch(g, &cff1_scale, &mut scratch),
            cff1_boxes.scaled_glyph_extents(g, &cff1_scale)
        );
    }
}

#[test]
fn adr0419_i1_i4_scratch_reuse_across_errors_locations_and_fonts() {
    let valid_a = var_glyf_test_font(30);
    let valid_b = var_glyf_test_font(70);

    // Font with truncated simple glyph (glyph 1), composite referencing truncated glyph 1 (glyph 2),
    // valid glyph (glyph 3), and self-cyclic composite glyph (glyph 4).
    let broken_var = glyph_font_with(
        &[
            Vec::new(),
            simple_glyph(
                &[&[Pt::On(0, 0), Pt::On(50, 50), Pt::On(100, 0)]],
                false,
                &[],
            )[..10]
                .to_vec(),
            composite_glyph(&[comp(1, Args::Xy(10, 20))], [0, 0, 100, 50], false),
            simple_glyph(
                &[&[Pt::On(0, 0), Pt::On(80, 0), Pt::On(80, 80), Pt::On(0, 80)]],
                false,
                &[],
            ),
            composite_glyph(&[comp(4, Args::Xy(0, 0))], [0, 0, 10, 10], false),
        ],
        false,
        false,
        vec![(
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
                .i32(400 << 16)
                .i32(400 << 16)
                .i32(900 << 16)
                .u16(0)
                .u16(256)
                .done(),
        )],
    );

    let font_a = Font::new(&valid_a, 0).unwrap();
    let font_b = Font::new(&valid_b, 0).unwrap();
    let font_broken = Font::new(&broken_var, 0).unwrap();
    let wght = Variation {
        tag: Tag::new(b"wght"),
        value: 700.0,
    };
    let wght2 = Variation {
        tag: Tag::new(b"wght"),
        value: 550.0,
    };
    let loc_a1 = Location::new(&font_a, None, &[wght]);
    let loc_a2 = Location::new(&font_a, None, &[wght2]);
    let loc_b = Location::new(&font_b, None, &[wght]);
    let loc_broken = Location::new(&font_broken, None, &[wght]);

    let boxes_a1 = HbExtents::new(font_a.instance(&loc_a1));
    let boxes_a2 = boxes_a1.with_location(&loc_a2);
    let boxes_b = HbExtents::new(font_b.instance(&loc_b));
    let boxes_broken = HbExtents::new(font_broken.instance(&loc_broken));

    let mut scratch = GlyphScratch::default();
    // Warm up on font_a.
    for g in 0..font_a.num_glyphs() {
        assert_eq!(
            boxes_a1.glyph_extents_with_scratch(GlyphId(g), &mut scratch),
            boxes_a1.glyph_extents(GlyphId(g))
        );
    }
    // Hit truncated simple glyph (1), composite failing in child (2), out-of-range glyph (5),
    // self-cyclic composite (4), then valid glyph (3).
    assert_eq!(
        boxes_broken.glyph_extents_with_scratch(GlyphId(1), &mut scratch),
        None
    );
    assert_eq!(
        boxes_broken.glyph_extents_with_scratch(GlyphId(2), &mut scratch),
        None
    );
    assert_eq!(
        boxes_broken.glyph_extents_with_scratch(GlyphId(5), &mut scratch),
        None
    );
    assert_eq!(
        boxes_broken.glyph_extents_with_scratch(GlyphId(4), &mut scratch),
        boxes_broken.glyph_extents(GlyphId(4))
    );
    assert_eq!(
        boxes_broken.glyph_extents_with_scratch(GlyphId(3), &mut scratch),
        boxes_broken.glyph_extents(GlyphId(3))
    );

    // Reuse same dirty scratch across location switch (boxes_a2) and second live variable font (boxes_b).
    for g in 0..font_a.num_glyphs() {
        let gid = GlyphId(g);
        assert_eq!(
            boxes_a2.glyph_extents_with_scratch(gid, &mut scratch),
            boxes_a2.glyph_extents(gid),
            "after error on boxes_a2 glyph {g}"
        );
    }
    for g in 0..font_b.num_glyphs() {
        let gid = GlyphId(g);
        assert_eq!(
            boxes_b.glyph_extents_with_scratch(gid, &mut scratch),
            boxes_b.glyph_extents(gid),
            "after boxes_a2 on boxes_b glyph {g}"
        );
    }
}
