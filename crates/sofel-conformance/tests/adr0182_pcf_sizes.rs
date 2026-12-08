//! The PCF strike sizes compared with pinned FreeType (root ADR 0182).
#![allow(clippy::unwrap_used)]

#[path = "../../sofel-bitmapfont/tests/support/pcf_sizes.rs"]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
mod pcf_sizes;

use std::process::Command;

use pcf_sizes::{Sizes, pcf};
use sofel_conformance::paths;
use sofel_font::Font;

/// The size, x ppem and y ppem of FreeType's first `ft-dump --sbit` strike.
fn freetype(bytes: &[u8], name: &str) -> [u64; 3] {
    let path = std::env::temp_dir().join(format!("sofel-adr0182-{name}-{}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let output = Command::new(paths::ft_dump())
        .arg("--sbit")
        .arg(&path)
        .output()
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(
        output.status.success(),
        "{name}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let fields = stdout
        .lines()
        .find(|line| line.starts_with("strike 0 "))
        .unwrap()
        .split_ascii_whitespace()
        .skip(4)
        .map(|field| field.parse().unwrap())
        .collect::<Vec<u64>>();
    fields.try_into().unwrap()
}

fn mono() -> Sizes {
    Sizes {
        point: Some(80),
        pixel: None,
        res_x: Some(72),
        res_y: Some(72),
    }
}

/// sofel's ppem equals FreeType's, or is `u32::MAX` where FreeType's
/// value does not fit (I2, I3); a zero ppem is an error (I1).
fn assert_matches(sizes: Sizes, expected: Option<[u64; 3]>) {
    let bytes = pcf(sizes);
    let name = format!("{sizes:?}").replace(|c: char| !c.is_ascii_alphanumeric(), "");
    let [size, x, y] = freetype(&bytes, &name);
    if let Some(expected) = expected {
        assert_eq!([size, x, y], expected, "{sizes:?}: FreeType");
    }
    let face = Font::from_bitmap(&bytes, 0);
    if x == 0 || y == 0 {
        // A zero ppem stays an error in sofel (I1).
        assert!(face.is_err(), "{sizes:?}: sofel");
        return;
    }
    let fit = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
    assert_eq!(
        face.unwrap().ppem_26_6(),
        (fit(x), fit(y)),
        "{sizes:?}: sofel"
    );
}

#[test]
fn adr0182_i2_i3_sizes_match_freetype() {
    let rows = [
        (mono(), Some([510, 510, 510])),
        (
            Sizes {
                point: Some(40),
                res_y: Some(16_843_009),
                ..mono()
            },
            Some([255, 255, 116_050]),
        ),
        (
            Sizes {
                point: Some(40),
                res_x: Some(16_843_009),
                ..mono()
            },
            Some([255, 116_050, 255]),
        ),
        (
            Sizes {
                point: Some(40),
                res_y: Some(32767),
                ..mono()
            },
            Some([255, 255, 116_050]),
        ),
        (
            Sizes {
                point: Some(40),
                res_y: Some(32768),
                ..mono()
            },
            Some([255, 255, 116_050]),
        ),
        (
            Sizes {
                point: Some(9320),
                ..mono()
            },
            Some([59425, 59425, 59425]),
        ),
        (
            Sizes {
                point: Some(9321),
                ..mono()
            },
            Some([59432, 59432, 59432]),
        ),
        (
            Sizes {
                point: Some(330_434),
                ..mono()
            },
            Some([32767, 32767, 32767]),
        ),
        (
            Sizes {
                point: Some(-40),
                res_y: Some(-72),
                ..mono()
            },
            Some([255, 255, 255]),
        ),
        (
            Sizes {
                pixel: Some(32767),
                res_y: Some(1),
                res_x: Some(32767),
                ..mono()
            },
            None,
        ),
    ];
    for (sizes, expected) in rows {
        assert_matches(sizes, expected);
    }
    // PIXEL_SIZE 32767, RESOLUTION_Y 1 and RESOLUTION_X 32767: the x ppem
    // exceeds u32 (I3).
    let wide = pcf(rows[9].0);
    assert_eq!(
        Font::from_bitmap(&wide, 0).unwrap().ppem_26_6(),
        (u32::MAX, 2_097_088)
    );
    let extremes = [None, Some(i32::MIN), Some(i32::MAX)];
    for point in extremes {
        for pixel in extremes {
            for res_x in extremes {
                for res_y in extremes {
                    assert_matches(
                        Sizes {
                            point,
                            pixel,
                            res_x,
                            res_y,
                        },
                        None,
                    );
                }
            }
        }
    }
}
