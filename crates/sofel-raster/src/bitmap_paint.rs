//! Image paint callback sampling, following HarfBuzz hb-raster-paint.cc (Old MIT).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
use crate::BgraImage;
use sofel_geom::{GlyphExtents, PointF, Transform};

#[inline(always)]
fn mul_u8(a: u8, b: u8) -> u8 {
    ((u32::from(a) * u32::from(b) + 255) >> 8) as u8
}

#[inline(always)]
fn blend_src_over(pixel: &mut [u8; 4], src: [u8; 4]) {
    let [_, _, _, alpha] = src;
    let inv_alpha = 255 - alpha;
    for (out, channel) in pixel.iter_mut().zip(src) {
        *out = channel.saturating_add(mul_u8(*out, inv_alpha));
    }
}

struct BitmapSampler<'a> {
    texels: &'a [[u8; 4]],
    sw: usize,
    sh: usize,
    bounds: GlyphExtents,
    back: Transform,
    sx: f32,
    sy: f32,
}

impl<'a> BitmapSampler<'a> {
    fn prepare(
        dst: &BgraImage,
        source: &'a BgraImage,
        bounds: GlyphExtents,
        transform: Transform,
    ) -> Option<(usize, usize, Self)> {
        let width = usize::try_from(dst.width).ok()?;
        let rows = usize::try_from(dst.rows).ok()?;
        let count = width.checked_mul(rows)?;
        let sw = usize::try_from(source.width).ok()?;
        let sh = usize::try_from(source.rows).ok()?;
        let texels = source.pixels.as_chunks::<4>().0;
        if width == 0
            || sw == 0
            || sh == 0
            || source.pixels.len() != sw.checked_mul(sh)?.checked_mul(4)?
            || dst.pixels.len() != count.checked_mul(4)?
            || bounds.width == 0
            || bounds.height == 0
        {
            return None;
        }
        let d = transform.xx * transform.yy - transform.xy * transform.yx;
        if !d.is_finite() || d.abs() < 1e-10 {
            return None;
        }
        let inv = 1. / d;
        let back = Transform {
            xx: transform.yy * inv,
            xy: -transform.xy * inv,
            yx: -transform.yx * inv,
            yy: transform.xx * inv,
            dx: (transform.xy * transform.dy - transform.yy * transform.dx) * inv,
            dy: (transform.yx * transform.dx - transform.xx * transform.dy) * inv,
        };
        let sx = bounds.width as f32 / sw as f32;
        let sy = bounds.height as f32 / sh as f32;
        Some((
            width,
            rows,
            Self {
                texels,
                sw,
                sh,
                bounds,
                back,
                sx,
                sy,
            },
        ))
    }

    #[inline(always)]
    fn row_start(&self, left: i32, top: i32, row: usize) -> PointF {
        self.back
            .apply(PointF::new(left as f32, top as f32 - row as f32 - 1.))
    }

    #[inline(always)]
    fn sample_at(&self, point: PointF) -> Option<[u8; 4]> {
        let x = (point.x - self.bounds.x_bearing as f32) / self.sx;
        let y = (self.sh - 1) as f32 - (point.y - self.bounds.y_bearing as f32) / self.sy;
        if !(0. ..=(self.sw - 1) as f32).contains(&x) || !(0. ..=(self.sh - 1) as f32).contains(&y)
        {
            return None;
        }
        let x0 = x as usize;
        let y0 = y as usize;
        let x1 = (x0 + 1).min(self.sw - 1);
        let y1 = (y0 + 1).min(self.sh - 1);
        let fx = x - x0 as f32;
        let fy = y - y0 as f32;
        let texel = |tx, ty| self.texels.get((self.sh - 1 - ty) * self.sw + tx);
        let samples = [
            texel(x0, y0)?,
            texel(x1, y0)?,
            texel(x0, y1)?,
            texel(x1, y1)?,
        ];
        let weights = [
            (1. - fx) * (1. - fy),
            fx * (1. - fy),
            (1. - fx) * fy,
            fx * fy,
        ];
        let mut sampled = [0.; 4];
        for (neighbor, weight) in samples.into_iter().zip(weights) {
            for (out, &channel) in sampled.iter_mut().zip(neighbor) {
                *out += f32::from(channel) * weight;
            }
        }
        Some(sampled.map(|c| (c + 0.5) as u8))
    }
}

impl BgraImage {
    /// Paint a top-down BGRA bitmap into the transformed glyph-space rectangle.
    /// Source placement comes from `bounds`. The clip is one coverage byte per destination pixel.
    pub fn paint_bitmap(
        &mut self,
        source: &Self,
        bounds: GlyphExtents,
        transform: Transform,
        clip: &[u8],
    ) -> Option<()> {
        let (width, rows, sampler) = BitmapSampler::prepare(self, source, bounds, transform)?;
        if clip.len() != width.checked_mul(rows)? {
            return None;
        }
        for (row, (dst, mask)) in self
            .pixels
            .chunks_exact_mut(width * 4)
            .zip(clip.chunks_exact(width))
            .enumerate()
        {
            let mut point = sampler.row_start(self.left, self.top, row);
            for (pixel, &alpha) in dst.as_chunks_mut::<4>().0.iter_mut().zip(mask) {
                let here = point;
                point.x += sampler.back.xx;
                point.y += sampler.back.yx;
                if alpha != 0
                    && let Some(sampled) = sampler.sample_at(here)
                {
                    blend_src_over(pixel, sampled.map(|c| mul_u8(c, alpha)));
                }
            }
        }
        Some(())
    }

    /// Paint a top-down BGRA bitmap into the transformed glyph-space rectangle,
    /// clipped to the half-open destination pixel rectangle `[x0, y0, x1, y1]`
    /// (clamped to the surface bounds) with full coverage inside.
    pub fn paint_bitmap_rect(
        &mut self,
        source: &Self,
        bounds: GlyphExtents,
        transform: Transform,
        clip: [usize; 4],
    ) -> Option<()> {
        let (width, rows, sampler) = BitmapSampler::prepare(self, source, bounds, transform)?;
        let [x0, y0, x1, y1] = clip;
        let (x0, y0, x1, y1) = (x0.min(width), y0.min(rows), x1.min(width), y1.min(rows));
        if x0 >= x1 || y0 >= y1 {
            return Some(());
        }
        for (row, dst) in self
            .pixels
            .chunks_exact_mut(width * 4)
            .enumerate()
            .take(y1)
            .skip(y0)
        {
            let mut point = sampler.row_start(self.left, self.top, row);
            for _ in 0..x0 {
                point.x += sampler.back.xx;
                point.y += sampler.back.yx;
            }
            for pixel in dst.as_chunks_mut::<4>().0.get_mut(x0..x1)? {
                let here = point;
                point.x += sampler.back.xx;
                point.y += sampler.back.yx;
                if let Some(sampled) = sampler.sample_at(here) {
                    blend_src_over(pixel, sampled);
                }
            }
        }
        Some(())
    }
}
