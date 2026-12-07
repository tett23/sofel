//! Explicit SIMD kernels, each with a scalar counterpart (ADR 0169).
//!
//! It is the one library crate that may use `unsafe` for SIMD, and only to
//! call the instructions of `core::arch`. Every public function is safe: it
//! takes slices and returns values. Each one has a scalar implementation
//! in [`scalar`] and returns what it returns for every input.
//!
//! The instructions are chosen when compiling, by `target_arch` and
//! `target_feature`; nothing is detected at run time. A target without
//! them uses the scalar implementation. On wasm32, simd128 is used only
//! when it is enabled (`-C target-feature=+simd128`).
#![no_std]

pub mod scalar;

#[cfg(target_arch = "aarch64")]
mod aarch64;
#[cfg(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128")
))]
mod adler_blocks;
#[cfg(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128")
))]
mod coverage_blocks;
#[cfg(any(
    all(target_arch = "aarch64", target_feature = "aes"),
    all(target_arch = "x86_64", target_feature = "pclmulqdq")
))]
mod crc_fold;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
mod wasm32;
#[cfg(target_arch = "x86_64")]
mod x86_64;

#[cfg(all(target_arch = "aarch64", target_feature = "aes"))]
use aarch64::crc32 as crc32_kernel;
#[cfg(not(any(
    all(target_arch = "aarch64", target_feature = "aes"),
    all(target_arch = "x86_64", target_feature = "pclmulqdq")
)))]
use scalar::crc32 as crc32_kernel;
#[cfg(all(target_arch = "x86_64", target_feature = "pclmulqdq"))]
use x86_64::crc32 as crc32_kernel;

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
use aarch64::adler32 as adler32_kernel;
#[cfg(not(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128")
)))]
use scalar::adler32 as adler32_kernel;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
use wasm32::adler32 as adler32_kernel;

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
use aarch64::coverage_row as coverage_row_kernel;
#[cfg(not(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128")
)))]
use scalar::coverage_row as coverage_row_kernel;
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
use wasm32::coverage_row as coverage_row_kernel;

/// IEEE CRC-32, as stored in PNG chunks and gzip members: the value of
/// [`scalar::crc32`].
///
/// Folds 16-byte blocks with the carry-less multiplication of PMULL on
/// aarch64 with the `aes` feature and of PCLMULQDQ on x86_64 with the
/// `pclmulqdq` feature. wasm32 has no such instruction in simd128 and
/// uses the scalar implementation.
pub fn crc32(data: &[u8]) -> u32 {
    crc32_kernel(data)
}

/// Adler-32 (RFC 1950), as stored at the end of zlib streams: the value of
/// [`scalar::adler32`].
///
/// Sums 16-byte blocks in four `u32` lanes with NEON on aarch64 and with
/// simd128 on wasm32, and takes the remainders once per 5,552 bytes.
pub fn adler32(data: &[u8]) -> u32 {
    adler32_kernel(data)
}

/// Multiplies the bytes of `dst` by the coverage of a row of `PaintMask`
/// cells: the value of [`scalar::coverage_row`].
///
/// Accumulates and evaluates eight pixels at a time in `i64` lanes, two
/// to a vector, with NEON on aarch64 and with simd128 on wasm32.
pub fn coverage_row(dst: &mut [u8], cells: &[[i64; 2]]) {
    coverage_row_kernel(dst, cells);
}
