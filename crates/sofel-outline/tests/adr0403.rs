//! Root ADR 0403 invariants: zero-length programs, vertical phantoms in
//! composite glyphs, call depth / undefined calls, and operand stack bounds.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::{
    Font,
    read::{GlyphId, glyf},
};
use sofel_geom::Point;
use sofel_outline::{HintMode, HintTarget, OutlineError, Outlines, Scratch};

fn maxp_with_stack(glyphs: u16, max_stack: u16) -> Vec<u8> {
    Buf::new()
        .u32(0x0001_0000)
        .u16(glyphs)
        .u16(8) // maxPoints
        .u16(2) // maxContours
        .u16(16) // maxCompositePoints
        .u16(4) // maxCompositeContours
        .u16(2) // maxZones
        .u16(0) // maxTwilightPoints
        .u16(8) // maxStorage
        .u16(4) // maxFunctionDefs
        .u16(0) // maxInstructionDefs
        .u16(max_stack) // maxStackElements
        .u16(0xffff) // maxSizeOfInstructions
        .u16(4) // maxComponentElements
        .u16(2) // maxComponentDepth
        .done()
}

fn composite_with_instructions(comps: &[Comp], bounds: [i16; 4], instructions: &[u8]) -> Vec<u8> {
    let mut comps = comps.to_vec();
    if !instructions.is_empty()
        && let Some(last) = comps.last_mut()
    {
        last.flags |= glyf::WE_HAVE_INSTRUCTIONS;
    }
    let mut out = composite_glyph(&comps, bounds, false);
    if !instructions.is_empty() {
        out.extend_from_slice(&(instructions.len() as u16).to_be_bytes());
        out.extend_from_slice(instructions);
    }
    out
}

fn build_font(
    outlines: Vec<Vec<u8>>,
    h_metrics: &[(u16, i16)],
    v_metrics: Option<&[(u16, i16)]>,
    max_stack: u16,
) -> Vec<u8> {
    let glyphs = outlines.len() as u16;
    let (glyf, loca) = glyf_loca(&outlines, true);
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (
            b"head",
            head(HeadSpec {
                index_to_loc_format: 1,
                ..Default::default()
            }),
        ),
        (b"hhea", hhea(glyphs)),
        (b"hmtx", hmtx(h_metrics, &[])),
        (b"maxp", maxp_with_stack(glyphs, max_stack)),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    if let Some(vm) = v_metrics {
        tables.push((b"vhea", hhea(glyphs)));
        tables.push((b"vmtx", hmtx(vm, &[])));
    }
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[test]
fn adr0403_i1_empty_and_zero_length_program_match_reference() {
    use Pt::On;
    let square = &[On(100, 0), On(100, 700), On(600, 700), On(600, 0)];
    let simple_empty_prog = simple_glyph(&[square], false, &[]);
    // SVTCA[y] is a pure state-setting no-op that still runs the full zone setup.
    let simple_noop_prog = simple_glyph(&[square], false, &[0x00]);
    let zero_contours = simple_glyph(&[], false, &[]);
    let comp_empty_prog =
        composite_with_instructions(&[comp(3, Args::Xy(0, 0))], [100, 0, 600, 700], &[]);
    let comp_noop_prog =
        composite_with_instructions(&[comp(4, Args::Xy(0, 0))], [100, 0, 600, 700], &[0x00]);
    let metrics = vec![
        (500, 0),
        (640, 0),
        (710, 0),
        (730, 100),
        (730, 100),
        (750, 100),
        (750, 100),
    ];
    let data = build_font(
        vec![
            Vec::new(),        // 0: .notdef (empty)
            Vec::new(),        // 1: empty glyph (len == 0 in loca)
            zero_contours,     // 2: empty glyph (number_of_contours == 0)
            simple_empty_prog, // 3: simple glyph without instructions
            simple_noop_prog,  // 4: simple glyph with no-op instruction
            comp_empty_prog,   // 5: composite glyph without instructions
            comp_noop_prog,    // 6: composite glyph with no-op instruction
        ],
        &metrics,
        None,
        64,
    );
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut actual_scratch = Scratch::default();
    let mut ref_scratch = Scratch::default();

    for mode in [HintMode::NativeV40, HintMode::NativeV35] {
        for target in [HintTarget::Normal, HintTarget::Mono, HintTarget::Light] {
            for ppem in [13u16, 16, 24] {
                // Empty glyphs (len == 0 and n == 0) have no points and rounded advance.
                for (gid, raw_adv) in [(1, 640i32), (2, 710)] {
                    let (info, adv) = outlines
                        .load_with_hint(GlyphId(gid), ppem, mode, target, &mut actual_scratch)
                        .unwrap();
                    assert!(actual_scratch.points().is_empty());
                    assert!(actual_scratch.point_tags().is_empty());
                    assert!(actual_scratch.contour_ends().is_empty());
                    assert_eq!(info.cbox, Default::default());
                    // Round scaled advance to whole pixels (26.6), matching FreeType.
                    let scale = sofel_font::read::cff::ft::div_fix(i64::from(ppem) << 6, 1000);
                    let scaled = sofel_font::read::cff::ft::to_i32(
                        sofel_font::read::cff::ft::mul_fix(i64::from(raw_adv), scale),
                    );
                    assert_eq!(adv, (scaled + 32) & !63);
                }
                // Simple and composite glyphs without instructions match no-op instructed twins.
                for (actual_gid, ref_gid) in [(3, 4), (5, 6)] {
                    let (a_info, a_adv) = outlines
                        .load_with_hint(
                            GlyphId(actual_gid),
                            ppem,
                            mode,
                            target,
                            &mut actual_scratch,
                        )
                        .unwrap();
                    let (r_info, r_adv) = outlines
                        .load_with_hint(GlyphId(ref_gid), ppem, mode, target, &mut ref_scratch)
                        .unwrap();
                    assert_eq!(a_info, r_info);
                    assert_eq!(a_adv, r_adv);
                    assert_eq!(actual_scratch.points(), ref_scratch.points());
                    // Executed non-empty programs mark point 0 with FT_CURVE_TAG_HAS_SCANMODE (4).
                    assert_eq!(
                        actual_scratch.point_tags()[0],
                        ref_scratch.point_tags()[0] & !4
                    );
                    assert_eq!(
                        actual_scratch.point_tags()[1..],
                        ref_scratch.point_tags()[1..]
                    );
                    assert_eq!(actual_scratch.contour_ends(), ref_scratch.contour_ends());
                }
            }
        }
    }
}

#[test]
fn adr0403_i3_composite_with_instructions_reads_vertical_phantoms() {
    use Pt::On;
    let square = &[On(100, 0), On(100, 700), On(600, 700), On(600, 0)];
    let simple_no_prog = simple_glyph(&[square], false, &[]);
    let simple_noop_prog = simple_glyph(&[square], false, &[0x00]);
    // Read pp3.y (point 6) and pp4.y (point 7) and shift points 0 and 1 vertically by them.
    // SVTCA[y]; MDAP[0] 0; MDAP[0] 1; PUSHB 0, 6; GC[cur]; SHPIX; PUSHB 1, 7; GC[cur]; SHPIX
    let read_vertical_phantoms = [
        0x00, // SVTCA[y]
        0xb0, 0x00, 0x2e, // PUSHB 0; MDAP[0]
        0xb0, 0x01, 0x2e, // PUSHB 1; MDAP[0]
        0xb1, 0x00, 0x06, 0x46, 0x38, // PUSHB 0, 6; GC[cur]; SHPIX
        0xb1, 0x01, 0x07, 0x46, 0x38, // PUSHB 1, 7; GC[cur]; SHPIX
    ];
    let use_metrics = comp(1, Args::Xy(0, 0));
    let use_metrics_with_flag = Comp {
        flags: glyf::USE_MY_METRICS,
        ..use_metrics
    };
    let use_metrics_ref = Comp {
        glyph: 2,
        flags: glyf::USE_MY_METRICS,
        ..use_metrics
    };
    let no_metrics_actual = comp(1, Args::Xy(0, 0));
    let no_metrics_ref = comp(2, Args::Xy(0, 0));

    let comp_use_metrics_actual = composite_with_instructions(
        &[use_metrics_with_flag],
        [100, 0, 600, 700],
        &read_vertical_phantoms,
    );
    let comp_use_metrics_ref = composite_with_instructions(
        &[use_metrics_ref],
        [100, 0, 600, 700],
        &read_vertical_phantoms,
    );
    let comp_own_metrics_actual = composite_with_instructions(
        &[no_metrics_actual],
        [100, 0, 600, 700],
        &read_vertical_phantoms,
    );
    let comp_own_metrics_ref = composite_with_instructions(
        &[no_metrics_ref],
        [100, 0, 600, 700],
        &read_vertical_phantoms,
    );

    let h_metrics = vec![(700, 100); 7];
    let v_metrics = vec![
        (1000, 100), // 0: .notdef
        (1200, 250), // 1: uninstructed simple component
        (1200, 250), // 2: instructed simple component
        (800, 50),   // 3: composite using component 1's metrics
        (800, 50),   // 4: reference composite using component 2's metrics
        (900, 150),  // 5: composite using its own vertical metrics
        (900, 150),  // 6: reference composite using its own vertical metrics
    ];
    let data = build_font(
        vec![
            Vec::new(),
            simple_no_prog,
            simple_noop_prog,
            comp_use_metrics_actual,
            comp_use_metrics_ref,
            comp_own_metrics_actual,
            comp_own_metrics_ref,
        ],
        &h_metrics,
        Some(&v_metrics),
        64,
    );
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut actual_scratch = Scratch::default();
    let mut ref_scratch = Scratch::default();

    for mode in [HintMode::NativeV40, HintMode::NativeV35] {
        for target in [HintTarget::Normal, HintTarget::Mono] {
            for ppem in [16u16, 32] {
                let (a_info, a_adv) = outlines
                    .load_with_hint(GlyphId(3), ppem, mode, target, &mut actual_scratch)
                    .unwrap();
                let (r_info, r_adv) = outlines
                    .load_with_hint(GlyphId(4), ppem, mode, target, &mut ref_scratch)
                    .unwrap();
                assert_eq!(a_info, r_info);
                assert_eq!(a_adv, r_adv);
                assert_eq!(actual_scratch.points(), ref_scratch.points());
                // Ensure pp3.y and pp4.y were non-zero and shifted points 0 and 1.
                assert_ne!(actual_scratch.points()[0].y, 0);
                assert_ne!(actual_scratch.points()[1].y, actual_scratch.points()[0].y);

                let (own_a_info, own_a_adv) = outlines
                    .load_with_hint(GlyphId(5), ppem, mode, target, &mut actual_scratch)
                    .unwrap();
                let own_a_pts: Vec<Point> = actual_scratch.points().to_vec();
                let (own_r_info, own_r_adv) = outlines
                    .load_with_hint(GlyphId(6), ppem, mode, target, &mut ref_scratch)
                    .unwrap();
                assert_eq!(own_a_info, own_r_info);
                assert_eq!(own_a_adv, own_r_adv);
                assert_eq!(own_a_pts, ref_scratch.points());
                // Own vertical phantoms (900, 150) differ from component's (1200, 250).
                assert_ne!(own_a_pts[0].y, r_info.cbox.y_max);
                assert_ne!(own_a_pts[0].y, 0);
            }
        }
    }
}

#[test]
fn adr0403_i4_operand_stack_boundary_matches_reference() {
    use Pt::On;
    let square = &[On(100, 0), On(100, 700), On(600, 700), On(600, 0)];
    // `stack_size(4)` = 4 + max(4 / 2, 128) = 132.
    let mut exact_prog = vec![0x40, 132];
    exact_prog.extend(std::iter::repeat_n(1u8, 132));
    exact_prog.push(0x22); // CLEAR
    let exact_max = simple_glyph(&[square], false, &exact_prog);

    let mut over_prog = vec![0x40, 133];
    over_prog.extend(std::iter::repeat_n(1u8, 133));
    over_prog.push(0x22); // CLEAR
    let over_max = simple_glyph(&[square], false, &over_prog);

    let data_small = build_font(
        vec![Vec::new(), exact_max, over_max],
        &[(700, 100); 3],
        None,
        4,
    );
    // Larger stack font (`stack_size(300)` = 450) to warm Scratch with a bigger stack first.
    let mut warm_prog = vec![0x40, 200];
    warm_prog.extend(std::iter::repeat_n(1u8, 200));
    warm_prog.push(0x22);
    let push_200 = simple_glyph(&[square], false, &warm_prog);
    let data_large = build_font(vec![Vec::new(), push_200], &[(700, 100); 2], None, 300);

    let font_large = Font::new(&data_large, 0).unwrap();
    let outlines_large = Outlines::new(font_large.default_instance());
    let font_small = Font::new(&data_small, 0).unwrap();
    let outlines_small = Outlines::new(font_small.default_instance());

    let mut scratch = Scratch::default();
    assert!(
        outlines_large
            .load_with_hint(
                GlyphId(1),
                16,
                HintMode::NativeV40,
                HintTarget::Normal,
                &mut scratch,
            )
            .is_ok()
    );
    assert!(
        outlines_small
            .load_with_hint(
                GlyphId(1),
                16,
                HintMode::NativeV40,
                HintTarget::Normal,
                &mut scratch,
            )
            .is_ok()
    );
    assert_eq!(
        outlines_small.load_with_hint(
            GlyphId(2),
            16,
            HintMode::NativeV40,
            HintTarget::Normal,
            &mut scratch,
        ),
        Err(OutlineError::InvalidOutline)
    );
}
