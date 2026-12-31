//! Anti-aliased rasterization with the arithmetic of FreeType's smooth
//! rasterizer (ADR 0012).
//!
//! Ported from FreeType 2.15.0 (commit 37515cf56ba3349656049edbed89ffc6f6466f2d):
//! `src/smooth/ftgrays.c` (`gray_render_line`, `gray_render_conic`,
//! `gray_render_cubic`, `gray_split_cubic`, `gray_sweep`, `FT_UDIV`,
//! `FT_FILL_RULE`), `src/smooth/ftsmooth.c` (`ft_smooth_render`,
//! `ft_smooth_raster_overlap`) and `src/base/ftobjs.c`
//! (`ft_glyphslot_preset_bitmap`). Copyright (C) 1996-2026 by David
//! Turner, Robert Wilhelm, and Werner Lemberg. Used under the FreeType
//! License (FTL); see THIRD_PARTY_NOTICES.md.
//!
//! The cover and area values put into each cell are FreeType's. Only the
//! storage differs: FreeType keeps cells in per-row linked lists in a
//! fixed pool; here they go into a dense array for a band of rows, with
//! one extra column on the left for cells left of the bitmap. A band's
//! array stays within a cell budget; taller glyphs are drawn band by
//! band, as FreeType does when its pool overflows.
//!
//! Outlines come in through [`Pen`] in 26.6 fixed point with y growing
//! upwards; the [`Bitmap`] that comes out has its rows from the top, and
//! [`Bitmap::left`] and [`Bitmap::top`] in whole pixels.
//!
//! # Example
//!
//! Render a 10 by 10 pixel square whose bottom-left corner is at (2, 3):
//!
//! ```
//! use sofel_geom::{Pen, Point};
//! use sofel_raster::{FillRule, Rasterizer, RenderOptions};
//!
//! // 26.6: 64 units are one pixel.
//! let p = |x: i32, y: i32| Point { x: x * 64, y: y * 64 };
//!
//! // Keep the Rasterizer and reuse it for the next outlines.
//! let mut raster = Rasterizer::new();
//! raster.clear();
//! raster.move_to(p(2, 3));
//! raster.line_to(p(12, 3));
//! raster.line_to(p(12, 13));
//! raster.line_to(p(2, 13));
//! raster.line_to(p(2, 3));
//! raster.close();
//!
//! let options = RenderOptions { fill: FillRule::NonZero, overlap: false, ppem: None };
//! let bitmap = raster.render(options)?;
//! assert_eq!((bitmap.left, bitmap.top), (2, 13));
//! assert_eq!((bitmap.width, bitmap.rows), (10, 10));
//! assert!(bitmap.pixels.iter().all(|&v| v == 255));
//! # Ok::<(), sofel_raster::RasterError>(())
//! ```

#![no_std]
#![warn(missing_docs)]
#![forbid(unsafe_code)]

extern crate alloc;

mod bitmap_paint;
mod blend;
mod color_gradient;
mod composite;
pub use composite::{composite_pixel, composite_span};
mod paint_mask;
pub use color_gradient::ColorGradient;
pub use paint_mask::{MaskCells, PaintMask};

pub use blend::{
    BgraImage, RgbaImage, blend_layer, blend_sampled, unpremultiply_bgra_to_rgba,
    unpremultiply_bgra_to_rgba_into,
};

mod bitmap_sdf;
mod direct;
mod harmony;
pub use direct::OutlinePoints;
mod outline_sdf;
mod sdf_math;
pub use bitmap_sdf::{BitmapSdfError, bitmap_sdf};
mod mono;
pub use harmony::LcdMode;
pub use mono::{MonoBitmap, MonoOptions, mono_pixel_box};

use alloc::vec::Vec;
use core::fmt;

use sofel_geom::{Command, Pen, Point};

/// How overlapping or self-intersecting contours are filled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FillRule {
    /// A point is inside where the winding number is not zero.
    NonZero,
    /// A point is inside where the winding number is odd.
    EvenOdd,
}

/// What to render, as `FT_Render_Glyph` with `FT_RENDER_MODE_NORMAL`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RenderOptions {
    /// The fill rule (FreeType's `FT_FILL_RULE`).
    pub fill: FillRule,
    /// The outline has FreeType's `FT_OUTLINE_OVERLAP`: render with 4x4
    /// supersampling.
    pub overlap: bool,
    /// `(x_ppem, y_ppem)` of the size, if known: like FreeType, refuse
    /// bitmaps wider than 16 x_ppem or taller than 16 y_ppem.
    pub ppem: Option<(u16, u16)>,
}

/// Why an outline could not be rendered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RasterError {
    /// The bitmap would be too large (FreeType's `Raster_Overflow`): 65536
    /// or more pixels wide or tall, an edge outside -2^24 to 2^24 pixels
    /// from the origin, wider or taller than [`RenderOptions::ppem`] allows, or,
    /// with [`RenderOptions::overlap`], more than 0x7FFF supersamples wide.
    TooLarge,
}

impl fmt::Display for RasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("bitmap too large")
    }
}

impl core::error::Error for RasterError {}

/// An 8-bit coverage image. Rows go from the top; `left` and `top` place
/// it like FreeType's `bitmap_left` and `bitmap_top`. It borrows the
/// pixels from the [`Rasterizer`] that rendered it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bitmap<'a> {
    /// The x of the left column, in pixels from the origin.
    pub left: i32,
    /// The y of the top edge, in pixels upwards from the origin.
    pub top: i32,
    /// The number of columns.
    pub width: u32,
    /// The number of rows.
    pub rows: u32,
    /// `width * rows` coverage values, 0 (outside) to 255 (fully
    /// covered), row by row from the top with no padding between rows.
    pub pixels: &'a [u8],
}

/// The default number of cells in one band (8 bytes each: 64 KiB).
const BAND_CELLS: usize = 8192;

const PIXEL_BITS: u32 = 8;
const ONE_PIXEL: i64 = 1 << PIXEL_BITS;

/// Flattened non-horizontal outline segment in 24.8 units, tagged with the
/// inclusive band range `[b_start, b_end]` it overlaps.
#[derive(Clone, Copy, Default)]
struct Edge {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    b_start: u32,
    b_end: u32,
}

/// Records an outline in 26.6 units through [`Pen`], then renders it.
///
/// The caller owns it as a cache: keep one and reuse it across glyphs so
/// that its buffers for commands, cells and pixels are allocated once.
/// Rendering does not forget the recorded outline; call
/// [`Rasterizer::clear`] before recording the next one. [`Pen::close`]
/// records nothing.
#[derive(Clone, Debug)]
pub struct Rasterizer {
    commands: Vec<Command>,
    /// Dense `[cover, area]` cells of a band; all zero between renders
    /// (ADR 0014). Stored as `[i32; 2]` for guaranteed layout in SIMD sweeps.
    cells: Vec<[i32; 2]>,
    /// Per band row: the lowest and highest touched column.
    extent: Vec<(usize, usize)>,
    hit_bits: Vec<u64>,
    /// Per pixel: the sum of the 4x4 supersamples (overlap only, when bands
    /// split inside a 4-subrow pixel row).
    sums: Vec<u16>,
    /// Single output pixel row accumulator for 4x4 subrow folding (ADR 0251).
    row_sums: Vec<u16>,
    /// Reusable flattened edges and band-bucket workspace for multi-band outlines.
    edges: Vec<Edge>,
    ordered_edges: Vec<Edge>,
    band_counts: Vec<usize>,
    active_edges: Vec<u32>,
    pixels: Vec<u8>,
    lcd_pixels: Vec<u8>,
    /// The differences of [`Rasterizer::render_points`]; all zero between
    /// renders.
    deltas: Option<direct::Deltas>,
    band_cells: usize,
    /// Sweep every cell as ADR 0012 did (the reference for tests).
    reference: bool,
}

/// Direct rasterization session returned by [`Rasterizer::begin_placed`],
/// writing [`Pen`] commands straight into L1 dense band cells (single-band)
/// or pre-clipped band edges (multi-band) without recording `commands`
/// (ADR 0255).
pub struct DirectPen<'a> {
    raster: Option<&'a mut Rasterizer>,
    options: RenderOptions,
    bounds: PixelBox,
    mode: DirectMode,
}

enum DirectMode {
    /// Width or height is 0.
    Empty,
    /// Single band (`sh <= band_rows`): writes directly into L1 dense cells.
    SingleBand {
        columns: usize,
        rows: usize,
        max_ex: i32,
        hit_stride: usize,
        cell_x: i64,
        cell_y: i64,
        has_point: bool,
    },
    /// Multi-band (`sh > band_rows`): flattens curves and records pre-clipped edges.
    MultiBand {
        sh: usize,
        band_rows: core::num::NonZeroUsize,
        max_ex: i32,
        cx: i64,
        cy: i64,
    },
}

impl Default for Rasterizer {
    fn default() -> Self {
        Rasterizer::new()
    }
}

impl core::fmt::Debug for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Edge")
            .field("b_start", &self.b_start)
            .field("b_end", &self.b_end)
            .finish()
    }
}

impl Pen for Rasterizer {
    fn move_to(&mut self, p: Point) {
        self.commands.push(Command::MoveTo(p));
    }
    fn line_to(&mut self, p: Point) {
        self.commands.push(Command::LineTo(p));
    }
    fn quad_to(&mut self, c: Point, p: Point) {
        self.commands.push(Command::QuadTo(c, p));
    }
    fn cubic_to(&mut self, c1: Point, c2: Point, p: Point) {
        self.commands.push(Command::CubicTo(c1, c2, p));
    }
    fn close(&mut self) {}
}

/// Where a bitmap goes and how large it is, like FreeType's
/// `bitmap_left`, `bitmap_top`, width and rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PixelBox {
    /// The x of the left column, in pixels from the origin.
    pub left: i32,
    /// The y of the top edge, in pixels upwards from the origin.
    pub top: i32,
    /// The number of columns.
    pub width: u32,
    /// The number of rows.
    pub rows: u32,
}

impl PixelBox {
    /// The offset that moves the bitmap's bottom-left corner to the
    /// origin, in 26.6 units (as `ft_smooth_render` translates the
    /// outline).
    pub fn shift(&self) -> Point {
        let rows = i32::try_from(self.rows).unwrap_or(i32::MAX);
        Point {
            x: self.left.saturating_mul(-64),
            y: rows.saturating_sub(self.top).saturating_mul(64),
        }
    }
}

/// The bitmap box for a control box in 26.6 units
/// (`ft_glyphslot_preset_bitmap`, normal mode): the box rounded outward
/// to whole pixels.
pub fn pixel_box(x_min: i32, y_min: i32, x_max: i32, y_max: i32) -> PixelBox {
    let (left, top, width, rows) = pixel_box_wide(
        i64::from(x_min),
        i64::from(y_min),
        i64::from(x_max),
        i64::from(y_max),
    );
    PixelBox {
        left: i32::try_from(left).unwrap_or(0),
        top: i32::try_from(top).unwrap_or(0),
        width: u32::try_from(width).unwrap_or(0),
        rows: u32::try_from(rows).unwrap_or(0),
    }
}

fn pixel_box_wide(x0: i64, y0: i64, x1: i64, y1: i64) -> (i64, i64, i64, i64) {
    let floor = |v: i64| (v >> 6).wrapping_add((v & 63) >> 6);
    let ceil = |v: i64| (v >> 6).wrapping_add((v & 63).wrapping_add(63) >> 6);
    let (left, bottom, right, top) = (floor(x0), floor(y0), ceil(x1), ceil(y1));
    (
        left,
        top,
        right.wrapping_sub(left),
        top.wrapping_sub(bottom),
    )
}

/// The control box of recorded commands, all points included.
fn control_box(commands: &[Command]) -> Option<(i64, i64, i64, i64)> {
    let mut points = commands.iter().flat_map(|c| {
        let (a, b, d) = match *c {
            Command::MoveTo(p) | Command::LineTo(p) => (Some(p), None, None),
            Command::QuadTo(c, p) => (Some(c), Some(p), None),
            Command::CubicTo(c1, c2, p) => (Some(c1), Some(c2), Some(p)),
            Command::Close => (None, None, None),
        };
        [a, b, d].into_iter().flatten()
    });
    let first = points.next()?;
    let init = (
        i64::from(first.x),
        i64::from(first.y),
        i64::from(first.x),
        i64::from(first.y),
    );
    Some(points.fold(init, |(a, b, c, d), p| {
        let (x, y) = (i64::from(p.x), i64::from(p.y));
        (a.min(x), b.min(y), c.max(x), d.max(y))
    }))
}

fn too_large(left: i64, top: i64, width: i64, rows: i64, ppem: Option<(u16, u16)>) -> bool {
    let bottom = top.wrapping_sub(rows);
    let right = left.wrapping_add(width);
    width >= 0x10000
        || rows >= 0x10000
        || left < -0x100_0000
        || right >= 0x100_0000
        || bottom < -0x100_0000
        || top >= 0x100_0000
        || ppem.is_some_and(|(x, y)| {
            width > i64::from(x).saturating_mul(16) || rows > i64::from(y).saturating_mul(16)
        })
}

/// `FT_FILL_RULE`: area to an 8-bit coverage (branchless, ADR 0255).
#[inline]
fn coverage(area: i32, fill: FillRule) -> u8 {
    let c = area >> (PIXEL_BITS * 2 + 1 - 8);
    match fill {
        FillRule::NonZero => {
            let mask = c >> 31;
            (c ^ mask).min(255).to_le_bytes()[0]
        }
        FillRule::EvenOdd => {
            let mask = ((c >> 8) & 1).wrapping_neg();
            (c ^ mask).to_le_bytes()[0]
        }
    }
}

#[inline]
fn mark_range_bits(bits: &mut [u64], col_lo: usize, col_hi: usize) {
    let w0 = col_lo >> 6;
    let w1 = col_hi >> 6;
    let b0 = col_lo & 63;
    let b1 = col_hi & 63;
    if w0 == w1 {
        if let Some(word) = bits.get_mut(w0) {
            let mask = (!0u64 << b0) & (!0u64 >> (63usize.saturating_sub(b1)));
            *word |= mask;
        }
    } else {
        if let Some(first) = bits.get_mut(w0) {
            *first |= !0u64 << b0;
        }
        if let Some(mid) = bits.get_mut(w0.saturating_add(1)..w1) {
            for w in mid {
                *w = !0u64;
            }
        }
        if let Some(last) = bits.get_mut(w1) {
            *last |= !0u64 >> (63usize.saturating_sub(b1));
        }
    }
}

#[inline(always)]
fn flush_row_extent(
    extent: &mut [(usize, usize)],
    hit_bits: &mut [u64],
    hit_stride: usize,
    row: usize,
    col_lo: usize,
    col_hi: usize,
) {
    if col_lo > col_hi {
        return;
    }
    if let Some(e) = extent.get_mut(row) {
        *e = (e.0.min(col_lo), e.1.max(col_hi));
    }
    if hit_stride > 0 {
        let row_base = row.wrapping_mul(hit_stride);
        if let Some(bits) = hit_bits.get_mut(row_base..row_base.saturating_add(hit_stride)) {
            mark_range_bits(bits, col_lo, col_hi);
        }
    }
}

/// Length-validated band workspace view (bounds checks hoisted to entry).
struct BandView<'a> {
    cells: &'a mut [[i32; 2]],
    extent: &'a mut [(usize, usize)],
    hit_bits: &'a mut [u64],
    columns: usize,
    hit_stride: usize,
    min_ex: i32,
    max_ex: i32,
    min_ey: i32,
    max_ey: i32,
}

#[inline]
fn trunc(v: i64) -> i32 {
    i32::try_from(v >> PIXEL_BITS).unwrap_or(if v < 0 { i32::MIN } else { i32::MAX })
}

#[inline]
fn fract(v: i64) -> i32 {
    i32::try_from(v & (ONE_PIXEL - 1)).unwrap_or(0)
}

/// `UPSCALE`: 26.6 to 24.8.
#[inline]
fn upscale(v: i32) -> i64 {
    i64::from(v).wrapping_mul(ONE_PIXEL >> 6)
}

/// `FT_UDIVPREP`: the reciprocal used by [`udiv`].
#[inline]
fn udiv_prep(c: bool, b: i64) -> i64 {
    if c {
        0xFFFF_FFFF_i64.checked_div(b).unwrap_or(0)
    } else {
        0
    }
}

/// `FT_UDIV`: an approximate division by multiplication and shift.
#[inline]
fn udiv(a: i64, r: i64) -> i32 {
    let v = (a.cast_unsigned().wrapping_mul(r.cast_unsigned())) >> 32;
    i32::from_ne_bytes(u32::try_from(v & 0xFFFF_FFFF).unwrap_or(0).to_ne_bytes())
}

impl<'a> BandView<'a> {
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn new(
        cells: &'a mut [[i32; 2]],
        extent: &'a mut [(usize, usize)],
        hit_bits: &'a mut [u64],
        columns: usize,
        rows_in_band: usize,
        hit_stride: usize,
        min_ex: i32,
        max_ex: i32,
        min_ey: i32,
        max_ey: i32,
    ) -> Self {
        let cell_len = columns.saturating_mul(rows_in_band);
        let hit_len = hit_stride.saturating_mul(rows_in_band);
        let cells = cells.get_mut(..cell_len).unwrap_or(&mut []);
        let extent = extent.get_mut(..rows_in_band).unwrap_or(&mut []);
        let hit_bits = hit_bits.get_mut(..hit_len).unwrap_or(&mut []);
        Self {
            cells,
            extent,
            hit_bits,
            columns,
            hit_stride,
            min_ex,
            max_ex,
            min_ey,
            max_ey,
        }
    }

    #[inline]
    fn clamped_col(&self, ex: i32) -> usize {
        let min_col = self.min_ex.wrapping_sub(1);
        let clamped = ex.max(min_col);
        usize::try_from(clamped.wrapping_sub(min_col)).unwrap_or(0)
    }

    #[inline(always)]
    fn integrate_at(&mut self, row: usize, col: usize, a: i32, b: i32) {
        if a == 0 {
            return;
        }
        let idx = row.wrapping_mul(self.columns).wrapping_add(col);
        if let Some(c) = self.cells.get_mut(idx) {
            c[0] = c[0].wrapping_add(a);
            c[1] = c[1].wrapping_add(a.wrapping_mul(b));
        }
        flush_row_extent(self.extent, self.hit_bits, self.hit_stride, row, col, col);
    }

    /// `gray_render_line` (the 64-bit version).
    #[inline(always)]
    fn line(&mut self, from_x: i64, from_y: i64, to_x: i64, to_y: i64, has_point: &mut bool) {
        if from_y == to_y {
            let ey = trunc(to_y);
            if ey >= self.min_ey && ey < self.max_ey && trunc(to_x) < self.max_ex {
                *has_point = true;
            }
            return;
        }
        let mut ey1 = trunc(from_y);
        let ey2 = trunc(to_y);
        let outside =
            (ey1 >= self.max_ey && ey2 >= self.max_ey) || (ey1 < self.min_ey && ey2 < self.min_ey);
        if outside {
            return;
        }
        self.line_inside(from_x, from_y, to_x, to_y, &mut ey1, ey2, has_point);
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn line_inside(
        &mut self,
        from_x: i64,
        from_y: i64,
        to_x: i64,
        to_y: i64,
        ey1: &mut i32,
        ey2: i32,
        has_point: &mut bool,
    ) {
        let ex1 = trunc(from_x);
        let ex2 = trunc(to_x);
        if ex1 >= self.max_ex && ex2 >= self.max_ex {
            return;
        }
        let fx1 = fract(from_x);
        let fy1 = fract(from_y);
        let fx2_end = fract(to_x);
        let fy2_end = fract(to_y);
        if ex1 == ex2 && *ey1 == ey2 {
            if *has_point && *ey1 >= self.min_ey && *ey1 < self.max_ey && ex1 < self.max_ex {
                let row = usize::try_from(ey1.wrapping_sub(self.min_ey)).unwrap_or(0);
                let col = self.clamped_col(ex1);
                self.integrate_at(
                    row,
                    col,
                    fy2_end.wrapping_sub(fy1),
                    fx1.wrapping_add(fx2_end),
                );
            }
            return;
        }
        if from_x == to_x {
            self.line_vertical(ex1, *ey1, ey2, fx1, fy1, fy2_end, to_y > from_y, has_point);
            return;
        }
        if *ey1 == ey2 {
            self.line_single_row(
                from_x, from_y, to_x, to_y, ex1, ex2, *ey1, fx1, fy1, fx2_end, fy2_end, has_point,
            );
            return;
        }
        self.line_general(
            from_x, from_y, to_x, to_y, ex1, ex2, ey1, ey2, fx1, fy1, fx2_end, fy2_end, has_point,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn line_vertical(
        &mut self,
        ex: i32,
        ey1: i32,
        ey2: i32,
        fx1: i32,
        fy1: i32,
        fy2_end: i32,
        up: bool,
        has_point: &mut bool,
    ) {
        if ex >= self.max_ex {
            return;
        }
        let col = self.clamped_col(ex);
        let two_fx = fx1.wrapping_mul(2);
        let one_i = 1i32 << PIXEL_BITS;
        let (r_lo, r_hi, mid_a) = if up {
            if *has_point && ey1 >= self.min_ey && ey1 < self.max_ey {
                let row = usize::try_from(ey1.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, one_i.wrapping_sub(fy1), two_fx);
            }
            (
                ey1.wrapping_add(1).max(self.min_ey),
                ey2.min(self.max_ey),
                one_i,
            )
        } else {
            if *has_point && ey1 >= self.min_ey && ey1 < self.max_ey {
                let row = usize::try_from(ey1.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, fy1.wrapping_neg(), two_fx);
            }
            (
                ey2.wrapping_add(1).max(self.min_ey),
                ey1.min(self.max_ey),
                one_i.wrapping_neg(),
            )
        };
        if r_lo < r_hi {
            let start_row = usize::try_from(r_lo.wrapping_sub(self.min_ey)).unwrap_or(0);
            let end_row = usize::try_from(r_hi.wrapping_sub(self.min_ey)).unwrap_or(0);
            let start_idx = start_row.wrapping_mul(self.columns).wrapping_add(col);
            let end_idx = end_row.wrapping_mul(self.columns);
            let area_delta = mid_a.wrapping_mul(two_fx);
            if let Some(span) = self.cells.get_mut(start_idx..end_idx) {
                for cell in span.iter_mut().step_by(self.columns) {
                    cell[0] = cell[0].wrapping_add(mid_a);
                    cell[1] = cell[1].wrapping_add(area_delta);
                }
            }
            if let Some(ext_span) = self.extent.get_mut(start_row..end_row) {
                for e in ext_span {
                    *e = (e.0.min(col), e.1.max(col));
                }
            }
            if self.hit_stride > 0 {
                let word = col >> 6;
                let bit = 1u64 << (col & 63);
                let h_start = start_row.wrapping_mul(self.hit_stride).wrapping_add(word);
                let h_end = end_row.wrapping_mul(self.hit_stride);
                if let Some(h_span) = self.hit_bits.get_mut(h_start..h_end) {
                    for w in h_span.iter_mut().step_by(self.hit_stride) {
                        *w |= bit;
                    }
                }
            }
        }
        if ey2 >= self.min_ey && ey2 < self.max_ey {
            let row = usize::try_from(ey2.wrapping_sub(self.min_ey)).unwrap_or(0);
            let end_a = if up {
                fy2_end
            } else {
                fy2_end.wrapping_sub(one_i)
            };
            self.integrate_at(row, col, end_a, two_fx);
            *has_point = true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn line_single_row(
        &mut self,
        from_x: i64,
        from_y: i64,
        to_x: i64,
        to_y: i64,
        mut ex1: i32,
        ex2: i32,
        ey: i32,
        mut fx1: i32,
        mut fy1: i32,
        fx2_end: i32,
        fy2_end: i32,
        has_point: &mut bool,
    ) {
        let row = usize::try_from(ey.wrapping_sub(self.min_ey)).unwrap_or(0);
        let dx = to_x.wrapping_sub(from_x);
        let dy = to_y.wrapping_sub(from_y);
        let mut prod = dx
            .wrapping_mul(i64::from(fy1))
            .wrapping_sub(dy.wrapping_mul(i64::from(fx1)));
        let dx_r = udiv_prep(true, dx);
        let dyo = dy.wrapping_mul(ONE_PIXEL);
        let one_i = 1i32 << PIXEL_BITS;
        let min_ex = self.min_ex;
        let max_ex = self.max_ex;
        let min_col = min_ex.wrapping_sub(1);
        let col_of = |ex: i32| usize::try_from(ex.max(min_col).wrapping_sub(min_col)).unwrap_or(0);
        let row_base = row.wrapping_mul(self.columns);
        let Some(row_cells) = self
            .cells
            .get_mut(row_base..row_base.saturating_add(self.columns))
        else {
            return;
        };

        if dx > 0 {
            let col_lo = col_of(ex1);
            let col_hi = col_of(ex2.min(max_ex.wrapping_sub(1)));
            let Some(span) = row_cells.get_mut(col_lo..=col_hi) else {
                return;
            };
            let mut c_left = 0i32;
            let mut a_left = 0i32;
            let mut skip_first = !*has_point;
            while ex1 < min_col {
                prod = prod.wrapping_add(dyo);
                let fy2 = udiv(prod, dx_r);
                if !skip_first {
                    let delta = fy2.wrapping_sub(fy1);
                    c_left = c_left.wrapping_add(delta);
                    a_left = a_left.wrapping_add(delta.wrapping_mul(fx1.wrapping_add(one_i)));
                }
                skip_first = false;
                fx1 = 0;
                fy1 = fy2;
                ex1 = ex1.wrapping_add(1);
                if ex1 == ex2 {
                    break;
                }
            }
            if ex1 < max_ex {
                *has_point = true;
            }
            let mut iter = span.iter_mut();
            let mut current_cell = iter.next();
            if let Some(first_cell) = current_cell.as_deref_mut()
                && (c_left != 0 || a_left != 0)
            {
                first_cell[0] = first_cell[0].wrapping_add(c_left);
                first_cell[1] = first_cell[1].wrapping_add(a_left);
            }
            while ex1 != ex2 {
                prod = prod.wrapping_add(dyo);
                let fy2 = udiv(prod, dx_r);
                if !skip_first && let Some(cell) = current_cell {
                    let delta = fy2.wrapping_sub(fy1);
                    cell[0] = cell[0].wrapping_add(delta);
                    cell[1] = cell[1].wrapping_add(delta.wrapping_mul(fx1.wrapping_add(one_i)));
                }
                skip_first = false;
                fx1 = 0;
                fy1 = fy2;
                ex1 = ex1.wrapping_add(1);
                if ex1 >= max_ex {
                    flush_row_extent(
                        self.extent,
                        self.hit_bits,
                        self.hit_stride,
                        row,
                        col_lo,
                        col_hi,
                    );
                    return;
                }
                *has_point = true;
                current_cell = iter.next();
            }
            if let Some(cell) = current_cell {
                let delta = fy2_end.wrapping_sub(fy1);
                cell[0] = cell[0].wrapping_add(delta);
                cell[1] = cell[1].wrapping_add(delta.wrapping_mul(fx1.wrapping_add(fx2_end)));
            }
            flush_row_extent(
                self.extent,
                self.hit_bits,
                self.hit_stride,
                row,
                col_lo,
                col_hi,
            );
        } else {
            let neg_dx_r = dx_r.wrapping_neg();
            let mut skip_first = !*has_point;
            while ex1 >= max_ex {
                let fy2 = udiv(prod.wrapping_neg(), neg_dx_r);
                prod = prod.wrapping_sub(dyo);
                skip_first = false;
                fx1 = one_i;
                fy1 = fy2;
                ex1 = ex1.wrapping_sub(1);
                if ex1 < max_ex {
                    *has_point = true;
                }
                if ex1 == ex2 {
                    if *has_point {
                        let col = col_of(ex1);
                        if let Some(cell) = row_cells.get_mut(col) {
                            let delta = fy2_end.wrapping_sub(fy1);
                            cell[0] = cell[0].wrapping_add(delta);
                            cell[1] =
                                cell[1].wrapping_add(delta.wrapping_mul(fx1.wrapping_add(fx2_end)));
                        }
                        flush_row_extent(
                            self.extent,
                            self.hit_bits,
                            self.hit_stride,
                            row,
                            col,
                            col,
                        );
                    }
                    return;
                }
            }
            let col_lo = col_of(ex2);
            let col_hi = col_of(ex1);
            let Some(span) = row_cells.get_mut(col_lo..=col_hi) else {
                return;
            };
            let mut iter = span.iter_mut().rev();
            while ex1 > ex2 && ex1 > min_col {
                let fy2 = udiv(prod.wrapping_neg(), neg_dx_r);
                prod = prod.wrapping_sub(dyo);
                if let Some(cell) = iter.next()
                    && !skip_first
                {
                    let delta = fy2.wrapping_sub(fy1);
                    cell[0] = cell[0].wrapping_add(delta);
                    cell[1] = cell[1].wrapping_add(delta.wrapping_mul(fx1));
                }
                skip_first = false;
                fx1 = one_i;
                fy1 = fy2;
                ex1 = ex1.wrapping_sub(1);
                *has_point = true;
            }
            let mut c_left = 0i32;
            let mut a_left = 0i32;
            while ex1 > ex2 {
                let fy2 = udiv(prod.wrapping_neg(), neg_dx_r);
                prod = prod.wrapping_sub(dyo);
                if !skip_first {
                    let delta = fy2.wrapping_sub(fy1);
                    c_left = c_left.wrapping_add(delta);
                    a_left = a_left.wrapping_add(delta.wrapping_mul(fx1));
                }
                skip_first = false;
                fx1 = one_i;
                fy1 = fy2;
                ex1 = ex1.wrapping_sub(1);
                *has_point = true;
            }
            if let Some(cell) = iter.next() {
                let delta = fy2_end.wrapping_sub(fy1);
                cell[0] = cell[0].wrapping_add(c_left).wrapping_add(delta);
                cell[1] = cell[1]
                    .wrapping_add(a_left)
                    .wrapping_add(delta.wrapping_mul(fx1.wrapping_add(fx2_end)));
            }
            flush_row_extent(
                self.extent,
                self.hit_bits,
                self.hit_stride,
                row,
                col_lo,
                col_hi,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn line_general(
        &mut self,
        from_x: i64,
        from_y: i64,
        to_x: i64,
        to_y: i64,
        mut ex1: i32,
        ex2: i32,
        ey1: &mut i32,
        ey2: i32,
        mut fx1: i32,
        mut fy1: i32,
        fx2_end: i32,
        fy2_end: i32,
        has_point: &mut bool,
    ) {
        let dx = to_x.wrapping_sub(from_x);
        let dy = to_y.wrapping_sub(from_y);
        let one = ONE_PIXEL;
        let one_i = 1i32 << PIXEL_BITS;
        let mut prod = dx
            .wrapping_mul(i64::from(fy1))
            .wrapping_sub(dy.wrapping_mul(i64::from(fx1)));
        let dx_r = udiv_prep(ex1 != ex2, dx);
        let dy_r = udiv_prep(*ey1 != ey2, dy);
        let dxo = dx.wrapping_mul(one);
        let dyo = dy.wrapping_mul(one);

        // Skip rows outside the band in O(1) when entering from below or above.
        if dy > 0 && *ey1 < self.min_ey {
            let y_entry = i128::from(self.min_ey) << PIXEL_BITS;
            let dy_128 = i128::from(dy);
            let dyo_128 = dy_128 << PIXEL_BITS;
            let num = i128::from(dx)
                .wrapping_mul(y_entry.wrapping_sub(i128::from(from_y)))
                .wrapping_add(dy_128.wrapping_mul(i128::from(from_x)));
            if let (Some(ex_e), Some(rem)) = (
                num.checked_div_euclid(dyo_128),
                num.checked_rem_euclid(dyo_128),
            ) && let (Ok(ex_i32), Ok(rem_i64)) = (i32::try_from(ex_e), i64::try_from(rem))
            {
                ex1 = ex_i32;
                fx1 = udiv(rem_i64, dy_r);
                fy1 = 0;
                prod = rem_i64.wrapping_neg();
                *ey1 = self.min_ey;
                if ex1 < self.max_ex {
                    *has_point = true;
                }
                if ex1 == ex2 && *ey1 == ey2 {
                    if *has_point && ex1 < self.max_ex {
                        let row = usize::try_from(ey1.wrapping_sub(self.min_ey)).unwrap_or(0);
                        let col = self.clamped_col(ex1);
                        self.integrate_at(
                            row,
                            col,
                            fy2_end.wrapping_sub(fy1),
                            fx1.wrapping_add(fx2_end),
                        );
                    }
                    return;
                }
            }
        } else if dy < 0 && *ey1 >= self.max_ey {
            let y_entry = i128::from(self.max_ey) << PIXEL_BITS;
            let m = i128::from(dy).wrapping_neg() << PIXEL_BITS;
            let num = i128::from(dx)
                .wrapping_mul(y_entry.wrapping_sub(i128::from(from_y)))
                .wrapping_add(i128::from(dy).wrapping_mul(i128::from(from_x)));
            let target = if dx > 0 {
                num.wrapping_neg()
            } else {
                num.wrapping_neg().wrapping_sub(1)
            };
            if let (Some(ex_e), Some(rem)) =
                (target.checked_div_euclid(m), target.checked_rem_euclid(m))
                && let (Ok(ex_i32), Ok(rem_i64)) = (i32::try_from(ex_e), i64::try_from(rem))
            {
                let prod_at_max = if dx > 0 {
                    rem_i64
                } else {
                    rem_i64.wrapping_add(1)
                };
                ex1 = ex_i32;
                fx1 = udiv(prod_at_max, dy_r.wrapping_neg());
                fy1 = one_i;
                prod = prod_at_max.wrapping_add(dxo);
                *ey1 = self.max_ey.wrapping_sub(1);
                if ex1 < self.max_ex {
                    *has_point = true;
                }
                if ex1 == ex2 && *ey1 == ey2 {
                    if *has_point && ex1 < self.max_ex {
                        let row = usize::try_from(ey1.wrapping_sub(self.min_ey)).unwrap_or(0);
                        let col = self.clamped_col(ex1);
                        self.integrate_at(
                            row,
                            col,
                            fy2_end.wrapping_sub(fy1),
                            fx1.wrapping_add(fx2_end),
                        );
                    }
                    return;
                }
            }
        }

        match (dx > 0, dy > 0) {
            (true, true) => self.line_general_quadrant::<true, true>(
                ex1, ex2, ey1, ey2, fx1, fy1, fx2_end, fy2_end, prod, dxo, dyo, dx_r, dy_r,
                has_point,
            ),
            (false, true) => self.line_general_quadrant::<false, true>(
                ex1, ex2, ey1, ey2, fx1, fy1, fx2_end, fy2_end, prod, dxo, dyo, dx_r, dy_r,
                has_point,
            ),
            (true, false) => self.line_general_quadrant::<true, false>(
                ex1, ex2, ey1, ey2, fx1, fy1, fx2_end, fy2_end, prod, dxo, dyo, dx_r, dy_r,
                has_point,
            ),
            (false, false) => self.line_general_quadrant::<false, false>(
                ex1, ex2, ey1, ey2, fx1, fy1, fx2_end, fy2_end, prod, dxo, dyo, dx_r, dy_r,
                has_point,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn line_general_quadrant<const DX_POS: bool, const DY_POS: bool>(
        &mut self,
        mut ex1: i32,
        ex2: i32,
        ey1: &mut i32,
        ey2: i32,
        mut fx1: i32,
        mut fy1: i32,
        fx2_end: i32,
        fy2_end: i32,
        mut prod: i64,
        dxo: i64,
        dyo: i64,
        dx_r: i64,
        dy_r: i64,
        has_point: &mut bool,
    ) {
        let one_i = 1i32 << PIXEL_BITS;
        let min_col = self.min_ex.wrapping_sub(1);
        let columns = self.columns;
        let min_ey = self.min_ey;
        let max_ey = self.max_ey;
        let max_ex = self.max_ex;
        let hit_stride = self.hit_stride;
        let extent = &mut *self.extent;
        let hit_bits = &mut *self.hit_bits;
        let cells = &mut *self.cells;

        let mut cur_row: Option<usize> = None;
        let mut row_cells: &mut [[i32; 2]] = &mut [];
        let mut row_lo = usize::MAX;
        let mut row_hi = 0usize;

        if *ey1 >= min_ey && *ey1 < max_ey {
            let r = usize::try_from(ey1.wrapping_sub(min_ey)).unwrap_or(0);
            let base = r.wrapping_mul(columns);
            if let Some(rc) = cells.get_mut(base..base.saturating_add(columns)) {
                cur_row = Some(r);
                row_cells = rc;
            }
        }

        let mut cell_active = *has_point && ex1 < max_ex && cur_row.is_some();

        loop {
            let step_x = match (DX_POS, DY_POS) {
                (true, true) => prod.wrapping_sub(dxo).wrapping_add(dyo) <= 0,
                (false, true) => prod > dxo,
                (true, false) => prod.wrapping_add(dyo) >= 0,
                (false, false) => prod <= 0,
            };

            if step_x {
                let (fx2, fy2) = if DX_POS {
                    prod = prod.wrapping_add(dyo);
                    (one_i, udiv(prod, dx_r))
                } else {
                    let fy2 = udiv(prod.wrapping_neg(), dx_r.wrapping_neg());
                    prod = prod.wrapping_sub(dyo);
                    (0, fy2)
                };
                if cell_active {
                    let a = fy2.wrapping_sub(fy1);
                    if a != 0 {
                        let col =
                            usize::try_from(ex1.max(min_col).wrapping_sub(min_col)).unwrap_or(0);
                        if let Some(cell) = row_cells.get_mut(col) {
                            cell[0] = cell[0].wrapping_add(a);
                            cell[1] = cell[1].wrapping_add(a.wrapping_mul(fx1.wrapping_add(fx2)));
                        }
                        row_lo = row_lo.min(col);
                        row_hi = row_hi.max(col);
                    }
                }
                if DX_POS {
                    fx1 = 0;
                    ex1 = ex1.wrapping_add(1);
                } else {
                    fx1 = one_i;
                    ex1 = ex1.wrapping_sub(1);
                }
                fy1 = fy2;
                cell_active = ex1 < max_ex && cur_row.is_some();
            } else {
                let (fx2, fy2) = if DY_POS {
                    prod = prod.wrapping_sub(dxo);
                    (udiv(prod.wrapping_neg(), dy_r), one_i)
                } else {
                    let fx2 = udiv(prod, dy_r.wrapping_neg());
                    prod = prod.wrapping_add(dxo);
                    (fx2, 0)
                };
                if cell_active {
                    let a = fy2.wrapping_sub(fy1);
                    if a != 0 {
                        let col =
                            usize::try_from(ex1.max(min_col).wrapping_sub(min_col)).unwrap_or(0);
                        if let Some(cell) = row_cells.get_mut(col) {
                            cell[0] = cell[0].wrapping_add(a);
                            cell[1] = cell[1].wrapping_add(a.wrapping_mul(fx1.wrapping_add(fx2)));
                        }
                        row_lo = row_lo.min(col);
                        row_hi = row_hi.max(col);
                    }
                }
                if let Some(r) = cur_row {
                    flush_row_extent(extent, hit_bits, hit_stride, r, row_lo, row_hi);
                }
                fx1 = fx2;
                if DY_POS {
                    fy1 = 0;
                    *ey1 = ey1.wrapping_add(1);
                    if *ey1 >= max_ey {
                        return;
                    }
                } else {
                    fy1 = one_i;
                    *ey1 = ey1.wrapping_sub(1);
                    if *ey1 < min_ey {
                        return;
                    }
                }
                row_lo = usize::MAX;
                row_hi = 0;
                if *ey1 >= min_ey && *ey1 < max_ey {
                    let r = usize::try_from(ey1.wrapping_sub(min_ey)).unwrap_or(0);
                    let base = r.wrapping_mul(columns);
                    if let Some(rc) = cells.get_mut(base..base.saturating_add(columns)) {
                        cur_row = Some(r);
                        row_cells = rc;
                    } else {
                        cur_row = None;
                        row_cells = &mut [];
                    }
                } else {
                    cur_row = None;
                    row_cells = &mut [];
                }
                cell_active = ex1 < max_ex && cur_row.is_some();
            }

            if ex1 < max_ex && cur_row.is_some() {
                *has_point = true;
            }
            if ex1 == ex2 && *ey1 == ey2 {
                break;
            }
        }

        if cell_active {
            let a = fy2_end.wrapping_sub(fy1);
            if a != 0 {
                let col = usize::try_from(ex1.max(min_col).wrapping_sub(min_col)).unwrap_or(0);
                if let Some(cell) = row_cells.get_mut(col) {
                    cell[0] = cell[0].wrapping_add(a);
                    cell[1] = cell[1].wrapping_add(a.wrapping_mul(fx1.wrapping_add(fx2_end)));
                }
                row_lo = row_lo.min(col);
                row_hi = row_hi.max(col);
            }
        }
        if let Some(r) = cur_row {
            flush_row_extent(extent, hit_bits, hit_stride, r, row_lo, row_hi);
        }
    }

    /// Whether all these y values are on one side outside the band.
    fn outside(&self, ys: &[i64]) -> bool {
        ys.iter().all(|&y| trunc(y) >= self.max_ey) || ys.iter().all(|&y| trunc(y) < self.min_ey)
    }

    /// `gray_render_conic` (the 64-bit version).
    fn conic(
        &mut self,
        cx: &mut i64,
        cy: &mut i64,
        control: Point,
        to: Point,
        has_point: &mut bool,
    ) {
        let (p0x, p0y) = (*cx, *cy);
        let (p1y, p2y) = (upscale(control.y), upscale(to.y));
        if self.outside(&[p0y, p1y, p2y]) {
            *cx = upscale(to.x);
            *cy = p2y;
            return;
        }
        decompose_conic(p0x, p0y, control, to, |nx, ny| {
            self.line(*cx, *cy, nx, ny, has_point);
            *cx = nx;
            *cy = ny;
        });
    }

    /// `gray_render_cubic` with `gray_split_cubic`.
    fn cubic(
        &mut self,
        cx: &mut i64,
        cy: &mut i64,
        c1: Point,
        c2: Point,
        to: Point,
        has_point: &mut bool,
    ) {
        let (p0x, p0y) = (*cx, *cy);
        let (p1y, p2y, p3y) = (upscale(c1.y), upscale(c2.y), upscale(to.y));
        if self.outside(&[p0y, p1y, p2y, p3y]) {
            *cx = upscale(to.x);
            *cy = p3y;
            return;
        }
        decompose_cubic(p0x, p0y, c1, c2, to, |nx, ny| {
            self.line(*cx, *cy, nx, ny, has_point);
            *cx = nx;
            *cy = ny;
        });
    }
}

fn decompose_conic(p0x: i64, p0y: i64, control: Point, to: Point, mut emit: impl FnMut(i64, i64)) {
    let (p1x, p1y) = (upscale(control.x), upscale(control.y));
    let (p2x, p2y) = (upscale(to.x), upscale(to.y));
    let bx = p1x.wrapping_sub(p0x);
    let by = p1y.wrapping_sub(p0y);
    let ax = p2x.wrapping_sub(p1x).wrapping_sub(bx);
    let ay = p2y.wrapping_sub(p1y).wrapping_sub(by);
    let mut d = ax.wrapping_abs().max(ay.wrapping_abs());
    if d <= ONE_PIXEL / 4 {
        emit(p2x, p2y);
        return;
    }
    let mut shift: u32 = 16;
    loop {
        d >>= 2;
        shift = shift.wrapping_sub(1);
        if d <= ONE_PIXEL / 4 {
            break;
        }
    }
    let count = 0x10000u32.checked_shr(shift).unwrap_or(0);
    let lshift = |v: i64, s: u32| v.cast_unsigned().wrapping_shl(s).cast_signed();
    let mut rx = lshift(ax, shift.wrapping_mul(2));
    let mut ry = lshift(ay, shift.wrapping_mul(2));
    let mut qx = lshift(bx, shift.wrapping_add(17)).wrapping_add(rx);
    let mut qy = lshift(by, shift.wrapping_add(17)).wrapping_add(ry);
    rx = rx.wrapping_mul(2);
    ry = ry.wrapping_mul(2);
    let mut px = lshift(p0x, 32);
    let mut py = lshift(p0y, 32);
    for _ in 0..count {
        px = px.wrapping_add(qx);
        py = py.wrapping_add(qy);
        qx = qx.wrapping_add(rx);
        qy = qy.wrapping_add(ry);
        emit(px >> 32, py >> 32);
    }
}

fn decompose_cubic(
    p0x: i64,
    p0y: i64,
    c1: Point,
    c2: Point,
    to: Point,
    mut emit: impl FnMut(i64, i64),
) {
    let mut stack = [(0i64, 0i64); 16 * 3 + 1];
    let set = |s: &mut [(i64, i64)], i: usize, v: (i64, i64)| {
        if let Some(e) = s.get_mut(i) {
            *e = v;
        }
    };
    set(&mut stack, 0, (upscale(to.x), upscale(to.y)));
    set(&mut stack, 1, (upscale(c2.x), upscale(c2.y)));
    set(&mut stack, 2, (upscale(c1.x), upscale(c1.y)));
    set(&mut stack, 3, (p0x, p0y));
    let get = |s: &[(i64, i64)], i: usize| s.get(i).copied().unwrap_or((0, 0));
    let half = ONE_PIXEL / 2;
    let mut arc = 0usize;
    loop {
        let a0 = get(&stack, arc);
        let a1 = get(&stack, arc.wrapping_add(1));
        let a2 = get(&stack, arc.wrapping_add(2));
        let a3 = get(&stack, arc.wrapping_add(3));
        let k = |p: i64, q: i64, r: i64| {
            p.wrapping_mul(2)
                .wrapping_sub(q.wrapping_mul(3))
                .wrapping_add(r)
                .wrapping_abs()
        };
        let l = |p: i64, q: i64, r: i64| {
            p.wrapping_sub(q.wrapping_mul(3))
                .wrapping_add(r.wrapping_mul(2))
                .wrapping_abs()
        };
        let split = arc.wrapping_add(6) < stack.len()
            && (k(a0.0, a1.0, a3.0) > half
                || k(a0.1, a1.1, a3.1) > half
                || l(a0.0, a2.0, a3.0) > half
                || l(a0.1, a2.1, a3.1) > half);
        if !split {
            emit(a0.0, a0.1);
            if arc == 0 {
                return;
            }
            arc = arc.wrapping_sub(3);
            continue;
        }
        // gray_split_cubic(base = arc), per axis.
        let sp = |b0: i64, b1: i64, b2: i64, b3: i64| {
            let mut a = b0.wrapping_add(b1);
            let b = b1.wrapping_add(b2);
            let mut c = b2.wrapping_add(b3);
            let n6 = b3;
            let n5 = c >> 1;
            c = c.wrapping_add(b);
            let n4 = c >> 2;
            let n1 = a >> 1;
            a = a.wrapping_add(b);
            let n2 = a >> 2;
            let n3 = a.wrapping_add(c) >> 3;
            [n1, n2, n3, n4, n5, n6]
        };
        let xs = sp(a0.0, a1.0, a2.0, a3.0);
        let ys = sp(a0.1, a1.1, a2.1, a3.1);
        for (i, (x, y)) in xs.iter().zip(ys.iter()).enumerate() {
            set(&mut stack, arc.wrapping_add(i).wrapping_add(1), (*x, *y));
        }
        arc = arc.wrapping_add(3);
    }
}

impl Rasterizer {
    /// An empty rasterizer whose bands hold at most 8192 cells (64 KiB).
    pub fn new() -> Rasterizer {
        Rasterizer::with_band_cells(BAND_CELLS)
    }

    /// A rasterizer whose bands hold at most `cells` cells (at least one
    /// row). Smaller bands use less memory and redraw the outline more
    /// often; the result is the same.
    pub fn with_band_cells(cells: usize) -> Rasterizer {
        Rasterizer {
            commands: Vec::new(),
            cells: Vec::new(),
            extent: Vec::new(),
            hit_bits: Vec::new(),
            sums: Vec::new(),
            row_sums: Vec::new(),
            edges: Vec::new(),
            ordered_edges: Vec::new(),
            band_counts: Vec::new(),
            active_edges: Vec::new(),
            pixels: Vec::new(),
            lcd_pixels: Vec::new(),
            deltas: None,
            band_cells: cells.max(1),
            reference: false,
        }
    }

    /// Sweeps every cell of the dense array, as ADR 0012 did, instead of
    /// only the touched ones (ADR 0014). The images are the same; tests
    /// use this as the reference.
    #[doc(hidden)]
    pub fn set_reference_sweep(&mut self, on: bool) {
        self.reference = on;
        self.cells.clear();
    }

    /// Number of recorded [`Command`]s currently buffered (for tests).
    #[doc(hidden)]
    pub fn command_count(&self) -> usize {
        self.commands.len()
    }

    /// Number of flattened [`Edge`]s currently buffered (for tests).
    #[doc(hidden)]
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Forgets the recorded outline.
    pub fn clear(&mut self) {
        self.commands.clear();
    }

    /// Begins a direct placed-rasterization session for `pixel_box` and
    /// `options` (ADR 0255), bypassing `commands` recording.
    ///
    /// Points sent to the returned [`DirectPen`] must already be shifted by
    /// `pixel_box.shift()` (and multiplied by 4 when `options.overlap` is
    /// true), as for [`Rasterizer::render_placed`]. Call
    /// [`DirectPen::finish`] to sweep and obtain the [`Bitmap`]. If the
    /// [`DirectPen`] is dropped without calling `finish`, any cells written
    /// in single-band mode are cleared back to zero.
    ///
    /// # Errors
    ///
    /// [`RasterError::TooLarge`] if the bitmap exceeds size limits.
    pub fn begin_placed(
        &mut self,
        pixel_box: PixelBox,
        options: RenderOptions,
    ) -> Result<DirectPen<'_>, RasterError> {
        if too_large(
            i64::from(pixel_box.left),
            i64::from(pixel_box.top),
            i64::from(pixel_box.width),
            i64::from(pixel_box.rows),
            options.ppem,
        ) {
            return Err(RasterError::TooLarge);
        }
        let (w, h) = (pixel_box.width as usize, pixel_box.rows as usize);
        let n_pixels = w.saturating_mul(h);
        if self.pixels.len() < n_pixels {
            self.pixels.resize(n_pixels, 0);
        } else {
            self.pixels.truncate(n_pixels);
        }
        if self.reference {
            self.pixels.fill(0);
        }
        if w == 0 || h == 0 {
            return Ok(DirectPen {
                raster: Some(self),
                options,
                bounds: pixel_box,
                mode: DirectMode::Empty,
            });
        }
        let scale: usize = if options.overlap {
            if u64::from(pixel_box.width).wrapping_mul(4) > 0x7FFF {
                return Err(RasterError::TooLarge);
            }
            4
        } else {
            1
        };
        let sw = w.saturating_mul(scale);
        let sh = h.saturating_mul(scale);
        let columns = sw.saturating_add(1);
        let mut band_rows = self.band_cells.checked_div(columns).unwrap_or(1).max(1);
        let fold_rows_in_band = scale == 4 && band_rows >= 4;
        if fold_rows_in_band {
            band_rows &= !3;
        }
        let max_ex = i32::try_from(sw).unwrap_or(i32::MAX);
        if scale != 1 && !fold_rows_in_band {
            self.sums.clear();
            self.sums.resize(w.saturating_mul(h), 0);
        } else if fold_rows_in_band && self.row_sums.len() < w {
            self.row_sums.resize(w, 0);
        }

        if band_rows >= sh {
            let always_dense = if fold_rows_in_band {
                w <= 256
            } else {
                scale == 1 && columns <= 256
            };
            let hit_stride = if always_dense {
                0
            } else {
                columns.div_ceil(64)
            };
            let n = columns.saturating_mul(sh);
            if self.cells.len() < n {
                self.cells.resize(n, [0, 0]);
            }
            self.extent.clear();
            self.extent.resize(sh, (usize::MAX, 0));
            if hit_stride > 0 {
                self.hit_bits.clear();
                self.hit_bits.resize(hit_stride.saturating_mul(sh), 0);
            }
            return Ok(DirectPen {
                raster: Some(self),
                options,
                bounds: pixel_box,
                mode: DirectMode::SingleBand {
                    columns,
                    rows: sh,
                    max_ex,
                    hit_stride,
                    cell_x: 0,
                    cell_y: 0,
                    has_point: false,
                },
            });
        }

        let Some(band_rows_nz) = core::num::NonZeroUsize::new(band_rows.max(1)) else {
            return Err(RasterError::TooLarge);
        };
        let num_bands = sh.div_ceil(band_rows_nz.get());
        self.edges.clear();
        self.band_counts.clear();
        self.band_counts.resize(num_bands.saturating_add(2), 0);
        Ok(DirectPen {
            raster: Some(self),
            options,
            bounds: pixel_box,
            mode: DirectMode::MultiBand {
                sh,
                band_rows: band_rows_nz,
                max_ex,
                cx: 0,
                cy: 0,
            },
        })
    }

    /// Renders the recorded outline as `FT_Render_Glyph` with
    /// `FT_RENDER_MODE_NORMAL` would, finding the bitmap box from the
    /// recorded points and moving them to it. FreeType decomposes the
    /// outline after that move, so to match it exactly when implied
    /// on-curve points are involved, record the outline already moved
    /// and use [`Rasterizer::render_placed`] instead. With
    /// `options.overlap`, the points are multiplied by 4 after the move.
    ///
    /// # Errors
    ///
    /// [`RasterError::TooLarge`] if the bitmap would be too large.
    pub fn render(&mut self, options: RenderOptions) -> Result<Bitmap<'_>, RasterError> {
        let (left, top, width, rows) = control_box(&self.commands)
            .map_or((0, 0, 0, 0), |(a, b, c, d)| pixel_box_wide(a, b, c, d));
        if too_large(left, top, width, rows, options.ppem) {
            return Err(RasterError::TooLarge);
        }
        let to_i32 = |v: i64| i32::try_from(v).unwrap_or(0);
        let to_u32 = |v: i64| u32::try_from(v).unwrap_or(0);
        let b = PixelBox {
            left: to_i32(left),
            top: to_i32(top),
            width: to_u32(width),
            rows: to_u32(rows),
        };
        let shift = b.shift();
        let mul = if options.overlap { 4 } else { 1 };
        self.render_box(b, shift, Point { x: mul, y: mul }, options)
    }

    /// Renders into `pixel_box` an outline that the caller recorded
    /// already moved by `pixel_box.shift()` (and, with
    /// `options.overlap`, multiplied by 4 after the move), as FreeType's
    /// smooth renderer has it. Get the box from the unmoved outline's
    /// control box with [`pixel_box`].
    ///
    /// # Errors
    ///
    /// [`RasterError::TooLarge`] if the bitmap would be too large.
    pub fn render_placed(
        &mut self,
        pixel_box: PixelBox,
        options: RenderOptions,
    ) -> Result<Bitmap<'_>, RasterError> {
        if too_large(
            i64::from(pixel_box.left),
            i64::from(pixel_box.top),
            i64::from(pixel_box.width),
            i64::from(pixel_box.rows),
            options.ppem,
        ) {
            return Err(RasterError::TooLarge);
        }
        self.render_box(pixel_box, Point::default(), Point { x: 1, y: 1 }, options)
    }

    /// Renders with every recorded point moved by `shift` and multiplied
    /// by `mul`.
    fn render_box(
        &mut self,
        b: PixelBox,
        shift: Point,
        mul: Point,
        options: RenderOptions,
    ) -> Result<Bitmap<'_>, RasterError> {
        let (w, h) = (b.width as usize, b.rows as usize);
        let n_pixels = w.saturating_mul(h);
        if self.pixels.len() < n_pixels {
            self.pixels.resize(n_pixels, 0);
        } else {
            self.pixels.truncate(n_pixels);
        }
        if self.reference {
            self.pixels.fill(0);
        }
        if w > 0 && h > 0 {
            let grid = if options.overlap {
                if u64::from(b.width).wrapping_mul(4) > 0x7FFF {
                    return Err(RasterError::TooLarge);
                }
                4
            } else {
                1
            };
            if !self.reference {
                self.sweep_bands(shift.x, shift.y, mul, grid, w, h, options.fill);
            } else {
                self.sweep_bands_reference(shift.x, shift.y, mul, grid, w, h, options.fill);
            }
        }
        Ok(Bitmap {
            left: b.left,
            top: b.top,
            width: b.width,
            rows: b.rows,
            pixels: &self.pixels,
        })
    }

    /// Scatters `self.edges` into `self.ordered_edges` using `self.band_counts`.
    fn finish_bucket_edges(&mut self) {
        let mut acc = 0usize;
        for slot in self.band_counts.iter_mut().skip(1) {
            acc = acc.saturating_add(*slot);
            *slot = acc;
        }
        self.ordered_edges.clear();
        self.ordered_edges.resize(self.edges.len(), Edge::default());
        for &edge in &self.edges {
            let bucket = usize::try_from(edge.b_start).unwrap_or(0).saturating_add(1);
            if let Some(cursor) = self.band_counts.get_mut(bucket) {
                let idx = *cursor;
                *cursor = idx.saturating_add(1);
                if let Some(dst) = self.ordered_edges.get_mut(idx) {
                    *dst = edge;
                }
            }
        }
        self.active_edges.clear();
    }

    /// Flattens `commands` once and buckets non-horizontal in-bounds edges by
    /// their first band when multiple bands are required (ADR 0251).
    fn bucket_band_edges(
        &mut self,
        dx: i32,
        dy: i32,
        mul: Point,
        sh: usize,
        band_rows: core::num::NonZeroUsize,
        max_ex: i32,
    ) -> usize {
        let num_bands = sh.div_ceil(band_rows.get());
        let max_ey_total = i32::try_from(sh).unwrap_or(i32::MAX);
        self.edges.clear();
        self.band_counts.clear();
        self.band_counts.resize(num_bands.saturating_add(2), 0);

        let tr = |p: Point| Point {
            x: p.x.wrapping_add(dx).wrapping_mul(mul.x),
            y: p.y.wrapping_add(dy).wrapping_mul(mul.y),
        };
        let mut cx = 0i64;
        let mut cy = 0i64;

        for c in &self.commands {
            match *c {
                Command::MoveTo(p) => {
                    let p = tr(p);
                    cx = upscale(p.x);
                    cy = upscale(p.y);
                }
                Command::LineTo(p) => {
                    let p = tr(p);
                    let nx = upscale(p.x);
                    let ny = upscale(p.y);
                    push_band_edge(
                        &mut self.edges,
                        &mut self.band_counts,
                        cx,
                        cy,
                        nx,
                        ny,
                        max_ey_total,
                        band_rows,
                        max_ex,
                    );
                    cx = nx;
                    cy = ny;
                }
                Command::QuadTo(c, p) => {
                    let c = tr(c);
                    let p = tr(p);
                    let (p1y, p2y) = (upscale(c.y), upscale(p.y));
                    if conic_outside_y(cy, p1y, p2y, max_ey_total) {
                        cx = upscale(p.x);
                        cy = p2y;
                    } else {
                        decompose_conic(cx, cy, c, p, |nx, ny| {
                            push_band_edge(
                                &mut self.edges,
                                &mut self.band_counts,
                                cx,
                                cy,
                                nx,
                                ny,
                                max_ey_total,
                                band_rows,
                                max_ex,
                            );
                            cx = nx;
                            cy = ny;
                        });
                    }
                }
                Command::CubicTo(c1, c2, p) => {
                    let c1 = tr(c1);
                    let c2 = tr(c2);
                    let p = tr(p);
                    let (p1y, p2y, p3y) = (upscale(c1.y), upscale(c2.y), upscale(p.y));
                    if cubic_outside_y(cy, p1y, p2y, p3y, max_ey_total) {
                        cx = upscale(p.x);
                        cy = p3y;
                    } else {
                        decompose_cubic(cx, cy, c1, c2, p, |nx, ny| {
                            push_band_edge(
                                &mut self.edges,
                                &mut self.band_counts,
                                cx,
                                cy,
                                nx,
                                ny,
                                max_ey_total,
                                band_rows,
                                max_ex,
                            );
                            cx = nx;
                            cy = ny;
                        });
                    }
                }
                Command::Close => {}
            }
        }

        self.finish_bucket_edges();
        num_bands
    }

    /// Draws and sweeps bucketed `ordered_edges` across all bands.
    #[allow(clippy::too_many_arguments)]
    fn sweep_multi_band(
        &mut self,
        sh: usize,
        band_rows: usize,
        num_bands: usize,
        fold_rows_in_band: bool,
        max_ex: i32,
        columns: usize,
        hit_stride: usize,
        scale: i32,
        w: usize,
        h: usize,
        fill: FillRule,
    ) {
        let mut band_idx = 0usize;
        let mut y0 = 0usize;
        while y0 < sh {
            let y1 = y0.saturating_add(band_rows).min(sh);
            let rows_in_band = y1.saturating_sub(y0);
            let n = columns.saturating_mul(rows_in_band);
            if self.cells.len() < n {
                self.cells.resize(n, [0, 0]);
            }
            self.extent.clear();
            self.extent.resize(rows_in_band, (usize::MAX, 0));
            self.hit_bits.clear();
            self.hit_bits
                .resize(hit_stride.saturating_mul(rows_in_band), 0);
            if band_idx < num_bands {
                let b_u32 = u32::try_from(band_idx).unwrap_or(u32::MAX);
                self.active_edges.retain(|&idx| {
                    self.ordered_edges
                        .get(usize::try_from(idx).unwrap_or(usize::MAX))
                        .is_some_and(|e| e.b_end >= b_u32)
                });
                let start = self.band_counts.get(band_idx).copied().unwrap_or(0);
                let end = self
                    .band_counts
                    .get(band_idx.saturating_add(1))
                    .copied()
                    .unwrap_or(start);
                {
                    let mut band = BandView::new(
                        &mut self.cells,
                        &mut self.extent,
                        &mut self.hit_bits,
                        columns,
                        rows_in_band,
                        hit_stride,
                        0,
                        max_ex,
                        i32::try_from(y0).unwrap_or(i32::MAX),
                        i32::try_from(y1).unwrap_or(i32::MAX),
                    );
                    let mut bx = 0i64;
                    let mut by = 0i64;
                    let mut positioned = false;
                    let mut draw_edge = |e: &Edge| {
                        if !positioned || bx != e.x0 || by != e.y0 {
                            bx = e.x0;
                            by = e.y0;
                            positioned = true;
                        }
                        let mut has_point = true;
                        band.line(bx, by, e.x1, e.y1, &mut has_point);
                        bx = e.x1;
                        by = e.y1;
                    };
                    for &idx in &self.active_edges {
                        if let Some(e) = self
                            .ordered_edges
                            .get(usize::try_from(idx).unwrap_or(usize::MAX))
                        {
                            draw_edge(e);
                        }
                    }
                    if let Some(slice) = self.ordered_edges.get(start..end) {
                        for e in slice {
                            draw_edge(e);
                        }
                    }
                }
                if let Some(slice) = self.ordered_edges.get(start..end) {
                    for (offset, e) in slice.iter().enumerate() {
                        if e.b_end > b_u32 {
                            self.active_edges.push(
                                u32::try_from(start.saturating_add(offset)).unwrap_or(u32::MAX),
                            );
                        }
                    }
                }
            }
            self.sweep_touched::<true>(y0, columns, scale, fold_rows_in_band, w, h, fill);
            y0 = y1;
            band_idx = band_idx.saturating_add(1);
        }
        if scale != 1 && !fold_rows_in_band {
            for (d, &v) in self.pixels.iter_mut().zip(&self.sums) {
                *d = u8::try_from(v).unwrap_or(u8::MAX);
            }
        }
    }

    /// Draws all bands of a `w * scale` by `h * scale` raster of the
    /// outline moved by `(dx, dy)` and multiplied by `mul`, and writes
    /// (scale 1) or folds 4x4 samples (scale 4) into the pixels.
    #[allow(clippy::too_many_arguments)]
    fn sweep_bands(
        &mut self,
        dx: i32,
        dy: i32,
        mul: Point,
        scale: i32,
        w: usize,
        h: usize,
        fill: FillRule,
    ) {
        let sw = w.saturating_mul(usize::try_from(scale).unwrap_or(1));
        let sh = h.saturating_mul(usize::try_from(scale).unwrap_or(1));
        let columns = sw.saturating_add(1);
        let mut band_rows = self.band_cells.checked_div(columns).unwrap_or(1).max(1);
        let fold_rows_in_band = scale == 4 && band_rows >= 4;
        if fold_rows_in_band {
            band_rows &= !3;
        }
        let max_ex = i32::try_from(sw).unwrap_or(i32::MAX);
        let hit_stride = columns.div_ceil(64);
        if scale != 1 && !fold_rows_in_band {
            self.sums.clear();
            self.sums.resize(w.saturating_mul(h), 0);
        } else if fold_rows_in_band && self.row_sums.len() < w {
            self.row_sums.resize(w, 0);
        }

        if band_rows < sh
            && let Some(nz) = core::num::NonZeroUsize::new(band_rows.max(1))
        {
            let num_bands = self.bucket_band_edges(dx, dy, mul, sh, nz, max_ex);
            self.sweep_multi_band(
                sh,
                band_rows,
                num_bands,
                fold_rows_in_band,
                max_ex,
                columns,
                hit_stride,
                scale,
                w,
                h,
                fill,
            );
            return;
        }

        let always_dense = if fold_rows_in_band {
            w <= 256
        } else {
            scale == 1 && columns <= 256
        };
        let single_hit_stride = if always_dense { 0 } else { hit_stride };
        let n = columns.saturating_mul(sh);
        if self.cells.len() < n {
            // The cells are zero between renders: only grow.
            self.cells.resize(n, [0, 0]);
        }
        self.extent.clear();
        self.extent.resize(sh, (usize::MAX, 0));
        if single_hit_stride > 0 {
            self.hit_bits.clear();
            self.hit_bits
                .resize(single_hit_stride.saturating_mul(sh), 0);
        }
        {
            let mut band = BandView::new(
                &mut self.cells,
                &mut self.extent,
                &mut self.hit_bits,
                columns,
                sh,
                single_hit_stride,
                0,
                max_ex,
                0,
                i32::try_from(sh).unwrap_or(i32::MAX),
            );
            draw_commands_into_band(&self.commands, &mut band, dx, dy, mul);
        }
        self.sweep_touched::<true>(0, columns, scale, fold_rows_in_band, w, h, fill);
        if scale != 1 && !fold_rows_in_band {
            // A pixel's 16 samples add at most 16 each, so FreeType's
            // `sum - (sum >> 8)` per sample equals min(total, 255).
            for (d, &v) in self.pixels.iter_mut().zip(&self.sums) {
                *d = u8::try_from(v).unwrap_or(u8::MAX);
            }
        }
    }

    /// Reference dense-array band sweep used by `set_reference_sweep(true)`.
    #[allow(clippy::too_many_arguments)]
    fn sweep_bands_reference(
        &mut self,
        dx: i32,
        dy: i32,
        mul: Point,
        scale: i32,
        w: usize,
        h: usize,
        fill: FillRule,
    ) {
        let sw = w.saturating_mul(usize::try_from(scale).unwrap_or(1));
        let sh = h.saturating_mul(usize::try_from(scale).unwrap_or(1));
        let columns = sw.saturating_add(1);
        let band_rows = self.band_cells.checked_div(columns).unwrap_or(1).max(1);
        let max_ex = i32::try_from(sw).unwrap_or(i32::MAX);
        let mut row_cov: Vec<u8> = Vec::new();
        let mut y0 = 0usize;
        while y0 < sh {
            let y1 = y0.saturating_add(band_rows).min(sh);
            let rows_in_band = y1.saturating_sub(y0);
            let n = columns.saturating_mul(rows_in_band);
            self.cells.clear();
            self.cells.resize(n, [0, 0]);
            self.extent.clear();
            self.extent.resize(rows_in_band, (usize::MAX, 0));
            {
                let mut band = BandView::new(
                    &mut self.cells,
                    &mut self.extent,
                    &mut self.hit_bits,
                    columns,
                    rows_in_band,
                    0,
                    0,
                    max_ex,
                    i32::try_from(y0).unwrap_or(i32::MAX),
                    i32::try_from(y1).unwrap_or(i32::MAX),
                );
                draw_commands_into_band(&self.commands, &mut band, dx, dy, mul);
            }
            self.sweep_full(y0, rows_in_band, columns, scale, w, h, fill, &mut row_cov);
            y0 = y1;
        }
    }

    /// `gray_sweep` over every cell of the band, as ADR 0012 did: the
    /// reference for [`Rasterizer::set_reference_sweep`].
    #[allow(clippy::too_many_arguments)]
    fn sweep_full(
        &mut self,
        y0: usize,
        rows_in_band: usize,
        columns: usize,
        scale: i32,
        w: usize,
        h: usize,
        fill: FillRule,
        row_cov: &mut Vec<u8>,
    ) {
        let band_len = columns.saturating_mul(rows_in_band);
        let Some(band_cells) = self.cells.get(..band_len) else {
            return;
        };
        // gray_sweep: rows of this band, bottom-up coordinates.
        for (r, cells) in band_cells.chunks(columns).enumerate() {
            let y = y0.saturating_add(r);
            row_cov.clear();
            let mut cover: i32 = 0;
            for (i, &[c, a]) in cells.iter().enumerate() {
                cover = cover.wrapping_add(c.wrapping_mul(512));
                if i > 0 {
                    row_cov.push(coverage(cover.wrapping_sub(a), fill));
                }
            }
            if scale == 1 {
                let top_row = h.saturating_sub(1).saturating_sub(y);
                let start = top_row.saturating_mul(w);
                if let Some(dst) = self.pixels.get_mut(start..start.saturating_add(w)) {
                    dst.copy_from_slice(row_cov);
                }
            } else {
                // ft_smooth_overlap_spans: (coverage + 8) / 16 per sample.
                let top_row = h.saturating_sub(1).saturating_sub(y / 4);
                let start = top_row.saturating_mul(w);
                if let Some(dst) = self.pixels.get_mut(start..start.saturating_add(w)) {
                    for (x, &v) in row_cov.iter().enumerate() {
                        if let Some(d) = dst.get_mut(x / 4) {
                            let sum =
                                u32::from(*d).saturating_add((u32::from(v).saturating_add(8)) / 16);
                            *d = sum.saturating_sub(sum >> 8).to_le_bytes()[0];
                        }
                    }
                }
            }
        }
    }

    /// `gray_sweep` over the touched range of each row (ADR 0014):
    /// coverage is found at touched cells only and holds until the next
    /// one; the touched cells are set back to zero. Uses SIMD/chunked prefix
    /// sums on dense spans and `hit_bits` on wide sparse rows (ADR 0255).
    #[allow(clippy::too_many_arguments)]
    fn sweep_touched<const INDEXED: bool>(
        &mut self,
        y0: usize,
        columns: usize,
        scale: i32,
        fold_rows_in_band: bool,
        w: usize,
        h: usize,
        fill: FillRule,
    ) {
        const DENSE_MAX_CELLS: usize = 256;
        const FUSED_MAX_PX: usize = 256;

        let samples = columns.saturating_sub(1);
        let hit_stride = columns.div_ceil(64);
        let fill_nonzero = matches!(fill, FillRule::NonZero);

        if fold_rows_in_band {
            let row_count = self.extent.len();
            let mut r0 = 0usize;
            while r0 < row_count {
                let Some(group) = self.extent.get(r0..r0.saturating_add(4)) else {
                    break;
                };
                if group.iter().all(|&(lo, hi)| lo > hi) {
                    let top_row = h
                        .saturating_sub(1)
                        .saturating_sub(y0.saturating_add(r0) >> 2);
                    let start = top_row.saturating_mul(w);
                    if let Some(dst) = self.pixels.get_mut(start..start.saturating_add(w)) {
                        dst.fill(0);
                    }
                    r0 = r0.saturating_add(4);
                    continue;
                }
                let [g0, g1, g2, g3] = [
                    group.first().copied().unwrap_or((usize::MAX, 0)),
                    group.get(1).copied().unwrap_or((usize::MAX, 0)),
                    group.get(2).copied().unwrap_or((usize::MAX, 0)),
                    group.get(3).copied().unwrap_or((usize::MAX, 0)),
                ];
                let mut min_sample_col = usize::MAX;
                let mut max_hi = 0usize;
                for &(lo, hi) in &[g0, g1, g2, g3] {
                    if lo <= hi {
                        max_hi = max_hi.max(hi);
                        if hi >= 1 {
                            min_sample_col = min_sample_col.min(lo.max(1));
                        }
                    }
                }
                let n_px = if max_hi == 0 {
                    0
                } else {
                    let px_lo = min_sample_col.saturating_sub(1) >> 2;
                    let px_hi = max_hi.saturating_sub(1) >> 2;
                    px_hi.saturating_sub(px_lo).saturating_add(1)
                };

                if n_px <= FUSED_MAX_PX {
                    let top_row = h
                        .saturating_sub(1)
                        .saturating_sub(y0.saturating_add(r0) >> 2);
                    let start = top_row.saturating_mul(w);
                    let block_start = r0.saturating_mul(columns);
                    let block_len = columns.saturating_mul(4);
                    if let (Some(dst), Some(block)) = (
                        self.pixels.get_mut(start..start.saturating_add(w)),
                        self.cells
                            .get_mut(block_start..block_start.saturating_add(block_len)),
                    ) {
                        let (row0, rest) = block.split_at_mut(columns);
                        let (row1, rest) = rest.split_at_mut(columns);
                        let (row2, row3) = rest.split_at_mut(columns);
                        let mut covers = [0i32; 4];
                        let mut col0_sum = 0u32;
                        for ((&(lo, hi), row_cells), cov) in [g0, g1, g2, g3]
                            .iter()
                            .zip([&mut *row0, &mut *row1, &mut *row2, &mut *row3])
                            .zip(covers.iter_mut())
                        {
                            if lo == 0
                                && lo <= hi
                                && let Some(c0) = row_cells.first_mut()
                            {
                                let c = core::mem::take(c0)[0];
                                *cov = c.wrapping_mul(512);
                                let sample = (u32::from(coverage(*cov, fill)).wrapping_add(8)) >> 4;
                                col0_sum = col0_sum.saturating_add(sample.saturating_mul(4));
                            }
                        }

                        if max_hi == 0 {
                            dst.fill(col0_sum.min(255).to_le_bytes()[0]);
                        } else {
                            let px_lo = min_sample_col.saturating_sub(1) >> 2;
                            let px_hi = max_hi.saturating_sub(1) >> 2;
                            if px_lo > 0
                                && let Some(pre) = dst.get_mut(..px_lo)
                            {
                                pre.fill(col0_sum.min(255).to_le_bytes()[0]);
                            }
                            let col_start = 1usize.saturating_add(px_lo << 2);
                            let col_end = 1usize.saturating_add(px_hi.saturating_add(1) << 2);
                            let s0 = if g0.0 <= g0.1 && g0.1 >= 1 {
                                row0.get_mut(col_start..col_end).unwrap_or(&mut [])
                            } else {
                                &mut []
                            };
                            let s1 = if g1.0 <= g1.1 && g1.1 >= 1 {
                                row1.get_mut(col_start..col_end).unwrap_or(&mut [])
                            } else {
                                &mut []
                            };
                            let s2 = if g2.0 <= g2.1 && g2.1 >= 1 {
                                row2.get_mut(col_start..col_end).unwrap_or(&mut [])
                            } else {
                                &mut []
                            };
                            let s3 = if g3.0 <= g3.1 && g3.1 >= 1 {
                                row3.get_mut(col_start..col_end).unwrap_or(&mut [])
                            } else {
                                &mut []
                            };
                            if let Some(mid_dst) = dst.get_mut(px_lo..=px_hi) {
                                sofel_simd::sweep_cells_4x4(
                                    [s0, s1, s2, s3],
                                    mid_dst,
                                    &mut covers,
                                    fill_nonzero,
                                );
                            }
                            let tail_sum: u32 = covers
                                .iter()
                                .map(|&c| {
                                    ((u32::from(coverage(c, fill)).wrapping_add(8)) >> 4)
                                        .saturating_mul(4)
                                })
                                .sum();
                            if let Some(tail) = dst.get_mut(px_hi.saturating_add(1)..) {
                                tail.fill(tail_sum.min(255).to_le_bytes()[0]);
                            }
                        }
                    }
                    r0 = r0.saturating_add(4);
                    continue;
                }

                // Wide sparse 4-subrow group: use hit_bits + row_sums.
                let mut min_px = w;
                let mut max_px = 0usize;
                let mut any_written = false;
                if let Some(acc) = self.row_sums.get_mut(..w) {
                    for (dr, &(lo, hi)) in group.iter().enumerate() {
                        if lo > hi {
                            continue;
                        }
                        let r = r0.saturating_add(dr);
                        let base = r.saturating_mul(columns);
                        let Some(cells) = self
                            .cells
                            .get_mut(base.saturating_add(lo)..=base.saturating_add(hi))
                        else {
                            continue;
                        };
                        let hit_words = if INDEXED {
                            let first_word = lo >> 6;
                            let last_word = hi >> 6;
                            let row = r.saturating_mul(hit_stride);
                            let Some(bits) = self.hit_bits.get(
                                row.saturating_add(first_word)..=row.saturating_add(last_word),
                            ) else {
                                continue;
                            };
                            (first_word, bits)
                        } else {
                            (0, &[][..])
                        };
                        sweep_row::<INDEXED>(cells, lo, samples, fill, hit_words, |from, to, v| {
                            let sample = (u16::from(v).wrapping_add(8)) >> 4;
                            if sample != 0 && from < to {
                                add_samples(acc, from, to, sample);
                                let p0 = from >> 2;
                                if p0 < w {
                                    let p1 = to.saturating_sub(1) >> 2;
                                    min_px = min_px.min(p0);
                                    max_px = max_px.max(p1.min(w.saturating_sub(1)));
                                    any_written = true;
                                }
                            }
                        });
                    }
                }
                let top_row = h
                    .saturating_sub(1)
                    .saturating_sub(y0.saturating_add(r0) >> 2);
                let start = top_row.saturating_mul(w);
                if any_written {
                    if let (Some(dst), Some(src)) = (
                        self.pixels.get_mut(start..start.saturating_add(w)),
                        self.row_sums.get_mut(min_px..=max_px),
                    ) {
                        if let Some(pre) = dst.get_mut(..min_px) {
                            pre.fill(0);
                        }
                        if let Some(tail) = dst.get_mut(max_px.saturating_add(1)..) {
                            tail.fill(0);
                        }
                        if let Some(mid) = dst.get_mut(min_px..=max_px) {
                            sofel_simd::clamp_u16_to_u8_zero(mid, src);
                        }
                    }
                } else if let Some(dst) = self.pixels.get_mut(start..start.saturating_add(w)) {
                    dst.fill(0);
                }
                r0 = r0.saturating_add(4);
            }
            return;
        }

        for (r, &(lo, hi)) in self.extent.iter().enumerate() {
            if lo > hi {
                if scale == 1 {
                    let y = y0.saturating_add(r);
                    let start = h.saturating_sub(1).saturating_sub(y).saturating_mul(w);
                    if let Some(dst) = self.pixels.get_mut(start..start.saturating_add(w)) {
                        dst.fill(0);
                    }
                }
                continue;
            }
            let base = r.saturating_mul(columns);
            let Some(cells) = self
                .cells
                .get_mut(base.saturating_add(lo)..=base.saturating_add(hi))
            else {
                continue;
            };
            let y = y0.saturating_add(r);
            if scale == 1 {
                let start = h.saturating_sub(1).saturating_sub(y).saturating_mul(w);
                let Some(dst) = self.pixels.get_mut(start..start.saturating_add(w)) else {
                    continue;
                };
                let span_len = hi.saturating_sub(lo).saturating_add(1);
                if span_len <= DENSE_MAX_CELLS {
                    let mut cover = 0i32;
                    let (col_cells, col_start) = if lo == 0 {
                        if let Some((c0, rest)) = cells.split_first_mut() {
                            cover = core::mem::take(c0)[0].wrapping_mul(512);
                            (rest, 1usize)
                        } else {
                            (&mut [][..], 1usize)
                        }
                    } else {
                        (cells, lo)
                    };
                    if col_start > 1
                        && let Some(pre) = dst.get_mut(..col_start.saturating_sub(1))
                    {
                        pre.fill(0);
                    }
                    if !col_cells.is_empty()
                        && let Some(dst_span) = dst.get_mut(col_start.saturating_sub(1)..hi)
                    {
                        cover = sofel_simd::sweep_cells(col_cells, dst_span, cover, fill_nonzero);
                    }
                    let plain = coverage(cover, fill);
                    if let Some(tail) = dst.get_mut(hi..) {
                        tail.fill(plain);
                    }
                    continue;
                }
                dst.fill(0);
                let hit_words = if INDEXED {
                    let first_word = lo >> 6;
                    let last_word = hi >> 6;
                    let row = r.saturating_mul(hit_stride);
                    let Some(bits) = self
                        .hit_bits
                        .get(row.saturating_add(first_word)..=row.saturating_add(last_word))
                    else {
                        continue;
                    };
                    (first_word, bits)
                } else {
                    (0, &[][..])
                };
                sweep_row::<INDEXED>(cells, lo, samples, fill, hit_words, |from, to, v| {
                    if let Some(d) = dst.get_mut(from..to).filter(|_| v != 0) {
                        d.fill(v);
                    }
                });
            } else {
                let hit_words = if INDEXED {
                    let first_word = lo >> 6;
                    let last_word = hi >> 6;
                    let row = r.saturating_mul(hit_stride);
                    let Some(bits) = self
                        .hit_bits
                        .get(row.saturating_add(first_word)..=row.saturating_add(last_word))
                    else {
                        continue;
                    };
                    (first_word, bits)
                } else {
                    (0, &[][..])
                };
                let start = h.saturating_sub(1).saturating_sub(y >> 2).saturating_mul(w);
                if let Some(acc) = self.sums.get_mut(start..start.saturating_add(w)) {
                    sweep_row::<INDEXED>(cells, lo, samples, fill, hit_words, |from, to, v| {
                        add_samples(acc, from, to, (u16::from(v) + 8) >> 4);
                    });
                }
            }
        }
    }
}

#[inline]
fn conic_outside_y(p0y: i64, p1y: i64, p2y: i64, max_ey_total: i32) -> bool {
    let all_above =
        trunc(p0y) >= max_ey_total && trunc(p1y) >= max_ey_total && trunc(p2y) >= max_ey_total;
    let all_below = trunc(p0y) < 0 && trunc(p1y) < 0 && trunc(p2y) < 0;
    all_above || all_below
}

#[inline]
fn cubic_outside_y(p0y: i64, p1y: i64, p2y: i64, p3y: i64, max_ey_total: i32) -> bool {
    let all_above = trunc(p0y) >= max_ey_total
        && trunc(p1y) >= max_ey_total
        && trunc(p2y) >= max_ey_total
        && trunc(p3y) >= max_ey_total;
    let all_below = trunc(p0y) < 0 && trunc(p1y) < 0 && trunc(p2y) < 0 && trunc(p3y) < 0;
    all_above || all_below
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn push_band_edge(
    edges: &mut Vec<Edge>,
    band_counts: &mut [usize],
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    max_ey_total: i32,
    band_rows: core::num::NonZeroUsize,
    max_ex: i32,
) {
    if y0 == y1 {
        return;
    }
    let ey_min = trunc(y0.min(y1));
    let ey_max = trunc(y0.max(y1));
    if ey_max < 0 || ey_min >= max_ey_total {
        return;
    }
    if trunc(x0.min(x1)) >= max_ex {
        return;
    }
    let c_min = usize::try_from(ey_min.max(0)).unwrap_or(0);
    let c_max = usize::try_from(ey_max.min(max_ey_total.saturating_sub(1))).unwrap_or(0);
    let b_start = c_min / band_rows;
    let b_end = c_max / band_rows;
    if let Some(slot) = band_counts.get_mut(b_start.saturating_add(2)) {
        *slot = slot.saturating_add(1);
    }
    edges.push(Edge {
        x0,
        y0,
        x1,
        y1,
        b_start: u32::try_from(b_start).unwrap_or(u32::MAX),
        b_end: u32::try_from(b_end).unwrap_or(u32::MAX),
    });
}

impl<'a> DirectPen<'a> {
    /// Finishes direct rasterization and returns the rendered [`Bitmap`].
    pub fn finish(mut self) -> Bitmap<'a> {
        let Some(raster) = self.raster.take() else {
            return Bitmap {
                left: self.bounds.left,
                top: self.bounds.top,
                width: 0,
                rows: 0,
                pixels: &[],
            };
        };
        let w = self.bounds.width as usize;
        let h = self.bounds.rows as usize;
        let scale: i32 = if self.options.overlap { 4 } else { 1 };
        match self.mode {
            DirectMode::Empty => {}
            DirectMode::SingleBand { columns, rows, .. } => {
                let fold_rows_in_band = scale == 4 && rows >= 4;
                if !raster.reference {
                    raster.sweep_touched::<true>(
                        0,
                        columns,
                        scale,
                        fold_rows_in_band,
                        w,
                        h,
                        self.options.fill,
                    );
                } else {
                    let mut row_cov = Vec::new();
                    raster.sweep_full(
                        0,
                        rows,
                        columns,
                        scale,
                        w,
                        h,
                        self.options.fill,
                        &mut row_cov,
                    );
                    if let Some(used) = raster.cells.get_mut(..columns.saturating_mul(rows)) {
                        used.fill([0, 0]);
                    }
                }
            }
            DirectMode::MultiBand {
                sh,
                band_rows,
                max_ex,
                ..
            } => {
                let sw = w.saturating_mul(usize::try_from(scale).unwrap_or(1));
                let columns = sw.saturating_add(1);
                let hit_stride = columns.div_ceil(64);
                let fold_rows_in_band = scale == 4 && band_rows.get() >= 4;
                let num_bands = sh.div_ceil(band_rows.get());
                raster.finish_bucket_edges();
                raster.sweep_multi_band(
                    sh,
                    band_rows.get(),
                    num_bands,
                    fold_rows_in_band,
                    max_ex,
                    columns,
                    hit_stride,
                    scale,
                    w,
                    h,
                    self.options.fill,
                );
            }
        }
        Bitmap {
            left: self.bounds.left,
            top: self.bounds.top,
            width: self.bounds.width,
            rows: self.bounds.rows,
            pixels: &raster.pixels,
        }
    }
}

impl Drop for DirectPen<'_> {
    fn drop(&mut self) {
        let Some(raster) = self.raster.take() else {
            return;
        };
        if let DirectMode::SingleBand { columns, rows, .. } = self.mode {
            for r in 0..rows {
                if let Some(&(lo, hi)) = raster.extent.get(r)
                    && lo <= hi
                {
                    let base = r.saturating_mul(columns);
                    if let Some(slice) = raster
                        .cells
                        .get_mut(base.saturating_add(lo)..=base.saturating_add(hi))
                    {
                        slice.fill([0, 0]);
                    }
                }
            }
        }
    }
}

impl Pen for DirectPen<'_> {
    #[inline]
    fn move_to(&mut self, p: Point) {
        match &mut self.mode {
            DirectMode::Empty => {}
            DirectMode::SingleBand {
                cell_x,
                cell_y,
                has_point,
                ..
            } => {
                *cell_x = upscale(p.x);
                *cell_y = upscale(p.y);
                *has_point = true;
            }
            DirectMode::MultiBand { cx, cy, .. } => {
                *cx = upscale(p.x);
                *cy = upscale(p.y);
            }
        }
    }

    #[inline]
    fn line_to(&mut self, p: Point) {
        let Some(raster) = self.raster.as_deref_mut() else {
            return;
        };
        match &mut self.mode {
            DirectMode::Empty => {}
            DirectMode::SingleBand {
                columns,
                rows,
                max_ex,
                hit_stride,
                cell_x,
                cell_y,
                has_point,
            } => {
                let nx = upscale(p.x);
                let ny = upscale(p.y);
                let mut band = BandView::new(
                    &mut raster.cells,
                    &mut raster.extent,
                    &mut raster.hit_bits,
                    *columns,
                    *rows,
                    *hit_stride,
                    0,
                    *max_ex,
                    0,
                    i32::try_from(*rows).unwrap_or(i32::MAX),
                );
                band.line(*cell_x, *cell_y, nx, ny, has_point);
                *cell_x = nx;
                *cell_y = ny;
            }
            DirectMode::MultiBand {
                sh,
                band_rows,
                max_ex,
                cx,
                cy,
            } => {
                let nx = upscale(p.x);
                let ny = upscale(p.y);
                let max_ey_total = i32::try_from(*sh).unwrap_or(i32::MAX);
                push_band_edge(
                    &mut raster.edges,
                    &mut raster.band_counts,
                    *cx,
                    *cy,
                    nx,
                    ny,
                    max_ey_total,
                    *band_rows,
                    *max_ex,
                );
                *cx = nx;
                *cy = ny;
            }
        }
    }

    #[inline]
    fn quad_to(&mut self, c: Point, p: Point) {
        let Some(raster) = self.raster.as_deref_mut() else {
            return;
        };
        match &mut self.mode {
            DirectMode::Empty => {}
            DirectMode::SingleBand {
                columns,
                rows,
                max_ex,
                hit_stride,
                cell_x,
                cell_y,
                has_point,
            } => {
                let mut band = BandView::new(
                    &mut raster.cells,
                    &mut raster.extent,
                    &mut raster.hit_bits,
                    *columns,
                    *rows,
                    *hit_stride,
                    0,
                    *max_ex,
                    0,
                    i32::try_from(*rows).unwrap_or(i32::MAX),
                );
                band.conic(cell_x, cell_y, c, p, has_point);
            }
            DirectMode::MultiBand {
                sh,
                band_rows,
                max_ex,
                cx,
                cy,
            } => {
                let max_ey_total = i32::try_from(*sh).unwrap_or(i32::MAX);
                let (p1y, p2y) = (upscale(c.y), upscale(p.y));
                if conic_outside_y(*cy, p1y, p2y, max_ey_total) {
                    *cx = upscale(p.x);
                    *cy = p2y;
                } else {
                    let edges = &mut raster.edges;
                    let counts = &mut raster.band_counts;
                    let br = *band_rows;
                    let mex = *max_ex;
                    decompose_conic(*cx, *cy, c, p, |nx, ny| {
                        push_band_edge(edges, counts, *cx, *cy, nx, ny, max_ey_total, br, mex);
                        *cx = nx;
                        *cy = ny;
                    });
                }
            }
        }
    }

    #[inline]
    fn cubic_to(&mut self, c1: Point, c2: Point, p: Point) {
        let Some(raster) = self.raster.as_deref_mut() else {
            return;
        };
        match &mut self.mode {
            DirectMode::Empty => {}
            DirectMode::SingleBand {
                columns,
                rows,
                max_ex,
                hit_stride,
                cell_x,
                cell_y,
                has_point,
            } => {
                let mut band = BandView::new(
                    &mut raster.cells,
                    &mut raster.extent,
                    &mut raster.hit_bits,
                    *columns,
                    *rows,
                    *hit_stride,
                    0,
                    *max_ex,
                    0,
                    i32::try_from(*rows).unwrap_or(i32::MAX),
                );
                band.cubic(cell_x, cell_y, c1, c2, p, has_point);
            }
            DirectMode::MultiBand {
                sh,
                band_rows,
                max_ex,
                cx,
                cy,
            } => {
                let max_ey_total = i32::try_from(*sh).unwrap_or(i32::MAX);
                let (p1y, p2y, p3y) = (upscale(c1.y), upscale(c2.y), upscale(p.y));
                if cubic_outside_y(*cy, p1y, p2y, p3y, max_ey_total) {
                    *cx = upscale(p.x);
                    *cy = p3y;
                } else {
                    let edges = &mut raster.edges;
                    let counts = &mut raster.band_counts;
                    let br = *band_rows;
                    let mex = *max_ex;
                    decompose_cubic(*cx, *cy, c1, c2, p, |nx, ny| {
                        push_band_edge(edges, counts, *cx, *cy, nx, ny, max_ey_total, br, mex);
                        *cx = nx;
                        *cy = ny;
                    });
                }
            }
        }
    }

    #[inline]
    fn close(&mut self) {}
}

fn draw_commands_into_band(
    commands: &[Command],
    band: &mut BandView<'_>,
    dx: i32,
    dy: i32,
    mul: Point,
) {
    let tr = |p: Point| Point {
        x: p.x.wrapping_add(dx).wrapping_mul(mul.x),
        y: p.y.wrapping_add(dy).wrapping_mul(mul.y),
    };
    let mut cx = 0i64;
    let mut cy = 0i64;
    let mut has_point = false;
    for c in commands {
        match *c {
            Command::MoveTo(p) => {
                let p = tr(p);
                cx = upscale(p.x);
                cy = upscale(p.y);
                has_point = true;
            }
            Command::LineTo(p) => {
                let p = tr(p);
                let nx = upscale(p.x);
                let ny = upscale(p.y);
                band.line(cx, cy, nx, ny, &mut has_point);
                cx = nx;
                cy = ny;
            }
            Command::QuadTo(c, p) => band.conic(&mut cx, &mut cy, tr(c), tr(p), &mut has_point),
            Command::CubicTo(c1, c2, p) => {
                band.cubic(&mut cx, &mut cy, tr(c1), tr(c2), tr(p), &mut has_point);
            }
            Command::Close => {}
        }
    }
}

/// Sweeps the touched cells `cells` of one row, the first in column
/// `lo`, and sets them back to zero. Calls `put(from, to, coverage)` for
/// runs of samples `from..to` (sample `x` is column `x + 1`) up to
/// `samples`; runs of zero coverage may be skipped or passed.
fn sweep_row<const INDEXED: bool>(
    cells: &mut [[i32; 2]],
    lo: usize,
    samples: usize,
    fill: FillRule,
    (first_word, bits): (usize, &[u64]),
    mut put: impl FnMut(usize, usize, u8),
) {
    let mut cover: i32 = 0;
    let mut plain: u8 = 0;
    // The first sample not yet passed to `put`.
    let mut next = 0usize;
    let mut sweep_cell = |k: usize, cell: &mut [i32; 2]| {
        let [c, a] = core::mem::take(cell);
        if c == 0 && a == 0 {
            return;
        }
        let col = lo.saturating_add(k);
        cover = cover.wrapping_add(c.wrapping_mul(512));
        if let Some(x) = col.checked_sub(1) {
            if plain != 0 && next < x {
                put(next, x, plain);
            }
            put(
                x,
                x.saturating_add(1),
                coverage(cover.wrapping_sub(a), fill),
            );
            next = x.saturating_add(1);
        }
        plain = coverage(cover, fill);
    };
    if INDEXED {
        for (offset, &word) in bits.iter().enumerate() {
            let start = first_word.wrapping_add(offset) << 6;
            let mut mask = word;
            while mask != 0 {
                let col = start.wrapping_add(mask.trailing_zeros() as usize);
                let k = col.wrapping_sub(lo);
                if let Some(cell) = cells.get_mut(k) {
                    sweep_cell(k, cell);
                }
                mask &= mask.wrapping_sub(1);
            }
        }
    } else {
        for (k, cell) in cells.iter_mut().enumerate() {
            sweep_cell(k, cell);
        }
    }
    if plain != 0 && next < samples {
        put(next, samples, plain);
    }
}

/// Adds `v` to the per-pixel sums of samples `from..to`, four samples a
/// pixel, saturating: once for the pixel of each partly covered end, and
/// `4 * v` over the slice of fully covered pixels between them (root ADR
/// 0128). Pixels past `sums` are left out.
fn add_samples(sums: &mut [u16], from: usize, to: usize, v: u16) {
    if v == 0 || from >= to {
        return;
    }
    let first = from >> 2;
    let last = to.saturating_sub(1) >> 2;
    let add = |sums: &mut [u16], px: usize, n: usize| {
        if let Some(d) = sums.get_mut(px) {
            *d = d.saturating_add(v.saturating_mul(u16::try_from(n).unwrap_or(0)));
        }
    };
    if first == last {
        add(sums, first, to.saturating_sub(from));
        return;
    }
    add(
        sums,
        first,
        first
            .saturating_add(1)
            .saturating_mul(4)
            .saturating_sub(from),
    );
    let hi = last.min(sums.len());
    let lo = first.saturating_add(1).min(hi);
    if let Some(middle) = sums.get_mut(lo..hi) {
        sofel_simd::add_u16_sat(middle, v.saturating_mul(4));
    }
    add(sums, last, to.saturating_sub(last.saturating_mul(4)));
}

#[cfg(test)]
mod add_samples_tests {
    use super::add_samples;

    /// `add_samples` before root ADR 0128: one step a pixel.
    fn reference(sums: &mut [u16], from: usize, to: usize, v: u16) {
        if v == 0 {
            return;
        }
        let mut x = from;
        while x < to {
            let px = x >> 2;
            let end = px.saturating_add(1).saturating_mul(4).min(to);
            let n = u16::try_from(end.saturating_sub(x)).unwrap_or(0);
            if let Some(d) = sums.get_mut(px) {
                *d = d.saturating_add(v.saturating_mul(n));
            }
            x = end;
        }
    }

    fn check(len: usize, start: u16, from: usize, to: usize, v: u16) {
        let mut ours = alloc::vec![start; len];
        let mut theirs = ours.clone();
        add_samples(&mut ours, from, to, v);
        reference(&mut theirs, from, to, v);
        assert_eq!(ours, theirs, "len {len} start {start} {from}..{to} v {v}");
    }

    #[test]
    fn adr0128_i1_short_spans_match_the_per_pixel_loop() {
        // Every span of up to 24 samples in and past a row of 0 to 4
        // pixels: both ends at every remainder 0 to 3, spans inside one
        // pixel, on a boundary and one sample past it, and empty and
        // reversed spans.
        for len in 0..=4 {
            for from in 0..=24 {
                for to in 0..=24 {
                    for v in [0, 1, 7, 255] {
                        check(len, 3, from, to, v);
                    }
                }
            }
        }
    }

    #[test]
    fn adr0128_i1_long_spans_and_saturation() {
        for (from, to) in [(1, 4001), (0, 4000), (3, 4002), (2, 9000), (5000, 9000)] {
            check(1000, 0, from, to, 9);
            check(1000, 0xFFF0, from, to, 9);
            check(1000, 0, from, to, 0x4000);
            check(1000, 0, from, to, u16::MAX);
        }
        check(3, 0, usize::MAX - 9, usize::MAX, 5);
    }
}

#[cfg(test)]
mod indexed_band_tests {
    use super::*;

    #[test]
    fn adr0136_i3_band_index_tracks_word_boundaries() {
        let stride = 66usize.div_ceil(64);
        let mut bits = alloc::vec![0u64; stride];
        let mut extent = alloc::vec![(usize::MAX, 0); 1];
        for column in [63, 64, 65] {
            flush_row_extent(&mut extent, &mut bits, stride, 0, column, column);
        }
        assert_eq!(bits, &[1 << 63, 3]);
        assert_eq!(extent, &[(63, 65)]);
        let stride2 = 8193usize.div_ceil(64);
        let bits2 = alloc::vec![0u64; stride2];
        assert_eq!(bits2.len(), 129);
        assert!(bits2.iter().all(|b| *b == 0));
    }

    #[test]
    fn adr0136_i1_i2_indexed_bands_match_reference_across_renders() -> Result<(), RasterError> {
        fn rectangle(raster: &mut Rasterizer, width: i32) {
            let point = |x: i32, y: i32| Point {
                x: x.wrapping_mul(64),
                y: y.wrapping_mul(64),
            };
            raster.clear();
            raster.move_to(point(0, 0));
            raster.line_to(point(width, 0));
            raster.line_to(point(width, 3));
            raster.line_to(point(0, 3));
            raster.close();
        }
        for capacity in [64, 8192] {
            let mut trial = Rasterizer::with_band_cells(capacity);
            let mut reference = Rasterizer::with_band_cells(capacity);
            reference.set_reference_sweep(true);
            for width in [0, 1, 65, 64, 63, 800, 1] {
                for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                    for overlap in [false, true] {
                        rectangle(&mut trial, width);
                        rectangle(&mut reference, width);
                        let options = RenderOptions {
                            fill,
                            overlap,
                            ppem: None,
                        };
                        let actual = trial.render(options)?;
                        let expected = reference.render(options)?;
                        assert_eq!(
                            (
                                actual.left,
                                actual.top,
                                actual.width,
                                actual.rows,
                                actual.pixels
                            ),
                            (
                                expected.left,
                                expected.top,
                                expected.width,
                                expected.rows,
                                expected.pixels
                            )
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn adr0255_i4_chunked_sweep_and_fold_match_scalar() {
        fn ref_coverage(area: i32, fill: FillRule) -> u8 {
            let c = area >> (PIXEL_BITS * 2 + 1 - 8);
            match fill {
                FillRule::NonZero => {
                    let c = if c < 0 { !c } else { c };
                    u8::try_from(c).unwrap_or(u8::MAX)
                }
                FillRule::EvenOdd => {
                    let c = if c & 0x100 != 0 { !c } else { c };
                    c.to_le_bytes()[0]
                }
            }
        }

        let boundary_areas = [
            i32::MIN,
            i32::MIN + 1,
            -0x2000_0000,
            -512 * 300,
            -512 * 256,
            -512 * 255,
            -512,
            -511,
            -1,
            0,
            1,
            511,
            512,
            512 * 128,
            512 * 255,
            512 * 256,
            512 * 257,
            512 * 511,
            512 * 512,
            i32::MAX - 1,
            i32::MAX,
        ];
        for area in boundary_areas {
            for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                assert_eq!(
                    coverage(area, fill),
                    ref_coverage(area, fill),
                    "area={area} {fill:?}"
                );
            }
        }
        // Exhaustive check across representative `c` values in [-600..=600].
        for c in -600..=600 {
            let area = c << 9;
            for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                assert_eq!(
                    coverage(area, fill),
                    ref_coverage(area, fill),
                    "c={c} {fill:?}"
                );
                assert_eq!(coverage(area + 255, fill), ref_coverage(area + 255, fill));
            }
        }

        // Chunked add_samples across widths 0..=32 and near u16::MAX saturation.
        fn ref_add_samples(sums: &mut [u16], from: usize, to: usize, v: u16) {
            if v == 0 {
                return;
            }
            let mut x = from;
            while x < to {
                let px = x >> 2;
                let end = px.saturating_add(1).saturating_mul(4).min(to);
                let n = u16::try_from(end.saturating_sub(x)).unwrap_or(0);
                if let Some(d) = sums.get_mut(px) {
                    *d = d.saturating_add(v.saturating_mul(n));
                }
                x = end;
            }
        }

        for len in 0..=32usize {
            for from in [0usize, 1, 2, 3, 4, 7, 15, 31, 63] {
                for to in [0usize, 1, 4, 5, 16, 33, 64, 128] {
                    for start in [0u16, 0xFFF0, u16::MAX] {
                        for v in [0u16, 1, 16, 0x4000, u16::MAX] {
                            let mut got = alloc::vec![start; len];
                            let mut want = got.clone();
                            add_samples(&mut got, from, to, v);
                            ref_add_samples(&mut want, from, to, v);
                            assert_eq!(got, want, "len={len} {from}..{to} start={start} v={v}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn adr0439_i2_begin_placed_and_render_box_dirty_buffer_parity() -> Result<(), RasterError> {
        let mut actual = Rasterizer::new();
        let mut reference = Rasterizer::new();
        reference.set_reference_sweep(true);

        let draw_poly = |pen: &mut dyn Pen, scale: i32| {
            pen.move_to(Point {
                x: 2 * scale,
                y: 2 * scale,
            });
            pen.line_to(Point {
                x: 38 * scale,
                y: 5 * scale,
            });
            pen.line_to(Point {
                x: 32 * scale,
                y: 36 * scale,
            });
            pen.line_to(Point {
                x: 4 * scale,
                y: 30 * scale,
            });
            pen.close();
        };

        // Seed dirty non-zero pixels across a large buffer before reusing Rasterizer.
        let big_box = pixel_box(0, 0, 128 * 64, 128 * 64);
        let opts_plain = RenderOptions {
            fill: FillRule::NonZero,
            overlap: false,
            ppem: None,
        };
        let mut pen = actual.begin_placed(big_box, opts_plain)?;
        draw_poly(&mut pen, 128 * 64 / 40);
        let _ = pen.finish();

        // Now test empty, SingleBand, MultiBand, overlap (folded & multi-band), and sparse wide.
        let cases = [
            (
                pixel_box(0, 0, 0, 0),
                RenderOptions {
                    fill: FillRule::NonZero,
                    overlap: false,
                    ppem: None,
                },
                1,
                BAND_CELLS,
            ),
            (
                pixel_box(0, 0, 48 * 64, 48 * 64),
                RenderOptions {
                    fill: FillRule::NonZero,
                    overlap: false,
                    ppem: None,
                },
                64,
                BAND_CELLS,
            ),
            (
                pixel_box(0, 0, 48 * 64, 48 * 64),
                RenderOptions {
                    fill: FillRule::EvenOdd,
                    overlap: true,
                    ppem: None,
                },
                256,
                BAND_CELLS,
            ),
            // Force MultiBand with fold_rows_in_band = false (band_cells small).
            (
                pixel_box(0, 0, 40 * 64, 40 * 64),
                RenderOptions {
                    fill: FillRule::NonZero,
                    overlap: true,
                    ppem: None,
                },
                256,
                200,
            ),
            // Force wide sparse row (> 256 px).
            (
                pixel_box(0, 0, 320 * 64, 48 * 64),
                RenderOptions {
                    fill: FillRule::NonZero,
                    overlap: false,
                    ppem: None,
                },
                64,
                BAND_CELLS,
            ),
        ];
        for (idx, &(b, opts, scale, band_cells)) in cases.iter().enumerate() {
            actual.band_cells = band_cells;
            let mut pen_act = actual.begin_placed(b, opts)?;
            if b.width > 0 && b.rows > 0 {
                draw_poly(&mut pen_act, scale);
            }
            let bm_act = pen_act.finish();
            let act_pixels = bm_act.pixels.to_vec();
            let act_meta = (bm_act.left, bm_act.top, bm_act.width, bm_act.rows);

            reference.band_cells = band_cells;
            let mut pen_ref = reference.begin_placed(b, opts)?;
            if b.width > 0 && b.rows > 0 {
                draw_poly(&mut pen_ref, scale);
            }
            let bm_ref = pen_ref.finish();
            assert_eq!(
                act_meta,
                (bm_ref.left, bm_ref.top, bm_ref.width, bm_ref.rows),
                "case {idx} meta"
            );
            assert_eq!(act_pixels, bm_ref.pixels, "case {idx} begin_placed pixels");
        }
        Ok(())
    }
}
