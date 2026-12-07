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

/// `coverage_row` in simd128 steps ([`crate::coverage_blocks`]).
pub(crate) fn coverage_row(dst: &mut [u8], cells: &[[i64; 2]]) {
    crate::coverage_blocks::coverage_row(dst, cells, coverage_step);
}

/// Eight pixels of `coverage_row` from the coverage `cover`; returns the
/// coverage after them.
#[inline(always)]
fn coverage_step(d: &mut [u8; 8], cells: &[[i64; 2]; 8], cover: i64) -> i64 {
    use core::arch::wasm32::{
        i8x16_shuffle, i32x4_add, i32x4_mul, i32x4_shuffle, i64x2, i64x2_abs, i64x2_add,
        i64x2_extract_lane, i64x2_lt, i64x2_shl, i64x2_shr, i64x2_shuffle, i64x2_splat, i64x2_sub,
        u16x8_extend_low_u8x16, u32x4_extend_high_u16x8, u32x4_extend_low_u16x8, u32x4_shr,
        u32x4_splat, u64x2, u64x2_extract_lane, v128, v128_bitselect,
    };
    let [c0, c1, c2, c3, c4, c5, c6, c7] = (*cells).map(|[change, area]| i64x2(change, area));
    let zero = i64x2_splat(0);
    // The changes and the areas of a pair of cells.
    let split = |x: v128, y: v128| (i64x2_shuffle::<0, 2>(x, y), i64x2_shuffle::<1, 3>(x, y));
    let [(h0, a0), (h1, a1), (h2, a2), (h3, a3)] =
        [split(c0, c1), split(c2, c3), split(c4, c5), split(c6, c7)];
    // [c0, c0 + c1] within each pair, and the last lane of a pair twice.
    let local = |ch: v128| i64x2_add(ch, i64x2_shuffle::<2, 0>(ch, zero));
    let last = |p: v128| i64x2_shuffle::<1, 1>(p, p);
    let p0 = local(h0);
    let p1 = i64x2_add(local(h1), last(p0));
    let p2 = i64x2_add(local(h2), last(p1));
    let p3 = i64x2_add(local(h3), last(p2));
    let carry = i64x2_splat(cover);
    let limit = i64x2_splat(131_072);
    let coverage = |prefix: v128, area: v128| {
        let v = i64x2_abs(i64x2_sub(i64x2_shl(i64x2_add(prefix, carry), 9), area));
        let v = v128_bitselect(v, limit, i64x2_lt(v, limit));
        let v = i64x2_sub(i64x2_shl(v, 8), v);
        i64x2_shr(i64x2_add(v, i64x2_splat(65_536)), 17)
    };
    // The low 32 bits of each lane, as `as u32` takes them.
    let low = i32x4_shuffle::<0, 2, 4, 6>(coverage(p0, a0), coverage(p1, a1));
    let high = i32x4_shuffle::<0, 2, 4, 6>(coverage(p2, a2), coverage(p3, a3));
    let bytes = u16x8_extend_low_u8x16(u64x2(u64::from_le_bytes(*d), 0));
    let scale = |d: v128, cov: v128| u32x4_shr(i32x4_add(i32x4_mul(d, cov), u32x4_splat(255)), 8);
    let low = scale(u32x4_extend_low_u16x8(bytes), low);
    let high = scale(u32x4_extend_high_u16x8(bytes), high);
    // The low byte of each lane, as `as u8` takes it.
    let out = i8x16_shuffle::<0, 4, 8, 12, 16, 20, 24, 28, 0, 0, 0, 0, 0, 0, 0, 0>(low, high);
    *d = u64x2_extract_lane::<0>(out).to_le_bytes();
    i64x2_extract_lane::<1>(i64x2_add(p3, carry))
}
