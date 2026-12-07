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

/// `coverage_row` in NEON steps ([`crate::coverage_blocks`]).
#[cfg(target_feature = "neon")]
pub(crate) fn coverage_row(dst: &mut [u8], cells: &[[i64; 2]]) {
    crate::coverage_blocks::coverage_row(dst, cells, coverage_step);
}

/// Eight pixels of `coverage_row` from the coverage `cover`; returns the
/// coverage after them.
#[cfg(target_feature = "neon")]
#[inline(always)]
fn coverage_step(d: &mut [u8; 8], cells: &[[i64; 2]; 8], cover: i64) -> i64 {
    use core::arch::aarch64::{
        int64x2_t, int64x2x2_t, vabsq_s64, vaddq_s64, vaddq_u32, vbslq_s64, vcltq_s64,
        vcombine_s32, vcombine_u16, vdupq_laneq_s64, vdupq_n_s64, vdupq_n_u32, vextq_s64,
        vget_high_u16, vget_low_u16, vgetq_lane_s64, vld1_u8, vld2q_s64, vmovl_u8, vmovl_u16,
        vmovn_s64, vmovn_u16, vmovn_u32, vmulq_u32, vreinterpretq_u32_s32, vshlq_n_s64,
        vshrq_n_s64, vshrq_n_u32, vst1_u8, vsubq_s64,
    };
    let [c0, c1, c2, c3, c4, c5, c6, c7] = *cells;
    let pairs = [[c0, c1], [c2, c3], [c4, c5], [c6, c7]];
    // SAFETY: the target has `neon` (this function is compiled only
    // then); each vld2q_s64 reads the four i64 of a pair of cells, and
    // vld1_u8 and vst1_u8 read and write the eight bytes of `d`.
    unsafe {
        let zero = vdupq_n_s64(0);
        let [l0, l1, l2, l3] =
            pairs.map(|pair| -> int64x2x2_t { vld2q_s64(pair.as_ptr().cast::<i64>()) });
        // [c0, c0 + c1] within each pair.
        let local = |ch: int64x2_t| vaddq_s64(ch, vextq_s64::<1>(zero, ch));
        let p0 = local(l0.0);
        let p1 = vaddq_s64(local(l1.0), vdupq_laneq_s64::<1>(p0));
        let p2 = vaddq_s64(local(l2.0), vdupq_laneq_s64::<1>(p1));
        let p3 = vaddq_s64(local(l3.0), vdupq_laneq_s64::<1>(p2));
        let carry = vdupq_n_s64(cover);
        let limit = vdupq_n_s64(131_072);
        let coverage = |prefix: int64x2_t, area: int64x2_t| {
            let v = vabsq_s64(vsubq_s64(vshlq_n_s64::<9>(vaddq_s64(prefix, carry)), area));
            let v = vbslq_s64(vcltq_s64(v, limit), v, limit);
            let v = vsubq_s64(vshlq_n_s64::<8>(v), v);
            vmovn_s64(vshrq_n_s64::<17>(vaddq_s64(v, vdupq_n_s64(65_536))))
        };
        let low = vreinterpretq_u32_s32(vcombine_s32(coverage(p0, l0.1), coverage(p1, l1.1)));
        let high = vreinterpretq_u32_s32(vcombine_s32(coverage(p2, l2.1), coverage(p3, l3.1)));
        let bytes = vmovl_u8(vld1_u8(d.as_ptr()));
        let scale = |d: core::arch::aarch64::uint32x4_t, cov| {
            vshrq_n_u32::<8>(vaddq_u32(vmulq_u32(d, cov), vdupq_n_u32(255)))
        };
        let low = scale(vmovl_u16(vget_low_u16(bytes)), low);
        let high = scale(vmovl_u16(vget_high_u16(bytes)), high);
        vst1_u8(
            d.as_mut_ptr(),
            vmovn_u16(vcombine_u16(vmovn_u32(low), vmovn_u32(high))),
        );
        vgetq_lane_s64::<1>(vaddq_s64(p3, carry))
    }
}
