#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
use sofel_geom::{Pen, PointF, Transform};
use sofel_raster::{MaskCells, PaintMask};

fn triangle(scale: f32) -> PaintMask {
    let mut pen = PaintMask::new(Transform::scale(scale, scale), 1 << 16);
    pen.move_to_float(PointF::new(0.5, 0.25));
    pen.line_to_float(PointF::new(7.75, 1.5));
    pen.quad_to_float(PointF::new(6., 9.), PointF::new(1.25, 7.5));
    pen.close();
    pen
}

fn coverage(pen: &PaintMask, cells: &mut MaskCells, width: usize, rows: usize) -> Vec<u8> {
    let mut mask = vec![200u8; width * rows];
    let mut budget = 1usize << 20;
    pen.intersect(-1, 9, width, &mut mask, cells, &mut budget)
        .unwrap();
    mask
}

#[test]
fn adr0165_i4_paint_mask_cells_ignore_previous_contents() {
    let small = triangle(1.);
    let expected = coverage(&small, &mut MaskCells::default(), 10, 11);
    assert!(expected.iter().any(|&a| a != 0 && a != 200));
    let mut cells = MaskCells::default();
    // A larger glyph leaves the cells longer and nonzero.
    let large = triangle(3.);
    let _ = coverage(&large, &mut cells, 30, 31);
    assert_eq!(coverage(&small, &mut cells, 10, 11), expected);
    assert_eq!(coverage(&small, &mut cells, 10, 11), expected);
}

fn draw_complex_glyph(pen: &mut PaintMask) {
    // Outer contour with curves and an overlapping opposite-winding inner contour.
    pen.move_to_float(PointF::new(1.25, 0.75));
    pen.line_to_float(PointF::new(14.5, 1.0));
    pen.quad_to_float(PointF::new(18.0, 9.0), PointF::new(13.25, 16.5));
    pen.cubic_to_float(
        PointF::new(8.0, 19.0),
        PointF::new(2.0, 15.0),
        PointF::new(0.75, 8.25),
    );
    pen.close();

    pen.move_to_float(PointF::new(4.0, 4.0));
    pen.line_to_float(PointF::new(4.5, 11.5));
    pen.line_to_float(PointF::new(11.0, 10.5));
    pen.line_to_float(PointF::new(10.25, 4.25));
    pen.close();
}

#[test]
fn adr0245_i2_paint_mask_clear_drops_previous_edges() {
    let mut cells_reused = MaskCells::default();
    let mut cells_fresh = MaskCells::default();

    let t1 = Transform::scale(1.25, 1.25);
    let mut reused = PaintMask::new(t1, 1 << 16);

    // 1. Complex curved glyph with inner winding.
    draw_complex_glyph(&mut reused);
    let mut fresh = PaintMask::new(t1, 1 << 16);
    draw_complex_glyph(&mut fresh);
    assert_eq!(
        coverage(&reused, &mut cells_reused, 24, 24),
        coverage(&fresh, &mut cells_fresh, 24, 24)
    );

    // 2. Open contour (no close) followed by clear() and a small contour.
    reused.clear();
    reused.move_to_float(PointF::new(20.0, 20.0));
    reused.line_to_float(PointF::new(30.0, 25.0));
    reused.clear();
    reused.move_to_float(PointF::new(1.0, 1.0));
    reused.line_to_float(PointF::new(6.0, 1.0));
    reused.line_to_float(PointF::new(6.0, 6.0));
    reused.close();

    let mut fresh = PaintMask::new(t1, 1 << 16);
    fresh.move_to_float(PointF::new(1.0, 1.0));
    fresh.line_to_float(PointF::new(6.0, 1.0));
    fresh.line_to_float(PointF::new(6.0, 6.0));
    fresh.close();
    assert_eq!(
        coverage(&reused, &mut cells_reused, 10, 10),
        coverage(&fresh, &mut cells_fresh, 10, 10)
    );

    // 3. Empty contour after clear().
    reused.clear();
    let fresh = PaintMask::new(t1, 1 << 16);
    assert_eq!(
        coverage(&reused, &mut cells_reused, 12, 12),
        coverage(&fresh, &mut cells_fresh, 12, 12)
    );

    // 4. Exhausted budget then reset via begin() with a new transform and size.
    reused.begin(Transform::IDENTITY, 1);
    draw_complex_glyph(&mut reused);
    let mut budget = 1 << 20;
    let mut exhausted_mask = vec![200u8; 64];
    assert!(
        reused
            .intersect(
                -1,
                9,
                8,
                &mut exhausted_mask,
                &mut cells_reused,
                &mut budget
            )
            .is_none()
    );

    let t2 = Transform {
        xx: 0.75,
        yx: 0.25,
        xy: -0.2,
        yy: 0.85,
        dx: 2.0,
        dy: 1.5,
    };
    reused.begin(t2, 1 << 16);
    draw_complex_glyph(&mut reused);
    let mut fresh = PaintMask::new(t2, 1 << 16);
    draw_complex_glyph(&mut fresh);
    assert_eq!(
        coverage(&reused, &mut cells_reused, 18, 18),
        coverage(&fresh, &mut cells_fresh, 18, 18)
    );
}
