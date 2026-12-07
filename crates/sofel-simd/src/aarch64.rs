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
