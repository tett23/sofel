//! Drawing an outline whose points all lie inside its bitmap: no clipping,
//! no record of the touched cells, and one array of differences instead of
//! cover and area cells.
//!
//! A cell of FreeType's gray raster holds `cover` and `area`; the sweep
//! gives sample `x` the value `512 * (cover_0 + .. + cover_x) - area_x`.
//! That is the running sum of an array to which each cell adds
//! `512 * cover - area` at `x` and `area` at `x + 1`, so the array stores
//! only these differences and the sweep is one prefix sum (in wrapping
//! arithmetic, the same as FreeType's for every input).

use alloc::boxed::Box;

use sofel_geom::Point;

use crate::{Bitmap, FillRule, PixelBox, Rasterizer, RenderOptions, too_large};

/// The differences of one bitmap: 1 MiB, of which a bitmap uses only its own
/// part. A power of two, so that a masked index is always inside.
const CELLS: usize = 1 << 18;
const MASK: usize = CELLS - 1;
const ONE: i32 = 256;
/// The widest row, in samples: bounds the coordinates for `i32`.
const MAX_WIDTH: usize = 1024;

pub(crate) type Deltas = Box<[i32; CELLS]>;

/// A loaded outline: FreeType's points (26.6), tags and the inclusive last
/// point of each contour.
#[derive(Clone, Copy, Debug)]
pub struct OutlinePoints<'a> {
    /// The points.
    pub points: &'a [Point],
    /// The tag of each point; the low two bits are 1 on the curve, 0 for a
    /// quadratic and 2 for a cubic control point.
    pub tags: &'a [u8],
    /// The index of the last point of each contour.
    pub ends: &'a [usize],
}

struct Canvas<'a> {
    cells: &'a mut [i32; CELLS],
    stride: usize,
    /// The current point, 24.8.
    x: i32,
    y: i32,
}

impl Canvas<'_> {
    /// `FT_INTEGRATE`: cover `a` and area `a * s` in the cell at `i`.
    #[inline(always)]
    #[allow(clippy::indexing_slicing)] // The mask keeps the index inside.
    fn add(&mut self, i: usize, a: i32, s: i32) {
        let area = a.wrapping_mul(s);
        let rest = a.wrapping_shl(9).wrapping_sub(area);
        let p = &mut self.cells[i & MASK];
        *p = p.wrapping_add(rest);
        let q = &mut self.cells[i.wrapping_add(1) & MASK];
        *q = q.wrapping_add(area);
    }

    #[inline(always)]
    fn index(&self, ex: i32, ey: i32) -> usize {
        (ey.cast_unsigned() as usize)
            .wrapping_mul(self.stride)
            .wrapping_add(ex.cast_unsigned() as usize)
    }

    /// `gray_render_line` to a point in 24.8.
    #[inline(always)]
    fn line(&mut self, x2: i32, y2: i32) {
        let (x1, y1) = (self.x, self.y);
        self.x = x2;
        self.y = y2;
        let dy = y2.wrapping_sub(y1);
        if dy == 0 {
            return;
        }
        let dx = x2.wrapping_sub(x1);
        let (ex1, ey1, ex2, ey2) = (x1 >> 8, y1 >> 8, x2 >> 8, y2 >> 8);
        let i = self.index(ex1, ey1);
        if ex1 == ex2 && ey1 == ey2 {
            self.add(i, dy, (x1 & 255).wrapping_add(x2 & 255));
        } else if dx == 0 {
            self.vertical(i, (x1 & 255).wrapping_mul(2), y1, y2);
        } else {
            let ax = ex1.abs_diff(ex2);
            let ay = ey1.abs_diff(ey2);
            let steps = ax.wrapping_add(ay);
            if steps == 1 {
                let (fx, fy) = (x1 & 255, y1 & 255);
                if ax == 0 {
                    // Single horizontal pixel-boundary crossing: `t < 0` in `walk`.
                    let ady = dy.unsigned_abs();
                    let ry = u32::MAX.wrapping_div(ady.max(1));
                    let up = dy > 0;
                    let (out_y, in_y, step_y) = if up {
                        (ONE, 0, self.stride)
                    } else {
                        (0, ONE, self.stride.wrapping_neg())
                    };
                    let dy_cross = if up { ONE.wrapping_sub(fy) } else { fy };
                    let num = ady
                        .cast_signed()
                        .wrapping_mul(fx)
                        .wrapping_add(dx.wrapping_mul(dy_cross));
                    let v = udiv(num, ry);
                    self.add(i, out_y.wrapping_sub(fy), fx.wrapping_add(v));
                    self.add(
                        i.wrapping_add(step_y),
                        (y2 & 255).wrapping_sub(in_y),
                        v.wrapping_add(x2 & 255),
                    );
                } else {
                    // Single vertical pixel-boundary crossing: `t >= 0` in `walk`.
                    let adx = dx.unsigned_abs();
                    let rx = u32::MAX.wrapping_div(adx.max(1));
                    let right = dx > 0;
                    let (out_x, in_x, step_x) = if right {
                        (ONE, 0, 1usize)
                    } else {
                        (0, ONE, 1usize.wrapping_neg())
                    };
                    let dx_cross = if right { ONE.wrapping_sub(fx) } else { fx };
                    let num = adx
                        .cast_signed()
                        .wrapping_mul(fy)
                        .wrapping_add(dy.wrapping_mul(dx_cross));
                    let v = udiv(num, rx);
                    self.add(i, v.wrapping_sub(fy), fx.wrapping_add(out_x));
                    self.add(
                        i.wrapping_add(step_x),
                        (y2 & 255).wrapping_sub(v),
                        in_x.wrapping_add(x2 & 255),
                    );
                }
            } else {
                match (dx > 0, dy > 0) {
                    (true, true) => self.walk::<true, true>(i, x1, y1, x2, y2, steps),
                    (true, false) => self.walk::<true, false>(i, x1, y1, x2, y2, steps),
                    (false, true) => self.walk::<false, true>(i, x1, y1, x2, y2, steps),
                    (false, false) => self.walk::<false, false>(i, x1, y1, x2, y2, steps),
                }
            }
        }
    }

    /// A vertical line over at least two rows.
    #[inline(always)]
    fn vertical(&mut self, mut i: usize, s: i32, y1: i32, y2: i32) {
        let up = y2 > y1;
        let (full, step) = if up {
            (ONE, self.stride)
        } else {
            (-ONE, self.stride.wrapping_neg())
        };
        // The part of the first row: up to its top, or down to its bottom.
        let first = if up {
            ONE.wrapping_sub(y1 & 255)
        } else {
            (y1 & 255).wrapping_neg()
        };
        self.add(i, first, s);
        i = i.wrapping_add(step);
        let rows = (y1 >> 8).abs_diff(y2 >> 8);
        for _ in 1..rows {
            self.add(i, full, s);
            i = i.wrapping_add(step);
        }
        let last = if up {
            y2 & 255
        } else {
            (y2 & 255).wrapping_sub(ONE)
        };
        self.add(i, last, s);
    }

    /// The cells of a slanted line, one step to a neighbour at a time.
    ///
    /// FreeType carries `prod`, the cross product of the direction and the
    /// position from the cell's corner, and compares it to find the side
    /// the line leaves through. `t` is that test made linear: the line
    /// leaves through a vertical side when `t >= 0`. The numerators of
    /// `FT_UDIV` are linear in `t` too. The number of steps is the
    /// distance between the end cells, so the loop has no other branch.
    #[inline(always)]
    fn walk<const RIGHT: bool, const UP: bool>(
        &mut self,
        mut i: usize,
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        steps: u32,
    ) {
        let dx = x2.wrapping_sub(x1);
        let dy = y2.wrapping_sub(y1);
        let (adx, ady) = (dx.unsigned_abs(), dy.unsigned_abs());
        let rx = u32::MAX.wrapping_div(adx.max(1));
        let ry = u32::MAX.wrapping_div(ady.max(1));
        let wide = adx.wrapping_shl(8).cast_signed();
        let tall = ady.wrapping_shl(8).cast_signed();
        let (mut fx, mut fy) = (x1 & 255, y1 & 255);
        let prod = dx.wrapping_mul(fy).wrapping_sub(dy.wrapping_mul(fx));
        // The numerator of the crossing with the vertical side.
        let nx = if RIGHT {
            prod.wrapping_add(dy.wrapping_shl(8))
        } else {
            prod.wrapping_neg()
        };
        let limit = if RIGHT { wide } else { wide.wrapping_sub(1) };
        let mut t = if UP { limit.wrapping_sub(nx) } else { nx };
        let (out_x, in_x, step_x) = if RIGHT {
            (ONE, 0, 1usize)
        } else {
            (0, ONE, 1usize.wrapping_neg())
        };
        let (out_y, in_y, step_y) = if UP {
            (ONE, 0, self.stride)
        } else {
            (0, ONE, self.stride.wrapping_neg())
        };
        for _ in 0..steps {
            let side = t >= 0;
            let num_x = if UP { limit.wrapping_sub(t) } else { t };
            let num_y = match (RIGHT, UP) {
                (true, _) => t.wrapping_add(tall),
                (false, true) => !t,
                (false, false) => t.wrapping_neg(),
            };
            let num = if side { num_x } else { num_y };
            let r = if side { rx } else { ry };
            let v = udiv(num, r);
            let to_x = if side { out_x } else { v };
            let to_y = if side { v } else { out_y };
            self.add(i, to_y.wrapping_sub(fy), fx.wrapping_add(to_x));
            fx = if side { in_x } else { v };
            fy = if side { v } else { in_y };
            i = i.wrapping_add(if side { step_x } else { step_y });
            t = t.wrapping_add(if side { tall.wrapping_neg() } else { wide });
        }
        self.add(i, (y2 & 255).wrapping_sub(fy), fx.wrapping_add(x2 & 255));
    }

    /// `gray_render_conic`; the points are in 24.8.
    #[inline(always)]
    fn conic(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        let (x0, y0) = (self.x, self.y);
        let (bx, by) = (x1.wrapping_sub(x0), y1.wrapping_sub(y0));
        let ax = x2.wrapping_sub(x1).wrapping_sub(bx);
        let ay = y2.wrapping_sub(y1).wrapping_sub(by);
        let d = ax.unsigned_abs().max(ay.unsigned_abs());
        if d <= 256 {
            if d > 64 {
                self.line(x1.wrapping_add(ax >> 2), y1.wrapping_add(ay >> 2));
            }
            self.line(x2, y2);
            return;
        }
        // The least k with d >> 2k <= 64: 2^k lines.
        let k = 33u32.wrapping_sub((d / 65).leading_zeros()) >> 1;
        let shift = 16u32.wrapping_sub(k);
        let wide = |v: i32, s: u32| i64::from(v).wrapping_shl(s);
        let mut rx = wide(ax, shift.wrapping_mul(2));
        let mut ry = wide(ay, shift.wrapping_mul(2));
        let mut qx = wide(bx, shift.wrapping_add(17)).wrapping_add(rx);
        let mut qy = wide(by, shift.wrapping_add(17)).wrapping_add(ry);
        rx = rx.wrapping_mul(2);
        ry = ry.wrapping_mul(2);
        let mut px = wide(x0, 32);
        let mut py = wide(y0, 32);
        for _ in 0..1u32.wrapping_shl(k) {
            px = px.wrapping_add(qx);
            py = py.wrapping_add(qy);
            qx = qx.wrapping_add(rx);
            qy = qy.wrapping_add(ry);
            self.line(high(px), high(py));
        }
    }

    /// `gray_render_cubic` with `gray_split_cubic`; the points are in 24.8.
    fn cubic(&mut self, p1: [i32; 2], p2: [i32; 2], p3: [i32; 2]) {
        const DEPTH: usize = 16;
        let mut stack = [[[0i32; 2]; 3]; DEPTH];
        let mut depth = 0usize;
        let mut arc = [p1, p2, p3];
        loop {
            let p0 = [self.x, self.y];
            let [a, b, c] = arc;
            if depth.wrapping_add(1) < DEPTH && !flat(p0, a, b, c) {
                let mid = |f: fn(i32, i32, i32, i32) -> i32| {
                    [f(p0[0], a[0], b[0], c[0]), f(p0[1], a[1], b[1], c[1])]
                };
                let far = [
                    mid(|_, a, b, c| a.wrapping_add(b.wrapping_mul(2)).wrapping_add(c) >> 2),
                    mid(|_, _, b, c| b.wrapping_add(c) >> 1),
                    c,
                ];
                if let Some(e) = stack.get_mut(depth) {
                    *e = far;
                }
                depth = depth.wrapping_add(1);
                arc = [
                    mid(|z, a, _, _| z.wrapping_add(a) >> 1),
                    mid(|z, a, b, _| z.wrapping_add(a.wrapping_mul(2)).wrapping_add(b) >> 2),
                    mid(|z, a, b, c| {
                        z.wrapping_add(a.wrapping_add(b).wrapping_mul(3))
                            .wrapping_add(c)
                            >> 3
                    }),
                ];
                continue;
            }
            self.line(c[0], c[1]);
            if depth == 0 {
                return;
            }
            depth = depth.wrapping_sub(1);
            arc = stack.get(depth).copied().unwrap_or(arc);
        }
    }
}

/// Whether FreeType draws the arc as one line.
#[inline(always)]
fn flat(p0: [i32; 2], p1: [i32; 2], p2: [i32; 2], p3: [i32; 2]) -> bool {
    let far = |p0: i32, p1: i32, p2: i32, p3: i32| {
        // 2 * arc[0] - 3 * arc[1] + arc[3] and arc[0] - 3 * arc[2] + 2 * arc[3],
        // where FreeType's arc is from the end to the start.
        let u = p3
            .wrapping_mul(2)
            .wrapping_sub(p2.wrapping_mul(3))
            .wrapping_add(p0);
        let v = p3
            .wrapping_sub(p1.wrapping_mul(3))
            .wrapping_add(p0.wrapping_mul(2));
        (u.unsigned_abs() > 128) | (v.unsigned_abs() > 128)
    };
    !(far(p0[0], p1[0], p2[0], p3[0]) | far(p0[1], p1[1], p2[1], p3[1]))
}

/// `FT_UDIV` of a numerator that is not negative.
#[inline(always)]
fn udiv(a: i32, r: u32) -> i32 {
    let v = u64::from(a.cast_unsigned()).wrapping_mul(u64::from(r)) >> 32;
    (v as u32).cast_signed()
}

/// The high half: 32.32 to 24.8 as FreeType's `px >> 32`.
#[inline(always)]
fn high(v: i64) -> i32 {
    (v >> 32) as i32
}

/// The middle of two coordinates that are not negative (`(a + b) / 2`).
#[inline(always)]
fn mid(a: [i32; 2], b: [i32; 2]) -> [i32; 2] {
    [a[0].wrapping_add(b[0]) >> 1, a[1].wrapping_add(b[1]) >> 1]
}

impl OutlinePoints<'_> {
    /// `FT_Outline_Decompose` into the canvas, for points already known to
    /// be inside. `None` for an outline that FreeType refuses.
    #[inline(always)]
    fn draw(&self, offset: Point, multiplier: i32, canvas: &mut Canvas<'_>) -> Option<()> {
        if multiplier == 1 {
            self.draw_inner::<true>(offset, multiplier, canvas)
        } else {
            self.draw_inner::<false>(offset, multiplier, canvas)
        }
    }

    #[inline(always)]
    fn draw_inner<const MUL_ONE: bool>(
        &self,
        offset: Point,
        multiplier: i32,
        canvas: &mut Canvas<'_>,
    ) -> Option<()> {
        let mut first = 0usize;
        for &end in self.ends {
            let next = end.checked_add(1)?;
            let points = self.points.get(first..next)?;
            let tags = self.tags.get(first..next)?;
            first = next;
            draw_contour::<MUL_ONE>(points, tags, offset, multiplier, canvas)?;
        }
        Some(())
    }
}

/// One contour, as `FT_Outline_Decompose` with shift 0 and delta 0.
#[inline(always)]
fn draw_contour<const MUL_ONE: bool>(
    points: &[Point],
    tags: &[u8],
    offset: Point,
    multiplier: i32,
    canvas: &mut Canvas<'_>,
) -> Option<()> {
    let place = |p: &Point| {
        let x = p.x.wrapping_add(offset.x);
        let y = p.y.wrapping_add(offset.y);
        if MUL_ONE {
            [x, y]
        } else {
            [x.wrapping_mul(multiplier), y.wrapping_mul(multiplier)]
        }
    };
    let up = |p: [i32; 2]| [p[0].wrapping_mul(4), p[1].wrapping_mul(4)];
    let mut rest = points.iter().zip(tags);
    let (p0, t0) = rest.clone().next()?;
    let start = if t0 & 3 == 1 {
        rest.next();
        place(p0)
    } else {
        let (p, t) = (points.last()?, tags.last()?);
        if t & 3 == 1 {
            rest.next_back();
            place(p)
        } else if t & 3 == t0 & 3 {
            mid(place(p0), place(p))
        } else {
            return None;
        }
    };
    let s = up(start);
    canvas.x = s[0];
    canvas.y = s[1];
    while let Some((p, t)) = rest.next() {
        let p = place(p);
        match t & 3 {
            1 => {
                let q = up(p);
                canvas.line(q[0], q[1]);
            }
            0 => {
                let mut control = p;
                loop {
                    let c = up(control);
                    let Some((p, t)) = rest.next() else {
                        canvas.conic(c[0], c[1], s[0], s[1]);
                        return Some(());
                    };
                    let p = place(p);
                    if t & 3 == 1 {
                        let q = up(p);
                        canvas.conic(c[0], c[1], q[0], q[1]);
                        break;
                    }
                    if t & 3 != 0 {
                        return None;
                    }
                    let q = up(mid(control, p));
                    canvas.conic(c[0], c[1], q[0], q[1]);
                    control = p;
                }
            }
            _ => {
                let mut first = p;
                loop {
                    let (p, t) = rest.next()?;
                    if t & 3 != 2 {
                        return None;
                    }
                    let second = place(p);
                    let Some((p, t)) = rest.next() else {
                        canvas.cubic(up(first), up(second), s);
                        return Some(());
                    };
                    let p = place(p);
                    match t & 3 {
                        1 => {
                            canvas.cubic(up(first), up(second), up(p));
                            break;
                        }
                        2 => {
                            canvas.cubic(up(first), up(second), up(mid(second, p)));
                            first = p;
                        }
                        _ => return None,
                    }
                }
            }
        }
    }
    canvas.line(s[0], s[1]);
    Some(())
}

impl Rasterizer {
    /// Renders an outline as [`Rasterizer::render_placed`] does with the
    /// points moved by `offset` and multiplied by `multiplier`, without a
    /// [`Pen`](sofel_geom::Pen) between: for a bitmap of up to 1024 by
    /// 256 samples or as many in another shape, with every point inside.
    /// Returns whether it did; the bitmap is then
    /// [`Rasterizer::placed_bitmap`]. On `false`, nothing was drawn and the
    /// caller goes through the other functions, which also report the
    /// errors.
    pub fn render_points(
        &mut self,
        outline: OutlinePoints<'_>,
        offset: Point,
        multiplier: i32,
        pixel_box: PixelBox,
        options: RenderOptions,
    ) -> bool {
        let (w, h) = (pixel_box.width as usize, pixel_box.rows as usize);
        let scale = if options.overlap { 4usize } else { 1 };
        // Two columns on the right for a point on the right edge, one row
        // on the top for a point on the top edge.
        let Some(sw) = w.checked_mul(scale).filter(|&sw| sw <= MAX_WIDTH && w > 0) else {
            return false;
        };
        let stride = sw.wrapping_add(9) & !7;
        let Some(used) = h
            .checked_mul(scale)
            .and_then(|sh| sh.checked_add(1)?.checked_mul(stride))
            .filter(|&n| n <= CELLS && h > 0)
        else {
            return false;
        };
        // Far below the ends of `i32`: the sums below do not wrap.
        let far = |v: i32| v.unsigned_abs() > 1 << 30;
        if self.reference
            || far(offset.x)
            || far(offset.y)
            || self.band_cells < crate::BAND_CELLS
            || too_large(
                i64::from(pixel_box.left),
                i64::from(pixel_box.top),
                i64::from(pixel_box.width),
                i64::from(pixel_box.rows),
                options.ppem,
            )
        {
            return false;
        }
        let edge = |samples: usize| i32::try_from(samples.wrapping_mul(64)).unwrap_or(0);
        let (right, top) = (edge(w), edge(h));
        let (m, s) = (multiplier, i32::try_from(scale).unwrap_or(1));
        let outside = outline.points.iter().fold(m != s, |out, p| {
            let x = p.x.wrapping_add(offset.x);
            let y = p.y.wrapping_add(offset.y);
            out | (x.cast_unsigned() > right.cast_unsigned())
                | (y.cast_unsigned() > top.cast_unsigned())
        });
        if outside {
            return false;
        }
        if self.deltas.is_none() {
            self.deltas = <Deltas>::try_from(alloc::vec![0i32; CELLS].into_boxed_slice()).ok();
        }
        let Some(cells) = self.deltas.as_mut() else {
            return false;
        };
        let need = w.wrapping_mul(h).wrapping_add(stride);
        if self.pixels.len() < need {
            self.pixels.resize(need, 0);
        }
        let mut canvas = Canvas {
            cells,
            stride,
            x: 0,
            y: 0,
        };
        let drawn = outline.draw(offset, multiplier, &mut canvas);
        let Some(cells) = cells.get_mut(..used) else {
            return false;
        };
        if drawn.is_none() {
            cells.fill(0);
            return false;
        }
        let nonzero = options.fill == FillRule::NonZero;
        if scale == 1 {
            sofel_simd::sweep_deltas(cells, stride, &mut self.pixels, w, h, nonzero);
        } else {
            sofel_simd::sweep_deltas_4x4(cells, stride, &mut self.pixels, w, h, nonzero);
        }
        true
    }

    /// The bitmap of the last [`Rasterizer::render_points`] that returned
    /// `true`, given the same box.
    pub fn placed_bitmap(&self, pixel_box: PixelBox) -> Bitmap<'_> {
        let len = (pixel_box.width as usize).saturating_mul(pixel_box.rows as usize);
        Bitmap {
            left: pixel_box.left,
            top: pixel_box.top,
            width: pixel_box.width,
            rows: pixel_box.rows,
            pixels: self.pixels.get(..len).unwrap_or(&[]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixel_box;

    #[test]
    fn adr0402_i2_deltas_are_zero_after_render_and_fallback() {
        let mut raster = Rasterizer::new();
        let b = pixel_box(0, 0, 640, 640);
        let options = RenderOptions {
            fill: FillRule::NonZero,
            overlap: false,
            ppem: None,
        };
        let sq = [
            Point { x: 0, y: 0 },
            Point { x: 640, y: 0 },
            Point { x: 640, y: 640 },
            Point { x: 0, y: 640 },
        ];
        assert!(raster.render_points(
            OutlinePoints {
                points: &sq,
                tags: &[1, 1, 1, 1],
                ends: &[3],
            },
            b.shift(),
            1,
            b,
            options,
        ));
        assert!(
            raster
                .deltas
                .as_ref()
                .is_some_and(|d| d.iter().all(|&v| v == 0))
        );

        // Mid-outline failure after writing deltas in contour 1 must zero all of deltas.
        let bad_pts = [
            sq[0],
            sq[1],
            sq[2],
            sq[3],
            Point { x: 64, y: 64 },
            Point { x: 128, y: 64 },
            Point { x: 128, y: 128 },
            Point { x: 64, y: 128 },
        ];
        assert!(!raster.render_points(
            OutlinePoints {
                points: &bad_pts,
                tags: &[1, 1, 1, 1, 0, 3, 1, 1],
                ends: &[3, 7],
            },
            b.shift(),
            1,
            b,
            options,
        ));
        assert!(
            raster
                .deltas
                .as_ref()
                .is_some_and(|d| d.iter().all(|&v| v == 0))
        );
    }
}
