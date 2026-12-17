//! Root ADR 0236: the `subset` fuzz target does not panic on the three
//! GDEF fuzz inputs (`crash-a56606ec`, `crash-784ad864`,
//! `crash-284bd815`), because GDEF subtable sanitization now rejects
//! them with `Malformed { tag: GDEF }`.

#![allow(clippy::all, clippy::panic, clippy::indexing_slicing)]

use sofel_read_fuzz::check_subset;

/// `crash-a56606ecc2bea8d87b690df4cbf5581d59f87029` (227 bytes), stored
/// without the first six bytes by the `sofel-subset` tests.
const FUZZ_GDEF_SUBTABLE: &[u8] =
    include_bytes!("../../crates/sofel-subset/tests/fuzz-inputs/adr0236-fuzz-gdef-subtable.bin");

/// The six bytes that the fuzz target read before `FUZZ_GDEF_SUBTABLE`.
const FUZZ_CONFIG: [u8; 6] = [0xd3, 0x97, 0x98, 0xb4, 0xb4, 0xb4];

/// `crash-784ad86461d437b014a7249e49181117fe5dd590` (531 bytes).
const CRASH_784AD864: &str = "05eYtLS0AAEAAAAGAGUBAIRgR0xZRtmXmgAAAAAAAAAALbQvtAEAAAAAAAQAAEdTVUJtYXhw9gAAAAAAAAAAAAA6R0RFRgBBCQAAAAAAAAAAyGhlYWQA9/8AAAAAAAAAAFW0AQAAAAAABAAAR1NVQm1heHD2AAAAAAAAAAAAAE1HREVGAEEJAAAAAAAAAADIaGVhZAD3//z8bWF4cPwAAAAAAAAAAAAAL01WU1RBVAkAAAABQ0ZGILS0AAEAAAAGTVYAAAAAJmhlYWQAAABBUjv8R2dseWb8YGNvegEAAAAAAGVhZWgA/v///wQAYgBP/PxtYXhw/AAAAAAAAAAAAAAvR1NVQgAACQAAAAEAAAAAJmhlYWQAAAAAAAAAAAAAADZTVkcgLBEAALi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLi4uLh0AP////9GSVNE////UgAAAABmcGdtZe4ASkRURgAAAAAAL2hlYWS0AAG4AAAEAAAAAC9oZWFktAABAAAABAAAAABB//8EAEAAAAAAAAAAAAAvaGVhZDdFQkQ2LLQAAQAAAAQAAAAAEQD//////////////////wC4bXR4dWUAAEpEVEZ0";

/// `crash-284bd8151df91b41e3e45794027e6f16b65fc644` (217 bytes).
const CRASH_284BD815: &str = "05eYtLS0AAEAAAAGAGUBAIRgR0xZRtmXmgAAAAAAAAAALbQvtAEAAAAAAAQAAEdTVUJtYXhw9gAAAAAAAAAAAAA6R0RFRgBBCQAAAAAAAAAAyGhlYWQA9/8AAAAAAAAAAFW0AQAAAAAABAAAR1NVQm1heHD2AAAAAAAAAAAAQVQJAABGAEEJAAAAAAAAAADIaGVhZAD3//z8bWF4cPwAAAAAAAAAAAAAL01WU1RBVAkAAAABAENPTFIAZWFkAAAAAAAAAAAAADdFQkQ9AAAAAAAAADYsEQAAdA==";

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
fn adr0236_a3_subset_fuzz_crashes_do_not_panic() {
    let mut data_a56 = FUZZ_CONFIG.to_vec();
    data_a56.extend_from_slice(FUZZ_GDEF_SUBTABLE);
    assert_eq!(data_a56.len(), 227);
    check_subset(&data_a56);

    let data_784 = base64(CRASH_784AD864);
    assert_eq!(data_784.len(), 531);
    check_subset(&data_784);

    let data_284 = base64(CRASH_284BD815);
    assert_eq!(data_284.len(), 217);
    check_subset(&data_284);
}
