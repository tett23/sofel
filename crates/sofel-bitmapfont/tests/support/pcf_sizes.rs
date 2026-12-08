//! `mono.pcf` with rewritten size properties (sofel ADR 0182).
//!
//! The fixture has POINT_SIZE, RESOLUTION_X and RESOLUTION_Y but no
//! PIXEL_SIZE; PIXEL_SIZE is added by renaming QUAD_WIDTH, whose name has
//! the same length.

const MONO: &[u8] = include_bytes!("../data/mono.pcf");

/// The values of the size properties; `None` leaves a property out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sizes {
    pub point: Option<i32>,
    pub pixel: Option<i32>,
    pub res_x: Option<i32>,
    pub res_y: Option<i32>,
}

fn u32_at(data: &[u8], at: usize, big: bool) -> u32 {
    let bytes: [u8; 4] = data[at..at + 4].try_into().unwrap();
    if big {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    }
}

/// `mono.pcf` with the size properties of `sizes`.
pub fn pcf(sizes: Sizes) -> Vec<u8> {
    let mut data = MONO.to_vec();
    let tables = u32_at(&data, 4, false) as usize;
    let record = (0..tables)
        .map(|i| 8 + 16 * i)
        .find(|at| u32_at(&data, *at, false) == 1)
        .unwrap();
    let start = u32_at(&data, record + 12, false) as usize;
    let big = u32_at(&data, start, false) & 4 != 0;
    let count = u32_at(&data, start + 4, big) as usize;
    let strings = start + 8 + count * 9 + (4 - count % 4) % 4 + 4;
    for i in 0..count {
        let at = start + 8 + 9 * i;
        let name_at = strings + u32_at(&data, at, big) as usize;
        let name_len = data[name_at..].iter().position(|b| *b == 0).unwrap();
        let (value, rename): (Option<i32>, &[u8]) = match &data[name_at..name_at + name_len] {
            b"POINT_SIZE" => (sizes.point, b"ZOINT_SIZE"),
            b"QUAD_WIDTH" => match sizes.pixel {
                Some(_) => (sizes.pixel, b"PIXEL_SIZE"),
                None => continue,
            },
            b"RESOLUTION_X" => (sizes.res_x, b"ZESOLUTION_X"),
            b"RESOLUTION_Y" => (sizes.res_y, b"ZESOLUTION_Y"),
            _ => continue,
        };
        assert_eq!(data[at + 4], 0, "size properties are integers");
        match value {
            Some(value) => {
                let bytes = if big {
                    value.to_be_bytes()
                } else {
                    value.to_le_bytes()
                };
                data[at + 5..at + 9].copy_from_slice(&bytes);
                if rename == b"PIXEL_SIZE" {
                    data[name_at..name_at + name_len].copy_from_slice(rename);
                }
            }
            None => data[name_at..name_at + name_len].copy_from_slice(rename),
        }
    }
    data
}
