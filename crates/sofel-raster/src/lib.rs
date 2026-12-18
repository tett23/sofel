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
mod harmony;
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
    /// Dense `(cover, area)` cells of a band; all zero between renders
    /// (ADR 0014).
    cells: Vec<(i32, i32)>,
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
    band_cells: usize,
    /// Sweep every cell as ADR 0012 did (the reference for tests).
    reference: bool,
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

/// `FT_FILL_RULE`: area to an 8-bit coverage.
#[inline]
fn coverage(area: i32, fill: FillRule) -> u8 {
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

trait BandHits {
    fn mark(&mut self, row: usize, column: usize);
}

struct NoBandHits;
impl BandHits for NoBandHits {
    fn mark(&mut self, _: usize, _: usize) {}
}

struct TrackedBandHits<'a> {
    bits: &'a mut [u64],
    stride: usize,
}
impl<'a> TrackedBandHits<'a> {
    fn new(bits: &'a mut Vec<u64>, stride: usize, rows: usize) -> Self {
        bits.clear();
        bits.resize(stride.saturating_mul(rows), 0);
        Self { bits, stride }
    }
}
impl BandHits for TrackedBandHits<'_> {
    #[inline]
    fn mark(&mut self, row: usize, column: usize) {
        let word = row.wrapping_mul(self.stride).wrapping_add(column >> 6);
        if let Some(bits) = self.bits.get_mut(word) {
            *bits |= 1u64 << (column & 63);
        }
    }
}

/// The worker for one band: FreeType's `gray_TWorker` with dense cells.
struct Band<'a, H> {
    cells: &'a mut [(i32, i32)],
    /// Columns: `min_ex - 1 ..= max_ex - 1`.
    columns: usize,
    min_ex: i32,
    max_ex: i32,
    min_ey: i32,
    max_ey: i32,
    /// The current cell, or `None` for FreeType's null cell.
    cell: Option<usize>,
    x: i64,
    y: i64,
    /// Per row: the lowest and highest touched column.
    extent: &'a mut [(usize, usize)],
    hits: H,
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

impl<H: BandHits> Band<'_, H> {
    /// `gray_set_cell`.
    #[inline]
    fn set_cell(&mut self, ex: i32, ey: i32) {
        if ey < self.min_ey || ey >= self.max_ey || ex >= self.max_ex {
            self.cell = None;
            return;
        }
        let row = usize::try_from(ey.wrapping_sub(self.min_ey)).unwrap_or(0);
        self.set_cell_in_row(row, ex);
    }

    #[inline]
    fn set_cell_in_row(&mut self, row: usize, ex: i32) {
        if ex >= self.max_ex {
            self.cell = None;
            return;
        }
        let ex = ex.max(self.min_ex.wrapping_sub(1));
        let col = usize::try_from(ex.wrapping_sub(self.min_ex.wrapping_sub(1))).unwrap_or(0);
        if let Some(e) = self.extent.get_mut(row) {
            *e = (e.0.min(col), e.1.max(col));
        }
        self.cell = Some(row.wrapping_mul(self.columns).wrapping_add(col));
        self.hits.mark(row, col);
    }

    /// `FT_INTEGRATE`.
    #[inline]
    fn integrate(&mut self, a: i32, b: i32) {
        if let Some(c) = self.cell.and_then(|i| self.cells.get_mut(i)) {
            c.0 = c.0.wrapping_add(a);
            c.1 = c.1.wrapping_add(a.wrapping_mul(b));
        }
    }

    #[inline]
    fn integrate_at(&mut self, row: usize, col: usize, a: i32, b: i32) {
        if a == 0 {
            return;
        }
        if let Some(e) = self.extent.get_mut(row) {
            *e = (e.0.min(col), e.1.max(col));
        }
        self.hits.mark(row, col);
        let idx = row.wrapping_mul(self.columns).wrapping_add(col);
        if let Some(c) = self.cells.get_mut(idx) {
            c.0 = c.0.wrapping_add(a);
            c.1 = c.1.wrapping_add(a.wrapping_mul(b));
        }
    }

    #[inline]
    fn move_to_24_8(&mut self, x: i64, y: i64) {
        self.set_cell(trunc(x), trunc(y));
        self.x = x;
        self.y = y;
    }

    fn move_to(&mut self, p: Point) {
        self.move_to_24_8(upscale(p.x), upscale(p.y));
    }

    /// `gray_render_line` (the 64-bit version).
    fn line(&mut self, to_x: i64, to_y: i64) {
        if self.y == to_y {
            let ey = trunc(to_y);
            if ey >= self.min_ey && ey < self.max_ey {
                self.set_cell(trunc(to_x), ey);
            } else {
                self.cell = None;
            }
            self.x = to_x;
            self.y = to_y;
            return;
        }
        let mut ey1 = trunc(self.y);
        let ey2 = trunc(to_y);
        let outside =
            (ey1 >= self.max_ey && ey2 >= self.max_ey) || (ey1 < self.min_ey && ey2 < self.min_ey);
        if outside {
            self.cell = None;
        } else {
            self.line_inside(to_x, to_y, &mut ey1, ey2);
        }
        self.x = to_x;
        self.y = to_y;
    }

    fn line_inside(&mut self, to_x: i64, to_y: i64, ey1: &mut i32, ey2: i32) {
        let ex1 = trunc(self.x);
        let ex2 = trunc(to_x);
        if ex1 >= self.max_ex && ex2 >= self.max_ex {
            self.cell = None;
            return;
        }
        let fx1 = fract(self.x);
        let fy1 = fract(self.y);
        let fx2_end = fract(to_x);
        let fy2_end = fract(to_y);
        if ex1 == ex2 && *ey1 == ey2 {
            self.integrate(fy2_end.wrapping_sub(fy1), fx1.wrapping_add(fx2_end));
            return;
        }
        if self.x == to_x {
            self.line_vertical(ex1, *ey1, ey2, fx1, fy1, fy2_end, to_y > self.y);
            return;
        }
        if *ey1 == ey2 {
            self.line_single_row(to_x, to_y, ex1, ex2, *ey1, fx1, fy1, fx2_end, fy2_end);
            return;
        }
        self.line_general(to_x, to_y, ex1, ex2, ey1, ey2, fx1, fy1, fx2_end, fy2_end);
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
    ) {
        if ex >= self.max_ex {
            self.cell = None;
            return;
        }
        let clamped_ex = ex.max(self.min_ex.wrapping_sub(1));
        let col =
            usize::try_from(clamped_ex.wrapping_sub(self.min_ex.wrapping_sub(1))).unwrap_or(0);
        let two_fx = fx1.wrapping_mul(2);
        let one_i = 1i32 << PIXEL_BITS;
        if up {
            if ey1 >= self.min_ey && ey1 < self.max_ey {
                let row = usize::try_from(ey1.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, one_i.wrapping_sub(fy1), two_fx);
            }
            let r_lo = ey1.wrapping_add(1).max(self.min_ey);
            let r_hi = ey2.min(self.max_ey);
            for ey in r_lo..r_hi {
                let row = usize::try_from(ey.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, one_i, two_fx);
            }
            if ey2 >= self.min_ey && ey2 < self.max_ey {
                let row = usize::try_from(ey2.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, fy2_end, two_fx);
                self.set_cell_in_row(row, ex);
            } else {
                self.cell = None;
            }
        } else {
            if ey1 >= self.min_ey && ey1 < self.max_ey {
                let row = usize::try_from(ey1.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, fy1.wrapping_neg(), two_fx);
            }
            let r_lo = ey2.wrapping_add(1).max(self.min_ey);
            let r_hi = ey1.min(self.max_ey);
            for ey in r_lo..r_hi {
                let row = usize::try_from(ey.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, one_i.wrapping_neg(), two_fx);
            }
            if ey2 >= self.min_ey && ey2 < self.max_ey {
                let row = usize::try_from(ey2.wrapping_sub(self.min_ey)).unwrap_or(0);
                self.integrate_at(row, col, fy2_end.wrapping_sub(one_i), two_fx);
                self.set_cell_in_row(row, ex);
            } else {
                self.cell = None;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn line_single_row(
        &mut self,
        to_x: i64,
        to_y: i64,
        mut ex1: i32,
        ex2: i32,
        ey: i32,
        mut fx1: i32,
        mut fy1: i32,
        fx2_end: i32,
        fy2_end: i32,
    ) {
        let row = usize::try_from(ey.wrapping_sub(self.min_ey)).unwrap_or(0);
        let dx = to_x.wrapping_sub(self.x);
        let dy = to_y.wrapping_sub(self.y);
        let mut prod = dx
            .wrapping_mul(i64::from(fy1))
            .wrapping_sub(dy.wrapping_mul(i64::from(fx1)));
        let dx_r = udiv_prep(true, dx);
        let dyo = dy.wrapping_mul(ONE_PIXEL);
        let one_i = 1i32 << PIXEL_BITS;
        if dx > 0 {
            loop {
                prod = prod.wrapping_add(dyo);
                let fy2 = udiv(prod, dx_r);
                self.integrate(fy2.wrapping_sub(fy1), fx1.wrapping_add(one_i));
                fx1 = 0;
                fy1 = fy2;
                ex1 = ex1.wrapping_add(1);
                if ex1 >= self.max_ex {
                    self.cell = None;
                    return;
                }
                self.set_cell_in_row(row, ex1);
                if ex1 == ex2 {
                    break;
                }
            }
        } else {
            let neg_dx_r = dx_r.wrapping_neg();
            loop {
                let fy2 = udiv(prod.wrapping_neg(), neg_dx_r);
                prod = prod.wrapping_sub(dyo);
                self.integrate(fy2.wrapping_sub(fy1), fx1);
                fx1 = one_i;
                fy1 = fy2;
                ex1 = ex1.wrapping_sub(1);
                self.set_cell_in_row(row, ex1);
                if ex1 == ex2 {
                    break;
                }
            }
        }
        self.integrate(fy2_end.wrapping_sub(fy1), fx1.wrapping_add(fx2_end));
    }

    #[allow(clippy::too_many_arguments)]
    fn line_general(
        &mut self,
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
    ) {
        let dx = to_x.wrapping_sub(self.x);
        let dy = to_y.wrapping_sub(self.y);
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
                .wrapping_mul(y_entry.wrapping_sub(i128::from(self.y)))
                .wrapping_add(dy_128.wrapping_mul(i128::from(self.x)));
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
                self.set_cell(ex1, *ey1);
                if ex1 == ex2 && *ey1 == ey2 {
                    self.integrate(fy2_end.wrapping_sub(fy1), fx1.wrapping_add(fx2_end));
                    return;
                }
            }
        } else if dy < 0 && *ey1 >= self.max_ey {
            let y_entry = i128::from(self.max_ey) << PIXEL_BITS;
            let m = i128::from(dy).wrapping_neg() << PIXEL_BITS;
            let num = i128::from(dx)
                .wrapping_mul(y_entry.wrapping_sub(i128::from(self.y)))
                .wrapping_add(i128::from(dy).wrapping_mul(i128::from(self.x)));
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
                self.set_cell(ex1, *ey1);
                if ex1 == ex2 && *ey1 == ey2 {
                    self.integrate(fy2_end.wrapping_sub(fy1), fx1.wrapping_add(fx2_end));
                    return;
                }
            }
        }

        loop {
            let (fx2, fy2);
            if prod.wrapping_sub(dxo) > 0 && prod <= 0 {
                // left
                fx2 = 0;
                fy2 = udiv(prod.wrapping_neg(), dx_r.wrapping_neg());
                prod = prod.wrapping_sub(dyo);
                self.integrate(fy2.wrapping_sub(fy1), fx1.wrapping_add(fx2));
                fx1 = one_i;
                fy1 = fy2;
                ex1 = ex1.wrapping_sub(1);
            } else if prod.wrapping_sub(dxo).wrapping_add(dyo) > 0 && prod.wrapping_sub(dxo) <= 0 {
                // up
                prod = prod.wrapping_sub(dxo);
                fx2 = udiv(prod.wrapping_neg(), dy_r);
                fy2 = one_i;
                self.integrate(fy2.wrapping_sub(fy1), fx1.wrapping_add(fx2));
                fx1 = fx2;
                fy1 = 0;
                *ey1 = ey1.wrapping_add(1);
            } else if prod.wrapping_add(dyo) >= 0 && prod.wrapping_sub(dxo).wrapping_add(dyo) <= 0 {
                // right
                prod = prod.wrapping_add(dyo);
                fx2 = one_i;
                fy2 = udiv(prod, dx_r);
                self.integrate(fy2.wrapping_sub(fy1), fx1.wrapping_add(fx2));
                fx1 = 0;
                fy1 = fy2;
                ex1 = ex1.wrapping_add(1);
            } else {
                // down
                fx2 = udiv(prod, dy_r.wrapping_neg());
                fy2 = 0;
                prod = prod.wrapping_add(dxo);
                self.integrate(fy2.wrapping_sub(fy1), fx1.wrapping_add(fx2));
                fx1 = fx2;
                fy1 = one_i;
                *ey1 = ey1.wrapping_sub(1);
            }
            self.set_cell(ex1, *ey1);
            if (dy > 0 && *ey1 >= self.max_ey) || (dy < 0 && *ey1 < self.min_ey) {
                return;
            }
            if ex1 == ex2 && *ey1 == ey2 {
                break;
            }
        }
        self.integrate(fy2_end.wrapping_sub(fy1), fx1.wrapping_add(fx2_end));
    }

    /// Whether all these y values are on one side outside the band.
    fn outside(&self, ys: &[i64]) -> bool {
        ys.iter().all(|&y| trunc(y) >= self.max_ey) || ys.iter().all(|&y| trunc(y) < self.min_ey)
    }

    /// `gray_render_conic` (the 64-bit version).
    fn conic(&mut self, control: Point, to: Point) {
        let (p0x, p0y) = (self.x, self.y);
        let (p1y, p2y) = (upscale(control.y), upscale(to.y));
        if self.outside(&[p0y, p1y, p2y]) {
            self.x = upscale(to.x);
            self.y = p2y;
            return;
        }
        decompose_conic(p0x, p0y, control, to, |nx, ny| {
            self.line(nx, ny);
        });
    }

    /// `gray_render_cubic` with `gray_split_cubic`.
    fn cubic(&mut self, c1: Point, c2: Point, to: Point) {
        let (p0x, p0y) = (self.x, self.y);
        let (p1y, p2y, p3y) = (upscale(c1.y), upscale(c2.y), upscale(to.y));
        if self.outside(&[p0y, p1y, p2y, p3y]) {
            self.x = upscale(to.x);
            self.y = p3y;
            return;
        }
        decompose_cubic(p0x, p0y, c1, c2, to, |nx, ny| {
            self.line(nx, ny);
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

    /// Forgets the recorded outline.
    pub fn clear(&mut self) {
        self.commands.clear();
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
        self.pixels.clear();
        self.pixels.resize(w.saturating_mul(h), 0);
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
        let mut push_edge = |x0: i64, y0: i64, x1: i64, y1: i64| {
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
            if let Some(slot) = self.band_counts.get_mut(b_start.saturating_add(2)) {
                *slot = slot.saturating_add(1);
            }
            self.edges.push(Edge {
                x0,
                y0,
                x1,
                y1,
                b_start: u32::try_from(b_start).unwrap_or(u32::MAX),
                b_end: u32::try_from(b_end).unwrap_or(u32::MAX),
            });
        };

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
                    push_edge(cx, cy, nx, ny);
                    cx = nx;
                    cy = ny;
                }
                Command::QuadTo(c, p) => {
                    let c = tr(c);
                    let p = tr(p);
                    let (p1y, p2y) = (upscale(c.y), upscale(p.y));
                    let all_above = trunc(cy) >= max_ey_total
                        && trunc(p1y) >= max_ey_total
                        && trunc(p2y) >= max_ey_total;
                    let all_below = trunc(cy) < 0 && trunc(p1y) < 0 && trunc(p2y) < 0;
                    if all_above || all_below {
                        cx = upscale(p.x);
                        cy = p2y;
                    } else {
                        decompose_conic(cx, cy, c, p, |nx, ny| {
                            push_edge(cx, cy, nx, ny);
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
                    let all_above = trunc(cy) >= max_ey_total
                        && trunc(p1y) >= max_ey_total
                        && trunc(p2y) >= max_ey_total
                        && trunc(p3y) >= max_ey_total;
                    let all_below =
                        trunc(cy) < 0 && trunc(p1y) < 0 && trunc(p2y) < 0 && trunc(p3y) < 0;
                    if all_above || all_below {
                        cx = upscale(p.x);
                        cy = p3y;
                    } else {
                        decompose_cubic(cx, cy, c1, c2, p, |nx, ny| {
                            push_edge(cx, cy, nx, ny);
                            cx = nx;
                            cy = ny;
                        });
                    }
                }
                Command::Close => {}
            }
        }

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
        num_bands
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

        let multi_band = band_rows < sh;
        let band_rows_nz = core::num::NonZeroUsize::new(band_rows.max(1));
        let num_bands = if multi_band && let Some(nz) = band_rows_nz {
            self.bucket_band_edges(dx, dy, mul, sh, nz, max_ex)
        } else {
            1
        };

        let mut band_idx = 0usize;
        let mut y0 = 0usize;
        while y0 < sh {
            let y1 = y0.saturating_add(band_rows).min(sh);
            let rows_in_band = y1.saturating_sub(y0);
            let n = columns.saturating_mul(rows_in_band);
            if self.cells.len() < n {
                // The cells are zero between renders: only grow.
                self.cells.resize(n, (0, 0));
            }
            self.extent.clear();
            self.extent.resize(rows_in_band, (usize::MAX, 0));
            if multi_band && band_idx < num_bands {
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
                    let mut band = Band {
                        hits: TrackedBandHits::new(&mut self.hit_bits, hit_stride, rows_in_band),
                        extent: &mut self.extent,
                        cells: &mut self.cells,
                        columns,
                        min_ex: 0,
                        max_ex,
                        min_ey: i32::try_from(y0).unwrap_or(i32::MAX),
                        max_ey: i32::try_from(y1).unwrap_or(i32::MAX),
                        cell: None,
                        x: 0,
                        y: 0,
                    };
                    let mut positioned = false;
                    let mut draw_edge = |e: &Edge| {
                        if !positioned || band.x != e.x0 || band.y != e.y0 {
                            band.move_to_24_8(e.x0, e.y0);
                            positioned = true;
                        }
                        band.line(e.x1, e.y1);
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
            } else {
                let mut band = Band {
                    hits: TrackedBandHits::new(&mut self.hit_bits, hit_stride, rows_in_band),
                    extent: &mut self.extent,
                    cells: &mut self.cells,
                    columns,
                    min_ex: 0,
                    max_ex,
                    min_ey: i32::try_from(y0).unwrap_or(i32::MAX),
                    max_ey: i32::try_from(y1).unwrap_or(i32::MAX),
                    cell: None,
                    x: 0,
                    y: 0,
                };
                draw_commands_into_band(&self.commands, &mut band, dx, dy, mul);
            }
            self.sweep_touched::<true>(y0, columns, scale, fold_rows_in_band, w, h, fill);
            y0 = y1;
            band_idx = band_idx.saturating_add(1);
        }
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
            self.cells.resize(n, (0, 0));
            self.extent.clear();
            self.extent.resize(rows_in_band, (usize::MAX, 0));
            {
                let mut band = Band {
                    hits: NoBandHits,
                    extent: &mut self.extent,
                    cells: &mut self.cells,
                    columns,
                    min_ex: 0,
                    max_ex,
                    min_ey: i32::try_from(y0).unwrap_or(i32::MAX),
                    max_ey: i32::try_from(y1).unwrap_or(i32::MAX),
                    cell: None,
                    x: 0,
                    y: 0,
                };
                draw_commands_into_band(&self.commands, &mut band, dx, dy, mul);
            }
            self.sweep_full(y0, columns, scale, w, h, fill, &mut row_cov);
            y0 = y1;
        }
    }

    /// `gray_sweep` over every cell of the band, as ADR 0012 did: the
    /// reference for [`Rasterizer::set_reference_sweep`].
    #[allow(clippy::too_many_arguments)]
    fn sweep_full(
        &mut self,
        y0: usize,
        columns: usize,
        scale: i32,
        w: usize,
        h: usize,
        fill: FillRule,
        row_cov: &mut Vec<u8>,
    ) {
        // gray_sweep: rows of this band, bottom-up coordinates.
        for (r, cells) in self.cells.chunks(columns).enumerate() {
            let y = y0.saturating_add(r);
            row_cov.clear();
            let mut cover: i32 = 0;
            for (i, &(c, a)) in cells.iter().enumerate() {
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
    /// one; the touched cells are set back to zero. With `scale` 4, the
    /// samples are either folded 4 sub-rows at a time directly into
    /// `pixels` via `row_sums`, or summed into `sums` across thin bands.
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
        let samples = columns.saturating_sub(1);
        let hit_stride = columns.div_ceil(64);

        if fold_rows_in_band {
            let row_count = self.extent.len();
            let mut r0 = 0usize;
            while r0 < row_count {
                let Some(group) = self.extent.get(r0..r0.saturating_add(4)) else {
                    break;
                };
                if group.iter().all(|&(lo, hi)| lo > hi) {
                    r0 = r0.saturating_add(4);
                    continue;
                }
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
                if any_written {
                    let top_row = h
                        .saturating_sub(1)
                        .saturating_sub(y0.saturating_add(r0) >> 2);
                    let start = top_row.saturating_mul(w);
                    if let (Some(dst), Some(src)) = (
                        self.pixels
                            .get_mut(start.saturating_add(min_px)..=start.saturating_add(max_px)),
                        self.row_sums.get_mut(min_px..=max_px),
                    ) {
                        for (d, s) in dst.iter_mut().zip(src.iter_mut()) {
                            *d = u8::try_from(*s).unwrap_or(u8::MAX);
                            *s = 0;
                        }
                    }
                }
                r0 = r0.saturating_add(4);
            }
            return;
        }

        for (r, &(lo, hi)) in self.extent.iter().enumerate() {
            if lo > hi {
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
            if scale == 1 {
                let start = h.saturating_sub(1).saturating_sub(y).saturating_mul(w);
                if let Some(dst) = self.pixels.get_mut(start..start.saturating_add(w)) {
                    sweep_row::<INDEXED>(cells, lo, samples, fill, hit_words, |from, to, v| {
                        if let Some(d) = dst.get_mut(from..to).filter(|_| v != 0) {
                            d.fill(v);
                        }
                    });
                }
            } else {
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

fn draw_commands_into_band<H: BandHits>(
    commands: &[Command],
    band: &mut Band<'_, H>,
    dx: i32,
    dy: i32,
    mul: Point,
) {
    let tr = |p: Point| Point {
        x: p.x.wrapping_add(dx).wrapping_mul(mul.x),
        y: p.y.wrapping_add(dy).wrapping_mul(mul.y),
    };
    for c in commands {
        match *c {
            Command::MoveTo(p) => band.move_to(tr(p)),
            Command::LineTo(p) => {
                let p = tr(p);
                band.line(upscale(p.x), upscale(p.y));
            }
            Command::QuadTo(c, p) => band.conic(tr(c), tr(p)),
            Command::CubicTo(c1, c2, p) => band.cubic(tr(c1), tr(c2), tr(p)),
            Command::Close => {}
        }
    }
}

/// Sweeps the touched cells `cells` of one row, the first in column
/// `lo`, and sets them back to zero. Calls `put(from, to, coverage)` for
/// runs of samples `from..to` (sample `x` is column `x + 1`) up to
/// `samples`; runs of zero coverage may be skipped or passed.
fn sweep_row<const INDEXED: bool>(
    cells: &mut [(i32, i32)],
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
    let mut sweep_cell = |k: usize, cell: &mut (i32, i32)| {
        let (c, a) = core::mem::take(cell);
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
        let full = v.saturating_mul(4);
        for d in middle {
            *d = d.saturating_add(full);
        }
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
        let mut scratch = Vec::new();
        let mut tracker = TrackedBandHits::new(&mut scratch, 66usize.div_ceil(64), 1);
        for column in [63, 64, 65] {
            tracker.mark(0, column);
        }
        assert_eq!(tracker.bits, &[1 << 63, 3]);
        let tracker = TrackedBandHits::new(&mut scratch, 8193usize.div_ceil(64), 1);
        assert_eq!(tracker.bits.len(), 129);
        assert!(tracker.bits.iter().all(|bits| *bits == 0));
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
}
