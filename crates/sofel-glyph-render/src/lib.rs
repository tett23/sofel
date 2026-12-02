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
use core::fmt;

use sofel_color::{PaintOptions, Palette};
use sofel_font::geom::Color;
use sofel_font::read::GlyphId;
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

pub use face::{FaceImage, FaceRenderError, draw_face_outline, render_face};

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
    let font = outlines.font();
    let info = outlines
        .load(glyph, Scale::pixels(font, ppem, ppem), scratch)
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
    sofel_outline::draw_cid(
        face,
        cid,
        scale,
        &mut FnPen(|command| {
            shift_command(command, shift).apply(raster);
        }),
    )
    .map_err(RenderError::Outline)?;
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
    raster.clear();
    let multiplier = if info.overlap { 4 } else { 1 };
    scratch
        .decompose(b.shift(), multiplier, raster)
        .map_err(RenderError::Outline)?;
    let options = RenderOptions {
        fill: FillRule::NonZero,
        overlap: info.overlap,
        ppem: Some((ppem, ppem)),
    };
    raster
        .render_placed(b, options)
        .map_err(RenderError::Raster)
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

/// The usable prefix of `glyph`'s COLR version 0 layer records.
/// A range extending past the layer array is rejected as a whole;
/// invalid glyph or palette indices end the prefix. `None` is the
/// foreground color.
pub fn color_layers(font: &sofel_font::Font<'_>, glyph: u32) -> Vec<(u32, Option<u16>)> {
    use sofel_font::read::colr::{Colr, FOREGROUND, TAG};
    let Some(colr) = font.table(TAG).and_then(|data| Colr::new(data).ok()) else {
        return Vec::new();
    };
    let Some(base) = colr.find_base_glyph(glyph) else {
        return Vec::new();
    };
    let start = usize::from(base.first_layer);
    let Some(end) = start.checked_add(usize::from(base.num_layers)) else {
        return Vec::new();
    };
    if end > colr.num_layers() {
        return Vec::new();
    }
    let max_palette = sofel_color::palette_entry_count(font);
    (start..end)
        .map_while(|index| {
            let (layer_glyph, entry) = colr.layer(index)?;
            (u32::from(layer_glyph) < font.num_glyphs()
                && (entry == FOREGROUND || entry < max_palette))
                .then_some((
                    u32::from(layer_glyph),
                    (entry != FOREGROUND).then_some(entry),
                ))
        })
        .collect()
}

/// Renders a color glyph using its COLRv1 paint, SVG image or COLRv0 layers,
/// with the glyph's own gray outline as the fallback.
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
    let font = outlines.font();
    image.clear();
    if let Some(color) = crate::colr_raster::render(outlines, glyph, ppem, options, scratch) {
        *image = color;
        return Ok(ColorGlyph::Color);
    }
    if sofel_color::glyph_color_format(font, glyph.0) == Some(sofel_color::ColorFormat::Svg) {
        let mut painter = SvgImagePainter::new(glyph.0, ppem, font.units_per_em(), raster, image);
        painter.set_foreground(options.foreground);
        let mut color_scratch = sofel_color::Scratch::default();
        if sofel_color::paint(font, glyph.0, options, &mut color_scratch, &mut painter)
            == sofel_color::Painted::Svg
            && image.width > 0
            && image.rows > 0
        {
            return Ok(ColorGlyph::Color);
        }
        image.clear();
    }
    render_colr_v0(outlines, glyph, ppem, options, scratch, raster, image)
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
    image.clear();
    outlines
        .load(glyph, Scale::pixels(outlines.font(), ppem, ppem), scratch)
        .map_err(RenderError::Outline)?;
    let font = outlines.font();
    let layers = color_layers(font, glyph.0);
    if layers.is_empty() {
        return render(outlines, glyph, ppem, scratch, raster).map(ColorGlyph::Gray);
    }
    let palette: Vec<Color> = match options.palette {
        Palette::Font(index) => {
            let selected = if index < sofel_color::palette_count(font) {
                index
            } else {
                0
            };
            sofel_color::palette_colors(font, selected).collect()
        }
        Palette::Custom(colors) => colors.to_vec(),
    };
    for (layer_glyph, entry) in layers {
        let color = match entry {
            None => options.foreground,
            Some(index) => palette
                .get(usize::from(index))
                .copied()
                .unwrap_or(Color::new(0, 0, 0, 0)),
        };
        match render(outlines, GlyphId(layer_glyph), ppem, scratch, raster) {
            Ok(bitmap) => blend_layer(image, &bitmap, [color.b, color.g, color.r, color.a]),
            Err(_) => {
                image.clear();
                return render(outlines, glyph, ppem, scratch, raster).map(ColorGlyph::Gray);
            }
        }
    }
    Ok(ColorGlyph::Color)
}
