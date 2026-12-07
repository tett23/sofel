//! The scalar implementations. Every function of the crate returns what
//! its counterpart here returns, for every input (ADR 0169 I1); targets
//! without the instructions use these.

/// IEEE CRC-32 (the reflected polynomial 0xedb88320, initial value and
/// final XOR 0xffffffff), as stored in PNG chunks and gzip members, one
/// bit at a time.
pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg())
        })
    })
}

/// The largest run of bytes after which Adler-32's `b` still fits in
/// `u32` when every byte is 255 (zlib's `NMAX`).
pub(crate) const ADLER_RUN: usize = 5552;

/// The modulus of Adler-32: the largest prime below 2^16.
pub(crate) const ADLER_MOD: u32 = 65521;

/// Adler-32 (RFC 1950) with the remainders taken once per 5,552 bytes.
pub fn adler32(data: &[u8]) -> u32 {
    let (a, b) = data.chunks(ADLER_RUN).fold((1u32, 0u32), |(a, b), chunk| {
        let (a, b) = adler_bytes(a, b, chunk);
        (a % ADLER_MOD, b % ADLER_MOD)
    });
    b << 16 | a
}

/// Adds `bytes` to the sums `a` and `b` without taking remainders.
pub(crate) fn adler_bytes(a: u32, b: u32, bytes: &[u8]) -> (u32, u32) {
    bytes.iter().fold((a, b), |(a, b), byte| {
        let a = a.wrapping_add(u32::from(*byte));
        (a, b.wrapping_add(a))
    })
}

/// Multiplies the bytes of `dst` by the nonzero-winding coverage of a row
/// of `PaintMask` cells (`[change, area]` in 24.8 units), the cells'
/// changes accumulating from the left (hb-raster-draw.cc's coverage, as
/// `sofel_raster::PaintMask::intersect` computes it). Only the first
/// `min(dst.len(), cells.len())` pixels change.
///
/// Every step wraps, so that the result is defined for every input; for
/// the cells a mask writes nothing wraps and the coverage is 0 to 255.
pub fn coverage_row(dst: &mut [u8], cells: &[[i64; 2]]) {
    dst.iter_mut()
        .zip(cells)
        .fold(0i64, |cover, (d, &[change, area])| {
            let cover = cover.wrapping_add(change);
            *d = coverage_pixel(*d, cover, area);
            cover
        });
}

/// One pixel of [`coverage_row`] at the accumulated `cover`. `as` takes
/// the low bits, as the instructions' narrowing does.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn coverage_pixel(d: u8, cover: i64, area: i64) -> u8 {
    let cov = (cover
        .wrapping_mul(512)
        .wrapping_sub(area)
        .wrapping_abs()
        .min(131_072)
        .wrapping_mul(255)
        .wrapping_add(65_536)
        >> 17) as u32;
    (u32::from(d).wrapping_mul(cov).wrapping_add(255) >> 8) as u8
}
