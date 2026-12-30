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
    all(target_arch = "aarch64", target_feature = "aes"),
    all(target_arch = "x86_64", target_feature = "pclmulqdq")
))]
mod crc_fold;
#[cfg(any(
    all(target_arch = "x86_64", target_feature = "sse2"),
    all(target_arch = "wasm32", target_feature = "simd128")
))]
mod delta_rows;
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
use aarch64::{
    add_u16_sat as add_u16_sat_kernel, adler32 as adler32_kernel,
    blend_bgra_first_row as blend_bgra_first_row_kernel, blend_bgra_row as blend_bgra_row_kernel,
    clamp_u16_to_u8_zero as clamp_u16_to_u8_zero_kernel,
    glyf_coordinates as glyf_coordinates_kernel, packed_deltas as packed_deltas_kernel,
    point_bounds as point_bounds_kernel, sweep_cells as sweep_cells_kernel,
    sweep_cells_4x4 as sweep_cells_4x4_kernel, sweep_deltas as sweep_deltas_kernel,
    sweep_deltas_4x4 as sweep_deltas_4x4_kernel,
};
#[cfg(not(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "wasm32", target_feature = "simd128")
)))]
use scalar::adler32 as adler32_kernel;
#[cfg(not(any(
    all(target_arch = "aarch64", target_feature = "neon"),
    all(target_arch = "x86_64", target_feature = "sse2"),
    all(target_arch = "wasm32", target_feature = "simd128")
)))]
use scalar::{
    add_u16_sat as add_u16_sat_kernel, blend_bgra_first_row as blend_bgra_first_row_kernel,
    blend_bgra_row as blend_bgra_row_kernel, clamp_u16_to_u8_zero as clamp_u16_to_u8_zero_kernel,
    sweep_cells as sweep_cells_kernel, sweep_cells_4x4 as sweep_cells_4x4_kernel,
    sweep_deltas as sweep_deltas_kernel, sweep_deltas_4x4 as sweep_deltas_4x4_kernel,
};
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
use scalar::{
    glyf_coordinates as glyf_coordinates_kernel, packed_deltas as packed_deltas_kernel,
    point_bounds as point_bounds_kernel,
};
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
use wasm32::{
    add_u16_sat as add_u16_sat_kernel, adler32 as adler32_kernel,
    blend_bgra_first_row as blend_bgra_first_row_kernel, blend_bgra_row as blend_bgra_row_kernel,
    clamp_u16_to_u8_zero as clamp_u16_to_u8_zero_kernel, sweep_cells as sweep_cells_kernel,
    sweep_cells_4x4 as sweep_cells_4x4_kernel, sweep_deltas as sweep_deltas_kernel,
    sweep_deltas_4x4 as sweep_deltas_4x4_kernel,
};
#[cfg(all(target_arch = "x86_64", target_feature = "sse2"))]
use x86_64::{
    add_u16_sat as add_u16_sat_kernel, blend_bgra_first_row as blend_bgra_first_row_kernel,
    blend_bgra_row as blend_bgra_row_kernel, clamp_u16_to_u8_zero as clamp_u16_to_u8_zero_kernel,
    sweep_cells as sweep_cells_kernel, sweep_cells_4x4 as sweep_cells_4x4_kernel,
    sweep_deltas as sweep_deltas_kernel, sweep_deltas_4x4 as sweep_deltas_4x4_kernel,
};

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

/// Sweeps `[cover, area]` raster cells into `dst` coverage bytes and
/// zeroes the visited cells, matching [`scalar::sweep_cells`].
pub fn sweep_cells(cells: &mut [[i32; 2]], dst: &mut [u8], cover: i32, fill_nonzero: bool) -> i32 {
    sweep_cells_kernel(cells, dst, cover, fill_nonzero)
}

/// Sweeps 4 sub-rows of `[cover, area]` cells (4 sub-columns per output
/// pixel) directly into `dst`, zeroing visited cells and updating `covers`,
/// matching [`scalar::sweep_cells_4x4`].
pub fn sweep_cells_4x4(
    rows: [&mut [[i32; 2]]; 4],
    dst: &mut [u8],
    covers: &mut [i32; 4],
    fill_nonzero: bool,
) {
    sweep_cells_4x4_kernel(rows, dst, covers, fill_nonzero);
}

/// Saturating addition of `val` to every element of `dst`, matching
/// [`scalar::add_u16_sat`].
pub fn add_u16_sat(dst: &mut [u16], val: u16) {
    add_u16_sat_kernel(dst, val);
}

/// Clamps each `u16` in `src` to `0..=255` into `dst` and zeroes `src`,
/// matching [`scalar::clamp_u16_to_u8_zero`].
pub fn clamp_u16_to_u8_zero(dst: &mut [u8], src: &mut [u16]) {
    clamp_u16_to_u8_zero_kernel(dst, src);
}

/// Sweeps the rows of a bitmap, matching [`scalar::sweep_deltas`].
pub fn sweep_deltas(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    sweep_deltas_kernel(cells, stride, dst, width, rows, fill_nonzero);
}

/// Sweeps the rows of a bitmap with 4x4 samples a pixel, matching
/// [`scalar::sweep_deltas_4x4`].
pub fn sweep_deltas_4x4(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    fill_nonzero: bool,
) {
    sweep_deltas_4x4_kernel(cells, stride, dst, width, rows, fill_nonzero);
}

/// Which coordinates of a `glyf` simple glyph to read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Axis {
    /// `xCoordinates`, by the flag bits 0x02 and 0x10.
    X,
    /// `yCoordinates`, by the flag bits 0x04 and 0x20.
    Y,
}

impl Axis {
    /// The bit number of the short-vector flag. The same-or-positive flag
    /// is three bits above.
    const fn bit(self) -> u32 {
        match self {
            Axis::X => 1,
            Axis::Y => 2,
        }
    }
}

/// Reads the `glyf` coordinate deltas at the start of `data` that `flags`
/// describe and writes their running sums, modulo 2^32, to `out`. Gives the
/// number of bytes the deltas take: more than `data` has if it is too
/// short, and then the missing bytes read as 0. Matches
/// [`scalar::glyf_coordinates`].
#[inline]
pub fn glyf_coordinates(flags: &[[u8; 4]], axis: Axis, data: &[u8], out: &mut [[i32; 4]]) -> usize {
    glyf_coordinates_kernel(flags, axis, data, out)
}

/// Eight packed deltas of `gvar` whose data starts with `window`: zeros if
/// `zero`, else big-endian words if `words`, else bytes. The result of
/// [`scalar::packed_deltas`].
#[inline]
pub fn packed_deltas(window: &[u8; 16], zero: bool, words: bool, out: &mut [i32; 8]) {
    packed_deltas_kernel(window, zero, words, out);
}

/// The smallest and the largest x and y of `points` and `first`, which are
/// numbers: `[min x, min y, max x, max y]`. The result of
/// [`scalar::point_bounds`]; which zero it gives for zeros of both signs
/// is not specified.
#[inline]
pub fn point_bounds(first: [f32; 2], points: &[[f32; 2]]) -> [f32; 4] {
    point_bounds_kernel(first, points)
}

/// Blends one row of coverage `line` in straight `bgra` over premultiplied
/// BGRA pixels `out` (`dst * (255 - fa) / 255 + color * fa / 255` with
/// `fa = alpha * coverage / 255`), matching [`scalar::blend_bgra_row`].
#[inline]
pub fn blend_bgra_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    blend_bgra_row_kernel(line, out, bgra);
}

/// Writes one first-layer row of coverage `line` in straight `bgra` into
/// premultiplied BGRA `out` without reading `out`, matching
/// [`scalar::blend_bgra_first_row`].
#[inline]
pub fn blend_bgra_first_row(line: &[u8], out: &mut [u8], bgra: [u8; 4]) {
    blend_bgra_first_row_kernel(line, out, bgra);
}
