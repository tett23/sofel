//! The kernels for aarch64 (NEON, and PMULL of the `aes` feature).

/// IEEE CRC-32 by folding with PMULL ([`crate::crc_fold`]).
#[cfg(target_feature = "aes")]
pub(crate) fn crc32(data: &[u8]) -> u32 {
    crate::crc_fold::crc32(data, clmul)
}

/// The carry-less product of two `u64` (PMULL).
#[cfg(target_feature = "aes")]
#[inline(always)]
fn clmul(a: u64, b: u64) -> u128 {
    // SAFETY: the target has the `neon` and `aes` features that PMULL
    // needs (this module is compiled only then), and the call reads and
    // writes no memory.
    unsafe { core::arch::aarch64::vmull_p64(a, b) }
}

/// Adler-32 from NEON block sums ([`crate::adler_blocks`]).
#[cfg(target_feature = "neon")]
pub(crate) fn adler32(data: &[u8]) -> u32 {
    crate::adler_blocks::adler32(data, adler_sums)
}

/// The [`crate::adler_blocks::Sums`] of `blocks`, in four `u32` lanes.
#[cfg(target_feature = "neon")]
fn adler_sums(blocks: &[[u8; 16]]) -> crate::adler_blocks::Sums {
    use core::arch::aarch64::{
        vaddq_u32, vaddvq_u32, vdupq_n_u32, vget_high_u8, vget_low_u8, vld1_u8, vld1q_u8, vmlal_u8,
        vmull_u8, vpadalq_u16, vpaddlq_u8,
    };
    const WEIGHTS: [u8; 16] = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
    let [low, high] = [&WEIGHTS[..8], &WEIGHTS[8..]];
    // SAFETY: the target has `neon` (this function is compiled only
    // then); each load reads 8 or 16 bytes from an array of that many.
    unsafe {
        let (w_low, w_high) = (vld1_u8(low.as_ptr()), vld1_u8(high.as_ptr()));
        let zero = vdupq_n_u32(0);
        let (s, p, w) = blocks.iter().fold((zero, zero, zero), |(s, p, w), block| {
            let x = vld1q_u8(block.as_ptr());
            let p = vaddq_u32(p, s);
            let s = vpadalq_u16(s, vpaddlq_u8(x));
            let t = vmlal_u8(vmull_u8(vget_low_u8(x), w_low), vget_high_u8(x), w_high);
            (s, p, vpadalq_u16(w, t))
        });
        crate::adler_blocks::Sums {
            bytes: vaddvq_u32(s),
            prefixes: vaddvq_u32(p),
            weighted: vaddvq_u32(w),
        }
    }
}

/// Evaluates 4 `[cover, area]` cells in NEON, zeroes them, updates `cover`,
/// and returns 4 `i32` coverage values in `0..=255`.
///
/// # Safety
/// `ptr` must be valid for reading and writing 8 `i32` values (32 bytes),
/// and the target must support `neon`.
#[cfg(target_feature = "neon")]
#[inline(always)]
unsafe fn neon_sweep_4_cells<const FILL_NONZERO: bool>(
    ptr: *mut i32,
    cover: &mut i32,
    zero: core::arch::aarch64::int32x4_t,
    v255: core::arch::aarch64::int32x4_t,
) -> core::arch::aarch64::int32x4_t {
    use core::arch::aarch64::{
        vaddq_s32, vandq_s32, vdupq_n_s32, veorq_s32, vextq_s32, vgetq_lane_s32, vld2q_s32,
        vminq_s32, vshlq_n_s32, vshrq_n_s32, vst1q_s32, vsubq_s32,
    };
    // SAFETY: caller guarantees `ptr` points to 8 valid `i32`s and NEON is enabled.
    unsafe {
        let ld = vld2q_s32(ptr);
        vst1q_s32(ptr, zero);
        vst1q_s32(ptr.add(4), zero);

        let c_scaled = vshlq_n_s32::<9>(ld.0);
        let t = vaddq_s32(c_scaled, vextq_s32::<3>(zero, c_scaled));
        let p = vaddq_s32(t, vextq_s32::<2>(zero, t));
        let covers = vaddq_s32(p, vdupq_n_s32(*cover));
        *cover = vgetq_lane_s32::<3>(covers);

        let areas = vsubq_s32(covers, ld.1);
        let q = vshrq_n_s32::<9>(areas);
        if FILL_NONZERO {
            let mask = vshrq_n_s32::<31>(q);
            vminq_s32(veorq_s32(q, mask), v255)
        } else {
            let mask = vshrq_n_s32::<31>(vshlq_n_s32::<23>(q));
            vandq_s32(veorq_s32(q, mask), v255)
        }
    }
}

#[cfg(target_feature = "neon")]
pub(crate) fn sweep_cells(
    cells: &mut [[i32; 2]],
    dst: &mut [u8],
    cover: i32,
    fill_nonzero: bool,
) -> i32 {
    if fill_nonzero {
        sweep_cells_inner::<true>(cells, dst, cover)
    } else {
        sweep_cells_inner::<false>(cells, dst, cover)
    }
}

#[cfg(target_feature = "neon")]
fn sweep_cells_inner<const FILL_NONZERO: bool>(
    cells: &mut [[i32; 2]],
    dst: &mut [u8],
    mut cover: i32,
) -> i32 {
    use core::arch::aarch64::{
        vcombine_u16, vdupq_n_s32, vget_lane_u32, vmovn_u16, vqmovun_s32, vreinterpret_u32_u8,
    };
    let n = cells.len().min(dst.len());
    let (Some(cells_sub), Some(dst_sub)) = (cells.get_mut(..n), dst.get_mut(..n)) else {
        return cover;
    };
    let (cell_chunks, cell_rem) = cells_sub.as_chunks_mut::<4>();
    let (dst_chunks, dst_rem) = dst_sub.as_chunks_mut::<4>();

    // SAFETY: target has `neon`; each `c4` chunk has 4 `[i32; 2]` (8 `i32`s).
    unsafe {
        let zero = vdupq_n_s32(0);
        let v255 = vdupq_n_s32(255);
        for (c4, d4) in cell_chunks.iter_mut().zip(dst_chunks.iter_mut()) {
            let v = neon_sweep_4_cells::<FILL_NONZERO>(
                c4.as_mut_ptr().cast::<i32>(),
                &mut cover,
                zero,
                v255,
            );
            let u16s = vqmovun_s32(v);
            let u8s = vmovn_u16(vcombine_u16(u16s, u16s));
            let packed = vget_lane_u32::<0>(vreinterpret_u32_u8(u8s));
            *d4 = packed.to_ne_bytes();
        }
    }
    crate::scalar::sweep_cells(cell_rem, dst_rem, cover, FILL_NONZERO)
}

#[cfg(target_feature = "neon")]
pub(crate) fn sweep_cells_4x4(
    rows: [&mut [[i32; 2]]; 4],
    dst: &mut [u8],
    covers: &mut [i32; 4],
    fill_nonzero: bool,
) {
    if fill_nonzero {
        sweep_cells_4x4_inner::<true>(rows, dst, covers);
    } else {
        sweep_cells_4x4_inner::<false>(rows, dst, covers);
    }
}

#[cfg(target_feature = "neon")]
fn sweep_cells_4x4_inner<const FILL_NONZERO: bool>(
    rows: [&mut [[i32; 2]]; 4],
    dst: &mut [u8],
    covers: &mut [i32; 4],
) {
    use core::arch::aarch64::{
        vaddq_u32, vaddvq_u32, vcombine_u16, vdupq_n_s32, vdupq_n_u32, vget_lane_u32, vminq_u32,
        vmovn_u16, vpaddq_u32, vqmovun_s32, vreinterpret_u32_u8, vreinterpretq_s32_u32,
        vreinterpretq_u32_s32, vshrq_n_u32,
    };
    let mut n_px = dst.len();
    let mut const_sum = 0u32;
    for (row, &cov) in rows.iter().zip(covers.iter()) {
        if row.is_empty() {
            let sample =
                (u32::from(crate::scalar::coverage(cov, FILL_NONZERO)).wrapping_add(8)) >> 4;
            const_sum = const_sum.saturating_add(sample.saturating_mul(4));
        } else {
            n_px = n_px.min(row.len() >> 2);
        }
    }
    let Some(dst) = dst.get_mut(..n_px) else {
        return;
    };
    let [r0, r1, r2, r3] = rows;
    let cell_len = n_px.saturating_mul(4);
    let r0_s = r0.get_mut(..cell_len).unwrap_or(&mut []);
    let r1_s = r1.get_mut(..cell_len).unwrap_or(&mut []);
    let r2_s = r2.get_mut(..cell_len).unwrap_or(&mut []);
    let r3_s = r3.get_mut(..cell_len).unwrap_or(&mut []);

    let active0 = !r0_s.is_empty();
    let active1 = !r1_s.is_empty();
    let active2 = !r2_s.is_empty();
    let active3 = !r3_s.is_empty();

    let (quads, rem_px) = dst.split_at_mut(n_px & !3);
    let q_cells = quads.len().saturating_mul(4);
    let (r0_q, r0_rem) = if active0 {
        r0_s.split_at_mut(q_cells)
    } else {
        (&mut [][..], &mut [][..])
    };
    let (r1_q, r1_rem) = if active1 {
        r1_s.split_at_mut(q_cells)
    } else {
        (&mut [][..], &mut [][..])
    };
    let (r2_q, r2_rem) = if active2 {
        r2_s.split_at_mut(q_cells)
    } else {
        (&mut [][..], &mut [][..])
    };
    let (r3_q, r3_rem) = if active3 {
        r3_s.split_at_mut(q_cells)
    } else {
        (&mut [][..], &mut [][..])
    };

    // SAFETY: target has `neon`; each `chunks_exact_mut(16)` provides 16 cells (4 pixels x 4 sub-cells)
    // and each `chunks_exact_mut(4)` in remainder provides 4 cells (1 pixel x 4 sub-cells).
    unsafe {
        let zero = vdupq_n_s32(0);
        let v255 = vdupq_n_s32(255);
        let v255_u = vdupq_n_u32(255);
        let v8 = vdupq_n_u32(8);
        let vconst = vdupq_n_u32(const_sum);

        let (c0_q, _) = r0_q.as_chunks_mut::<16>();
        let (c1_q, _) = r1_q.as_chunks_mut::<16>();
        let (c2_q, _) = r2_q.as_chunks_mut::<16>();
        let (c3_q, _) = r3_q.as_chunks_mut::<16>();
        let mut c0_chunks = c0_q.iter_mut();
        let mut c1_chunks = c1_q.iter_mut();
        let mut c2_chunks = c2_q.iter_mut();
        let mut c3_chunks = c3_q.iter_mut();
        let [cov0, cov1, cov2, cov3] = covers;

        let (quad_chunks, _) = quads.as_chunks_mut::<4>();
        for d4 in quad_chunks {
            let mut acc0 = vdupq_n_u32(0);
            let mut acc1 = vdupq_n_u32(0);
            let mut acc2 = vdupq_n_u32(0);
            let mut acc3 = vdupq_n_u32(0);

            for (chunk, cov) in [
                (c0_chunks.next(), &mut *cov0),
                (c1_chunks.next(), &mut *cov1),
                (c2_chunks.next(), &mut *cov2),
                (c3_chunks.next(), &mut *cov3),
            ] {
                if let Some(ch) = chunk {
                    let base = ch.as_mut_ptr().cast::<i32>();
                    let s0 = vshrq_n_u32::<4>(vaddq_u32(
                        vreinterpretq_u32_s32(neon_sweep_4_cells::<FILL_NONZERO>(
                            base, cov, zero, v255,
                        )),
                        v8,
                    ));
                    let s1 = vshrq_n_u32::<4>(vaddq_u32(
                        vreinterpretq_u32_s32(neon_sweep_4_cells::<FILL_NONZERO>(
                            base.add(8),
                            cov,
                            zero,
                            v255,
                        )),
                        v8,
                    ));
                    let s2 = vshrq_n_u32::<4>(vaddq_u32(
                        vreinterpretq_u32_s32(neon_sweep_4_cells::<FILL_NONZERO>(
                            base.add(16),
                            cov,
                            zero,
                            v255,
                        )),
                        v8,
                    ));
                    let s3 = vshrq_n_u32::<4>(vaddq_u32(
                        vreinterpretq_u32_s32(neon_sweep_4_cells::<FILL_NONZERO>(
                            base.add(24),
                            cov,
                            zero,
                            v255,
                        )),
                        v8,
                    ));
                    acc0 = vaddq_u32(acc0, s0);
                    acc1 = vaddq_u32(acc1, s1);
                    acc2 = vaddq_u32(acc2, s2);
                    acc3 = vaddq_u32(acc3, s3);
                }
            }

            let ab = vpaddq_u32(acc0, acc1);
            let cd = vpaddq_u32(acc2, acc3);
            let sums = vaddq_u32(vpaddq_u32(ab, cd), vconst);
            let clamped = vminq_u32(sums, v255_u);
            let u16s = vqmovun_s32(vreinterpretq_s32_u32(clamped));
            let u8s = vmovn_u16(vcombine_u16(u16s, u16s));
            let packed = vget_lane_u32::<0>(vreinterpret_u32_u8(u8s));
            *d4 = packed.to_ne_bytes();
        }

        let (r0_c, _) = r0_rem.as_chunks_mut::<4>();
        let (r1_c, _) = r1_rem.as_chunks_mut::<4>();
        let (r2_c, _) = r2_rem.as_chunks_mut::<4>();
        let (r3_c, _) = r3_rem.as_chunks_mut::<4>();
        let mut rem0 = r0_c.iter_mut();
        let mut rem1 = r1_c.iter_mut();
        let mut rem2 = r2_c.iter_mut();
        let mut rem3 = r3_c.iter_mut();

        for out in rem_px {
            let mut acc = vdupq_n_u32(0);
            for (chunk, cov) in [
                (rem0.next(), &mut *cov0),
                (rem1.next(), &mut *cov1),
                (rem2.next(), &mut *cov2),
                (rem3.next(), &mut *cov3),
            ] {
                if let Some(ch) = chunk {
                    let s = vshrq_n_u32::<4>(vaddq_u32(
                        vreinterpretq_u32_s32(neon_sweep_4_cells::<FILL_NONZERO>(
                            ch.as_mut_ptr().cast::<i32>(),
                            cov,
                            zero,
                            v255,
                        )),
                        v8,
                    ));
                    acc = vaddq_u32(acc, s);
                }
            }
            let sum = vaddvq_u32(acc).saturating_add(const_sum);
            *out = sum.min(255).to_le_bytes()[0];
        }
    }
}

#[cfg(target_feature = "neon")]
pub(crate) fn add_u16_sat(dst: &mut [u16], val: u16) {
    use core::arch::aarch64::{vdupq_n_u16, vld1q_u16, vqaddq_u16, vst1q_u16};
    let (chunks, rem) = dst.as_chunks_mut::<8>();
    // SAFETY: target has `neon`; each `as_chunks_mut::<8>` slice has 8 `u16`s.
    unsafe {
        let v = vdupq_n_u16(val);
        for chunk in chunks {
            let ptr = chunk.as_mut_ptr();
            let cur = vld1q_u16(ptr);
            vst1q_u16(ptr, vqaddq_u16(cur, v));
        }
    }
    crate::scalar::add_u16_sat(rem, val);
}

#[cfg(target_feature = "neon")]
pub(crate) fn clamp_u16_to_u8_zero(dst: &mut [u8], src: &mut [u16]) {
    use core::arch::aarch64::{vdupq_n_u16, vld1q_u16, vqmovn_u16, vst1_u8, vst1q_u16};
    let n = dst.len().min(src.len());
    let (Some(dst_sub), Some(src_sub)) = (dst.get_mut(..n), src.get_mut(..n)) else {
        return;
    };
    let (dst_chunks, dst_rem) = dst_sub.as_chunks_mut::<8>();
    let (src_chunks, src_rem) = src_sub.as_chunks_mut::<8>();
    // SAFETY: target has `neon`; each chunk pair has 8 `u8`s and 8 `u16`s.
    unsafe {
        let zero = vdupq_n_u16(0);
        for (d, s) in dst_chunks.iter_mut().zip(src_chunks.iter_mut()) {
            let sp = s.as_mut_ptr();
            let vals = vld1q_u16(sp);
            vst1q_u16(sp, zero);
            vst1_u8(d.as_mut_ptr(), vqmovn_u16(vals));
        }
    }
    crate::scalar::clamp_u16_to_u8_zero(dst_rem, src_rem);
}

/// The coverage of the next 8 samples of a row of differences. The cells
/// become zero, and `carry` the value of the last sample in every lane.
#[cfg(target_feature = "neon")]
#[inline(always)]
fn sweep_8_deltas<const FILL_NONZERO: bool>(
    cells: &mut [i32; 8],
    carry: &mut core::arch::aarch64::int32x4_t,
) -> core::arch::aarch64::uint8x8_t {
    use core::arch::aarch64::{
        int32x4x2_t, vaddq_s32, vcombine_s16, vdupq_laneq_s32, vdupq_n_s32, veorq_s16, vextq_s32,
        vld1q_s32_x2, vmovn_u16, vqmovun_s16, vqshrn_n_s32, vreinterpretq_u16_s16, vshlq_n_s16,
        vshrn_n_s32, vshrq_n_s16, vst1q_s32_x2,
    };
    // SAFETY: the target has `neon` (this function is compiled only then);
    // the load and the store cover the 8 cells of the array.
    unsafe {
        let zero = vdupq_n_s32(0);
        let ld = vld1q_s32_x2(cells.as_ptr());
        vst1q_s32_x2(cells.as_mut_ptr(), int32x4x2_t(zero, zero));
        let a = vaddq_s32(ld.0, vextq_s32::<3>(zero, ld.0));
        let b = vaddq_s32(ld.1, vextq_s32::<3>(zero, ld.1));
        let a = vaddq_s32(a, vextq_s32::<2>(zero, a));
        let b = vaddq_s32(b, vextq_s32::<2>(zero, b));
        let b = vaddq_s32(b, vdupq_laneq_s32::<3>(a));
        let a = vaddq_s32(a, *carry);
        let b = vaddq_s32(b, *carry);
        *carry = vdupq_laneq_s32::<3>(b);
        if FILL_NONZERO {
            // Saturating to 16 bits keeps the sign and all values to 255.
            let q = vcombine_s16(vqshrn_n_s32::<9>(a), vqshrn_n_s32::<9>(b));
            vqmovun_s16(veorq_s16(q, vshrq_n_s16::<15>(q)))
        } else {
            let q = vcombine_s16(vshrn_n_s32::<9>(a), vshrn_n_s32::<9>(b));
            let odd = vshrq_n_s16::<15>(vshlq_n_s16::<7>(q));
            vmovn_u16(vreinterpretq_u16_s16(veorq_s16(q, odd)))
        }
    }
}

/// [`crate::scalar::sweep_deltas`].
#[cfg(target_feature = "neon")]
pub(crate) fn sweep_deltas(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    if !crate::scalar::deltas_fit(cells.len(), stride, dst.len(), width, rows, 1) {
        return;
    }
    if fill_nonzero {
        sweep_deltas_inner::<true>(cells, stride, dst, width, rows);
    } else {
        sweep_deltas_inner::<false>(cells, stride, dst, width, rows);
    }
}

#[cfg(target_feature = "neon")]
fn sweep_deltas_inner<const FILL_NONZERO: bool>(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
) {
    use core::arch::aarch64::{vdupq_n_s32, vst1_u8};
    let Some(cells) = cells.get_mut(..stride.wrapping_mul(rows)) else {
        return;
    };
    // A row writes its whole stride: the next rows and the slack after the
    // last one take what is past the width.
    let mut start = 0usize;
    for row in cells.chunks_exact_mut(stride).rev() {
        let (row, _) = row.as_chunks_mut::<8>();
        let Some(out) = dst.get_mut(start..start.wrapping_add(stride)) else {
            return;
        };
        let (out, _) = out.as_chunks_mut::<8>();
        // SAFETY: the target has `neon`.
        let mut carry = unsafe { vdupq_n_s32(0) };
        for (cells, out) in row.iter_mut().zip(out) {
            let bytes = sweep_8_deltas::<FILL_NONZERO>(cells, &mut carry);
            // SAFETY: the target has `neon`; `out` has 8 bytes.
            unsafe { vst1_u8(out.as_mut_ptr(), bytes) };
        }
        start = start.wrapping_add(width);
    }
}

/// [`crate::scalar::sweep_deltas_4x4`].
#[cfg(target_feature = "neon")]
pub(crate) fn sweep_deltas_4x4(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    if !crate::scalar::deltas_fit(cells.len(), stride, dst.len(), width, rows, 4) {
        return;
    }
    if fill_nonzero {
        sweep_deltas_4x4_inner::<true>(cells, stride, dst, width, rows);
    } else {
        sweep_deltas_4x4_inner::<false>(cells, stride, dst, width, rows);
    }
}

#[cfg(target_feature = "neon")]
fn sweep_deltas_4x4_inner<const FILL_NONZERO: bool>(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
) {
    use core::arch::aarch64::{
        vadd_u8, vcombine_u16, vdupq_n_s32, vget_lane_u16, vpadd_u8, vpaddl_u8, vqmovn_u16,
        vreinterpret_u16_u8, vrshr_n_u8,
    };
    let block_len = stride.wrapping_mul(4);
    let Some(cells) = cells.get_mut(..block_len.wrapping_mul(rows)) else {
        return;
    };
    let mut start = 0usize;
    for block in cells.chunks_exact_mut(block_len).rev() {
        let Some(out) = dst.get_mut(start..start.wrapping_add(stride / 4)) else {
            return;
        };
        let (out, _) = out.as_chunks_mut::<2>();
        let (r0, rest) = block.split_at_mut(stride);
        let (r1, rest) = rest.split_at_mut(stride);
        let (r2, r3) = rest.split_at_mut(stride);
        let (r0, _) = r0.as_chunks_mut::<8>();
        let (r1, _) = r1.as_chunks_mut::<8>();
        let (r2, _) = r2.as_chunks_mut::<8>();
        let (r3, _) = r3.as_chunks_mut::<8>();
        // SAFETY: the target has `neon`.
        let zero = unsafe { vdupq_n_s32(0) };
        let (mut c0, mut c1, mut c2, mut c3) = (zero, zero, zero, zero);
        for ((((r0, r1), r2), r3), out) in r0.iter_mut().zip(r1).zip(r2).zip(r3).zip(out) {
            let s0 = sweep_8_deltas::<FILL_NONZERO>(r0, &mut c0);
            let s1 = sweep_8_deltas::<FILL_NONZERO>(r1, &mut c1);
            let s2 = sweep_8_deltas::<FILL_NONZERO>(r2, &mut c2);
            let s3 = sweep_8_deltas::<FILL_NONZERO>(r3, &mut c3);
            // SAFETY: the target has `neon`; no memory is touched. A
            // sample is at most 16, so four are at most 64 and eight 128;
            // the last pairwise sum widens.
            let bytes = unsafe {
                let a = vadd_u8(vrshr_n_u8::<4>(s0), vrshr_n_u8::<4>(s1));
                let b = vadd_u8(vrshr_n_u8::<4>(s2), vrshr_n_u8::<4>(s3));
                let s = vadd_u8(a, b);
                let w = vpaddl_u8(vpadd_u8(s, s));
                vget_lane_u16::<0>(vreinterpret_u16_u8(vqmovn_u16(vcombine_u16(w, w))))
            };
            *out = bytes.to_ne_bytes();
        }
        start = start.wrapping_add(width);
    }
}
