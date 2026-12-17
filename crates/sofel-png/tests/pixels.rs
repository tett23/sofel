#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
use sofel_png::{decode, decode_rgba};
#[test]
fn adr0066_i1_decode_all_color_types_depths_and_interlace() {
    check(
        0,
        1,
        &[128],
        &[255, 255, 255, 255],
        &[120, 156, 99, 104, 0, 0, 0, 130, 0, 129],
    );
    check(
        0,
        2,
        &[192],
        &[255, 255, 255, 255],
        &[120, 156, 99, 56, 0, 0, 0, 194, 0, 193],
    );
    check(
        0,
        4,
        &[240],
        &[255, 255, 255, 255],
        &[120, 156, 99, 248, 0, 0, 0, 242, 0, 241],
    );
    check(
        0,
        8,
        &[255],
        &[255, 255, 255, 255],
        &[120, 156, 99, 248, 15, 0, 1, 1, 1, 0],
    );
    check(
        0,
        16,
        &[255, 255],
        &[255, 255, 255, 255],
        &[120, 156, 99, 248, 255, 31, 0, 3, 0, 1, 255],
    );
    check(
        2,
        8,
        &[255, 0, 0],
        &[0, 0, 255, 255],
        &[120, 156, 99, 248, 207, 192, 0, 0, 3, 1, 1, 0],
    );
    check(
        2,
        16,
        &[255, 255, 0, 0, 0, 0],
        &[0, 0, 255, 255],
        &[120, 156, 99, 248, 255, 159, 1, 8, 0, 10, 252, 1, 255],
    );
    check(
        3,
        1,
        &[128],
        &[32, 16, 8, 128],
        &[120, 156, 99, 104, 0, 0, 0, 130, 0, 129],
    );
    check(
        3,
        2,
        &[64],
        &[32, 16, 8, 128],
        &[120, 156, 99, 112, 0, 0, 0, 66, 0, 65],
    );
    check(
        3,
        4,
        &[16],
        &[32, 16, 8, 128],
        &[120, 156, 99, 16, 0, 0, 0, 18, 0, 17],
    );
    check(
        3,
        8,
        &[1],
        &[32, 16, 8, 128],
        &[120, 156, 99, 96, 4, 0, 0, 3, 0, 2],
    );
    check(
        4,
        8,
        &[255, 127],
        &[127, 127, 127, 127],
        &[120, 156, 99, 248, 95, 15, 0, 2, 128, 1, 127],
    );
    check(
        4,
        16,
        &[255, 255, 127, 255],
        &[127, 127, 127, 127],
        &[120, 156, 99, 248, 255, 191, 254, 63, 0, 8, 251, 3, 125],
    );
    check(
        6,
        8,
        &[255, 0, 0, 127],
        &[0, 0, 127, 127],
        &[120, 156, 99, 248, 207, 192, 80, 15, 0, 4, 128, 1, 127],
    );
    check(
        6,
        16,
        &[255, 255, 0, 0, 0, 0, 127, 255],
        &[0, 0, 127, 127],
        &[
            120, 156, 99, 248, 255, 159, 1, 8, 234, 255, 3, 0, 16, 247, 3, 125,
        ],
    );
}
fn chunk(png: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
    png.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
    png.extend(tag);
    png.extend(body);
    png.extend(sofel_inflate::crc32(&[tag.as_slice(), body].concat()).to_be_bytes());
}
fn check(color: u8, depth: u8, _raw: &[u8], expected: &[u8], encoded: &[u8]) {
    for interlace in [0, 1] {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(
            &mut png,
            b"IHDR",
            &[0, 0, 0, 1, 0, 0, 0, 1, depth, color, 0, 0, interlace],
        );
        if color == 3 {
            chunk(&mut png, b"PLTE", &[0, 0, 0, 16, 32, 64]);
            chunk(&mut png, b"tRNS", &[255, 128]);
        }
        chunk(&mut png, b"IDAT", encoded);
        chunk(&mut png, b"IEND", &[]);
        let result = decode(&png, 1).unwrap();
        assert_eq!(result.bgra, expected);
        assert_eq!((result.width, result.height), (1, 1));
        assert!(decode(&png, 0).is_err());
        let last = png.last_mut().unwrap();
        *last ^= 1;
        assert!(decode(&png, 1).is_err());
    }
}

#[test]
fn adr0066_i1_adam7_passes_reset_filters_and_place_every_pixel() {
    let image = decode(include_bytes!("data/adam7-rgba.png"), 81).unwrap();
    let expected: Vec<_> = (0u8..9)
        .flat_map(|y| (0u8..9).flat_map(move |x| [(x + y) * 13, y * 19, x * 17, 255]))
        .collect();
    assert_eq!(image.bgra, expected);
}

#[test]
fn adr0246_i2_passes_covers_all_adam7_sizes() {
    fn adler32(data: &[u8]) -> u32 {
        let mut s1 = 1u32;
        let mut s2 = 0u32;
        for &b in data {
            s1 = (s1 + u32::from(b)) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        (s2 << 16) | s1
    }
    fn zlib_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01];
        let n = u16::try_from(data.len()).unwrap();
        out.push(1);
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&(!n).to_le_bytes());
        out.extend_from_slice(data);
        out.extend_from_slice(&adler32(data).to_be_bytes());
        out
    }
    fn paeth(a: u8, b: u8, c: u8) -> u8 {
        let p = i32::from(a) + i32::from(b) - i32::from(c);
        let da = p.abs_diff(i32::from(a));
        let db = p.abs_diff(i32::from(b));
        let dc = p.abs_diff(i32::from(c));
        if da <= db && da <= dc {
            a
        } else if db <= dc {
            b
        } else {
            c
        }
    }
    fn encode_adam7_rgba(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
        const STEPS: [(usize, usize, usize, usize); 7] = [
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ];
        let mut raw = Vec::new();
        for (pass_idx, &(x0, y0, dx, dy)) in STEPS.iter().enumerate() {
            let pw = w.saturating_sub(x0).div_ceil(dx);
            let ph = h.saturating_sub(y0).div_ceil(dy);
            if pw == 0 || ph == 0 {
                continue;
            }
            let row_bytes = pw * 4;
            let mut prev = vec![0u8; row_bytes];
            for py in 0..ph {
                let y = y0 + py * dy;
                let mut cur = Vec::with_capacity(row_bytes);
                for px in 0..pw {
                    let x = x0 + px * dx;
                    let off = (y * w + x) * 4;
                    cur.extend_from_slice(&rgba[off..off + 4]);
                }
                let filter = ((pass_idx + py) % 5) as u8;
                raw.push(filter);
                for (i, &v) in cur.iter().enumerate() {
                    let a = i.checked_sub(4).map_or(0, |j| cur[j]);
                    let b = prev[i];
                    let c = i.checked_sub(4).map_or(0, |j| prev[j]);
                    let pred = match filter {
                        0 => 0,
                        1 => a,
                        2 => b,
                        3 => u8::midpoint(a, b),
                        _ => paeth(a, b, c),
                    };
                    raw.push(v.wrapping_sub(pred));
                }
                prev = cur;
            }
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 1]);
        chunk(&mut png, b"IHDR", &ihdr);
        chunk(&mut png, b"IDAT", &zlib_stored(&raw));
        chunk(&mut png, b"IEND", &[]);
        png
    }

    for w in 1..=16usize {
        for h in 1..=16usize {
            let mut expected = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                for x in 0..w {
                    expected.extend_from_slice(&[
                        ((x * 13 + y * 5) & 0xff) as u8,
                        ((y * 29 + x * 3) & 0xff) as u8,
                        (((x ^ y) * 19 + 7) & 0xff) as u8,
                        255,
                    ]);
                }
            }
            let png = encode_adam7_rgba(w, h, &expected);
            let decoded = decode_rgba(&png, w * h).unwrap();
            assert_eq!((decoded.width as usize, decoded.height as usize), (w, h));
            assert_eq!(decoded.rgba, expected, "size {w}x{h}");
        }
    }
}
