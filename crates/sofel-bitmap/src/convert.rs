//! FreeType 2.15.0 `FT_Bitmap_Convert` (src/base/ftbitmap.c).

use alloc::vec::Vec;

use crate::PixelMode;

/// A source bitmap with FreeType's signed row pitch. The buffer begins
/// at the first stored row; a negative pitch stores the bottom row first.
#[derive(Clone, Copy, Debug)]
pub struct BitmapView<'a> {
    /// Source width in pixels (or subpixel samples for LCD modes).
    pub width: u32,
    /// Number of rows.
    pub rows: u32,
    /// Signed bytes per row.
    pub pitch: i32,
    /// Source pixel format.
    pub pixel_mode: PixelMode,
    /// At least `abs(pitch) * rows` bytes.
    pub buffer: &'a [u8],
}

/// The 8-bit output of [`convert_bitmap`], with FreeType's gray count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConvertedBitmap {
    /// Width in pixels or subpixel samples.
    pub width: u32,
    /// Number of rows.
    pub rows: u32,
    /// Signed bytes per row, including alignment padding.
    pub pitch: i32,
    /// Number of representable gray values (2, 4, 16 or 256).
    pub num_grays: u16,
    /// Rows in the flow specified by [`Self::pitch`].
    pub buffer: Vec<u8>,
}

/// A bitmap conversion input that cannot be represented or safely read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvertError {
    /// The dimensions, pitch, alignment or source bytes are invalid.
    Invalid,
    /// The converted bitmap is too large to allocate.
    TooLarge,
}

/// Convert MONO, GRAY2, GRAY4, GRAY, LCD, LCD_V or BGRA pixels to
/// FreeType's 8-bit GRAY layout.
///
/// `alignment` has FreeType's row-width rounding. A zero target pitch
/// inherits a negative source flow; a negative hint forces negative
/// flow, and a positive hint forces positive flow.
pub fn convert_bitmap(
    source: BitmapView<'_>,
    alignment: i32,
    target_pitch_hint: i32,
) -> Result<ConvertedBitmap, ConvertError> {
    let width = i32::try_from(source.width).map_err(|_| ConvertError::Invalid)?;
    let pitch_abs = source.pitch.checked_abs().ok_or(ConvertError::Invalid)?;
    let row_bytes = match source.pixel_mode {
        PixelMode::Mono => source.width.saturating_add(7) / 8,
        PixelMode::Gray2 => source.width.saturating_add(3) / 4,
        PixelMode::Gray4 => source.width.saturating_add(1) / 2,
        PixelMode::Gray | PixelMode::Lcd | PixelMode::LcdV => source.width,
        PixelMode::Bgra => source.width.checked_mul(4).ok_or(ConvertError::TooLarge)?,
    };
    if u32::try_from(pitch_abs).map_err(|_| ConvertError::Invalid)? < row_bytes {
        return Err(ConvertError::Invalid);
    }
    let source_len = usize::try_from(pitch_abs)
        .ok()
        .and_then(|p| {
            usize::try_from(source.rows)
                .ok()
                .and_then(|r| p.checked_mul(r))
        })
        .ok_or(ConvertError::TooLarge)?;
    if source.buffer.len() < source_len {
        return Err(ConvertError::Invalid);
    }
    let align = alignment.checked_abs().ok_or(ConvertError::Invalid)?;
    let out_width = if align == 0 {
        width
    } else {
        let rem = width.checked_rem(align).ok_or(ConvertError::Invalid)?;
        if rem == 0 {
            width
        } else {
            width
                .checked_sub(rem)
                .and_then(|v| v.checked_add(align))
                .ok_or(ConvertError::TooLarge)?
        }
    };
    let out_pitch = if target_pitch_hint < 0 || (target_pitch_hint == 0 && source.pitch < 0) {
        out_width.checked_neg().ok_or(ConvertError::TooLarge)?
    } else {
        out_width
    };
    let len = usize::try_from(out_width)
        .ok()
        .and_then(|w| {
            usize::try_from(source.rows)
                .ok()
                .and_then(|r| w.checked_mul(r))
        })
        .ok_or(ConvertError::TooLarge)?;
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(len)
        .map_err(|_| ConvertError::TooLarge)?;
    buffer.resize(len, 0);
    let rows = usize::try_from(source.rows).map_err(|_| ConvertError::TooLarge)?;
    let src_pitch = usize::try_from(pitch_abs).map_err(|_| ConvertError::TooLarge)?;
    let dst_pitch = usize::try_from(out_width).map_err(|_| ConvertError::TooLarge)?;
    let width = usize::try_from(source.width).map_err(|_| ConvertError::TooLarge)?;
    let row_bytes = usize::try_from(row_bytes).map_err(|_| ConvertError::TooLarge)?;
    for logical_row in 0..rows {
        let reversed = rows.saturating_sub(logical_row.saturating_add(1));
        let src_row = if source.pitch < 0 {
            reversed
        } else {
            logical_row
        };
        let dst_row = if out_pitch < 0 { reversed } else { logical_row };
        let src_start = src_row
            .checked_mul(src_pitch)
            .ok_or(ConvertError::TooLarge)?;
        let dst_start = dst_row
            .checked_mul(dst_pitch)
            .ok_or(ConvertError::TooLarge)?;
        // ADR 0168: each row is checked once, and the pixel format is
        // chosen once per row, so that the loops over the samples can be
        // vectorized.
        let src = src_start
            .checked_add(row_bytes)
            .and_then(|end| source.buffer.get(src_start..end))
            .ok_or(ConvertError::Invalid)?;
        let dst = dst_start
            .checked_add(width)
            .and_then(|end| buffer.get_mut(dst_start..end))
            .ok_or(ConvertError::TooLarge)?;
        match source.pixel_mode {
            PixelMode::Mono => unpack_row::<8>(dst, src),
            PixelMode::Gray2 => unpack_row::<4>(dst, src),
            PixelMode::Gray4 => unpack_row::<2>(dst, src),
            PixelMode::Gray | PixelMode::Lcd | PixelMode::LcdV => {
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d = s;
                }
            }
            PixelMode::Bgra => {
                for (d, &pixel) in dst.iter_mut().zip(src.as_chunks::<4>().0) {
                    *d = gray_bgra(pixel);
                }
            }
        }
    }
    let num_grays = match source.pixel_mode {
        PixelMode::Mono => 2,
        PixelMode::Gray2 => 4,
        PixelMode::Gray4 => 16,
        _ => 256,
    };
    Ok(ConvertedBitmap {
        width: source.width,
        rows: source.rows,
        pitch: out_pitch,
        num_grays,
        buffer,
    })
}

/// Writes the `N` samples of each byte of `src` (`8 / N` bits each, the
/// first in the high bits) to `dst`, up to the length of `dst`.
#[allow(clippy::arithmetic_side_effects)] // N is 2, 4 or 8 at each call site; shifts stay below 8.
fn unpack_row<const N: usize>(dst: &mut [u8], src: &[u8]) {
    let bits = 8 / N;
    let mask = (1u8 << bits) - 1;
    let sample = |byte: u8, k: usize| (byte >> (8 - bits * (k + 1))) & mask;
    let (whole, rest) = dst.as_chunks_mut::<N>();
    let count = whole.len();
    for (out, &byte) in whole.iter_mut().zip(src) {
        *out = core::array::from_fn(|k| sample(byte, k));
    }
    if let Some(&byte) = src.get(count) {
        for (k, out) in rest.iter_mut().enumerate() {
            *out = sample(byte, k);
        }
    }
}

#[allow(clippy::arithmetic_side_effects)] // Products fit u64 for four 8-bit channels.
fn gray_bgra([b, g, r, a]: [u8; 4]) -> u8 {
    if a == 0 {
        return 0;
    }
    let l = (4731u64 * u64::from(b) * u64::from(b)
        + 46868u64 * u64::from(g) * u64::from(g)
        + 13937u64 * u64::from(r) * u64::from(r))
        >> 16;
    u8::try_from(u64::from(a).saturating_sub(l / u64::from(a))).unwrap_or(0)
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]
mod adr0168_tests {
    use super::*;

    /// `packed` before ADR 0168: one sample of a row of 1, 2 or 4 bits.
    fn old_packed(bytes: &[u8], start: usize, col: usize, bits: usize) -> Result<u8, ConvertError> {
        let per_byte = 8 / bits;
        let byte = *bytes
            .get(start.saturating_add(col / per_byte))
            .ok_or(ConvertError::Invalid)?;
        let shift = 8 - bits * (col % per_byte + 1);
        Ok((byte >> shift) & ((1 << bits) - 1))
    }

    /// The row loop of `convert_bitmap` before ADR 0168.
    fn old_rows(source: BitmapView<'_>, out_pitch: i32, dst_pitch: usize) -> Vec<u8> {
        let rows = source.rows as usize;
        let src_pitch = source.pitch.unsigned_abs() as usize;
        let width = source.width as usize;
        let mut buffer = alloc::vec![0; dst_pitch * rows];
        for logical_row in 0..rows {
            let reversed = rows - logical_row - 1;
            let src_row = if source.pitch < 0 {
                reversed
            } else {
                logical_row
            };
            let dst_row = if out_pitch < 0 { reversed } else { logical_row };
            let (src_start, dst_start) = (src_row * src_pitch, dst_row * dst_pitch);
            for col in 0..width {
                let value = match source.pixel_mode {
                    PixelMode::Mono => old_packed(source.buffer, src_start, col, 1).unwrap(),
                    PixelMode::Gray2 => old_packed(source.buffer, src_start, col, 2).unwrap(),
                    PixelMode::Gray4 => old_packed(source.buffer, src_start, col, 4).unwrap(),
                    PixelMode::Gray | PixelMode::Lcd | PixelMode::LcdV => {
                        source.buffer[src_start + col]
                    }
                    PixelMode::Bgra => {
                        let at = src_start + col * 4;
                        let [b, g, r, a] = source.buffer[at..at + 4] else {
                            unreachable!()
                        };
                        gray_bgra([b, g, r, a])
                    }
                };
                buffer[dst_start + col] = value;
            }
        }
        buffer
    }

    #[test]
    fn adr0168_i2_unpacked_samples_match_for_all_bytes() {
        for byte in 0..=255u8 {
            let mut mono = [0u8; 8];
            unpack_row::<8>(&mut mono, &[byte]);
            let mut gray2 = [0u8; 4];
            unpack_row::<4>(&mut gray2, &[byte]);
            let mut gray4 = [0u8; 2];
            unpack_row::<2>(&mut gray4, &[byte]);
            for (bits, samples) in [(1, &mono[..]), (2, &gray2[..]), (4, &gray4[..])] {
                for (col, &sample) in samples.iter().enumerate() {
                    assert_eq!(
                        Ok(sample),
                        old_packed(&[byte], 0, col, bits),
                        "{byte} {bits}"
                    );
                }
            }
        }
    }

    #[test]
    fn adr0168_i1_converted_rows_match_the_old_loop() {
        let mut state = 0x6a09_e667_f3bc_c908u64;
        let mut byte = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        };
        let modes = [
            (PixelMode::Mono, 1usize),
            (PixelMode::Gray2, 2),
            (PixelMode::Gray4, 4),
            (PixelMode::Gray, 8),
            (PixelMode::Lcd, 8),
            (PixelMode::LcdV, 8),
            (PixelMode::Bgra, 32),
        ];
        for (mode, bits) in modes {
            for width in [0u32, 1, 2, 3, 7, 8, 9, 15, 16, 17, 33, 64] {
                for rows in [0u32, 1, 3, 8] {
                    for extra in [0usize, 3] {
                        for (sign, alignment, hint) in
                            [(1, 0, 0), (-1, 4, 0), (1, 3, -1), (-1, -8, 1)]
                        {
                            let row_bytes = (width as usize * bits).div_ceil(8) + extra;
                            let data: Vec<u8> =
                                (0..row_bytes * rows as usize).map(|_| byte()).collect();
                            let source = BitmapView {
                                width,
                                rows,
                                pitch: sign * row_bytes as i32,
                                pixel_mode: mode,
                                buffer: &data,
                            };
                            let new = convert_bitmap(source, alignment, hint).unwrap();
                            let dst_pitch = new.pitch.unsigned_abs() as usize;
                            assert_eq!(
                                new.buffer,
                                old_rows(source, new.pitch, dst_pitch),
                                "{mode:?} {width}×{rows} {sign} {alignment}"
                            );
                        }
                    }
                }
            }
        }
    }
}
