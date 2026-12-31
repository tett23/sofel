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

#[test]
fn adr0255_i4_adr0169_i1_simd_raster_kernels_match_scalar() {
    let mut rng = Rng(0x736f_6665_6c5f_3235);
    for len in [
        0usize, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65,
    ] {
        for fill_nonzero in [true, false] {
            for init_cover in [0i32, 512 * 128, -512 * 200, 512 * 300] {
                let cells_orig: Vec<[i32; 2]> = (0..len)
                    .map(|_| {
                        let c = ((rng.next() % 513) as i32) - 256;
                        let a = ((rng.next() % 131072) as i32) - 65536;
                        [c, a]
                    })
                    .collect();
                let mut cells_simd = cells_orig.clone();
                let mut cells_scalar = cells_orig;
                let mut dst_simd = vec![0xAAu8; len];
                let mut dst_scalar = vec![0xAAu8; len];

                let c_simd = sofel_simd::sweep_cells(
                    &mut cells_simd,
                    &mut dst_simd,
                    init_cover,
                    fill_nonzero,
                );
                let c_scalar = scalar::sweep_cells(
                    &mut cells_scalar,
                    &mut dst_scalar,
                    init_cover,
                    fill_nonzero,
                );
                assert_eq!(c_simd, c_scalar, "sweep_cells cover len={len}");
                assert_eq!(dst_simd, dst_scalar, "sweep_cells dst len={len}");
                assert!(
                    cells_simd.iter().all(|&c| c == [0, 0]),
                    "sweep_cells zeroing len={len}"
                );
            }
        }
    }

    for n_px in [0usize, 1, 2, 3, 4, 5, 7, 8, 15, 16, 17, 33] {
        for fill_nonzero in [true, false] {
            for empty_mask in [0u8, 0b0001, 0b1010, 0b1110, 0b1111] {
                let mut rows_simd_storage: [Vec<[i32; 2]>; 4] = Default::default();
                let mut rows_scalar_storage: [Vec<[i32; 2]>; 4] = Default::default();
                for dr in 0..4 {
                    if (empty_mask & (1 << dr)) == 0 {
                        let row: Vec<[i32; 2]> = (0..n_px * 4)
                            .map(|_| {
                                let c = ((rng.next() % 513) as i32) - 256;
                                let a = ((rng.next() % 131072) as i32) - 65536;
                                [c, a]
                            })
                            .collect();
                        rows_simd_storage[dr] = row.clone();
                        rows_scalar_storage[dr] = row;
                    }
                }
                let mut covers_simd = [
                    if empty_mask & 1 != 0 {
                        512 * 100
                    } else {
                        -512 * 40
                    },
                    0,
                    512 * 300,
                    -512 * 255,
                ];
                let mut covers_scalar = covers_simd;
                let mut dst_simd = vec![0x55u8; n_px];
                let mut dst_scalar = vec![0x55u8; n_px];

                let [s0, s1, s2, s3] = &mut rows_simd_storage;
                sofel_simd::sweep_cells_4x4(
                    [
                        s0.as_mut_slice(),
                        s1.as_mut_slice(),
                        s2.as_mut_slice(),
                        s3.as_mut_slice(),
                    ],
                    &mut dst_simd,
                    &mut covers_simd,
                    fill_nonzero,
                );
                let [r0, r1, r2, r3] = &mut rows_scalar_storage;
                scalar::sweep_cells_4x4(
                    [
                        r0.as_mut_slice(),
                        r1.as_mut_slice(),
                        r2.as_mut_slice(),
                        r3.as_mut_slice(),
                    ],
                    &mut dst_scalar,
                    &mut covers_scalar,
                    fill_nonzero,
                );
                assert_eq!(dst_simd, dst_scalar, "sweep_cells_4x4 dst n_px={n_px}");
                assert_eq!(
                    covers_simd, covers_scalar,
                    "sweep_cells_4x4 covers n_px={n_px}"
                );
                for (dr, row) in rows_simd_storage.iter().enumerate() {
                    assert!(
                        row.iter().all(|&c| c == [0, 0]),
                        "sweep_cells_4x4 zeroing dr={dr}"
                    );
                }
            }
        }
    }

    for len in [0usize, 1, 2, 7, 8, 9, 15, 16, 17, 31, 32, 33] {
        for start in [0u16, 0xFFF0, u16::MAX - 5, u16::MAX] {
            for val in [0u16, 1, 16, 64, 0x4000, u16::MAX] {
                let mut simd_buf = vec![start; len];
                let mut scalar_buf = vec![start; len];
                sofel_simd::add_u16_sat(&mut simd_buf, val);
                scalar::add_u16_sat(&mut scalar_buf, val);
                assert_eq!(
                    simd_buf, scalar_buf,
                    "add_u16_sat len={len} start={start} val={val}"
                );
            }
        }

        let vals: Vec<u16> = (0..len)
            .map(|i| match i % 5 {
                0 => 0,
                1 => 127,
                2 => 255,
                3 => 256,
                _ => u16::MAX,
            })
            .collect();
        let mut src_simd = vals.clone();
        let mut src_scalar = vals;
        let mut dst_simd = vec![0x99u8; len];
        let mut dst_scalar = vec![0x99u8; len];
        sofel_simd::clamp_u16_to_u8_zero(&mut dst_simd, &mut src_simd);
        scalar::clamp_u16_to_u8_zero(&mut dst_scalar, &mut src_scalar);
        assert_eq!(dst_simd, dst_scalar, "clamp_u16_to_u8_zero dst len={len}");
        assert!(src_simd.iter().all(|&v| v == 0), "clamp zeroing len={len}");
    }
}

#[test]
fn adr0402_i3_delta_sweeps_match_scalar() {
    type Sweep = fn(&mut [i32], usize, &mut [u8], usize, usize, bool);
    let pairs: [(Sweep, Sweep, usize); 2] = [
        (sofel_simd::sweep_deltas, scalar::sweep_deltas, 1),
        (sofel_simd::sweep_deltas_4x4, scalar::sweep_deltas_4x4, 4),
    ];
    let mut rng = Rng(0x6465_6c74_6173_3031);
    for (simd, plain, samples) in pairs {
        for width in (0usize..=20).chain([31, 32, 33, 63, 64, 65]) {
            for rows in [0usize, 1, 2, 3, 7] {
                for slack in [0usize, 1, 9, 16] {
                    // The range of the values: small, a full pixel, many
                    // windings, and all of `i32`.
                    for range in [600u32, 1 << 18, 1 << 26, u32::MAX] {
                        for fill_nonzero in [true, false] {
                            let stride = (width * samples + slack).next_multiple_of(8);
                            let mut a: Vec<i32> = (0..stride * rows * samples + 3)
                                .map(|_| {
                                    let v = rng.next() as u32 % range;
                                    v.wrapping_sub(range / 2).cast_signed()
                                })
                                .collect();
                            let mut b = a.clone();
                            let len = (width * rows + stride / samples).saturating_sub(width);
                            let (mut x, mut y) = (vec![7u8; len], vec![7u8; len]);
                            simd(&mut a, stride, &mut x, width, rows, fill_nonzero);
                            plain(&mut b, stride, &mut y, width, rows, fill_nonzero);
                            let n = width * rows;
                            let what = format!("{width}x{rows} {stride} {range} {samples}");
                            assert_eq!(x.get(..n), y.get(..n), "{what}");
                            assert_eq!(a, b, "{what}");
                            if width > 0 && rows > 0 {
                                let used = stride * rows * samples;
                                assert!(
                                    a[..used].iter().all(|&v| v == 0),
                                    "diff array not zeroed: {what}"
                                );
                            }
                            // Arguments that do not fit leave all as it is.
                            let kept = a.clone();
                            simd(&mut a, stride + 4, &mut x, width, rows, fill_nonzero);
                            simd(&mut a, stride, &mut x, stride + 1, rows, fill_nonzero);
                            if rows > 0 && len > 0 {
                                simd(&mut a, stride, &mut x[..len - 1], width, rows, fill_nonzero);
                            }
                            assert_eq!(a, kept, "{what}");
                        }
                    }
                }
            }
        }
        // Unaligned slices (shifted by 1 element/byte).
        for fill_nonzero in [true, false] {
            let (width, rows) = (9usize, 2usize);
            let stride = (width * samples).next_multiple_of(8);
            let mut a: Vec<i32> = (0..stride * rows * samples + 2)
                .map(|_| (rng.next() as u32 % (1 << 18)).cast_signed())
                .collect();
            let mut b = a.clone();
            let len = (width * rows + stride / samples).saturating_sub(width) + 1;
            let (mut x, mut y) = (vec![7u8; len], vec![7u8; len]);
            simd(&mut a[1..], stride, &mut x[1..], width, rows, fill_nonzero);
            plain(&mut b[1..], stride, &mut y[1..], width, rows, fill_nonzero);
            assert_eq!(x[1..1 + width * rows], y[1..1 + width * rows]);
            assert_eq!(a, b);
            assert!(a[1..1 + stride * rows * samples].iter().all(|&v| v == 0));
        }
    }
}

/// Every combination of the four glyf coordinate codes (with and without
/// enough data and long runs), every packed_deltas mode, and point_bounds
/// across lengths 0..200 match their scalar counterparts (ADR 0405 I2).
#[test]
fn adr0405_i2_glyf_coordinates_packed_deltas_and_point_bounds_match_scalar() {
    let mut random = Rng(0x2545_F491_4F6C_DD1D);
    for axis in [sofel_simd::Axis::X, sofel_simd::Axis::Y] {
        for first in 0..=255u8 {
            for round in 0..40usize {
                let groups = 1 + round % 9;
                let mut flags = vec![[0u8; 4]; groups];
                for f in flags.iter_mut().flatten() {
                    *f = random.next() as u8;
                }
                // The codes of the first group, in both axes' bits.
                for (k, f) in flags[0].iter_mut().enumerate() {
                    let code = (first >> (2 * k)) & 3;
                    *f = (*f & 0xC9) | ((code & 1) * 0x06) | ((code >> 1) * 0x30);
                }
                let len = random.next() as usize % (groups * 8 + 12);
                let data = random.bytes(len);
                let mut sums = vec![[7i32; 4]; groups];
                let mut expected = vec![[9i32; 4]; groups];
                let used = sofel_simd::glyf_coordinates(&flags, axis, &data, &mut sums);
                let scalar =
                    sofel_simd::scalar::glyf_coordinates(&flags, axis, &data, &mut expected);
                assert_eq!((used, sums), (scalar, expected), "{axis:?} {flags:?} {len}");
            }
        }
    }

    let mut random = Rng(0xD1B5_4A32_D192_ED03);
    for _ in 0..4096 {
        let mut window = [0u8; 16];
        window.copy_from_slice(&random.bytes(16));
        let window = &window;
        for (zero, words) in [(false, false), (false, true), (true, false), (true, true)] {
            let (mut a, mut b) = ([7i32; 8], [9i32; 8]);
            sofel_simd::packed_deltas(window, zero, words, &mut a);
            sofel_simd::scalar::packed_deltas(window, zero, words, &mut b);
            assert_eq!(a, b, "{window:?} {zero} {words}");
        }
    }

    let mut random = Rng(0x94D0_49BB_1331_11EB);
    for len in 0..200usize {
        for _ in 0..20 {
            let mut point = || {
                [0; 2].map(|_: i32| (random.next() as i32 >> (random.next() % 31)) as f32 / 64.0)
            };
            let first = point();
            let points: Vec<[f32; 2]> = (0..len).map(|_| point()).collect();
            assert_eq!(
                sofel_simd::point_bounds(first, &points),
                sofel_simd::scalar::point_bounds(first, &points),
                "{first:?} {points:?}"
            );
        }
    }
}

#[test]
fn adr0431_i1_blend_bgra_row_matches_scalar() {
    let mut rng = Rng(0xA5A5_5A5A_1234_5678);
    let edges = [0u8, 1, 127, 128, 254, 255];

    // Exhaustive coverage (0..=255) for edge colors and alphas.
    let all_aa: Vec<u8> = (0..=255u8).collect();
    for &b in &edges {
        for &g in &edges {
            for &r in &[0u8, 128, 255] {
                for &a in &edges {
                    let bgra = [b, g, r, a];
                    let start = rng.bytes(all_aa.len() * 4 + 3);
                    let mut out_simd = start.clone();
                    let mut out_scalar = start;
                    sofel_simd::blend_bgra_row(&all_aa, &mut out_simd[3..], bgra);
                    scalar::blend_bgra_row(&all_aa, &mut out_scalar[3..], bgra);
                    assert_eq!(out_simd, out_scalar, "blend_bgra_row {bgra:?}");

                    let mut first_simd = vec![0x5Au8; all_aa.len() * 4 + 3];
                    let mut first_scalar = first_simd.clone();
                    sofel_simd::blend_bgra_first_row(&all_aa, &mut first_simd[3..], bgra);
                    scalar::blend_bgra_first_row(&all_aa, &mut first_scalar[3..], bgra);
                    assert_eq!(first_simd, first_scalar, "blend_bgra_first_row {bgra:?}");

                    // First row must match blending over zeroed output.
                    let mut zero_blend = vec![0u8; all_aa.len() * 4];
                    scalar::blend_bgra_row(&all_aa, &mut zero_blend, bgra);
                    assert_eq!(first_simd[3..], zero_blend, "first vs zero blend {bgra:?}");
                }
            }
        }
    }

    // Lengths 0..=65, unaligned offsets, and short `out` slices.
    for len in [
        0usize, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65,
    ] {
        for line_off in 0..4usize {
            for out_off in 0..4usize {
                let mut line_buf = vec![0u8; len + line_off + 2];
                for (i, b) in line_buf[line_off..line_off + len].iter_mut().enumerate() {
                    *b = match (i + len) % 5 {
                        0 => 0,
                        1 => 255,
                        _ => (rng.next() >> 24) as u8,
                    };
                }
                let line = &line_buf[line_off..line_off + len];
                for out_extra in [0usize, 3] {
                    let out_bytes = len * 4 + out_extra;
                    let start = rng.bytes(out_bytes + out_off + 4);
                    let bgra = [
                        (rng.next() >> 16) as u8,
                        (rng.next() >> 24) as u8,
                        (rng.next() >> 8) as u8,
                        if len % 3 == 0 {
                            255
                        } else {
                            (rng.next() >> 20) as u8
                        },
                    ];
                    let mut out_simd = start.clone();
                    let mut out_scalar = start;
                    sofel_simd::blend_bgra_row(
                        line,
                        &mut out_simd[out_off..out_off + out_bytes],
                        bgra,
                    );
                    scalar::blend_bgra_row(
                        line,
                        &mut out_scalar[out_off..out_off + out_bytes],
                        bgra,
                    );
                    assert_eq!(
                        out_simd, out_scalar,
                        "len={len} line_off={line_off} out_off={out_off}"
                    );

                    let mut f_simd = vec![0xA5u8; out_bytes + out_off + 4];
                    let mut f_scalar = f_simd.clone();
                    sofel_simd::blend_bgra_first_row(
                        line,
                        &mut f_simd[out_off..out_off + out_bytes],
                        bgra,
                    );
                    scalar::blend_bgra_first_row(
                        line,
                        &mut f_scalar[out_off..out_off + out_bytes],
                        bgra,
                    );
                    assert_eq!(f_simd, f_scalar, "first len={len}");
                }
            }
        }
        // Short `out` slice: fewer pixels in `out` than `line.len()`.
        if len > 2 {
            let line = rng.bytes(len);
            let short_out = (len - 2) * 4 + 2;
            let start = rng.bytes(short_out);
            let bgra = [10, 200, 150, 240];
            let mut out_simd = start.clone();
            let mut out_scalar = start;
            sofel_simd::blend_bgra_row(&line, &mut out_simd, bgra);
            scalar::blend_bgra_row(&line, &mut out_scalar, bgra);
            assert_eq!(out_simd, out_scalar, "short out len={len}");
        }
    }
}

#[test]
fn adr0446_i2_glyf_coordinates_short_tail_parity() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for axis in [sofel_simd::Axis::X, sofel_simd::Axis::Y] {
        for groups in [1usize, 2, 3, 4] {
            for data_len in 0..=15usize {
                for _ in 0..8 {
                    let mut flags = vec![[0u8; 4]; groups];
                    for f in flags.iter_mut().flatten() {
                        *f = (rng.next() as u8) & 0x36;
                    }
                    let data = rng.bytes(data_len);
                    let mut out_simd = vec![[-1i32; 4]; groups];
                    let mut out_scalar = vec![[-1i32; 4]; groups];
                    let used_simd =
                        sofel_simd::glyf_coordinates(&flags, axis, &data, &mut out_simd);
                    let used_scalar =
                        scalar::glyf_coordinates(&flags, axis, &data, &mut out_scalar);
                    assert_eq!(
                        (used_simd, out_simd),
                        (used_scalar, out_scalar),
                        "{axis:?} groups={groups} data_len={data_len}"
                    );
                }
            }
        }
    }
}

#[test]
fn adr0448_i3_glyf_coordinates_tail_lengths_parity() {
    let mut rng = Rng(0xA5A5_5A5A_1234_5678);
    for axis in [sofel_simd::Axis::X, sofel_simd::Axis::Y] {
        for groups in [1usize, 2, 4, 8] {
            for data_len in 0..=16usize {
                for _ in 0..16 {
                    let mut flags = vec![[0u8; 4]; groups];
                    for f in flags.iter_mut().flatten() {
                        *f = (rng.next() as u8) & 0x36;
                    }
                    let data = rng.bytes(data_len);
                    let mut out_simd = vec![[-1i32; 4]; groups];
                    let mut out_scalar = vec![[-1i32; 4]; groups];
                    let used_simd =
                        sofel_simd::glyf_coordinates(&flags, axis, &data, &mut out_simd);
                    let used_scalar =
                        scalar::glyf_coordinates(&flags, axis, &data, &mut out_scalar);
                    assert_eq!(
                        (used_simd, out_simd),
                        (used_scalar, out_scalar),
                        "{axis:?} groups={groups} data_len={data_len}"
                    );
                }
            }
        }
    }
}
