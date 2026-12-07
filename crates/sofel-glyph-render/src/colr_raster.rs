//! Execute the COLRv1 transform, clip and gradient commands on a BGRA surface.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::arithmetic_side_effects
)]
use alloc::vec::Vec;
use sofel_color::{PaintCommand, PaintOptions, Painted, Recording};
use sofel_font::read::GlyphId;
use sofel_geom::float::{atan2f, ceilf, floorf, sqrtf};
use sofel_geom::{Brush, CompositeMode, Pen, PointF, Rect, Transform};
use sofel_outline::{HbOutlineCommand, Outlines, Scale, Scratch};
use sofel_raster::{
    BgraImage, ColorGradient, MaskCells, PaintMask, composite_pixel, composite_span,
};

use crate::ColorScratch;

fn inverse(t: Transform) -> Option<Transform> {
    let det = t.xx * t.yy - t.xy * t.yx;
    if !det.is_finite() || det.abs() < 1e-10 {
        return None;
    }
    let d = 1. / det;
    Some(Transform {
        xx: t.yy * d,
        xy: -t.xy * d,
        yx: -t.yx * d,
        yy: t.xx * d,
        dx: (t.xy * t.dy - t.yy * t.dx) * d,
        dy: (t.yx * t.dx - t.xx * t.dy) * d,
    })
}
fn mul(a: u8, b: u8) -> u8 {
    ((u32::from(a) * u32::from(b) + 255) >> 8) as u8
}

/// The pixel test of one clip rectangle: which pixel centers it keeps.
struct RectTest {
    aligned: bool,
    edges: [(f32, f32, f32); 4],
    twice_area: f32,
    xmin: f32,
    xmax: f32,
    ymin: f32,
    ymax: f32,
}
impl RectTest {
    /// `None` when the rectangle keeps no pixel.
    fn new(rect: Rect, transform: Transform, left: i32, top: i32, rows: usize) -> Option<Self> {
        if rect.x_min >= rect.x_max || rect.y_min >= rect.y_max {
            return None;
        }
        let bottom = top as f32 - rows as f32;
        let corners = [
            PointF::new(rect.x_min, rect.y_min),
            PointF::new(rect.x_max, rect.y_min),
            PointF::new(rect.x_max, rect.y_max),
            PointF::new(rect.x_min, rect.y_max),
        ]
        .map(|p| {
            let p = transform.apply(p);
            PointF::new(p.x - left as f32, p.y - bottom)
        });
        let [a, b, c, d] = corners;
        let mut twice_area = 0.;
        let edges = [(a, b), (b, c), (c, d), (d, a)].map(|(a, b)| {
            twice_area += a.x * b.y - b.x * a.y;
            let nx = b.y - a.y;
            let ny = a.x - b.x;
            (nx, ny, nx * a.x + ny * a.y)
        });
        if twice_area == 0. || !twice_area.is_finite() {
            return None;
        }
        let xmin = floorf(corners.iter().map(|p| p.x).fold(f32::INFINITY, f32::min));
        let xmax = ceilf(
            corners
                .iter()
                .map(|p| p.x)
                .fold(f32::NEG_INFINITY, f32::max),
        );
        let ymin = floorf(corners.iter().map(|p| p.y).fold(f32::INFINITY, f32::min));
        let ymax = ceilf(
            corners
                .iter()
                .map(|p| p.y)
                .fold(f32::NEG_INFINITY, f32::max),
        );
        Some(Self {
            aligned: transform.xy == 0. && transform.yx == 0.,
            edges,
            twice_area,
            xmin,
            xmax,
            ymin,
            ymax,
        })
    }
    fn keeps_x(&self, x: f32) -> bool {
        !(x < self.xmin || x >= self.xmax)
    }
    fn keeps_y(&self, y: f32) -> bool {
        !(y < self.ymin || y >= self.ymax)
    }
    fn keeps(&self, x: f32, y: f32) -> bool {
        self.keeps_x(x)
            && self.keeps_y(y)
            && (self.aligned
                || !self.edges.iter().any(|&(nx, ny, limit)| {
                    let pos = nx * x + ny * y;
                    if self.twice_area > 0. {
                        pos > limit
                    } else {
                        pos < limit
                    }
                }))
    }
    /// The kept columns and rows (from the top) of an axis-aligned
    /// rectangle, as half-open ranges.
    fn aligned_box(&self, width: usize, rows: usize) -> [usize; 4] {
        let column = |c: usize| self.keeps_x(c as f32 + 0.5);
        let row = |r: usize| self.keeps_y((rows - 1 - r) as f32 + 0.5);
        match (
            (0..width).position(column),
            (0..width).rposition(column),
            (0..rows).position(row),
            (0..rows).rposition(row),
        ) {
            (Some(x0), Some(x1), Some(y0), Some(y1)) => [x0, y0, x1 + 1, y1 + 1],
            _ => EMPTY,
        }
    }
}

// HarfBuzz raster rounds an axis-aligned clip outwards. For other transforms
// it tests pixel centers against the four directed edges in surface coordinates.
fn intersect_rect(
    rect: Rect,
    transform: Transform,
    left: i32,
    top: i32,
    width: usize,
    mask: &mut [u8],
) {
    let rows = mask.len() / width;
    let Some(test) = RectTest::new(rect, transform, left, top, rows) else {
        mask.fill(0);
        return;
    };
    // ADR 0168: row by row, without dividing the pixel index. Pixel
    // centers grow with the column, so an axis-aligned rectangle keeps
    // one run of columns, the same in every row it keeps.
    let column = |c: usize| test.keeps_x(c as f32 + 0.5);
    let kept = (0..width).position(column).map_or(width..width, |x0| {
        x0..(0..width).rposition(column).map_or(x0, |x1| x1 + 1)
    });
    for (r, line) in mask.chunks_exact_mut(width).enumerate() {
        let y = (rows - 1 - r) as f32 + 0.5;
        if !test.keeps_y(y) {
            line.fill(0);
        } else if test.aligned {
            let (before, rest) = line.split_at_mut_checked(kept.start).unwrap_or_default();
            before.fill(0);
            rest.get_mut(kept.len()..).unwrap_or_default().fill(0);
        } else {
            for (c, coverage) in line.iter_mut().enumerate() {
                if !test.keeps(c as f32 + 0.5, y) {
                    *coverage = 0;
                }
            }
        }
    }
}

const EMPTY: [usize; 4] = [0; 4];

/// The surface the clips cover: its left and top in pixels, its columns
/// and rows.
#[derive(Clone, Copy)]
struct Area {
    left: i32,
    top: i32,
    width: usize,
    rows: usize,
}

/// One clip of the stack. A clip made only of axis-aligned rectangles is
/// kept as its pixel box (columns `x0..x1`, rows `y0..y1` from the top,
/// coverage 255 inside and 0 outside), as HarfBuzz's `is_rect` clip is;
/// any other clip is a coverage mask.
#[derive(Clone, Debug)]
pub(crate) enum Clip {
    Rect([usize; 4]),
    Mask(Vec<u8>),
}
impl Clip {
    fn full(area: Area) -> Self {
        Self::Rect([0, 0, area.width, area.rows])
    }
    /// Writes the coverage of this clip to `out` (`width × rows` bytes).
    fn write_mask(&self, out: &mut Vec<u8>, area: Area) -> Option<()> {
        out.clear();
        match self {
            Self::Mask(mask) => out.extend_from_slice(mask),
            Self::Rect([x0, y0, x1, y1]) => {
                out.resize(area.width.checked_mul(area.rows)?, 0);
                if x0 < x1 {
                    for row in out.chunks_exact_mut(area.width).take(*y1).skip(*y0) {
                        row.get_mut(*x0..*x1)?.fill(255);
                    }
                }
            }
        }
        Some(())
    }
    /// This clip intersected with `rect` under `transform`.
    fn with_rect(
        &self,
        rect: Rect,
        transform: Transform,
        area: Area,
        pool: &mut Vec<Vec<u8>>,
    ) -> Option<Self> {
        let test = RectTest::new(rect, transform, area.left, area.top, area.rows);
        if let Self::Rect([x0, y0, x1, y1]) = *self
            && test.as_ref().is_none_or(|t| t.aligned)
        {
            let [a0, b0, a1, b1] = test.map_or(EMPTY, |t| t.aligned_box(area.width, area.rows));
            let clipped = [x0.max(a0), y0.max(b0), x1.min(a1), y1.min(b1)];
            let [x0, y0, x1, y1] = clipped;
            return Some(Self::Rect(if x0 < x1 && y0 < y1 { clipped } else { EMPTY }));
        }
        let mut mask = pool.pop().unwrap_or_default();
        self.write_mask(&mut mask, area)?;
        intersect_rect(rect, transform, area.left, area.top, area.width, &mut mask);
        Some(Self::Mask(mask))
    }
    /// The coverage of this clip, written to `spare` when it is a box.
    fn coverage<'a>(&'a self, spare: &'a mut Vec<u8>, area: Area) -> Option<&'a [u8]> {
        match self {
            Self::Mask(mask) => Some(mask),
            Self::Rect(_) => {
                self.write_mask(spare, area)?;
                Some(spare)
            }
        }
    }
}

/// The reused buffers of [`render`]: the clip, transform and group
/// stacks, spare masks and group surfaces, and the cells of glyph clips.
#[derive(Clone, Default, Debug)]
pub(crate) struct Work {
    clips: Vec<Clip>,
    matrices: Vec<Transform>,
    groups: Vec<Vec<u8>>,
    masks: Vec<Vec<u8>>,
    layers: Vec<Vec<u8>>,
    spare: Vec<u8>,
    cells: MaskCells,
}
impl Work {
    /// Returns the buffers of the stacks to the spares.
    fn recycle(&mut self) {
        self.masks
            .extend(self.clips.drain(..).filter_map(|c| match c {
                Clip::Mask(mask) => Some(mask),
                Clip::Rect(_) => None,
            }));
        self.layers.append(&mut self.groups);
        self.matrices.clear();
    }
}

fn fill_solid(pixels: &mut [u8], mask: &[u8], c: sofel_geom::Color) {
    let color = [mul(c.b, c.a), mul(c.g, c.a), mul(c.r, c.a), c.a];
    for (dst, &coverage) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
        let src = color.map(|v| mul(v, coverage));
        *dst = composite_pixel(src, *dst, CompositeMode::SrcOver, sqrtf);
    }
}

/// Paints the glyph into `image` and returns true only when every command
/// can be executed. `image` is left in an unspecified state otherwise.
pub(crate) fn render(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    image: &mut BgraImage,
) -> bool {
    if !matches!(
        sofel_color::glyph_color_format(outlines.font(), glyph.0),
        Some(
            sofel_color::ColorFormat::ColrV1
                | sofel_color::ColorFormat::Cbdt
                | sofel_color::ColorFormat::Sbix
        )
    ) {
        return false;
    }
    color.work.recycle();
    let drawn = draw(outlines, glyph, ppem, options, scratch, color, image).is_some();
    color.work.recycle();
    drawn
}

fn draw(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    image: &mut BgraImage,
) -> Option<()> {
    let mut rec = Recording::new();
    let painted = sofel_color::paint_recording_at(
        outlines.instance(),
        glyph.0,
        options,
        &mut color.paint,
        &mut rec,
    );
    let ext = match painted {
        Painted::ColrV1 => sofel_color::glyph_extents(outlines, glyph.0, &mut color.paint)?,
        Painted::Cbdt | Painted::Sbix => rec.commands().iter().find_map(|cmd| match cmd {
            PaintCommand::Image(image) => image.extents,
            _ => None,
        })?,
        _ => return None,
    };
    let scale = f32::from(ppem) / f32::from(outlines.font().units_per_em());
    let left = floorf(ext.x_bearing as f32 * scale) as i32;
    let top = ceilf(ext.y_bearing as f32 * scale) as i32;
    let right = ceilf(ext.x_bearing.saturating_add(ext.width) as f32 * scale) as i32;
    let bottom = floorf(ext.y_bearing.saturating_add(ext.height) as f32 * scale) as i32;
    let width = u32::try_from(right.checked_sub(left)?).ok()?;
    let rows = u32::try_from(top.checked_sub(bottom)?).ok()?;
    let n = usize::try_from(width.checked_mul(rows)?).ok()?;
    if n == 0 || width > 4096 || rows > 4096 {
        return None;
    }
    let mut pixels = core::mem::take(&mut image.pixels);
    pixels.clear();
    pixels.resize(n.checked_mul(4)?, 0);
    *image = BgraImage {
        left,
        top,
        width,
        rows,
        pixels,
    };
    let area = Area {
        left,
        top,
        width: usize::try_from(width).ok()?,
        rows: usize::try_from(rows).ok()?,
    };
    let width = area.width;
    let ColorScratch {
        work, png, decoded, ..
    } = color;
    let Work {
        clips,
        matrices,
        groups,
        masks,
        layers,
        spare,
        cells,
    } = work;
    clips.push(Clip::full(area));
    matrices.push(Transform::scale(scale, scale));
    // HarfBuzz hb-limits.hh: HB_BUDGET_RASTER_PIXELS and HB_BUDGET_RASTER_PAINT_PASSES.
    let mut budget = (1usize << 26).max(4 * n);
    let mut outline_budget = 1usize << 24;
    for command in rec.commands() {
        let t = *matrices.last()?;
        match command {
            PaintCommand::Image(encoded) if encoded.format == sofel_geom::ImageFormat::Png => {
                budget = budget.checked_sub(n)?;
                sofel_png::decode_for_paint_into(
                    encoded.data,
                    budget.min(4096 * 4096),
                    png,
                    decoded,
                )
                .ok()?;
                budget = budget.checked_sub(decoded.bgra.len() / 4)?;
                let src = BgraImage {
                    width: decoded.width,
                    rows: decoded.height,
                    pixels: core::mem::take(&mut decoded.bgra),
                    ..Default::default()
                };
                let painted = encoded.extents.and_then(|extents| {
                    let mask = clips.last()?.coverage(spare, area)?;
                    image.paint_bitmap(&src, extents, t, mask)
                });
                decoded.bgra = src.pixels;
                painted?;
            }
            // Recording always declines the nested glyph callback. Its expanded
            // paint operations immediately follow this notification in the stream.
            PaintCommand::ColorGlyph(_) => {}
            PaintCommand::PushTransform(other) => matrices.push(t.multiply(other)),
            PaintCommand::PopTransform => {
                matrices.pop()?;
            }
            PaintCommand::PopClip => {
                if let Clip::Mask(mask) = clips.pop()? {
                    masks.push(mask);
                }
            }
            PaintCommand::PushClipRectangle(rect) => {
                budget = budget.checked_sub(n)?;
                let clip = clips.last()?.with_rect(*rect, t, area, masks)?;
                clips.push(clip);
            }
            PaintCommand::PushClipGlyph(id) | PaintCommand::FillGlyph(id, _) => {
                budget = budget.checked_sub(n)?;
                outlines.load(GlyphId(*id), Scale::Unscaled, scratch).ok()?;
                let mut pen = PaintMask::new(t, outline_budget.min(1 << 20));
                scratch
                    .hb_decompose(1., 1., |cmd| match cmd {
                        HbOutlineCommand::MoveTo(p) => pen.move_to_float(p),
                        HbOutlineCommand::LineTo(p) => pen.line_to_float(p),
                        HbOutlineCommand::QuadTo(a, b) => pen.quad_to_float(a, b),
                        HbOutlineCommand::CubicTo(a, b, c) => pen.cubic_to_float(a, b, c),
                        HbOutlineCommand::Close => pen.close(),
                    })
                    .ok()?;
                outline_budget = outline_budget.checked_sub(pen.work_used())?;
                let mut mask = masks.pop().unwrap_or_default();
                clips.last()?.write_mask(&mut mask, area)?;
                pen.intersect(left, top, width, &mut mask, cells, &mut budget)?;
                if let PaintCommand::FillGlyph(_, solid) = command {
                    budget = budget.checked_sub(n)?;
                    fill_solid(&mut image.pixels, &mask, solid.color);
                    masks.push(mask);
                } else {
                    clips.push(Clip::Mask(mask));
                }
            }
            PaintCommand::PushGroup(_) => {
                budget = budget.checked_sub(n)?;
                let mut layer = layers.pop().unwrap_or_default();
                layer.clear();
                layer.resize(n.checked_mul(4)?, 0);
                groups.push(core::mem::replace(&mut image.pixels, layer));
            }
            PaintCommand::PopGroup(mode) => {
                budget = budget.checked_sub(n)?;
                let mut backdrop = groups.pop()?;
                composite_span(
                    backdrop.as_chunks_mut::<4>().0,
                    image.pixels.as_chunks::<4>().0,
                    *mode,
                    sqrtf,
                );
                layers.push(core::mem::replace(&mut image.pixels, backdrop));
            }
            PaintCommand::Fill(brush) => {
                budget = budget.checked_sub(n)?;
                let brush = rec.brush(brush);
                let mask = clips.last()?.coverage(spare, area)?;
                if let Brush::Solid(solid) = brush {
                    fill_solid(&mut image.pixels, mask, solid.color);
                    continue;
                }
                let inv = inverse(t)?;
                let mut first = width;
                let mut last = 0usize;
                let mut rows = 0usize;
                let mut start_y = None;
                for (y, line) in mask.chunks_exact(width).enumerate() {
                    if let Some(x) = line.iter().position(|a| *a != 0) {
                        first = first.min(x);
                        last = last.max(line.iter().rposition(|a| *a != 0)? + 1);
                        rows = y - *start_y.get_or_insert(y) + 1;
                    }
                }
                if rows == 0 {
                    continue;
                }
                let gradient = ColorGradient::with_atan2(&brush, (last - first) * rows, atan2f)?;
                for (j, row) in image.pixels.chunks_exact_mut(width * 4).enumerate() {
                    let alpha = mask.get(j * width..(j + 1) * width)?;

                    let mut p = inv.apply(PointF::new(
                        left as f32 + first as f32 + 0.5,
                        top as f32 - j as f32 - 0.5,
                    ));
                    for (pixel, &coverage) in
                        row.as_chunks_mut::<4>().0.iter_mut().zip(alpha).skip(first)
                    {
                        if coverage != 0 {
                            let src = gradient.sample(p, sqrtf).map(|c| mul(c, coverage));
                            let inv_alpha = 255u8.saturating_sub(src[3]);
                            for (d, s) in pixel.iter_mut().zip(src) {
                                *d = s.saturating_add(mul(*d, inv_alpha));
                            }
                        }
                        p.x += inv.xx;
                        p.y += inv.yx;
                    }
                }
            }
            _ => return None,
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use sofel_geom::Rect;

    #[test]
    fn adr0066_i2_rotated_clips_keep_parent_coverage_in_either_winding() {
        let rect = Rect {
            x_min: 0.,
            y_min: 0.,
            x_max: 2.,
            y_max: 2.,
        };
        for (xy, yy, dx, dy) in [(-1., 1., 2., 0.), (1., -1., 0., 2.)] {
            let t = Transform {
                xx: 1.,
                yx: 1.,
                xy,
                yy,
                dx,
                dy,
            };
            let mut mask = [128; 16];
            intersect_rect(rect, t, 0, 4, 4, &mut mask);
            assert_eq!(
                mask,
                [
                    0, 128, 128, 0, 128, 128, 128, 128, 128, 128, 128, 128, 0, 128, 128, 0
                ]
            );
        }
    }

    fn rect(x_min: f32, y_min: f32, x_max: f32, y_max: f32) -> Rect {
        Rect {
            x_min,
            y_min,
            x_max,
            y_max,
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn adr0165_i3_rectangle_clips_match_mask_clips() {
        let area = Area {
            left: -3,
            top: 7,
            width: 13,
            rows: 11,
        };
        let n = area.width * area.rows;
        let aligned = Transform {
            xx: 1.5,
            yx: 0.,
            xy: 0.,
            yy: 0.75,
            dx: 0.25,
            dy: -0.5,
        };
        let flipped = Transform {
            xx: -1.,
            yx: 0.,
            xy: 0.,
            yy: -2.,
            dx: 4.,
            dy: 3.,
        };
        let rotated = Transform {
            xx: 0.8,
            yx: 0.6,
            xy: -0.6,
            yy: 0.8,
            dx: 1.,
            dy: -1.,
        };
        let flat = Transform::scale(0., 1.);
        let a = (rect(-2.3, -1.6, 4.2, 5.1), aligned);
        let b = (rect(-1., -3., 3.5, 2.5), Transform::scale(1., 1.));
        let c = (rect(-4., -5., 1.5, 1.), flipped);
        let r = (rect(-2., -2., 3., 3.), rotated);
        let outside = (rect(40., 40., 50., 50.), aligned);
        let empty = (rect(1., 1., 1., 4.), aligned);
        let degenerate = (rect(0., 0., 2., 2.), flat);
        let huge = (rect(-1e30, -1e30, 1e30, 1e30), aligned);
        let cases: [&[(Rect, Transform)]; 11] = [
            &[a],
            &[a, b],
            &[a, b, c],
            &[c, a],
            &[a, r],
            &[r, a],
            &[a, r, b],
            &[a, outside],
            &[b, empty, a],
            &[degenerate, a],
            &[huge, b],
        ];
        for (k, case) in cases.iter().enumerate() {
            let mut expected = vec![255u8; n];
            for &(rect, t) in *case {
                intersect_rect(rect, t, area.left, area.top, area.width, &mut expected);
            }
            let mut pool = Vec::new();
            let mut clip = Clip::full(area);
            for &(rect, t) in *case {
                clip = clip.with_rect(rect, t, area, &mut pool).unwrap();
            }
            let all_aligned = case.iter().all(|(_, t)| t.xy == 0. && t.yx == 0.);
            assert_eq!(
                matches!(clip, Clip::Rect(_)),
                all_aligned,
                "case {k}: {clip:?}"
            );
            let mut actual = vec![7u8; 3];
            clip.write_mask(&mut actual, area).unwrap();
            assert_eq!(actual, expected, "case {k}");
        }
    }

    /// `intersect_rect` before ADR 0168: one pixel at a time.
    fn old_intersect_rect(
        rect: Rect,
        transform: Transform,
        left: i32,
        top: i32,
        width: usize,
        mask: &mut [u8],
    ) {
        let rows = mask.len() / width;
        let Some(test) = RectTest::new(rect, transform, left, top, rows) else {
            mask.fill(0);
            return;
        };
        for (i, coverage) in mask.iter_mut().enumerate() {
            let x = (i % width) as f32 + 0.5;
            let y = (rows - 1 - i / width) as f32 + 0.5;
            if !test.keeps(x, y) {
                *coverage = 0;
            }
        }
    }

    #[test]
    fn adr0168_i1_intersect_rect_matches_the_pixel_loop() {
        let mut state = 0x1234_5678_9abc_def1u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let rotated = Transform {
            xx: 0.8,
            yx: 0.6,
            xy: -0.6,
            yy: 0.8,
            dx: 1.,
            dy: -1.,
        };
        let skewed = Transform {
            xx: 1.,
            yx: 0.,
            xy: 0.5,
            yy: 1.,
            dx: 0.,
            dy: 0.,
        };
        let aligned = Transform {
            xx: 1.5,
            yx: 0.,
            xy: 0.,
            yy: 0.75,
            dx: 0.25,
            dy: -0.5,
        };
        let flipped = Transform {
            xx: -1.,
            yx: 0.,
            xy: 0.,
            yy: -2.,
            dx: 4.,
            dy: 3.,
        };
        let transforms = [
            Transform::scale(1., 1.),
            aligned,
            flipped,
            rotated,
            skewed,
            Transform::scale(0., 1.),
        ];
        let mut rects = vec![
            rect(-2.3, -1.6, 4.2, 5.1),
            rect(0., 0., 1., 1.),
            rect(0.5, 0.5, 0.5, 3.),
            rect(-1e30, -1e30, 1e30, 1e30),
            rect(40., 40., 50., 50.),
            rect(f32::NAN, 0., 2., 2.),
        ];
        for _ in 0..40 {
            let v = |n: u64| (n % 4000) as f32 / 100. - 20.;
            let (x0, y0) = (v(next()), v(next()));
            rects.push(rect(x0, y0, x0 + v(next()).abs(), y0 + v(next()).abs()));
        }
        for width in [1usize, 2, 7, 16, 33] {
            for rows in [1usize, 3, 16] {
                for (left, top) in [(0, 0), (-3, 7), (5, -2)] {
                    for &t in &transforms {
                        for &r in &rects {
                            let start: Vec<u8> =
                                (0..width * rows).map(|_| (next() >> 40) as u8).collect();
                            let mut old = start.clone();
                            old_intersect_rect(r, t, left, top, width, &mut old);
                            let mut new = start;
                            intersect_rect(r, t, left, top, width, &mut new);
                            assert_eq!(old, new, "{width}×{rows} {r:?} {t:?}");
                        }
                    }
                }
            }
        }
    }
}
