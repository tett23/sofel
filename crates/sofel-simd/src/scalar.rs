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
