//! Embedded bitmap strike rendering, glyph color dispatch, and text image composition (ADR 0158).

use alloc::vec::Vec;
use core::{cell::RefCell, fmt};

use sofel_bitmap::{PixelMode, bitmap_layout, draw_bitmap_with, match_strike};
use sofel_color::{PaintOptions, color_formats_with, scaled_glyph_extents};
use sofel_font::geom::{Color, CompositeMode, float::sqrtf};
use sofel_font::{Face, FaceError, Font, HbScale, read::GlyphId};
use sofel_outline::{AutoHintCache, HintProperties, OutlineError, Outlines, Scratch};
use sofel_raster::{BgraImage, Bitmap, Rasterizer, RgbaImage, composite_pixel};
use sofel_shape::{
    Feature, GlyphBuffer, Scale, SegmentProperties, ShapePlan, UnicodeBuffer, shape_face,
    shape_with_extents,
};

use crate::{
    ColorGlyph, ColorScratch, FaceImage, FaceRenderError, RenderError, render, render_auto_hinted,
    render_color_with, render_face,
};

/// One rendered glyph or composed string image, either 8-bit grayscale coverage or straight RGBA.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderedImage {
    /// 8-bit grayscale coverage image (0 is background, 255 is full ink).
    Gray(FaceImage),
    /// Straight (unpremultiplied) RGBA image.
    Rgba(RgbaImage),
}

/// Why text rendering failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextImageError {
    /// Layout coordinates, canvas dimensions, or pixel counts overflowed.
    Overflow,
    /// Underlying glyph rendering failed.
    Render(RenderError),
}

impl fmt::Display for TextImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Overflow => f.write_str("text image size overflow"),
            Self::Render(err) => write!(f, "{err}"),
        }
    }
}

impl core::error::Error for TextImageError {}

impl From<RenderError> for TextImageError {
    fn from(value: RenderError) -> Self {
        Self::Render(value)
    }
}

/// Renders an embedded bitmap strike at `ppem` matching FreeType's `FT_Match_Size`.
/// Returns `None` when no strike matches or `glyph` has no bitmap in the matched strike.
pub fn render_bitmap_strike(font: &Font<'_>, glyph: GlyphId, ppem: u16) -> Option<RenderedImage> {
    let mut color = ColorScratch::default();
    let mut out = RenderedImage::Rgba(RgbaImage::default());
    bitmap_strike_into(font, glyph, ppem, &mut color, &mut out)?;
    Some(out)
}

fn empty_face_image() -> FaceImage {
    FaceImage {
        left: 0,
        top: 0,
        width: 0,
        rows: 0,
        pixels: Vec::new(),
    }
}

fn write_unpremultiplied_rgba(
    pixels: &[u8],
    width: u32,
    rows: u32,
    pitch: usize,
    out: &mut Vec<u8>,
) {
    let w = usize::try_from(width).unwrap_or(usize::MAX);
    let h = usize::try_from(rows).unwrap_or(usize::MAX);
    let row_bytes = w.saturating_mul(4).min(pitch);
    let max_rows = if pitch == 0 {
        0
    } else {
        pixels
            .len()
            .checked_div(pitch)
            .map_or(0, |available| h.min(available))
    };
    out.clear();
    out.reserve(max_rows.saturating_mul(row_bytes));
    for y in 0..h {
        let start = y.saturating_mul(pitch);
        let Some(row) = pixels.get(start..start.saturating_add(row_bytes)) else {
            break;
        };
        for &[b, g, r, a] in row.as_chunks::<4>().0.iter().take(w) {
            let un = |c: u8| {
                let v = u32::from(c)
                    .saturating_mul(255)
                    .saturating_add(u32::from(a) / 2)
                    .checked_div(u32::from(a))
                    .unwrap_or(0);
                u8::try_from(v.min(255)).unwrap_or(255)
            };
            out.extend([un(r), un(g), un(b), a]);
        }
    }
}

fn bitmap_strike_into(
    font: &Font<'_>,
    glyph: GlyphId,
    ppem: u16,
    color: &mut ColorScratch,
    out: &mut RenderedImage,
) -> Option<()> {
    let ppem_26_6 = u32::from(ppem).checked_mul(64)?;
    let strike = match_strike(font, ppem_26_6, ppem_26_6)?;
    let layout = bitmap_layout(font, &strike, glyph.0).ok()?;
    let byte_len = layout.len();
    let mut buf = core::mem::take(&mut color.bgra.pixels);
    buf.clear();
    let drawn_res = if buf.try_reserve_exact(byte_len).is_ok() {
        buf.resize(byte_len, 0);
        draw_bitmap_with(
            font,
            &strike,
            glyph.0,
            &mut buf,
            &mut color.png,
            &mut color.decoded,
        )
        .ok()
    } else {
        None
    };
    let Some(drawn) = drawn_res else {
        buf.clear();
        color.bgra.pixels = buf;
        return None;
    };
    let left = i32::from(drawn.metrics.hori_bearing_x);
    let top = i32::from(drawn.metrics.hori_bearing_y);
    let width = u32::from(drawn.width);
    let rows = u32::from(drawn.rows);
    let Ok(pitch) = usize::try_from(drawn.pitch) else {
        buf.clear();
        color.bgra.pixels = buf;
        return None;
    };
    let (bits, scale): (usize, u8) = match drawn.pixel_mode {
        PixelMode::Bgra => {
            if let RenderedImage::Rgba(rgba) = out {
                rgba.left = left;
                rgba.top = top;
                rgba.width = width;
                rgba.rows = rows;
                write_unpremultiplied_rgba(&buf, width, rows, pitch, &mut rgba.pixels);
            } else {
                let mut pixels = Vec::new();
                write_unpremultiplied_rgba(&buf, width, rows, pitch, &mut pixels);
                *out = RenderedImage::Rgba(RgbaImage {
                    left,
                    top,
                    width,
                    rows,
                    pixels,
                });
            }
            buf.clear();
            color.bgra.pixels = buf;
            return Some(());
        }
        PixelMode::Mono => (1, 255),
        PixelMode::Gray2 => (2, 85),
        PixelMode::Gray4 => (4, 17),
        PixelMode::Gray => (8, 1),
        PixelMode::Lcd | PixelMode::LcdV => {
            buf.clear();
            color.bgra.pixels = buf;
            return None;
        }
    };
    let w = usize::from(drawn.width);
    let h = usize::from(drawn.rows);
    let Some(pixel_count) = w.checked_mul(h) else {
        buf.clear();
        color.bgra.pixels = buf;
        return None;
    };
    let mut pixels = match out {
        RenderedImage::Gray(img) => core::mem::take(&mut img.pixels),
        RenderedImage::Rgba(_) => Vec::new(),
    };
    pixels.clear();
    if pixels.try_reserve_exact(pixel_count).is_err() {
        buf.clear();
        color.bgra.pixels = buf;
        return None;
    }
    let mask = u8::try_from((1u16 << bits).saturating_sub(1)).unwrap_or(255);
    for y in 0..h {
        let Some(start) = y.checked_mul(pitch) else {
            buf.clear();
            color.bgra.pixels = buf;
            return None;
        };
        let Some(end) = start.checked_add(pitch) else {
            buf.clear();
            color.bgra.pixels = buf;
            return None;
        };
        let row = buf.get(start..end).unwrap_or_default();
        for x in 0..w {
            let Some(bit) = x.checked_mul(bits) else {
                buf.clear();
                color.bgra.pixels = buf;
                return None;
            };
            let byte = row.get(bit / 8).copied().unwrap_or(0);
            let Some(shift) = 8usize
                .checked_sub(bits)
                .and_then(|s| s.checked_sub(bit % 8))
            else {
                buf.clear();
                color.bgra.pixels = buf;
                return None;
            };
            let v = (byte >> shift) & mask;
            pixels.push(v.wrapping_mul(scale));
        }
    }
    buf.clear();
    color.bgra.pixels = buf;
    *out = RenderedImage::Gray(FaceImage {
        left,
        top,
        width,
        rows,
        pixels,
    });
    Some(())
}

/// Renders one sfnt glyph in color mode (`COLRv1`, `SVG `, `CBDT`, `sbix`, `COLRv0`, or gray fallback).
/// When `allow_bitmap_strike` is true and the instance is at default location, exact `match_strike`
/// bitmaps take priority before `render_color`.
///
/// For repeated calls, prefer [`render_glyph_color_with`] or [`render_glyph_color_into`] with a
/// persistent [`ColorScratch`] so `COLR` checks and pixel buffers are reused.
///
/// # Errors
///
/// Returns [`RenderError`] when outline loading or rasterization fails on non-empty glyphs.
pub fn render_glyph_color(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    scratch: &mut Scratch,
    raster: &mut Rasterizer,
) -> Result<RenderedImage, RenderError> {
    render_glyph_color_with(
        outlines,
        glyph,
        ppem,
        options,
        allow_bitmap_strike,
        scratch,
        &mut ColorScratch::default(),
        raster,
    )
}

/// [`render_glyph_color`] with the caller's color work memory, reused
/// across glyphs (ADR 0165, root ADR 0244). The images and errors are
/// those of [`render_glyph_color`].
///
/// # Errors
///
/// Returns [`RenderError`] when outline loading or rasterization fails on non-empty glyphs.
#[allow(clippy::too_many_arguments)] // render_glyph_color's inputs and the color work memory.
pub fn render_glyph_color_with(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    raster: &mut Rasterizer,
) -> Result<RenderedImage, RenderError> {
    let mut out = RenderedImage::Rgba(RgbaImage::default());
    render_glyph_color_into(
        outlines,
        glyph,
        ppem,
        options,
        allow_bitmap_strike,
        scratch,
        color,
        raster,
        &mut out,
    )?;
    Ok(out)
}

/// [`render_glyph_color_with`] writing into a caller-held
/// [`RenderedImage`] so both `color`'s intermediate [`BgraImage`] and
/// `out`'s pixel buffer are reused across glyphs with zero stale pixels
/// (root ADR 0244).
///
/// # Errors
///
/// Returns [`RenderError`] when outline loading or rasterization fails on non-empty glyphs.
#[allow(clippy::too_many_arguments)] // render_glyph_color_with's inputs and the destination image.
pub fn render_glyph_color_into(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    raster: &mut Rasterizer,
    out: &mut RenderedImage,
) -> Result<(), RenderError> {
    let font = outlines.font();
    if allow_bitmap_strike
        && outlines.instance().location().ft_default()
        && bitmap_strike_into(font, glyph, ppem, color, out).is_some()
    {
        return Ok(());
    }
    let mut image = core::mem::take(&mut color.bgra);
    let rendered = render_color_with(
        outlines, glyph, ppem, options, scratch, color, raster, &mut image,
    );
    let result = match rendered {
        Ok(ColorGlyph::Color) => {
            let pitch = usize::try_from(image.width)
                .unwrap_or(usize::MAX)
                .saturating_mul(4);
            match out {
                RenderedImage::Rgba(rgba) => {
                    rgba.left = image.left;
                    rgba.top = image.top;
                    rgba.width = image.width;
                    rgba.rows = image.rows;
                    write_unpremultiplied_rgba(
                        &image.pixels,
                        image.width,
                        image.rows,
                        pitch,
                        &mut rgba.pixels,
                    );
                }
                RenderedImage::Gray(_) => {
                    *out = RenderedImage::Rgba(image.to_unpremultiplied_rgba());
                }
            }
            Ok(())
        }
        Ok(ColorGlyph::Gray(bitmap)) => {
            copy_bitmap_into(bitmap, out);
            Ok(())
        }
        Err(RenderError::Outline(OutlineError::NoGlyphData))
            if !font.has_outlines()
                && (font.has_bitmaps() || color_formats_with(font, &mut color.paint).0 != 0)
                && glyph.0 < font.num_glyphs() =>
        {
            match out {
                RenderedImage::Gray(img) => {
                    img.left = 0;
                    img.top = 0;
                    img.width = 0;
                    img.rows = 0;
                    img.pixels.clear();
                }
                RenderedImage::Rgba(_) => {
                    *out = RenderedImage::Gray(empty_face_image());
                }
            }
            Ok(())
        }
        Err(err) => Err(err),
    };
    image.clear();
    color.bgra = image;
    result
}

/// Composites rendered grayscale glyph bitmaps placed by `glyphs` into one coverage `FaceImage`.
///
/// # Errors
///
/// Returns [`TextImageError`] when `render` fails, pixel buffers have mismatched lengths, or layout
/// coordinates overflow.
pub fn compose_gray_glyphs(
    glyphs: &GlyphBuffer,
    mut render: impl FnMut(GlyphId) -> Result<FaceImage, TextImageError>,
) -> Result<FaceImage, TextImageError> {
    struct PlacedGray {
        left: i64,
        top: i64,
        width: u32,
        rows: u32,
        pixels: Vec<u8>,
    }

    let mut placed = Vec::new();
    let (mut pen_x, mut pen_y) = (0i64, 0i64);
    let (mut x_min, mut x_max) = (0i64, 0i64);
    let (mut y_min, mut y_max) = (0i64, 0i64);
    let mut has_ink = false;
    for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
        let bitmap = render(GlyphId(info.glyph))?;
        let left = round_26_6(
            pen_x
                .checked_add(i64::from(pos.x_offset))
                .ok_or(TextImageError::Overflow)?,
        )
        .checked_add(i64::from(bitmap.left))
        .ok_or(TextImageError::Overflow)?;
        let top = round_26_6(
            pen_y
                .checked_add(i64::from(pos.y_offset))
                .ok_or(TextImageError::Overflow)?,
        )
        .checked_add(i64::from(bitmap.top))
        .ok_or(TextImageError::Overflow)?;
        if bitmap.width != 0 && bitmap.rows != 0 {
            let right = left
                .checked_add(i64::from(bitmap.width))
                .ok_or(TextImageError::Overflow)?;
            let bottom = top
                .checked_sub(i64::from(bitmap.rows))
                .ok_or(TextImageError::Overflow)?;
            x_min = x_min.min(left);
            x_max = x_max.max(right);
            if has_ink {
                y_min = y_min.min(bottom);
                y_max = y_max.max(top);
            } else {
                y_min = bottom;
                y_max = top;
            }
            has_ink = true;
            placed.push(PlacedGray {
                left,
                top,
                width: bitmap.width,
                rows: bitmap.rows,
                pixels: bitmap.pixels,
            });
        }
        pen_x = pen_x
            .checked_add(i64::from(pos.x_advance))
            .ok_or(TextImageError::Overflow)?;
        pen_y = pen_y
            .checked_add(i64::from(pos.y_advance))
            .ok_or(TextImageError::Overflow)?;
    }
    x_min = x_min.min(pen_x.div_euclid(64));
    x_max = x_max.max(ceil_26_6(pen_x));
    let width_u32 = u32::try_from(
        x_max
            .checked_sub(x_min)
            .ok_or(TextImageError::Overflow)?
            .max(1),
    )
    .map_err(|_| TextImageError::Overflow)?;
    let rows_u32 = if has_ink {
        u32::try_from(
            y_max
                .checked_sub(y_min)
                .ok_or(TextImageError::Overflow)?
                .max(1),
        )
        .map_err(|_| TextImageError::Overflow)?
    } else {
        1
    };
    let width = usize::try_from(width_u32).map_err(|_| TextImageError::Overflow)?;
    let height = usize::try_from(rows_u32).map_err(|_| TextImageError::Overflow)?;
    let canvas_left = i32::try_from(x_min).map_err(|_| TextImageError::Overflow)?;
    let canvas_top = if has_ink {
        i32::try_from(y_max).map_err(|_| TextImageError::Overflow)?
    } else {
        0
    };
    let count = width.checked_mul(height).ok_or(TextImageError::Overflow)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(count)
        .map_err(|_| TextImageError::Overflow)?;
    pixels.resize(count, 0);
    for bitmap in placed {
        let start_x = usize::try_from(
            bitmap
                .left
                .checked_sub(x_min)
                .ok_or(TextImageError::Overflow)?,
        )
        .map_err(|_| TextImageError::Overflow)?;
        let start_y = usize::try_from(
            y_max
                .checked_sub(bitmap.top)
                .ok_or(TextImageError::Overflow)?,
        )
        .map_err(|_| TextImageError::Overflow)?;
        let bw = usize::try_from(bitmap.width).map_err(|_| TextImageError::Overflow)?;
        let bh = usize::try_from(bitmap.rows).map_err(|_| TextImageError::Overflow)?;
        let expected = bw.checked_mul(bh).ok_or(TextImageError::Overflow)?;
        if bitmap.pixels.len() != expected {
            return Err(TextImageError::Render(RenderError::Outline(
                OutlineError::InvalidOutline,
            )));
        }
        for (row, src) in bitmap.pixels.chunks_exact(bw).enumerate() {
            let dst_row = start_y
                .checked_add(row)
                .and_then(|v| v.checked_mul(width))
                .and_then(|v| v.checked_add(start_x))
                .ok_or(TextImageError::Overflow)?;
            let end = dst_row.checked_add(bw).ok_or(TextImageError::Overflow)?;
            let dst = pixels
                .get_mut(dst_row..end)
                .ok_or(TextImageError::Overflow)?;
            for (pixel, cover) in dst.iter_mut().zip(src) {
                *pixel = blend_gray(*pixel, *cover);
            }
        }
    }
    Ok(FaceImage {
        left: canvas_left,
        top: canvas_top,
        width: width_u32,
        rows: rows_u32,
        pixels,
    })
}

/// Shapes one line on an sfnt outline instance and composites a grayscale coverage image.
///
/// For repeated calls with the same font, properties, and features, prefer
/// [`render_text_gray_sfnt_with`] to reuse a [`ShapePlan`], [`Scratch`],
/// and [`Rasterizer`].
///
/// # Errors
///
/// Returns [`TextImageError`] when glyph rendering fails or layout coordinates overflow.
pub fn render_text_gray_sfnt(
    outlines: &Outlines<'_, '_, '_>,
    ppem: u16,
    text: &str,
    features: &[Feature],
    props: Option<SegmentProperties>,
) -> Result<FaceImage, TextImageError> {
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    let resolved = props.unwrap_or_default().guess(&input, None);
    let plan = ShapePlan::new(outlines.instance(), resolved, features);
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    render_text_gray_sfnt_buffer(
        outlines,
        &plan,
        ppem,
        input,
        &mut scratch,
        &mut raster,
        GrayHint::None,
    )
}

/// [`render_text_gray_sfnt`] reusing a caller-built [`ShapePlan`], outline
/// [`Scratch`], and [`Rasterizer`] (root ADR 0244).
///
/// # Errors
///
/// Returns [`TextImageError`] when glyph rendering fails or layout coordinates overflow.
pub fn render_text_gray_sfnt_with(
    outlines: &Outlines<'_, '_, '_>,
    plan: &ShapePlan<'_>,
    ppem: u16,
    text: &str,
    scratch: &mut Scratch,
    raster: &mut Rasterizer,
) -> Result<FaceImage, TextImageError> {
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    render_text_gray_sfnt_buffer(outlines, plan, ppem, input, scratch, raster, GrayHint::None)
}

fn validate_hint_properties(properties: &HintProperties) -> Result<(), TextImageError> {
    let invalid =
        || TextImageError::Render(RenderError::Outline(OutlineError::InvalidHintProperties));
    properties.validate().map_err(|_| invalid())?;
    if let Some(script) = properties.fallback_script
        && AutoHintCache::default_style_for_script(script).is_none()
    {
        return Err(invalid());
    }
    Ok(())
}

/// Shapes one line on an sfnt outline instance and composites a grayscale
/// coverage image using automatic hinting, constructing one [`AutoHintCache`]
/// and sharing it across all glyphs in `text` (root ADR 0250).
///
/// For repeated lines with the same font, properties, and features, prefer
/// [`render_text_gray_sfnt_auto_hinted_with`] to reuse a [`ShapePlan`],
/// [`AutoHintCache`], [`Scratch`], and [`Rasterizer`].
///
/// # Errors
///
/// Returns [`TextImageError`] when `properties` is invalid, hinting or
/// rendering fails, or layout coordinates overflow.
pub fn render_text_gray_sfnt_auto_hinted(
    outlines: &Outlines<'_, '_, '_>,
    ppem: u16,
    text: &str,
    features: &[Feature],
    props: Option<SegmentProperties>,
    properties: &HintProperties,
) -> Result<FaceImage, TextImageError> {
    validate_hint_properties(properties)?;
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    let resolved = props.unwrap_or_default().guess(&input, None);
    let plan = ShapePlan::new(outlines.instance(), resolved, features);
    let mut cache = None;
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    render_text_gray_sfnt_buffer(
        outlines,
        &plan,
        ppem,
        input,
        &mut scratch,
        &mut raster,
        GrayHint::AutoOnDemand {
            cache: &mut cache,
            properties,
        },
    )
}

/// [`render_text_gray_sfnt_auto_hinted`] reusing a caller-built [`ShapePlan`],
/// [`AutoHintCache`], outline [`Scratch`], and [`Rasterizer`] (root ADR 0244,
/// root ADR 0250).
///
/// # Errors
///
/// Returns [`TextImageError`] when `properties` is invalid, hinting or
/// rendering fails, or layout coordinates overflow.
#[allow(clippy::too_many_arguments)] // render_text_gray_sfnt_with inputs plus AutoHintCache and HintProperties.
pub fn render_text_gray_sfnt_auto_hinted_with(
    outlines: &Outlines<'_, '_, '_>,
    plan: &ShapePlan<'_>,
    ppem: u16,
    text: &str,
    cache: &mut AutoHintCache,
    properties: &HintProperties,
    scratch: &mut Scratch,
    raster: &mut Rasterizer,
) -> Result<FaceImage, TextImageError> {
    validate_hint_properties(properties)?;
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    render_text_gray_sfnt_buffer(
        outlines,
        plan,
        ppem,
        input,
        scratch,
        raster,
        GrayHint::Auto { cache, properties },
    )
}

enum GrayHint<'a> {
    None,
    Auto {
        cache: &'a mut AutoHintCache,
        properties: &'a HintProperties,
    },
    AutoOnDemand {
        cache: &'a mut Option<AutoHintCache>,
        properties: &'a HintProperties,
    },
}

fn render_text_gray_sfnt_buffer(
    outlines: &Outlines<'_, '_, '_>,
    plan: &ShapePlan<'_>,
    ppem: u16,
    input: UnicodeBuffer,
    scratch: &mut Scratch,
    raster: &mut Rasterizer,
    mut hint: GrayHint<'_>,
) -> Result<FaceImage, TextImageError> {
    let instance = outlines.instance();
    let font = outlines.font();
    let scale_value = i32::from(ppem).saturating_mul(64);
    let scale = Scale::new(
        HbScale::for_font(font, scale_value, scale_value),
        u32::from(ppem),
        u32::from(ppem),
    );
    let glyphs = shape_with_extents(instance, &scale, plan, input, &|g| {
        instance
            .glyf_extents(g)
            .or_else(|| outlines.glyph_extents(g))
    });
    compose_gray_glyphs(&glyphs, |glyph| {
        let bitmap = match &mut hint {
            GrayHint::None => render(outlines, glyph, ppem, scratch, raster)?,
            GrayHint::Auto { cache, properties } => {
                render_auto_hinted(outlines, glyph, ppem, cache, properties, scratch, raster)?
            }
            GrayHint::AutoOnDemand { cache, properties } => {
                let shared = match cache {
                    Some(existing) => existing,
                    None => cache.insert(
                        AutoHintCache::new_with_properties(outlines, properties).map_err(|_| {
                            TextImageError::Render(RenderError::Outline(
                                OutlineError::InvalidHintProperties,
                            ))
                        })?,
                    ),
                };
                render_auto_hinted(outlines, glyph, ppem, shared, properties, scratch, raster)?
            }
        };
        copy_bitmap(bitmap).map_err(TextImageError::from)
    })
}

/// Shapes one line on a common [`Face`] and composites a grayscale coverage image.
///
/// # Errors
///
/// Returns [`TextImageError`] when shaping or rendering fails, or layout coordinates overflow.
pub fn render_text_gray_face(
    face: Face<'_>,
    ppem: u16,
    strike: Option<u32>,
    text: &str,
    features: &[Feature],
    props: Option<SegmentProperties>,
) -> Result<FaceImage, TextImageError> {
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    let resolved = props.unwrap_or_default().guess(&input, None);
    let glyphs =
        shape_face(face, ppem, strike, resolved, features, input).map_err(map_face_error)?;
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    compose_gray_glyphs(&glyphs, |glyph| {
        let image = if let Face::Type42(type42) = face {
            let embedded = type42
                .embedded_glyph(glyph)
                .ok_or_else(|| map_face_error(FaceError::InvalidGlyph))?;
            let inner = type42.inner_font();
            let common = Face::Sfnt(&inner);
            let bitmap_strike = (0..common.strike_count()).find(|&index| {
                common.strike(index).is_some_and(|(x, y)| {
                    let ppem = u32::from(ppem);
                    (x.saturating_add(32) / 64, y.saturating_add(32) / 64) == (ppem, ppem)
                })
            });
            render_face(
                common,
                embedded,
                ppem,
                bitmap_strike,
                &mut scratch,
                &mut raster,
            )
        } else {
            render_face(face, glyph, ppem, strike, &mut scratch, &mut raster)
        };
        image.map_err(map_face_render_error)
    })
}

/// Composites rendered glyphs (`Gray` tinted by `foreground`, or `Rgba`, or empty glyph) placed by
/// `glyphs` using premultiplied Porter-Duff `SrcOver`, and returns straight RGBA pixels.
///
/// # Errors
///
/// Returns [`TextImageError`] when `render` fails, pixel buffers have mismatched lengths, or layout
/// coordinates overflow.
pub fn compose_color_glyphs(
    glyphs: &GlyphBuffer,
    foreground: Color,
    mut render: impl FnMut(GlyphId) -> Result<RenderedImage, TextImageError>,
) -> Result<RgbaImage, TextImageError> {
    struct PlacedColor {
        left: i64,
        top: i64,
        image: RenderedImage,
    }

    let mut placed = Vec::new();
    let (mut pen_x, mut pen_y) = (0i64, 0i64);
    let (mut x_min, mut x_max) = (0i64, 0i64);
    let (mut y_min, mut y_max) = (0i64, 0i64);
    let mut has_ink = false;
    for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
        let image = render(GlyphId(info.glyph))?;
        let (img_left, img_top, img_width, img_rows) = match &image {
            RenderedImage::Gray(img) => (img.left, img.top, img.width, img.rows),
            RenderedImage::Rgba(img) => (img.left, img.top, img.width, img.rows),
        };
        let left = round_26_6(
            pen_x
                .checked_add(i64::from(pos.x_offset))
                .ok_or(TextImageError::Overflow)?,
        )
        .checked_add(i64::from(img_left))
        .ok_or(TextImageError::Overflow)?;
        let top = round_26_6(
            pen_y
                .checked_add(i64::from(pos.y_offset))
                .ok_or(TextImageError::Overflow)?,
        )
        .checked_add(i64::from(img_top))
        .ok_or(TextImageError::Overflow)?;
        if img_width != 0 && img_rows != 0 {
            let right = left
                .checked_add(i64::from(img_width))
                .ok_or(TextImageError::Overflow)?;
            let bottom = top
                .checked_sub(i64::from(img_rows))
                .ok_or(TextImageError::Overflow)?;
            x_min = x_min.min(left);
            x_max = x_max.max(right);
            if has_ink {
                y_min = y_min.min(bottom);
                y_max = y_max.max(top);
            } else {
                y_min = bottom;
                y_max = top;
            }
            has_ink = true;
            placed.push(PlacedColor { left, top, image });
        }
        pen_x = pen_x
            .checked_add(i64::from(pos.x_advance))
            .ok_or(TextImageError::Overflow)?;
        pen_y = pen_y
            .checked_add(i64::from(pos.y_advance))
            .ok_or(TextImageError::Overflow)?;
    }
    x_min = x_min.min(pen_x.div_euclid(64));
    x_max = x_max.max(ceil_26_6(pen_x));
    let width_u32 = u32::try_from(
        x_max
            .checked_sub(x_min)
            .ok_or(TextImageError::Overflow)?
            .max(1),
    )
    .map_err(|_| TextImageError::Overflow)?;
    let rows_u32 = if has_ink {
        u32::try_from(
            y_max
                .checked_sub(y_min)
                .ok_or(TextImageError::Overflow)?
                .max(1),
        )
        .map_err(|_| TextImageError::Overflow)?
    } else {
        1
    };
    let width = usize::try_from(width_u32).map_err(|_| TextImageError::Overflow)?;
    let height = usize::try_from(rows_u32).map_err(|_| TextImageError::Overflow)?;
    let canvas_left = i32::try_from(x_min).map_err(|_| TextImageError::Overflow)?;
    let canvas_top = if has_ink {
        i32::try_from(y_max).map_err(|_| TextImageError::Overflow)?
    } else {
        0
    };
    let pitch = width.checked_mul(4).ok_or(TextImageError::Overflow)?;
    let count = pitch.checked_mul(height).ok_or(TextImageError::Overflow)?;
    let mut canvas = Vec::new();
    canvas
        .try_reserve_exact(count)
        .map_err(|_| TextImageError::Overflow)?;
    canvas.resize(count, 0);

    for item in placed {
        let start_x = usize::try_from(
            item.left
                .checked_sub(x_min)
                .ok_or(TextImageError::Overflow)?,
        )
        .map_err(|_| TextImageError::Overflow)?;
        let start_y = usize::try_from(
            y_max
                .checked_sub(item.top)
                .ok_or(TextImageError::Overflow)?,
        )
        .map_err(|_| TextImageError::Overflow)?;
        match item.image {
            RenderedImage::Gray(img) => {
                let bw = usize::try_from(img.width).map_err(|_| TextImageError::Overflow)?;
                let bh = usize::try_from(img.rows).map_err(|_| TextImageError::Overflow)?;
                let expected = bw.checked_mul(bh).ok_or(TextImageError::Overflow)?;
                if img.pixels.len() != expected {
                    return Err(TextImageError::Render(RenderError::Outline(
                        OutlineError::InvalidOutline,
                    )));
                }
                let src_row_bytes = bw.checked_mul(4).ok_or(TextImageError::Overflow)?;
                let start_col = start_x.checked_mul(4).ok_or(TextImageError::Overflow)?;
                for (row, src_row) in img.pixels.chunks_exact(bw).enumerate() {
                    let dst_start = start_y
                        .checked_add(row)
                        .and_then(|y| y.checked_mul(pitch))
                        .and_then(|base| base.checked_add(start_col))
                        .ok_or(TextImageError::Overflow)?;
                    let dst_end = dst_start
                        .checked_add(src_row_bytes)
                        .ok_or(TextImageError::Overflow)?;
                    let dst_row = canvas
                        .get_mut(dst_start..dst_end)
                        .ok_or(TextImageError::Overflow)?;
                    for (dst_px, &cov) in dst_row.as_chunks_mut::<4>().0.iter_mut().zip(src_row) {
                        if cov == 0 || foreground.a == 0 {
                            continue;
                        }
                        let eff_a = mul_255(foreground.a, cov);
                        let src_bgra = [
                            mul_255(foreground.b, eff_a),
                            mul_255(foreground.g, eff_a),
                            mul_255(foreground.r, eff_a),
                            eff_a,
                        ];
                        *dst_px = composite_pixel(src_bgra, *dst_px, CompositeMode::SrcOver, sqrtf);
                    }
                }
            }
            RenderedImage::Rgba(img) => {
                let bw = usize::try_from(img.width).map_err(|_| TextImageError::Overflow)?;
                let bh = usize::try_from(img.rows).map_err(|_| TextImageError::Overflow)?;
                let src_row_bytes = bw.checked_mul(4).ok_or(TextImageError::Overflow)?;
                let expected = src_row_bytes
                    .checked_mul(bh)
                    .ok_or(TextImageError::Overflow)?;
                if img.pixels.len() != expected {
                    return Err(TextImageError::Render(RenderError::Outline(
                        OutlineError::InvalidOutline,
                    )));
                }
                let start_col = start_x.checked_mul(4).ok_or(TextImageError::Overflow)?;
                for (row, src_row) in img.pixels.chunks_exact(src_row_bytes).enumerate() {
                    let dst_start = start_y
                        .checked_add(row)
                        .and_then(|y| y.checked_mul(pitch))
                        .and_then(|base| base.checked_add(start_col))
                        .ok_or(TextImageError::Overflow)?;
                    let dst_end = dst_start
                        .checked_add(src_row_bytes)
                        .ok_or(TextImageError::Overflow)?;
                    let dst_row = canvas
                        .get_mut(dst_start..dst_end)
                        .ok_or(TextImageError::Overflow)?;
                    for (dst_px, &[r, g, b, a]) in dst_row
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(src_row.as_chunks::<4>().0)
                    {
                        if a == 0 {
                            continue;
                        }
                        let src_bgra = [mul_255(b, a), mul_255(g, a), mul_255(r, a), a];
                        *dst_px = composite_pixel(src_bgra, *dst_px, CompositeMode::SrcOver, sqrtf);
                    }
                }
            }
        }
    }

    Ok(BgraImage {
        left: canvas_left,
        top: canvas_top,
        width: width_u32,
        rows: rows_u32,
        pixels: canvas,
    }
    .to_unpremultiplied_rgba())
}

/// Shapes one line (including emoji ZWJ, skin-tone, flag, and keycap sequences) and composites
/// one straight RGBA image.
///
/// For repeated calls with the same font, properties, and features, prefer
/// [`render_text_color_with`] to reuse a [`ShapePlan`], [`Scratch`],
/// [`ColorScratch`], and [`Rasterizer`].
///
/// # Errors
///
/// Returns [`TextImageError`] when glyph rendering fails or layout coordinates overflow.
pub fn render_text_color(
    outlines: &Outlines<'_, '_, '_>,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    text: &str,
    features: &[Feature],
    props: Option<SegmentProperties>,
) -> Result<RgbaImage, TextImageError> {
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    let resolved = props.unwrap_or_default().guess(&input, None);
    let plan = ShapePlan::new(outlines.instance(), resolved, features);
    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();
    render_text_color_buffer(
        outlines,
        &plan,
        ppem,
        options,
        allow_bitmap_strike,
        input,
        &mut scratch,
        &mut color,
        &mut raster,
    )
}

/// [`render_text_color`] reusing a caller-built [`ShapePlan`], outline
/// [`Scratch`], [`ColorScratch`] (including recycled [`BgraImage`] pixel
/// buffers), and [`Rasterizer`] (root ADR 0244).
///
/// # Errors
///
/// Returns [`TextImageError`] when glyph rendering fails or layout coordinates overflow.
#[allow(clippy::too_many_arguments)] // render_text_color's inputs plus caller-reused work areas.
pub fn render_text_color_with(
    outlines: &Outlines<'_, '_, '_>,
    plan: &ShapePlan<'_>,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    text: &str,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    raster: &mut Rasterizer,
) -> Result<RgbaImage, TextImageError> {
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    render_text_color_buffer(
        outlines,
        plan,
        ppem,
        options,
        allow_bitmap_strike,
        input,
        scratch,
        color,
        raster,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_text_color_buffer(
    outlines: &Outlines<'_, '_, '_>,
    plan: &ShapePlan<'_>,
    ppem: u16,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    input: UnicodeBuffer,
    scratch: &mut Scratch,
    color: &mut ColorScratch,
    raster: &mut Rasterizer,
) -> Result<RgbaImage, TextImageError> {
    let instance = outlines.instance();
    let font = outlines.font();
    let scale_value = i32::from(ppem).saturating_mul(64);
    let scale = Scale::new(
        HbScale::for_font(font, scale_value, scale_value),
        u32::from(ppem),
        u32::from(ppem),
    );
    let unscaled = HbScale::unscaled(font);
    let glyphs = {
        let color_cell = RefCell::new(&mut *color);
        shape_with_extents(instance, &scale, plan, input, &|g| {
            instance
                .glyf_extents(g)
                .or_else(|| {
                    let mut cs = color_cell.borrow_mut();
                    scaled_glyph_extents(outlines, g.0, &unscaled, &mut cs.paint)
                })
                .or_else(|| outlines.glyph_extents(g))
        })
    };
    compose_color_glyphs(&glyphs, options.foreground, |glyph| {
        render_glyph_color_with(
            outlines,
            glyph,
            ppem,
            options,
            allow_bitmap_strike,
            scratch,
            color,
            raster,
        )
        .map_err(TextImageError::from)
    })
}

fn copy_bitmap_into(bitmap: Bitmap<'_>, out: &mut RenderedImage) {
    if let RenderedImage::Gray(img) = out {
        img.left = bitmap.left;
        img.top = bitmap.top;
        img.width = bitmap.width;
        img.rows = bitmap.rows;
        img.pixels.clear();
        let _ = img.pixels.try_reserve_exact(bitmap.pixels.len());
        img.pixels.extend_from_slice(bitmap.pixels);
    } else if let Ok(face) = copy_bitmap(bitmap) {
        *out = RenderedImage::Gray(face);
    }
}

fn copy_bitmap(bitmap: Bitmap<'_>) -> Result<FaceImage, RenderError> {
    let mut pixels = Vec::new();
    if pixels.try_reserve_exact(bitmap.pixels.len()).is_ok() {
        pixels.extend_from_slice(bitmap.pixels);
        Ok(FaceImage {
            left: bitmap.left,
            top: bitmap.top,
            width: bitmap.width,
            rows: bitmap.rows,
            pixels,
        })
    } else {
        Ok(FaceImage::from(bitmap))
    }
}

fn map_face_error(err: FaceError) -> TextImageError {
    match err {
        FaceError::Overflow => TextImageError::Overflow,
        FaceError::InvalidGlyph => {
            TextImageError::Render(RenderError::Outline(OutlineError::InvalidGlyphIndex))
        }
        FaceError::Invalid
        | FaceError::IndexOutOfRange
        | FaceError::InvalidStrike
        | FaceError::InvalidSize
        | FaceError::Unsupported => {
            TextImageError::Render(RenderError::Outline(OutlineError::InvalidOutline))
        }
    }
}

fn map_face_render_error(err: FaceRenderError) -> TextImageError {
    match err {
        FaceRenderError::Face(e) => map_face_error(e),
        FaceRenderError::Render(e) => TextImageError::Render(e),
        FaceRenderError::Bitmap => {
            TextImageError::Render(RenderError::Outline(OutlineError::InvalidOutline))
        }
    }
}

fn round_26_6(value: i64) -> i64 {
    value.saturating_add(32).div_euclid(64)
}

fn ceil_26_6(value: i64) -> i64 {
    value.saturating_add(63).div_euclid(64)
}

fn blend_gray(dst: u8, src: u8) -> u8 {
    let d = u16::from(dst);
    let s = u16::from(src);
    let remain = 255u16.saturating_sub(s);
    let under = d.saturating_mul(remain).saturating_add(127) / 255;
    u8::try_from(s.saturating_add(under)).unwrap_or(255)
}

fn mul_255(c: u8, a: u8) -> u8 {
    let v = u32::from(c)
        .saturating_mul(u32::from(a))
        .saturating_add(127)
        / 255;
    u8::try_from(v.min(255)).unwrap_or(255)
}

#[cfg(test)]
mod tests {
    use super::{blend_gray, round_26_6};

    #[test]
    fn adr0071_i5_rounds_half_toward_positive() {
        assert_eq!(round_26_6(31), 0);
        assert_eq!(round_26_6(32), 1);
        assert_eq!(round_26_6(-32), 0);
        assert_eq!(round_26_6(-33), -1);
    }

    #[test]
    fn adr0071_i5_source_over_coverage() {
        assert_eq!(blend_gray(0, 0), 0);
        assert_eq!(blend_gray(0, 255), 255);
        assert_eq!(blend_gray(255, 128), 255);
        assert_eq!(blend_gray(128, 128), 192);
    }
}
