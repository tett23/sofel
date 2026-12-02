//! `FT_Render_Glyph` of an automatically hinted slot in the render mode of
//! the load target's name, as `ft-dump --auto-hint` prints it (sofel ADR
//! 0064 I2). Shared by the sfnt and legacy face comparisons.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing
)]

use sofel_font::geom::Point;
use sofel_outline::{HintTarget, OutlineInfo, Scratch};
use sofel_raster::{FillRule, LcdMode, MonoOptions, Rasterizer, RenderOptions};

fn hex_rows(rows: &mut Vec<String>, pixels: &[u8], stride: usize, count: usize) {
    if stride == 0 {
        return;
    }
    rows.extend(
        pixels
            .chunks_exact(stride)
            .take(count)
            .map(|row| row.iter().map(|v| format!("{v:02x}")).collect::<String>()),
    );
}

/// `FT_Render_Glyph` of the slot in `scratch` with the render mode of
/// the load target's name.
pub fn render(
    info: OutlineInfo,
    scratch: &Scratch,
    ppem: u16,
    target: HintTarget,
    cff: bool,
    raster: &mut Rasterizer,
) -> Vec<String> {
    let c = info.cbox;
    let options = RenderOptions {
        fill: FillRule::NonZero,
        overlap: info.overlap,
        ppem: Some((ppem, ppem)),
    };
    let mut lines = Vec::new();
    match target {
        HintTarget::Normal | HintTarget::Light => {
            let b = sofel_raster::pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
            raster.clear();
            let multiplier = if info.overlap { 4 } else { 1 };
            if scratch.decompose(b.shift(), multiplier, raster).is_err() {
                return vec!["render_error".into()];
            }
            let Ok(bitmap) = raster.render_placed(b, options) else {
                return vec!["render_error".into()];
            };
            lines.push(format!(
                "bitmap {} {} {} {}",
                bitmap.left, bitmap.top, bitmap.width, bitmap.rows
            ));
            hex_rows(
                &mut lines,
                bitmap.pixels,
                bitmap.width as usize,
                bitmap.rows as usize,
            );
        }
        HintTarget::Mono => {
            // The automatic hinter loads TrueType glyphs with
            // FT_LOAD_NO_SCALE, which leaves FT_OUTLINE_HIGH_PRECISION
            // unset; the CFF loader sets it below 24 ppem regardless.
            let bounds = sofel_raster::mono_pixel_box(c.x_min, c.y_min, c.x_max, c.y_max);
            let high_precision = cff && ppem < 24 && bounds.width.saturating_add(bounds.rows) < 258;
            let multiplier = if high_precision { 64 } else { 1 };
            let shift = bounds.shift();
            let offset = Point {
                x: shift.x - 32,
                y: shift.y - 32,
            };
            raster.clear();
            if scratch.decompose(offset, multiplier, raster).is_err() {
                return vec!["render_error".into()];
            }
            let options = MonoOptions {
                high_precision,
                ..Default::default()
            };
            let Ok(bitmap) = raster.render_mono_placed(bounds, options, Some((ppem, ppem))) else {
                return vec!["render_error".into()];
            };
            let b = bitmap.bounds;
            lines.push(format!(
                "bitmap {} {} {} {}",
                b.left, b.top, b.width, b.rows
            ));
            hex_rows(&mut lines, bitmap.pixels, bitmap.stride, b.rows as usize);
        }
        HintTarget::Lcd | HintTarget::VerticalLcd => {
            let mode = if target == HintTarget::Lcd {
                LcdMode::Horizontal
            } else {
                LcdMode::Vertical
            };
            let mut decomposed = true;
            let Ok(bitmap) = raster.render_harmony_placed(
                mode,
                (c.x_min, c.y_min, c.x_max, c.y_max),
                options,
                &mut |offset, raster| decomposed &= scratch.decompose(offset, 1, raster).is_ok(),
            ) else {
                return vec!["render_error".into()];
            };
            if !decomposed {
                return vec!["render_error".into()];
            }
            lines.push(format!(
                "bitmap {} {} {} {}",
                bitmap.left, bitmap.top, bitmap.width, bitmap.rows
            ));
            hex_rows(
                &mut lines,
                bitmap.pixels,
                bitmap.width as usize,
                bitmap.rows as usize,
            );
        }
    }
    lines
}
