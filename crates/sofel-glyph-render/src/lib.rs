//! Rendering one glyph, shared by the tools of sofel-cli and the C ABI
//! (ADR 0087, ADR 0095).
//!
//! Gray glyphs are rendered the way FreeType does (ADR 0012): load the
//! outline without hinting, find the bitmap box from its control box,
//! move the outline to the bitmap origin (and multiply it by 4 when it
//! has the overlap flag) before decomposing it, and rasterize. Color
//! glyphs follow the COLR version 0 layer records (ADR 0023), and COLRv1,
//! OT-SVG and color bitmaps are painted as HarfBuzz's raster does (ADR
//! 0066). The floating-point functions come from `sofel_geom::float`, so
//! the pixels are the same on every target (ADR 0095).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

extern crate alloc;

use alloc::vec::Vec;
use core::{fmt, ops::Range};

use sofel_color::{PaintOptions, Palette};
use sofel_font::geom::Color;
use sofel_font::read::{
    GlyphId,
    colr::{self, Colr, FOREGROUND},
    cpal::{self, Cpal},
};
use sofel_font::{BareCffFace, PfrFace, Type1Face};
use sofel_geom::{Command, Fixed, FnPen, Point, div_fix, mul_fix};
use sofel_outline::{
    AutoHintCache, HintProperties, HintTarget, OutlineError, OutlineInfo, Outlines, Scale, Scratch,
};
use sofel_raster::{
    BgraImage, Bitmap, FillRule, RasterError, Rasterizer, RenderOptions, blend_layer, pixel_box,
};
use sofel_type1::cid::CidFace;

/// Render a Type 1 PFA/PFB outline through the ordinary gray rasterizer.
pub fn render_type1<'r>(
    face: &Type1Face<'_>,
    glyph: usize,
    ppem: u16,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let fixed = Fixed(div_fix(
        i32::from(ppem).saturating_mul(64),
        i32::from(face.units_per_em()),
    ));
    raster.clear();
    sofel_outline::draw_type1(face, glyph, Scale::Scaled { x: fixed, y: fixed }, raster)
        .map_err(RenderError::Outline)?;
    raster
        .render(RenderOptions {
            fill: FillRule::NonZero,
            overlap: false,
            ppem: Some((ppem, ppem)),
        })
        .map_err(RenderError::Raster)
}

pub mod color_raster;
mod colr_raster;
mod face;
mod text;

pub use face::{FaceImage, FaceRenderError, draw_face_outline, render_face};
pub use text::{
    RenderedImage, TextImageError, compose_color_glyphs, compose_gray_glyphs, render_bitmap_strike,
    render_glyph_color, render_glyph_color_into, render_glyph_color_with, render_text_color,
    render_text_color_with, render_text_gray_face, render_text_gray_sfnt,
    render_text_gray_sfnt_auto_hinted, render_text_gray_sfnt_auto_hinted_with,
    render_text_gray_sfnt_with,
};

use crate::color_raster::SvgImagePainter;

/// Why [`render`] failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RenderError {
    /// The outline could not be loaded or decomposed.
    Outline(OutlineError),
    /// The bitmap could not be rendered.
    Raster(RasterError),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::Outline(e) => write!(f, "{e}"),
            RenderError::Raster(e) => write!(f, "{e}"),
        }
    }
}

impl core::error::Error for RenderError {}

/// Renders `glyph` at `ppem` pixels as `FT_Set_Pixel_Sizes`,
/// `FT_Load_Glyph` with `FT_LOAD_NO_HINTING` and `FT_Render_Glyph` with
/// `FT_RENDER_MODE_NORMAL` would, with the non-zero fill rule.
///
/// `scratch` and `raster` are caches the caller keeps and reuses across
/// glyphs; the outline previously recorded in `raster` is cleared. The
/// returned [`Bitmap`] borrows its pixels from `raster`. An empty glyph
/// gives a bitmap with no pixels.
///
/// # Errors
///
/// [`RenderError::Outline`] if the glyph's outline cannot be loaded, and
/// [`RenderError::Raster`] if the bitmap would be too large, including
/// wider or taller than 16 times `ppem` as in FreeType.
///
/// `outlines` is the font's [`Outlines`], which the caller makes once per
/// font.
pub fn render<'r>(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let scale = Scale::pixels(outlines.font(), ppem, ppem);
    render_scaled(outlines, glyph, ppem, scale, scratch, raster)
}

fn render_scaled<'r>(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    scale: Scale,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let info = outlines
        .load(glyph, scale, scratch)
        .map_err(RenderError::Outline)?;
    render_loaded(info, ppem, scratch, raster)
}

/// Renders one glyph of a bare CFF face through the normal gray rasterizer.
pub fn render_bare_cff<'r>(
    face: &BareCffFace<'_>,
    glyph: GlyphId,
    ppem: u16,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let upem = i32::try_from(face.cff().top_matrix().units_per_em)
        .ok()
        .filter(|upem| *upem > 0)
        .ok_or(RenderError::Outline(OutlineError::InvalidOutline))?;
    let scale = Fixed(div_fix(i32::from(ppem).saturating_mul(64), upem));
    let info = sofel_outline::load_bare_cff(
        face.cff(),
        glyph,
        Scale::Scaled { x: scale, y: scale },
        scratch,
    )
    .map_err(RenderError::Outline)?;
    render_loaded(info, ppem, scratch, raster)
}

/// Render a basic CID-keyed Type 1 outline without hinting.
pub fn render_cid<'r>(
    face: &CidFace,
    cid: usize,
    ppem: u16,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let fixed = Fixed(div_fix(
        i32::from(ppem).saturating_mul(64),
        i32::from(face.units_per_em()),
    ));
    let scale = Scale::Scaled { x: fixed, y: fixed };
    let info = sofel_outline::draw_cid(face, cid, scale, &mut FnPen(|_| {}))
        .map_err(RenderError::Outline)?;
    let c = info.cbox;
    let bounds = pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
    let shift = bounds.shift();
    raster.clear();
    let mut pen = raster
        .begin_placed(
            bounds,
            RenderOptions {
                fill: FillRule::NonZero,
                overlap: false,
                ppem: Some((ppem, ppem)),
            },
        )
        .map_err(RenderError::Raster)?;
    sofel_outline::draw_cid(
        face,
        cid,
        scale,
        &mut FnPen(|command| {
            shift_command(command, shift).apply(&mut pen);
        }),
    )
    .map_err(RenderError::Outline)?;
    Ok(pen.finish())
}

/// Render a PFR outline at the selected size without hinting.
pub fn render_pfr<'r>(
    face: &PfrFace<'_>,
    glyph: GlyphId,
    ppem: u16,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let scale = div_fix(
        i32::from(ppem).saturating_mul(64),
        i32::from(face.units_per_em()),
    );
    let scaled = |p: Point| Point {
        x: mul_fix(p.x, scale),
        y: mul_fix(p.y, scale),
    };
    let mut commands = Vec::new();
    sofel_outline::draw_pfr(face, glyph, &mut FnPen(|command| commands.push(command)))
        .map_err(|_| RenderError::Outline(OutlineError::InvalidOutline))?;
    let mut points = Vec::new();
    let commands: Vec<_> = commands
        .into_iter()
        .map(|command| match command {
            Command::MoveTo(p) => Command::MoveTo(scaled(p)),
            Command::LineTo(p) => Command::LineTo(scaled(p)),
            Command::QuadTo(c, p) => Command::QuadTo(scaled(c), scaled(p)),
            Command::CubicTo(a, b, c) => Command::CubicTo(scaled(a), scaled(b), scaled(c)),
            Command::Close => Command::Close,
        })
        .inspect(|command| match *command {
            Command::MoveTo(p) | Command::LineTo(p) => points.push(p),
            Command::QuadTo(a, b) => points.extend([a, b]),
            Command::CubicTo(a, b, c) => points.extend([a, b, c]),
            Command::Close => {}
        })
        .collect();
    let has_points = !points.is_empty();
    let (min_x, max_x, min_y, max_y) = points.into_iter().fold(
        (i32::MAX, i32::MIN, i32::MAX, i32::MIN),
        |(min_x, max_x, min_y, max_y), p| {
            (
                min_x.min(p.x),
                max_x.max(p.x),
                min_y.min(p.y),
                max_y.max(p.y),
            )
        },
    );
    let bounds = if has_points {
        pixel_box(min_x, min_y, max_x, max_y)
    } else {
        pixel_box(0, 0, 0, 0)
    };
    let shift = bounds.shift();
    raster.clear();
    for command in commands {
        shift_command(command, shift).apply(raster);
    }
    raster
        .render_placed(
            bounds,
            RenderOptions {
                fill: FillRule::NonZero,
                overlap: false,
                ppem: Some((ppem, ppem)),
            },
        )
        .map_err(RenderError::Raster)
}

fn shift_command(command: Command, offset: Point) -> Command {
    let shift = |p: Point| Point {
        x: p.x.saturating_add(offset.x),
        y: p.y.saturating_add(offset.y),
    };
    match command {
        Command::MoveTo(p) => Command::MoveTo(shift(p)),
        Command::LineTo(p) => Command::LineTo(shift(p)),
        Command::QuadTo(c, p) => Command::QuadTo(shift(c), shift(p)),
        Command::CubicTo(c1, c2, p) => Command::CubicTo(shift(c1), shift(c2), shift(p)),
        Command::Close => Command::Close,
    }
}

/// Rasterizes the outline most recently loaded into `scratch`.
///
/// # Errors
/// Returns an error if decomposition or rasterization fails.
pub fn render_loaded<'r>(
    info: OutlineInfo,
    ppem: u16,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let c = info.cbox;
    let b = pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
    if scratch.points().is_empty() && scratch.contour_ends().is_empty() {
        return Ok(Bitmap {
            left: b.left,
            top: b.top,
            width: 0,
            rows: 0,
            pixels: &[],
        });
    }
    let options = RenderOptions {
        fill: FillRule::NonZero,
        overlap: info.overlap,
        ppem: Some((ppem, ppem)),
    };
    raster.clear();
    let multiplier = if info.overlap { 4 } else { 1 };
    let outline = sofel_raster::OutlinePoints {
        points: scratch.points(),
        tags: scratch.point_tags(),
        ends: scratch.contour_ends(),
    };
    if raster.render_points(outline, b.shift(), multiplier, b, options) {
        return Ok(raster.placed_bitmap(b));
    }
    let mut pen = raster
        .begin_placed(b, options)
        .map_err(RenderError::Raster)?;
    scratch
        .decompose(b.shift(), multiplier, &mut pen)
        .map_err(RenderError::Outline)?;
    Ok(pen.finish())
}

/// Renders a glyph with per-load automatic hinter properties.
///
/// # Errors
/// Returns an error if hinting or rasterization fails.
pub fn render_auto_hinted<'r>(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    cache: &mut AutoHintCache,
    properties: &HintProperties,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
) -> Result<Bitmap<'r>, RenderError> {
    let (info, _) = outlines
        .load_auto_hinted_with_properties(
            glyph,
            ppem,
            HintTarget::Normal,
            cache,
            scratch,
            properties,
        )
        .map_err(RenderError::Outline)?;
    render_loaded(info, ppem, scratch, raster)
}

/// Render an unhinted TrueType glyph to packed monochrome rows. The
/// outline is translated and scaled before implicit on-curve points are
/// computed, as in FreeType's black rasterizer.
///
/// # Errors
/// Returns an error on an invalid outline or unsupported bitmap dimensions.
pub fn render_mono<'r>(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
) -> Result<sofel_raster::MonoBitmap<'r>, RenderError> {
    let info = outlines
        .load(glyph, Scale::pixels(outlines.font(), ppem, ppem), scratch)
        .map_err(RenderError::Outline)?;
    let c = info.cbox;
    let bounds = sofel_raster::mono_pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
    let varc = outlines
        .font()
        .table(sofel_font::read::Tag::new(b"VARC"))
        .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
        .is_some_and(|table| table.coverage().get(glyph).is_some());
    let high_precision = !varc && ppem < 24 && bounds.width.saturating_add(bounds.rows) < 258;
    let multiplier = if high_precision { 64 } else { 1 };
    let shift = bounds.shift();
    let offset = sofel_font::geom::Point {
        x: shift.x.saturating_sub(32),
        y: shift.y.saturating_sub(32),
    };
    raster.clear();
    scratch
        .decompose(offset, multiplier, raster)
        .map_err(RenderError::Outline)?;
    let options = sofel_raster::MonoOptions {
        high_precision,
        ..Default::default()
    };
    raster
        .render_mono_placed(bounds, options, Some((ppem, ppem)))
        .map_err(RenderError::Raster)
}

/// What [`render_color`] drew.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColorGlyph<'r> {
    /// The glyph's `COLR` version 0 layers, blended into the caller's
    /// [`BgraImage`].
    Color,
    /// The glyph has no layers, or a layer could not be drawn: the gray
    /// bitmap of the glyph's own outline, as FreeType then falls back
    /// to.
    Gray(Bitmap<'r>),
}

fn colr_layer_range_from(colr: Option<Colr<'_>>, glyph: u32) -> Option<(Colr<'_>, Range<usize>)> {
    let colr = colr?;
    let base = colr.find_base_glyph(glyph)?;
    let start = usize::from(base.first_layer);
    let end = start.checked_add(usize::from(base.num_layers))?;
    (end <= colr.num_layers()).then_some((colr, start..end))
}

fn colr_layer_range<'a>(
    font: &sofel_font::Font<'a>,
    glyph: u32,
) -> Option<(Colr<'a>, Range<usize>)> {
    let colr = font.table(colr::TAG).and_then(|d| Colr::new(d).ok());
    colr_layer_range_from(colr, glyph)
}

fn layer_records(
    colr: Colr<'_>,
    range: Range<usize>,
    num_glyphs: u32,
    palette_entries: u16,
) -> impl Iterator<Item = (u32, Option<u16>)> {
    range
        .map_while(move |index| {
            let (glyph, entry) = colr.layer(index)?;
            let glyph = u32::from(glyph);
            (glyph < num_glyphs && (entry == FOREGROUND || entry < palette_entries))
                .then_some((glyph, (entry != FOREGROUND).then_some(entry)))
        })
        .fuse()
}

/// The usable prefix of `glyph`'s COLR version 0 layer records.
/// A range extending past the layer array is rejected as a whole;
/// invalid glyph or palette indices end the prefix. `None` is the
/// foreground color.
pub fn color_layers(font: &sofel_font::Font<'_>, glyph: u32) -> Vec<(u32, Option<u16>)> {
    let Some((colr, range)) = colr_layer_range(font, glyph) else {
        return Vec::new();
    };
    layer_records(
        colr,
        range,
        font.num_glyphs(),
        sofel_color::palette_entry_count(font),
    )
    .collect()
}

/// The work memory of color rendering (ADR 0165, root ADR 0244, root ADR 0245):
/// the remembered `COLR` version 1 check, the clip masks, `PaintMask`,
/// recorded paint commands and group surfaces of COLRv1 paint, the PNG
/// and zlib buffers of `CBDT` and `sbix` images, and a recycled [`BgraImage`]
/// pixel buffer reused across glyphs. Keep one per thread and pass it to
/// [`render_color_with`], [`render_glyph_color_with`],
/// [`render_glyph_color_into`], or [`render_text_color_with`] for every
/// glyph; its contents never change the pixels.
///
/// The `COLR` check is keyed by the table's address and length. Call
/// [`ColorScratch::clear`] (or use a new value) before drawing from a
/// font placed where a freed font was.
#[derive(Clone, Default, Debug)]
pub struct ColorScratch {
    pub(crate) paint: sofel_color::Scratch,
    pub(crate) work: colr_raster::Work,
    pub(crate) png: sofel_png::Scratch,
    pub(crate) decoded: sofel_png::Image,
    pub(crate) bgra: BgraImage,
}

impl ColorScratch {
    /// Forgets the remembered `COLR` check, keeping the buffers.
    pub fn clear(&mut self) {
        self.paint.clear();
        self.bgra.clear();
    }
}

/// Renders a color glyph using its COLRv1 paint, SVG image or COLRv0 layers,
/// with the glyph's own gray outline as the fallback. A new
/// [`ColorScratch`] is made for the call; [`render_color_with`] reuses one.
///
/// # Errors
///
/// Returns an error when the fallback outline cannot be loaded or rendered.
pub fn render_color<'r>(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
    image: &mut BgraImage,
) -> Result<ColorGlyph<'r>, RenderError> {
    render_color_with(
        outlines,
        glyph,
        ppem,
        options,
        scratch,
        &mut ColorScratch::default(),
        raster,
        image,
    )
}

/// [`render_color`] with the caller's color work memory, reused across
/// glyphs (ADR 0165). The pixels and errors are those of [`render_color`].
///
/// # Errors
///
/// Returns an error when the fallback outline cannot be loaded or rendered.
#[allow(clippy::too_many_arguments)] // render_color's inputs and the color work memory.
pub fn render_color_with<'r>(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    raster: &'r mut Rasterizer,
    image: &mut BgraImage,
) -> Result<ColorGlyph<'r>, RenderError> {
    let tables = sofel_color::ColorTables::new(outlines.font());
    render_color_with_tables(
        &tables, outlines, glyph, ppem, options, scratch, color, raster, image,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_color_with_tables<'r>(
    tables: &sofel_color::ColorTables<'_>,
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    raster: &'r mut Rasterizer,
    image: &mut BgraImage,
) -> Result<ColorGlyph<'r>, RenderError> {
    let font = outlines.font();
    image.clear();
    if crate::colr_raster::render_tables(
        tables, outlines, glyph, ppem, options, scratch, color, image,
    ) {
        return Ok(ColorGlyph::Color);
    }
    image.clear();
    if tables.glyph_color_format(glyph.0) == Some(sofel_color::ColorFormat::Svg) {
        let mut painter = SvgImagePainter::new(glyph.0, ppem, font.units_per_em(), raster, image);
        painter.set_foreground(options.foreground);
        if tables.paint(
            font.default_instance(),
            glyph.0,
            options,
            &mut color.paint,
            &mut painter,
        ) == sofel_color::Painted::Svg
            && image.width > 0
            && image.rows > 0
        {
            return Ok(ColorGlyph::Color);
        }
        image.clear();
    }
    render_colr_v0_with(
        tables.colr(),
        Some(tables.cpal()),
        outlines,
        glyph,
        ppem,
        options,
        scratch,
        raster,
        image,
    )
}

/// Renders the usable COLR version 0 layers of `glyph` at `ppem` pixels
/// (ADR 0023). Each layer is rendered with [`render`] and combined in
/// record order with [`blend_layer`]. `options.ppem` is not used.
///
/// `image` is cleared first. When the glyph has no layers, or a layer
/// cannot be rendered, the glyph's own outline is rendered in gray
/// instead.
///
/// # Errors
///
/// As [`render`], when the glyph's own outline cannot be loaded or (in
/// the gray fallback) rendered.
pub fn render_colr_v0<'r>(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
    image: &mut BgraImage,
) -> Result<ColorGlyph<'r>, RenderError> {
    let colr = outlines
        .font()
        .table(colr::TAG)
        .and_then(|d| Colr::new(d).ok());
    render_colr_v0_with(
        colr, None, outlines, glyph, ppem, options, scratch, raster, image,
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn render_colr_v0_with<'r>(
    colr: Option<Colr<'_>>,
    cpal: Option<Option<Cpal<'_>>>,
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    scratch: &mut Scratch,
    raster: &'r mut Rasterizer,
    image: &mut BgraImage,
) -> Result<ColorGlyph<'r>, RenderError> {
    image.clear();
    let font = outlines.font();
    let scale = Scale::pixels(font, ppem, ppem);
    let base = outlines
        .load(glyph, scale, scratch)
        .map_err(RenderError::Outline)?;
    let Some((colr, range)) = colr_layer_range_from(colr, glyph.0) else {
        return render_loaded(base, ppem, scratch, raster).map(ColorGlyph::Gray);
    };
    let cpal = cpal.unwrap_or_else(|| font.table(cpal::TAG).and_then(|d| Cpal::new(d).ok()));
    let num_glyphs = font.num_glyphs();
    let max_palette = cpal.map_or(0, |table| table.num_palette_entries());
    let records = colr.layer_records().get(range).unwrap_or_default();
    let Some(&first) = records.first() else {
        return render_loaded(base, ppem, scratch, raster).map(ColorGlyph::Gray);
    };
    let first_glyph = u32::from(u16::from_be_bytes([first[0], first[1]]));
    let first_entry = u16::from_be_bytes([first[2], first[3]]);
    if first_glyph >= num_glyphs || (first_entry != FOREGROUND && first_entry >= max_palette) {
        return render_loaded(base, ppem, scratch, raster).map(ColorGlyph::Gray);
    }
    enum ResolvedPalette<'a> {
        Font(&'a [[u8; 4]]),
        Custom(&'a [Color]),
        Empty,
    }
    let palette = match options.palette {
        Palette::Font(index) => cpal.map_or(ResolvedPalette::Empty, |table| {
            let selected = if index < table.num_palettes() {
                index
            } else {
                0
            };
            ResolvedPalette::Font(table.palette(selected))
        }),
        Palette::Custom(colors) => ResolvedPalette::Custom(colors),
    };
    let resolve_color = |entry: u16| -> [u8; 4] {
        if entry == FOREGROUND {
            let c = options.foreground;
            return [c.b, c.g, c.r, c.a];
        }
        match palette {
            ResolvedPalette::Font(entries) => {
                entries.get(usize::from(entry)).copied().unwrap_or([0; 4])
            }
            ResolvedPalette::Custom(entries) => entries
                .get(usize::from(entry))
                .map_or([0; 4], |c| [c.b, c.g, c.r, c.a]),
            ResolvedPalette::Empty => [0; 4],
        }
    };
    for r in records {
        let layer_glyph = u32::from(u16::from_be_bytes([r[0], r[1]]));
        let entry = u16::from_be_bytes([r[2], r[3]]);
        if layer_glyph >= num_glyphs || (entry != FOREGROUND && entry >= max_palette) {
            break;
        }
        let bgra = resolve_color(entry);
        match render_scaled(outlines, GlyphId(layer_glyph), ppem, scale, scratch, raster) {
            Ok(bitmap) => blend_layer(image, &bitmap, bgra),
            Err(_) => {
                image.clear();
                return render_scaled(outlines, glyph, ppem, scale, scratch, raster)
                    .map(ColorGlyph::Gray);
            }
        }
    }
    Ok(ColorGlyph::Color)
}

#[cfg(test)]
mod colr_v0_tests {
    use super::layer_records;
    use sofel_font::read::{ReadError, colr::Colr};

    #[test]
    fn adr0130_i1_i3_iterator_stops_at_the_first_invalid_color() -> Result<(), ReadError> {
        let colr = Colr::new(&[
            0, 0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 14, 0, 3, 0, 1, 0xff, 0xff, 0, 0, 0, 2, 0, 1, 0, 0,
        ])?;
        let layers: alloc::vec::Vec<_> = layer_records(colr, 0..3, 2, 2).collect();
        assert_eq!(layers, [(1, None)]);
        Ok(())
    }
}
