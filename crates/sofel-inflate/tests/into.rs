#![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
#[path = "support/deflate.rs"]
mod support;
use sofel_inflate::{Error, deflate_into, gzip_into, zlib, zlib_into, zlib_into_with_hint};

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

#[test]
fn adr0246_i1_into_with_hint_and_deflate_into_preserve_results() {
    let mut bw = support::BitWriter::new();
    let expected = support::build_max_dynamic_block(&mut bw, true, b"hint-and-deflate-into");
    let raw = bw.finish();
    let zlib_bytes = support::wrap_zlib(&raw, &expected);
    let gzip_bytes = support::wrap_gzip(&raw, &expected, None);

    for dirty in [Vec::new(), vec![0x5a; 7], vec![0xc3; 40_000]] {
        let mut out = dirty;
        deflate_into(&raw, expected.len(), &mut out).unwrap();
        assert_eq!(out, expected);

        zlib_into_with_hint(&zlib_bytes, expected.len(), expected.len(), &mut out).unwrap();
        assert_eq!(out, expected);

        gzip_into(&gzip_bytes, expected.len(), &mut out).unwrap();
        assert_eq!(out, expected);
    }

    let mut out = Vec::with_capacity(expected.len() + 64);
    let ptr = out.as_ptr();
    let cap = out.capacity();
    zlib_into_with_hint(&zlib_bytes, expected.len(), expected.len(), &mut out).unwrap();
    assert_eq!(out.as_ptr(), ptr);
    assert_eq!(out.capacity(), cap);

    let mut trailing = raw.clone();
    trailing.push(0);
    assert_eq!(
        deflate_into(&trailing, expected.len(), &mut out),
        Err(Error::Invalid)
    );
    assert_eq!(
        deflate_into(&raw, expected.len() - 1, &mut out),
        Err(Error::Limit)
    );

    // Tiny input with huge hint or forged ISIZE stays conservatively bounded.
    let mut sbw = support::BitWriter::new();
    sbw.put(1, 1);
    sbw.put(1, 2);
    for &b in b"abc" {
        support::fixed_literal(&mut sbw, b);
    }
    sbw.put_msb(0, 7);
    let s_raw = sbw.finish();
    let s_zlib = support::wrap_zlib(&s_raw, b"abc");
    let mut out = Vec::new();
    zlib_into_with_hint(&s_zlib, 1 << 30, 1 << 30, &mut out).unwrap();
    assert_eq!(out, b"abc");
    assert!(out.capacity() <= s_raw.len() * 1032 + 64);

    let s_gzip_forged = support::wrap_gzip(&s_raw, b"abc", Some(u32::MAX));
    let mut out = Vec::new();
    assert_eq!(
        gzip_into(&s_gzip_forged, 1 << 30, &mut out),
        Err(Error::Checksum)
    );
    assert!(out.capacity() <= s_raw.len() * 1032 + 64);
}
