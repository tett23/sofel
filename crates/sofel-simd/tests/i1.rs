//! ADR 0169 I1: every function of sofel-simd returns what its scalar
//! implementation returns. The inputs are the boundaries of the table of
//! the ADR (length 0, 1, one instruction width, one more than the width,
//! a slice starting one byte after an aligned one) and random inputs.
//! The same tests run on wasm32-wasip1 with and without simd128.
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_simd::scalar;

/// The widest instruction width of any function, in bytes: one block of
/// the CRC-32 folding and of the Adler-32 sums.
const WIDTH: usize = 16;

/// A xorshift generator, so that every target sees the same inputs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| (self.next() >> 24) as u8).collect()
    }
}

/// The boundary lengths of the table, the lengths around a few multiples
/// of the width, and the lengths at which Adler-32 takes its remainders.
fn lengths() -> Vec<usize> {
    let mut out = vec![0, 1, WIDTH - 1, WIDTH, WIDTH + 1];
    for blocks in [2, 3, 4, 5, 8, 64, 347, 348] {
        let n = blocks * WIDTH;
        out.extend([n - 1, n, n + 1]);
    }
    out.extend([5551, 5552, 5553, 11104, 11105, 65536 + 7]);
    out
}

/// Inputs of every length of [`lengths`], filled with zeros, with 0xff
/// and with random bytes, each also starting one byte into a longer
/// buffer.
fn byte_inputs(seed: u64) -> Vec<(Vec<u8>, usize)> {
    let mut rng = Rng(seed);
    let mut out = Vec::new();
    for len in lengths() {
        for fill in [Some(0u8), Some(0xff), None] {
            let data = match fill {
                Some(v) => vec![v; len + 1],
                None => rng.bytes(len + 1),
            };
            out.push((data, len));
        }
    }
    out
}

#[test]
fn adr0169_i1_crc32_matches_the_scalar_crc32() {
    for (data, len) in byte_inputs(0x1f2e_3d4c_5b6a_7988) {
        for offset in [0, 1] {
            let input = &data[offset..offset + len];
            assert_eq!(
                sofel_simd::crc32(input),
                scalar::crc32(input),
                "length {len}, offset {offset}"
            );
        }
    }
}

#[test]
fn adr0169_i1_crc32_matches_the_scalar_crc32_on_random_lengths() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for _ in 0..500 {
        let len = (rng.next() % 3000) as usize;
        let offset = (rng.next() % 16) as usize;
        let data = rng.bytes(len + offset);
        let input = &data[offset..];
        assert_eq!(sofel_simd::crc32(input), scalar::crc32(input), "{len}");
    }
}

#[test]
fn adr0169_i1_adler32_matches_the_scalar_adler32() {
    for (data, len) in byte_inputs(0x2545_f491_4f6c_dd1d) {
        for offset in [0, 1] {
            let input = &data[offset..offset + len];
            assert_eq!(
                sofel_simd::adler32(input),
                scalar::adler32(input),
                "length {len}, offset {offset}"
            );
        }
    }
}

#[test]
fn adr0169_i1_adler32_matches_the_scalar_adler32_on_random_lengths() {
    let mut rng = Rng(0x5851_f42d_4c95_7f2d);
    for _ in 0..300 {
        let len = (rng.next() % 20000) as usize;
        let offset = (rng.next() % 16) as usize;
        let data = rng.bytes(len + offset);
        let input = &data[offset..];
        assert_eq!(sofel_simd::adler32(input), scalar::adler32(input), "{len}");
    }
}

/// Known values: the check value of CRC-32 (IEEE) and the Adler-32 of
/// RFC 1950's description, so that the scalar implementations are the
/// checksums the formats use.
#[test]
fn scalar_checksums_are_the_format_checksums() {
    assert_eq!(scalar::crc32(b"123456789"), 0xcbf4_3926);
    assert_eq!(scalar::crc32(b""), 0);
    assert_eq!(scalar::adler32(b"Wikipedia"), 0x11e6_0398);
    assert_eq!(scalar::adler32(b""), 1);
}
