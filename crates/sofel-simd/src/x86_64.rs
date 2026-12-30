//! The kernels for x86_64 (SSE2, and PCLMULQDQ where the target enables
//! it, such as with `-C target-cpu=native` or
//! `-C target-feature=+pclmulqdq`).

/// IEEE CRC-32 by folding with PCLMULQDQ ([`crate::crc_fold`]).
#[cfg(target_feature = "pclmulqdq")]
pub(crate) fn crc32(data: &[u8]) -> u32 {
    crate::crc_fold::crc32(data, clmul)
}

/// The carry-less product of two `u64` (PCLMULQDQ).
#[cfg(target_feature = "pclmulqdq")]
#[inline(always)]
fn clmul(a: u64, b: u64) -> u128 {
    use core::arch::x86_64::{__m128i, _mm_clmulepi64_si128, _mm_cvtsi64_si128};
    let (a, b) = (
        i64::from_ne_bytes(a.to_ne_bytes()),
        i64::from_ne_bytes(b.to_ne_bytes()),
    );
    // SAFETY: the target has the `sse2` and `pclmulqdq` features that the
    // instructions need (this function is compiled only then), the calls
    // read and write no memory, and __m128i and u128 have the same size,
    // with the low lane in the low bits on this little-endian target.
    unsafe {
        let product = _mm_clmulepi64_si128::<0>(_mm_cvtsi64_si128(a), _mm_cvtsi64_si128(b));
        core::mem::transmute::<__m128i, u128>(product)
    }
}

/// Evaluates 4 `[cover, area]` cells in SSE2, zeroes them, updates `cover`,
/// and returns 4 `i32` coverage values in `0..=255`.
///
/// # Safety
/// `ptr` must be valid for reading and writing 8 `i32` values (32 bytes),
/// and the target must support `sse2`.
#[cfg(target_feature = "sse2")]
#[inline(always)]
unsafe fn sse2_sweep_4_cells<const FILL_NONZERO: bool>(
    ptr: *mut core::arch::x86_64::__m128i,
    cover: &mut i32,
    zero: core::arch::x86_64::__m128i,
    v255: core::arch::x86_64::__m128i,
) -> core::arch::x86_64::__m128i {
    use core::arch::x86_64::{
        _mm_add_epi32, _mm_and_si128, _mm_castps_si128, _mm_castsi128_ps, _mm_cmpgt_epi32,
        _mm_loadu_si128, _mm_or_si128, _mm_set1_epi32, _mm_shuffle_epi32, _mm_shuffle_ps,
        _mm_slli_epi32, _mm_slli_si128, _mm_srai_epi32, _mm_storeu_si128, _mm_sub_epi32,
        _mm_xor_si128,
    };
    // SAFETY: caller guarantees `ptr` points to 32 valid bytes and SSE2 is enabled.
    unsafe {
        let ab0 = _mm_loadu_si128(ptr);
        let ab1 = _mm_loadu_si128(ptr.add(1));
        _mm_storeu_si128(ptr, zero);
        _mm_storeu_si128(ptr.add(1), zero);

        let p0 = _mm_castsi128_ps(ab0);
        let p1 = _mm_castsi128_ps(ab1);
        let c_vec = _mm_castps_si128(_mm_shuffle_ps::<0x88>(p0, p1));
        let a_vec = _mm_castps_si128(_mm_shuffle_ps::<0xDD>(p0, p1));

        let c_scaled = _mm_slli_epi32::<9>(c_vec);
        let t = _mm_add_epi32(c_scaled, _mm_slli_si128::<4>(c_scaled));
        let p = _mm_add_epi32(t, _mm_slli_si128::<8>(t));
        let covers = _mm_add_epi32(p, _mm_set1_epi32(*cover));
        *cover = core::arch::x86_64::_mm_cvtsi128_si32(_mm_shuffle_epi32::<0xFF>(covers));

        let areas = _mm_sub_epi32(covers, a_vec);
        let q = _mm_srai_epi32::<9>(areas);
        if FILL_NONZERO {
            let mask = _mm_srai_epi32::<31>(q);
            let abs_not = _mm_xor_si128(q, mask);
            let gt = _mm_cmpgt_epi32(abs_not, v255);
            _mm_and_si128(_mm_or_si128(abs_not, gt), v255)
        } else {
            let mask = _mm_srai_epi32::<31>(_mm_slli_epi32::<23>(q));
            _mm_and_si128(_mm_xor_si128(q, mask), v255)
        }
    }
}

#[cfg(target_feature = "sse2")]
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

#[cfg(target_feature = "sse2")]
fn sweep_cells_inner<const FILL_NONZERO: bool>(
    cells: &mut [[i32; 2]],
    dst: &mut [u8],
    mut cover: i32,
) -> i32 {
    use core::arch::x86_64::{
        __m128i, _mm_cvtsi128_si32, _mm_packs_epi32, _mm_packus_epi16, _mm_set1_epi32,
        _mm_setzero_si128,
    };
    let n = cells.len().min(dst.len());
    let (Some(cells_sub), Some(dst_sub)) = (cells.get_mut(..n), dst.get_mut(..n)) else {
        return cover;
    };
    let (cell_chunks, cell_rem) = cells_sub.as_chunks_mut::<4>();
    let (dst_chunks, dst_rem) = dst_sub.as_chunks_mut::<4>();
    // SAFETY: target has `sse2`; each chunk has 4 `[i32; 2]` (32 bytes).
    unsafe {
        let zero = _mm_setzero_si128();
        let v255 = _mm_set1_epi32(255);
        for (c4, d4) in cell_chunks.iter_mut().zip(dst_chunks.iter_mut()) {
            let v = sse2_sweep_4_cells::<FILL_NONZERO>(
                c4.as_mut_ptr().cast::<__m128i>(),
                &mut cover,
                zero,
                v255,
            );
            let i16s = _mm_packs_epi32(v, v);
            let u8s = _mm_packus_epi16(i16s, i16s);
            let packed = _mm_cvtsi128_si32(u8s);
            *d4 = packed.to_ne_bytes();
        }
    }
    crate::scalar::sweep_cells(cell_rem, dst_rem, cover, FILL_NONZERO)
}

#[cfg(target_feature = "sse2")]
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

#[cfg(target_feature = "sse2")]
fn sweep_cells_4x4_inner<const FILL_NONZERO: bool>(
    rows: [&mut [[i32; 2]]; 4],
    dst: &mut [u8],
    covers: &mut [i32; 4],
) {
    use core::arch::x86_64::{
        __m128i, _mm_add_epi32, _mm_cvtsi128_si32, _mm_set1_epi32, _mm_setzero_si128,
        _mm_shuffle_epi32, _mm_srli_epi32,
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

    // SAFETY: target has `sse2`; each `chunks_exact_mut(4)` provides 4 cells (32 bytes).
    unsafe {
        let zero = _mm_setzero_si128();
        let v255 = _mm_set1_epi32(255);
        let v8 = _mm_set1_epi32(8);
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
                    let v = sse2_sweep_4_cells::<FILL_NONZERO>(
                        ch.as_mut_ptr().cast::<__m128i>(),
                        cov,
                        zero,
                        v255,
                    );
                    let s = _mm_srli_epi32::<4>(_mm_add_epi32(v, v8));
                    acc = _mm_add_epi32(acc, s);
                }
            }
            let t = _mm_add_epi32(acc, _mm_shuffle_epi32::<0x4E>(acc));
            let total = _mm_add_epi32(t, _mm_shuffle_epi32::<0xB1>(t));
            let sum = _mm_cvtsi128_si32(total)
                .cast_unsigned()
                .saturating_add(const_sum);
            *out = sum.min(255).to_le_bytes()[0];
        }
    }
}

#[cfg(target_feature = "sse2")]
pub(crate) fn add_u16_sat(dst: &mut [u16], val: u16) {
    use core::arch::x86_64::{
        __m128i, _mm_adds_epu16, _mm_loadu_si128, _mm_set1_epi16, _mm_storeu_si128,
    };
    let (chunks, rem) = dst.as_chunks_mut::<8>();
    let val_i16 = i16::from_ne_bytes(val.to_ne_bytes());
    // SAFETY: target has `sse2`; each `as_chunks_mut::<8>` slice has 16 bytes.
    unsafe {
        let v = _mm_set1_epi16(val_i16);
        for chunk in chunks {
            let ptr = chunk.as_mut_ptr().cast::<__m128i>();
            let cur = _mm_loadu_si128(ptr);
            _mm_storeu_si128(ptr, _mm_adds_epu16(cur, v));
        }
    }
    crate::scalar::add_u16_sat(rem, val);
}

#[cfg(target_feature = "sse2")]
pub(crate) fn clamp_u16_to_u8_zero(dst: &mut [u8], src: &mut [u16]) {
    use core::arch::x86_64::{
        __m128i, _mm_loadl_epi64, _mm_loadu_si128, _mm_packus_epi16, _mm_set1_epi16,
        _mm_setzero_si128, _mm_storel_epi64, _mm_storeu_si128, _mm_sub_epi16, _mm_subs_epu16,
    };
    let n = dst.len().min(src.len());
    let (Some(dst_sub), Some(src_sub)) = (dst.get_mut(..n), src.get_mut(..n)) else {
        return;
    };
    let (dst_chunks, dst_rem) = dst_sub.as_chunks_mut::<8>();
    let (src_chunks, src_rem) = src_sub.as_chunks_mut::<8>();
    // SAFETY: target has `sse2`; each chunk pair has 8 bytes and 16 bytes.
    unsafe {
        let zero = _mm_setzero_si128();
        let v255 = _mm_set1_epi16(255);
        for (d, s) in dst_chunks.iter_mut().zip(src_chunks.iter_mut()) {
            let sp = s.as_mut_ptr().cast::<__m128i>();
            let vals = _mm_loadu_si128(sp);
            _mm_storeu_si128(sp, zero);
            let excess = _mm_subs_epu16(vals, v255);
            let clamped = _mm_sub_epi16(vals, excess);
            let packed = _mm_packus_epi16(clamped, clamped);
            _mm_storel_epi64(d.as_mut_ptr().cast::<__m128i>(), packed);
        }
        let _ = _mm_loadl_epi64;
    }
    crate::scalar::clamp_u16_to_u8_zero(dst_rem, src_rem);
}

/// The coverage of the next 8 samples of a row of differences
/// ([`crate::delta_rows`]).
#[cfg(target_feature = "sse2")]
#[inline(always)]
fn sweep_8_deltas<const FILL_NONZERO: bool>(cells: &mut [i32; 8], value: &mut i32) -> [u8; 8] {
    use core::arch::x86_64::{
        __m128i, _mm_add_epi32, _mm_and_si128, _mm_cvtsi128_si32, _mm_cvtsi128_si64,
        _mm_loadu_si128, _mm_packs_epi32, _mm_packus_epi16, _mm_set1_epi16, _mm_set1_epi32,
        _mm_setzero_si128, _mm_shuffle_epi32, _mm_slli_epi16, _mm_slli_epi32, _mm_slli_si128,
        _mm_srai_epi16, _mm_srai_epi32, _mm_storeu_si128, _mm_xor_si128,
    };
    // SAFETY: the target has `sse2` (this function is compiled only then);
    // the loads and the stores cover the 8 cells of the array.
    unsafe {
        let ptr = cells.as_mut_ptr().cast::<__m128i>();
        let (a, b) = (_mm_loadu_si128(ptr), _mm_loadu_si128(ptr.add(1)));
        _mm_storeu_si128(ptr, _mm_setzero_si128());
        _mm_storeu_si128(ptr.add(1), _mm_setzero_si128());
        let a = _mm_add_epi32(a, _mm_slli_si128::<4>(a));
        let b = _mm_add_epi32(b, _mm_slli_si128::<4>(b));
        let a = _mm_add_epi32(a, _mm_slli_si128::<8>(a));
        let b = _mm_add_epi32(b, _mm_slli_si128::<8>(b));
        let a = _mm_add_epi32(a, _mm_set1_epi32(*value));
        let b = _mm_add_epi32(b, _mm_shuffle_epi32::<0xff>(a));
        *value = _mm_cvtsi128_si32(_mm_shuffle_epi32::<0xff>(b));
        let bytes = if FILL_NONZERO {
            // Saturating to 16 bits keeps the sign and all values to 255.
            let q = _mm_packs_epi32(_mm_srai_epi32::<9>(a), _mm_srai_epi32::<9>(b));
            let q = _mm_xor_si128(q, _mm_srai_epi16::<15>(q));
            _mm_packus_epi16(q, q)
        } else {
            // The low 16 bits, sign-extended, so that packing keeps them.
            let q = _mm_packs_epi32(
                _mm_srai_epi32::<16>(_mm_slli_epi32::<7>(a)),
                _mm_srai_epi32::<16>(_mm_slli_epi32::<7>(b)),
            );
            let odd = _mm_srai_epi16::<15>(_mm_slli_epi16::<7>(q));
            let q = _mm_and_si128(_mm_xor_si128(q, odd), _mm_set1_epi16(255));
            _mm_packus_epi16(q, q)
        };
        _mm_cvtsi128_si64(bytes).to_le_bytes()
    }
}

/// [`crate::scalar::sweep_deltas`].
#[cfg(target_feature = "sse2")]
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
#[cfg(target_feature = "sse2")]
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

/// Computes `(a * b + 1 + ((a * b) >> 8)) >> 8` on eight `u16` lanes in `0..=255`.
///
/// # Safety
/// Target must support `sse2`.
#[cfg(target_feature = "sse2")]
#[inline(always)]
unsafe fn sse2_mul_div255(
    a: core::arch::x86_64::__m128i,
    b: core::arch::x86_64::__m128i,
    ones: core::arch::x86_64::__m128i,
) -> core::arch::x86_64::__m128i {
    use core::arch::x86_64::{_mm_add_epi16, _mm_mullo_epi16, _mm_srli_epi16};
    // SAFETY: caller guarantees `sse2`.
    unsafe {
        let t = _mm_mullo_epi16(a, b);
        let t1 = _mm_add_epi16(t, ones);
        _mm_srli_epi16::<8>(_mm_add_epi16(t1, _mm_srli_epi16::<8>(t)))
    }
}

/// [`crate::scalar::blend_bgra_row`].
#[cfg(target_feature = "sse2")]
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

#[cfg(target_feature = "sse2")]
fn blend_bgra_row_inner<const ALPHA_255: bool>(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    use core::arch::x86_64::{
        __m128i, _mm_add_epi8, _mm_cvtsi32_si128, _mm_loadu_si128, _mm_packus_epi16, _mm_set1_epi8,
        _mm_set1_epi16, _mm_setzero_si128, _mm_storeu_si128, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
        _mm_unpacklo_epi16, _mm_xor_si128,
    };
    let n = line.len().min(out.len() / 4);
    let (Some(line_sub), Some(out_sub)) = (line.get(..n), out.get_mut(..n.saturating_mul(4)))
    else {
        return;
    };
    let (l4, l_rem) = line_sub.as_chunks::<4>();
    let (o4, o_rem) = out_sub.as_chunks_mut::<16>();
    let [b, g, r, alpha] = bgra;
    let src_arr = [b, g, r, 255, b, g, r, 255, b, g, r, 255, b, g, r, 255];

    // SAFETY: target has `sse2`; each chunk provides 4 coverages and 16 output bytes.
    unsafe {
        let zero = _mm_setzero_si128();
        let ones = _mm_set1_epi16(1);
        let v255 = _mm_set1_epi8(-1);
        let alpha_16 = _mm_set1_epi16(i16::from(alpha));
        let src_bytes = _mm_loadu_si128(src_arr.as_ptr().cast::<__m128i>());
        let src_16 = _mm_unpacklo_epi8(src_bytes, zero);

        for (aa4, out16) in l4.iter().zip(o4.iter_mut()) {
            let packed = i32::from_le_bytes(*aa4);
            if packed == 0 {
                continue;
            }
            let aa_v = _mm_cvtsi32_si128(packed);
            let fa_v = if ALPHA_255 {
                aa_v
            } else {
                let aa_16 = _mm_unpacklo_epi8(aa_v, zero);
                let fa_16 = sse2_mul_div255(aa_16, alpha_16, ones);
                _mm_packus_epi16(fa_16, fa_16)
            };
            let fa_pair = _mm_unpacklo_epi8(fa_v, fa_v);
            let fa_bytes = _mm_unpacklo_epi16(fa_pair, fa_pair);
            let fa_lo = _mm_unpacklo_epi8(fa_bytes, zero);
            let fa_hi = _mm_unpackhi_epi8(fa_bytes, zero);
            let fg_lo = sse2_mul_div255(src_16, fa_lo, ones);
            let fg_hi = sse2_mul_div255(src_16, fa_hi, ones);
            let fg = _mm_packus_epi16(fg_lo, fg_hi);

            let ba2_bytes = _mm_xor_si128(fa_bytes, v255);
            let ba2_lo = _mm_unpacklo_epi8(ba2_bytes, zero);
            let ba2_hi = _mm_unpackhi_epi8(ba2_bytes, zero);
            let ptr = out16.as_mut_ptr().cast::<__m128i>();
            let dst = _mm_loadu_si128(ptr);
            let dst_lo = _mm_unpacklo_epi8(dst, zero);
            let dst_hi = _mm_unpackhi_epi8(dst, zero);
            let bg_lo = sse2_mul_div255(dst_lo, ba2_lo, ones);
            let bg_hi = sse2_mul_div255(dst_hi, ba2_hi, ones);
            let bg = _mm_packus_epi16(bg_lo, bg_hi);

            _mm_storeu_si128(ptr, _mm_add_epi8(bg, fg));
        }
    }
    crate::scalar::blend_bgra_row(l_rem, o_rem, bgra);
}

/// [`crate::scalar::blend_bgra_first_row`].
#[cfg(target_feature = "sse2")]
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

#[cfg(target_feature = "sse2")]
fn blend_bgra_first_row_inner<const ALPHA_255: bool>(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    use core::arch::x86_64::{
        __m128i, _mm_cvtsi32_si128, _mm_loadu_si128, _mm_packus_epi16, _mm_set1_epi16,
        _mm_setzero_si128, _mm_storeu_si128, _mm_unpackhi_epi8, _mm_unpacklo_epi8,
        _mm_unpacklo_epi16,
    };
    let n = line.len().min(out.len() / 4);
    let (Some(line_sub), Some(out_sub)) = (line.get(..n), out.get_mut(..n.saturating_mul(4)))
    else {
        return;
    };
    let (l4, l_rem) = line_sub.as_chunks::<4>();
    let (o4, o_rem) = out_sub.as_chunks_mut::<16>();
    let [b, g, r, alpha] = bgra;
    let src_arr = [b, g, r, 255, b, g, r, 255, b, g, r, 255, b, g, r, 255];

    // SAFETY: target has `sse2`; each chunk provides 4 coverages and 16 output bytes.
    unsafe {
        let zero = _mm_setzero_si128();
        let ones = _mm_set1_epi16(1);
        let alpha_16 = _mm_set1_epi16(i16::from(alpha));
        let src_bytes = _mm_loadu_si128(src_arr.as_ptr().cast::<__m128i>());
        let src_16 = _mm_unpacklo_epi8(src_bytes, zero);

        for (aa4, out16) in l4.iter().zip(o4.iter_mut()) {
            let ptr = out16.as_mut_ptr().cast::<__m128i>();
            let packed = i32::from_le_bytes(*aa4);
            if packed == 0 {
                _mm_storeu_si128(ptr, zero);
                continue;
            }
            let aa_v = _mm_cvtsi32_si128(packed);
            let fa_v = if ALPHA_255 {
                aa_v
            } else {
                let aa_16 = _mm_unpacklo_epi8(aa_v, zero);
                let fa_16 = sse2_mul_div255(aa_16, alpha_16, ones);
                _mm_packus_epi16(fa_16, fa_16)
            };
            let fa_pair = _mm_unpacklo_epi8(fa_v, fa_v);
            let fa_bytes = _mm_unpacklo_epi16(fa_pair, fa_pair);
            let fa_lo = _mm_unpacklo_epi8(fa_bytes, zero);
            let fa_hi = _mm_unpackhi_epi8(fa_bytes, zero);
            let fg_lo = sse2_mul_div255(src_16, fa_lo, ones);
            let fg_hi = sse2_mul_div255(src_16, fa_hi, ones);
            _mm_storeu_si128(ptr, _mm_packus_epi16(fg_lo, fg_hi));
        }
    }
    crate::scalar::blend_bgra_first_row(l_rem, o_rem, bgra);
}
