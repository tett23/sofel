//! sofel ADR 0065 I1 and I2 against FreeType 2.15.0 PCF behavior, and the
//! strike sizes of sofel ADR 0182.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]
use sofel_bitmapfont::pcf::PcfFont;

#[path = "support/pcf_sizes.rs"]
mod pcf_sizes;
use pcf_sizes::{Sizes, pcf};

const ORDER: &[u8] = include_bytes!("data/order_lsb.pcf");
const MONO: &[u8] = include_bytes!("data/mono.pcf");

#[test]
fn adr0065_i1_pcf_encoding_order_and_default() {
    let font = PcfFont::parse(ORDER).unwrap();
    assert_eq!(font.num_glyphs(), 3);
    assert_eq!(font.nominal_glyph(65), Some(2));
    assert_eq!(font.nominal_glyph(66), Some(1));
    assert_eq!(font.glyph(0).unwrap().bitmap[0], 0xff);
    assert_eq!(font.glyph(1).unwrap().bitmap[0], 0xff);
    assert_eq!(font.glyph(2).unwrap().bitmap[0], 0x18);
    assert_eq!(font.glyph(1).unwrap().advance, 8);
    assert_eq!(font.ppem_26_6(), (510, 510));
}

#[test]
fn adr0065_i2_pcf_rejects_truncation_and_bad_offsets() {
    assert!(PcfFont::parse(&ORDER[..100]).is_err());
    let mut bad = ORDER.to_vec();
    // The table directory's bitmap offset must remain in the file.
    let record = (0..9).map(|i| 8 + 16 * i).find(|at| bad[*at] == 8).unwrap();
    bad[record + 12..record + 16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(PcfFont::parse(&bad).is_err());
    assert!(PcfFont::parse(b"\x01fcp").is_err());
}

#[test]
fn adr0065_i2_pcf_zero_width_does_not_panic() {
    let mut data = MONO.to_vec();
    let record = (0..9)
        .map(|i| 8 + 16 * i)
        .find(|at| data[*at] == 4)
        .unwrap();
    let offset = u32::from_le_bytes(data[record + 12..record + 16].try_into().unwrap()) as usize;
    // The fixture uses compressed metrics; equal left and right bearings mean no row bytes.
    data[offset + 7] = data[offset + 6];
    let font = PcfFont::parse(&data).unwrap();
    assert_eq!(font.glyph(1).unwrap().width, 0);
}

/// FreeType's `FT_MulDiv` for the non-negative values of `pcf_load_font`.
fn mul_div(a: u64, b: u64, c: u64) -> u64 {
    (a * b + c / 2) / c
}

/// The x and y ppem of FreeType's `pcf_load_font` (sofel ADR 0182).
fn freetype_ppem(sizes: Sizes) -> (u64, u64) {
    let clamp = |value: Option<i32>| value.map_or(0, |v| u64::from(v.unsigned_abs().min(0x7fff)));
    let size = sizes.point.map_or(0, |v| {
        let v = u64::from(v.unsigned_abs());
        if v > 0x504c2 {
            0x7fff
        } else {
            mul_div(v, 64 * 7200, 72270)
        }
    });
    let (res_x, res_y) = (clamp(sizes.res_x), clamp(sizes.res_y));
    let y = match clamp(sizes.pixel) << 6 {
        0 if res_y != 0 => mul_div(size, res_y, 72),
        0 => size,
        pixel => pixel,
    };
    let x = if res_x != 0 && res_y != 0 {
        mul_div(y, res_x, res_y)
    } else {
        y
    };
    (x, y)
}

#[test]
fn adr0182_i1_size_properties_never_panic() {
    let values = [
        None,
        Some(0),
        Some(1),
        Some(-1),
        Some(0x7fff),
        Some(0x8000),
        Some(0x504c2),
        Some(0x504c3),
        Some(i32::MAX),
        Some(i32::MIN),
    ];
    let mut errors = 0;
    for point in values {
        for pixel in values {
            for res_x in values {
                for res_y in values {
                    let sizes = Sizes {
                        point,
                        pixel,
                        res_x,
                        res_y,
                    };
                    let parsed = PcfFont::parse(&pcf(sizes)).map(|font| font.ppem_26_6());
                    let (x, y) = freetype_ppem(sizes);
                    if x == 0 || y == 0 {
                        errors += 1;
                        assert!(parsed.is_err(), "{sizes:?}: {parsed:?}");
                    } else {
                        let expected = (
                            u32::try_from(x).unwrap_or(u32::MAX),
                            u32::try_from(y).unwrap_or(u32::MAX),
                        );
                        assert_eq!(parsed, Ok(expected), "{sizes:?}");
                    }
                }
            }
        }
    }
    assert!(errors > 0);
}
