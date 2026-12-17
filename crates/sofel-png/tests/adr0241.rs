#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_png::{
    Error, Image, RgbaImage, Scratch, decode, decode_for_paint, decode_for_paint_into, decode_into,
    decode_rgba, decode_rgba_into,
};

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
    if data.is_empty() {
        out.extend([0x01, 0, 0, 0xff, 0xff]);
    } else {
        let chunks: Vec<_> = data.chunks(65_535).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            let last = u8::from(i + 1 == chunks.len());
            let len = u16::try_from(chunk.len()).unwrap();
            out.push(last);
            out.extend(len.to_le_bytes());
            out.extend((!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out.extend(adler32(data).to_be_bytes());
    out
}

fn push_chunk(png: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
    png.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
    png.extend(tag);
    png.extend(body);
    let mut crc_input = Vec::with_capacity(4 + body.len());
    crc_input.extend_from_slice(tag);
    crc_input.extend_from_slice(body);
    png.extend(sofel_inflate::crc32(&crc_input).to_be_bytes());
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

fn filter_row(filter: u8, stride: usize, current: &[u8], previous: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + current.len());
    out.push(filter);
    for (i, &v) in current.iter().enumerate() {
        let a = i.checked_sub(stride).map_or(0, |j| current[j]);
        let b = previous[i];
        let c = i.checked_sub(stride).map_or(0, |j| previous[j]);
        let pred = match filter {
            0 => 0,
            1 => a,
            2 => b,
            3 => u8::midpoint(a, b),
            4 => paeth(a, b, c),
            _ => unreachable!(),
        };
        out.push(v.wrapping_sub(pred));
    }
    out
}

fn channels(color: u8) -> usize {
    match color {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => unreachable!(),
    }
}

fn sample_byte(depth: u8, v: u16) -> u8 {
    match depth {
        16 => (v >> 8) as u8,
        8 => v as u8,
        1 => (v * 255) as u8,
        2 => (v * 85) as u8,
        4 => (v * 17) as u8,
        _ => unreachable!(),
    }
}

struct ImageSpec<'a> {
    width: usize,
    height: usize,
    color: u8,
    depth: u8,
    interlace: u8,
    palette: &'a [u8],
    trns: &'a [u8],
    filters: &'a [u8],
    samples: &'a [[u16; 4]],
}

fn build_png(spec: &ImageSpec<'_>) -> (Vec<u8>, Option<Vec<u8>>) {
    let ch = channels(spec.color);
    let bpp = ch * usize::from(spec.depth);
    let stride = bpp.div_ceil(8);
    let passes: &[(usize, usize, usize, usize)] = if spec.interlace == 1 {
        &[
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ]
    } else {
        &[(0, 0, 1, 1)]
    };

    let mut raw = Vec::new();
    let mut filter_idx = 0usize;
    for &(px0, py0, dx, dy) in passes {
        let pw = spec.width.saturating_sub(px0).div_ceil(dx);
        let ph = spec.height.saturating_sub(py0).div_ceil(dy);
        if pw == 0 || ph == 0 {
            continue;
        }
        let row_bytes = (pw * bpp).div_ceil(8);
        let mut prev = vec![0u8; row_bytes];
        for py in 0..ph {
            let y = py0 + py * dy;
            let mut row = vec![0u8; row_bytes];
            for px in 0..pw {
                let x = px0 + px * dx;
                let s = spec.samples[y * spec.width + x];
                for (c, &val) in s.iter().take(ch).enumerate() {
                    let bit = (px * ch + c) * usize::from(spec.depth);
                    if spec.depth == 16 {
                        let be = val.to_be_bytes();
                        row[bit / 8] = be[0];
                        row[bit / 8 + 1] = be[1];
                    } else {
                        let shift = 8 - usize::from(spec.depth) - (bit % 8);
                        let mask = (1u16 << spec.depth) - 1;
                        row[bit / 8] |= ((val & mask) as u8) << shift;
                    }
                }
            }
            let f = spec.filters[filter_idx % spec.filters.len()];
            filter_idx += 1;
            raw.extend(filter_row(f, stride, &row, &prev));
            prev = row;
        }
    }

    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend(u32::try_from(spec.width).unwrap().to_be_bytes());
    ihdr.extend(u32::try_from(spec.height).unwrap().to_be_bytes());
    ihdr.extend([spec.depth, spec.color, 0, 0, spec.interlace]);
    push_chunk(&mut png, b"IHDR", &ihdr);
    if !spec.palette.is_empty() {
        push_chunk(&mut png, b"PLTE", spec.palette);
    }
    if !spec.trns.is_empty() {
        push_chunk(&mut png, b"tRNS", spec.trns);
    }
    push_chunk(&mut png, b"IDAT", &zlib_stored(&raw));
    push_chunk(&mut png, b"IEND", &[]);

    let mut expected = Vec::with_capacity(spec.width * spec.height * 4);
    for &[r, g, b, a] in spec.samples {
        let px = match spec.color {
            0 => {
                let v = sample_byte(spec.depth, r);
                let alpha = if spec.trns == r.to_be_bytes() { 0 } else { 255 };
                [v, v, v, alpha]
            }
            2 => {
                let tr = [r.to_be_bytes(), g.to_be_bytes(), b.to_be_bytes()].concat();
                let alpha = if spec.trns == tr.as_slice() { 0 } else { 255 };
                [
                    sample_byte(spec.depth, r),
                    sample_byte(spec.depth, g),
                    sample_byte(spec.depth, b),
                    alpha,
                ]
            }
            3 => {
                let idx = usize::from(r);
                if idx * 3 + 2 >= spec.palette.len() {
                    return (png, None);
                }
                [
                    spec.palette[idx * 3],
                    spec.palette[idx * 3 + 1],
                    spec.palette[idx * 3 + 2],
                    spec.trns.get(idx).copied().unwrap_or(255),
                ]
            }
            4 => {
                let v = sample_byte(spec.depth, r);
                [v, v, v, sample_byte(spec.depth, g)]
            }
            6 => [
                sample_byte(spec.depth, r),
                sample_byte(spec.depth, g),
                sample_byte(spec.depth, b),
                sample_byte(spec.depth, a),
            ],
            _ => unreachable!(),
        };
        expected.extend_from_slice(&px);
    }
    (png, Some(expected))
}

fn ref_premultiply(rgba: &[u8], for_paint: bool) -> Vec<u8> {
    let mul = |c: u8, a: u8| -> u8 {
        if for_paint {
            ((u32::from(c) * u32::from(a) + 255) >> 8) as u8
        } else {
            let t = u32::from(c) * u32::from(a) + 128;
            ((t + (t >> 8)) >> 8) as u8
        }
    };
    let mut out = Vec::with_capacity(rgba.len());
    for &[r, g, b, a] in rgba.as_chunks::<4>().0 {
        out.extend_from_slice(&[mul(b, a), mul(g, a), mul(r, a), a]);
    }
    out
}

fn dirty_scratch() -> Scratch {
    let big_samples: Vec<[u16; 4]> = (0u32..64 * 48)
        .map(|i| {
            [
                ((i * 13) % 256) as u16,
                ((i * 29) % 256) as u16,
                ((i * 47) % 256) as u16,
                ((i * 71) % 256) as u16,
            ]
        })
        .collect();
    let (big_png, _) = build_png(&ImageSpec {
        width: 64,
        height: 48,
        color: 6,
        depth: 8,
        interlace: 0,
        palette: &[],
        trns: &[],
        filters: &[0, 1, 2, 3, 4],
        samples: &big_samples,
    });
    let mut scratch = Scratch::default();
    let mut img = Image::default();
    decode_into(&big_png, 1 << 20, &mut scratch, &mut img).unwrap();
    scratch
}

fn assert_decodes_match(png: &[u8], expected_rgba: Option<&[u8]>, label: &str) {
    let limit = 1 << 20;
    let res_decode = decode(png, limit);
    let res_paint = decode_for_paint(png, limit);
    let res_rgba = decode_rgba(png, limit);

    match expected_rgba {
        Some(expected_rgba) => {
            let expected_bgra = ref_premultiply(expected_rgba, false);
            let expected_paint = ref_premultiply(expected_rgba, true);
            assert_eq!(res_rgba.as_ref().unwrap().rgba, expected_rgba, "{label}");
            assert_eq!(res_decode.as_ref().unwrap().bgra, expected_bgra, "{label}");
            assert_eq!(res_paint.as_ref().unwrap().bgra, expected_paint, "{label}");

            for dirty_len in [0usize, 1, 7, 1024, 1 << 16] {
                let mut scratch = dirty_scratch();
                let mut img = Image {
                    width: 99,
                    height: 77,
                    bgra: vec![0xa5; dirty_len],
                };
                decode_into(png, limit, &mut scratch, &mut img).unwrap();
                assert_eq!(img.bgra, expected_bgra, "{label} dirty={dirty_len}");

                img.bgra = vec![0x5a; dirty_len];
                decode_for_paint_into(png, limit, &mut scratch, &mut img).unwrap();
                assert_eq!(img.bgra, expected_paint, "{label} paint dirty={dirty_len}");

                let mut rgba = RgbaImage {
                    width: 88,
                    height: 66,
                    rgba: vec![0x3c; dirty_len],
                };
                decode_rgba_into(png, limit, &mut scratch, &mut rgba).unwrap();
                assert_eq!(rgba.rgba, expected_rgba, "{label} rgba dirty={dirty_len}");
            }
        }
        None => {
            assert_eq!(res_decode.err(), Some(Error::Invalid), "{label}");
            assert_eq!(res_paint.err(), Some(Error::Invalid), "{label}");
            assert_eq!(res_rgba.err(), Some(Error::Invalid), "{label}");

            let mut scratch = dirty_scratch();
            let mut img = Image {
                width: 9,
                height: 9,
                bgra: vec![0xa5; 1024],
            };
            assert_eq!(
                decode_into(png, limit, &mut scratch, &mut img).err(),
                Some(Error::Invalid),
                "{label}"
            );
            assert_eq!(
                decode_for_paint_into(png, limit, &mut scratch, &mut img).err(),
                Some(Error::Invalid),
                "{label}"
            );
            let mut rgba = RgbaImage {
                width: 9,
                height: 9,
                rgba: vec![0xa5; 1024],
            };
            assert_eq!(
                decode_rgba_into(png, limit, &mut scratch, &mut rgba).err(),
                Some(Error::Invalid),
                "{label}"
            );
        }
    }
}

#[test]
fn adr0241_i1_png_decode_matches_reference_with_dirty_buffers() {
    let kinds = [
        (0u8, 1u8),
        (0, 2),
        (0, 4),
        (0, 8),
        (0, 16),
        (2, 8),
        (2, 16),
        (3, 1),
        (3, 2),
        (3, 4),
        (3, 8),
        (4, 8),
        (4, 16),
        (6, 8),
        (6, 16),
    ];

    let full_palette: Vec<u8> = (0u32..256)
        .flat_map(|i| {
            [
                ((i * 37) % 256) as u8,
                ((i * 73 + 11) % 256) as u8,
                ((i * 131 + 29) % 256) as u8,
            ]
        })
        .collect();
    let full_trns: Vec<u8> = (0u32..256).map(|i| ((i * 53 + 7) % 256) as u8).collect();

    for (color, depth) in kinds {
        let max_val = (1u32 << depth) - 1;
        let palette = if color == 3 {
            let count = (1usize << depth).min(256);
            &full_palette[..count * 3]
        } else {
            &[]
        };
        for interlace in [0u8, 1] {
            for &(width, height) in &[(1usize, 1usize), (7, 5), (17, 4)] {
                let samples: Vec<[u16; 4]> = (0..width * height)
                    .map(|i| {
                        let c = |k: usize| {
                            let v = ((i * 17 + k * 53 + 3) as u32) & max_val;
                            v as u16
                        };
                        [c(0), c(1), c(2), c(3)]
                    })
                    .collect();
                let trns_variants: &[&[u8]] = match color {
                    0 => &[&[], &[0, (samples[0][0] & 0xff) as u8]],
                    2 => &[&[], &[0, 1, 0, 2, 0, 3]],
                    3 => &[&[], &full_trns[..1], &full_trns[..palette.len() / 3]],
                    _ => &[&[]],
                };
                for (ti, trns) in trns_variants.iter().enumerate() {
                    let trns_fixed: Vec<u8> = if color == 0 && !trns.is_empty() {
                        samples[0][0].to_be_bytes().to_vec()
                    } else if color == 2 && !trns.is_empty() {
                        [
                            samples[0][0].to_be_bytes(),
                            samples[0][1].to_be_bytes(),
                            samples[0][2].to_be_bytes(),
                        ]
                        .concat()
                    } else {
                        trns.to_vec()
                    };
                    let (png, expected) = build_png(&ImageSpec {
                        width,
                        height,
                        color,
                        depth,
                        interlace,
                        palette,
                        trns: &trns_fixed,
                        filters: &[0, 1, 2, 3, 4],
                        samples: &samples,
                    });
                    assert_decodes_match(
                        &png,
                        expected.as_deref(),
                        &format!("c={color} d={depth} i={interlace} {width}x{height} t={ti}"),
                    );
                }
            }
        }
    }

    // 8-bit palette boundaries: 1, 2, 255, 256 entries + out-of-range indices on row > 0.
    for entries in [1usize, 2, 17, 255, 256] {
        let palette = &full_palette[..entries * 3];
        let trns = &full_trns[..(entries / 2).max(1)];
        for interlace in [0u8, 1] {
            let valid_samples: Vec<[u16; 4]> = (0..19 * 4)
                .map(|i| [(i % entries) as u16, 0, 0, 0])
                .collect();
            let (png, expected) = build_png(&ImageSpec {
                width: 19,
                height: 4,
                color: 3,
                depth: 8,
                interlace,
                palette,
                trns,
                filters: &[0, 1, 2, 3, 4],
                samples: &valid_samples,
            });
            assert_decodes_match(
                &png,
                expected.as_deref(),
                &format!("plte entries={entries} i={interlace}"),
            );

            if entries < 256 {
                let mut bad_samples = valid_samples;
                bad_samples[19 * 2 + 11][0] = entries as u16;
                let (bad_png, expected_bad) = build_png(&ImageSpec {
                    width: 19,
                    height: 4,
                    color: 3,
                    depth: 8,
                    interlace,
                    palette,
                    trns,
                    filters: &[1, 4, 2, 3],
                    samples: &bad_samples,
                });
                assert!(expected_bad.is_none());
                assert_decodes_match(
                    &bad_png,
                    None,
                    &format!("plte oob entries={entries} i={interlace}"),
                );
            }
        }
    }
}

#[test]
fn adr0241_i3_reused_buffers_avoid_reallocation() {
    let palette: Vec<u8> = (0..16)
        .flat_map(|i| [i * 15, 255 - i * 15, i * 9])
        .collect();
    let trns: Vec<u8> = (0..8).map(|i| i * 30).collect();
    let samples: Vec<[u16; 4]> = (0u16..16 * 8).map(|i| [i % 16, 0, 0, 0]).collect();
    let (png_plte, expected_plte) = build_png(&ImageSpec {
        width: 16,
        height: 8,
        color: 3,
        depth: 8,
        interlace: 0,
        palette: &palette,
        trns: &trns,
        filters: &[0, 1, 2, 3, 4],
        samples: &samples,
    });
    let rgba_samples: Vec<[u16; 4]> = (0u16..10 * 6).map(|i| [i * 3, i * 5, i * 7, 200]).collect();
    let (png_rgba, expected_rgba) = build_png(&ImageSpec {
        width: 10,
        height: 6,
        color: 6,
        depth: 8,
        interlace: 0,
        palette: &[],
        trns: &[],
        filters: &[4, 3, 2, 1, 0],
        samples: &rgba_samples,
    });

    let mut scratch = dirty_scratch();
    let mut image = Image {
        width: 0,
        height: 0,
        bgra: vec![0xaa; 8192],
    };
    let ptr = image.bgra.as_ptr();
    let cap = image.bgra.capacity();

    decode_for_paint_into(&png_plte, 1 << 20, &mut scratch, &mut image).unwrap();
    assert_eq!(image.bgra.as_ptr(), ptr);
    assert_eq!(image.bgra.capacity(), cap);
    assert_eq!(image.bgra.len(), 16 * 8 * 4);
    assert_eq!(image.bgra, ref_premultiply(&expected_plte.unwrap(), true));

    decode_into(&png_rgba, 1 << 20, &mut scratch, &mut image).unwrap();
    assert_eq!(image.bgra.as_ptr(), ptr);
    assert_eq!(image.bgra.capacity(), cap);
    assert_eq!(image.bgra.len(), 10 * 6 * 4);
    assert_eq!(image.bgra, ref_premultiply(&expected_rgba.unwrap(), false));
}
