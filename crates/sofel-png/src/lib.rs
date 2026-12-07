//! PNG decoding for embedded bitmap strikes (ADR 0066) and 8-bit PNG encoding (ADR 0159).
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]
extern crate alloc;
use alloc::vec::Vec;
mod encode;
mod pixels;
use pixels::Header;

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
    decode_with(input, max_pixels, scratch, image, |color, alpha| {
        let t = u32::from(color)
            .saturating_mul(u32::from(alpha))
            .saturating_add(128);
        u8::try_from(t.saturating_add(t >> 8) >> 8).unwrap_or_default()
    })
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
    decode_with(input, max_pixels, scratch, image, |color, alpha| {
        u8::try_from(
            u32::from(color)
                .saturating_mul(u32::from(alpha))
                .saturating_add(255)
                >> 8,
        )
        .unwrap_or_default()
    })
}

fn decode_with(
    input: &[u8],
    max_pixels: usize,
    scratch: &mut Scratch,
    image: &mut Image,
    premultiply: fn(u8, u8) -> u8,
) -> Result<()> {
    let (width, height) = decode_pixels(input, max_pixels, scratch, &mut image.bgra)?;
    for pixel in image.bgra.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        *pixel = [premultiply(b, a), premultiply(g, a), premultiply(r, a), a];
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
    let (width, height) = decode_pixels(input, max_pixels, scratch, &mut image.rgba)?;
    (image.width, image.height) = (width, height);
    Ok(())
}

/// Writes the straight RGBA samples of `input` to `out` and returns the
/// width and height.
fn decode_pixels(
    input: &[u8],
    max_pixels: usize,
    scratch: &mut Scratch,
    out: &mut Vec<u8>,
) -> Result<(u32, u32)> {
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
    sofel_inflate::zlib_into(compressed, length, raw).map_err(|e| match e {
        sofel_inflate::Error::Checksum => Error::Checksum,
        sofel_inflate::Error::Limit => Error::Limit,
        sofel_inflate::Error::Invalid => Error::Invalid,
    })?;
    if raw.len() != length {
        return Err(Error::Invalid);
    }
    out.clear();
    out.resize(header.output_bytes, 0);
    let mut rest = raw.as_slice();
    for pass in passes {
        let (data, tail) = rest
            .split_at_checked(pass.bytes().ok_or(Error::Limit)?)
            .ok_or(Error::Invalid)?;
        pass.draw(
            &header,
            data,
            palette.unwrap_or(&[]),
            transparency.unwrap_or(&[]),
            out,
            (&mut scratch.previous, &mut scratch.current),
        )?;
        rest = tail;
    }
    Ok((header.width, header.height))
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
