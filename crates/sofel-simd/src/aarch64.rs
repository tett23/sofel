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
    let mut row_iter = cells.chunks_exact_mut(stride).rev();
    if width >= 16 && stride >= 24 && stride <= width.saturating_add(16) {
        while let Some(r0) = row_iter.next() {
            let Some(r1) = row_iter.next() else {
                let (row, _) = r0.as_chunks_mut::<8>();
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
                return;
            };
            let (c0, _) = r0.as_chunks_mut::<8>();
            let (c1, _) = r1.as_chunks_mut::<8>();
            let Some(out01) = dst.get_mut(start..start.wrapping_add(width).wrapping_add(stride))
            else {
                return;
            };
            let Some((first, tail1)) = out01.split_at_mut_checked(width.wrapping_add(16)) else {
                return;
            };
            let Some(first0) = first.get_mut(..stride) else {
                return;
            };
            let (o0, _) = first0.as_chunks_mut::<8>();
            let (o1_tail, _) = tail1.as_chunks_mut::<8>();
            let [c0_0, c0_1, c0_tail @ ..] = c0 else {
                return;
            };
            let [c1_0, c1_1, c1_tail @ ..] = c1 else {
                return;
            };
            let [o0_0, o0_1, o0_tail @ ..] = o0 else {
                return;
            };
            if o1_tail.len() < o0_tail.len() {
                return;
            }
            // SAFETY: the target has `neon`.
            let (mut carry0, mut carry1) = unsafe { (vdupq_n_s32(0), vdupq_n_s32(0)) };
            // Row 0's slack covers at most `width..width+9`, overlapping only
            // the first two 8-byte chunks of row 1; defer those two stores
            // until row 0 finishes so both carry chains run in parallel.
            let b0_0 = sweep_8_deltas::<FILL_NONZERO>(c0_0, &mut carry0);
            let b0_1 = sweep_8_deltas::<FILL_NONZERO>(c0_1, &mut carry0);
            let b1_0 = sweep_8_deltas::<FILL_NONZERO>(c1_0, &mut carry1);
            let b1_1 = sweep_8_deltas::<FILL_NONZERO>(c1_1, &mut carry1);
            // SAFETY: `o0_0` and `o0_1` each have 8 bytes.
            unsafe {
                vst1_u8(o0_0.as_mut_ptr(), b0_0);
                vst1_u8(o0_1.as_mut_ptr(), b0_1);
            }
            for ((cell0, out0), (cell1, out1)) in c0_tail
                .iter_mut()
                .zip(o0_tail)
                .zip(c1_tail.iter_mut().zip(o1_tail))
            {
                let b0 = sweep_8_deltas::<FILL_NONZERO>(cell0, &mut carry0);
                let b1 = sweep_8_deltas::<FILL_NONZERO>(cell1, &mut carry1);
                // SAFETY: `out0` and `out1` each have 8 bytes in disjoint slices.
                unsafe {
                    vst1_u8(out0.as_mut_ptr(), b0);
                    vst1_u8(out1.as_mut_ptr(), b1);
                }
            }
            let Some(first1) = first.get_mut(width..) else {
                return;
            };
            let (o1_head, _) = first1.as_chunks_mut::<8>();
            let [o1_0, o1_1, ..] = o1_head else {
                return;
            };
            // SAFETY: row 0 is complete; `o1_0` and `o1_1` have 8 bytes each.
            unsafe {
                vst1_u8(o1_0.as_mut_ptr(), b1_0);
                vst1_u8(o1_1.as_mut_ptr(), b1_1);
            }
            start = start.wrapping_add(width.wrapping_mul(2));
        }
    }
    for row in row_iter {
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

/// How to read the deltas of four points: for each lane, where its two
/// bytes are, the low one first (0xFF for a byte that is 0), and all ones
/// if the delta is negated.
#[cfg(target_feature = "neon")]
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct Deltas {
    shuffle: [u8; 8],
    negated: [i16; 4],
}

/// [`Deltas`] and the number of bytes for the four 2-bit codes of an
/// index, the first point lowest. Bit 0 of a code is the short-vector
/// flag, bit 1 the same-or-positive flag.
#[cfg(target_feature = "neon")]
static DELTAS: ([Deltas; 256], [u8; 256]) = {
    let mut deltas = [Deltas {
        shuffle: [0xFF; 8],
        negated: [0; 4],
    }; 256];
    let mut sizes = [0u8; 256];
    let mut index = 0u8;
    loop {
        let mut at = 0u8;
        let mut lane = 0usize;
        while lane < 4 {
            let code = (index >> lane.wrapping_mul(2)) & 3;
            // Below 256 entries, 4 lanes and 8 bytes.
            #[allow(clippy::indexing_slicing)]
            {
                let entry = &mut deltas[index as usize];
                let low = lane.wrapping_mul(2);
                match code {
                    0 => {
                        entry.shuffle[low] = at.wrapping_add(1);
                        entry.shuffle[low.wrapping_add(1)] = at;
                        at = at.wrapping_add(2);
                    }
                    1 | 3 => {
                        entry.shuffle[low] = at;
                        if code == 1 {
                            entry.negated[lane] = -1;
                        }
                        at = at.wrapping_add(1);
                    }
                    _ => {}
                }
            }
            lane = lane.wrapping_add(1);
        }
        #[allow(clippy::indexing_slicing)]
        {
            sizes[index as usize] = at;
        }
        if index == u8::MAX {
            break (deltas, sizes);
        }
        index = index.wrapping_add(1);
    }
};

/// The running sums of `glyf` coordinate deltas, four points at a time.
#[cfg(target_feature = "neon")]
#[inline]
pub(crate) fn glyf_coordinates(
    flags: &[[u8; 4]],
    axis: crate::Axis,
    data: &[u8],
    out: &mut [[i32; 4]],
) -> usize {
    use core::arch::aarch64::{
        vaddq_s32, vdupq_laneq_s32, vdupq_n_s32, veor_s16, vextq_s32, vld1_s16, vld1_u8,
        vreinterpret_s16_u8, vst1q_s32, vsubl_s16, vtbl1_u8,
    };

    #[cold]
    #[inline(never)]
    fn tail_short(data: &[u8], at: usize) -> [u8; 8] {
        let rem = data.get(at..).unwrap_or(&[]);
        let len = rem.len().min(7);
        let mut word = 0u64;
        for &b in rem.get(..len).unwrap_or(&[]).iter().rev() {
            word = (word << 8) | u64::from(b);
        }
        word.to_le_bytes()
    }

    #[inline]
    fn tail(data: &[u8], at: usize) -> [u8; 8] {
        // From the last eight bytes of all, if there are so many.
        if let Some((before, last)) = data.split_last_chunk::<8>()
            && let Some(past) = at.checked_sub(before.len())
        {
            let bits = past.min(8).wrapping_mul(8);
            let last = u128::from(u64::from_le_bytes(*last)) >> bits;
            let [a, b, c, d, e, f, g, h, ..] = last.to_le_bytes();
            return [a, b, c, d, e, f, g, h];
        }
        tail_short(data, at)
    }

    let bit = axis.bit();
    let (deltas, sizes) = &DELTAS;
    let mut at = 0usize;
    // SAFETY: the target has the `neon` feature; the call reads no memory.
    let zero = unsafe { vdupq_n_s32(0) };
    let mut last = zero;
    for (flags, out) in flags.iter().zip(out) {
        let flags = u32::from_le_bytes(*flags) >> bit;
        let codes = (flags & 0x0101_0101) | ((flags >> 2) & 0x0202_0202);
        // The fields of the product do not overlap: the top byte has the
        // four codes.
        let index = codes.wrapping_mul(0x0104_1040).to_le_bytes()[3];
        #[allow(clippy::indexing_slicing)] // A u8 below 256 entries.
        let (delta, size) = (&deltas[usize::from(index)], sizes[usize::from(index)]);
        let bytes = match data.get(at..).and_then(|d| d.first_chunk::<8>()) {
            Some(bytes) => *bytes,
            None => tail(data, at),
        };
        at = at.saturating_add(usize::from(size));
        // SAFETY: the target has the `neon` feature. The loads read the
        // arrays of 8 bytes `bytes`, `delta.shuffle` and `delta.negated`,
        // and the store writes the array of 16 bytes `out`.
        unsafe {
            let words = vreinterpret_s16_u8(vtbl1_u8(
                vld1_u8(bytes.as_ptr()),
                vld1_u8(delta.shuffle.as_ptr()),
            ));
            let negated = vld1_s16(delta.negated.as_ptr());
            let sums = vsubl_s16(veor_s16(words, negated), negated);
            let sums = vaddq_s32(sums, vextq_s32::<3>(zero, sums));
            let sums = vaddq_s32(sums, vextq_s32::<2>(zero, sums));
            let sums = vaddq_s32(sums, last);
            last = vdupq_laneq_s32::<3>(sums);
            vst1q_s32(out.as_mut_ptr(), sums);
        }
    }
    at
}

/// Eight packed deltas of `gvar`, without a branch on their kind.
#[cfg(target_feature = "neon")]
#[inline]
pub(crate) fn packed_deltas(window: &[u8; 16], zero: bool, words: bool, out: &mut [i32; 8]) {
    use core::arch::aarch64::{
        vandq_s16, vbslq_s16, vdupq_n_s16, vdupq_n_u16, vget_low_s8, vget_low_s16, vld1q_u8,
        vmovl_high_s16, vmovl_s8, vmovl_s16, vreinterpretq_s8_u8, vreinterpretq_s16_u8, vrev16q_u8,
        vst1q_s32,
    };
    let as_words = u16::from(words).wrapping_neg();
    let kept = i16::from(zero).wrapping_sub(1);
    // SAFETY: the target has the `neon` feature. The load reads the 16 bytes
    // of `window`, the stores write the two halves of `out`.
    unsafe {
        let bytes = vld1q_u8(window.as_ptr());
        let word = vreinterpretq_s16_u8(vrev16q_u8(bytes));
        let byte = vmovl_s8(vget_low_s8(vreinterpretq_s8_u8(bytes)));
        let deltas = vbslq_s16(vdupq_n_u16(as_words), word, byte);
        let deltas = vandq_s16(deltas, vdupq_n_s16(kept));
        let (low, high) = out.split_at_mut(4);
        vst1q_s32(low.as_mut_ptr(), vmovl_s16(vget_low_s16(deltas)));
        vst1q_s32(high.as_mut_ptr(), vmovl_high_s16(deltas));
    }
}

/// The bounds of points, eight at a time.
#[cfg(target_feature = "neon")]
#[inline]
pub(crate) fn point_bounds(first: [f32; 2], points: &[[f32; 2]]) -> [f32; 4] {
    use core::arch::aarch64::{
        vcombine_f32, vget_high_f32, vget_low_f32, vld1_f32, vld1q_f32, vmaxnm_f32, vmaxnmq_f32,
        vminnm_f32, vminnmq_f32, vst1q_f32,
    };
    let (blocks, rest) = points.as_chunks::<4>();
    let mut out = [0.0; 4];
    // SAFETY: the target has the `neon` feature. The loads read arrays of
    // two and four `f32`, the store writes the four of `out`.
    unsafe {
        let start = vld1_f32(first.as_ptr());
        let both = vcombine_f32(start, start);
        let (mut min_a, mut max_a, mut min_b, mut max_b) = (both, both, both, both);
        for block in blocks {
            let &[[a, b, c, d], [e, f, g, h]] = halves(block);
            let (p, q) = (
                vld1q_f32([a, b, c, d].as_ptr()),
                vld1q_f32([e, f, g, h].as_ptr()),
            );
            min_a = vminnmq_f32(min_a, p);
            max_a = vmaxnmq_f32(max_a, p);
            min_b = vminnmq_f32(min_b, q);
            max_b = vmaxnmq_f32(max_b, q);
        }
        let (min, max) = (vminnmq_f32(min_a, min_b), vmaxnmq_f32(max_a, max_b));
        let mut min = vminnm_f32(vget_low_f32(min), vget_high_f32(min));
        let mut max = vmaxnm_f32(vget_low_f32(max), vget_high_f32(max));
        for point in rest {
            let p = vld1_f32(point.as_ptr());
            min = vminnm_f32(min, p);
            max = vmaxnm_f32(max, p);
        }
        vst1q_f32(out.as_mut_ptr(), vcombine_f32(min, max));
    }
    out
}

/// Two points in each half.
#[cfg(target_feature = "neon")]
#[inline]
fn halves(block: &[[f32; 2]; 4]) -> &[[f32; 4]; 2] {
    match block.as_flattened().as_chunks::<4>().0.first_chunk::<2>() {
        Some(halves) => halves,
        None => &[[0.0; 4]; 2],
    }
}

/// Blends one row of coverage `line` in straight `bgra` over premultiplied
/// BGRA pixels `out` using NEON `vmlal_u8` / `vmlal_high_u8` and
/// `vsraq_n_u16::<8>` evaluating `(t + 1 + ((t + 1) >> 8)) >> 8`.
#[cfg(target_feature = "neon")]
pub(crate) fn blend_bgra_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    if bgra[3] == 0 {
        return;
    }
    if bgra[3] == 255 {
        blend_bgra_row_inner::<true>(line, out, bgra);
    } else {
        blend_bgra_row_inner::<false>(line, out, bgra);
    }
}

#[cfg(target_feature = "neon")]
#[inline]
fn blend_bgra_row_inner<const ALPHA_255: bool>(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    use core::arch::aarch64::{
        vaddq_u8, vcombine_u8, vdup_n_u8, vdupq_n_u16, veorq_u8, vget_low_u8, vld1_u8, vld1q_u8,
        vmlal_high_u8, vmlal_u8, vqtbl1q_u8, vshrn_high_n_u16, vshrn_n_u16, vsraq_n_u16, vst1q_u8,
    };
    const TBL_LO: [u8; 16] = [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3];
    const TBL_HI: [u8; 16] = [4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7];

    let n = line.len().min(out.len() / 4);
    let (Some(line_sub), Some(out_sub)) = (line.get(..n), out.get_mut(..n.saturating_mul(4)))
    else {
        return;
    };
    let (l8, l_rem) = line_sub.as_chunks::<8>();
    let (o8, o_rem) = out_sub.as_chunks_mut::<32>();
    let [b, g, r, alpha] = bgra;
    let src_arr = [b, g, r, 255, b, g, r, 255, b, g, r, 255, b, g, r, 255];

    // SAFETY: target has `neon`; each chunk provides 8 `u8` coverages and 32 `u8` output bytes,
    // and each table/constant load reads a 16-byte array.
    unsafe {
        let ones = vdupq_n_u16(1);
        let v255 = vdup_n_u8(255);
        let v255_q = vcombine_u8(v255, v255);
        let v_alpha = vdup_n_u8(alpha);
        let src_q = vld1q_u8(src_arr.as_ptr());
        let tbl_lo = vld1q_u8(TBL_LO.as_ptr());
        let tbl_hi = vld1q_u8(TBL_HI.as_ptr());

        for (aa8_arr, out32) in l8.iter().zip(o8.iter_mut()) {
            if u64::from_ne_bytes(*aa8_arr) == 0 {
                continue;
            }
            let aa8 = vld1_u8(aa8_arr.as_ptr());
            let fa8 = if ALPHA_255 {
                aa8
            } else {
                let t1 = vmlal_u8(ones, aa8, v_alpha);
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(t1, t1))
            };
            let fa_q = vcombine_u8(fa8, fa8);
            let fa_03 = vqtbl1q_u8(fa_q, tbl_lo);
            let fa_47 = vqtbl1q_u8(fa_q, tbl_hi);
            let ba2_03 = veorq_u8(fa_03, v255_q);
            let ba2_47 = veorq_u8(fa_47, v255_q);

            let ptr = out32.as_mut_ptr();
            let dst0 = vld1q_u8(ptr);
            let dst1 = vld1q_u8(ptr.add(16));

            let fg0_lo = vmlal_u8(ones, vget_low_u8(src_q), vget_low_u8(fa_03));
            let fg0_hi = vmlal_high_u8(ones, src_q, fa_03);
            let fg0 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(fg0_lo, fg0_lo)),
                vsraq_n_u16::<8>(fg0_hi, fg0_hi),
            );
            let bg0_lo = vmlal_u8(ones, vget_low_u8(dst0), vget_low_u8(ba2_03));
            let bg0_hi = vmlal_high_u8(ones, dst0, ba2_03);
            let bg0 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(bg0_lo, bg0_lo)),
                vsraq_n_u16::<8>(bg0_hi, bg0_hi),
            );
            vst1q_u8(ptr, vaddq_u8(bg0, fg0));

            let fg1_lo = vmlal_u8(ones, vget_low_u8(src_q), vget_low_u8(fa_47));
            let fg1_hi = vmlal_high_u8(ones, src_q, fa_47);
            let fg1 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(fg1_lo, fg1_lo)),
                vsraq_n_u16::<8>(fg1_hi, fg1_hi),
            );
            let bg1_lo = vmlal_u8(ones, vget_low_u8(dst1), vget_low_u8(ba2_47));
            let bg1_hi = vmlal_high_u8(ones, dst1, ba2_47);
            let bg1 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(bg1_lo, bg1_lo)),
                vsraq_n_u16::<8>(bg1_hi, bg1_hi),
            );
            vst1q_u8(ptr.add(16), vaddq_u8(bg1, fg1));
        }

        let (l4, l_tail) = l_rem.as_chunks::<4>();
        let (o4, o_tail) = o_rem.as_chunks_mut::<16>();
        for (aa4_arr, out16) in l4.iter().zip(o4.iter_mut()) {
            if u32::from_ne_bytes(*aa4_arr) == 0 {
                continue;
            }
            let buf = [aa4_arr[0], aa4_arr[1], aa4_arr[2], aa4_arr[3], 0, 0, 0, 0];
            let aa8 = vld1_u8(buf.as_ptr());
            let fa8 = if ALPHA_255 {
                aa8
            } else {
                let t1 = vmlal_u8(ones, aa8, v_alpha);
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(t1, t1))
            };
            let fa_03 = vqtbl1q_u8(vcombine_u8(fa8, fa8), tbl_lo);
            let ba2_03 = veorq_u8(fa_03, v255_q);
            let ptr = out16.as_mut_ptr();
            let dst0 = vld1q_u8(ptr);
            let fg0_lo = vmlal_u8(ones, vget_low_u8(src_q), vget_low_u8(fa_03));
            let fg0_hi = vmlal_high_u8(ones, src_q, fa_03);
            let fg0 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(fg0_lo, fg0_lo)),
                vsraq_n_u16::<8>(fg0_hi, fg0_hi),
            );
            let bg0_lo = vmlal_u8(ones, vget_low_u8(dst0), vget_low_u8(ba2_03));
            let bg0_hi = vmlal_high_u8(ones, dst0, ba2_03);
            let bg0 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(bg0_lo, bg0_lo)),
                vsraq_n_u16::<8>(bg0_hi, bg0_hi),
            );
            vst1q_u8(ptr, vaddq_u8(bg0, fg0));
        }

        crate::scalar::blend_bgra_row(l_tail, o_tail, bgra);
    }
}

/// Writes one first-layer row of coverage `line` in straight `bgra` into
/// premultiplied BGRA `out` using NEON `vmlal_u8` / `vmlal_high_u8` and
/// `vsraq_n_u16::<8>` evaluating `(t + 1 + ((t + 1) >> 8)) >> 8`.
#[cfg(target_feature = "neon")]
pub(crate) fn blend_bgra_first_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    if bgra[3] == 0 {
        let n = line.len().min(out.len() / 4).saturating_mul(4);
        if let Some(dst) = out.get_mut(..n) {
            dst.fill(0);
        }
        return;
    }
    if bgra[3] == 255 {
        blend_bgra_first_row_inner::<true>(line, out, bgra);
    } else {
        blend_bgra_first_row_inner::<false>(line, out, bgra);
    }
}

#[cfg(target_feature = "neon")]
#[inline]
fn blend_bgra_first_row_inner<const ALPHA_255: bool>(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    use core::arch::aarch64::{
        vcombine_u8, vdup_n_u8, vdupq_n_u8, vdupq_n_u16, vget_low_u8, vld1_u8, vld1q_u8,
        vmlal_high_u8, vmlal_u8, vqtbl1q_u8, vshrn_high_n_u16, vshrn_n_u16, vsraq_n_u16, vst1q_u8,
    };
    const TBL_LO: [u8; 16] = [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3];
    const TBL_HI: [u8; 16] = [4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7];

    let n = line.len().min(out.len() / 4);
    let (Some(line_sub), Some(out_sub)) = (line.get(..n), out.get_mut(..n.saturating_mul(4)))
    else {
        return;
    };
    let (l8, l_rem) = line_sub.as_chunks::<8>();
    let (o8, o_rem) = out_sub.as_chunks_mut::<32>();
    let [b, g, r, alpha] = bgra;
    let src_arr = [b, g, r, 255, b, g, r, 255, b, g, r, 255, b, g, r, 255];

    // SAFETY: target has `neon`; each chunk provides 8 `u8` coverages and 32 `u8` output bytes,
    // and each table/constant load reads a 16-byte array.
    unsafe {
        let ones = vdupq_n_u16(1);
        let zero = vdupq_n_u8(0);
        let v_alpha = vdup_n_u8(alpha);
        let src_q = vld1q_u8(src_arr.as_ptr());
        let tbl_lo = vld1q_u8(TBL_LO.as_ptr());
        let tbl_hi = vld1q_u8(TBL_HI.as_ptr());

        for (aa8_arr, out32) in l8.iter().zip(o8.iter_mut()) {
            let ptr = out32.as_mut_ptr();
            if u64::from_ne_bytes(*aa8_arr) == 0 {
                vst1q_u8(ptr, zero);
                vst1q_u8(ptr.add(16), zero);
                continue;
            }
            let aa8 = vld1_u8(aa8_arr.as_ptr());
            let fa8 = if ALPHA_255 {
                aa8
            } else {
                let t1 = vmlal_u8(ones, aa8, v_alpha);
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(t1, t1))
            };
            let fa_q = vcombine_u8(fa8, fa8);
            let fa_03 = vqtbl1q_u8(fa_q, tbl_lo);
            let fa_47 = vqtbl1q_u8(fa_q, tbl_hi);

            let fg0_lo = vmlal_u8(ones, vget_low_u8(src_q), vget_low_u8(fa_03));
            let fg0_hi = vmlal_high_u8(ones, src_q, fa_03);
            let fg0 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(fg0_lo, fg0_lo)),
                vsraq_n_u16::<8>(fg0_hi, fg0_hi),
            );
            vst1q_u8(ptr, fg0);

            let fg1_lo = vmlal_u8(ones, vget_low_u8(src_q), vget_low_u8(fa_47));
            let fg1_hi = vmlal_high_u8(ones, src_q, fa_47);
            let fg1 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(fg1_lo, fg1_lo)),
                vsraq_n_u16::<8>(fg1_hi, fg1_hi),
            );
            vst1q_u8(ptr.add(16), fg1);
        }

        let (l4, l_tail) = l_rem.as_chunks::<4>();
        let (o4, o_tail) = o_rem.as_chunks_mut::<16>();
        for (aa4_arr, out16) in l4.iter().zip(o4.iter_mut()) {
            let ptr = out16.as_mut_ptr();
            if u32::from_ne_bytes(*aa4_arr) == 0 {
                vst1q_u8(ptr, zero);
                continue;
            }
            let buf = [aa4_arr[0], aa4_arr[1], aa4_arr[2], aa4_arr[3], 0, 0, 0, 0];
            let aa8 = vld1_u8(buf.as_ptr());
            let fa8 = if ALPHA_255 {
                aa8
            } else {
                let t1 = vmlal_u8(ones, aa8, v_alpha);
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(t1, t1))
            };
            let fa_03 = vqtbl1q_u8(vcombine_u8(fa8, fa8), tbl_lo);
            let fg0_lo = vmlal_u8(ones, vget_low_u8(src_q), vget_low_u8(fa_03));
            let fg0_hi = vmlal_high_u8(ones, src_q, fa_03);
            let fg0 = vshrn_high_n_u16::<8>(
                vshrn_n_u16::<8>(vsraq_n_u16::<8>(fg0_lo, fg0_lo)),
                vsraq_n_u16::<8>(fg0_hi, fg0_hi),
            );
            vst1q_u8(ptr, fg0);
        }

        crate::scalar::blend_bgra_first_row(l_tail, o_tail, bgra);
    }
}
