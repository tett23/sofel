#![allow(clippy::unwrap_used)]
use sofel_png::{
    Image, RgbaImage, Scratch, decode, decode_for_paint, decode_for_paint_into, decode_into,
    decode_rgba, decode_rgba_into,
};

fn adam7() -> Vec<u8> {
    // Embedded so the test also runs on wasm32-wasip1 without file access.
    include_bytes!("data/adam7-rgba.png").to_vec()
}

fn filled(scratch: &mut Scratch) {
    // Leave every buffer of the work area with a larger, unrelated image.
    let mut image = Image::default();
    decode_into(&adam7(), 1 << 20, scratch, &mut image).unwrap();
}

fn tiny() -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    for (tag, body) in [
        (b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0][..]),
        (
            b"IDAT",
            &[120, 156, 99, 248, 207, 192, 80, 15, 0, 4, 128, 1, 127][..],
        ),
        (b"IEND", &[][..]),
    ] {
        png.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
        png.extend(tag);
        png.extend(body);
        png.extend(sofel_inflate::crc32(&[tag.as_slice(), body].concat()).to_be_bytes());
    }
    png
}

#[test]
fn adr0165_i4_png_into_after_a_larger_image() {
    let png = tiny();
    let expected = decode_for_paint(&png, 1).unwrap();
    let mut scratch = Scratch::default();
    filled(&mut scratch);
    let mut image = Image::default();
    decode_into(&adam7(), 1 << 20, &mut scratch, &mut image).unwrap();
    decode_for_paint_into(&png, 1, &mut scratch, &mut image).unwrap();
    assert_eq!((image.width, image.height), (1, 1));
    assert_eq!(image.bgra, expected.bgra);
    assert_eq!(image.bgra, [0, 0, 127, 127]);
}

#[test]
fn adr0165_i4_png_into_ignores_previous_contents() {
    let png = adam7();
    let plain = decode(&png, 1 << 20).unwrap();
    let paint = decode_for_paint(&png, 1 << 20).unwrap();
    let rgba = decode_rgba(&png, 1 << 20).unwrap();
    for junk in [0usize, 3, 1 << 16] {
        let mut scratch = Scratch::default();
        if junk > 0 {
            filled(&mut scratch);
        }
        let mut image = Image {
            width: 9,
            height: 9,
            bgra: vec![0xa5; junk],
        };
        decode_into(&png, 1 << 20, &mut scratch, &mut image).unwrap();
        assert_eq!((image.width, image.height), (plain.width, plain.height));
        assert_eq!(image.bgra, plain.bgra);
        image.bgra.resize(junk, 0x5a);
        decode_for_paint_into(&png, 1 << 20, &mut scratch, &mut image).unwrap();
        assert_eq!((image.width, image.height), (paint.width, paint.height));
        assert_eq!(image.bgra, paint.bgra);
        let mut out = RgbaImage {
            width: 1,
            height: 1,
            rgba: vec![0x33; junk],
        };
        decode_rgba_into(&png, 1 << 20, &mut scratch, &mut out).unwrap();
        assert_eq!((out.width, out.height), (rgba.width, rgba.height));
        assert_eq!(out.rgba, rgba.rgba);
    }
    let mut scratch = Scratch::default();
    filled(&mut scratch);
    let mut image = Image::default();
    assert_eq!(
        decode_into(&png, 1, &mut scratch, &mut image).err(),
        decode(&png, 1).err()
    );
    let mut broken = png.clone();
    *broken.last_mut().unwrap() ^= 1;
    assert_eq!(
        decode_into(&broken, 1 << 20, &mut scratch, &mut image).err(),
        decode(&broken, 1 << 20).err()
    );
}
