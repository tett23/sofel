//! Joining `POST` resources into PFB sections the way FreeType's
//! `Mac_Read_POST_Resource` does (root ADR 0194 I2).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::post_resource;
use sofel_type1::post::{PostError, Resource, to_pfb};

/// The PFB FreeType builds: each `(kind, body)` section, then `80 03`.
fn pfb(sections: &[(u8, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (kind, body) in sections {
        out.extend_from_slice(&[0x80, *kind]);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
    }
    out.extend_from_slice(&[0x80, 3]);
    out
}

fn join(resources: &[(i16, Vec<u8>)]) -> Result<Vec<u8>, PostError> {
    let resources: Vec<Resource<'_>> = resources
        .iter()
        .map(|(id, bytes)| Resource { id: *id, bytes })
        .collect();
    to_pfb(&resources)
}

/// A resource whose length field says `length` and whose flags follow.
fn declared(length: u32, flags: u16) -> Vec<u8> {
    let mut bytes = length.to_be_bytes().to_vec();
    bytes.extend_from_slice(&flags.to_be_bytes());
    bytes
}

#[test]
fn adr0194_i2_joins_resources_in_ascending_id_order() {
    let reversed = [
        (3, post_resource(0x0100, b"c")),
        (2, post_resource(0x0100, b"b")),
        (1, post_resource(0x0100, b"a")),
    ];
    assert_eq!(join(&reversed), Ok(pfb(&[(1, b"abc")])));
}

#[test]
fn adr0194_i2_orders_ids_as_signed_16_bit_values() {
    let signed = [
        (1, post_resource(0x0100, b"B")),
        (-1, post_resource(0x0100, b"A")),
    ];
    assert_eq!(join(&signed), Ok(pfb(&[(1, b"AB")])));
}

#[test]
fn adr0194_i2_skips_comment_resources() {
    let commented = [
        (1, post_resource(0x0100, b"A")),
        (2, post_resource(0x0000, b"comment")),
        (3, post_resource(0x0100, b"B")),
    ];
    assert_eq!(join(&commented), Ok(pfb(&[(1, b"AB")])));
}

#[test]
fn adr0194_i2_starts_sections_on_type_change_and_stops_at_the_end_mark() {
    let mixed = [
        (1, post_resource(0x0100, b"A")),
        (2, post_resource(0x0100, b"B")),
        (3, post_resource(0x0200, &[1, 2])),
        (4, post_resource(0x0500, &[])),
        (5, post_resource(0x0100, b"ignored")),
    ];
    assert_eq!(join(&mixed), Ok(pfb(&[(1, b"AB"), (2, &[1, 2])])));
}

#[test]
fn adr0194_i2_first_binary_resource_leaves_an_empty_ascii_section() {
    let binary = [
        (1, post_resource(0x0200, &[9, 8, 7])),
        (2, post_resource(0x0500, &[])),
    ];
    assert_eq!(join(&binary), Ok(pfb(&[(1, b""), (2, &[9, 8, 7])])));
    // Alone, the binary resource does not fit FreeType's buffer: the empty
    // ASCII section's header uses six bytes the lengths did not reserve.
    assert_eq!(
        join(&[(1, post_resource(0x0200, &[9, 8, 7]))]),
        Err(PostError::Overflow)
    );
}

#[test]
fn adr0194_i2_length_two_and_zero_have_empty_bodies() {
    for length in [2, 0] {
        let empty = [
            (1, declared(length, 0x0100)),
            (2, post_resource(0x0100, b"A")),
        ];
        assert_eq!(join(&empty), Ok(pfb(&[(1, b"A")])), "length {length}");
    }
}

#[test]
fn adr0194_i2_length_over_the_resource_limit_is_an_error() {
    let mut long = declared(0x0100_0000, 0x0100);
    long.resize(4 + 0x0100_0000, 0);
    assert_eq!(join(&[(1, long)]), Err(PostError::TooLong));
    let mut at_limit = declared(0x00FF_FFFF, 0x0100);
    at_limit.resize(4 + 0x00FF_FFFF, 0);
    // A single resource at the limit still fails, because FreeType adds
    // six bytes of section header to the total.
    assert_eq!(join(&[(1, at_limit)]), Err(PostError::TooLong));
    let mut half = declared(0x0080_0000, 0x0100);
    half.resize(4 + 0x0080_0000, 0);
    assert_eq!(
        join(&[(1, half.clone()), (2, half)]),
        Err(PostError::TooLong)
    );
    let mut fits = declared(0x00FF_FFF0, 0x0100);
    fits.resize(4 + 0x00FF_FFF0, b'x');
    let joined = join(&[(1, fits)]).unwrap();
    assert_eq!(joined.len(), 6 + 0x00FF_FFEE + 2);
}

#[test]
fn adr0194_i2_sections_beyond_the_reserved_buffer_are_an_error() {
    let alternating = [
        (1, declared(0, 0x0200)),
        (2, declared(0, 0x0100)),
        (3, declared(0, 0x0200)),
    ];
    assert_eq!(join(&alternating), Err(PostError::Overflow));
    assert_eq!(join(&[]), Err(PostError::Overflow));
}

#[test]
fn adr0194_i2_resource_shorter_than_its_length_is_an_error() {
    let mut short = post_resource(0x0100, b"ABCD");
    short.pop();
    assert_eq!(join(&[(1, short)]), Err(PostError::Truncated));
    assert_eq!(join(&[(1, vec![0, 0, 0])]), Err(PostError::Truncated));
}
