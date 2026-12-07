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
