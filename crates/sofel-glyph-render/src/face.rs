//! Shared gray rendering for common faces (root ADR 0100).

use alloc::vec::Vec;

use sofel_bitmap::{PixelMode, bitmap_layout, draw_bitmap, strikes};
use sofel_font::{Face, FaceError, read::GlyphId};
use sofel_geom::{Command, Fixed, Pen, Point, div_fix, mul_fix};
use sofel_outline::{CBox, OutlineError, OutlineInfo, Outlines, Scale, Scratch};
use sofel_raster::{Bitmap, Rasterizer};

use crate::{RenderError, render, render_bare_cff, render_cid, render_pfr, render_type1};

/// An owned 8-bit coverage image from an outline or fixed strike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceImage {
    /// Horizontal bearing in pixels.
    pub left: i32,
    /// Vertical top bearing in pixels.
    pub top: i32,
    /// Number of pixel columns.
    pub width: u32,
    /// Number of pixel rows.
    pub rows: u32,
    /// Row-major coverage values, zero for background and 255 for full ink.
    pub pixels: Vec<u8>,
}

impl From<Bitmap<'_>> for FaceImage {
    fn from(value: Bitmap<'_>) -> Self {
        Self {
            left: value.left,
            top: value.top,
            width: value.width,
            rows: value.rows,
            pixels: value.pixels.to_vec(),
        }
    }
}

/// Why a common face could not produce an image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceRenderError {
    /// Invalid size, glyph or strike.
    Face(FaceError),
    /// Outline or raster failure.
    Render(RenderError),
    /// A selected bitmap could not be decoded.
    Bitmap,
}

impl From<FaceError> for FaceRenderError {
    fn from(value: FaceError) -> Self {
        Self::Face(value)
    }
}

impl From<RenderError> for FaceRenderError {
    fn from(value: RenderError) -> Self {
        Self::Render(value)
    }
}

/// Renders a glyph through the common outline or exact fixed-strike path.
pub fn render_face(
    face: Face<'_>,
    glyph: GlyphId,
    ppem: u16,
    strike: Option<u32>,
    scratch: &mut Scratch,
    raster: &mut Rasterizer,
) -> Result<FaceImage, FaceRenderError> {
    face.h_advance(glyph, ppem, strike)?;
    match face {
        Face::Sfnt(font) => {
            if let Some(index) = bitmap_strike(face, ppem, strike, font.has_outlines())
                && let Some(image) = sfnt_bitmap(font, glyph, index)?
            {
                return Ok(image);
            }
            if !font.has_outlines() {
                return Ok(FaceImage {
                    left: 0,
                    top: 0,
                    width: 0,
                    rows: 0,
                    pixels: Vec::new(),
                });
            }
            let outlines = Outlines::new(font.default_instance());
            Ok(render(&outlines, glyph, ppem, scratch, raster)?.into())
        }
        Face::BareCff(font) => Ok(render_bare_cff(font, glyph, ppem, scratch, raster)?.into()),
        Face::Type1(font) => Ok(render_type1(
            font,
            usize::try_from(glyph.0).map_err(|_| FaceError::Overflow)?,
            ppem,
            raster,
        )?
        .into()),
        Face::Cid(font) => Ok(render_cid(
            font,
            usize::try_from(glyph.0).map_err(|_| FaceError::Overflow)?,
            ppem,
            raster,
        )?
        .into()),
        Face::Type42(font) => {
            let embedded = font.embedded_glyph(glyph).ok_or(FaceError::InvalidGlyph)?;
            let inner = font.inner_font();
            if !inner.has_outlines() {
                return Ok(FaceImage {
                    left: 0,
                    top: 0,
                    width: 0,
                    rows: 0,
                    pixels: Vec::new(),
                });
            }
            let outlines = Outlines::new(inner.default_instance());
            Ok(render(&outlines, embedded, ppem, scratch, raster)?.into())
        }
        Face::Pfr(font) => {
            let bitmap_only = !font.inner().has_outlines();
            let strike = strike.or_else(|| {
                bitmap_only
                    .then(|| {
                        (0..font.strike_count()).find(|&index| {
                            font.strike(index).is_some_and(|(x, y)| {
                                let ppem = u32::from(ppem);
                                (x.saturating_add(32) / 64, y.saturating_add(32) / 64)
                                    == (ppem, ppem)
                            })
                        })
                    })
                    .flatten()
            });
            if let Some(index) = strike {
                let (x, y) = font.strike(index).ok_or(FaceError::InvalidStrike)?;
                let bitmap = sofel_bitmap::pfr_bitmap(
                    font,
                    glyph,
                    u16::try_from(x.saturating_add(32) / 64).map_err(|_| FaceError::Overflow)?,
                    u16::try_from(y.saturating_add(32) / 64).map_err(|_| FaceError::Overflow)?,
                )
                .map_err(|_| FaceRenderError::Bitmap)?;
                if let Some(bitmap) = bitmap {
                    return unpack_bitmap(
                        bitmap.left,
                        bitmap.top,
                        bitmap.width,
                        bitmap.height,
                        1,
                        &bitmap.pixels,
                    );
                }
            }
            Ok(render_pfr(font, glyph, ppem, raster)?.into())
        }
        Face::Bitmap(font) => {
            let bitmap = font.glyph(glyph).ok_or(FaceError::InvalidGlyph)?;
            unpack_bitmap(
                i32::from(bitmap.left),
                i32::from(bitmap.top),
                bitmap.width,
                bitmap.height,
                font.bits_per_pixel(),
                &bitmap.bitmap,
            )
        }
    }
}

/// Draw an unhinted outline of `glyph` at `ppem` in signed 26.6 pixels
/// (root ADR 0100).
///
/// The outline is the one FreeType loads with `FT_LOAD_NO_HINTING |
/// FT_LOAD_NO_BITMAP` after `FT_Set_Pixel_Sizes(face, 0, ppem)`, scaled by
/// each format's existing conversion. Fixed-only faces fail with
/// [`OutlineError::NoGlyphData`], as an sfnt without outlines does; an
/// invalid glyph or size fails like [`Face::h_advance`].
pub fn draw_face_outline(
    face: Face<'_>,
    glyph: GlyphId,
    ppem: u16,
    scratch: &mut Scratch,
    pen: &mut impl Pen,
) -> Result<OutlineInfo, FaceRenderError> {
    face.h_advance(glyph, ppem, None)?;
    let outline = |e: OutlineError| FaceRenderError::Render(RenderError::Outline(e));
    let fixed = |units: i32| -> Result<Fixed, FaceRenderError> {
        if units <= 0 {
            return Err(FaceError::InvalidSize.into());
        }
        Ok(Fixed(div_fix(i32::from(ppem).saturating_mul(64), units)))
    };
    let index = |glyph: GlyphId| usize::try_from(glyph.0).map_err(|_| FaceError::Overflow);
    match face {
        Face::Sfnt(font) => sofel_outline::draw(
            font.default_instance(),
            glyph,
            Scale::pixels(font, ppem, ppem),
            scratch,
            pen,
        )
        .map_err(outline),
        Face::BareCff(font) => {
            let units = i32::try_from(font.cff().top_matrix().units_per_em)
                .map_err(|_| outline(OutlineError::InvalidOutline))?;
            let scale = fixed(units)?;
            sofel_outline::draw_bare_cff(
                font.cff(),
                glyph,
                Scale::Scaled { x: scale, y: scale },
                scratch,
                pen,
            )
            .map_err(outline)
        }
        Face::Type1(font) => {
            let scale = fixed(i32::from(font.units_per_em()))?;
            sofel_outline::draw_type1(
                font,
                index(glyph)?,
                Scale::Scaled { x: scale, y: scale },
                pen,
            )
            .map_err(outline)
        }
        Face::Cid(font) => {
            let scale = fixed(i32::from(font.units_per_em()))?;
            sofel_outline::draw_cid(
                font,
                index(glyph)?,
                Scale::Scaled { x: scale, y: scale },
                pen,
            )
            .map_err(outline)
        }
        Face::Type42(font) => {
            let embedded = font.embedded_glyph(glyph).ok_or(FaceError::InvalidGlyph)?;
            let inner = font.inner_font();
            sofel_outline::draw(
                inner.default_instance(),
                embedded,
                Scale::pixels(&inner, ppem, ppem),
                scratch,
                pen,
            )
            .map_err(outline)
        }
        Face::Pfr(font) => {
            if !font.inner().has_outlines() {
                return Err(outline(OutlineError::NoGlyphData));
            }
            let scale = fixed(i32::from(font.units_per_em()))?.0;
            let mut commands = Vec::new();
            sofel_outline::draw_pfr(
                font,
                glyph,
                &mut sofel_geom::FnPen(|command| commands.push(command)),
            )
            .map_err(|_| outline(OutlineError::InvalidOutline))?;
            let scaled = |p: Point| Point {
                x: mul_fix(p.x, scale),
                y: mul_fix(p.y, scale),
            };
            let commands = commands
                .into_iter()
                .map(|command| match command {
                    Command::MoveTo(p) => Command::MoveTo(scaled(p)),
                    Command::LineTo(p) => Command::LineTo(scaled(p)),
                    Command::QuadTo(c, p) => Command::QuadTo(scaled(c), scaled(p)),
                    Command::CubicTo(a, b, c) => Command::CubicTo(scaled(a), scaled(b), scaled(c)),
                    Command::Close => Command::Close,
                })
                .collect::<Vec<_>>();
            let cbox = commands
                .iter()
                .flat_map(|command| match *command {
                    Command::MoveTo(p) | Command::LineTo(p) => [Some(p), None, None],
                    Command::QuadTo(c, p) => [Some(c), Some(p), None],
                    Command::CubicTo(a, b, c) => [Some(a), Some(b), Some(c)],
                    Command::Close => [None, None, None],
                })
                .flatten()
                .fold(None, |acc: Option<CBox>, p| {
                    Some(acc.map_or(
                        CBox {
                            x_min: p.x,
                            y_min: p.y,
                            x_max: p.x,
                            y_max: p.y,
                        },
                        |b| CBox {
                            x_min: b.x_min.min(p.x),
                            y_min: b.y_min.min(p.y),
                            x_max: b.x_max.max(p.x),
                            y_max: b.y_max.max(p.y),
                        },
                    ))
                })
                .unwrap_or_default();
            commands.into_iter().for_each(|command| command.apply(pen));
            Ok(OutlineInfo {
                cbox,
                overlap: false,
            })
        }
        Face::Bitmap(_) => Err(outline(OutlineError::NoGlyphData)),
    }
}

fn bitmap_strike(face: Face<'_>, ppem: u16, strike: Option<u32>, outlines: bool) -> Option<u32> {
    strike.or_else(|| {
        (!outlines)
            .then(|| {
                (0..face.strike_count()).find(|&index| {
                    face.strike(index).is_some_and(|(x, y)| {
                        let ppem = u32::from(ppem);
                        (x.saturating_add(32) / 64, y.saturating_add(32) / 64) == (ppem, ppem)
                    })
                })
            })
            .flatten()
    })
}

fn sfnt_bitmap(
    font: &sofel_font::Font<'_>,
    glyph: GlyphId,
    index: u32,
) -> Result<Option<FaceImage>, FaceRenderError> {
    let strike = strikes(font)
        .nth(usize::try_from(index).map_err(|_| FaceError::Overflow)?)
        .ok_or(FaceError::InvalidStrike)?;
    let layout = match bitmap_layout(font, &strike, glyph.0) {
        Ok(layout) => layout,
        Err(sofel_bitmap::BitmapError::Missing) => return Ok(None),
        Err(_) => return Err(FaceRenderError::Bitmap),
    };
    let byte_len = layout.len();
    let pixel_count = usize::from(layout.width)
        .checked_mul(usize::from(layout.rows))
        .ok_or(FaceRenderError::Bitmap)?;
    if byte_len > 67_108_864 || pixel_count > 67_108_864 {
        return Err(FaceRenderError::Bitmap);
    }
    let mut raw = Vec::new();
    raw.try_reserve_exact(byte_len)
        .map_err(|_| FaceRenderError::Bitmap)?;
    raw.resize(byte_len, 0);
    let layout =
        draw_bitmap(font, &strike, glyph.0, &mut raw).map_err(|_| FaceRenderError::Bitmap)?;
    let pitch = usize::try_from(layout.pitch).map_err(|_| FaceRenderError::Bitmap)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(pixel_count)
        .map_err(|_| FaceRenderError::Bitmap)?;
    for row in raw
        .chunks_exact(pitch.max(1))
        .take(usize::from(layout.rows))
    {
        for x in 0..usize::from(layout.width) {
            let value = match layout.pixel_mode {
                PixelMode::Mono => pixel_value(row, x, 1, 255),
                PixelMode::Gray2 => pixel_value(row, x, 2, 85),
                PixelMode::Gray4 => pixel_value(row, x, 4, 17),
                PixelMode::Gray => row.get(x).copied(),
                PixelMode::Bgra => row
                    .get(
                        x.checked_mul(4)
                            .and_then(|at| at.checked_add(3))
                            .ok_or(FaceRenderError::Bitmap)?,
                    )
                    .copied(),
                PixelMode::Lcd | PixelMode::LcdV => return Err(FaceRenderError::Bitmap),
            }
            .ok_or(FaceRenderError::Bitmap)?;
            pixels.push(value);
        }
    }
    if pixels.len() != pixel_count {
        return Err(FaceRenderError::Bitmap);
    }
    Ok(Some(FaceImage {
        left: i32::from(layout.metrics.hori_bearing_x),
        top: i32::from(layout.metrics.hori_bearing_y),
        width: u32::from(layout.width),
        rows: u32::from(layout.rows),
        pixels,
    }))
}

fn pixel_value(row: &[u8], x: usize, bits: usize, scale: u8) -> Option<u8> {
    let bit = x.checked_mul(bits)?;
    let byte = row.get(bit / 8).copied()?;
    let shift = 8usize.checked_sub(bits)?.checked_sub(bit % 8)?;
    let mask = u8::try_from((1u16 << bits).checked_sub(1)?).ok()?;
    Some(((byte >> shift) & mask).saturating_mul(scale))
}

fn unpack_bitmap(
    left: i32,
    top: i32,
    width: u16,
    height: u16,
    bits: u8,
    packed: &[u8],
) -> Result<FaceImage, FaceRenderError> {
    if !matches!(bits, 1 | 2 | 4 | 8) {
        return Err(FaceRenderError::Bitmap);
    }
    let width_usize = usize::from(width);
    let height_usize = usize::from(height);
    let bits = usize::from(bits);
    let pitch = width_usize
        .checked_mul(bits)
        .and_then(|n| n.checked_add(7))
        .ok_or(FaceRenderError::Bitmap)?
        / 8;
    let len = pitch
        .checked_mul(height_usize)
        .ok_or(FaceRenderError::Bitmap)?;
    let packed = packed.get(..len).ok_or(FaceRenderError::Bitmap)?;
    if pitch == 0 {
        return Ok(FaceImage {
            left,
            top,
            width: 0,
            rows: u32::from(height),
            pixels: Vec::new(),
        });
    }
    let mask =
        u8::try_from((1u16 << bits).saturating_sub(1)).map_err(|_| FaceRenderError::Bitmap)?;
    let scale = match bits {
        1 => 255,
        2 => 85,
        4 => 17,
        _ => 1,
    };
    let pixel_count = width_usize
        .checked_mul(height_usize)
        .ok_or(FaceRenderError::Bitmap)?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(pixel_count)
        .map_err(|_| FaceRenderError::Bitmap)?;
    for row in packed.chunks_exact(pitch) {
        for x in 0..width_usize {
            let bit = x.checked_mul(bits).ok_or(FaceRenderError::Bitmap)?;
            let byte = row.get(bit / 8).copied().ok_or(FaceRenderError::Bitmap)?;
            let shift = 8usize.saturating_sub(bits).saturating_sub(bit % 8);
            pixels.push(((byte >> shift) & mask).saturating_mul(scale));
        }
    }
    Ok(FaceImage {
        left,
        top,
        width: u32::from(width),
        rows: u32::from(height),
        pixels,
    })
}
