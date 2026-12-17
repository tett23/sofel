#![allow(clippy::unwrap_used)]

use sofel_png::{Error, decode, decode_rgba, encode_gray, encode_rgba};

fn xorshift32(state: &mut u32) -> u8 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    u8::try_from(x & 0xff).unwrap_or_default()
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn assert_gray_roundtrip(width: u32, height: u32, pixels: &[u8]) {
    let png = encode_gray(width, height, pixels).unwrap();
    let max_pixels = (width as usize).saturating_mul(height as usize);
    let decoded = decode_rgba(&png, max_pixels).unwrap();
    assert_eq!(decoded.width, width);
    assert_eq!(decoded.height, height);
    let expected: Vec<u8> = pixels.iter().flat_map(|&v| [v, v, v, 255]).collect();
    assert_eq!(decoded.rgba, expected);

    let premul = decode(&png, max_pixels).unwrap();
    assert_eq!(premul.width, width);
    assert_eq!(premul.height, height);
    assert_eq!(premul.bgra, expected);
}

fn assert_rgba_roundtrip(width: u32, height: u32, pixels: &[u8]) {
    let png = encode_rgba(width, height, pixels).unwrap();
    let max_pixels = (width as usize).saturating_mul(height as usize);
    let decoded = decode_rgba(&png, max_pixels).unwrap();
    assert_eq!(decoded.width, width);
    assert_eq!(decoded.height, height);
    assert_eq!(decoded.rgba, pixels);
}

#[test]
fn adr0159_i1_i2_encode_roundtrips_through_decode_rgba() {
    // 1x1 grayscale boundary values (no inversion: 0 -> 0, 255 -> 255)
    assert_gray_roundtrip(1, 1, &[0]);
    assert_gray_roundtrip(1, 1, &[127]);
    assert_gray_roundtrip(1, 1, &[255]);

    // 1x2, 2x1, 7x5 grayscale patterns
    assert_gray_roundtrip(1, 2, &[0, 255]);
    assert_gray_roundtrip(2, 1, &[10, 200]);
    assert_gray_roundtrip(7, 5, &[42; 35]);

    // RLE boundary lengths (> 258 bytes)
    for len in [258usize, 259, 260, 261, 262, 517, 518, 520] {
        let uniform = vec![0x5a; len];
        assert_gray_roundtrip(u32::try_from(len).unwrap(), 1, &uniform);
    }

    // Pseudo-random 7x5 and 33x19 grayscale
    let mut seed = 0x1234_5678u32;
    let rand_gray: Vec<u8> = (0..33 * 19).map(|_| xorshift32(&mut seed)).collect();
    assert_gray_roundtrip(7, 5, rand_gray.get(..35).unwrap());
    assert_gray_roundtrip(33, 19, &rand_gray);

    // 1x1 RGBA including a = 0 with non-zero RGB
    assert_rgba_roundtrip(1, 1, &[12, 34, 56, 0]);
    assert_rgba_roundtrip(1, 1, &[255, 128, 0, 255]);

    // 1x2, 7x5 RGBA
    assert_rgba_roundtrip(1, 2, &[1, 2, 3, 0, 254, 128, 64, 255]);
    assert_rgba_roundtrip(7, 5, &[0; 7 * 5 * 4]);

    // All alpha values 0..=255 in 16x16
    let alpha_ramp: Vec<u8> = (0..=255u8)
        .flat_map(|a| [a.wrapping_mul(3), 255u8.saturating_sub(a), a ^ 0x55, a])
        .collect();
    assert_rgba_roundtrip(16, 16, &alpha_ramp);

    // Pseudo-random 19x13 RGBA
    let rand_rgba: Vec<u8> = (0..19 * 13 * 4).map(|_| xorshift32(&mut seed)).collect();
    assert_rgba_roundtrip(19, 13, &rand_rgba);
}

#[test]
fn adr0159_i3_encode_rejects_invalid_dimensions_and_lengths() {
    assert_eq!(encode_gray(0, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_gray(1, 0, &[]), Err(Error::Invalid));
    assert_eq!(encode_gray(0, 0, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(0, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(1, 0, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(0, 0, &[]), Err(Error::Invalid));

    assert_eq!(encode_gray(1, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_gray(2, 2, &[0; 3]), Err(Error::Invalid));
    assert_eq!(encode_gray(2, 2, &[0; 5]), Err(Error::Invalid));

    assert_eq!(encode_rgba(1, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(1, 1, &[0; 3]), Err(Error::Invalid));
    assert_eq!(encode_rgba(1, 1, &[0; 5]), Err(Error::Invalid));
    assert_eq!(encode_rgba(2, 2, &[0; 15]), Err(Error::Invalid));
    assert_eq!(encode_rgba(2, 2, &[0; 17]), Err(Error::Invalid));

    let over_i32 = (i32::MAX as u32).saturating_add(1);
    assert_eq!(encode_gray(over_i32, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_gray(1, over_i32, &[]), Err(Error::Invalid));
    assert_eq!(encode_gray(u32::MAX, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_gray(1, u32::MAX, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(over_i32, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(1, over_i32, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(u32::MAX, 1, &[]), Err(Error::Invalid));
    assert_eq!(encode_rgba(1, u32::MAX, &[]), Err(Error::Invalid));

    for res in [
        encode_gray(i32::MAX as u32, i32::MAX as u32, &[]),
        encode_rgba(i32::MAX as u32, i32::MAX as u32, &[]),
        encode_gray(100_000, 100_000, &[]),
        encode_rgba(65_536, 65_536, &[]),
    ] {
        assert!(matches!(res, Err(Error::Invalid | Error::Limit)));
    }
}

fn verify_png_structure(
    png: &[u8],
    expected_width: u32,
    expected_height: u32,
    expected_color_type: u8,
    expected_filtered: &[u8],
) {
    let mut rest = png.strip_prefix(b"\x89PNG\r\n\x1a\n").unwrap();
    let mut tags = Vec::new();
    let mut idat = Vec::new();
    while !rest.is_empty() {
        let (len_bytes, tail) = rest.split_first_chunk::<4>().unwrap();
        let len = u32::from_be_bytes(*len_bytes);
        assert!(len <= i32::MAX as u32);
        let chunk_and_crc = tail.split_at(usize::try_from(len).unwrap().saturating_add(4));
        let (tag_and_data, after_data) = chunk_and_crc;
        let (crc_bytes, next_rest) = after_data.split_first_chunk::<4>().unwrap();
        assert_eq!(
            sofel_inflate::crc32(tag_and_data),
            u32::from_be_bytes(*crc_bytes)
        );
        let (tag, body) = tag_and_data.split_first_chunk::<4>().unwrap();
        tags.push(*tag);
        match tag {
            b"IHDR" => {
                assert_eq!(body.len(), 13);
                let mut ihdr = Vec::with_capacity(13);
                ihdr.extend_from_slice(&expected_width.to_be_bytes());
                ihdr.extend_from_slice(&expected_height.to_be_bytes());
                ihdr.extend_from_slice(&[8, expected_color_type, 0, 0, 0]);
                assert_eq!(body, ihdr.as_slice());
            }
            b"IDAT" => {
                assert!(!body.is_empty());
                idat.extend_from_slice(body);
            }
            b"IEND" => {
                assert!(body.is_empty());
                assert!(next_rest.is_empty());
            }
            other => {
                assert_eq!(other, b"IDAT");
            }
        }
        rest = next_rest;
    }
    assert!(tags.len() >= 3);
    assert_eq!(tags.first().unwrap(), b"IHDR");
    assert_eq!(tags.last().unwrap(), b"IEND");
    assert!(
        tags.get(1..tags.len().saturating_sub(1))
            .unwrap()
            .iter()
            .all(|t| t == b"IDAT")
    );
    let raw = sofel_inflate::zlib(&idat, expected_filtered.len()).unwrap();
    assert_eq!(raw, expected_filtered);
}

#[test]
fn adr0159_i4_png_chunks_and_crc_match_spec() {
    let gray_pixels: Vec<u8> = (0..21u8).map(|i| i.wrapping_mul(11)).collect();
    let gray_png = encode_gray(7, 3, &gray_pixels).unwrap();
    let mut expected_gray_filtered = Vec::with_capacity(3 * 8);
    for row in gray_pixels.as_chunks::<7>().0 {
        expected_gray_filtered.push(0);
        expected_gray_filtered.extend_from_slice(row);
    }
    verify_png_structure(&gray_png, 7, 3, 0, &expected_gray_filtered);

    let rgba_pixels: Vec<u8> = (0..84u8).map(|i| i.wrapping_mul(7)).collect();
    let rgba_png = encode_rgba(7, 3, &rgba_pixels).unwrap();
    let mut expected_rgba_filtered = Vec::with_capacity(3 * (1 + 28));
    for row in rgba_pixels.as_chunks::<28>().0 {
        expected_rgba_filtered.push(0);
        expected_rgba_filtered.extend_from_slice(row);
    }
    verify_png_structure(&rgba_png, 7, 3, 6, &expected_rgba_filtered);
}

#[test]
fn adr0159_a1_encode_handles_solid_runs_and_rectangular_stripes() {
    // Grayscale vertical stripe pattern where scanline filter byte 0 matches pixel 0
    let mut gray = Vec::with_capacity(7 * 100);
    for y in 0..100u8 {
        for x in 0..7u8 {
            gray.push(if x == 0 { 0 } else { y });
        }
    }
    assert_gray_roundtrip(7, 100, &gray);

    // RGBA repeated solid color run across multiple scanlines
    let solid_rgba = [12u8, 34, 56, 0].repeat(7 * 3);
    assert_rgba_roundtrip(7, 3, &solid_rgba);
}

#[test]
fn adr0159_a3_encode_is_deterministic() {
    let g1x1 = encode_gray(1, 1, &[0]).unwrap();
    assert_eq!(fnv1a64(&g1x1), 0x6920_f347_da64_0b94);

    let gray = (0..21u8)
        .map(|i| if i % 5 == 0 { 0 } else { i })
        .collect::<Vec<_>>();
    let rgba = (0..84u8).map(|i| i.wrapping_mul(13)).collect::<Vec<_>>();
    let g1 = encode_gray(7, 3, &gray).unwrap();
    let g2 = encode_gray(7, 3, &gray).unwrap();
    assert_eq!(g1, g2);
    assert_eq!(fnv1a64(&g1), 0xee38_ef8f_3f0f_fb58);

    let rle = encode_gray(300, 1, &[0x5a; 300]).unwrap();
    assert_eq!(fnv1a64(&rle), 0xd31e_d363_6e04_f5ea);

    let r1 = encode_rgba(7, 3, &rgba).unwrap();
    let r2 = encode_rgba(7, 3, &rgba).unwrap();
    assert_eq!(r1, r2);
    assert_eq!(fnv1a64(&r1), 0x6aa4_aee6_b195_b07b);
}

#[test]
fn adr0251_i3_encode_png_nmax_boundaries_and_large_roundtrip() {
    let mut seed = 0xdead_beefu32;
    // Boundary lengths around Adler-32 NMAX = 5552 (filtered bytes = h * (1 + row_bytes)):
    // 1 row of width w has (w + 1) filtered bytes.
    for w in [5549u32, 5550, 5551, 5552, 5553, 11103] {
        let pixels: Vec<u8> = (0..w).map(|_| xorshift32(&mut seed)).collect();
        let png = encode_gray(w, 1, &pixels).unwrap();
        let mut expected_filtered = Vec::with_capacity(1 + pixels.len());
        expected_filtered.push(0);
        expected_filtered.extend_from_slice(&pixels);
        verify_png_structure(&png, w, 1, 0, &expected_filtered);
        assert_gray_roundtrip(w, 1, &pixels);
    }

    // Large dimensions from ADR 0251 invariants (256x256 gray/rgba, 1024x64 gray).
    let gray_256: Vec<u8> = (0..256 * 256).map(|_| xorshift32(&mut seed)).collect();
    assert_gray_roundtrip(256, 256, &gray_256);

    let rgba_256: Vec<u8> = (0..256 * 256 * 4).map(|_| xorshift32(&mut seed)).collect();
    assert_rgba_roundtrip(256, 256, &rgba_256);

    let gray_1024x64: Vec<u8> = (0..1024 * 64).map(|_| xorshift32(&mut seed)).collect();
    assert_gray_roundtrip(1024, 64, &gray_1024x64);
}
