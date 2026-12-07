#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
use sofel_inflate::{Error, zlib, zlib_into};

fn stream() -> Vec<u8> {
    let mut out = Vec::new();
    // One stored block, so the test does not rely on an encoder.
    let text = b"hello hello hello";
    out.extend([120, 1, 1]);
    let len = u16::try_from(text.len()).unwrap();
    out.extend(len.to_le_bytes());
    out.extend((!len).to_le_bytes());
    out.extend(text);
    let (a, b) = text.iter().fold((1u32, 0u32), |(a, b), &x| {
        let a = (a + u32::from(x)) % 65521;
        (a, (b + a) % 65521)
    });
    out.extend((b << 16 | a).to_be_bytes());
    out
}

#[test]
fn adr0165_i4_zlib_into_ignores_previous_contents() {
    let data = stream();
    let expected = zlib(&data, 1 << 10).unwrap();
    assert_eq!(expected, b"hello hello hello");
    for previous in [Vec::new(), vec![7u8; 3], vec![9u8; 4096]] {
        let mut out = previous;
        zlib_into(&data, 1 << 10, &mut out).unwrap();
        assert_eq!(out, expected);
    }
    let mut out = vec![1u8; 100];
    assert_eq!(zlib_into(&data, 4, &mut out), Err(Error::Limit));
    assert_eq!(zlib(&data, 4), Err(Error::Limit));
    let mut broken = data.clone();
    *broken.last_mut().unwrap() ^= 1;
    let mut out = vec![1u8; 100];
    assert_eq!(zlib_into(&broken, 1 << 10, &mut out), Err(Error::Checksum));
}
