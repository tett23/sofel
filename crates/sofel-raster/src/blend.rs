//! Blending gray layers into a color image as FreeType renders COLR
//! version 0 glyphs (ADR 0023): `tt_face_colr_blend_layer` of
//! `src/sfnt/ttcolr.c`, FreeType 2.15.0 (commit
//! 37515cf56ba3349656049edbed89ffc6f6466f2d). Copyright (C) 2018-2026 by
//! Shao Yu Zhang, Alexei Podtelezhnikov, Werner Lemberg and Dominik Röttsches. Used
//! under the FreeType License (FTL); see THIRD_PARTY_NOTICES.md.

use alloc::vec::Vec;

use crate::Bitmap;

/// A premultiplied BGRA image placed like a [`Bitmap`]: 4 bytes per
/// pixel (blue, green, red, alpha), `4 × width` bytes per row, rows from
/// the top. Empty until the first layer with pixels.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct BgraImage {
    /// The x of the left column, in pixels from the origin.
    pub left: i32,
    /// The y of the top edge, in pixels upwards from the origin.
    pub top: i32,
    /// The number of columns.
    pub width: u32,
    /// The number of rows.
    pub rows: u32,
    /// The pixels.
    pub pixels: Vec<u8>,
}

/// An unpremultiplied straight RGBA image placed like [`BgraImage`]: 4 bytes
/// per pixel (`r`, `g`, `b`, `a`), `4 × width` bytes per row, rows from the top.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct RgbaImage {
    /// The x of the left column, in pixels from the origin.
    pub left: i32,
    /// The y of the top edge, in pixels upwards from the origin.
    pub top: i32,
    /// The number of columns.
    pub width: u32,
    /// The number of rows.
    pub rows: u32,
    /// The straight RGBA pixels.
    pub pixels: Vec<u8>,
}

fn usize_of(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

/// `a * b / 255` in `int`, truncated. With `t = a * b` at most 65,025,
/// `(t + 1 + (t >> 8)) >> 8` equals the quotient for every pair of bytes
/// and needs no division, so the pixel loop can be vectorized (ADR 0168).
#[allow(clippy::cast_possible_truncation)] // The result is at most 255.
fn mul_div255(a: u8, b: u8) -> u8 {
    let t = u16::from(a).wrapping_mul(u16::from(b));
    (t.wrapping_add(1).wrapping_add(t >> 8) >> 8) as u8
}

/// Blends one row of coverage `line` in color `bgra` over the BGRA
/// pixels `out`, as [`blend_layer`] describes.
fn blend_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    let [b, g, r, alpha] = bgra;
    for (&aa, px) in line.iter().zip(out.as_chunks_mut::<4>().0) {
        let fa = mul_div255(alpha, aa);
        let (fb, fg, fr) = (mul_div255(b, fa), mul_div255(g, fa), mul_div255(r, fa));
        let ba2 = 255u8.wrapping_sub(fa);
        // FreeType adds in `int` and keeps the low byte.
        let mix = |d: u8, f: u8| mul_div255(d, ba2).wrapping_add(f);
        let [db, dg, dr, da] = *px;
        *px = [mix(db, fb), mix(dg, fg), mix(dr, fr), mix(da, fa)];
    }
}

#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
const UNPREMUL_RECIP: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut a = 1u32;
    while a < 256 {
        table[a as usize] = (255u32 * 65536).div_ceil(a);
        a += 1;
    }
    table
};

/// Converts premultiplied BGRA rows `pitch` bytes apart into tight straight RGBA bytes
/// inside `out`, reusing `out`'s existing allocation.
pub fn unpremultiply_bgra_to_rgba_into(
    pixels: &[u8],
    width: u32,
    rows: u32,
    pitch: usize,
    out: &mut Vec<u8>,
) {
    let w = usize_of(width);
    let h = usize_of(rows);
    let row_bytes = w.saturating_mul(4).min(pitch);
    let row_pixels = row_bytes / 4;
    let actual_rows = if h == 0 || row_pixels == 0 {
        0
    } else if pitch == 0 {
        h
    } else if let Some(rem) = pixels.len().checked_sub(row_bytes) {
        rem.checked_div(pitch)
            .map_or(0, |q| h.min(q.saturating_add(1)))
    } else {
        0
    };
    let total_bytes = actual_rows.saturating_mul(row_pixels).saturating_mul(4);
    out.clear();
    if total_bytes == 0 {
        return;
    }
    out.resize(total_bytes, 0);
    let out_pitch = row_pixels.saturating_mul(4);
    for (y, dst_row) in out.chunks_exact_mut(out_pitch).enumerate() {
        let start = y.saturating_mul(pitch);
        let Some(src_row) = pixels.get(start..start.saturating_add(out_pitch)) else {
            break;
        };
        for (dst, &[b, g, r, a]) in dst_row
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src_row.as_chunks::<4>().0)
        {
            *dst = if a == 0 {
                [0, 0, 0, 0]
            } else if a == 255 {
                [r, g, b, 255]
            } else {
                let recip = UNPREMUL_RECIP.get(usize::from(a)).copied().unwrap_or(0);
                #[allow(clippy::cast_possible_truncation)]
                let un = |c: u8| {
                    ((u32::from(c)
                        .wrapping_mul(recip)
                        .wrapping_add(32768)
                        >> 16)
                        .min(255)) as u8
                };
                [un(r), un(g), un(b), a]
            };
        }
    }
}

/// Converts premultiplied BGRA rows `pitch` bytes apart into tight straight RGBA bytes,
/// rounding `(c * 255 + a / 2) / a` (`0` when `a == 0`, clamped at `255`).
pub fn unpremultiply_bgra_to_rgba(pixels: &[u8], width: u32, rows: u32, pitch: usize) -> Vec<u8> {
    let mut out = Vec::new();
    unpremultiply_bgra_to_rgba_into(pixels, width, rows, pitch, &mut out);
    out
}

impl BgraImage {
    /// Forgets the image, keeping the memory.
    pub fn clear(&mut self) {
        *self = BgraImage {
            pixels: core::mem::take(&mut self.pixels),
            ..BgraImage::default()
        };
        self.pixels.clear();
    }

    /// Converts this premultiplied BGRA image into a straight RGBA image.
    pub fn to_unpremultiplied_rgba(&self) -> RgbaImage {
        let pitch = usize_of(self.width).saturating_mul(4);
        RgbaImage {
            left: self.left,
            top: self.top,
            width: self.width,
            rows: self.rows,
            pixels: unpremultiply_bgra_to_rgba(&self.pixels, self.width, self.rows, pitch),
        }
    }
}

/// Blends the coverage of `src` in color `bgra` (blue, green, red,
/// alpha, not premultiplied) over `dst`, as FreeType's
/// `tt_face_colr_blend_layer`: the first layer with pixels sets the
/// image's box, later layers widen it (the old pixels moved into the new
/// box), and each pixel becomes `dst × (255 − fa) / 255 + color × fa / 255`
/// in integers, with `fa = alpha × coverage / 255`.
pub fn blend_layer(dst: &mut BgraImage, src: &Bitmap<'_>, bgra: [u8; 4]) {
    if dst.pixels.is_empty() {
        dst.left = src.left;
        dst.top = src.top;
        dst.width = src.width;
        dst.rows = src.rows;
        dst.pixels.clear();
        dst.pixels.resize(
            usize_of(src.width)
                .saturating_mul(4)
                .saturating_mul(usize_of(src.rows)),
            0,
        );
    } else {
        let (dl, dt) = (i64::from(dst.left), i64::from(dst.top));
        let (sl, st) = (i64::from(src.left), i64::from(src.top));
        let d_right = dl.saturating_add(i64::from(dst.width));
        let d_bottom = dt.saturating_sub(i64::from(dst.rows));
        let x_min = dl.min(sl);
        let x_max = d_right.max(sl.saturating_add(i64::from(src.width)));
        let y_min = d_bottom.min(st.saturating_sub(i64::from(src.rows)));
        let y_max = dt.max(st);
        if x_min != dl || x_max != d_right || y_min != d_bottom || y_max != dt {
            let width = u32::try_from(x_max.saturating_sub(x_min)).unwrap_or(0);
            let rows = u32::try_from(y_max.saturating_sub(y_min)).unwrap_or(0);
            let pitch = usize_of(width).saturating_mul(4);
            let mut buf = alloc::vec![0u8; pitch.saturating_mul(usize_of(rows))];
            let oy = usize::try_from(y_max.saturating_sub(dt)).unwrap_or(0);
            let ox = usize::try_from(dl.saturating_sub(x_min))
                .unwrap_or(0)
                .saturating_mul(4);
            let old_pitch = usize_of(dst.width).saturating_mul(4);
            for (y, row) in dst.pixels.chunks(old_pitch.max(1)).enumerate() {
                let at = (oy.saturating_add(y))
                    .saturating_mul(pitch)
                    .saturating_add(ox);
                if let Some(d) = buf.get_mut(at..at.saturating_add(row.len())) {
                    d.copy_from_slice(row);
                }
            }
            dst.pixels = buf;
            dst.top = i32::try_from(y_max).unwrap_or(i32::MAX);
            dst.left = i32::try_from(x_min).unwrap_or(i32::MIN);
            dst.width = width;
            dst.rows = rows;
        }
    }
    let pitch = usize_of(dst.width).saturating_mul(4);
    let oy = usize::try_from(i64::from(dst.top).saturating_sub(i64::from(src.top))).unwrap_or(0);
    let ox = usize::try_from(i64::from(src.left).saturating_sub(i64::from(dst.left)))
        .unwrap_or(0)
        .saturating_mul(4);
    let src_pitch = usize_of(src.width);
    for y in 0..usize_of(src.rows) {
        let start = y.saturating_mul(src_pitch);
        let Some(line) = src.pixels.get(start..start.saturating_add(src_pitch)) else {
            break;
        };
        let at = oy
            .saturating_add(y)
            .saturating_mul(pitch)
            .saturating_add(ox);
        let Some(out) = dst
            .pixels
            .get_mut(at..at.saturating_add(src_pitch.saturating_mul(4)))
        else {
            break;
        };
        blend_row(line, out, bgra);
    }
}

/// Blends a coverage mask with a color sampled at each output pixel center.
/// `sample` receives the x and y of the pixel center in pixels from the glyph origin.
/// The color is straight RGBA; the surface keeps premultiplied BGRA.
#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)] // The pixel slice is exactly four channels and products are bounded by 255².
pub fn blend_sampled(
    dst: &mut BgraImage,
    src: &Bitmap<'_>,
    mut sample: impl FnMut(f32, f32) -> [u8; 4],
) {
    // Also expands the surface to the mask's box.
    blend_layer(dst, src, [0, 0, 0, 0]);
    let pitch = usize_of(dst.width).saturating_mul(4);
    for row in 0..usize_of(src.rows) {
        for col in 0..usize_of(src.width) {
            let from = row.saturating_mul(usize_of(src.width)).saturating_add(col);
            let Some(&coverage) = src.pixels.get(from) else {
                continue;
            };
            if coverage == 0 {
                continue;
            }
            let x = i64::from(src.left).saturating_add(i64::try_from(col).unwrap_or(i64::MAX));
            let y = i64::from(src.top).saturating_sub(i64::try_from(row).unwrap_or(i64::MAX));
            let ox = x.saturating_sub(i64::from(dst.left));
            let oy = i64::from(dst.top).saturating_sub(y);
            let Ok(ox) = usize::try_from(ox) else {
                continue;
            };
            let Ok(oy) = usize::try_from(oy) else {
                continue;
            };
            let at = oy
                .saturating_mul(pitch)
                .saturating_add(ox.saturating_mul(4));
            let Some(pixel) = dst.pixels.get_mut(at..at.saturating_add(4)) else {
                continue;
            };
            let rgba = sample(x as f32 + 0.5, y as f32 - 0.5);
            let alpha = (u32::from(rgba[3]) * u32::from(coverage) + 127) / 255;
            let remain = 255 - alpha;
            for (channel, &source) in [rgba[2], rgba[1], rgba[0]].iter().enumerate() {
                let foreground = (u32::from(source) * alpha + 127) / 255;
                let background = (u32::from(pixel[channel]) * remain + 127) / 255;
                pixel[channel] = u8::try_from((foreground + background).min(255)).unwrap_or(255);
            }
            let background = (u32::from(pixel[3]) * remain + 127) / 255;
            pixel[3] = u8::try_from((alpha + background).min(255)).unwrap_or(255);
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]
mod adr0168_tests {
    use super::*;

    /// `mul_div255` before ADR 0168.
    fn old_mul_div255(a: u32, b: u32) -> u32 {
        a.saturating_mul(b) / 255
    }

    /// The pixel loop of `blend_layer` before ADR 0168.
    fn old_blend_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
        let [b, g, r, alpha] = bgra.map(u32::from);
        for (&aa, px) in line.iter().zip(out.as_chunks_mut::<4>().0) {
            let fa = old_mul_div255(alpha, u32::from(aa));
            let (fb, fg, fr) = (
                old_mul_div255(b, fa),
                old_mul_div255(g, fa),
                old_mul_div255(r, fa),
            );
            let ba2 = 255u32.saturating_sub(fa);
            let mix = |d: u8, f: u32| {
                u8::try_from(old_mul_div255(u32::from(d), ba2).saturating_add(f) & 0xFF)
                    .unwrap_or(0)
            };
            let [db, dg, dr, da] = *px;
            *px = [mix(db, fb), mix(dg, fg), mix(dr, fr), mix(da, fa)];
        }
    }

    #[test]
    fn adr0168_i2_mul_div255_matches_division_for_all_pairs() {
        for a in 0..=255u8 {
            for b in 0..=255u8 {
                assert_eq!(
                    u32::from(mul_div255(a, b)),
                    old_mul_div255(u32::from(a), u32::from(b)),
                    "{a} {b}"
                );
            }
        }
    }

    #[test]
    fn adr0168_i1_blend_row_matches_the_old_loop() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut byte = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        };
        let edges = [0u8, 1, 127, 128, 254, 255];
        for len in [0usize, 1, 3, 4, 15, 16, 17, 64, 255] {
            for trial in 0..64usize {
                let bgra = if trial < 36 {
                    let e = |i: usize| edges[i % edges.len()];
                    [e(trial), e(trial / 6), e(trial + 3), e(trial / 6 + 1)]
                } else {
                    [byte(), byte(), byte(), byte()]
                };
                let line: Vec<u8> = (0..len)
                    .map(|i| if trial % 2 == 0 { edges[i % 6] } else { byte() })
                    .collect();
                let start: Vec<u8> = (0..len * 4).map(|_| byte()).collect();
                let mut old = start.clone();
                old_blend_row(&line, &mut old, bgra);
                let mut new = start;
                blend_row(&line, &mut new, bgra);
                assert_eq!(old, new, "{len} {bgra:?}");
            }
        }
    }

    #[test]
    fn adr0253_i5_unpremultiply_fixed_point_matches_division() {
        let mut bgra = Vec::with_capacity(256 * 256 * 4);
        let mut expected = Vec::with_capacity(256 * 256 * 4);
        for a in 0..=255u8 {
            for c in 0..=255u8 {
                let g = c.wrapping_mul(3);
                let b = c ^ 0x55;
                bgra.extend_from_slice(&[b, g, c, a]);
                let div = |v: u8| {
                    let out = u32::from(v)
                        .saturating_mul(255)
                        .saturating_add(u32::from(a) / 2)
                        .checked_div(u32::from(a))
                        .unwrap_or(0);
                    u8::try_from(out.min(255)).unwrap_or(255)
                };
                expected.extend_from_slice(&[div(c), div(g), div(b), a]);
            }
        }
        let mut actual = Vec::new();
        unpremultiply_bgra_to_rgba_into(&bgra, 256, 256, 256 * 4, &mut actual);
        assert_eq!(actual, expected);

        // Also test empty, unaligned pitch, and smaller width reuse.
        unpremultiply_bgra_to_rgba_into(&[], 0, 0, 0, &mut actual);
        assert!(actual.is_empty());

        let padded: Vec<u8> = (0..3).flat_map(|y| [10, 20, 30, 128, 99, 99, 99, 99 + y]).collect();
        unpremultiply_bgra_to_rgba_into(&padded, 1, 3, 8, &mut actual);
        assert_eq!(actual, unpremultiply_bgra_to_rgba(&padded, 1, 3, 8));
    }
}
