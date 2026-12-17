//! Bilinear interpolation uses premultiplied BGRA, including transparent neighbors (sofel ADR 0066).
use sofel_geom::{GlyphExtents, Transform};
use sofel_raster::BgraImage;

#[test]
fn adr0066_i2_transformed_image_interpolates_four_neighbors_and_respects_clip() {
    let src = BgraImage {
        width: 2,
        rows: 2,
        pixels: vec![0, 0, 0, 0, 0, 0, 128, 128, 0, 255, 0, 255, 64, 0, 0, 64],
        ..Default::default()
    };
    let mut dst = BgraImage {
        width: 3,
        rows: 1,
        left: 4,
        top: 6,
        pixels: vec![0; 12],
    };
    let bounds = GlyphExtents {
        x_bearing: 0,
        y_bearing: 0,
        width: 2,
        height: -2,
    };
    let transform = Transform {
        xx: 2.,
        yy: 2.,
        xy: 2.,
        dx: 4.,
        dy: 6.,
        ..Transform::IDENTITY
    };
    // The first destination pixel maps to source (0.5, 0.5), the second to (1, 0.5).
    assert_eq!(
        dst.paint_bitmap(&src, bounds, transform, &[255, 0, 255]),
        Some(())
    );
    assert_eq!(dst.pixels, [16, 64, 32, 112, 0, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn adr0241_i2_paint_bitmap_rect_matches_mask_clip() {
    let src = BgraImage {
        width: 4,
        rows: 3,
        pixels: (0u16..12)
            .flat_map(|i| {
                let a = u8::try_from(i.wrapping_mul(21).wrapping_add(30) & 255).unwrap_or(255);
                let c = |k: u16| {
                    let v = i.wrapping_mul(k).wrapping_add(17) & 255;
                    u8::try_from(v.wrapping_mul(u16::from(a)) / 255).unwrap_or(0)
                };
                [c(37), c(73), c(131), a]
            })
            .collect(),
        ..Default::default()
    };
    let bounds = GlyphExtents {
        x_bearing: -1,
        y_bearing: 2,
        width: 5,
        height: -4,
    };
    let transforms = [
        Transform::IDENTITY,
        Transform {
            xx: 1.7,
            xy: 0.9,
            yx: -0.6,
            yy: 1.3,
            dx: 2.5,
            dy: 5.5,
        },
        Transform {
            xx: -1.2,
            xy: 0.,
            yx: 0.,
            yy: -0.8,
            dx: 6.,
            dy: 2.,
        },
        Transform::scale(0., 1.),
    ];
    let (w, h) = (7usize, 5usize);
    let rects: [[usize; 4]; 6] = [
        [0, 0, w, h],
        [2, 1, 6, 4],
        [3, 2, 4, 3],
        [2, 2, 2, 4],
        [0, 0, 0, 0],
        [2, 1, 20, 20],
    ];
    let initial: Vec<u8> = (0..w.saturating_mul(h).saturating_mul(4))
        .map(|i| {
            if i % 4 == 3 {
                200
            } else {
                u8::try_from(i.wrapping_mul(19) & 127).unwrap_or(0)
            }
        })
        .collect();

    for transform in transforms {
        for rect in rects {
            let [x0, y0, x1, y1] = [
                rect[0].min(w),
                rect[1].min(h),
                rect[2].min(w),
                rect[3].min(h),
            ];
            let mut mask = vec![0u8; w.saturating_mul(h)];
            if x0 < x1 && y0 < y1 {
                for row in mask.chunks_exact_mut(w).take(y1).skip(y0) {
                    if let Some(span) = row.get_mut(x0..x1) {
                        span.fill(255);
                    }
                }
            }
            let mut expected = BgraImage {
                left: 1,
                top: 4,
                width: u32::try_from(w).unwrap_or(0),
                rows: u32::try_from(h).unwrap_or(0),
                pixels: initial.clone(),
            };
            let mut actual = expected.clone();
            let a = expected.paint_bitmap(&src, bounds, transform, &mask);
            let b = actual.paint_bitmap_rect(&src, bounds, transform, rect);
            assert_eq!(a, b, "transform={transform:?} rect={rect:?}");
            assert_eq!(
                actual.pixels, expected.pixels,
                "transform={transform:?} rect={rect:?}"
            );
        }
    }

    let mut invalid = BgraImage::default();
    assert_eq!(
        invalid.paint_bitmap_rect(&src, bounds, Transform::IDENTITY, [0, 0, 0, 0]),
        None
    );
}
