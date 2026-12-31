//! Execute the COLRv1 transform, clip and gradient commands on a BGRA surface.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::arithmetic_side_effects
)]
use alloc::vec::Vec;
use core::ops::Range;
use sofel_color::{PaintOptions, Painted, RecordedBrush};
use sofel_font::read::GlyphId;
use sofel_geom::float::{atan2f, ceilf, floorf, sqrtf};
use sofel_geom::{
    Brush, ColorLine, ColorStop, CompositeMode, Extend, GlyphExtents, Image, ImageFormat, Painter,
    Pen, PointF, Rect, Solid, Transform,
};
use sofel_outline::{HbOutlineCommand, Outlines, Scale, Scratch};
use sofel_raster::{BgraImage, ColorGradient, MaskCells, PaintMask, composite_span};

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
        let mut mask = pop_buffer(pool, area.width.saturating_mul(area.rows));
        self.write_mask(&mut mask, area)?;
        intersect_rect(rect, transform, area.left, area.top, area.width, &mut mask);
        Some(Self::Mask(mask))
    }
    /// The coverage of this clip, written to `spare` when it is a box.
    #[cfg(test)]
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

fn pop_buffer(pool: &mut Vec<Vec<u8>>, min_cap: usize) -> Vec<u8> {
    if let Some(index) = pool.iter().rposition(|buf| buf.capacity() >= min_cap) {
        pool.swap_remove(index)
    } else {
        pool.pop().unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
enum StaticCommand {
    PushTransform(Transform),
    PopTransform,
    PushClipGlyph(u32),
    PushClipRectangle(Rect),
    PopClip,
    Fill(RecordedBrush),
    FillGlyph(u32, Solid),
    Image {
        index: usize,
        format: ImageFormat,
        extents: Option<GlyphExtents>,
    },
    PushGroup,
    PopGroup(CompositeMode),
}

/// `'static` command and gradient-stop buffer kept inside [`Work`] (ADR 0245).
#[derive(Clone, Default, Debug)]
struct CommandBuffer {
    commands: Vec<StaticCommand>,
    stops: Vec<ColorStop>,
}

impl CommandBuffer {
    fn clear(&mut self) {
        self.commands.clear();
        self.stops.clear();
    }

    fn copy_stops(&mut self, line: &ColorLine<'_>) -> Range<usize> {
        let start = self.stops.len();
        self.stops.extend_from_slice(line.stops);
        start..self.stops.len()
    }

    fn brush(&self, b: &RecordedBrush) -> Brush<'_> {
        let line = |r: &Range<usize>, extend: Extend| ColorLine {
            stops: self.stops.get(r.clone()).unwrap_or_default(),
            extend,
        };
        match b {
            RecordedBrush::Solid(s) => Brush::Solid(*s),
            RecordedBrush::Linear {
                stops,
                extend,
                p0,
                p1,
                p2,
            } => Brush::Linear {
                line: line(stops, *extend),
                p0: *p0,
                p1: *p1,
                p2: *p2,
            },
            RecordedBrush::Radial {
                stops,
                extend,
                c0,
                r0,
                c1,
                r1,
            } => Brush::Radial {
                line: line(stops, *extend),
                c0: *c0,
                r0: *r0,
                c1: *c1,
                r1: *r1,
            },
            RecordedBrush::Sweep {
                stops,
                extend,
                center,
                start,
                end,
            } => Brush::Sweep {
                line: line(stops, *extend),
                center: *center,
                start: *start,
                end: *end,
            },
        }
    }

    fn first_image_extents(&self) -> Option<GlyphExtents> {
        self.commands.iter().find_map(|cmd| match cmd {
            StaticCommand::Image { extents, .. } => *extents,
            _ => None,
        })
    }
}

/// Local lookup table for font-borrowed `Image<'a>` slices during one `draw` call.
#[derive(Default)]
struct ScopedImages<'a> {
    first: Option<&'a [u8]>,
    extra: Vec<&'a [u8]>,
}

impl<'a> ScopedImages<'a> {
    fn push(&mut self, data: &'a [u8]) -> usize {
        if self.first.is_none() {
            self.first = Some(data);
            0
        } else {
            let index = 1usize.saturating_add(self.extra.len());
            self.extra.push(data);
            index
        }
    }

    fn get(&self, index: usize) -> Option<&'a [u8]> {
        if index == 0 {
            self.first
        } else {
            self.extra.get(index.checked_sub(1)?).copied()
        }
    }
}

struct ScopedRecorder<'w, 'a> {
    buf: &'w mut CommandBuffer,
    images: ScopedImages<'a>,
}

impl<'a> ScopedRecorder<'_, 'a> {
    fn push_image(&mut self, image: Image<'a>) -> bool {
        let index = self.images.push(image.data);
        self.buf.commands.push(StaticCommand::Image {
            index,
            format: image.format,
            extents: image.extents,
        });
        true
    }
}

impl Painter for ScopedRecorder<'_, '_> {
    fn push_transform(&mut self, t: Transform) {
        self.buf.commands.push(StaticCommand::PushTransform(t));
    }
    fn pop_transform(&mut self) {
        self.buf.commands.push(StaticCommand::PopTransform);
    }
    fn push_clip_glyph(&mut self, glyph: u32) {
        self.buf.commands.push(StaticCommand::PushClipGlyph(glyph));
    }
    fn push_clip_rectangle(&mut self, r: Rect) {
        self.buf.commands.push(StaticCommand::PushClipRectangle(r));
    }
    fn pop_clip(&mut self) {
        self.buf.commands.push(StaticCommand::PopClip);
    }
    fn fill(&mut self, brush: &Brush<'_>) {
        let recorded = match brush {
            Brush::Solid(s) => RecordedBrush::Solid(*s),
            Brush::Linear { line, p0, p1, p2 } => RecordedBrush::Linear {
                stops: self.buf.copy_stops(line),
                extend: line.extend,
                p0: *p0,
                p1: *p1,
                p2: *p2,
            },
            Brush::Radial {
                line,
                c0,
                r0,
                c1,
                r1,
            } => RecordedBrush::Radial {
                stops: self.buf.copy_stops(line),
                extend: line.extend,
                c0: *c0,
                r0: *r0,
                c1: *c1,
                r1: *r1,
            },
            Brush::Sweep {
                line,
                center,
                start,
                end,
            } => RecordedBrush::Sweep {
                stops: self.buf.copy_stops(line),
                extend: line.extend,
                center: *center,
                start: *start,
                end: *end,
            },
        };
        self.buf.commands.push(StaticCommand::Fill(recorded));
    }
    fn fill_glyph(&mut self, glyph: u32, color: &Solid) {
        self.buf
            .commands
            .push(StaticCommand::FillGlyph(glyph, *color));
    }
    fn image(&mut self, image: &Image<'_>) -> bool {
        // Expanded gzip SVGs only arrive so `paint_any` returns `Painted::Svg`
        // rather than falling back to bitmap strikes; `draw` declines `Svg`.
        matches!(image.format, ImageFormat::Svg { gzip: false })
    }
    fn push_group(&mut self, _mode: CompositeMode) {
        self.buf.commands.push(StaticCommand::PushGroup);
    }
    fn pop_group(&mut self, mode: CompositeMode) {
        self.buf.commands.push(StaticCommand::PopGroup(mode));
    }
}

/// The reused buffers of [`render`]: the clip, transform and group
/// stacks, spare masks and group surfaces, the cells and mask of glyph
/// clips, and the `'static` recorded command buffer.
#[derive(Clone, Default, Debug)]
pub(crate) struct Work {
    clips: Vec<Clip>,
    matrices: Vec<Transform>,
    groups: Vec<Vec<u8>>,
    masks: Vec<Vec<u8>>,
    layers: Vec<Vec<u8>>,
    #[cfg_attr(not(test), allow(dead_code))]
    spare: Vec<u8>,
    cells: MaskCells,
    mask: PaintMask,
    recording: CommandBuffer,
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
        self.mask.clear();
        self.recording.clear();
    }
}

#[inline(always)]
fn blend_src_over(pixel: &mut [u8; 4], src: [u8; 4]) {
    let [_, _, _, sa] = src;
    let inv_alpha = 255u8.saturating_sub(sa);
    for (d, s) in pixel.iter_mut().zip(src) {
        *d = s.saturating_add(mul(*d, inv_alpha));
    }
}

fn clamp_rect([x0, y0, x1, y1]: [usize; 4], width: usize, rows: usize) -> [usize; 4] {
    let (x0, y0, x1, y1) = (x0.min(width), y0.min(rows), x1.min(width), y1.min(rows));
    if x0 < x1 && y0 < y1 {
        [x0, y0, x1, y1]
    } else {
        EMPTY
    }
}

fn mask_bounds(mask: &[u8], width: usize) -> Option<[usize; 4]> {
    let mut x0 = width;
    let mut x1 = 0usize;
    let mut y0 = None;
    let mut y1 = 0usize;
    for (y, line) in mask.chunks_exact(width).enumerate() {
        if let Some(left) = line.iter().position(|a| *a != 0) {
            x0 = x0.min(left);
            x1 = x1.max(line.iter().rposition(|a| *a != 0)? + 1);
            let _ = y0.get_or_insert(y);
            y1 = y + 1;
        }
    }
    Some(match y0 {
        Some(y0) => [x0, y0, x1, y1],
        None => EMPTY,
    })
}

fn fill_solid(pixels: &mut [u8], mask: &[u8], c: sofel_geom::Color) {
    let color = [mul(c.b, c.a), mul(c.g, c.a), mul(c.r, c.a), c.a];
    for (dst, &coverage) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
        let src = color.map(|v| mul(v, coverage));
        blend_src_over(dst, src);
    }
}

fn fill_solid_bounded(
    pixels: &mut [u8],
    mask: &[u8],
    width: usize,
    [x0, y0, x1, y1]: [usize; 4],
    c: sofel_geom::Color,
) -> Option<()> {
    if x0 >= x1 || y0 >= y1 {
        return Some(());
    }
    let color = [mul(c.b, c.a), mul(c.g, c.a), mul(c.r, c.a), c.a];
    for (dst_row, mask_row) in pixels
        .chunks_exact_mut(width * 4)
        .zip(mask.chunks_exact(width))
        .take(y1)
        .skip(y0)
    {
        let dst_slice = dst_row.as_chunks_mut::<4>().0.get_mut(x0..x1)?;
        let mask_slice = mask_row.get(x0..x1)?;
        for (dst, &coverage) in dst_slice.iter_mut().zip(mask_slice) {
            let src = color.map(|v| mul(v, coverage));
            blend_src_over(dst, src);
        }
    }
    Some(())
}

fn fill_solid_rect(
    pixels: &mut [u8],
    width: usize,
    [x0, y0, x1, y1]: [usize; 4],
    c: sofel_geom::Color,
) -> Option<()> {
    if x0 >= x1 || y0 >= y1 {
        return Some(());
    }
    let color = [mul(c.b, c.a), mul(c.g, c.a), mul(c.r, c.a), c.a];
    for row in pixels.chunks_exact_mut(width * 4).take(y1).skip(y0) {
        for dst in row.as_chunks_mut::<4>().0.get_mut(x0..x1)? {
            blend_src_over(dst, color);
        }
    }
    Some(())
}

fn fill_brush(
    image: &mut BgraImage,
    area: Area,
    clip: &Clip,
    t: Transform,
    brush: &Brush<'_>,
) -> Option<()> {
    let width = area.width;
    if let Brush::Solid(solid) = brush {
        match clip {
            Clip::Rect(rect) => {
                fill_solid_rect(
                    &mut image.pixels,
                    width,
                    clamp_rect(*rect, width, area.rows),
                    solid.color,
                )?;
            }
            Clip::Mask(mask) => fill_solid(&mut image.pixels, mask, solid.color),
        }
        return Some(());
    }
    let inv = inverse(t)?;
    let ([x0, y0, x1, y1], mask) = match clip {
        Clip::Rect(rect) => (clamp_rect(*rect, width, area.rows), None),
        Clip::Mask(mask) => (mask_bounds(mask, width)?, Some(mask.as_slice())),
    };
    if x0 >= x1 || y0 >= y1 {
        return Some(());
    }
    let gradient = ColorGradient::with_atan2(brush, (x1 - x0) * (y1 - y0), atan2f)?;
    for (j, row) in image
        .pixels
        .chunks_exact_mut(width * 4)
        .enumerate()
        .take(y1)
        .skip(y0)
    {
        let pixels = row.as_chunks_mut::<4>().0.get_mut(x0..x1)?;
        let mut p = inv.apply(PointF::new(
            area.left as f32 + x0 as f32 + 0.5,
            area.top as f32 - j as f32 - 0.5,
        ));
        if let Some(mask) = mask {
            let alpha = mask.get(j * width + x0..j * width + x1)?;
            for (pixel, &coverage) in pixels.iter_mut().zip(alpha) {
                if coverage != 0 {
                    let src = gradient.sample(p, sqrtf).map(|c| mul(c, coverage));
                    blend_src_over(pixel, src);
                }
                p.x += inv.xx;
                p.y += inv.yx;
            }
        } else {
            for pixel in pixels {
                let src = gradient.sample(p, sqrtf);
                blend_src_over(pixel, src);
                p.x += inv.xx;
                p.y += inv.yx;
            }
        }
    }
    Some(())
}

/// Paints the glyph into `image` and returns true only when every command
/// can be executed. `image` is left in an unspecified state otherwise.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn render(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    image: &mut BgraImage,
) -> bool {
    let tables = sofel_color::ColorTables::new(outlines.font());
    render_tables(
        &tables, outlines, glyph, ppem, options, scratch, color, image,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_tables(
    tables: &sofel_color::ColorTables<'_>,
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    image: &mut BgraImage,
) -> bool {
    if !matches!(
        tables.glyph_color_format(glyph.0),
        Some(
            sofel_color::ColorFormat::ColrV1
                | sofel_color::ColorFormat::Cbdt
                | sofel_color::ColorFormat::Sbix
        )
    ) {
        return false;
    }
    color.work.recycle();
    let drawn = draw_tables(
        tables, outlines, glyph, ppem, options, scratch, color, image,
    )
    .is_some();
    color.work.recycle();
    drawn
}

#[allow(clippy::too_many_arguments)]
fn draw_tables(
    tables: &sofel_color::ColorTables<'_>,
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    image: &mut BgraImage,
) -> Option<()> {
    color.work.recording.clear();
    let (painted, images) = {
        let mut recorder = ScopedRecorder {
            buf: &mut color.work.recording,
            images: ScopedImages::default(),
        };
        let painted = tables.paint_at_with_image(
            outlines.instance(),
            glyph.0,
            options,
            &mut color.paint,
            &mut recorder,
            |rec, img| rec.push_image(img),
        );
        (painted, recorder.images)
    };
    let ext = match painted {
        Painted::ColrV1 => tables.glyph_extents(outlines, glyph.0, &mut color.paint)?,
        Painted::Cbdt | Painted::Sbix => color.work.recording.first_image_extents()?,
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
        spare: _,
        cells,
        mask: paint_mask,
        recording,
    } = work;
    clips.push(Clip::full(area));
    matrices.push(Transform::scale(scale, scale));
    // HarfBuzz hb-limits.hh: HB_BUDGET_RASTER_PIXELS and HB_BUDGET_RASTER_PAINT_PASSES.
    let mut budget = (1usize << 26).max(4 * n);
    let mut outline_budget = 1usize << 24;
    for command in &recording.commands {
        let t = *matrices.last()?;
        match command {
            StaticCommand::Image {
                index,
                format,
                extents,
            } if *format == sofel_geom::ImageFormat::Png => {
                let data = images.get(*index)?;
                budget = budget.checked_sub(n)?;
                sofel_png::decode_for_paint_into(data, budget.min(4096 * 4096), png, decoded)
                    .ok()?;
                budget = budget.checked_sub(decoded.bgra.len() / 4)?;
                let src = BgraImage {
                    width: decoded.width,
                    rows: decoded.height,
                    pixels: core::mem::take(&mut decoded.bgra),
                    ..Default::default()
                };
                let painted = extents.and_then(|extents| match clips.last()? {
                    Clip::Rect(rect) => image.paint_bitmap_rect(&src, extents, t, *rect),
                    Clip::Mask(mask) => image.paint_bitmap(&src, extents, t, mask),
                });
                decoded.bgra = src.pixels;
                painted?;
            }
            StaticCommand::PushTransform(other) => matrices.push(t.multiply(other)),
            StaticCommand::PopTransform => {
                matrices.pop()?;
            }
            StaticCommand::PopClip => {
                if let Clip::Mask(mask) = clips.pop()? {
                    masks.push(mask);
                }
            }
            StaticCommand::PushClipRectangle(rect) => {
                budget = budget.checked_sub(n)?;
                let clip = clips.last()?.with_rect(*rect, t, area, masks)?;
                clips.push(clip);
            }
            StaticCommand::PushClipGlyph(id) | StaticCommand::FillGlyph(id, _) => {
                budget = budget.checked_sub(n)?;
                outlines.load(GlyphId(*id), Scale::Unscaled, scratch).ok()?;
                paint_mask.begin(t, outline_budget.min(1 << 20));
                scratch
                    .hb_decompose(1., 1., |cmd| match cmd {
                        HbOutlineCommand::MoveTo(p) => paint_mask.move_to_float(p),
                        HbOutlineCommand::LineTo(p) => paint_mask.line_to_float(p),
                        HbOutlineCommand::QuadTo(a, b) => paint_mask.quad_to_float(a, b),
                        HbOutlineCommand::CubicTo(a, b, c) => paint_mask.cubic_to_float(a, b, c),
                        HbOutlineCommand::Close => paint_mask.close(),
                    })
                    .ok()?;
                outline_budget = outline_budget.checked_sub(paint_mask.work_used())?;
                let mut mask = pop_buffer(masks, n);
                let touched = match clips.last()? {
                    Clip::Rect(rect) => paint_mask.intersect_rect_bounded(
                        left,
                        top,
                        width,
                        area.rows,
                        *rect,
                        &mut mask,
                        cells,
                        &mut budget,
                    )?,
                    Clip::Mask(parent) => {
                        mask.clear();
                        mask.extend_from_slice(parent);
                        paint_mask.intersect_bounded(
                            left,
                            top,
                            width,
                            &mut mask,
                            cells,
                            &mut budget,
                        )?
                    }
                };
                if let StaticCommand::FillGlyph(_, solid) = command {
                    budget = budget.checked_sub(n)?;
                    if let Some(bounds) = touched {
                        fill_solid_bounded(&mut image.pixels, &mask, width, bounds, solid.color)?;
                    }
                    masks.push(mask);
                } else {
                    clips.push(Clip::Mask(mask));
                }
            }
            StaticCommand::PushGroup => {
                budget = budget.checked_sub(n)?;
                let mut layer = pop_buffer(layers, n.checked_mul(4)?);
                layer.clear();
                layer.resize(n.checked_mul(4)?, 0);
                groups.push(core::mem::replace(&mut image.pixels, layer));
            }
            StaticCommand::PopGroup(mode) => {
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
            StaticCommand::Fill(brush) => {
                budget = budget.checked_sub(n)?;
                let brush = recording.brush(brush);
                fill_brush(image, area, clips.last()?, t, &brush)?;
            }
            StaticCommand::Image { .. } => return None,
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

    fn sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut list: Vec<(&[u8; 4], Vec<u8>)> =
            tables.iter().map(|(t, d)| (*t, d.clone())).collect();
        list.sort_by_key(|(t, _)| *t);
        let n = list.len();
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(n as u16).to_be_bytes());
        let mut entry = 1u16;
        let mut selector = 0u16;
        while usize::from(entry * 2) <= n {
            entry *= 2;
            selector += 1;
        }
        let search_range = entry * 16;
        out.extend_from_slice(&search_range.to_be_bytes());
        out.extend_from_slice(&selector.to_be_bytes());
        out.extend_from_slice(&((n as u16) * 16 - search_range).to_be_bytes());
        let mut off = 12 + n * 16;
        for (tag, data) in &list {
            out.extend_from_slice(*tag);
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&(off as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            off += (data.len() + 3) & !3;
        }
        for (_, data) in &list {
            out.extend_from_slice(data);
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
        }
        out
    }

    fn base_tables() -> Vec<(&'static [u8; 4], Vec<u8>)> {
        let mut head = vec![0u8; 54];
        if let Some(s) = head.get_mut(0..4) {
            s.copy_from_slice(&0x0001_0000u32.to_be_bytes());
        }
        if let Some(s) = head.get_mut(18..20) {
            s.copy_from_slice(&1000u16.to_be_bytes());
        }
        let maxp = vec![0, 0, 0x50, 0, 0, 2]; // v0.5, 2 glyphs
        let mut hhea = vec![0u8; 36];
        if let Some(s) = hhea.get_mut(0..4) {
            s.copy_from_slice(&0x0001_0000u32.to_be_bytes());
        }
        if let Some(s) = hhea.get_mut(34..36) {
            s.copy_from_slice(&2u16.to_be_bytes());
        }
        vec![
            (b"head", head),
            (b"maxp", maxp),
            (b"hhea", hhea),
            (b"hmtx", vec![0, 100, 0, 0, 3, 232, 0, 0]),
            (b"loca", vec![0u8; 6]),
            (b"glyf", Vec::new()),
        ]
    }

    fn simple_colrv1_font() -> Vec<u8> {
        // CPAL v0: 1 palette, 2 entries: [B, G, R, A]
        let cpal = vec![
            0, 0, 0, 2, 0, 1, 0, 2, 0, 0, 0, 14, 0, 0, // header + palette offset
            10, 20, 220, 255, // entry 0
            200, 120, 30, 255, // entry 1
        ];
        // COLR v1: 1 base glyph paint for glyph 1 -> PaintClipRectangle -> PaintSolid
        // ClipList: [1..=1] -> ClipBox format 1 (0, 0, 800, 800)
        // PaintSolid (format 2): format=2, paletteIndex=0 (u16), alpha=0x4000 (1.0 in F2Dot14)
        // PaintClipRectangle? Let's use PaintComposite or PaintTransform or PaintSolid inside ClipList!
        // Actually PaintTransform / PaintSolid + ClipList pushes Clip::Rect, AND let's check PaintGlyph vs PushClipRectangle!
        // COLRv1 ClipBox pushes PushClipRectangle; PaintColrLayers or PaintTransform + PaintSolid also uses PushClipRectangle!
        // PaintGlyph (format 10): offset24(3) + glyphID(2) -> PaintSolid
        // Let's use PaintSolid (format 2, 5 bytes) as base paint 0, with ClipBox (0, 0, 800, 800) for glyph 1!
        //Wait: ClipBox uses PushClipRectangle ONLY when COLR calls PushClipRectangle!
        let base_list = [
            0, 0, 0, 1, // numBaseGlyphPaintRecords = 1
            0, 1, 0, 0, 0, 10, // glyph 1, offset 10 (right after header 4+6=10)
        ];
        let paint_solid = [
            2, // format 2 = PaintSolid
            0, 0, // paletteIndex 0
            0x40, 0x00, // alpha 1.0
        ];
        let bgl = [base_list.as_slice(), &paint_solid].concat();
        // ClipList at offset 34 + bgl.len():
        // format=1, numClips=1, start=1, end=1, offset24=12
        // ClipBoxFormat1: format=1, xMin=100, yMin=100, xMax=700, yMax=700
        let clip_list = [
            1, 0, 0, 0, 1, // format=1, numClips=1
            0, 1, 0, 1, 0, 0, 12, // start=1, end=1, offset=12
            1, 0, 100, 0, 100, 2, 188, 2, 188, // ClipBoxFormat1 (100, 100, 700, 700)
        ];
        let bgl_off = 34u32;
        let clip_off = bgl_off + bgl.len() as u32;
        let mut colr = Vec::new();
        colr.extend_from_slice(&1u16.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&34u32.to_be_bytes());
        colr.extend_from_slice(&34u32.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&bgl_off.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&clip_off.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&bgl);
        colr.extend_from_slice(&clip_list);

        let mut tables = base_tables();
        tables.push((b"CPAL", cpal));
        tables.push((b"COLR", colr));
        sfnt(&tables)
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    fn png_palette_4x4() -> Vec<u8> {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |tag: &[u8; 4], body: &[u8]| {
            png.extend_from_slice(&(body.len() as u32).to_be_bytes());
            png.extend_from_slice(tag);
            png.extend_from_slice(body);
            let mut buf = tag.to_vec();
            buf.extend_from_slice(body);
            png.extend_from_slice(&crc32(&buf).to_be_bytes());
        };
        chunk(b"IHDR", &[0, 0, 0, 4, 0, 0, 0, 4, 8, 3, 0, 0, 0]);
        chunk(b"PLTE", &[255, 0, 0, 0, 255, 0, 0, 0, 255]);
        chunk(b"tRNS", &[255, 128, 64]);
        let raw = [0, 0, 1, 2, 0, 0, 1, 2, 0, 1, 0, 2, 1, 2, 0, 0, 2, 1, 0, 1];
        let (mut s1, mut s2) = (1u32, 0u32);
        for &b in &raw {
            s1 = (s1 + u32::from(b)) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        let mut idat = vec![0x78, 0x01, 0x01, 20, 0, 235, 255];
        idat.extend_from_slice(&raw);
        idat.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
        chunk(b"IDAT", &idat);
        chunk(b"IEND", &[]);
        png
    }

    fn simple_sbix_font() -> Vec<u8> {
        let png = png_palette_4x4();
        let mut strike = Vec::new();
        strike.extend_from_slice(&32u16.to_be_bytes());
        strike.extend_from_slice(&72u16.to_be_bytes());
        let data_off = 4 + 4 * 3u32;
        strike.extend_from_slice(&data_off.to_be_bytes()); // glyph 0 (empty)
        strike.extend_from_slice(&data_off.to_be_bytes()); // glyph 1 start
        let end_off = data_off + 8 + png.len() as u32;
        strike.extend_from_slice(&end_off.to_be_bytes()); // glyph 1 end
        strike.extend_from_slice(&0i16.to_be_bytes());
        strike.extend_from_slice(&0i16.to_be_bytes());
        strike.extend_from_slice(b"png ");
        strike.extend_from_slice(&png);
        let mut sbix = Vec::new();
        sbix.extend_from_slice(&1u16.to_be_bytes());
        sbix.extend_from_slice(&1u16.to_be_bytes());
        sbix.extend_from_slice(&1u32.to_be_bytes());
        sbix.extend_from_slice(&12u32.to_be_bytes());
        sbix.extend_from_slice(&strike);

        let mut tables = base_tables();
        tables.push((b"sbix", sbix));
        sfnt(&tables)
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn adr0241_i3_reused_buffers_avoid_spare_and_reallocation() {
        let colr_bytes = simple_colrv1_font();
        let colr_font = sofel_font::Font::new(&colr_bytes, 0).unwrap();
        let colr_outlines = Outlines::new(colr_font.default_instance());

        let sbix_bytes = simple_sbix_font();
        let sbix_font = sofel_font::Font::new(&sbix_bytes, 0).unwrap();
        let sbix_outlines = Outlines::new(sbix_font.default_instance());

        let mut scratch = Scratch::default();
        let mut color = ColorScratch::default();
        color.decoded.bgra = Vec::with_capacity(4096);
        let decoded_ptr = color.decoded.bgra.as_ptr();
        let decoded_cap = color.decoded.bgra.capacity();
        let mut image = BgraImage::default();

        assert!(render(
            &colr_outlines,
            GlyphId(1),
            32,
            &PaintOptions::default(),
            &mut scratch,
            &mut color,
            &mut image,
        ));
        assert!(color.work.spare.is_empty());
        assert_eq!(color.work.spare.capacity(), 0);

        assert!(render(
            &sbix_outlines,
            GlyphId(1),
            64,
            &PaintOptions::default(),
            &mut scratch,
            &mut color,
            &mut image,
        ));
        assert!(color.work.spare.is_empty());
        assert_eq!(color.work.spare.capacity(), 0);
        assert_eq!(color.decoded.bgra.as_ptr(), decoded_ptr);
        assert_eq!(color.decoded.bgra.capacity(), decoded_cap);

        // Pre-filled spare must not be cleared, zeroed, or written.
        color.work.spare = vec![0x5au8; 4096];
        let spare_ptr = color.work.spare.as_ptr();
        assert!(render(
            &colr_outlines,
            GlyphId(1),
            32,
            &PaintOptions::default(),
            &mut scratch,
            &mut color,
            &mut image,
        ));
        assert!(render(
            &sbix_outlines,
            GlyphId(1),
            64,
            &PaintOptions::default(),
            &mut scratch,
            &mut color,
            &mut image,
        ));
        assert_eq!(color.work.spare.as_ptr(), spare_ptr);
        assert_eq!(color.work.spare.len(), 4096);
        assert!(color.work.spare.iter().all(|&b| b == 0x5a));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn adr0241_i2_rect_clip_matches_mask_clip() {
        use sofel_geom::{Color, ColorLine, ColorRef, ColorStop, Extend, GlyphExtents, Solid};
        let area = Area {
            left: -2,
            top: 8,
            width: 11,
            rows: 9,
        };
        let n = area.width * area.rows;
        let initial: Vec<u8> = (0..n * 4)
            .map(|i| {
                if i % 4 == 3 {
                    180
                } else {
                    ((i * 29) & 127) as u8
                }
            })
            .collect();
        let rects = [
            [0, 0, area.width, area.rows],
            [2, 1, 8, 7],
            [4, 3, 5, 4],
            [3, 3, 3, 6],
            [0, 0, 0, 0],
            [2, 1, 99, 99],
        ];
        let stops = [
            ColorStop {
                offset: 0.0,
                color: Solid {
                    color: Color::new(220, 40, 20, 200),
                    source: ColorRef::default(),
                },
            },
            ColorStop {
                offset: 1.0,
                color: Solid {
                    color: Color::new(20, 80, 240, 140),
                    source: ColorRef::default(),
                },
            },
        ];
        let line = ColorLine {
            stops: &stops,
            extend: Extend::Pad,
        };
        let brushes = [
            Brush::Solid(Solid {
                color: Color::new(180, 90, 45, 190),
                source: ColorRef::default(),
            }),
            Brush::Linear {
                p0: PointF::new(-1.0, 0.0),
                p1: PointF::new(8.0, 7.0),
                p2: PointF::new(-1.0, 7.0),
                line,
            },
            Brush::Radial {
                c0: PointF::new(3.0, 3.0),
                r0: 1.0,
                c1: PointF::new(4.0, 4.0),
                r1: 6.0,
                line,
            },
            Brush::Sweep {
                center: PointF::new(3.0, 3.5),
                start: 0.2,
                end: 2.8,
                line,
            },
        ];
        let transforms = [
            Transform::IDENTITY,
            Transform {
                xx: 1.3,
                xy: 0.4,
                yx: -0.3,
                yy: 1.1,
                dx: 0.5,
                dy: -0.5,
            },
            Transform::scale(0.0, 1.0),
        ];

        for rect in rects {
            let clip_rect = Clip::Rect(rect);
            let mut mask = Vec::new();
            let clamped = clamp_rect(rect, area.width, area.rows);
            Clip::Rect(clamped).write_mask(&mut mask, area).unwrap();
            let clip_mask = Clip::Mask(mask);

            for t in transforms {
                for brush in &brushes {
                    let mut img_rect = BgraImage {
                        left: area.left,
                        top: area.top,
                        width: area.width as u32,
                        rows: area.rows as u32,
                        pixels: initial.clone(),
                    };
                    let mut img_mask = img_rect.clone();
                    let a = fill_brush(&mut img_rect, area, &clip_rect, t, brush);
                    let b = fill_brush(&mut img_mask, area, &clip_mask, t, brush);
                    assert_eq!(a, b, "rect={rect:?} t={t:?}");
                    assert_eq!(img_rect.pixels, img_mask.pixels, "rect={rect:?} t={t:?}");
                }

                let src = BgraImage {
                    width: 4,
                    rows: 4,
                    pixels: (0u16..64)
                        .map(|i| {
                            if i % 4 == 3 {
                                210
                            } else {
                                ((i * 13) & 127) as u8
                            }
                        })
                        .collect(),
                    ..Default::default()
                };
                let extents = GlyphExtents {
                    x_bearing: -1,
                    y_bearing: 7,
                    width: 9,
                    height: -7,
                };
                let mut img_rect = BgraImage {
                    left: area.left,
                    top: area.top,
                    width: area.width as u32,
                    rows: area.rows as u32,
                    pixels: initial.clone(),
                };
                let mut img_mask = img_rect.clone();
                let mut spare = Vec::new();
                let clip_tmp = Clip::Rect(clamped);
                let mask = clip_tmp.coverage(&mut spare, area).unwrap();
                let a = img_rect.paint_bitmap_rect(&src, extents, t, rect);
                let b = img_mask.paint_bitmap(&src, extents, t, mask);
                assert_eq!(a, b, "image rect={rect:?} t={t:?}");
                assert_eq!(
                    img_rect.pixels, img_mask.pixels,
                    "image rect={rect:?} t={t:?}"
                );
            }
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn adr0245_i4_scoped_images_replay_without_retaining_lifetime() {
        let mut color = ColorScratch::default();

        // Scope 1: record mixed commands including two `Image<'a>` slices with distinct
        // local lifetimes into `color.work.recording`, then drop the local slices.
        let (cap_cmds, ptr_cmds, cap_stops, ptr_stops) = {
            let img_a = png_palette_4x4();
            let img_b = b"<svg/>".to_vec();
            let mut rec = ScopedRecorder {
                buf: &mut color.work.recording,
                images: ScopedImages::default(),
            };
            rec.push_transform(Transform::translate(2.0, 3.0));
            rec.push_clip_rectangle(rect(0.0, 0.0, 4.0, 4.0));
            assert!(rec.push_image(Image {
                format: ImageFormat::Png,
                data: &img_a,
                width: 4,
                height: 4,
                slant: 0.0,
                extents: Some(sofel_geom::GlyphExtents {
                    x_bearing: 0,
                    y_bearing: 4,
                    width: 4,
                    height: -4,
                }),
            }));
            assert!(rec.push_image(Image {
                format: ImageFormat::Svg { gzip: false },
                data: &img_b,
                width: 0,
                height: 0,
                slant: 0.0,
                extents: None,
            }));
            let stops = [sofel_geom::ColorStop {
                offset: 0.0,
                color: Default::default(),
            }];
            rec.fill(&Brush::Linear {
                line: ColorLine {
                    stops: &stops,
                    extend: Extend::Pad,
                },
                p0: PointF::new(0.0, 0.0),
                p1: PointF::new(4.0, 0.0),
                p2: PointF::new(0.0, 4.0),
            });
            rec.pop_clip();
            rec.pop_transform();

            assert_eq!(rec.images.get(0), Some(img_a.as_slice()));
            assert_eq!(rec.images.get(1), Some(img_b.as_slice()));
            assert_eq!(rec.images.get(2), None);
            assert_eq!(rec.buf.commands.len(), 7);
            assert_eq!(rec.buf.stops.len(), 1);
            (
                rec.buf.commands.capacity(),
                rec.buf.commands.as_ptr(),
                rec.buf.stops.capacity(),
                rec.buf.stops.as_ptr(),
            )
        };

        // Scope 2: local image slices from Scope 1 are dropped; `ColorScratch`
        // keeps `'static` buffers and reuses their capacity cleanly.
        color.work.recycle();
        assert!(color.work.recording.commands.is_empty());
        assert!(color.work.recording.stops.is_empty());
        assert_eq!(color.work.recording.commands.capacity(), cap_cmds);
        assert_eq!(color.work.recording.commands.as_ptr(), ptr_cmds);
        assert_eq!(color.work.recording.stops.capacity(), cap_stops);
        assert_eq!(color.work.recording.stops.as_ptr(), ptr_stops);

        {
            let img_c = [9u8, 8, 7, 6];
            let mut rec = ScopedRecorder {
                buf: &mut color.work.recording,
                images: ScopedImages::default(),
            };
            assert!(rec.push_image(Image {
                format: ImageFormat::Png,
                data: &img_c,
                width: 1,
                height: 1,
                slant: 0.0,
                extents: None,
            }));
            assert_eq!(rec.images.get(0), Some(img_c.as_slice()));
            assert_eq!(rec.images.get(1), None);
            assert_eq!(rec.buf.commands.len(), 1);
        }
    }
}
