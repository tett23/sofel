//! `sin`, `cos` and `tan` of `f64` that give the same bits on every
//! target (root ADR 0200).
//!
//! Ported from musl 1.2.6 (commit bd54dc3e8049b9c7db092905e743cdebbb8864f3),
//! `src/math/sin.c`, `src/math/cos.c`, `src/math/tan.c`, `src/math/__sin.c`,
//! `src/math/__cos.c`, `src/math/__tan.c`, `src/math/__rem_pio2.c`,
//! `src/math/__rem_pio2_large.c` and `src/math/scalbn.c` (which
//! `__rem_pio2_large` calls), which come from FreeBSD's msun. Copyright ©
//! 2005-2020 Rich Felker, et al. (MIT); Copyright (C) 1993, 2004 by Sun
//! Microsystems, Inc. Used under their licenses; see
//! THIRD_PARTY_NOTICES.md.
//!
//! Every operation is an IEEE 754 `f64` addition, multiplication or
//! division (no fused multiply-add, no platform `libm`), so the results
//! are the same on x86-64, aarch64 and wasm32. Unlike musl, an infinite or
//! NaN argument returns [`f64::NAN`] rather than `x - x`, whose NaN bits
//! differ between targets.

use crate::float::floor;

/// `__sin` coefficients.
const S1: f64 = f64::from_bits(0xbfc5_5555_5555_5549);
const S2: f64 = f64::from_bits(0x3f81_1111_1110_f8a6);
const S3: f64 = f64::from_bits(0xbf2a_01a0_19c1_61d5);
const S4: f64 = f64::from_bits(0x3ec7_1de3_57b1_fe7d);
const S5: f64 = f64::from_bits(0xbe5a_e5e6_8a2b_9ceb);
const S6: f64 = f64::from_bits(0x3de5_d93a_5acf_d57c);

/// `__cos` coefficients.
const C1: f64 = f64::from_bits(0x3fa5_5555_5555_554c);
const C2: f64 = f64::from_bits(0xbf56_c16c_16c1_5177);
const C3: f64 = f64::from_bits(0x3efa_01a0_19cb_1590);
const C4: f64 = f64::from_bits(0xbe92_7e4f_809c_52ad);
const C5: f64 = f64::from_bits(0x3e21_ee9e_bdb4_b1c4);
const C6: f64 = f64::from_bits(0xbda8_fae9_be88_38d4);

/// `__tan` coefficients.
const T: [f64; 13] = [
    f64::from_bits(0x3fd5_5555_5555_5563),
    f64::from_bits(0x3fc1_1111_1110_fe7a),
    f64::from_bits(0x3fab_a1ba_1bb3_41fe),
    f64::from_bits(0x3f96_64f4_8406_d637),
    f64::from_bits(0x3f82_26e3_e96e_8493),
    f64::from_bits(0x3f6d_6d22_c956_0328),
    f64::from_bits(0x3f57_dbc8_fee0_8315),
    f64::from_bits(0x3f43_44d8_f2f2_6501),
    f64::from_bits(0x3f30_26f7_1a8d_1068),
    f64::from_bits(0x3f14_7e88_a037_92a6),
    f64::from_bits(0x3f12_b80f_32f0_a7e9),
    f64::from_bits(0xbef3_75cb_db60_5373),
    f64::from_bits(0x3efb_2a70_74bf_7ad4),
];
/// `__tan`'s `pio4` and `pio4lo`.
const TAN_PIO4: f64 = f64::from_bits(0x3fe9_21fb_5444_2d18);
const TAN_PIO4LO: f64 = f64::from_bits(0x3c81_a626_3314_5c07);

/// `__rem_pio2` constants: `toint = 1.5/DBL_EPSILON`, `pio4`, 53 bits of
/// 2/π, and π/2 in three 33-bit parts with their tails.
const TOINT: f64 = 1.5 / f64::EPSILON;
const PIO4: f64 = f64::from_bits(0x3fe9_21fb_5444_2d18);
const INVPIO2: f64 = f64::from_bits(0x3fe4_5f30_6dc9_c883);
const PIO2_1: f64 = f64::from_bits(0x3ff9_21fb_5440_0000);
const PIO2_1T: f64 = f64::from_bits(0x3dd0_b461_1a62_6331);
const PIO2_2: f64 = f64::from_bits(0x3dd0_b461_1a60_0000);
const PIO2_2T: f64 = f64::from_bits(0x3ba3_198a_2e03_7073);
const PIO2_3: f64 = f64::from_bits(0x3ba3_198a_2e00_0000);
const PIO2_3T: f64 = f64::from_bits(0x397b_839a_2520_49c1);

/// `__rem_pio2_large`'s `ipio2`: 2/π in 24-bit parts, as many as a
/// `double` argument uses.
const IPIO2: [i32; 66] = [
    0xA2_F983, 0x6E_4E44, 0x15_29FC, 0x27_57D1, 0xF5_34DD, 0xC0_DB62, 0x95_993C, 0x43_9041,
    0xFE_5163, 0xAB_DEBB, 0xC5_61B7, 0x24_6E3A, 0x42_4DD2, 0xE0_0649, 0x2E_EA09, 0xD1_921C,
    0xFE_1DEB, 0x1C_B129, 0xA7_3EE8, 0x82_35F5, 0x2E_BB44, 0x84_E99C, 0x70_26B4, 0x5F_7E41,
    0x39_91D6, 0x39_8353, 0x39_F49C, 0x84_5F8B, 0xBD_F928, 0x3B_1FF8, 0x97_FFDE, 0x05_980F,
    0xEF_2F11, 0x8B_5A0A, 0x6D_1F6D, 0x36_7ECF, 0x27_CB09, 0xB7_4F46, 0x3F_669E, 0x5F_EA2D,
    0x75_27BA, 0xC7_EBE5, 0xF1_7B3D, 0x07_39F7, 0x8A_5292, 0xEA_6BFB, 0x5F_B11F, 0x8D_5D08,
    0x56_0330, 0x46_FC7B, 0x6B_ABF0, 0xCF_BC20, 0x9A_F436, 0x1D_A9E3, 0x91_615E, 0xE6_1B08,
    0x65_9985, 0x5F_14A0, 0x68_408D, 0xFF_D880, 0x4D_7327, 0x31_0606, 0x15_56CA, 0x73_A8C9,
    0x60_E27B, 0xC0_8C6B,
];

/// `__rem_pio2_large`'s `PIo2`: π/2 in 24-bit parts.
const PIO2: [f64; 8] = [
    f64::from_bits(0x3ff9_21fb_4000_0000),
    f64::from_bits(0x3e74_442d_0000_0000),
    f64::from_bits(0x3cf8_4698_8000_0000),
    f64::from_bits(0x3b78_cc51_6000_0000),
    f64::from_bits(0x39f0_1b83_8000_0000),
    f64::from_bits(0x387a_2520_4000_0000),
    f64::from_bits(0x36e3_8222_8000_0000),
    f64::from_bits(0x3569_f31d_0000_0000),
];

const TWO24: f64 = 16_777_216.0;
const TWO_M24: f64 = 1.0 / TWO24;

/// The high 32 bits of `x`.
fn high_word(x: f64) -> u32 {
    u32::try_from(x.to_bits() >> 32).unwrap_or(0)
}

/// `x` with its low 32 bits cleared (`SET_LOW_WORD(x, 0)`).
fn clear_low_word(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0xffff_ffff_0000_0000)
}

/// `__sin`: sin(x + y) for |x| ≲ π/4, `y` the tail of `x` when `tail`.
fn k_sin(x: f64, y: f64, tail: bool) -> f64 {
    let z = x * x;
    let w = z * z;
    let r = S2 + z * (S3 + z * S4) + z * w * (S5 + z * S6);
    let v = z * x;
    if tail {
        x - ((z * (0.5 * y - v * r) - y) - v * S1)
    } else {
        x + v * (S1 + z * r)
    }
}

/// `__cos`: cos(x + y) for |x| ≲ π/4.
fn k_cos(x: f64, y: f64) -> f64 {
    let z = x * x;
    let w = z * z;
    let r = z * (C1 + z * (C2 + z * C3)) + w * w * (C4 + z * (C5 + z * C6));
    let hz = 0.5 * z;
    let w = 1.0 - hz;
    w + (((1.0 - w) - hz) + (z * r - x * y))
}

/// `__tan`: tan(x + y) for |x| ≲ π/4, or -1/tan(x + y) when `odd`.
#[allow(clippy::many_single_char_names)] // The names of the C source.
fn k_tan(x: f64, y: f64, odd: bool) -> f64 {
    let [t0, t1, t2, t3, t4, t5, t6, t7, t8, t9, t10, t11, t12] = T;
    let hx = high_word(x);
    let big = hx & 0x7fff_ffff >= 0x3fe5_9428; // |x| >= 0.6744
    let negative = hx >> 31 != 0;
    let (x, y) = if big {
        let (x, y) = if negative { (-x, -y) } else { (x, y) };
        ((TAN_PIO4 - x) + (TAN_PIO4LO - y), 0.0)
    } else {
        (x, y)
    };
    let z = x * x;
    let w = z * z;
    // Break x^5·(T[1] + x^2·T[2] + …) into odd and even powers of w.
    let r = t1 + w * (t3 + w * (t5 + w * (t7 + w * (t9 + w * t11))));
    let v = z * (t2 + w * (t4 + w * (t6 + w * (t8 + w * (t10 + w * t12)))));
    let s = z * x;
    let r = y + z * (s * (r + v) + y) + s * t0;
    let w = x + r;
    if big {
        let s = if odd { -1.0 } else { 1.0 };
        let v = s - 2.0 * (x + (r - w * w / (w + s)));
        return if negative { -v } else { v };
    }
    if !odd {
        return w;
    }
    // -1.0/(x+r) has up to 2ulp error, so compute it accurately.
    let w0 = clear_low_word(w);
    let v = r - (w0 - x); // w0 + v = r + x
    let a = -1.0 / w;
    let a0 = clear_low_word(a);
    a0 + a * (1.0 + a0 * w0 + a0 * v)
}

/// musl's `scalbn`: x·2^n.
fn scalbn(x: f64, n: i32) -> f64 {
    let p1023 = f64::from_bits(0x7fe0_0000_0000_0000);
    let pm969 = f64::from_bits(0x0010_0000_0000_0000) * f64::from_bits(0x4340_0000_0000_0000);
    let (y, n) = if n > 1023 {
        let (y, n) = (x * p1023, n.saturating_sub(1023));
        if n > 1023 {
            (y * p1023, n.saturating_sub(1023).min(1023))
        } else {
            (y, n)
        }
    } else if n < -1022 {
        let (y, n) = (x * pm969, n.saturating_add(1022 - 53));
        if n < -1022 {
            (y * pm969, n.saturating_add(1022 - 53).max(-1022))
        } else {
            (y, n)
        }
    } else {
        (x, n)
    };
    // -1022 ≤ n ≤ 1023 here, so the biased exponent is 1..=2046.
    let biased = u64::try_from(n.saturating_add(0x3ff)).unwrap_or(1);
    y * f64::from_bits(biased << 52)
}

/// `ipio2[i]` as a `double`, zero past the table.
fn ipio2(i: i32) -> f64 {
    usize::try_from(i)
        .ok()
        .and_then(|i| IPIO2.get(i))
        .map_or(0.0, |&v| f64::from(v))
}

/// `__rem_pio2_large` for `double` (`prec` 1): the low three bits of N
/// and y = x − N·π/2 in two parts, for the positive `x` broken into
/// 24-bit parts with the exponent `e0` of the first.
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)] // A line-by-line port; every index stays below 20 for a `double`.
fn rem_pio2_large(x: &[f64], e0: i32) -> (i32, f64, f64) {
    const JK: usize = 4; // init_jk[1]
    const JP: usize = JK;
    let mut f = [0.0f64; 20];
    let mut q = [0.0f64; 20];
    let mut fq = [0.0f64; 20];
    let mut iq = [0i32; 20];

    let jx = x.len() - 1;
    let jv = ((e0 - 3) / 24).max(0);
    let mut q0 = e0 - 24 * (jv + 1);

    // Set up f[0] to f[jx+jk] where f[jx+jk] = ipio2[jv+jk].
    for (j, fi) in (jv - jx as i32..).zip(f.iter_mut().take(jx + JK + 1)) {
        *fi = if j < 0 { 0.0 } else { ipio2(j) };
    }
    // Compute q[0], q[1], ... q[jk].
    for i in 0..=JK {
        let mut fw = 0.0;
        for (j, xj) in x.iter().enumerate() {
            fw += xj * f[jx + i - j];
        }
        q[i] = fw;
    }

    let mut jz = JK;
    let (n, ih, mut z) = loop {
        // Distill q[] into iq[] reversingly.
        let mut z = q[jz];
        let mut i = 0;
        let mut j = jz;
        while j > 0 {
            let fw = f64::from((TWO_M24 * z) as i32);
            iq[i] = (z - TWO24 * fw) as i32;
            z = q[j - 1] + fw;
            i += 1;
            j -= 1;
        }

        // Compute n.
        z = scalbn(z, q0); // The actual value of z.
        z -= 8.0 * floor(z * 0.125); // Trim off the integer ≥ 8.
        let mut n = z as i32;
        z -= f64::from(n);
        let mut ih = 0;
        if q0 > 0 {
            // iq[jz-1] is needed to determine n.
            let i = iq[jz - 1] >> (24 - q0);
            n += i;
            iq[jz - 1] -= i << (24 - q0);
            ih = iq[jz - 1] >> (23 - q0);
        } else if q0 == 0 {
            ih = iq[jz - 1] >> 23;
        } else if z >= 0.5 {
            ih = 2;
        }

        if ih > 0 {
            // q > 0.5.
            n += 1;
            let mut carry = 0;
            for v in iq.iter_mut().take(jz) {
                // Compute 1 - q.
                let j = *v;
                if carry == 0 {
                    if j != 0 {
                        carry = 1;
                        *v = 0x100_0000 - j;
                    }
                } else {
                    *v = 0xff_ffff - j;
                }
            }
            if q0 > 0 {
                // Rare case: chance is 1 in 12.
                match q0 {
                    1 => iq[jz - 1] &= 0x7f_ffff,
                    2 => iq[jz - 1] &= 0x3f_ffff,
                    _ => {}
                }
            }
            if ih == 2 {
                z = 1.0 - z;
                if carry != 0 {
                    z -= scalbn(1.0, q0);
                }
            }
        }

        // Check if recomputation is needed.
        if z == 0.0 && iq[JK..jz].iter().fold(0, |a, &v| a | v) == 0 {
            // k = the number of terms needed.
            let mut k = 1;
            while iq[JK - k] == 0 {
                k += 1;
            }
            for i in jz + 1..=jz + k {
                // Add q[jz+1] to q[jz+k].
                f[jx + i] = ipio2(jv + i as i32);
                let mut fw = 0.0;
                for (j, xj) in x.iter().enumerate() {
                    fw += xj * f[jx + i - j];
                }
                q[i] = fw;
            }
            jz += k;
            continue;
        }
        break (n, ih, z);
    };

    // Chop off zero terms.
    if z == 0.0 {
        jz -= 1;
        q0 -= 24;
        while iq[jz] == 0 {
            jz -= 1;
            q0 -= 24;
        }
    } else {
        // Break z into 24 bits if necessary.
        z = scalbn(z, -q0);
        if z >= TWO24 {
            let fw = f64::from((TWO_M24 * z) as i32);
            iq[jz] = (z - TWO24 * fw) as i32;
            jz += 1;
            q0 += 24;
            iq[jz] = fw as i32;
        } else {
            iq[jz] = z as i32;
        }
    }

    // Convert the integer "bit" chunks to floating-point values.
    let mut fw = scalbn(1.0, q0);
    for i in (0..=jz).rev() {
        q[i] = fw * f64::from(iq[i]);
        fw *= TWO_M24;
    }

    // Compute PIo2[0,...,jp]*q[jz,...,0].
    for i in (0..=jz).rev() {
        let mut fw = 0.0;
        let mut k = 0;
        while k <= JP && k <= jz - i {
            fw += PIO2[k] * q[i + k];
            k += 1;
        }
        fq[jz - i] = fw;
    }

    // Compress fq[] into y[].
    let mut fw = 0.0;
    for v in fq[..=jz].iter().rev() {
        fw += v;
    }
    let y0 = if ih == 0 { fw } else { -fw };
    let mut fw = fq[0] - fw;
    for v in &fq[1..=jz] {
        fw += v;
    }
    let y1 = if ih == 0 { fw } else { -fw };
    (n & 7, y0, y1)
}

/// `__rem_pio2` for |x| ≳ π/4: the quotient n (only its low two bits are
/// used) and x − n·π/2 in two parts.
#[allow(clippy::cast_possible_truncation)] // |fn| < 2^20 is an integer.
fn rem_pio2(x: f64) -> (i32, f64, f64) {
    let negative = x.to_bits() >> 63 != 0;
    let ix = high_word(x) & 0x7fff_ffff;
    // Reduction by one to four multiples of π/2 near the start.
    let near = |k: f64, n: i32| {
        if negative {
            let z = x + k * PIO2_1;
            let y0 = z + k * PIO2_1T;
            (n.wrapping_neg(), y0, (z - y0) + k * PIO2_1T)
        } else {
            let z = x - k * PIO2_1;
            let y0 = z - k * PIO2_1T;
            (n, y0, (z - y0) - k * PIO2_1T)
        }
    };
    let medium = |x: f64| {
        // rint(x/(π/2)).
        let mut fnum = x * INVPIO2 + TOINT - TOINT;
        let mut n = fnum as i32;
        let mut r = x - fnum * PIO2_1;
        let mut w = fnum * PIO2_1T; // First round, good to 85 bits.
        // Matters with directed rounding.
        if r - w < -PIO4 {
            n = n.wrapping_sub(1);
            fnum -= 1.0;
            r = x - fnum * PIO2_1;
            w = fnum * PIO2_1T;
        } else if r - w > PIO4 {
            n = n.wrapping_add(1);
            fnum += 1.0;
            r = x - fnum * PIO2_1;
            w = fnum * PIO2_1T;
        }
        let mut y0 = r - w;
        let exponent = |v: f64| i32::try_from((v.to_bits() >> 52) & 0x7ff).unwrap_or(0);
        let ex = i32::try_from(ix >> 20).unwrap_or(0);
        if ex.saturating_sub(exponent(y0)) > 16 {
            // Second round, good to 118 bits.
            let t = r;
            w = fnum * PIO2_2;
            r = t - w;
            w = fnum * PIO2_2T - ((t - r) - w);
            y0 = r - w;
            if ex.saturating_sub(exponent(y0)) > 49 {
                // Third round, good to 151 bits, covers all cases.
                let t = r;
                w = fnum * PIO2_3;
                r = t - w;
                w = fnum * PIO2_3T - ((t - r) - w);
                y0 = r - w;
            }
        }
        (n, y0, (r - y0) - w)
    };
    if ix <= 0x400f_6a7a {
        // |x| ~<= 5π/4.
        if ix & 0xf_ffff == 0x9_21fb {
            // |x| ~= π/2 or 2π/2: cancellation, use the medium case.
            return medium(x);
        }
        return if ix <= 0x4002_d97c {
            near(1.0, 1)
        } else {
            near(2.0, 2)
        };
    }
    if ix <= 0x401c_463b {
        // |x| ~<= 9π/4.
        if ix <= 0x4015_fdbc {
            // |x| ~<= 7π/4.
            if ix == 0x4012_d97c {
                // |x| ~= 3π/2.
                return medium(x);
            }
            return near(3.0, 3);
        }
        if ix == 0x4019_21fb {
            // |x| ~= 4π/2.
            return medium(x);
        }
        return near(4.0, 4);
    }
    if ix < 0x4139_21fb {
        // |x| ~< 2^20·(π/2), medium size.
        return medium(x);
    }
    if ix >= 0x7ff0_0000 {
        // x is inf or NaN.
        return (0, f64::NAN, f64::NAN);
    }
    // Set z = scalbn(|x|, -ilogb(x) + 23).
    let mut z = f64::from_bits((x.to_bits() & (u64::MAX >> 12)) | ((0x3ff + 23) << 52));
    let mut tx = [0.0f64; 3];
    for t in tx.iter_mut().take(2) {
        // 2^23 ≤ z < 2^24 here.
        *t = f64::from(z as i32);
        z = (z - *t) * TWO24;
    }
    tx[2] = z;
    // Skip zero terms; the first term is nonzero.
    let len = tx
        .iter()
        .rposition(|&t| t != 0.0)
        .map_or(1, |i| i.saturating_add(1));
    let e0 = i32::try_from(ix >> 20)
        .unwrap_or(0)
        .saturating_sub(0x3ff + 23);
    let (n, y0, y1) = rem_pio2_large(tx.get(..len).unwrap_or(&tx), e0);
    if negative {
        (n.wrapping_neg(), -y0, -y1)
    } else {
        (n, y0, y1)
    }
}

/// The sine of `x` (radians), as musl's `sin`.
fn sin_f64(x: f64) -> f64 {
    let ix = high_word(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        // |x| ~< π/4.
        if ix < 0x3e50_0000 {
            // |x| < 2^-26.
            return x;
        }
        return k_sin(x, 0.0, false);
    }
    if ix >= 0x7ff0_0000 {
        // sin(Inf or NaN) is NaN.
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => k_sin(y0, y1, true),
        1 => k_cos(y0, y1),
        2 => -k_sin(y0, y1, true),
        _ => -k_cos(y0, y1),
    }
}

/// The cosine of `x` (radians), as musl's `cos`.
fn cos_f64(x: f64) -> f64 {
    let ix = high_word(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        // |x| ~< π/4.
        if ix < 0x3e46_a09e {
            // |x| < 2^-27·√2.
            return 1.0;
        }
        return k_cos(x, 0.0);
    }
    if ix >= 0x7ff0_0000 {
        // cos(Inf or NaN) is NaN.
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    match n & 3 {
        0 => k_cos(y0, y1),
        1 => -k_sin(y0, y1, true),
        2 => -k_cos(y0, y1),
        _ => k_sin(y0, y1, true),
    }
}

/// The sine and cosine of `x` (radians): musl's `sin` and `cos`.
pub fn sin_cos_f64(x: f64) -> (f64, f64) {
    (sin_f64(x), cos_f64(x))
}

/// The tangent of `x` (radians), as musl's `tan`.
pub fn tan_f64(x: f64) -> f64 {
    let ix = high_word(x) & 0x7fff_ffff;
    if ix <= 0x3fe9_21fb {
        // |x| ~< π/4.
        if ix < 0x3e40_0000 {
            // |x| < 2^-27.
            return x;
        }
        return k_tan(x, 0.0, false);
    }
    if ix >= 0x7ff0_0000 {
        // tan(Inf or NaN) is NaN.
        return f64::NAN;
    }
    let (n, y0, y1) = rem_pio2(x);
    k_tan(y0, y1, n & 1 != 0)
}
