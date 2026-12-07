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
