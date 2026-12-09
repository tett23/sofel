//! `sofel_geom::sin_cos_f64` and `tan_f64` (root ADR 0201 I1 and I2): the
//! same bits as musl 1.2.6's C `sin`, `cos` and `tan` built with
//! `-ffp-contract=off`, and `f64::NAN` for non-finite inputs. The expected
//! bits of the table come from `tools/musl-trig64/`'s `hash --table`, and
//! the hash from its `hash`. CI runs
//! `adr0201_i2_f64_trigonometry_matches_musl_hash` on x86-64 and aarch64
//! (the conformance job) and on wasm32 (the wasm job), and
//! `scripts/tests/test-adr0201-a2-musl-trig64-hash.sh` checks the constant
//! against the C build.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::indexing_slicing
)]

use sofel_geom::{sin_cos_f64, tan_f64};

/// The bits of `f64::NAN`, which every non-finite input returns.
const NAN_BITS: u64 = 0x7ff8_0000_0000_0000;

/// `f64` π/2 × 2^20, the end of musl's medium reduction path.
const PIO2_E20: u64 = 0x4139_21fb_5444_2d18;

/// The 20 table inputs of root ADR 0201, in order, with musl's `sin`, `cos`
/// and `tan` bits from `hash --table`.
const TABLE: [[u64; 4]; 20] = [
    [
        0x0000_0000_0000_0000,
        0x0000_0000_0000_0000,
        0x3ff0_0000_0000_0000,
        0x0000_0000_0000_0000,
    ],
    [
        0x8000_0000_0000_0000,
        0x8000_0000_0000_0000,
        0x3ff0_0000_0000_0000,
        0x8000_0000_0000_0000,
    ],
    [
        0x3ff9_21fb_5444_2d18,
        0x3ff0_0000_0000_0000,
        0x3c91_a626_3314_5c07,
        0x434d_0296_7c31_cdb5,
    ],
    [
        0xbff9_21fb_5444_2d18,
        0xbff0_0000_0000_0000,
        0x3c91_a626_3314_5c07,
        0xc34d_0296_7c31_cdb5,
    ],
    [
        0x4009_21fb_5444_2d18,
        0x3ca1_a626_3314_5c07,
        0xbff0_0000_0000_0000,
        0xbca1_a626_3314_5c07,
    ],
    [
        0xc009_21fb_5444_2d18,
        0xbca1_a626_3314_5c07,
        0xbff0_0000_0000_0000,
        0x3ca1_a626_3314_5c07,
    ],
    [
        PIO2_E20 - 2,
        0xbe02_34c4_c662_8b81,
        0x3ff0_0000_0000_0000,
        0xbe02_34c4_c662_8b81,
    ],
    [
        PIO2_E20 - 1,
        0xbdf4_6989_8cc5_1702,
        0x3ff0_0000_0000_0000,
        0xbdf4_6989_8cc5_1702,
    ],
    [
        PIO2_E20,
        0xbdd1_a626_3314_5c07,
        0x3ff0_0000_0000_0000,
        0xbdd1_a626_3314_5c07,
    ],
    [
        PIO2_E20 + 1,
        0x3de7_2cec_e675_d1fd,
        0x3ff0_0000_0000_0000,
        0x3de7_2cec_e675_d1fd,
    ],
    [
        PIO2_E20 + 2,
        0x3dfb_9676_733a_e8fe,
        0x3ff0_0000_0000_0000,
        0x3dfb_9676_733a_e8fe,
    ],
    [
        0x4139_21fa_ffff_ffff,
        0xbfd4_b02e_5c25_af00,
        0x3fee_4831_2570_0ac3,
        0xbfd5_dca6_bd5e_8435,
    ],
    [
        0x4139_21fa_ffff_fffe,
        0xbfd4_b02e_5c62_3f63,
        0x3fee_4831_2565_b2ac,
        0xbfd5_dca6_bda5_fbfb,
    ],
    [
        0x7e37_e43c_8800_759c,
        0xbfea_2c16_b010_e385,
        0xbfe2_6990_22ad_c4c1,
        0x3ff6_be41_1f37_ac77,
    ],
    [
        0x7fef_ffff_ffff_ffff,
        0x3f74_52fc_98b3_4e97,
        0xbfef_ffe6_2ecf_ab75,
        0xbf74_530c_fe72_9484,
    ],
    [
        0x0010_0000_0000_0000,
        0x0010_0000_0000_0000,
        0x3ff0_0000_0000_0000,
        0x0010_0000_0000_0000,
    ],
    [
        0x0000_0000_0000_0001,
        0x0000_0000_0000_0001,
        0x3ff0_0000_0000_0000,
        0x0000_0000_0000_0001,
    ],
    [0x7ff0_0000_0000_0000, NAN_BITS, NAN_BITS, NAN_BITS],
    [0xfff0_0000_0000_0000, NAN_BITS, NAN_BITS, NAN_BITS],
    [NAN_BITS, NAN_BITS, NAN_BITS, NAN_BITS],
];

/// The bits of `sin`, `cos` and `tan` of `x`.
fn trig_bits(x: f64) -> [u64; 3] {
    let (s, c) = sin_cos_f64(x);
    [s.to_bits(), c.to_bits(), tan_f64(x).to_bits()]
}

/// The splitmix64 sequence of root ADR 0201.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = self.0;
        let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// The inputs of root ADR 0201 in order: the table, 100,000 uniform points
/// in [-1e6, 1e6], and 100,000 large values covering ±[2^19, 2^997).
fn inputs() -> Vec<f64> {
    let mut rng = SplitMix64(0x5f3a_0201_0000_0001);
    let table = TABLE.iter().map(|row| f64::from_bits(row[0]));
    let uniform: Vec<f64> = (0..100_000)
        .map(|_| {
            let u = (rng.next() >> 11) as f64 * f64::from_bits(0x3ca0_0000_0000_0000);
            -1e6 + u * 2e6
        })
        .collect();
    let large: Vec<f64> = (0..100_000)
        .map(|_| {
            let r = rng.next();
            let s = rng.next();
            let exponent = 0x412 + s % 0x3d2;
            f64::from_bits(
                (r & 0x000f_ffff_ffff_ffff) | (exponent << 52) | (r & 0x8000_0000_0000_0000),
            )
        })
        .collect();
    table.chain(uniform).chain(large).collect()
}

#[test]
fn adr0201_i1_table_inputs_are_the_listed_values() {
    let pio2 = core::f64::consts::FRAC_PI_2;
    let pi = core::f64::consts::PI;
    let listed = [
        0.0,
        -0.0,
        pio2,
        -pio2,
        pi,
        -pi,
        f64::from_bits(pio2.to_bits() + (20 << 52)),
        1e300,
        f64::MAX,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    let rows = [0, 1, 2, 3, 4, 5, 8, 13, 14, 15, 16, 17, 18, 19];
    for (x, row) in listed.iter().zip(rows) {
        assert_eq!(x.to_bits(), TABLE[row][0], "row {row}");
    }
}

#[test]
fn adr0201_i1_table_angles_match_musl() {
    for row in TABLE {
        let x = f64::from_bits(row[0]);
        assert_eq!(
            trig_bits(x),
            [row[1], row[2], row[3]],
            "x = {:#018x}",
            row[0]
        );
    }
}

#[test]
fn adr0201_i1_non_finite_inputs_return_nan_bits() {
    for x in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -f64::NAN] {
        assert_eq!(trig_bits(x), [NAN_BITS; 3], "x = {:#018x}", x.to_bits());
    }
}

#[test]
fn adr0201_i1_tan_where_the_platform_libm_differs_matches_musl() {
    assert_eq!(
        tan_f64(f64::from_bits(0x411b_dc8e_2fd3_bec0)).to_bits(),
        0x3feb_782b_b0ee_e670
    );
}

#[test]
fn adr0201_i2_f64_trigonometry_matches_musl_hash() {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for x in inputs() {
        for bits in trig_bits(x) {
            let bits = if f64::from_bits(bits).is_nan() {
                NAN_BITS
            } else {
                bits
            };
            for b in bits.to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    assert_eq!(h, MUSL_TRIG64_HASH, "hash {h:#018x}");
}

/// The output of `tools/musl-trig64/build.sh`'s `hash`.
const MUSL_TRIG64_HASH: u64 = 0x2f0c_1fcb_2be1_7e17;
