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

/// Evaluates 4 `[cover, area]` cells in simd128, zeroes them, updates `cover`,
/// and returns 4 `i32` coverage values in `0..=255`.
///
/// # Safety
/// `ptr` must be valid for reading and writing 32 bytes, and simd128 is enabled.
#[inline(always)]
unsafe fn wasm_sweep_4_cells<const FILL_NONZERO: bool>(
    ptr: *mut core::arch::wasm32::v128,
    cover: &mut i32,
    zero: core::arch::wasm32::v128,
    v255: core::arch::wasm32::v128,
) -> core::arch::wasm32::v128 {
    use core::arch::wasm32::{
        i32x4_add, i32x4_extract_lane, i32x4_min, i32x4_shl, i32x4_shr, i32x4_shuffle, i32x4_splat,
        i32x4_sub, v128_and, v128_load, v128_store, v128_xor,
    };
    // SAFETY: caller guarantees `ptr` points to 32 valid bytes and simd128 is enabled.
    unsafe {
        let ab0 = v128_load(ptr);
        let ab1 = v128_load(ptr.add(1));
        v128_store(ptr, zero);
        v128_store(ptr.add(1), zero);

        let c_vec = i32x4_shuffle::<0, 2, 4, 6>(ab0, ab1);
        let a_vec = i32x4_shuffle::<1, 3, 5, 7>(ab0, ab1);

        let c_scaled = i32x4_shl(c_vec, 9);
        let t = i32x4_add(c_scaled, i32x4_shuffle::<4, 0, 1, 2>(c_scaled, zero));
        let p = i32x4_add(t, i32x4_shuffle::<4, 5, 0, 1>(t, zero));
        let covers = i32x4_add(p, i32x4_splat(*cover));
        *cover = i32x4_extract_lane::<3>(covers);

        let areas = i32x4_sub(covers, a_vec);
        let q = i32x4_shr(areas, 9);
        if FILL_NONZERO {
            let mask = i32x4_shr(q, 31);
            i32x4_min(v128_xor(q, mask), v255)
        } else {
            let mask = i32x4_shr(i32x4_shl(q, 23), 31);
            v128_and(v128_xor(q, mask), v255)
        }
    }
}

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

fn sweep_cells_inner<const FILL_NONZERO: bool>(
    cells: &mut [[i32; 2]],
    dst: &mut [u8],
    mut cover: i32,
) -> i32 {
    use core::arch::wasm32::{
        i32x4_extract_lane, i32x4_splat, u8x16_narrow_i16x8, u16x8_narrow_i32x4, v128,
    };
    let n = cells.len().min(dst.len());
    let (Some(cells_sub), Some(dst_sub)) = (cells.get_mut(..n), dst.get_mut(..n)) else {
        return cover;
    };
    let (cell_chunks, cell_rem) = cells_sub.as_chunks_mut::<4>();
    let (dst_chunks, dst_rem) = dst_sub.as_chunks_mut::<4>();
    // SAFETY: target has simd128; each chunk has 4 `[i32; 2]` (32 bytes).
    unsafe {
        let zero = i32x4_splat(0);
        let v255 = i32x4_splat(255);
        for (c4, d4) in cell_chunks.iter_mut().zip(dst_chunks.iter_mut()) {
            let v = wasm_sweep_4_cells::<FILL_NONZERO>(
                c4.as_mut_ptr().cast::<v128>(),
                &mut cover,
                zero,
                v255,
            );
            let u16s = u16x8_narrow_i32x4(v, v);
            let u8s = u8x16_narrow_i16x8(u16s, u16s);
            let packed = i32x4_extract_lane::<0>(u8s);
            *d4 = packed.to_ne_bytes();
        }
    }
    crate::scalar::sweep_cells(cell_rem, dst_rem, cover, FILL_NONZERO)
}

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

fn sweep_cells_4x4_inner<const FILL_NONZERO: bool>(
    rows: [&mut [[i32; 2]]; 4],
    dst: &mut [u8],
    covers: &mut [i32; 4],
) {
    use core::arch::wasm32::{
        i32x4_add, i32x4_splat, u32x4_extract_lane, u32x4_shr, u32x4_splat, v128,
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
    let (r0_c, _) = r0
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let (r1_c, _) = r1
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let (r2_c, _) = r2
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let (r3_c, _) = r3
        .get_mut(..cell_len)
        .unwrap_or(&mut [])
        .as_chunks_mut::<4>();
    let mut s0 = r0_c.iter_mut();
    let mut s1 = r1_c.iter_mut();
    let mut s2 = r2_c.iter_mut();
    let mut s3 = r3_c.iter_mut();

    // SAFETY: target has simd128; each `chunks_exact_mut(4)` has 32 bytes.
    unsafe {
        let zero = i32x4_splat(0);
        let v255 = i32x4_splat(255);
        let v8 = u32x4_splat(8);
        let [cov0, cov1, cov2, cov3] = covers;
        for out in dst {
            let mut acc = zero;
            for (chunk, cov) in [
                (s0.next(), &mut *cov0),
                (s1.next(), &mut *cov1),
                (s2.next(), &mut *cov2),
                (s3.next(), &mut *cov3),
            ] {
                if let Some(ch) = chunk {
                    let v = wasm_sweep_4_cells::<FILL_NONZERO>(
                        ch.as_mut_ptr().cast::<v128>(),
                        cov,
                        zero,
                        v255,
                    );
                    let s = u32x4_shr(i32x4_add(v, v8), 4);
                    acc = i32x4_add(acc, s);
                }
            }
            let sum = u32x4_extract_lane::<0>(acc)
                .wrapping_add(u32x4_extract_lane::<1>(acc))
                .wrapping_add(u32x4_extract_lane::<2>(acc))
                .wrapping_add(u32x4_extract_lane::<3>(acc))
                .saturating_add(const_sum);
            *out = sum.min(255).to_le_bytes()[0];
        }
    }
}

pub(crate) fn add_u16_sat(dst: &mut [u16], val: u16) {
    use core::arch::wasm32::{u16x8_add_sat, u16x8_splat, v128, v128_load, v128_store};
    let (chunks, rem) = dst.as_chunks_mut::<8>();
    // SAFETY: target has simd128; each chunk is 16 bytes.
    unsafe {
        let v = u16x8_splat(val);
        for chunk in chunks {
            let ptr = chunk.as_mut_ptr().cast::<v128>();
            let cur = v128_load(ptr);
            v128_store(ptr, u16x8_add_sat(cur, v));
        }
    }
    crate::scalar::add_u16_sat(rem, val);
}

pub(crate) fn clamp_u16_to_u8_zero(dst: &mut [u8], src: &mut [u16]) {
    use core::arch::wasm32::{
        u8x16_narrow_i16x8, u16x8_min, u16x8_splat, u64x2_extract_lane, v128, v128_load, v128_store,
    };
    let n = dst.len().min(src.len());
    let (Some(dst_sub), Some(src_sub)) = (dst.get_mut(..n), src.get_mut(..n)) else {
        return;
    };
    let (dst_chunks, dst_rem) = dst_sub.as_chunks_mut::<8>();
    let (src_chunks, src_rem) = src_sub.as_chunks_mut::<8>();
    // SAFETY: target has simd128; each chunk pair has 8 and 16 bytes.
    unsafe {
        let zero = u16x8_splat(0);
        let v255 = u16x8_splat(255);
        for (d, s) in dst_chunks.iter_mut().zip(src_chunks.iter_mut()) {
            let sp = s.as_mut_ptr().cast::<v128>();
            let vals = v128_load(sp);
            v128_store(sp, zero);
            let clamped = u16x8_min(vals, v255);
            let packed = u8x16_narrow_i16x8(clamped, clamped);
            let low64 = u64x2_extract_lane::<0>(packed);
            *d = low64.to_ne_bytes();
        }
    }
    crate::scalar::clamp_u16_to_u8_zero(dst_rem, src_rem);
}

/// The coverage of the next 8 samples of a row of differences
/// ([`crate::delta_rows`]).
#[inline(always)]
fn sweep_8_deltas<const FILL_NONZERO: bool>(cells: &mut [i32; 8], value: &mut i32) -> [u8; 8] {
    use core::arch::wasm32::{
        i16x8_narrow_i32x4, i16x8_shl, i16x8_shr, i16x8_splat, i32x4_add, i32x4_extract_lane,
        i32x4_shl, i32x4_shr, i32x4_shuffle, i32x4_splat, u8x16_narrow_i16x8, u64x2_extract_lane,
        v128, v128_and, v128_load, v128_store, v128_xor,
    };
    let zero = i32x4_splat(0);
    // SAFETY: the target has simd128 (this module is compiled only then);
    // the loads and the stores cover the 8 cells of the array.
    let (a, b) = unsafe {
        let ptr = cells.as_mut_ptr().cast::<v128>();
        let loaded = (v128_load(ptr), v128_load(ptr.add(1)));
        v128_store(ptr, zero);
        v128_store(ptr.add(1), zero);
        loaded
    };
    let a = i32x4_add(a, i32x4_shuffle::<4, 0, 1, 2>(a, zero));
    let b = i32x4_add(b, i32x4_shuffle::<4, 0, 1, 2>(b, zero));
    let a = i32x4_add(a, i32x4_shuffle::<4, 5, 0, 1>(a, zero));
    let b = i32x4_add(b, i32x4_shuffle::<4, 5, 0, 1>(b, zero));
    let a = i32x4_add(a, i32x4_splat(*value));
    let b = i32x4_add(b, i32x4_shuffle::<3, 3, 3, 3>(a, a));
    *value = i32x4_extract_lane::<3>(b);
    let q = if FILL_NONZERO {
        // Saturating to 16 bits keeps the sign and all values to 255.
        let q = i16x8_narrow_i32x4(i32x4_shr(a, 9), i32x4_shr(b, 9));
        v128_xor(q, i16x8_shr(q, 15))
    } else {
        // The low 16 bits, sign-extended, so that narrowing keeps them.
        let low = |v| i32x4_shr(i32x4_shl(v, 7), 16);
        let q = i16x8_narrow_i32x4(low(a), low(b));
        v128_and(
            v128_xor(q, i16x8_shr(i16x8_shl(q, 7), 15)),
            i16x8_splat(255),
        )
    };
    u64x2_extract_lane::<0>(u8x16_narrow_i16x8(q, q)).to_le_bytes()
}

/// [`crate::scalar::sweep_deltas`].
pub(crate) fn sweep_deltas(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    if fill_nonzero {
        crate::delta_rows::sweep(cells, stride, dst, width, rows, sweep_8_deltas::<true>);
    } else {
        crate::delta_rows::sweep(cells, stride, dst, width, rows, sweep_8_deltas::<false>);
    }
}

/// [`crate::scalar::sweep_deltas_4x4`].
pub(crate) fn sweep_deltas_4x4(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    if fill_nonzero {
        crate::delta_rows::sweep_4x4(cells, stride, dst, width, rows, sweep_8_deltas::<true>);
    } else {
        crate::delta_rows::sweep_4x4(cells, stride, dst, width, rows, sweep_8_deltas::<false>);
    }
}

#[inline(always)]
fn wasm_mul_div255(
    a: core::arch::wasm32::v128,
    b: core::arch::wasm32::v128,
    ones: core::arch::wasm32::v128,
) -> core::arch::wasm32::v128 {
    use core::arch::wasm32::{
        i16x8_add, u8x16_narrow_i16x8, u16x8_extmul_high_u8x16, u16x8_extmul_low_u8x16, u16x8_shr,
    };
    let t_lo = u16x8_extmul_low_u8x16(a, b);
    let t_hi = u16x8_extmul_high_u8x16(a, b);
    let t1_lo = i16x8_add(t_lo, ones);
    let t1_hi = i16x8_add(t_hi, ones);
    let r_lo = u16x8_shr(i16x8_add(t1_lo, u16x8_shr(t_lo, 8)), 8);
    let r_hi = u16x8_shr(i16x8_add(t1_hi, u16x8_shr(t_hi, 8)), 8);
    u8x16_narrow_i16x8(r_lo, r_hi)
}

/// [`crate::scalar::blend_bgra_row`].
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

fn blend_bgra_row_inner<const ALPHA_255: bool>(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    use core::arch::wasm32::{
        i8x16_add, i8x16_shuffle, i16x8_splat, u8x16, u8x16_splat, u32x4, v128, v128_load,
        v128_store, v128_xor,
    };
    let n = line.len().min(out.len() / 4);
    let (Some(line_sub), Some(out_sub)) = (line.get(..n), out.get_mut(..n.saturating_mul(4)))
    else {
        return;
    };
    let (l4, l_rem) = line_sub.as_chunks::<4>();
    let (o4, o_rem) = out_sub.as_chunks_mut::<16>();
    let [b, g, r, alpha] = bgra;
    let ones = i16x8_splat(1);
    let v255 = u8x16_splat(255);
    let v_alpha = u8x16_splat(alpha);
    let src_q = u8x16(b, g, r, 255, b, g, r, 255, b, g, r, 255, b, g, r, 255);

    for (aa4, out16) in l4.iter().zip(o4.iter_mut()) {
        let packed = u32::from_le_bytes(*aa4);
        if packed == 0 {
            continue;
        }
        let aa_v = u32x4(packed, 0, 0, 0);
        let fa_v = if ALPHA_255 {
            aa_v
        } else {
            wasm_mul_div255(aa_v, v_alpha, ones)
        };
        let fa_16 = i8x16_shuffle::<0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3>(fa_v, fa_v);
        let fg = wasm_mul_div255(src_q, fa_16, ones);
        let ba2_16 = v128_xor(fa_16, v255);
        // SAFETY: target has `simd128` and `out16` has 16 valid bytes.
        unsafe {
            let ptr = out16.as_mut_ptr().cast::<v128>();
            let dst = v128_load(ptr);
            let bg = wasm_mul_div255(dst, ba2_16, ones);
            v128_store(ptr, i8x16_add(bg, fg));
        }
    }
    crate::scalar::blend_bgra_row(l_rem, o_rem, bgra);
}

/// [`crate::scalar::blend_bgra_first_row`].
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

fn blend_bgra_first_row_inner<const ALPHA_255: bool>(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    use core::arch::wasm32::{
        i8x16_shuffle, i16x8_splat, u8x16, u8x16_splat, u32x4, v128, v128_store,
    };
    let n = line.len().min(out.len() / 4);
    let (Some(line_sub), Some(out_sub)) = (line.get(..n), out.get_mut(..n.saturating_mul(4)))
    else {
        return;
    };
    let (l4, l_rem) = line_sub.as_chunks::<4>();
    let (o4, o_rem) = out_sub.as_chunks_mut::<16>();
    let [b, g, r, alpha] = bgra;
    let ones = i16x8_splat(1);
    let zero = u8x16_splat(0);
    let v_alpha = u8x16_splat(alpha);
    let src_q = u8x16(b, g, r, 255, b, g, r, 255, b, g, r, 255, b, g, r, 255);

    for (aa4, out16) in l4.iter().zip(o4.iter_mut()) {
        let ptr = out16.as_mut_ptr().cast::<v128>();
        let packed = u32::from_le_bytes(*aa4);
        if packed == 0 {
            // SAFETY: target has `simd128` and `out16` has 16 valid bytes.
            unsafe {
                v128_store(ptr, zero);
            }
            continue;
        }
        let aa_v = u32x4(packed, 0, 0, 0);
        let fa_v = if ALPHA_255 {
            aa_v
        } else {
            wasm_mul_div255(aa_v, v_alpha, ones)
        };
        let fa_16 = i8x16_shuffle::<0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3>(fa_v, fa_v);
        let fg = wasm_mul_div255(src_q, fa_16, ones);
        // SAFETY: target has `simd128` and `out16` has 16 valid bytes.
        unsafe {
            v128_store(ptr, fg);
        }
    }
    crate::scalar::blend_bgra_first_row(l_rem, o_rem, bgra);
}
