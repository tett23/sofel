//! The kernels for wasm32 with simd128.

/// Adler-32 from simd128 block sums ([`crate::adler_blocks`]).
pub(crate) fn adler32(data: &[u8]) -> u32 {
    crate::adler_blocks::adler32(data, adler_sums)
}

/// The [`crate::adler_blocks::Sums`] of `blocks`, in four `u32` lanes.
fn adler_sums(blocks: &[[u8; 16]]) -> crate::adler_blocks::Sums {
    use core::arch::wasm32::{
        i32x4_add, i32x4_dot_i16x8, u16x8, u16x8_extadd_pairwise_u8x16, u16x8_extend_high_u8x16,
        u16x8_extend_low_u8x16, u32x4_extadd_pairwise_u16x8, u32x4_extract_lane, u32x4_splat, v128,
        v128_load,
    };
    let w_low = u16x8(16, 15, 14, 13, 12, 11, 10, 9);
    let w_high = u16x8(8, 7, 6, 5, 4, 3, 2, 1);
    let zero = u32x4_splat(0);
    let (s, p, w) = blocks.iter().fold((zero, zero, zero), |(s, p, w), block| {
        // SAFETY: the target has simd128 (this module is compiled only
        // then), and the load reads the 16 bytes of `block`; wasm loads
        // need no alignment.
        let x = unsafe { v128_load(block.as_ptr().cast::<v128>()) };
        let p = i32x4_add(p, s);
        let s = i32x4_add(
            s,
            u32x4_extadd_pairwise_u16x8(u16x8_extadd_pairwise_u8x16(x)),
        );
        let t = i32x4_add(
            i32x4_dot_i16x8(u16x8_extend_low_u8x16(x), w_low),
            i32x4_dot_i16x8(u16x8_extend_high_u8x16(x), w_high),
        );
        (s, p, i32x4_add(w, t))
    });
    let total = |v: v128| {
        u32x4_extract_lane::<0>(v)
            .wrapping_add(u32x4_extract_lane::<1>(v))
            .wrapping_add(u32x4_extract_lane::<2>(v))
            .wrapping_add(u32x4_extract_lane::<3>(v))
    };
    crate::adler_blocks::Sums {
        bytes: total(s),
        prefixes: total(p),
        weighted: total(w),
    }
}
