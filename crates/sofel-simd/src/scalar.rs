//! The scalar implementations. Every function of the crate returns what
//! its counterpart here returns, for every input (ADR 0169 I1); targets
//! without the instructions use these.

/// IEEE CRC-32 (the reflected polynomial 0xedb88320, initial value and
/// final XOR 0xffffffff), as stored in PNG chunks and gzip members, one
/// bit at a time.
pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

/// The largest run of bytes after which Adler-32's `b` still fits in
/// `u32` when every byte is 255 (zlib's `NMAX`).
pub(crate) const ADLER_RUN: usize = 5552;

/// The modulus of Adler-32: the largest prime below 2^16.
pub(crate) const ADLER_MOD: u32 = 65521;

/// Adler-32 (RFC 1950) with the remainders taken once per 5,552 bytes.
pub fn adler32(data: &[u8]) -> u32 {
    let (a, b) = data.chunks(ADLER_RUN).fold((1u32, 0u32), |(a, b), chunk| {
        let (a, b) = adler_bytes(a, b, chunk);
        (a % ADLER_MOD, b % ADLER_MOD)
    });
    b << 16 | a
}

/// Adds `bytes` to the sums `a` and `b` without taking remainders.
pub(crate) fn adler_bytes(a: u32, b: u32, bytes: &[u8]) -> (u32, u32) {
    bytes.iter().fold((a, b), |(a, b), byte| {
        let a = a.wrapping_add(u32::from(*byte));
        (a, b.wrapping_add(a))
    })
}

/// Branchless FreeType coverage from 24.8-ish accumulated `area` (`>> 9`).
#[inline(always)]
pub(crate) fn coverage(area: i32, fill_nonzero: bool) -> u8 {
    let c = area >> 9;
    if fill_nonzero {
        let mask = c >> 31;
        (c ^ mask).min(255).to_le_bytes()[0]
    } else {
        let mask = ((c >> 8) & 1).wrapping_neg();
        (c ^ mask).to_le_bytes()[0]
    }
}

/// Sweeps dense `[cover, area]` raster cells into `dst` coverage bytes
/// and zeroes the visited cells, returning the final accumulated `cover`.
pub fn sweep_cells(
    cells: &mut [[i32; 2]],
    dst: &mut [u8],
    mut cover: i32,
    fill_nonzero: bool,
) -> i32 {
    let n = cells.len().min(dst.len());
    if let (Some(cells), Some(dst)) = (cells.get_mut(..n), dst.get_mut(..n)) {
        for (cell, out) in cells.iter_mut().zip(dst.iter_mut()) {
            let [c, a] = *cell;
            *cell = [0, 0];
            cover = cover.wrapping_add(c.wrapping_mul(512));
            *out = coverage(cover.wrapping_sub(a), fill_nonzero);
        }
    }
    cover
}

/// Sweeps 4 sub-rows of `[cover, area]` cells (4 sub-columns per output pixel)
/// directly into `dst`, zeroing visited cells and updating `covers`.
/// Empty sub-rows (`len == 0`) contribute constant coverage from `covers[dr]`.
pub fn sweep_cells_4x4(
    rows: [&mut [[i32; 2]]; 4],
    dst: &mut [u8],
    covers: &mut [i32; 4],
    fill_nonzero: bool,
) {
    let mut n_px = dst.len();
    let mut const_sum = 0u32;
    for (row, &cov) in rows.iter().zip(covers.iter()) {
        if row.is_empty() {
            let sample = (u32::from(coverage(cov, fill_nonzero)).wrapping_add(8)) >> 4;
            const_sum = const_sum.saturating_add(sample.saturating_mul(4));
        } else {
            n_px = n_px.min(row.len() / 4);
        }
    }
    let Some(dst) = dst.get_mut(..n_px) else {
        return;
    };
    let [r0, r1, r2, r3] = rows;
    let cell_len = n_px.saturating_mul(4);
    let (r0_chunks, _) = r0
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let (r1_chunks, _) = r1
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let (r2_chunks, _) = r2
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let (r3_chunks, _) = r3
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let mut s0 = r0_chunks.iter_mut();
    let mut s1 = r1_chunks.iter_mut();
    let mut s2 = r2_chunks.iter_mut();
    let mut s3 = r3_chunks.iter_mut();

    let [cov0, cov1, cov2, cov3] = covers;
    for out in dst {
        let mut sum = const_sum;
        for (chunks, cov) in [
            (s0.next(), &mut *cov0),
            (s1.next(), &mut *cov1),
            (s2.next(), &mut *cov2),
            (s3.next(), &mut *cov3),
        ] {
            if let Some(chunk) = chunks {
                for cell in chunk {
                    let [c, a] = *cell;
                    *cell = [0, 0];
                    *cov = cov.wrapping_add(c.wrapping_mul(512));
                    let v = coverage(cov.wrapping_sub(a), fill_nonzero);
                    sum = sum.saturating_add((u32::from(v).wrapping_add(8)) >> 4);
                }
            }
        }
        *out = sum.min(255).to_le_bytes()[0];
    }
}

/// Saturating addition of `val` to every element of `dst`.
pub fn add_u16_sat(dst: &mut [u16], val: u16) {
    for d in dst {
        *d = d.saturating_add(val);
    }
}

/// Clamps each `u16` in `src` to `0..=255` into `dst` and zeroes `src`.
pub fn clamp_u16_to_u8_zero(dst: &mut [u8], src: &mut [u16]) {
    let n = dst.len().min(src.len());
    if let (Some(dst), Some(src)) = (dst.get_mut(..n), src.get_mut(..n)) {
        for (d, s) in dst.iter_mut().zip(src.iter_mut()) {
            *d = u8::try_from(*s).unwrap_or(u8::MAX);
            *s = 0;
        }
    }
}

/// Sweeps the difference rows of a bitmap and sets `cells` to zero. The
/// value of sample `x` is the sum of the row's cells up to `x`, and its
/// coverage is computed from that value using FreeType's fill rule.
///
/// `cells` has `rows` rows of `stride` cells from the bottom; `dst` gets
/// `rows` rows of `width` bytes from the top. The bytes of `dst` after
/// them are unspecified. Nothing happens unless `stride` is a multiple of
/// 8 and at least `width`, `cells` has all the rows, and `dst` has `stride`
/// bytes from the start of the last row.
pub fn sweep_deltas(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    if !deltas_fit(cells.len(), stride, dst.len(), width, rows, 1) {
        return;
    }
    let Some(cells) = cells.get_mut(..stride.wrapping_mul(rows)) else {
        return;
    };
    for (row, out) in cells
        .chunks_exact_mut(stride)
        .rev()
        .zip(dst.chunks_exact_mut(width))
    {
        let mut value = 0i32;
        for (cell, d) in row.iter_mut().zip(out) {
            value = value.wrapping_add(core::mem::take(cell));
            *d = coverage(value, fill_nonzero);
        }
        row.fill(0);
    }
}

/// [`sweep_deltas`] with 4 rows and 4 columns of samples a pixel: a
/// pixel is the sum of `(coverage + 8) / 16` of its samples, at most 255.
/// `stride` is at least `4 * width`, and `dst` has `stride / 4` bytes from
/// the start of the last row.
pub fn sweep_deltas_4x4(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    if !deltas_fit(cells.len(), stride, dst.len(), width, rows, 4) {
        return;
    }
    let Some(cells) = cells.get_mut(..stride.wrapping_mul(rows).wrapping_mul(4)) else {
        return;
    };
    for (block, out) in cells
        .chunks_exact_mut(stride.wrapping_mul(4))
        .rev()
        .zip(dst.chunks_exact_mut(width))
    {
        let mut values = [0i32; 4];
        for (x, d) in out.iter_mut().enumerate() {
            let mut sum = 0u32;
            for (row, value) in block.chunks_exact_mut(stride).zip(&mut values) {
                for cell in row.iter_mut().skip(x.wrapping_mul(4)).take(4) {
                    *value = value.wrapping_add(core::mem::take(cell));
                    let c = u32::from(coverage(*value, fill_nonzero));
                    sum = sum.wrapping_add(c.wrapping_add(8) >> 4);
                }
            }
            *d = sum.min(255).to_le_bytes()[0];
        }
        block.fill(0);
    }
}

/// Whether the arguments of [`sweep_deltas`] (`samples` 1) or
/// [`sweep_deltas_4x4`] (`samples` 4) fit each other.
pub(crate) fn deltas_fit(
    cells: usize,
    stride: usize,
    dst: usize,
    width: usize,
    rows: usize,
    samples: usize,
) -> bool {
    let cells_needed = rows
        .checked_mul(samples)
        .and_then(|rows| rows.checked_mul(stride));
    let dst_needed = rows.checked_sub(1).and_then(|r| {
        r.checked_mul(width)?
            .checked_add(stride.checked_div(samples)?)
    });
    width > 0
        && width.checked_mul(samples).is_some_and(|n| n <= stride)
        && stride.is_multiple_of(8)
        && cells_needed.is_some_and(|n| n <= cells)
        && dst_needed.is_some_and(|n| n <= dst)
}

/// The running sums of `glyf` coordinate deltas, as
/// [`crate::glyf_coordinates`] describes.
pub fn glyf_coordinates(
    flags: &[[u8; 4]],
    axis: crate::Axis,
    data: &[u8],
    out: &mut [[i32; 4]],
) -> usize {
    let short = 1u8 << axis.bit();
    let same = short << 3;
    let mut at = 0usize;
    let mut sum = 0i32;
    for (f, o) in flags.iter().flatten().zip(out.iter_mut().flatten()) {
        let bytes = match data.get(at..).and_then(|d| d.first_chunk::<2>()) {
            Some(&bytes) => bytes,
            None => [data.get(at).copied().unwrap_or(0), 0],
        };
        let byte = i32::from(bytes[0]);
        let is_same = f & same != 0;
        let (delta, size) = if f & short != 0 {
            (if is_same { byte } else { byte.wrapping_neg() }, 1)
        } else if is_same {
            (0, 0)
        } else {
            (i32::from(i16::from_be_bytes(bytes)), 2)
        };
        at = at.saturating_add(size);
        sum = sum.wrapping_add(delta);
        *o = sum;
    }
    at
}

/// Eight packed deltas, as [`crate::packed_deltas`] describes.
pub fn packed_deltas(window: &[u8; 16], zero: bool, words: bool, out: &mut [i32; 8]) {
    if zero {
        *out = [0; 8];
    } else if words {
        for (o, word) in out.iter_mut().zip(window.as_chunks::<2>().0) {
            *o = i32::from(i16::from_be_bytes(*word));
        }
    } else {
        for (o, byte) in out.iter_mut().zip(window) {
            *o = i32::from(i8::from_be_bytes([*byte]));
        }
    }
}

/// The bounds of points, as [`crate::point_bounds`] describes.
pub fn point_bounds(first: [f32; 2], points: &[[f32; 2]]) -> [f32; 4] {
    let [x, y] = first;
    let mut bounds = [x, y, x, y];
    for &[x, y] in points {
        let [min_x, min_y, max_x, max_y] = bounds;
        bounds = [min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y)];
    }
    bounds
}

/// `a * b / 255` in `int`, truncated (ADR 0168).
#[inline(always)]
fn mul_div255(a: u8, b: u8) -> u8 {
    let t = u16::from(a).wrapping_mul(u16::from(b));
    (t.wrapping_add(1).wrapping_add(t >> 8) >> 8).to_le_bytes()[0]
}

/// Blends one row of coverage `line` in straight `bgra` over premultiplied
/// BGRA pixels `out`, as [`crate::blend_bgra_row`] describes.
pub fn blend_bgra_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    let [b, g, r, alpha] = bgra;
    if alpha == 0 {
        return;
    }
    for (&aa, px) in line.iter().zip(out.as_chunks_mut::<4>().0) {
        if aa == 0 {
            continue;
        }
        let fa = if alpha == 255 {
            aa
        } else {
            mul_div255(alpha, aa)
        };
        let (fb, fg, fr) = (mul_div255(b, fa), mul_div255(g, fa), mul_div255(r, fa));
        let ba2 = 255u8.wrapping_sub(fa);
        let mix = |d: u8, f: u8| mul_div255(d, ba2).wrapping_add(f);
        let [db, dg, dr, da] = *px;
        *px = [mix(db, fb), mix(dg, fg), mix(dr, fr), mix(da, fa)];
    }
}

/// Writes one first-layer row of coverage `line` in straight `bgra` into
/// `out` as premultiplied BGRA, as [`crate::blend_bgra_first_row`] describes.
pub fn blend_bgra_first_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    let [b, g, r, alpha] = bgra;
    if alpha == 0 {
        let n = line.len().min(out.len() / 4).saturating_mul(4);
        if let Some(dst) = out.get_mut(..n) {
            dst.fill(0);
        }
        return;
    }
    for (&aa, px) in line.iter().zip(out.as_chunks_mut::<4>().0) {
        if aa == 0 {
            *px = [0, 0, 0, 0];
            continue;
        }
        let fa = if alpha == 255 {
            aa
        } else {
            mul_div255(alpha, aa)
        };
        *px = [mul_div255(b, fa), mul_div255(g, fa), mul_div255(r, fa), fa];
    }
}
