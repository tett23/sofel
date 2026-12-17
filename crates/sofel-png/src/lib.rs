//! PNG decoding for embedded bitmap strikes (ADR 0066) and 8-bit PNG encoding (ADR 0159).
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
extern crate alloc;
use alloc::vec::Vec;
mod encode;
mod pixels;
use pixels::{ColorMap, DrawOut, Header, OutputPixel, PaletteTable};

/// A decoded PNG, in top-down premultiplied BGRA order.
#[derive(Clone, Default, Debug)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Four bytes per pixel, with no row padding.
    pub bgra: Vec<u8>,
}
/// PNG validation or resource error.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Invalid PNG structure or pixel data.
    Invalid,
    /// A PNG chunk or zlib checksum failed.
    Checksum,
    /// Dimensions exceed the caller's bound or address space.
    Limit,
}
type Result<T> = core::result::Result<T, Error>;

/// The work memory of the `_into` decoders: the joined `IDAT` data, the
/// inflated rows and the two unfiltered rows. Keep it and reuse it
/// across images (ADR 0165); its contents never change a result.
#[derive(Clone, Default, Debug)]
pub struct Scratch {
    compressed: Vec<u8>,
    raw: Vec<u8>,
    previous: Vec<u8>,
    current: Vec<u8>,
}

/// Decodes a complete static PNG, bounding output by `max_pixels`.
///
/// # Errors
/// Returns an error for corrupt data, unsupported critical chunks or excess output.
pub fn decode(input: &[u8], max_pixels: usize) -> Result<Image> {
    let mut image = Image::default();
    decode_into(input, max_pixels, &mut Scratch::default(), &mut image)?;
    Ok(image)
}

/// [`decode`] into `image`, reusing its pixel allocation and `scratch`.
/// The result does not depend on the previous contents of either; after
/// an error `image` is unspecified.
///
/// # Errors
/// As [`decode`].
pub fn decode_into(
    input: &[u8],
    max_pixels: usize,
    scratch: &mut Scratch,
    image: &mut Image,
) -> Result<()> {
    decode_with(
        input,
        max_pixels,
        scratch,
        image,
        OutputPixel::BgraPremul,
        premultiply,
    )
}

// ADR 0168: the products of two bytes and the sums below stay under
// `u16::MAX` (at most 65,407 here and 65,280 in `premultiply_for_paint`),
// so `u16` gives the values of the `u32` formulas and lets the loop work
// on twice as many lanes; the shifted results are at most 255.
#[allow(clippy::cast_possible_truncation)]
fn premultiply(color: u8, alpha: u8) -> u8 {
    let t = u16::from(color)
        .wrapping_mul(u16::from(alpha))
        .wrapping_add(128);
    (t.wrapping_add(t >> 8) >> 8) as u8
}

#[allow(clippy::cast_possible_truncation)]
fn premultiply_for_paint(color: u8, alpha: u8) -> u8 {
    (u16::from(color)
        .wrapping_mul(u16::from(alpha))
        .wrapping_add(255)
        >> 8) as u8
}

/// Premultiplies RGBA pixels in place into BGRA, four pixels (16 bytes)
/// at a time so that each group is one store (ADR 0168).
#[inline(always)]
fn premultiply_pixels(pixels: &mut [u8], premultiply: impl Fn(u8, u8) -> u8) {
    let one = |[r, g, b, a]: [u8; 4]| [premultiply(b, a), premultiply(g, a), premultiply(r, a), a];
    let (groups, rest) = pixels.as_chunks_mut::<16>();
    for group in groups {
        let [
            r0,
            g0,
            b0,
            a0,
            r1,
            g1,
            b1,
            a1,
            r2,
            g2,
            b2,
            a2,
            r3,
            g3,
            b3,
            a3,
        ] = *group;
        let [p0, p1, p2, p3] = [
            one([r0, g0, b0, a0]),
            one([r1, g1, b1, a1]),
            one([r2, g2, b2, a2]),
            one([r3, g3, b3, a3]),
        ];
        *group = [
            p0[0], p0[1], p0[2], p0[3], p1[0], p1[1], p1[2], p1[3], p2[0], p2[1], p2[2], p2[3],
            p3[0], p3[1], p3[2], p3[3],
        ];
    }
    for pixel in rest.as_chunks_mut::<4>().0 {
        *pixel = one(*pixel);
    }
}

/// Decode pixels with HarfBuzz raster's premultiplication for image painting.
///
/// # Errors
/// Returns the same validation and resource errors as [`decode`].
pub fn decode_for_paint(input: &[u8], max_pixels: usize) -> Result<Image> {
    let mut image = Image::default();
    decode_for_paint_into(input, max_pixels, &mut Scratch::default(), &mut image)?;
    Ok(image)
}

/// [`decode_for_paint`] into `image`, reusing its pixel allocation and
/// `scratch`, as [`decode_into`].
///
/// # Errors
/// As [`decode`].
pub fn decode_for_paint_into(
    input: &[u8],
    max_pixels: usize,
    scratch: &mut Scratch,
    image: &mut Image,
) -> Result<()> {
    decode_with(
        input,
        max_pixels,
        scratch,
        image,
        OutputPixel::BgraForPaint,
        premultiply_for_paint,
    )
}

fn decode_with(
    input: &[u8],
    max_pixels: usize,
    scratch: &mut Scratch,
    image: &mut Image,
    mode: OutputPixel,
    premultiply: impl Fn(u8, u8) -> u8,
) -> Result<()> {
    let (width, height, premultiplied) =
        decode_pixels(input, max_pixels, scratch, mode, &mut image.bgra)?;
    if !premultiplied {
        premultiply_pixels(&mut image.bgra, premultiply);
    }
    (image.width, image.height) = (width, height);
    Ok(())
}

/// A decoded PNG with unassociated color channels, suitable for a PDF soft mask.
#[derive(Clone, Default, Debug)]
pub struct RgbaImage {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Top-down RGBA samples without row padding.
    pub rgba: Vec<u8>,
}

/// Decodes a static PNG while preserving straight RGB values even at low alpha.
///
/// # Errors
/// Returns an error for invalid PNG data or dimensions exceeding the given limit.
pub fn decode_rgba(input: &[u8], max_pixels: usize) -> Result<RgbaImage> {
    let mut image = RgbaImage::default();
    decode_rgba_into(input, max_pixels, &mut Scratch::default(), &mut image)?;
    Ok(image)
}

/// [`decode_rgba`] into `image`, reusing its pixel allocation and
/// `scratch`, as [`decode_into`].
///
/// # Errors
/// As [`decode_rgba`].
pub fn decode_rgba_into(
    input: &[u8],
    max_pixels: usize,
    scratch: &mut Scratch,
    image: &mut RgbaImage,
) -> Result<()> {
    let (width, height, _) = decode_pixels(
        input,
        max_pixels,
        scratch,
        OutputPixel::Rgba,
        &mut image.rgba,
    )?;
    (image.width, image.height) = (width, height);
    Ok(())
}

/// Writes the RGBA (or, for 8-bit palette PNGs under premultiplied modes,
/// already premultiplied BGRA) samples of `input` to `out` and returns the
/// width, height and whether premultiplied BGRA conversion already ran.
fn decode_pixels(
    input: &[u8],
    max_pixels: usize,
    scratch: &mut Scratch,
    mode: OutputPixel,
    out: &mut Vec<u8>,
) -> Result<(u32, u32, bool)> {
    let mut rest = input
        .strip_prefix(b"\x89PNG\r\n\x1a\n")
        .ok_or(Error::Invalid)?;
    let mut header = None;
    let mut palette = None;
    let mut transparency = None;
    let compressed = &mut scratch.compressed;
    compressed.clear();
    let mut started = false;
    let mut ended = false;
    loop {
        let (size, tail) = rest.split_first_chunk::<4>().ok_or(Error::Invalid)?;
        let size = u32::from_be_bytes(*size);
        if size > i32::MAX as u32 {
            return Err(Error::Invalid);
        }
        let (chunk, tail) = tail
            .split_at_checked((size as usize).checked_add(4).ok_or(Error::Limit)?)
            .ok_or(Error::Invalid)?;
        let (tag, data) = chunk.split_first_chunk::<4>().ok_or(Error::Invalid)?;
        let (crc, tail) = tail.split_first_chunk::<4>().ok_or(Error::Invalid)?;
        if sofel_inflate::crc32(chunk) != u32::from_be_bytes(*crc) {
            return Err(Error::Checksum);
        }
        if !tag.iter().all(u8::is_ascii_alphabetic) || !tag[2].is_ascii_uppercase() {
            return Err(Error::Invalid);
        }
        rest = tail;
        if header.is_none() && tag != b"IHDR" {
            return Err(Error::Invalid);
        }
        if started && tag != b"IDAT" {
            ended = true;
        }
        match tag {
            b"IHDR" if header.is_none() => header = Some(Header::parse(data, max_pixels)?),
            b"PLTE" if !started && palette.is_none() && transparency.is_none() => {
                let h = header.as_ref().ok_or(Error::Invalid)?;
                if matches!(h.color, 0 | 4)
                    || data.is_empty()
                    || data.len() > 768
                    || !data.len().is_multiple_of(3)
                    || (h.color == 3 && data.len() / 3 > 1usize << h.depth)
                {
                    return Err(Error::Invalid);
                }
                palette = Some(data);
            }
            b"tRNS" if !started && transparency.is_none() => {
                match header.as_ref().ok_or(Error::Invalid)?.color {
                    0 if data.len() == 2 => {}
                    2 if data.len() == 6 => {}
                    3 if palette.is_some_and(|p| data.len() <= p.len() / 3) => {}
                    _ => return Err(Error::Invalid),
                }
                transparency = Some(data);
            }
            b"IDAT" if !ended => {
                started = true;
                compressed.extend(data);
            }
            b"IEND" if started && data.is_empty() && rest.is_empty() => break,
            b"tRNS" | b"IHDR" | b"IDAT" | b"IEND" | b"PLTE" => return Err(Error::Invalid),
            _ if tag[0].is_ascii_lowercase() => {}
            _ => return Err(Error::Invalid),
        }
    }
    let header = header.ok_or(Error::Invalid)?;
    if header.color == 3 && palette.is_none() {
        return Err(Error::Invalid);
    }
    let passes = header.passes()?;
    let length = passes
        .iter()
        .try_fold(0usize, |n, p| n.checked_add(p.bytes()?))
        .ok_or(Error::Limit)?;
    let raw = &mut scratch.raw;
    sofel_inflate::zlib_into_with_hint(compressed, length, length, raw).map_err(|e| match e {
        sofel_inflate::Error::Checksum => Error::Checksum,
        sofel_inflate::Error::Limit => Error::Limit,
        sofel_inflate::Error::Invalid => Error::Invalid,
    })?;
    if raw.len() != length {
        return Err(Error::Invalid);
    }
    let palette = palette.unwrap_or(&[]);
    let transparent = transparency.unwrap_or(&[]);
    let colors = ColorMap {
        palette,
        transparent,
        table: (header.color == 3 && header.depth == 8)
            .then(|| PaletteTable::new(palette, transparent, mode)),
    };
    out.clear();
    if header.interlaced {
        out.resize(header.output_bytes, 0);
    } else {
        out.reserve(header.output_bytes);
    }
    let mut rest = raw.as_slice();
    for pass in passes {
        let (data, tail) = rest
            .split_at_checked(pass.bytes().ok_or(Error::Limit)?)
            .ok_or(Error::Invalid)?;
        let mut target = if header.interlaced {
            DrawOut::Scatter(out.as_mut_slice())
        } else {
            DrawOut::Append(out)
        };
        pass.draw(
            &header,
            data,
            &colors,
            &mut target,
            (&mut scratch.previous, &mut scratch.current),
        )?;
        rest = tail;
    }
    if out.len() != header.output_bytes {
        return Err(Error::Invalid);
    }
    Ok((header.width, header.height, colors.table.is_some()))
}

/// Encodes 8-bit grayscale samples (`1` byte per pixel, `0` = black, `255` = white)
/// into a static PNG (`color type 0`, `bit depth 8`, filter `0`).
///
/// # Errors
/// Returns [`Error::Invalid`] if `width == 0`, `height == 0`, `pixels.len()` mismatches
/// `width * height`, or dimensions fail PNG header limits (`> i32::MAX`), or
/// [`Error::Limit`] if the pixel buffer size overflows `usize`.
pub fn encode_gray(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>> {
    encode::encode_png(width, height, 0, 1, pixels)
}

/// Encodes straight 8-bit RGBA samples (`4` bytes per pixel, `[r, g, b, a]`, no padding)
/// into a static PNG (`color type 6`, `bit depth 8`, filter `0`).
///
/// # Errors
/// Returns [`Error::Invalid`] if `width == 0`, `height == 0`, `pixels.len()` mismatches
/// `width * height * 4`, or dimensions fail PNG header limits (`> i32::MAX`), or
/// [`Error::Limit`] if the pixel buffer size overflows `usize`.
pub fn encode_rgba(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>> {
    encode::encode_png(width, height, 6, 4, pixels)
}

#[cfg(test)]
mod adr0168_tests {
    use super::*;

    /// The premultiplication of `decode` before ADR 0168, in `u32`.
    fn old_premultiply(color: u8, alpha: u8) -> u8 {
        let t = u32::from(color)
            .saturating_mul(u32::from(alpha))
            .saturating_add(128);
        u8::try_from(t.saturating_add(t >> 8) >> 8).unwrap_or_default()
    }

    /// The premultiplication of `decode_for_paint` before ADR 0168.
    fn old_premultiply_for_paint(color: u8, alpha: u8) -> u8 {
        u8::try_from(
            u32::from(color)
                .saturating_mul(u32::from(alpha))
                .saturating_add(255)
                >> 8,
        )
        .unwrap_or_default()
    }

    /// The pixel loop of `decode_with` before ADR 0168.
    fn old_loop(pixels: &mut [u8], premultiply: fn(u8, u8) -> u8) {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let [r, g, b, a] = *pixel;
            *pixel = [premultiply(b, a), premultiply(g, a), premultiply(r, a), a];
        }
    }

    #[test]
    fn adr0168_i2_premultiply_matches_u32_for_all_pairs() {
        for color in 0..=255u8 {
            for alpha in 0..=255u8 {
                assert_eq!(
                    premultiply(color, alpha),
                    old_premultiply(color, alpha),
                    "{color} {alpha}"
                );
                assert_eq!(
                    premultiply_for_paint(color, alpha),
                    old_premultiply_for_paint(color, alpha),
                    "{color} {alpha}"
                );
            }
        }
    }

    #[test]
    fn adr0168_i1_premultiplied_pixels_match_the_old_loop() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        for len in [0usize, 4, 8, 12, 16, 20, 60, 64, 68, 1024, 1028] {
            let start: Vec<u8> = (0..len)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    state.to_le_bytes()[3]
                })
                .collect();
            let mut old = start.clone();
            old_loop(&mut old, old_premultiply);
            let mut new = start.clone();
            premultiply_pixels(&mut new, premultiply);
            assert_eq!(old, new, "decode {len}");
            let mut old = start.clone();
            old_loop(&mut old, old_premultiply_for_paint);
            let mut new = start;
            premultiply_pixels(&mut new, premultiply_for_paint);
            assert_eq!(old, new, "decode_for_paint {len}");
        }
    }
}

#[cfg(test)]
mod adr0241_tests {
    use super::*;

    fn chunk(png: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
        png.extend(u32::try_from(body.len()).unwrap_or(0).to_be_bytes());
        png.extend(tag);
        png.extend(body);
        let mut crc_data = Vec::with_capacity(4usize.saturating_add(body.len()));
        crc_data.extend_from_slice(tag);
        crc_data.extend_from_slice(body);
        png.extend(sofel_inflate::crc32(&crc_data).to_be_bytes());
    }

    #[test]
    #[allow(clippy::unwrap_used, clippy::indexing_slicing)]
    fn adr0241_i3_reused_buffers_avoid_spare_and_reallocation() {
        // 4x2 non-interlaced 8-bit color type 3 PNG (row_bytes = 4, 2 rows so swap runs twice).
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut png, b"IHDR", &[0, 0, 0, 4, 0, 0, 0, 2, 8, 3, 0, 0, 0]);
        chunk(&mut png, b"PLTE", &[10, 20, 30, 40, 50, 60]);
        chunk(&mut png, b"tRNS", &[255, 128]);
        // Raw scanlines: [0, 0,1,0,1,  0, 1,0,1,0] (10 bytes), stored zlib.
        let raw = [0, 0, 1, 0, 1, 0, 1, 0, 1, 0];
        let mut s1 = 1u32;
        let mut s2 = 0u32;
        for &b in &raw {
            s1 = (s1 + u32::from(b)) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        let adler = (s2 << 16) | s1;
        let mut idat = alloc::vec![0x78, 0x01, 0x01, 10, 0, 245, 255];
        idat.extend_from_slice(&raw);
        idat.extend_from_slice(&adler.to_be_bytes());
        chunk(&mut png, b"IDAT", &idat);
        chunk(&mut png, b"IEND", &[]);

        let mut scratch = Scratch {
            compressed: alloc::vec![0x11; 256],
            raw: alloc::vec![0x22; 256],
            previous: alloc::vec![0x33; 256],
            current: alloc::vec![0xA5; 256],
        };
        let cur_ptr = scratch.current.as_ptr();
        let cur_cap = scratch.current.capacity();
        let mut image = Image {
            width: 0,
            height: 0,
            bgra: Vec::with_capacity(4096),
        };
        let out_ptr = image.bgra.as_ptr();
        let out_cap = image.bgra.capacity();

        decode_for_paint_into(&png, 16, &mut scratch, &mut image).unwrap();
        assert_eq!(image.bgra.as_ptr(), out_ptr);
        assert_eq!(image.bgra.capacity(), out_cap);
        assert_eq!(image.bgra.len(), 32);
        assert_eq!(scratch.current.as_ptr(), cur_ptr);
        assert_eq!(scratch.current.capacity(), cur_cap);
        assert_eq!(scratch.current.len(), 256);
        assert!(scratch.current[4..].iter().all(|&b| b == 0xA5));
    }
}
