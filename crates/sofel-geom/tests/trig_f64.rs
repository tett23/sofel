//! `sofel_geom::sin_cos_f64` and `tan_f64` (root ADR 0200 I9): within one
//! ulp of `std`, and the same bits natively and on wasm32. CI runs
//! `adr0200_i9_f64_trigonometry_is_deterministic` on x86-64 and aarch64
//! (the conformance job) and on wasm32 (the wasm job), against the same
//! committed hash.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::unwrap_used
)]

use core::f64::consts::{FRAC_PI_2, PI};
use sofel_geom::{sin_cos_f64, tan_f64};

/// The distance in ulps between two finite values of the same sign class.
fn ulps(a: f64, b: f64) -> u64 {
    let ordered = |v: f64| {
        let bits = v.to_bits() as i64;
        if bits < 0 { i64::MIN - bits } else { bits }
    };
    ordered(a).abs_diff(ordered(b))
}

fn check(x: f64) {
    let (s, c) = sin_cos_f64(x);
    let t = tan_f64(x);
    for (name, got, want) in [
        ("sin", s, x.sin()),
        ("cos", c, x.cos()),
        ("tan", t, x.tan()),
    ] {
        if want.is_nan() {
            assert!(got.is_nan(), "{name}({x:e}) = {got:e}, want NaN");
        } else {
            assert!(
                ulps(got, want) <= 1,
                "{name}({x:e} = {:#018x}) = {got:e}, want {want:e}",
                x.to_bits()
            );
        }
    }
}

/// The angles of the boundary table, with their neighbors.
fn table() -> Vec<f64> {
    let mut out = vec![
        0.0,
        -0.0,
        f64::from_bits(1),
        f64::MIN_POSITIVE,
        1e-300,
        1e-9,
        0.5,
        1.0,
        FRAC_PI_2 / 2.0,
        FRAC_PI_2,
        -FRAC_PI_2,
        PI,
        -PI,
        1.5 * PI,
        2.0 * PI,
        2.5 * PI,
        1e6,
        1e300,
        -1e300,
        f64::MAX,
        -f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    // Around 2^20·π/2, where the medium reduction ends, and the multiples
    // of π/2 where it cancels.
    for center in [
        1_048_576.0 * FRAC_PI_2,
        -1_048_576.0 * FRAC_PI_2,
        FRAC_PI_2,
        PI,
        1.5 * PI,
        2.0 * PI,
        1e22,
    ] {
        let bits = center.to_bits();
        for d in 1..=3u64 {
            out.push(f64::from_bits(bits + d));
            out.push(f64::from_bits(bits - d));
        }
    }
    out
}

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Uniform in [-1e6, 1e6].
    fn linear(&mut self) -> f64 {
        self.unit() * 2e6 - 1e6
    }

    /// Exponent uniform in [1e6, 1e300], with either sign.
    fn exponential(&mut self) -> f64 {
        let sign = if self.next() & 1 == 0 { 1.0 } else { -1.0 };
        sign * 10f64.powf(6.0 + self.unit() * 294.0)
    }
}

#[test]
fn adr0200_i9_table_angles_are_within_one_ulp_of_std() {
    for x in table() {
        check(x);
    }
}

#[test]
fn adr0200_i9_uniform_angles_are_within_one_ulp_of_std() {
    let mut rng = XorShift(0x9e37_79b9_7f4a_7c15);
    for _ in 0..100_000 {
        check(rng.linear());
    }
}

#[test]
fn adr0200_i9_large_angles_are_within_one_ulp_of_std() {
    let mut rng = XorShift(0x2545_f491_4f6c_dd1d);
    for _ in 0..100_000 {
        check(rng.exponential());
    }
}

#[test]
fn adr0200_i9_f64_trigonometry_is_deterministic() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: f64| {
        // The bits of a NaN are not specified; count NaN as one value.
        let v = if v.is_nan() { f64::NAN } else { v };
        for b in v.to_bits().to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    let mut eat_all = |x: f64| {
        let (s, c) = sin_cos_f64(x);
        eat(s);
        eat(c);
        eat(tan_f64(x));
    };
    for x in table() {
        eat_all(x);
    }
    let mut rng = XorShift(0x9e37_79b9_7f4a_7c15);
    for _ in 0..100_000 {
        eat_all(rng.linear());
    }
    // Bit patterns rather than `powf`, which is not the same on every
    // target.
    let mut rng = XorShift(0x2545_f491_4f6c_dd1d);
    for _ in 0..100_000 {
        let bits = rng.next();
        // Exponents 2^20 .. 2^997 (about 1e6 .. 1e300), either sign.
        let exponent = 1023 + 20 + (bits >> 52) % 978;
        eat_all(f64::from_bits(
            (bits & 0x800f_ffff_ffff_ffff) | (exponent << 52),
        ));
    }
    assert_eq!(h, F64_TRIG_HASH, "hash {h:#018x}");
}

const F64_TRIG_HASH: u64 = 0x46dc_db84_41bc_962c;
