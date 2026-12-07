//! Explicit SIMD kernels, each with a scalar counterpart (ADR 0169).
//!
//! This is the only library crate that may use `unsafe`, and only to call
//! the instructions of `core::arch`. Every public function is safe: it
//! takes slices and returns values. Each one has a scalar implementation
//! in [`scalar`] and returns what it returns for every input.
//!
//! The instructions are chosen when compiling, by `target_arch` and
//! `target_feature`; nothing is detected at run time. A target without
//! them uses the scalar implementation. On wasm32, simd128 is used only
//! when it is enabled (`-C target-feature=+simd128`).
#![no_std]

pub mod scalar;

/// IEEE CRC-32, as stored in PNG chunks and gzip members: the value of
/// [`scalar::crc32`].
pub fn crc32(data: &[u8]) -> u32 {
    scalar::crc32(data)
}

/// Adler-32 (RFC 1950), as stored at the end of zlib streams: the value of
/// [`scalar::adler32`].
pub fn adler32(data: &[u8]) -> u32 {
    scalar::adler32(data)
}
