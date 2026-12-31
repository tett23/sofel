//! `Rasterizer::render_points` against the general rasterizer through a
//! `Pen`, on random outlines inside their boxes and boundary/fallback cases.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use sofel_geom::{Pen, Point};
use sofel_raster::{FillRule, OutlinePoints, PixelBox, Rasterizer, RenderOptions, pixel_box};

struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

/// `FT_Outline_Decompose` written from its description; `false` when the
/// outline is invalid.
fn decompose(points: &[Point], tags: &[u8], ends: &[usize], pen: &mut impl Pen) -> bool {
    let mid = |a: Point, b: Point| Point {
        x: (a.x + b.x) / 2,
        y: (a.y + b.y) / 2,
    };
    let mut first = 0;
    for &end in ends {
        let mut contour: Vec<(Point, u8)> = (first..=end).map(|i| (points[i], tags[i])).collect();
        first = end + 1;
        // Rotate to start on the curve; close with the start point.
        let start = if contour[0].1 == 1 {
            contour.remove(0).0
        } else if contour[contour.len() - 1].1 == 1 {
            contour.pop().unwrap().0
        } else if contour[0].1 == contour[contour.len() - 1].1 {
            mid(contour[0].0, contour[contour.len() - 1].0)
        } else {
            return false;
        };
        pen.move_to(start);
        contour.push((start, 1));
        let mut i = 0;
        while i < contour.len() {
            let (p, t) = contour[i];
            match t {
                1 => {
                    pen.line_to(p);
                    i += 1;
                }
                0 => {
                    let (q, u) = contour[i + 1];
                    match u {
                        1 => {
                            pen.quad_to(p, q);
                            i += 2;
                            if i == contour.len() {
                                break;
                            }
                        }
                        0 => {
                            pen.quad_to(p, mid(p, q));
                            i += 1;
                        }
                        _ => return false,
                    }
                }
                _ => {
                    if i + 2 >= contour.len() || contour[i + 1].1 != 2 {
                        return false;
                    }
                    let (c, (q, u)) = (contour[i + 1].0, contour[i + 2]);
                    match u {
                        1 => {
                            pen.cubic_to(p, c, q);
                            i += 3;
                        }
                        2 => {
                            pen.cubic_to(p, c, mid(c, q));
                            i += 2;
                        }
                        _ => return false,
                    }
                }
            }
        }
    }
    true
}

fn outline(r: &mut Random, w: u32, h: u32) -> (Vec<Point>, Vec<u8>, Vec<usize>) {
    let (mut points, mut tags, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    let kind = r.below(4);
    let snap = r.below(3) == 0;
    for _ in 0..1 + r.below(3) {
        let n = 1 + r.below(12);
        let mut last = Point { x: 0, y: 0 };
        for k in 0..n {
            let mut p = Point {
                x: r.below(w * 64 + 1) as i32,
                y: r.below(h * 64 + 1) as i32,
            };
            if snap {
                // Pixel corners and edges, and lines along the axes.
                p.x &= if r.below(2) == 0 { !63 } else { !0 };
                p.y &= if r.below(2) == 0 { !63 } else { !0 };
            }
            if k > 0 && r.below(4) == 0 {
                if r.below(2) == 0 {
                    p.x = last.x
                } else {
                    p.y = last.y
                }
            }
            last = p;
            points.push(p);
            tags.push(match kind {
                0 => 1,
                1 => u8::from(r.below(2) == 0),
                2 => [1, 2, 2][k as usize % 3],
                _ => r.below(3) as u8,
            });
        }
        ends.push(points.len() - 1);
    }
    (points, tags, ends)
}

#[test]
fn adr0402_i1_random_outlines_match_the_pen() {
    let mut r = Random(0x9E37_79B9_7F4A_7C15);
    let (mut fast, mut slow) = (Rasterizer::new(), Rasterizer::new());
    let (mut drawn, mut refused) = (0, 0);
    for round in 0..60_000 {
        let size = [2, 9, 30, 120, 400][r.below(361) as usize / 90];
        let (w, h) = (1 + r.below(size), 1 + r.below(size));
        let (points, tags, ends) = outline(&mut r, w, h);
        let overlap = r.below(3) == 0;
        let (dx, dy) = (r.below(9) as i32 - 4, r.below(9) as i32 - 4);
        let b = PixelBox {
            left: dx,
            top: h as i32 + dy,
            width: w,
            rows: h,
        };
        let options = RenderOptions {
            fill: if r.below(2) == 0 {
                FillRule::NonZero
            } else {
                FillRule::EvenOdd
            },
            overlap,
            ppem: None,
        };
        let m = if overlap { 4 } else { 1 };
        let offset = b.shift();
        let unmoved: Vec<Point> = points
            .iter()
            .map(|p| Point {
                x: p.x - offset.x,
                y: p.y - offset.y,
            })
            .collect();
        let moved: Vec<Point> = points
            .iter()
            .map(|p| Point {
                x: p.x * m,
                y: p.y * m,
            })
            .collect();
        let given = OutlinePoints {
            points: &unmoved,
            tags: &tags,
            ends: &ends,
        };
        let done = fast.render_points(given, offset, m, b, options);
        let mut pen = slow.begin_placed(b, options).unwrap();
        let valid = decompose(&moved, &tags, &ends, &mut pen);
        let expected = pen.finish();
        let scale = m as usize;
        let small = ((w as usize * scale + 9) & !7) * (h as usize * scale + 1) <= 1 << 18
            && w as usize * scale <= 1024;
        assert_eq!(
            done,
            valid && small,
            "round {round}: {w}x{h} {options:?} {tags:?} {ends:?}"
        );
        if done {
            drawn += 1;
            assert_eq!(
                fast.placed_bitmap(b),
                expected,
                "round {round} {points:?} {tags:?} {ends:?}"
            );
        } else {
            refused += 1;
        }
    }
    assert!(drawn > 30_000 && refused > 1_000, "{drawn} {refused}");
}

#[test]
fn adr0402_i1_i2_points_outside_and_large_boxes_fallback() {
    let mut raster = Rasterizer::new();
    let mut slow = Rasterizer::new();
    let options = RenderOptions {
        fill: FillRule::NonZero,
        overlap: false,
        ppem: None,
    };
    let draw_with = |raster: &mut Rasterizer,
                     points: &[Point],
                     tags: &[u8],
                     ends: &[usize],
                     m: i32,
                     offset: Point,
                     b: PixelBox,
                     options| {
        raster.render_points(OutlinePoints { points, tags, ends }, offset, m, b, options)
    };
    let draw = |raster: &mut Rasterizer, points: &[Point], b: PixelBox, options: RenderOptions| {
        let tags = vec![1u8; points.len()];
        let ends: Vec<usize> = if points.is_empty() {
            Vec::new()
        } else {
            vec![points.len() - 1]
        };
        let m = if options.overlap { 4 } else { 1 };
        draw_with(raster, points, &tags, &ends, m, b.shift(), b, options)
    };
    let rect = |x: i32, y: i32, w: i32, h: i32| {
        [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|(x, y)| Point { x, y })
    };
    let square = |x: i32, y: i32, s: i32| rect(x, y, s, s);

    // Points right on the box edges are accepted and match the pen path.
    let b = pixel_box(0, 0, 640, 640);
    assert!(draw(&mut raster, &square(0, 0, 640), b, options));
    assert!(raster.placed_bitmap(b).pixels.iter().all(|&v| v == 255));

    // Points 1 unit outside the box fall back.
    for (x, y) in [
        (-1, 0),
        (0, -1),
        (1, 0),
        (0, 1),
        (i32::MIN, 0),
        (0, i32::MAX - 640),
    ] {
        assert!(
            !draw(&mut raster, &square(x, y, 640), b, options),
            "outside ({x}, {y}) should fall back"
        );
    }

    // Exact 262,144-sample capacity boundary (1022x255 with stride=1024 -> 256*1024 = 262,144)
    // vs 1023x255 (stride=1032 -> 256*1032 = 264,192 > 262,144) and 504x511 vs 504x512.
    let exact_wide = PixelBox {
        left: 0,
        top: 255,
        width: 1022,
        rows: 255,
    };
    assert!(draw(
        &mut raster,
        &rect(0, 0, 1022 * 64, 255 * 64),
        exact_wide,
        options,
    ));
    let over_wide = PixelBox {
        left: 0,
        top: 255,
        width: 1023,
        rows: 255,
    };
    assert!(!draw(
        &mut raster,
        &rect(0, 0, 1022 * 64, 255 * 64),
        over_wide,
        options,
    ));

    let exact_tall = PixelBox {
        left: 0,
        top: 511,
        width: 504,
        rows: 511,
    };
    assert!(draw(
        &mut raster,
        &rect(0, 0, 504 * 64, 511 * 64),
        exact_tall,
        options,
    ));
    let over_tall = PixelBox {
        left: 0,
        top: 512,
        width: 504,
        rows: 512,
    };
    assert!(!draw(
        &mut raster,
        &rect(0, 0, 504 * 64, 511 * 64),
        over_tall,
        options,
    ));

    // Max sample width (1024) vs 1025, both 1x and 4x4 overlap.
    let max_w = PixelBox {
        left: 0,
        top: 1,
        width: 1024,
        rows: 1,
    };
    assert!(draw(&mut raster, &square(0, 0, 64), max_w, options));
    let over_w = PixelBox {
        left: 0,
        top: 1,
        width: 1025,
        rows: 1,
    };
    assert!(!draw(&mut raster, &square(0, 0, 64), over_w, options));
    let overlap_opts = RenderOptions {
        overlap: true,
        ..options
    };
    let max_w_ov = PixelBox {
        left: 0,
        top: 1,
        width: 256,
        rows: 1,
    };
    assert!(draw(&mut raster, &square(0, 0, 64), max_w_ov, overlap_opts));
    let over_w_ov = PixelBox {
        left: 0,
        top: 1,
        width: 257,
        rows: 1,
    };
    assert!(!draw(
        &mut raster,
        &square(0, 0, 64),
        over_w_ov,
        overlap_opts
    ));

    // Other fallback conditions: ppem limit, empty box, multiplier mismatch, large offset,
    // reference sweep, small band_cells, and mid-outline invalid tag.
    let refused_ppem = RenderOptions {
        ppem: Some((0, 0)),
        ..options
    };
    assert!(!draw(&mut raster, &square(0, 0, 640), b, refused_ppem));
    assert!(!draw(
        &mut raster,
        &[],
        PixelBox {
            left: 0,
            top: 0,
            width: 0,
            rows: 10,
        },
        options,
    ));
    assert!(!draw_with(
        &mut raster,
        &square(0, 0, 640),
        &[1, 1, 1, 1],
        &[3],
        2,
        b.shift(),
        b,
        options,
    ));
    assert!(!draw_with(
        &mut raster,
        &square(0, 0, 640),
        &[1, 1, 1, 1],
        &[3],
        1,
        Point {
            x: (1 << 30) + 1,
            y: 0,
        },
        b,
        options,
    ));
    let mut ref_raster = Rasterizer::new();
    ref_raster.set_reference_sweep(true);
    assert!(!draw(&mut ref_raster, &square(0, 0, 640), b, options));
    let mut small_band = Rasterizer::with_band_cells(64);
    assert!(!draw(&mut small_band, &square(0, 0, 640), b, options));

    // Mid-outline failure after writing deltas in the first contour must zero the diff array.
    let mut bad_pts = Vec::from(square(0, 0, 640));
    bad_pts.extend_from_slice(&square(64, 64, 128));
    let bad_tags = [1u8, 1, 1, 1, 0, 3, 1, 1];
    let bad_ends = [3usize, 7];
    assert!(!draw_with(
        &mut raster,
        &bad_pts,
        &bad_tags,
        &bad_ends,
        1,
        b.shift(),
        b,
        options,
    ));

    // Empty and degenerate contours produce all zeros, proving nothing leaked from fallback.
    assert!(draw(&mut raster, &[], b, options));
    assert!(raster.placed_bitmap(b).pixels.iter().all(|&v| v == 0));
    assert!(draw(&mut raster, &[Point { x: 128, y: 128 }], b, options));
    assert!(raster.placed_bitmap(b).pixels.iter().all(|&v| v == 0));
    assert!(draw(
        &mut raster,
        &[Point { x: 128, y: 128 }, Point { x: 128, y: 128 }],
        b,
        options,
    ));
    assert!(raster.placed_bitmap(b).pixels.iter().all(|&v| v == 0));

    // Even-odd and non-zero fill on nested same-winding squares, with and without overlap.
    let mut nested = Vec::from(square(0, 0, 640));
    nested.extend_from_slice(&square(128, 128, 384));
    let nested_tags = [1u8; 8];
    let nested_ends = [3usize, 7];
    for overlap in [false, true] {
        for fill in [FillRule::NonZero, FillRule::EvenOdd] {
            let opts = RenderOptions {
                fill,
                overlap,
                ppem: None,
            };
            let m = if overlap { 4 } else { 1 };
            assert!(draw_with(
                &mut raster,
                &nested,
                &nested_tags,
                &nested_ends,
                m,
                b.shift(),
                b,
                opts,
            ));
            let moved: Vec<Point> = nested
                .iter()
                .map(|p| Point {
                    x: p.x * m,
                    y: p.y * m,
                })
                .collect();
            let mut pen = slow.begin_placed(b, opts).unwrap();
            assert!(decompose(&moved, &nested_tags, &nested_ends, &mut pen));
            assert_eq!(raster.placed_bitmap(b), pen.finish(), "{fill:?} {overlap}");
        }
    }
}

#[test]
fn adr0439_i6_direct_steps_one_conic_and_paired_sweep_match_reference() {
    let mut fast = Rasterizer::new();
    let mut slow = Rasterizer::new();
    slow.set_reference_sweep(true);

    // Covers single-boundary vertical & horizontal `steps == 1` crossings in all
    // four quadrant signs and `d` in `65..=256` (`k == 1`) quadratic conics,
    // plus `width >= 16` with both odd and even row counts for paired-row sweep.
    type Shape<'a> = (&'a [Point], &'a [u8], &'a [usize], PixelBox);
    let shapes: &[Shape<'_>] = &[
        (
            // Single vertical-adjacent crossing (`ex1 == ex2, |ey1-ey2| == 1`) in 4 signs
            // and horizontal-adjacent (`ey1 == ey2, |ex1-ex2| == 1`) inside a 21x9 box.
            &[
                Point { x: 20, y: 20 },
                Point { x: 50, y: 80 },
                Point { x: 100, y: 90 },
                Point { x: 110, y: 40 },
                Point { x: 80, y: 15 },
                Point { x: 40, y: 25 },
            ],
            &[1, 1, 1, 1, 1, 1],
            &[5],
            pixel_box(0, 0, 1344, 576),
        ),
        (
            // Quadratic conics with `d` in `65..=256` (`k == 1` in 24.8, i.e.,
            // `d` in `17..=64` in 26.6) in a 24x11 box (width >= 16, odd rows).
            &[
                Point { x: 80, y: 80 },
                Point { x: 140, y: 40 },
                Point { x: 260, y: 100 },
                Point { x: 320, y: 240 },
                Point { x: 210, y: 280 },
                Point { x: 100, y: 220 },
            ],
            &[1, 0, 1, 0, 1, 0],
            &[5],
            pixel_box(0, 0, 1536, 704),
        ),
        (
            // Paired-row sweep with even row count (width = 33, rows = 12).
            &[
                Point { x: 40, y: 40 },
                Point { x: 2050, y: 120 },
                Point { x: 1980, y: 720 },
                Point { x: 110, y: 690 },
            ],
            &[1, 0, 1, 0],
            &[3],
            pixel_box(0, 0, 2112, 768),
        ),
    ];

    for (idx, &(pts, tags, ends, b)) in shapes.iter().enumerate() {
        for overlap in [false, true] {
            for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                let opts = RenderOptions {
                    fill,
                    overlap,
                    ppem: None,
                };
                let m = if overlap { 4 } else { 1 };
                assert!(
                    fast.render_points(
                        OutlinePoints {
                            points: pts,
                            tags,
                            ends,
                        },
                        b.shift(),
                        m,
                        b,
                        opts,
                    ),
                    "shape {idx} {fill:?} {overlap}"
                );
                let moved: Vec<Point> = pts
                    .iter()
                    .map(|p| Point {
                        x: p.x * m,
                        y: p.y * m,
                    })
                    .collect();
                let mut pen = slow.begin_placed(b, opts).unwrap();
                assert!(decompose(&moved, tags, ends, &mut pen));
                assert_eq!(
                    fast.placed_bitmap(b),
                    pen.finish(),
                    "shape {idx} {fill:?} {overlap}"
                );
            }
        }
    }
}
