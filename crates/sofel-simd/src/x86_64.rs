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
