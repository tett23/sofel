//! Adler-32 from the sums of 16-byte blocks (NEON and simd128).
//!
//! After the blocks B_0 .. B_{m-1} of a run, starting from `a` and `b`,
//!
//!   a' = a + Σ S_j
//!   b' = b + 16·m·a + 16·Σ_j (S_0 + .. + S_{j-1}) + Σ_j W_j
//!
//! where S_j is the sum of the bytes of B_j and W_j the sum of its bytes
//! weighted 16, 15, .. 1. The kernels return the three sums; within a run
//! of 5,552 bytes each fits in `u32`, and they are combined in `u64` and
//! reduced once per run, as the scalar implementation does.

use crate::scalar::{ADLER_MOD, ADLER_RUN, adler_bytes};

/// The sums of a run's blocks: Σ S_j, Σ_j (S_0 + .. + S_{j-1}) and Σ W_j.
pub(crate) struct Sums {
    pub(crate) bytes: u32,
    pub(crate) prefixes: u32,
    pub(crate) weighted: u32,
}

/// Adler-32 with `sums`, which returns the [`Sums`] of at most 347
/// blocks.
#[inline(always)]
pub(crate) fn adler32(data: &[u8], sums: impl Fn(&[[u8; 16]]) -> Sums) -> u32 {
    const MODULUS: u64 = ADLER_MOD as u64;
    let reduce = |v: u64| u32::try_from(v % MODULUS).unwrap_or(0);
    let (a, b) = data.chunks(ADLER_RUN).fold((1u32, 0u32), |(a, b), run| {
        let (blocks, tail) = run.as_chunks::<16>();
        let s = sums(blocks);
        let m = u64::try_from(blocks.len()).unwrap_or(0);
        let a64 = u64::from(a).wrapping_add(u64::from(s.bytes));
        let b64 = u64::from(b)
            .wrapping_add(m.wrapping_mul(16).wrapping_mul(u64::from(a)))
            .wrapping_add(u64::from(s.prefixes).wrapping_mul(16))
            .wrapping_add(u64::from(s.weighted));
        let (a, b) = adler_bytes(reduce(a64), reduce(b64), tail);
        (a % ADLER_MOD, b % ADLER_MOD)
    });
    b << 16 | a
}
