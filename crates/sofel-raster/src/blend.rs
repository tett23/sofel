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
#[cfg(test)]
#[allow(clippy::cast_possible_truncation)] // The result is at most 255.
fn mul_div255(a: u8, b: u8) -> u8 {
    let t = u16::from(a).wrapping_mul(u16::from(b));
    (t.wrapping_add(1).wrapping_add(t >> 8) >> 8) as u8
}

/// Blends one row of coverage `line` in color `bgra` over the BGRA
/// pixels `out`, as [`blend_layer`] describes.
fn blend_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    sofel_simd::blend_bgra_row(line, out, bgra);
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
                    ((u32::from(c).wrapping_mul(recip).wrapping_add(32768) >> 16).min(255)) as u8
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
        let src_pitch = usize_of(src.width);
        let row_bytes = src_pitch.saturating_mul(4);
        let rows = usize_of(src.rows);
        let total = row_bytes.saturating_mul(rows);
        if total == 0 {
            return;
        }
        if bgra[3] == 0 {
            dst.pixels.resize(total, 0);
            return;
        }
        let expected_src = src_pitch.saturating_mul(rows);
        if let Some(src_all) = src.pixels.get(..expected_src) {
            dst.pixels.resize(total, 0);
            sofel_simd::blend_bgra_first_row(src_all, &mut dst.pixels, bgra);
            return;
        }
        dst.pixels.resize(total, 0);
        for y in 0..rows {
            let start = y.saturating_mul(src_pitch);
            let Some(line) = src.pixels.get(start..start.saturating_add(src_pitch)) else {
                break;
            };
            let at = y.saturating_mul(row_bytes);
            let Some(out) = dst.pixels.get_mut(at..at.saturating_add(row_bytes)) else {
                break;
            };
            sofel_simd::blend_bgra_first_row(line, out, bgra);
        }
        return;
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
            let new_len = pitch.saturating_mul(usize_of(rows));
            let oy = usize::try_from(y_max.saturating_sub(dt)).unwrap_or(0);
            let ox = usize::try_from(dl.saturating_sub(x_min))
                .unwrap_or(0)
                .saturating_mul(4);
            let old_pitch = usize_of(dst.width).saturating_mul(4);
            let old_len = old_pitch
                .saturating_mul(usize_of(dst.rows))
                .min(dst.pixels.len());
            dst.pixels.truncate(old_len);
            dst.pixels.resize(new_len, 0);
            if let (Some(full_rows), Some(rem)) = (
                old_len.checked_div(old_pitch),
                old_len.checked_rem(old_pitch),
            ) && pitch >= old_pitch
                && new_len >= old_len
            {
                let move_row = |pixels: &mut [u8], y: usize, row_bytes: usize| {
                    let src_start = y.saturating_mul(old_pitch);
                    let src_end = src_start.saturating_add(row_bytes);
                    let dst_start = oy
                        .saturating_add(y)
                        .saturating_mul(pitch)
                        .saturating_add(ox);
                    if dst_start.saturating_add(row_bytes) <= new_len {
                        pixels.copy_within(src_start..src_end, dst_start);
                    }
                    let zero_end = dst_start.min(src_end);
                    if let Some(z) = pixels.get_mut(src_start..zero_end) {
                        z.fill(0);
                    }
                };
                if rem > 0 {
                    move_row(&mut dst.pixels, full_rows, rem);
                }
                for y in (0..full_rows).rev() {
                    move_row(&mut dst.pixels, y, old_pitch);
                }
            }
            dst.top = i32::try_from(y_max).unwrap_or(i32::MAX);
            dst.left = i32::try_from(x_min).unwrap_or(i32::MIN);
            dst.width = width;
            dst.rows = rows;
        }
    }
    if bgra[3] == 0 {
        return;
    }
    let pitch = usize_of(dst.width).saturating_mul(4);
    let oy = usize::try_from(i64::from(dst.top).saturating_sub(i64::from(src.top))).unwrap_or(0);
    let ox = usize::try_from(i64::from(src.left).saturating_sub(i64::from(dst.left)))
        .unwrap_or(0)
        .saturating_mul(4);
    let src_pitch = usize_of(src.width);
    let src_rows = usize_of(src.rows);
    let expected_src = src_pitch.saturating_mul(src_rows);
    if ox == 0
        && pitch == src_pitch.saturating_mul(4)
        && let Some(src_all) = src.pixels.get(..expected_src)
    {
        let start = oy.saturating_mul(pitch);
        if let Some(out_all) = dst
            .pixels
            .get_mut(start..start.saturating_add(expected_src.saturating_mul(4)))
        {
            blend_row(src_all, out_all, bgra);
            return;
        }
    }
    for y in 0..src_rows {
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

        let padded: Vec<u8> = (0..3)
            .flat_map(|y| [10, 20, 30, 128, 99, 99, 99, 99 + y])
            .collect();
        unpremultiply_bgra_to_rgba_into(&padded, 1, 3, 8, &mut actual);
        assert_eq!(actual, unpremultiply_bgra_to_rgba(&padded, 1, 3, 8));
    }

    #[test]
    fn adr0430_i3_blend_layer_in_place_expansion_matches_allocating_and_reuses_capacity() {
        fn ref_blend_layer(dst: &mut BgraImage, src: &Bitmap<'_>, bgra: [u8; 4]) {
            if dst.pixels.is_empty() {
                dst.left = src.left;
                dst.top = src.top;
                dst.width = src.width;
                dst.rows = src.rows;
                dst.pixels = alloc::vec![0u8; usize_of(src.width) * 4 * usize_of(src.rows)];
            } else {
                let (dl, dt) = (i64::from(dst.left), i64::from(dst.top));
                let (sl, st) = (i64::from(src.left), i64::from(src.top));
                let d_right = dl + i64::from(dst.width);
                let d_bottom = dt - i64::from(dst.rows);
                let x_min = dl.min(sl);
                let x_max = d_right.max(sl + i64::from(src.width));
                let y_min = d_bottom.min(st - i64::from(src.rows));
                let y_max = dt.max(st);
                if x_min != dl || x_max != d_right || y_min != d_bottom || y_max != dt {
                    let width = u32::try_from(x_max - x_min).unwrap_or(0);
                    let rows = u32::try_from(y_max - y_min).unwrap_or(0);
                    let pitch = usize_of(width) * 4;
                    let mut buf = alloc::vec![0u8; pitch * usize_of(rows)];
                    let oy = usize::try_from(y_max - dt).unwrap_or(0);
                    let ox = usize::try_from(dl - x_min).unwrap_or(0) * 4;
                    let old_pitch = usize_of(dst.width) * 4;
                    for (y, row) in dst.pixels.chunks(old_pitch.max(1)).enumerate() {
                        let at = (oy + y) * pitch + ox;
                        buf[at..at + row.len()].copy_from_slice(row);
                    }
                    dst.pixels = buf;
                    dst.top = y_max as i32;
                    dst.left = x_min as i32;
                    dst.width = width;
                    dst.rows = rows;
                }
            }
            blend_layer(
                &mut BgraImage {
                    pixels: dst.pixels.clone(),
                    ..*dst
                },
                src,
                bgra,
            );
            let pitch = usize_of(dst.width) * 4;
            let oy = usize::try_from(i64::from(dst.top) - i64::from(src.top)).unwrap_or(0);
            let ox = usize::try_from(i64::from(src.left) - i64::from(dst.left)).unwrap_or(0) * 4;
            let src_pitch = usize_of(src.width);
            for y in 0..usize_of(src.rows) {
                let start = y * src_pitch;
                let line = &src.pixels[start..start + src_pitch];
                let at = (oy + y) * pitch + ox;
                blend_row(line, &mut dst.pixels[at..at + src_pitch * 4], bgra);
            }
        }

        let base_cov = [10u8, 80, 160, 240, 50, 120, 200, 255]; // 4x2
        let second_cov = [255u8, 128, 64, 32, 90, 180]; // 3x2
        for (dx, dy) in [
            (-3, 2),
            (0, 2),
            (3, 2),
            (-2, 0),
            (2, 0),
            (0, 0),
            (-2, -2),
            (0, -2),
            (3, -2),
            (10, -10),
        ] {
            let base = Bitmap {
                left: 5,
                top: 10,
                width: 4,
                rows: 2,
                pixels: &base_cov,
            };
            let second = Bitmap {
                left: 5 + dx,
                top: 10 + dy,
                width: 3,
                rows: 2,
                pixels: &second_cov,
            };
            let mut expected = BgraImage::default();
            ref_blend_layer(&mut expected, &base, [10, 20, 30, 255]);
            ref_blend_layer(&mut expected, &second, [200, 100, 50, 180]);

            // Pre-reserved buffer should not reallocate on expansion.
            let mut actual = BgraImage {
                pixels: Vec::with_capacity(1024),
                ..BgraImage::default()
            };
            let ptr = actual.pixels.as_ptr();
            let cap = actual.pixels.capacity();
            blend_layer(&mut actual, &base, [10, 20, 30, 255]);
            blend_layer(&mut actual, &second, [200, 100, 50, 180]);
            assert_eq!(actual, expected, "dx={dx} dy={dy}");
            assert_eq!(actual.pixels.as_ptr(), ptr, "dx={dx} dy={dy}");
            assert_eq!(actual.pixels.capacity(), cap, "dx={dx} dy={dy}");
        }
    }

    #[test]
    fn adr0431_i2_first_layer_and_zero_coverage_match_scalar_blend() {
        fn ref_blend_layer(dst: &mut BgraImage, src: &Bitmap<'_>, bgra: [u8; 4]) {
            if dst.pixels.is_empty() {
                dst.left = src.left;
                dst.top = src.top;
                dst.width = src.width;
                dst.rows = src.rows;
                dst.pixels.clear();
                dst.pixels
                    .resize(usize_of(src.width) * 4 * usize_of(src.rows), 0);
            } else {
                let (dl, dt) = (i64::from(dst.left), i64::from(dst.top));
                let (sl, st) = (i64::from(src.left), i64::from(src.top));
                let d_right = dl + i64::from(dst.width);
                let d_bottom = dt - i64::from(dst.rows);
                let x_min = dl.min(sl);
                let x_max = d_right.max(sl + i64::from(src.width));
                let y_min = d_bottom.min(st - i64::from(src.rows));
                let y_max = dt.max(st);
                if x_min != dl || x_max != d_right || y_min != d_bottom || y_max != dt {
                    let width = u32::try_from(x_max - x_min).unwrap_or(0);
                    let rows = u32::try_from(y_max - y_min).unwrap_or(0);
                    let pitch = usize_of(width) * 4;
                    let mut buf = alloc::vec![0u8; pitch * usize_of(rows)];
                    let oy = usize::try_from(y_max - dt).unwrap_or(0);
                    let ox = usize::try_from(dl - x_min).unwrap_or(0) * 4;
                    let old_pitch = usize_of(dst.width) * 4;
                    for (y, row) in dst.pixels.chunks(old_pitch.max(1)).enumerate() {
                        let at = (oy + y) * pitch + ox;
                        buf[at..at + row.len()].copy_from_slice(row);
                    }
                    dst.pixels = buf;
                    dst.top = y_max as i32;
                    dst.left = x_min as i32;
                    dst.width = width;
                    dst.rows = rows;
                }
            }
            let pitch = usize_of(dst.width) * 4;
            let oy = usize::try_from(i64::from(dst.top) - i64::from(src.top)).unwrap_or(0);
            let ox = usize::try_from(i64::from(src.left) - i64::from(dst.left)).unwrap_or(0) * 4;
            let src_pitch = usize_of(src.width);
            for y in 0..usize_of(src.rows) {
                let start = y * src_pitch;
                let Some(line) = src.pixels.get(start..start + src_pitch) else {
                    break;
                };
                let at = (oy + y) * pitch + ox;
                let Some(out) = dst.pixels.get_mut(at..at + src_pitch * 4) else {
                    break;
                };
                old_blend_row(line, out, bgra);
            }
        }

        // First layer fast path across widths, alpha=0/180/255, zero spans, and truncated bitmap.
        let cov_11x3: Vec<u8> = (0..33u8)
            .map(|i| match i % 4 {
                0 => 0,
                1 => 255,
                _ => i.wrapping_mul(29),
            })
            .collect();
        let cases: &[(&[u8], u32, u32, [u8; 4])] = &[
            (&cov_11x3, 11, 3, [10, 20, 30, 0]),
            (&cov_11x3, 11, 3, [10, 20, 30, 180]),
            (&cov_11x3, 11, 3, [200, 100, 50, 255]),
            (&cov_11x3[..15], 11, 3, [10, 20, 30, 255]), // truncated src.pixels
            (&[], 0, 0, [10, 20, 30, 255]),
            (
                &[0, 0, 0, 0, 128, 255, 0, 0, 0, 0],
                5,
                2,
                [50, 150, 250, 200],
            ),
        ];
        for &(pixels, width, rows, bgra) in cases {
            let src = Bitmap {
                left: -3,
                top: 7,
                width,
                rows,
                pixels,
            };
            let mut expected = BgraImage::default();
            ref_blend_layer(&mut expected, &src, bgra);

            let mut actual = BgraImage {
                pixels: Vec::with_capacity(512),
                ..BgraImage::default()
            };
            let ptr = actual.pixels.as_ptr();
            let cap = actual.pixels.capacity();
            blend_layer(&mut actual, &src, bgra);
            assert_eq!(actual, expected, "width={width} rows={rows} bgra={bgra:?}");
            assert_eq!(actual.pixels.as_ptr(), ptr);
            assert_eq!(actual.pixels.capacity(), cap);

            // Second layer with zero coverage pixels and zero alpha.
            let mut second_actual = actual.clone();
            let mut second_expected = expected.clone();
            let second = Bitmap {
                left: -2,
                top: 7,
                width: 5,
                rows: 2,
                pixels: &[0, 0, 0, 0, 0, 0, 120, 0, 255, 0],
            };
            blend_layer(&mut second_actual, &second, [70, 80, 90, 180]);
            ref_blend_layer(&mut second_expected, &second, [70, 80, 90, 180]);
            assert_eq!(second_actual, second_expected);
            blend_layer(&mut second_actual, &second, [70, 80, 90, 0]);
            ref_blend_layer(&mut second_expected, &second, [70, 80, 90, 0]);
            assert_eq!(second_actual, second_expected);
        }
    }

    #[test]
    fn adr0439_i1_blend_first_and_contiguous_layer_match_reference() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut byte = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        };
        let ref_first = |dst: &mut BgraImage, src: &Bitmap<'_>, bgra: [u8; 4]| {
            dst.left = src.left;
            dst.top = src.top;
            dst.width = src.width;
            dst.rows = src.rows;
            dst.pixels.clear();
            let w = usize_of(src.width);
            let h = usize_of(src.rows);
            dst.pixels.resize(w * h * 4, 0);
            for y in 0..h {
                let s = y * w;
                let Some(line) = src.pixels.get(s..s + w) else {
                    break;
                };
                let d = y * w * 4;
                let Some(out) = dst.pixels.get_mut(d..d + w * 4) else {
                    break;
                };
                old_blend_row(line, out, bgra);
            }
        };
        let ref_over = |dst: &mut BgraImage, src: &Bitmap<'_>, bgra: [u8; 4]| {
            let mut copy = dst.clone();
            let pitch = usize_of(copy.width) * 4;
            let oy = usize::try_from(i64::from(copy.top) - i64::from(src.top)).unwrap_or(0);
            let ox = usize::try_from(i64::from(src.left) - i64::from(copy.left)).unwrap_or(0) * 4;
            let w = usize_of(src.width);
            for y in 0..usize_of(src.rows) {
                let Some(line) = src.pixels.get(y * w..(y + 1) * w) else {
                    break;
                };
                let at = (oy + y) * pitch + ox;
                let Some(out) = copy.pixels.get_mut(at..at + w * 4) else {
                    break;
                };
                old_blend_row(line, out, bgra);
            }
            *dst = copy;
        };
        for width in [1u32, 7, 63, 64, 65, 130] {
            let rows = 3u32;
            let pixels: Vec<u8> = (0..width * rows).map(|_| byte()).collect();
            let src = Bitmap {
                left: 1,
                top: 5,
                width,
                rows,
                pixels: &pixels,
            };
            for bgra in [[10, 20, 30, 0], [10, 20, 30, 128], [200, 150, 90, 255]] {
                let mut actual = BgraImage {
                    pixels: alloc::vec![0xAA; 1024],
                    ..Default::default()
                };
                actual.pixels.clear();
                let mut expected = BgraImage::default();
                blend_layer(&mut actual, &src, bgra);
                ref_first(&mut expected, &src, bgra);
                assert_eq!(actual, expected, "first width={width} bgra={bgra:?}");

                // Contiguous second layer (ox == 0, pitch == src_pitch * 4, inside rows).
                let second_px: Vec<u8> = (0..width * 2).map(|_| byte()).collect();
                let second = Bitmap {
                    left: 1,
                    top: 4,
                    width,
                    rows: 2,
                    pixels: &second_px,
                };
                blend_layer(&mut actual, &second, [40, 80, 160, 200]);
                ref_over(&mut expected, &second, [40, 80, 160, 200]);
                assert_eq!(actual, expected, "contiguous second width={width}");
            }
        }
    }
}
