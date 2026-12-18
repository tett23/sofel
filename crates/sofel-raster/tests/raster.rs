#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use sofel_geom::{Pen, Point};
use sofel_raster::{FillRule, RasterError, Rasterizer, RenderOptions};

fn p(x: i32, y: i32) -> Point {
    Point { x, y }
}

/// A closed polygon in 26.6 units, wound as given.
fn polygon(r: &mut Rasterizer, pts: &[(i32, i32)]) {
    r.move_to(p(pts[0].0, pts[0].1));
    for &(x, y) in &pts[1..] {
        r.line_to(p(x, y));
    }
    r.line_to(p(pts[0].0, pts[0].1));
    r.close();
}

fn rect(r: &mut Rasterizer, x0: i32, y0: i32, x1: i32, y1: i32) {
    polygon(r, &[(x0, y0), (x0, y1), (x1, y1), (x1, y0)]);
}

fn opts() -> RenderOptions {
    RenderOptions {
        fill: FillRule::NonZero,
        overlap: false,
        ppem: None,
    }
}

#[test]
fn full_pixels_are_255() {
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 128, 128);
    let b = r.render(opts()).unwrap();
    assert_eq!((b.left, b.top, b.width, b.rows), (0, 2, 2, 2));
    assert_eq!(b.pixels, &[255, 255, 255, 255]);
}

#[test]
fn partial_coverage() {
    // x from 0.5 to 1 pixel, one row: half the pixel.
    let mut r = Rasterizer::new();
    rect(&mut r, 32, 0, 64, 64);
    let b = r.render(opts()).unwrap();
    assert_eq!((b.left, b.width, b.rows), (0, 1, 1));
    assert_eq!(b.pixels, &[128]);
    // A quarter pixel.
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 32, 32);
    assert_eq!(r.render(opts()).unwrap().pixels, &[64]);
}

#[test]
fn placement_follows_the_control_box() {
    // From (-1.5, -0.25) to (0.75, 1.5) pixels.
    let mut r = Rasterizer::new();
    rect(&mut r, -96, -16, 48, 96);
    let b = r.render(opts()).unwrap();
    assert_eq!((b.left, b.top, b.width, b.rows), (-2, 2, 3, 3));
    // Rows are stored from the top.
    assert_eq!(&b.pixels[3..6], &[128, 255, 192]);
}

#[test]
fn fill_rules() {
    // The same square twice, wound the same way.
    let draw = |r: &mut Rasterizer| {
        rect(r, 0, 0, 64, 64);
        rect(r, 0, 0, 64, 64);
    };
    let mut r = Rasterizer::new();
    draw(&mut r);
    assert_eq!(r.render(opts()).unwrap().pixels, &[255]);
    let mut r = Rasterizer::new();
    draw(&mut r);
    let even_odd = RenderOptions {
        fill: FillRule::EvenOdd,
        ..opts()
    };
    assert_eq!(r.render(even_odd).unwrap().pixels, &[0]);
    // Opposite windings cancel under the non-zero rule.
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 64, 64);
    polygon(&mut r, &[(0, 0), (64, 0), (64, 64), (0, 64)]);
    assert_eq!(r.render(opts()).unwrap().pixels, &[0]);
}

#[test]
fn overlapping_contours_with_the_overlap_flag() {
    // Two half-covering rectangles that overlap in the middle quarter.
    let draw = |r: &mut Rasterizer| {
        rect(r, 0, 0, 40, 64);
        rect(r, 24, 0, 64, 64);
    };
    let mut r = Rasterizer::new();
    draw(&mut r);
    let plain = r.render(opts()).unwrap().pixels.to_vec();
    let mut r = Rasterizer::new();
    draw(&mut r);
    let over = r
        .render(RenderOptions {
            overlap: true,
            ..opts()
        })
        .unwrap()
        .pixels
        .to_vec();
    assert_eq!(plain, vec![255]);
    // 4x4 samples, each (255 + 8) / 16 = 16, sum 256 -> 255.
    assert_eq!(over, vec![255]);
    // A half pixel with the overlap flag: 8 samples of 16.
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 32, 64);
    assert_eq!(
        r.render(RenderOptions {
            overlap: true,
            ..opts()
        })
        .unwrap()
        .pixels,
        &[128]
    );
}

fn curvy(r: &mut Rasterizer) {
    r.move_to(p(0, 0));
    r.quad_to(p(900, 50), p(1200, 1300));
    r.cubic_to(p(700, 1600), p(-300, 1700), p(-200, 400));
    r.line_to(p(0, 0));
    r.close();
}

#[test]
fn bands_do_not_change_the_result() {
    let mut big = Rasterizer::new();
    curvy(&mut big);
    let a = big.render(opts()).unwrap().pixels.to_vec();
    for cells in [1, 7, 30, 100] {
        let mut small = Rasterizer::with_band_cells(cells);
        curvy(&mut small);
        assert_eq!(
            small.render(opts()).unwrap().pixels,
            &a[..],
            "{cells} cells per band"
        );
        let mut small = Rasterizer::with_band_cells(cells);
        curvy(&mut small);
        let mut big = Rasterizer::new();
        curvy(&mut big);
        let o = RenderOptions {
            overlap: true,
            ..opts()
        };
        assert_eq!(
            small.render(o).unwrap().pixels,
            big.render(o).unwrap().pixels
        );
    }
    assert!(a.iter().any(|&v| v == 255) && a.iter().any(|&v| v > 0 && v < 255));
}

#[test]
fn empty_and_degenerate() {
    let mut r = Rasterizer::new();
    let b = r.render(opts()).unwrap();
    assert_eq!(
        (b.left, b.top, b.width, b.rows, b.pixels.len()),
        (0, 0, 0, 0, 0)
    );
    // A horizontal line has no area.
    let mut r = Rasterizer::new();
    polygon(&mut r, &[(0, 0), (64, 0)]);
    let b = r.render(opts()).unwrap();
    assert!(b.pixels.iter().all(|&v| v == 0));
}

#[test]
fn limits() {
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 64 * 0x10000, 64);
    assert_eq!(r.render(opts()).err(), Some(RasterError::TooLarge));
    // FreeType refuses boxes wider or taller than 16 times the ppem.
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 64 * 33, 64);
    assert_eq!(
        r.render(RenderOptions {
            ppem: Some((2, 2)),
            ..opts()
        })
        .err(),
        Some(RasterError::TooLarge)
    );
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 64 * 32, 64);
    assert!(
        r.render(RenderOptions {
            ppem: Some((2, 2)),
            ..opts()
        })
        .is_ok()
    );
    // The overlap path needs width * 4 <= 0x7FFF.
    let mut r = Rasterizer::new();
    rect(&mut r, 0, 0, 64 * 0x2000, 64);
    assert_eq!(
        r.render(RenderOptions {
            overlap: true,
            ..opts()
        })
        .err(),
        Some(RasterError::TooLarge)
    );
}

#[test]
fn rasterizers_are_reusable() {
    let mut r = Rasterizer::new();
    curvy(&mut r);
    let a = r.render(opts()).unwrap().pixels.to_vec();
    r.clear();
    curvy(&mut r);
    assert_eq!(r.render(opts()).unwrap().pixels, &a[..]);
}

#[test]
fn adr0064_i2_render_mode_harmony_separates_horizontal_and_vertical_subpixels() {
    use sofel_raster::LcdMode;
    let mut raster = Rasterizer::new();
    rect(&mut raster, 0, 0, 64, 64);
    let horizontal = raster.render_harmony(LcdMode::Horizontal, opts()).unwrap();
    assert_eq!(
        (
            horizontal.left,
            horizontal.top,
            horizontal.width,
            horizontal.rows
        ),
        (-1, 1, 9, 1)
    );
    assert_eq!(horizontal.pixels, &[0, 0, 84, 172, 255, 172, 84, 0, 0]);
    let vertical = raster.render_harmony(LcdMode::Vertical, opts()).unwrap();
    assert_eq!(
        (vertical.left, vertical.top, vertical.width, vertical.rows),
        (0, 2, 1, 9)
    );
    assert_eq!(vertical.pixels, &[0, 0, 84, 172, 255, 172, 84, 0, 0]);
}

#[test]
fn adr0064_i2_filtered_lcd_covers_a_pixel_in_both_orientations() {
    use sofel_raster::LcdMode;
    let mut raster = Rasterizer::new();
    rect(&mut raster, 0, 0, 64, 64);
    for (mode, bounds) in [
        (LcdMode::Horizontal, (-1, 1, 9, 1)),
        (LcdMode::Vertical, (0, 2, 1, 9)),
    ] {
        let bitmap = raster
            .render_filtered_lcd(mode, [8, 77, 86, 77, 8], opts())
            .unwrap();
        assert_eq!((bitmap.left, bitmap.top, bitmap.width, bitmap.rows), bounds);
        assert_eq!(bitmap.pixels, &[0, 8, 85, 170, 239, 170, 85, 8, 0]);
        let raw = raster.render_filtered_lcd(mode, [0; 5], opts()).unwrap();
        assert_eq!(raw.pixels, &[0, 0, 0, 255, 255, 255, 0, 0, 0]);
    }
}

#[test]
fn adr0251_i1_i2_line_fast_paths_and_render_placed_match_reference() {
    use sofel_raster::PixelBox;

    // Covers horizontal, vertical (up and down), single-subscanline diagonal (both directions),
    // and steep multi-band diagonals with clipping across band capacities 64 and 8192.
    let draw_lines = |r: &mut Rasterizer| {
        r.clear();
        // Horizontal + vertical + diagonal spanning multiple bands
        polygon(r, &[(16, -200), (400, -200), (400, 3200), (16, 3200)]);
        // Single-subscanline gentle diagonals in both x directions + vertical return
        polygon(r, &[(10, 64), (3900, 72), (3900, 80), (10, 70)]);
        // Steep slopes entering and exiting band boundaries at fractional coordinates
        polygon(r, &[(-100, -150), (4200, 3400), (4100, 3450), (-150, -100)]);
    };

    for capacity in [64usize, 8192] {
        let mut trial = Rasterizer::with_band_cells(capacity);
        let mut ref_r = Rasterizer::with_band_cells(capacity);
        ref_r.set_reference_sweep(true);
        for fill in [FillRule::NonZero, FillRule::EvenOdd] {
            for overlap in [false, true] {
                let o = RenderOptions {
                    fill,
                    overlap,
                    ppem: None,
                };
                draw_lines(&mut trial);
                let got = trial.render(o).unwrap();
                draw_lines(&mut ref_r);
                let want = ref_r.render(o).unwrap();
                assert_eq!(
                    (got.left, got.top, got.width, got.rows, got.pixels),
                    (want.left, want.top, want.width, want.rows, want.pixels),
                    "render cap={capacity} {fill:?} overlap={overlap}"
                );

                // render_placed clipping to a central sub-box
                let box_ = PixelBox {
                    left: 5,
                    top: 30,
                    width: 40,
                    rows: 25,
                };
                draw_lines(&mut trial);
                let got_p = trial.render_placed(box_, o).unwrap();
                draw_lines(&mut ref_r);
                let want_p = ref_r.render_placed(box_, o).unwrap();
                assert_eq!(
                    (got_p.left, got_p.top, got_p.width, got_p.rows, got_p.pixels),
                    (
                        want_p.left,
                        want_p.top,
                        want_p.width,
                        want_p.rows,
                        want_p.pixels
                    ),
                    "render_placed cap={capacity} {fill:?} overlap={overlap}"
                );
            }
        }
    }
}

#[test]
fn adr0255_i1_direct_pen_matches_reference_across_modes() {
    use sofel_raster::{PixelBox, pixel_box};

    fn emit_shifted(pen: &mut dyn Pen, shift: Point, mul: i32, pts: &[(i32, i32)]) {
        let tr = |x: i32, y: i32| p((x + shift.x) * mul, (y + shift.y) * mul);
        pen.move_to(tr(pts[0].0, pts[0].1));
        for &(x, y) in &pts[1..] {
            pen.line_to(tr(x, y));
        }
        pen.line_to(tr(pts[0].0, pts[0].1));
        pen.close();
    }

    fn emit_curves_shifted(pen: &mut dyn Pen, shift: Point, mul: i32) {
        let tr = |x: i32, y: i32| p((x + shift.x) * mul, (y + shift.y) * mul);
        pen.move_to(tr(-120, -40));
        pen.quad_to(tr(1200, 80), tr(1400, 1300));
        pen.cubic_to(tr(800, 1700), tr(-300, 1500), tr(-150, 300));
        pen.line_to(tr(1500, 300));
        pen.line_to(tr(1500, 1400));
        pen.line_to(tr(-120, -40));
        pen.close();
        // Horizontal, vertical, and steep diagonal segments + negative coords.
        emit_shifted(
            pen,
            shift,
            mul,
            &[(16, -200), (400, -200), (400, 3200), (16, 3200)],
        );
        emit_shifted(
            pen,
            shift,
            mul,
            &[(10, 64), (3900, 72), (3900, 80), (10, 70)],
        );
    }

    // Empty and TooLarge boundaries.
    let mut r = Rasterizer::new();
    let empty_box = PixelBox {
        left: 0,
        top: 0,
        width: 0,
        rows: 10,
    };
    let empty_bm = r.begin_placed(empty_box, opts()).unwrap().finish();
    assert_eq!(
        (empty_bm.width, empty_bm.rows, empty_bm.pixels.len()),
        (0, 10, 0)
    );
    let mut placed_empty = Rasterizer::new();
    let want_empty = placed_empty.render_placed(empty_box, opts()).unwrap();
    assert_eq!(
        (
            empty_bm.left,
            empty_bm.top,
            empty_bm.width,
            empty_bm.rows,
            empty_bm.pixels
        ),
        (
            want_empty.left,
            want_empty.top,
            want_empty.width,
            want_empty.rows,
            want_empty.pixels
        )
    );
    assert_eq!(
        r.begin_placed(
            PixelBox {
                left: 0,
                top: 64,
                width: 0x2000,
                rows: 1,
            },
            RenderOptions {
                overlap: true,
                ..opts()
            },
        )
        .err(),
        Some(RasterError::TooLarge)
    );

    // Width sweep across SingleBand/MultiBand and dense/sparse SIMD thresholds.
    for width in [1i32, 7, 8, 15, 16, 17, 63, 64, 65, 800] {
        let height = if width == 800 { 6 } else { 12 };
        let box_ = pixel_box(0, 0, width * 64, height * 64);
        let shift = box_.shift();
        for capacity in [64usize, 8192] {
            let mut direct = Rasterizer::with_band_cells(capacity);
            let mut placed = Rasterizer::with_band_cells(capacity);
            let mut ref_r = Rasterizer::with_band_cells(capacity);
            ref_r.set_reference_sweep(true);

            for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                for overlap in [false, true] {
                    let o = RenderOptions {
                        fill,
                        overlap,
                        ppem: None,
                    };
                    let mul = if overlap { 4 } else { 1 };

                    let mut pen = direct.begin_placed(box_, o).unwrap();
                    emit_shifted(
                        &mut pen,
                        shift,
                        mul,
                        &[
                            (0, 0),
                            (0, height * 64),
                            (width * 64, height * 64),
                            (width * 64, 0),
                        ],
                    );
                    // Add an overlapping inner triangle for non-trivial coverage.
                    emit_shifted(
                        &mut pen,
                        shift,
                        mul,
                        &[
                            (16, 16),
                            (width * 64 - 16, 32),
                            (width * 32, height * 64 - 16),
                        ],
                    );
                    let got = pen.finish();

                    placed.clear();
                    emit_shifted(
                        &mut placed,
                        shift,
                        mul,
                        &[
                            (0, 0),
                            (0, height * 64),
                            (width * 64, height * 64),
                            (width * 64, 0),
                        ],
                    );
                    emit_shifted(
                        &mut placed,
                        shift,
                        mul,
                        &[
                            (16, 16),
                            (width * 64 - 16, 32),
                            (width * 32, height * 64 - 16),
                        ],
                    );
                    let want_placed = placed.render_placed(box_, o).unwrap();

                    ref_r.clear();
                    emit_shifted(
                        &mut ref_r,
                        shift,
                        mul,
                        &[
                            (0, 0),
                            (0, height * 64),
                            (width * 64, height * 64),
                            (width * 64, 0),
                        ],
                    );
                    emit_shifted(
                        &mut ref_r,
                        shift,
                        mul,
                        &[
                            (16, 16),
                            (width * 64 - 16, 32),
                            (width * 32, height * 64 - 16),
                        ],
                    );
                    let want_ref = ref_r.render_placed(box_, o).unwrap();

                    assert_eq!(
                        (got.left, got.top, got.width, got.rows, got.pixels),
                        (
                            want_placed.left,
                            want_placed.top,
                            want_placed.width,
                            want_placed.rows,
                            want_placed.pixels
                        ),
                        "width={width} cap={capacity} {fill:?} overlap={overlap} vs placed"
                    );
                    assert_eq!(
                        (got.left, got.top, got.width, got.rows, got.pixels),
                        (
                            want_ref.left,
                            want_ref.top,
                            want_ref.width,
                            want_ref.rows,
                            want_ref.pixels
                        ),
                        "width={width} cap={capacity} {fill:?} overlap={overlap} vs ref"
                    );
                }
            }
        }
    }

    // Complex curves and clipped boxes across SingleBand and MultiBand.
    let curve_boxes = [
        pixel_box(-150, -200, 1500, 1700),
        PixelBox {
            left: 3,
            top: 20,
            width: 32,
            rows: 24,
        },
        PixelBox {
            left: 0,
            top: 64,
            width: 64,
            rows: 64,
        },
    ];
    for box_ in curve_boxes {
        let shift = box_.shift();
        for capacity in [64usize, 8192] {
            let mut direct = Rasterizer::with_band_cells(capacity);
            let mut ref_r = Rasterizer::with_band_cells(capacity);
            ref_r.set_reference_sweep(true);
            for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                for overlap in [false, true] {
                    let o = RenderOptions {
                        fill,
                        overlap,
                        ppem: None,
                    };
                    let mul = if overlap { 4 } else { 1 };
                    let mut pen = direct.begin_placed(box_, o).unwrap();
                    emit_curves_shifted(&mut pen, shift, mul);
                    let got = pen.finish();

                    ref_r.clear();
                    emit_curves_shifted(&mut ref_r, shift, mul);
                    let want = ref_r.render_placed(box_, o).unwrap();
                    assert_eq!(
                        (got.left, got.top, got.width, got.rows, got.pixels),
                        (want.left, want.top, want.width, want.rows, want.pixels),
                        "curves box={box_:?} cap={capacity} {fill:?} overlap={overlap}"
                    );
                }
            }
        }
    }
}

#[test]
fn adr0255_i1_i2_drop_unfinished_direct_pen_clears_cells() {
    use sofel_raster::PixelBox;

    let big_box = PixelBox {
        left: 0,
        top: 64,
        width: 64,
        rows: 64,
    };
    let small_box = PixelBox {
        left: 0,
        top: 16,
        width: 16,
        rows: 16,
    };

    for capacity in [64usize, 8192] {
        for overlap in [false, true] {
            let mut r = Rasterizer::with_band_cells(capacity);
            let mul = if overlap { 4 } else { 1 };
            let shift_big = big_box.shift();
            {
                let mut pen = r
                    .begin_placed(
                        big_box,
                        RenderOptions {
                            fill: FillRule::NonZero,
                            overlap,
                            ppem: None,
                        },
                    )
                    .unwrap();
                pen.move_to(p(shift_big.x * mul, shift_big.y * mul));
                pen.quad_to(
                    p((shift_big.x + 1200) * mul, (shift_big.y + 400) * mul),
                    p((shift_big.x + 2400) * mul, (shift_big.y + 2400) * mul),
                );
                pen.cubic_to(
                    p((shift_big.x + 1200) * mul, (shift_big.y + 3000) * mul),
                    p(shift_big.x * mul, (shift_big.y + 2800) * mul),
                    p(shift_big.x * mul, shift_big.y * mul),
                );
                // Drop without calling finish().
            }

            let shift_small = small_box.shift();
            let mut pen = r
                .begin_placed(
                    small_box,
                    RenderOptions {
                        fill: FillRule::EvenOdd,
                        overlap,
                        ppem: None,
                    },
                )
                .unwrap();
            pen.move_to(p((shift_small.x + 64) * mul, (shift_small.y + 64) * mul));
            pen.line_to(p((shift_small.x + 640) * mul, (shift_small.y + 128) * mul));
            pen.line_to(p((shift_small.x + 320) * mul, (shift_small.y + 700) * mul));
            pen.close();
            let got = pen.finish();

            let mut fresh = Rasterizer::with_band_cells(capacity);
            let mut fresh_pen = fresh
                .begin_placed(
                    small_box,
                    RenderOptions {
                        fill: FillRule::EvenOdd,
                        overlap,
                        ppem: None,
                    },
                )
                .unwrap();
            fresh_pen.move_to(p((shift_small.x + 64) * mul, (shift_small.y + 64) * mul));
            fresh_pen.line_to(p((shift_small.x + 640) * mul, (shift_small.y + 128) * mul));
            fresh_pen.line_to(p((shift_small.x + 320) * mul, (shift_small.y + 700) * mul));
            fresh_pen.close();
            let want = fresh_pen.finish();

            assert_eq!(
                (got.left, got.top, got.width, got.rows, got.pixels),
                (want.left, want.top, want.width, want.rows, want.pixels),
                "drop recovery cap={capacity} overlap={overlap}"
            );
        }
    }
}
