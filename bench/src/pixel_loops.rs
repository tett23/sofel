//! The items of ADR 0168 (A2): PNG decoding, zlib and gzip inflating,
//! WOFF2 (Brotli) decoding, and bitmap conversion and emboldening.
//! COLRv1 through `render_color` is the item of ADR 0165.

use super::{Bench, Font};
use sofel_bitmap::{BitmapView, PixelMode, convert_bitmap, embolden_bitmap};
use std::path::Path;

/// The PNG files of the wuffs test data: 8-bit RGB, RGBA, gray and
/// palette images, one interlaced.
const PNGS: [&str; 6] = [
    "wuffs/test/data/bricks-color.png",
    "wuffs/test/data/bricks-gray.png",
    "wuffs/test/data/bricks-dither.png",
    "wuffs/test/data/hibiscus.regular.png",
    "wuffs/test/data/hippopotamus.interlaced.png",
    "harfbuzz/HarfBuzz.png",
];

/// The fonts whose CBDT or sbix PNG strikes are decoded.
const PNG_FONTS: [&str; 2] = [
    "harfbuzz/test/subset/data/fonts/NotoColorEmoji.subset.ttf",
    "harfbuzz/test/fuzzing/fonts/noto_handwriting-sbix.ttf",
];

const ZLIB: [&str; 4] = [
    "wuffs/test/data/midsummer.txt.zlib",
    "wuffs/test/data/pi.txt.zlib",
    "wuffs/test/data/romeo.txt.zlib",
    "wuffs/test/data/DCI-P3-D65.icc.zlib",
];

const GZIP: [&str; 3] = [
    "wuffs/test/data/midsummer.txt.gz",
    "wuffs/test/data/archive.tar.gz",
    "extra-fonts/archives/spleen-2.3.0.tar.gz",
];

const WOFF2: &str = "extra-fonts/fonts/spleen-8x16.woff2";

fn read(data: &Path, file: &str) -> Vec<u8> {
    std::fs::read(data.join(file)).unwrap_or_else(|e| {
        eprintln!(
            "{}: {e}; run scripts/fetch-testdata.sh",
            data.join(file).display()
        );
        std::process::exit(1);
    })
}

/// The joined IDAT data (a zlib stream) of a PNG.
fn idat(png: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = &png[8..];
    while rest.len() >= 12 {
        let size = u32::from_be_bytes(rest[..4].try_into().unwrap_or_default()) as usize;
        let Some(chunk) = rest.get(4..8 + size) else {
            break;
        };
        if &chunk[..4] == b"IDAT" {
            out.extend_from_slice(&chunk[4..]);
        }
        rest = rest.get(12 + size..).unwrap_or_default();
    }
    out
}

fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().map(|&v| u64::from(v)).sum()
}

pub(super) fn items(b: &mut Bench, data: &Path) {
    let names = [
        "PNG decode",
        "PNG decode strikes",
        "inflate",
        "WOFF2 decode",
        "bitmap convert",
        "bitmap embolden",
    ];
    if !names.iter().any(|item| b.wanted("pixel loops", item)) {
        return;
    }
    let pngs: Vec<Vec<u8>> = PNGS.iter().map(|f| read(data, f)).collect();
    let mut scratch = sofel_png::Scratch::default();
    let mut image = sofel_png::Image::default();
    b.item(
        "pixel loops",
        "PNG decode".into(),
        &mut || {
            pngs.iter()
                .map(
                    |p| match sofel_png::decode_into(p, 1 << 24, &mut scratch, &mut image) {
                        Ok(()) => sum(&image.bgra),
                        Err(_) => u64::MAX,
                    },
                )
                .fold(0u64, u64::wrapping_add)
        },
        None,
        None,
    );
    let fonts: Vec<Vec<u8>> = PNG_FONTS.iter().map(|f| read(data, f)).collect();
    let mut strikes = Vec::new();
    for bytes in &fonts {
        let font = Font::new(bytes, 0).expect("sofel opens the font");
        for g in 0..font.num_glyphs() {
            for ppem in [0u16, 109] {
                if let Some(png) = sofel_bitmap::cbdt_png_data(&font, g, ppem)
                    .or_else(|| sofel_bitmap::sbix_png_data(&font, g, ppem))
                {
                    strikes.push(png.to_vec());
                }
            }
        }
    }
    b.item(
        "pixel loops",
        "PNG decode strikes".into(),
        &mut || {
            strikes
                .iter()
                .map(|p| {
                    match sofel_png::decode_for_paint_into(p, 1 << 24, &mut scratch, &mut image) {
                        Ok(()) => sum(&image.bgra),
                        Err(_) => u64::MAX,
                    }
                })
                .fold(0u64, u64::wrapping_add)
        },
        None,
        None,
    );
    let zlib: Vec<Vec<u8>> = ZLIB
        .iter()
        .map(|f| read(data, f))
        .chain(pngs.iter().map(|p| idat(p)))
        .collect();
    let gzip: Vec<Vec<u8>> = GZIP.iter().map(|f| read(data, f)).collect();
    let mut out = Vec::new();
    b.item(
        "pixel loops",
        "inflate".into(),
        &mut || {
            let z = zlib
                .iter()
                .map(|z| match sofel_inflate::zlib_into(z, 1 << 28, &mut out) {
                    Ok(()) => sum(&out),
                    Err(_) => u64::MAX,
                });
            let z = z.fold(0u64, u64::wrapping_add);
            gzip.iter()
                .map(|g| match sofel_inflate::gzip(g, 1 << 28) {
                    Ok(v) => sum(&v),
                    Err(_) => u64::MAX,
                })
                .fold(z, u64::wrapping_add)
        },
        None,
        None,
    );
    let woff2 = read(data, WOFF2);
    b.item(
        "pixel loops",
        "WOFF2 decode".into(),
        &mut || match sofel_woff::decode_woff2(&woff2, 1 << 26) {
            Ok(v) => sum(&v),
            Err(_) => u64::MAX,
        },
        None,
        None,
    );
    // Deterministic 8-bit noise, as 256 × 256 pixels of each mode.
    let noise: Vec<u8> = (0u32..256 * 256 * 4)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    let views = |pitch_sign: i32| {
        [
            (PixelMode::Mono, 32),
            (PixelMode::Gray2, 64),
            (PixelMode::Gray4, 128),
            (PixelMode::Gray, 256),
            (PixelMode::Lcd, 256),
            (PixelMode::Bgra, 1024),
        ]
        .map(|(pixel_mode, pitch)| BitmapView {
            width: 256,
            rows: 256,
            pitch: pitch * pitch_sign,
            pixel_mode,
            buffer: &noise,
        })
    };
    b.item(
        "pixel loops",
        "bitmap convert".into(),
        &mut || {
            views(1)
                .into_iter()
                .chain(views(-1))
                .map(|v| match convert_bitmap(v, 4, 0) {
                    Ok(c) => sum(&c.buffer),
                    Err(_) => u64::MAX,
                })
                .fold(0u64, u64::wrapping_add)
        },
        None,
        None,
    );
    b.item(
        "pixel loops",
        "bitmap embolden".into(),
        &mut || {
            views(1)
                .into_iter()
                .chain(views(-1))
                .map(|v| match embolden_bitmap(v, 128, 128) {
                    Ok(e) => sum(&e.buffer),
                    Err(_) => u64::MAX,
                })
                .fold(0u64, u64::wrapping_add)
        },
        None,
        None,
    );
}
