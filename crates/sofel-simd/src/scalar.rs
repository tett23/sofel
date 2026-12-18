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
