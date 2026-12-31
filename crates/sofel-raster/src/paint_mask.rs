//! HarfBuzz raster clip coverage in 24.8 coordinates (hb-raster-draw.cc,
//! HarfBuzz 15.1.0, Old MIT license in THIRD_PARTY_NOTICES.md).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
use alloc::vec::Vec;
use sofel_geom::{Pen, Point, PointF, Transform};

fn middle(a: PointF, b: PointF) -> PointF {
    PointF::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5)
}
fn fixed(v: f32) -> i64 {
    let scaled = v * 256.;
    i64::from(
        (if scaled < 0. {
            scaled - 0.5
        } else {
            scaled + 0.5
        }) as i32,
    )
}
#[derive(Clone, Debug)]
struct Edge {
    x: i64,
    y: i64,
    end: i64,
    slope: i64,
    wind: i64,
}
/// The cells of [`PaintMask::intersect`]: one change and area for every
/// pixel, plus per-row touched column bounds. Keep it and reuse it across
/// glyphs (ADR 0165); its contents never change a result.
#[derive(Clone, Default, Debug)]
pub struct MaskCells {
    cells: Vec<(i64, i64)>,
    row_bounds: Vec<(u32, u32)>,
}

/// A glyph clip assembled from transformed, unscaled outline points.
#[derive(Clone, Debug)]
pub struct PaintMask {
    matrix: Transform,
    current: PointF,
    start: PointF,
    edges: Vec<Edge>,
    work: usize,
    initial_work: usize,
    exhausted: bool,
}
impl Default for PaintMask {
    fn default() -> Self {
        Self::new(Transform::IDENTITY, 0)
    }
}
impl PaintMask {
    /// Start a glyph with an explicit curve subdivision and edge budget.
    pub fn new(matrix: Transform, work: usize) -> Self {
        Self {
            matrix,
            current: PointF::default(),
            start: PointF::default(),
            edges: Vec::new(),
            work,
            initial_work: work,
            exhausted: false,
        }
    }
    /// Clears emitted edges and resets contour state while retaining the
    /// edge buffer's allocated capacity (ADR 0245).
    pub fn clear(&mut self) {
        self.current = PointF::default();
        self.start = PointF::default();
        self.edges.clear();
        self.work = self.initial_work;
        self.exhausted = false;
    }
    /// Clears emitted edges and sets `matrix` and `work` for a new glyph
    /// while retaining the edge buffer's allocated capacity (ADR 0245).
    pub fn begin(&mut self, matrix: Transform, work: usize) {
        self.matrix = matrix;
        self.initial_work = work;
        self.clear();
    }
    /// Number of emitted outline chords charged to the shared glyph budget.
    pub fn work_used(&self) -> usize {
        self.initial_work.saturating_sub(self.work)
    }
    fn edge(&mut self, a: PointF, b: PointF) {
        if self.work == 0 {
            self.exhausted = true;
            return;
        }
        self.work -= 1;
        let (mut x, mut y, mut x1, mut end) = (fixed(a.x), fixed(a.y), fixed(b.x), fixed(b.y));
        if y == end {
            return;
        }
        let wind = if y > end {
            core::mem::swap(&mut y, &mut end);
            core::mem::swap(&mut x, &mut x1);
            -1
        } else {
            1
        };
        self.edges.push(Edge {
            x,
            y,
            end,
            slope: (x1 - x) * 65536 / (end - y),
            wind,
        });
    }
    fn quad(&mut self, a: PointF, b: PointF, c: PointF, depth: usize) {
        if self.exhausted {
            return;
        }
        if depth == 16
            || ((a.x + c.x - 2. * b.x).abs() <= 0.25 && (a.y + c.y - 2. * b.y).abs() <= 0.25)
        {
            self.edge(a, c);
            return;
        }
        let ab = middle(a, b);
        let bc = middle(b, c);
        let mid = middle(ab, bc);
        self.quad(a, ab, mid, depth + 1);
        self.quad(mid, bc, c, depth + 1);
    }
    fn cubic(&mut self, a: PointF, b: PointF, c: PointF, d: PointF, depth: usize) {
        if self.exhausted {
            return;
        }
        let flat = |a: f32, b: f32, c: f32, d: f32| {
            (2. * a - 3. * b + d).abs() <= 0.5 && (a - 3. * c + 2. * d).abs() <= 0.5
        };
        if depth == 16 || (flat(a.x, b.x, c.x, d.x) && flat(a.y, b.y, c.y, d.y)) {
            self.edge(a, d);
            return;
        }
        let ab = middle(a, b);
        let bc = middle(b, c);
        let cd = middle(c, d);
        let abc = middle(ab, bc);
        let bcd = middle(bc, cd);
        let mid = middle(abc, bcd);
        self.cubic(a, ab, abc, mid, depth + 1);
        self.cubic(mid, bcd, cd, d, depth + 1);
    }
    /// Multiply top-down parent coverage by the nonzero-winding glyph
    /// coverage, accumulating in `cells`.
    pub fn intersect(
        &self,
        left: i32,
        top: i32,
        width: usize,
        parent: &mut [u8],
        cells: &mut MaskCells,
        budget: &mut usize,
    ) -> Option<()> {
        self.intersect_bounded(left, top, width, parent, cells, budget)
            .map(|_| ())
    }

    /// Multiplies `parent` coverage by nonzero-winding glyph coverage and
    /// returns the tight `[x0, y0, x1, y1]` touched bounding box when non-empty.
    pub fn intersect_bounded(
        &self,
        left: i32,
        top: i32,
        width: usize,
        parent: &mut [u8],
        cells: &mut MaskCells,
        budget: &mut usize,
    ) -> Option<Option<[usize; 4]>> {
        if width == 0 || !parent.len().is_multiple_of(width) {
            return None;
        }
        let rows = parent.len() / width;
        self.intersect_inner::<false>(
            left,
            top,
            width,
            rows,
            [0, 0, width, rows],
            parent,
            cells,
            budget,
        )
    }

    /// Writes nonzero-winding glyph coverage clipped to axis-aligned `rect`
    /// (`[x0, y0, x1, y1]`) directly into `out`, resizing or truncating `out`
    /// to `width * rows` without prior `255`-filling or multiplication.
    #[allow(clippy::too_many_arguments)]
    pub fn intersect_rect_bounded(
        &self,
        left: i32,
        top: i32,
        width: usize,
        rows: usize,
        rect: [usize; 4],
        out: &mut Vec<u8>,
        cells: &mut MaskCells,
        budget: &mut usize,
    ) -> Option<Option<[usize; 4]>> {
        let len = width.checked_mul(rows)?;
        if out.len() < len {
            out.resize(len, 0);
        } else {
            out.truncate(len);
        }
        self.intersect_inner::<true>(left, top, width, rows, rect, out, cells, budget)
    }

    #[allow(clippy::too_many_arguments)]
    fn intersect_inner<const RECT_MASK: bool>(
        &self,
        left: i32,
        top: i32,
        width: usize,
        rows: usize,
        rect: [usize; 4],
        parent: &mut [u8],
        cells: &mut MaskCells,
        budget: &mut usize,
    ) -> Option<Option<[usize; 4]>> {
        if self.exhausted || width == 0 || parent.len() != width.checked_mul(rows)? {
            return None;
        }
        let _width_u32 = u32::try_from(width).ok()?;
        let rows_i64 = i64::try_from(rows).ok()?;
        let width_i64 = i64::try_from(width).ok()?;
        if rows == 0 {
            return Some(None);
        }
        if self.edges.is_empty() {
            parent.fill(0);
            return Some(None);
        }
        if cells.cells.len() < parent.len() {
            cells.cells.resize(parent.len(), (0, 0));
        }
        if cells.row_bounds.len() < rows {
            cells.row_bounds.resize(rows, (u32::MAX, 0));
        }
        struct ResetOnDrop<'a> {
            cells: &'a mut MaskCells,
            width: usize,
            rows: usize,
            active: bool,
        }
        impl Drop for ResetOnDrop<'_> {
            fn drop(&mut self) {
                if !self.active {
                    return;
                }
                for (y, bound) in self.cells.row_bounds.iter_mut().take(self.rows).enumerate() {
                    let (min_u32, max_u32) = *bound;
                    if min_u32 < max_u32 {
                        *bound = (u32::MAX, 0);
                        let min_x = min_u32 as usize;
                        let max_x = (max_u32 as usize).min(self.width);
                        let base = y * self.width;
                        if let Some(span) = self.cells.cells.get_mut(base + min_x..base + max_x) {
                            span.fill((0, 0));
                        }
                    }
                }
            }
        }
        let mut guard = ResetOnDrop {
            cells,
            width,
            rows,
            active: true,
        };
        let bottom = i64::from(top) - rows_i64;
        let start = i64::from(left);
        let stop = start + width_i64;
        {
            let cells_slice = &mut guard.cells.cells;
            let row_bounds = &mut guard.cells.row_bounds;
            for e in &self.edges {
                for row in (e.y >> 8).max(bottom)..((e.end + 255) >> 8).min(i64::from(top)) {
                    let surface_y = usize::try_from(i64::from(top) - 1 - row).ok()?;
                    let line = cells_slice.get_mut(surface_y * width..(surface_y + 1) * width)?;
                    let bound = row_bounds.get_mut(surface_y)?;
                    let min_y = e.y.max(row * 256);
                    let max_y = e.end.min(row * 256 + 256);
                    let xpos =
                        |y| e.x + (((i128::from(y - e.y) * i128::from(e.slope)) >> 16) as i64);
                    let (x0, x1) = (xpos(min_y), xpos(max_y));
                    let (c0, c1) = (x0 >> 8, x1 >> 8);
                    let dy = max_y - min_y;
                    let mut add = |col: i64, x: i64, end: i64, delta: i64| {
                        if col < start {
                            if let Some(first) = line.first_mut() {
                                first.0 += delta * e.wind;
                                bound.0 = 0;
                                bound.1 = bound.1.max(1);
                            }
                        } else if let Some(idx) = usize::try_from(col - start).ok()
                            && let Some(cell) = line.get_mut(idx)
                        {
                            cell.0 += delta * e.wind;
                            cell.1 += (x + end) * delta * e.wind;
                            if let Ok(idx_u32) = u32::try_from(idx) {
                                bound.0 = bound.0.min(idx_u32);
                                bound.1 = bound.1.max(idx_u32 + 1);
                            }
                        }
                    };
                    *budget = budget.checked_sub(1)?;
                    if c0 == c1 {
                        add(c0, x0 & 255, x1 & 255, dy);
                        continue;
                    }
                    let forward = c1 > c0;
                    let step = if forward { 1 } else { -1 };
                    let (begin, end) = if forward { (0, 256) } else { (256, 0) };
                    let first_boundary = (c0 + i64::from(forward)) * 256;
                    let first = (first_boundary - x0) * dy / (x1 - x0);
                    let per = (256 * dy / (x1 - x0)) * step;
                    add(c0, x0 & 255, end, first);
                    let low = c0.min(c1) + 1;
                    let high = c0.max(c1);
                    if low < start {
                        add(start - 1, begin, end, (high.min(start) - low) * per);
                    }
                    for col in low.max(start)..high.min(stop) {
                        *budget = budget.checked_sub(1)?;
                        add(col, begin, end, per);
                    }
                    add(c1, begin, x1 & 255, dy - first - (high - low) * per);
                }
            }
        }
        let mut x0 = width;
        let mut y0 = rows;
        let mut x1 = 0usize;
        let mut y1 = 0usize;
        let mut any_touched = false;
        let [rx0, ry0, rx1, ry1] = [
            rect[0].min(width),
            rect[1].min(rows),
            rect[2].min(width),
            rect[3].min(rows),
        ];
        let cells_slice = &mut guard.cells.cells;
        let row_bounds = &mut guard.cells.row_bounds;
        for (y, ((dst, line), bound)) in parent
            .chunks_exact_mut(width)
            .zip(cells_slice.chunks_exact_mut(width))
            .zip(row_bounds.iter_mut().take(rows))
            .enumerate()
        {
            let (min_u32, max_u32) = *bound;
            if min_u32 >= max_u32 {
                dst.fill(0);
                continue;
            }
            *bound = (u32::MAX, 0);
            let min_x = (min_u32 as usize).min(width);
            let max_x = (max_u32 as usize).min(width);
            let Some((before, rest)) = dst.split_at_mut_checked(min_x) else {
                continue;
            };
            before.fill(0);
            let Some((mid_dst, tail_dst)) = rest.split_at_mut_checked(max_x - min_x) else {
                continue;
            };
            let Some(mid_cells) = line.get_mut(min_x..max_x) else {
                continue;
            };
            let mut cover = 0i64;
            if RECT_MASK {
                let row_in_rect = y >= ry0 && y < ry1 && rx0 < rx1;
                if !row_in_rect {
                    for cell in mid_cells.iter_mut() {
                        let (change, _) = *cell;
                        *cell = (0, 0);
                        cover += change;
                    }
                    mid_dst.fill(0);
                    tail_dst.fill(0);
                } else {
                    for (col, (d, cell)) in
                        (min_x..max_x).zip(mid_dst.iter_mut().zip(mid_cells.iter_mut()))
                    {
                        let (change, area) = *cell;
                        *cell = (0, 0);
                        cover += change;
                        if col >= rx0 && col < rx1 {
                            let cov = (((cover * 512 - area).abs().min(131072) * 255 + 65536) >> 17)
                                as u32;
                            *d = cov as u8;
                        } else {
                            *d = 0;
                        }
                    }
                    let tail_cov = if cover == 0 {
                        0u32
                    } else {
                        (((cover * 512).abs().min(131072) * 255 + 65536) >> 17) as u32
                    };
                    if tail_cov == 0 || rx1 <= max_x {
                        tail_dst.fill(0);
                    } else {
                        let s0 = rx0.saturating_sub(max_x).min(tail_dst.len());
                        let s1 = rx1.saturating_sub(max_x).min(tail_dst.len());
                        if let Some(pre) = tail_dst.get_mut(..s0) {
                            pre.fill(0);
                        }
                        if let Some(mid) = tail_dst.get_mut(s0..s1) {
                            mid.fill(tail_cov as u8);
                        }
                        if let Some(post) = tail_dst.get_mut(s1..) {
                            post.fill(0);
                        }
                    }
                }
                let tail_nonzero =
                    cover != 0 && (((cover * 512).abs().min(131072) * 255 + 65536) >> 17) != 0;
                let row_x1 = if tail_nonzero { width } else { max_x };
                x0 = x0.min(min_x);
                y0 = y0.min(y);
                x1 = x1.max(row_x1);
                y1 = y1.max(y + 1);
                any_touched = true;
            } else {
                for (d, cell) in mid_dst.iter_mut().zip(mid_cells.iter_mut()) {
                    let (change, area) = *cell;
                    *cell = (0, 0);
                    cover += change;
                    let cov = (((cover * 512 - area).abs().min(131072) * 255 + 65536) >> 17) as u32;
                    *d = ((u32::from(*d) * cov + 255) >> 8) as u8;
                }
                let tail_cov = if cover == 0 {
                    0u32
                } else {
                    (((cover * 512).abs().min(131072) * 255 + 65536) >> 17) as u32
                };
                if tail_cov == 0 {
                    tail_dst.fill(0);
                } else if tail_cov != 255 {
                    for d in tail_dst {
                        *d = ((u32::from(*d) * tail_cov + 255) >> 8) as u8;
                    }
                }
                let row_x1 = if tail_cov == 0 { max_x } else { width };
                x0 = x0.min(min_x);
                y0 = y0.min(y);
                x1 = x1.max(row_x1);
                y1 = y1.max(y + 1);
                any_touched = true;
            }
        }
        guard.active = false;
        Some(if any_touched && x0 < x1 && y0 < y1 {
            Some([x0, y0, x1, y1])
        } else {
            None
        })
    }
}
impl PaintMask {
    /// Starts a contour using unrounded glyph coordinates.
    pub fn move_to_float(&mut self, p: PointF) {
        self.current = self.matrix.apply(p);
        self.start = self.current;
    }
    /// Adds a line using unrounded glyph coordinates.
    pub fn line_to_float(&mut self, p: PointF) {
        let end = self.matrix.apply(p);
        self.edge(self.current, end);
        self.current = end;
    }
    /// Adds a quadratic segment using unrounded glyph coordinates.
    pub fn quad_to_float(&mut self, b: PointF, p: PointF) {
        let end = self.matrix.apply(p);
        self.quad(self.current, self.matrix.apply(b), end, 0);
        self.current = end;
    }
    /// Adds a cubic segment using unrounded glyph coordinates.
    pub fn cubic_to_float(&mut self, b: PointF, c: PointF, p: PointF) {
        let end = self.matrix.apply(p);
        self.cubic(
            self.current,
            self.matrix.apply(b),
            self.matrix.apply(c),
            end,
            0,
        );
        self.current = end;
    }
}
fn float(p: Point) -> PointF {
    PointF::new(p.x as f32, p.y as f32)
}
impl Pen for PaintMask {
    fn move_to(&mut self, p: Point) {
        self.move_to_float(float(p));
    }
    fn line_to(&mut self, p: Point) {
        self.line_to_float(float(p));
    }
    fn quad_to(&mut self, b: Point, p: Point) {
        self.quad_to_float(float(b), float(p));
    }
    fn cubic_to(&mut self, b: Point, c: Point, p: Point) {
        self.cubic_to_float(float(b), float(c), float(p));
    }
    fn close(&mut self) {
        self.edge(self.current, self.start);
        self.current = self.start;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adr0245_i2_paint_mask_clear_retains_edges_capacity() {
        let mut mask = PaintMask::new(Transform::IDENTITY, 1 << 16);
        mask.move_to_float(PointF::new(0.0, 0.0));
        mask.quad_to_float(PointF::new(20.0, 5.0), PointF::new(30.0, 40.0));
        mask.line_to_float(PointF::new(0.0, 30.0));
        mask.close();

        let cap = mask.edges.capacity();
        let ptr = mask.edges.as_ptr();
        assert!(cap > 0 && !mask.edges.is_empty());

        mask.clear();
        assert!(mask.edges.is_empty());
        assert_eq!(mask.edges.capacity(), cap);
        assert_eq!(mask.edges.as_ptr(), ptr);
        assert_eq!(mask.work_used(), 0);

        mask.begin(Transform::scale(0.5, 0.5), 1 << 10);
        assert!(mask.edges.is_empty());
        assert_eq!(mask.edges.capacity(), cap);
        assert_eq!(mask.edges.as_ptr(), ptr);
        assert_eq!(mask.work_used(), 0);
    }

    fn reference_full_clear_intersect(
        mask: &PaintMask,
        left: i32,
        top: i32,
        width: usize,
        parent: &mut [u8],
        budget: &mut usize,
    ) -> Option<()> {
        if mask.exhausted || width == 0 || !parent.len().is_multiple_of(width) {
            return None;
        }
        let rows = parent.len() / width;
        let mut cells = alloc::vec![(0i64, 0i64); parent.len()];
        for e in &mask.edges {
            let bottom = i64::from(top) - i64::try_from(rows).ok()?;
            for row in (e.y >> 8).max(bottom)..((e.end + 255) >> 8).min(i64::from(top)) {
                let surface_y = usize::try_from(i64::from(top) - 1 - row).ok()?;
                let line = cells.get_mut(surface_y * width..(surface_y + 1) * width)?;
                let min_y = e.y.max(row * 256);
                let max_y = e.end.min(row * 256 + 256);
                let xpos = |y| e.x + (((i128::from(y - e.y) * i128::from(e.slope)) >> 16) as i64);
                let (x0, x1) = (xpos(min_y), xpos(max_y));
                let (c0, c1) = (x0 >> 8, x1 >> 8);
                let dy = max_y - min_y;
                let start = i64::from(left);
                let stop = start + i64::try_from(width).ok()?;
                let mut add = |col: i64, x: i64, end: i64, delta: i64| {
                    if col < start {
                        if let Some(first) = line.first_mut() {
                            first.0 += delta * e.wind;
                        }
                    } else if let Some(cell) = usize::try_from(col - start)
                        .ok()
                        .and_then(|i| line.get_mut(i))
                    {
                        cell.0 += delta * e.wind;
                        cell.1 += (x + end) * delta * e.wind;
                    }
                };
                *budget = budget.checked_sub(1)?;
                if c0 == c1 {
                    add(c0, x0 & 255, x1 & 255, dy);
                    continue;
                }
                let forward = c1 > c0;
                let step = if forward { 1 } else { -1 };
                let (begin, end) = if forward { (0, 256) } else { (256, 0) };
                let first_boundary = (c0 + i64::from(forward)) * 256;
                let first = (first_boundary - x0) * dy / (x1 - x0);
                let per = (256 * dy / (x1 - x0)) * step;
                add(c0, x0 & 255, end, first);
                let low = c0.min(c1) + 1;
                let high = c0.max(c1);
                if low < start {
                    add(start - 1, begin, end, (high.min(start) - low) * per);
                }
                for col in low.max(start)..high.min(stop) {
                    *budget = budget.checked_sub(1)?;
                    add(col, begin, end, per);
                }
                add(c1, begin, x1 & 255, dy - first - (high - low) * per);
            }
        }
        for (dst, line) in parent
            .chunks_exact_mut(width)
            .zip(cells.chunks_exact(width))
        {
            let mut cover = 0;
            for (d, &(change, area)) in dst.iter_mut().zip(line) {
                cover += change;
                let cov = (((cover * 512 - area).abs().min(131072) * 255 + 65536) >> 17) as u32;
                *d = ((u32::from(*d) * cov + 255) >> 8) as u8;
            }
        }
        Some(())
    }

    #[test]
    #[allow(clippy::unwrap_used, clippy::indexing_slicing)]
    fn adr0253_i4_paint_mask_sparse_sweep_matches_full_clear() {
        let mask_empty = PaintMask::new(Transform::IDENTITY, 1 << 16);
        let mut mask_outside = PaintMask::new(Transform::IDENTITY, 1 << 16);
        mask_outside.move_to_float(PointF::new(200.0, 200.0));
        mask_outside.line_to_float(PointF::new(220.0, 200.0));
        mask_outside.line_to_float(PointF::new(220.0, 220.0));
        mask_outside.close();

        let mut mask_wide = PaintMask::new(Transform::IDENTITY, 1 << 16);
        mask_wide.move_to_float(PointF::new(-10.0, -5.0));
        mask_wide.line_to_float(PointF::new(80.0, -5.0));
        mask_wide.line_to_float(PointF::new(80.0, 40.0));
        mask_wide.line_to_float(PointF::new(-10.0, 40.0));
        mask_wide.close();

        let mut mask_small = PaintMask::new(Transform::IDENTITY, 1 << 16);
        mask_small.move_to_float(PointF::new(5.25, 3.5));
        mask_small.quad_to_float(PointF::new(14.5, 4.0), PointF::new(13.0, 12.75));
        mask_small.line_to_float(PointF::new(6.0, 11.0));
        mask_small.close();

        let mut mask_left_open = PaintMask::new(Transform::IDENTITY, 1 << 16);
        mask_left_open.move_to_float(PointF::new(-5.0, 2.0));
        mask_left_open.line_to_float(PointF::new(-2.0, 2.0));
        mask_left_open.line_to_float(PointF::new(-2.0, 10.0));
        mask_left_open.line_to_float(PointF::new(-5.0, 10.0));
        mask_left_open.close();

        let mut cells = MaskCells::default();
        let cases = [
            (&mask_wide, -2, 30, 48, 36),
            (&mask_small, 0, 20, 24, 24),
            (&mask_empty, 0, 20, 24, 24),
            (&mask_outside, 0, 20, 24, 24),
            (&mask_left_open, 0, 20, 24, 24),
            (&mask_small, -2, 30, 48, 36),
        ];

        for (i, &(mask, left, top, width, rows)) in cases.iter().enumerate() {
            let init: Vec<u8> = (0..width * rows)
                .map(|k| ((k * 37 + i * 13) & 255) as u8)
                .collect();
            let mut expected = init.clone();
            let mut actual = init;
            let mut b_ref = 1_000_000usize;
            let mut b_act = 1_000_000usize;
            let r_ref =
                reference_full_clear_intersect(mask, left, top, width, &mut expected, &mut b_ref);
            let r_act =
                mask.intersect_bounded(left, top, width, &mut actual, &mut cells, &mut b_act);
            assert_eq!(r_ref.is_some(), r_act.is_some(), "case {i}");
            assert_eq!(b_ref, b_act, "budget case {i}");
            assert_eq!(actual, expected, "pixels case {i}");
            if let Some(Some([x0, y0, x1, y1])) = r_act {
                assert!(x0 < x1 && y0 < y1 && x1 <= width && y1 <= rows);
                for y in 0..rows {
                    for x in 0..width {
                        if x < x0 || x >= x1 || y < y0 || y >= y1 {
                            assert_eq!(
                                actual[y * width + x],
                                0,
                                "non-zero outside bounds case {i}"
                            );
                        }
                    }
                }
            } else {
                assert!(actual.iter().all(|&v| v == 0), "expected all zero case {i}");
            }
        }
    }

    #[test]
    #[allow(clippy::unwrap_used, clippy::indexing_slicing)]
    fn adr0439_i4_paint_mask_intersect_rect_bounded_matches_write_mask() {
        let mut mask_poly = PaintMask::new(Transform::IDENTITY, 1 << 16);
        mask_poly.move_to_float(PointF::new(3.25, 2.5));
        mask_poly.quad_to_float(PointF::new(15.5, 3.0), PointF::new(14.0, 13.75));
        mask_poly.line_to_float(PointF::new(4.0, 12.0));
        mask_poly.close();

        let mask_empty = PaintMask::new(Transform::IDENTITY, 1 << 16);
        let mut cells = MaskCells::default();

        for (i, &(mask, left, top, width, rows, rect)) in [
            (&mask_poly, 0, 20, 24, 24, [0, 0, 24, 24]),
            (&mask_poly, 0, 20, 24, 24, [5, 4, 18, 16]),
            (&mask_poly, 0, 20, 24, 24, [0, 0, 0, 0]),
            (&mask_poly, 0, 20, 24, 24, [20, 20, 24, 24]),
            (&mask_empty, 0, 20, 24, 24, [2, 2, 20, 20]),
        ]
        .iter()
        .enumerate()
        {
            let n = width * rows;
            let mut expected = alloc::vec![0u8; n];
            let [rx0, ry0, rx1, ry1] = rect;
            if rx0 < rx1 {
                for row in expected.chunks_exact_mut(width).take(ry1).skip(ry0) {
                    row[rx0..rx1].fill(255);
                }
            }
            let mut b_ref = 1_000_000usize;
            let mut b_act = 1_000_000usize;
            let r_ref = mask
                .intersect_bounded(left, top, width, &mut expected, &mut cells, &mut b_ref)
                .unwrap();

            let mut actual = alloc::vec![0x7Fu8; n + 17];
            let r_act = mask
                .intersect_rect_bounded(
                    left,
                    top,
                    width,
                    rows,
                    rect,
                    &mut actual,
                    &mut cells,
                    &mut b_act,
                )
                .unwrap();

            assert_eq!(r_act, r_ref, "bounds case {i}");
            assert_eq!(b_act, b_ref, "budget case {i}");
            assert_eq!(actual, expected, "mask bytes case {i}");
        }
    }
}
