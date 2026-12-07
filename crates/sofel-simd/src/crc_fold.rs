//! CRC-32 by folding 128-bit blocks with a carry-less multiplication
//! (PMULL on aarch64, PCLMULQDQ on x86_64).
//!
//! The derivation, in the bit order of the reflected CRC: a block of 16
//! bytes read as a little-endian `u128` holds the coefficient of
//! x^(127-k) in bit k, so its low `u64` holds the 64 higher-degree
//! coefficients. The carry-less product of two such `u64` (bit i for
//! x^(63-i)) puts the coefficient of x^(126-k) in bit k, which read as a
//! block is the product times x. Moving a block S forward by D bits over
//! the data that follows replaces S·x^D by a value congruent to it modulo
//! the polynomial P:
//!
//!   S·x^D = hi(S)·x^(64+D) + lo(S)·x^D
//!         ≡ clmul(low u64, x^(D+63) mod P) ⊕ clmul(high u64, x^(D-1) mod P)
//!
//! whose degree is below 96, so it fits in a block. The CRC depends only
//! on the message modulo P, so after the last whole block the folded
//! block stands for everything before it, and a table finishes it with
//! the tail. The initial value is XORed into the first four bytes, as the
//! reflected CRC does when it starts from zero. The constants are
//! computed here from P, not copied.

/// The CRC-32 polynomial without its x^32 term, in the usual bit order.
const POLY: u32 = 0x04c1_1db7;

/// x^n modulo P, as a 64-bit operand of the reflected bit order: the
/// coefficient of x^d in bit 63 - d.
// Evaluated only when compiling, where an overflow or an index out of
// range stops the build.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]
const fn xpow(n: u32) -> u64 {
    let mut r = 1u32;
    let mut i = 0;
    while i < n {
        r = (r << 1) ^ if r & 0x8000_0000 != 0 { POLY } else { 0 };
        i += 1;
    }
    (r as u64).reverse_bits()
}

/// The constants that move a block forward by `d` bits: for its low and
/// its high `u64`.
// Evaluated only when compiling, where an overflow or an index out of
// range stops the build.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]
const fn fold_by(d: u32) -> (u64, u64) {
    (xpow(d + 63), xpow(d - 1))
}

const BY_128: (u64, u64) = fold_by(128);
const BY_256: (u64, u64) = fold_by(256);
const BY_384: (u64, u64) = fold_by(384);
const BY_512: (u64, u64) = fold_by(512);

/// The byte table of the reflected CRC-32.
// Evaluated only when compiling, where an overflow or an index out of
// range stops the build.
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing
)]
const TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// The register of the reflected CRC after `bytes`, from `crc`.
fn table_update(crc: u32, bytes: &[u8]) -> u32 {
    bytes.iter().fold(crc, |crc, byte| {
        let [low, ..] = crc.to_le_bytes();
        TABLE.get(usize::from(low ^ byte)).copied().unwrap_or(0) ^ (crc >> 8)
    })
}

/// The low and the high `u64` of a block.
#[allow(clippy::cast_possible_truncation)]
fn halves(s: u128) -> (u64, u64) {
    (s as u64, (s >> 64) as u64)
}

/// The block `s` moved forward by the bits of `k` (from [`fold_by`]).
#[inline(always)]
fn fold(s: u128, k: (u64, u64), clmul: impl Fn(u64, u64) -> u128) -> u128 {
    let (low, high) = halves(s);
    clmul(low, k.0) ^ clmul(high, k.1)
}

/// IEEE CRC-32 with `clmul`, the carry-less product of two `u64`.
#[inline(always)]
pub(crate) fn crc32(data: &[u8], clmul: impl Fn(u64, u64) -> u128 + Copy) -> u32 {
    let (blocks, tail) = data.as_chunks::<16>();
    let Some((first, mut rest)) = blocks.split_first_chunk::<4>() else {
        return !table_update(u32::MAX, data);
    };
    // Four blocks at a time, each moved forward by 512 bits, so that the
    // four products do not wait for each other.
    let [a0, a1, a2, a3] = (*first).map(u128::from_le_bytes);
    let mut acc = [a0 ^ u128::from(u32::MAX), a1, a2, a3];
    while let Some((four, more)) = rest.split_first_chunk::<4>() {
        let [s0, s1, s2, s3] = acc;
        let [n0, n1, n2, n3] = (*four).map(u128::from_le_bytes);
        acc = [
            fold(s0, BY_512, clmul) ^ n0,
            fold(s1, BY_512, clmul) ^ n1,
            fold(s2, BY_512, clmul) ^ n2,
            fold(s3, BY_512, clmul) ^ n3,
        ];
        rest = more;
    }
    let [a0, a1, a2, a3] = acc;
    let folded = fold(a0, BY_384, clmul) ^ fold(a1, BY_256, clmul) ^ fold(a2, BY_128, clmul) ^ a3;
    let folded = rest.iter().fold(folded, |s, next| {
        fold(s, BY_128, clmul) ^ u128::from_le_bytes(*next)
    });
    !table_update(table_update(0, &folded.to_le_bytes()), tail)
}
