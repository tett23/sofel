//! Draw a shaped line of text as an 8-bit PGM or 32-bit PAM image (ADR 0071, ADR 0158).

use std::io::Write;

use sofel_color::PaintOptions;
use sofel_font::{BareCffFace, Face, Font, Type1Face, type42::Type42Face, var::Location};
use sofel_glyph_render::{
    self as glyph, ColorScratch, FaceImage, RenderedImage, TextImageError, compose_color_glyphs,
    render_glyph_color_with, render_text_color, render_text_gray_face, render_text_gray_sfnt,
};
use sofel_outline::{OutlineError, Outlines, Scratch};
use sofel_raster::{Rasterizer, RgbaImage};
use sofel_shape::{Feature, SegmentProperties, UnicodeBuffer, shape_face};

pub(crate) fn draw_common(
    face: Face<'_>,
    ppem: u16,
    strike: Option<u32>,
    text: &str,
    features: &[Feature],
    out: &mut dyn Write,
) -> Result<(), String> {
    let image = render_text_gray_face(face, ppem, strike, text, features, None)
        .map_err(|e| e.to_string())?;
    write_pgm(&image, out)
}

/// Shapes one line, renders each outline, then composites a PGM image.
/// Positions remain in 26.6 units until each bitmap is placed.
pub(crate) fn draw(
    font: &Font<'_>,
    location: &Location<'_>,
    ppem: u16,
    text: &str,
    features: &[Feature],
    out: &mut dyn Write,
) -> Result<(), String> {
    let outlines = Outlines::new(font.instance(location));
    let image =
        render_text_gray_sfnt(&outlines, ppem, text, features, None).map_err(|e| e.to_string())?;
    write_pgm(&image, out)
}

/// Shapes one line on an sfnt font in color mode and writes a P7 PAM image.
pub(crate) fn draw_color(
    font: &Font<'_>,
    location: &Location<'_>,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    text: &str,
    features: &[Feature],
    out: &mut dyn Write,
) -> Result<(), String> {
    let outlines = Outlines::new(font.instance(location));
    let image = render_text_color(
        &outlines,
        options.ppem,
        options,
        allow_bitmap_strike,
        text,
        features,
        None,
    )
    .map_err(|e| e.to_string())?;
    write_pam(&image, out)
}

/// Shapes one line on a Type 42 face and composites color glyphs as a P7 PAM image.
pub(crate) fn draw_type42_color(
    face: &Type42Face<'_>,
    location: &Location<'_>,
    options: &PaintOptions<'_>,
    allow_bitmap_strike: bool,
    text: &str,
    features: &[Feature],
    out: &mut dyn Write,
) -> Result<(), String> {
    let mut input = UnicodeBuffer::new();
    input.push_utf8(text.as_bytes(), 0, None);
    input.number_clusters();
    let props = SegmentProperties::default().guess(&input, None);
    let glyphs = shape_face(
        Face::Type42(face),
        options.ppem,
        None,
        props,
        features,
        input,
    )
    .map_err(|e| e.to_string())?;
    let inner = face.inner_font();
    let outlines = Outlines::new(inner.instance(location));
    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();
    let image = compose_color_glyphs(
        &glyphs,
        options.foreground,
        |glyph| -> Result<RenderedImage, TextImageError> {
            let embedded = face.embedded_glyph(glyph).ok_or(TextImageError::Render(
                glyph::RenderError::Outline(OutlineError::InvalidGlyphIndex),
            ))?;
            render_glyph_color_with(
                &outlines,
                embedded,
                options.ppem,
                options,
                allow_bitmap_strike,
                &mut scratch,
                &mut color,
                &mut raster,
            )
            .map_err(TextImageError::from)
        },
    )
    .map_err(|e| e.to_string())?;
    write_pam(&image, out)
}

/// Shapes bare CFF text through the shared HarfBuzz buffer and per-face callbacks.
pub(crate) fn draw_bare_cff(
    face: &BareCffFace<'_>,
    ppem: u16,
    text: &str,
    features: &[Feature],
    out: &mut dyn Write,
) -> Result<(), String> {
    draw_common(Face::BareCff(face), ppem, None, text, features, out)
}

/// Shapes and draws one line of Type 1 PFA/PFB text.
pub(crate) fn draw_type1(
    face: &Type1Face<'_>,
    ppem: u16,
    text: &str,
    features: &[Feature],
    out: &mut dyn Write,
) -> Result<(), String> {
    draw_common(Face::Type1(face), ppem, None, text, features, out)
}

fn write_pgm(image: &FaceImage, out: &mut dyn Write) -> Result<(), String> {
    let header = format!("P5\n{} {}\n255\n", image.width, image.rows);
    let inverted: Vec<u8> = image
        .pixels
        .iter()
        .map(|v| 255u8.saturating_sub(*v))
        .collect();
    out.write_all(header.as_bytes())
        .and_then(|()| out.write_all(&inverted))
        .map_err(|e| format!("cannot write the image: {e}"))
}

fn write_pam(image: &RgbaImage, out: &mut dyn Write) -> Result<(), String> {
    let header = format!(
        "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        image.width, image.rows
    );
    out.write_all(header.as_bytes())
        .and_then(|()| out.write_all(&image.pixels))
        .map_err(|e| format!("cannot write the image: {e}"))
}
