//! Root ADR 0216: the `subset` fuzz target does not fail on the inputs
//! whose kept glyphs fail the validator, because the subsetter now
//! returns `Malformed` for glyf instead of copying the broken glyphs.

#![allow(clippy::all, clippy::panic, clippy::indexing_slicing)]

use sofel_read_fuzz::check_subset;

/// The font of `crash-9fae70de7236cc110e9640c034acb276730dc27d`, stored
/// without the first six bytes by the `sofel-subset` tests.
const FUZZ_TRUNCATED: &[u8] =
    include_bytes!("../../crates/sofel-subset/tests/fuzz-inputs/adr0216-fuzz-truncated-glyphs.bin");

/// The six bytes that the fuzz target read before the font.
const FUZZ_CONFIG: [u8; 6] = [0x00, 0x00, 0x00, 0x01, 0x01, 0x10];

/// M3 of root ADR 0215 as a fuzz input (182 bytes).
const INPUT_M3: &str = "AAAAAQAAAAEAAAAEAEAAAgAAZ2x5ZgABAAEAAABcAAAAHGhlYWRfEEDdAAAAeAAAADZsb2NhAA4ABQAAAEwAAAAGbWF4cAACUAAAAABUAAAABgAAAAUADgAAAABQAAACAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAABAAAAAAAAAAEAAAAAAABJw9VHXw889QAAA+gAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn base64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => u32::from(c - b'A'),
        b'a'..=b'z' => u32::from(c - b'a') + 26,
        b'0'..=b'9' => u32::from(c - b'0') + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not Base64: {c}"),
    };
    let digits: Vec<u32> = text.bytes().filter(|&c| c != b'=').map(value).collect();
    let mut out = Vec::new();
    for chunk in digits.chunks(4) {
        let n = chunk.iter().fold(0u32, |a, &d| a << 6 | d) << (6 * (4 - chunk.len()));
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    out
}

#[test]
fn adr0216_i2_fuzz_input_with_truncated_glyphs_does_not_fail() {
    let mut data = FUZZ_CONFIG.to_vec();
    data.extend_from_slice(FUZZ_TRUNCATED);
    assert_eq!(data.len(), 2138);
    check_subset(&data);
}

#[test]
fn adr0216_i2_fuzz_input_m3_does_not_fail() {
    let data = base64(INPUT_M3);
    assert_eq!(data.len(), 182);
    check_subset(&data);
}
