// Table sizes and counts are checked before indexing; Clippy cannot follow
// those relationships through the parsing stages. Arithmetic is checked, or
// allowed per function with the checks that bound it (sofel ADR 0182).
#![allow(clippy::indexing_slicing)]

use crate::noalloc::{GlyphHead, Problem};

/// A malformed or unsupported PCF face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PcfError;

/// The stored pixels of one glyph and how to put them in order: reverse
/// the bits of each byte, reverse each `unit` of bytes, and keep the first
/// `ceil(width / 8)` bytes of each row of `row_bytes`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RawBitmap<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) reverse_bits: bool,
    pub(crate) unit: Option<usize>,
    pub(crate) row_bytes: usize,
}

/// The face values found by [`scan`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Summary {
    pub(crate) default_code: u32,
    pub(crate) x_ppem_26_6: u32,
    pub(crate) y_ppem_26_6: u32,
}

fn u16_at(data: &[u8], offset: usize, big: bool) -> Result<u16, PcfError> {
    let bytes: [u8; 2] = data
        .get(offset..offset.checked_add(2).ok_or(PcfError)?)
        .ok_or(PcfError)?
        .try_into()
        .map_err(|_| PcfError)?;
    Ok(if big {
        u16::from_be_bytes(bytes)
    } else {
        u16::from_le_bytes(bytes)
    })
}

fn u32_at(data: &[u8], offset: usize, big: bool) -> Result<u32, PcfError> {
    let bytes: [u8; 4] = data
        .get(offset..offset.checked_add(4).ok_or(PcfError)?)
        .ok_or(PcfError)?
        .try_into()
        .map_err(|_| PcfError)?;
    Ok(if big {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    })
}

fn table(data: &[u8], kind: u32) -> Result<&[u8], PcfError> {
    if !data.starts_with(b"\x01fcp") {
        return Err(PcfError);
    }
    let count = usize::try_from(u32_at(data, 4, false)?).map_err(|_| PcfError)?;
    if count == 0 || count > 64 {
        return Err(PcfError);
    }
    for i in 0..count {
        let at = 8usize
            .checked_add(i.checked_mul(16).ok_or(PcfError)?)
            .ok_or(PcfError)?;
        if u32_at(data, at, false)? != kind {
            continue;
        }
        let size = u32_at(data, at.checked_add(8).ok_or(PcfError)?, false)?;
        let size = usize::try_from(size).map_err(|_| PcfError)?;
        let offset = u32_at(data, at.checked_add(12).ok_or(PcfError)?, false)?;
        let offset = usize::try_from(offset).map_err(|_| PcfError)?;
        return data
            .get(offset..offset.checked_add(size).ok_or(PcfError)?)
            .ok_or(PcfError);
    }
    Err(PcfError)
}

pub(crate) fn directory_error_offset(data: &[u8]) -> usize {
    let Ok(count) = u32_at(data, 4, false).and_then(|n| usize::try_from(n).map_err(|_| PcfError))
    else {
        return 4;
    };
    if count == 0 || count > 64 {
        return 4;
    }
    let mut bitmap = None;
    for index in 0..count {
        let Some(at) = index.checked_mul(16).and_then(|n| n.checked_add(8)) else {
            return 4;
        };
        if data.get(at..at.saturating_add(16)).is_none() {
            return at;
        }
        let Ok(kind) = u32_at(data, at, false) else {
            return at;
        };
        if !matches!(kind, 1 | 4 | 8 | 32) {
            continue;
        }
        let Ok(size) = u32_at(data, at.saturating_add(8), false) else {
            return at.saturating_add(8);
        };
        let Ok(offset) = u32_at(data, at.saturating_add(12), false) else {
            return at.saturating_add(12);
        };
        let Some(end) = usize::try_from(offset)
            .ok()
            .and_then(|start| start.checked_add(usize::try_from(size).ok()?))
        else {
            return at.saturating_add(12);
        };
        if end > data.len() {
            return at.saturating_add(12);
        }
        if kind == 8 {
            bitmap = Some((
                usize::try_from(offset).unwrap_or(0),
                usize::try_from(size).unwrap_or(0),
            ));
        }
    }
    if let Some((start, size)) = bitmap {
        let Some(bytes) = data.get(start..start.saturating_add(size)) else {
            return start;
        };
        let Ok(format) = u32_at(bytes, 0, false) else {
            return start;
        };
        let big = format & 4 != 0;
        let Ok(count) =
            u32_at(bytes, 4, big).and_then(|n| usize::try_from(n).map_err(|_| PcfError))
        else {
            return start.saturating_add(4);
        };
        let Some(bytes_start) = count.checked_mul(4).and_then(|n| n.checked_add(24)) else {
            return start.saturating_add(4);
        };
        for index in 0..count {
            let Some(at) = index.checked_mul(4).and_then(|n| n.checked_add(8)) else {
                return start.saturating_add(4);
            };
            let Ok(offset) = u32_at(bytes, at, big) else {
                return start.saturating_add(at);
            };
            if usize::try_from(offset)
                .ok()
                .and_then(|n| bytes_start.checked_add(n))
                .is_none_or(|end| end > bytes.len())
            {
                return start.saturating_add(at);
            }
        }
    }
    0
}

/// A PCF property value as FreeType reads it (root ADR 0193).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RawProperty<'a> {
    /// A string, up to its NUL.
    Atom(&'a [u8]),
    /// Any other value, as a signed 32-bit integer.
    Integer(i32),
}

/// The bytes of `strings` from `offset` to the first NUL, or to the end.
/// FreeType fails for an offset below zero or past the end
/// (`Invalid_Offset`).
fn string_at(strings: &[u8], offset: u32) -> Result<&[u8], PcfError> {
    if offset.cast_signed() < 0 {
        return Err(PcfError);
    }
    let rest = strings
        .get(usize::try_from(offset).map_err(|_| PcfError)?..)
        .ok_or(PcfError)?;
    Ok(rest.split(|b| *b == 0).next().unwrap_or(rest))
}

/// Pass each property of the face to `each`, in file order, as FreeType's
/// `pcf_get_properties` reads them (root ADR 0193): at most the first 256,
/// with the record count and the string size checked against the table
/// size. A repeated name is passed again; FreeType finds the first.
// The record offsets are bounded by the table size (checked below).
#[allow(clippy::arithmetic_side_effects)]
pub(crate) fn properties<'a>(
    data: &'a [u8],
    each: &mut dyn FnMut(&'a [u8], RawProperty<'a>),
) -> Result<(), PcfError> {
    let props = table(data, 1)?;
    let format = u32_at(props, 0, false)?;
    if format & !0x3f != 0 {
        return Err(PcfError);
    }
    let big = format & 4 != 0;
    let count = usize::try_from(u32_at(props, 4, big)?).map_err(|_| PcfError)?;
    if count > props.len() / 9 {
        return Err(PcfError);
    }
    let records_end = 8 + count * 9;
    let strings_len_at = records_end + (4 - count % 4) % 4;
    let strings_len = usize::try_from(u32_at(props, strings_len_at, big)?).map_err(|_| PcfError)?;
    if strings_len > props.len() - count * 9 {
        return Err(PcfError);
    }
    // FreeType reads at most 256 * (65536 + 1) bytes of strings.
    let strings_len = strings_len.min(16_777_472);
    let strings_start = strings_len_at + 4;
    let strings = props
        .get(strings_start..strings_start.checked_add(strings_len).ok_or(PcfError)?)
        .ok_or(PcfError)?;
    for i in 0..count.min(256) {
        let at = 8 + i * 9;
        let name = string_at(strings, u32_at(props, at, big)?)?;
        let value = u32_at(props, at + 5, big)?;
        let value = if *props.get(at + 4).ok_or(PcfError)? != 0 {
            RawProperty::Atom(string_at(strings, value)?)
        } else {
            RawProperty::Integer(value.cast_signed())
        };
        each(name, value);
    }
    Ok(())
}

/// The first integer property named `name`; `None` when there is none or
/// the first is a string.
fn property(data: &[u8], name: &[u8]) -> Result<Option<i32>, PcfError> {
    let mut found = None;
    properties(data, &mut |key, value| {
        if found.is_none() && key == name {
            found = Some(value);
        }
    })?;
    Ok(match found {
        Some(RawProperty::Integer(value)) => Some(value),
        _ => None,
    })
}

/// FreeType's `FT_MulDiv` for the non-negative operands of the strike
/// sizes. After [`strike_ppem`] clamps the properties, `a * b + c / 2` stays
/// below 2^38, so neither operation saturates.
fn mul_div(a: u64, b: u64, c: u64) -> u64 {
    a.saturating_mul(b)
        .saturating_add(c / 2)
        .checked_div(c)
        .unwrap_or(u64::MAX)
}

/// The x and y ppem in 26.6 pixels, computed and clamped as FreeType's
/// `pcf_load_font` does (sofel ADR 0182). A ppem above `u32::MAX` becomes
/// `u32::MAX`; a zero ppem is an error.
fn strike_ppem(data: &[u8]) -> Result<(u32, u32), PcfError> {
    let clamped = |value: Option<i32>| u64::from(value.unwrap_or(0).unsigned_abs().min(0x7fff));
    let point = u64::from(property(data, b"POINT_SIZE")?.unwrap_or(0).unsigned_abs());
    // 0x504C2 is FreeType's `0x7FFF * 72270 / 7200`.
    let size = if point > 0x504c2 {
        0x7fff
    } else {
        mul_div(point, 64 * 7200, 72270)
    };
    let pixel = clamped(property(data, b"PIXEL_SIZE")?).saturating_mul(64);
    let res_x = clamped(property(data, b"RESOLUTION_X")?);
    let res_y = clamped(property(data, b"RESOLUTION_Y")?);
    let y = match (pixel, res_y) {
        (0, 0) => size,
        (0, res_y) => mul_div(size, res_y, 72),
        (pixel, _) => pixel,
    };
    let x = if res_x != 0 && res_y != 0 {
        mul_div(y, res_x, res_y)
    } else {
        y
    };
    if x == 0 || y == 0 {
        return Err(PcfError);
    }
    let fit = |v: u64| u32::try_from(v).unwrap_or(u32::MAX);
    Ok((fit(x), fit(y)))
}

/// Read a PCF face with a single monochrome strike, passing each glyph to
/// `glyph` and each `(code, glyph ID)` of the encoding to `mapping`.
// The arithmetic is bounded by the checks before it: at most 65534 glyphs
// of 5 or 12 bytes of metrics, metrics values of 16 bits added in `i32`,
// a row padding and unit of at most 8 bytes, encoding rows and columns of
// at most 256 with `first <= last`, and glyph indexes below the count.
#[allow(clippy::arithmetic_side_effects)]
pub(crate) fn scan(
    data: &[u8],
    glyph: &mut dyn FnMut(GlyphHead, RawBitmap<'_>),
    mapping: &mut dyn FnMut(u32, u32),
) -> Result<Summary, PcfError> {
    let metrics = table(data, 4)?;
    let mf = u32_at(metrics, 0, false)?;
    let big = mf & 4 != 0;
    let compressed = mf & 0xffffff00 == 0x100;
    if mf & 0xffffff00 != 0 && !compressed {
        return Err(PcfError);
    }
    let count = usize::try_from(if compressed {
        u32::from(u16_at(metrics, 4, big)?)
    } else {
        u32_at(metrics, 4, big)?
    })
    .map_err(|_| PcfError)?;
    if count == 0 || count > 65534 {
        return Err(PcfError);
    }
    let start = if compressed { 6usize } else { 8usize };
    let stride = if compressed { 5usize } else { 12usize };
    metrics
        .get(
            start
                ..start
                    .checked_add(count.checked_mul(stride).ok_or(PcfError)?)
                    .ok_or(PcfError)?,
        )
        .ok_or(PcfError)?;
    let bitmaps = table(data, 8)?;
    let bf = u32_at(bitmaps, 0, false)?;
    if bf & !0x3f != 0 {
        return Err(PcfError);
    }
    let bitmap_big = bf & 4 != 0;
    if usize::try_from(u32_at(bitmaps, 4, bitmap_big)?).map_err(|_| PcfError)? != count {
        return Err(PcfError);
    }
    let offsets_start = 8usize;
    let sizes_start = offsets_start
        .checked_add(count.checked_mul(4).ok_or(PcfError)?)
        .ok_or(PcfError)?;
    let bytes_start = sizes_start.checked_add(16).ok_or(PcfError)?;
    let pad = 1usize << (bf & 3);
    for i in 0..count {
        let at = start + i * stride;
        let values = if compressed {
            let v = metrics.get(at..at + 5).ok_or(PcfError)?;
            [
                i16::from(v[0]) - 128,
                i16::from(v[1]) - 128,
                i16::from(v[2]) - 128,
                i16::from(v[3]) - 128,
                i16::from(v[4]) - 128,
            ]
        } else {
            let mut values = [0i16; 5];
            for (j, value) in values.iter_mut().enumerate() {
                *value = u16_at(metrics, at + j * 2, big)?.cast_signed();
            }
            values
        };
        let width =
            u16::try_from(i32::from(values[1]) - i32::from(values[0])).map_err(|_| PcfError)?;
        let height =
            u16::try_from(i32::from(values[3]) + i32::from(values[4])).map_err(|_| PcfError)?;
        let row_bytes = usize::from(width).div_ceil(8).div_ceil(pad) * pad;
        let len = row_bytes.checked_mul(usize::from(height)).ok_or(PcfError)?;
        let offset = usize::try_from(u32_at(bitmaps, offsets_start + i * 4, bitmap_big)?)
            .map_err(|_| PcfError)?;
        let begin = bytes_start.checked_add(offset).ok_or(PcfError)?;
        let raw = bitmaps
            .get(begin..begin.checked_add(len).ok_or(PcfError)?)
            .ok_or(PcfError)?;
        let unit = if (bf & 4 != 0) != (bf & 8 != 0) {
            let unit = 1usize << ((bf >> 4) & 3);
            if unit > 4 || raw.len() % unit != 0 {
                return Err(PcfError);
            }
            Some(unit)
        } else {
            None
        };
        glyph(
            GlyphHead {
                encoding: None,
                advance: i32::from(values[2]),
                width,
                height,
                left: values[0],
                top: values[3],
            },
            RawBitmap {
                bytes: raw,
                reverse_bits: bf & 8 == 0,
                unit,
                row_bytes,
            },
        );
    }
    let enc = table(data, 32)?;
    let ef = u32_at(enc, 0, false)?;
    if ef & !0x3f != 0 {
        return Err(PcfError);
    }
    let ebig = ef & 4 != 0;
    let first_col = u16_at(enc, 4, ebig)?;
    let last_col = u16_at(enc, 6, ebig)?;
    let first_row = u16_at(enc, 8, ebig)?;
    let last_row = u16_at(enc, 10, ebig)?;
    let default = u16_at(enc, 12, ebig)?;
    if first_col > last_col || last_col > 255 || first_row > last_row || last_row > 255 {
        return Err(PcfError);
    }
    let cols = usize::from(last_col - first_col + 1);
    let rows = usize::from(last_row - first_row + 1);
    let n = cols.checked_mul(rows).ok_or(PcfError)?;
    enc.get(
        14..14usize
            .checked_add(n.checked_mul(2).ok_or(PcfError)?)
            .ok_or(PcfError)?,
    )
    .ok_or(PcfError)?;
    for i in 0..n {
        let index = u16_at(enc, 14 + i * 2, ebig)?;
        if index == 0xffff {
            continue;
        }
        if usize::from(index) >= count {
            return Err(PcfError);
        }
        let code = ((u32::from(first_row) + u32::try_from(i / cols).map_err(|_| PcfError)?) << 8)
            | (u32::from(first_col) + u32::try_from(i % cols).map_err(|_| PcfError)?);
        mapping(code, u32::from(index) + 1);
    }
    let (x, y) = strike_ppem(data)?;
    Ok(Summary {
        default_code: u32::from(default),
        x_ppem_26_6: x,
        y_ppem_26_6: y,
    })
}

/// Validate a PCF face: its table directory, metrics, bitmaps, encoding
/// and size properties. The offset is that of a damaged directory field,
/// or the start of the file for a problem inside a table.
pub fn validate(data: &[u8], report: &mut dyn FnMut(Problem)) {
    if scan(data, &mut |_, _| {}, &mut |_, _| {}).is_err() {
        report(Problem {
            face: None,
            offset: directory_error_offset(data),
            reason: "invalid PCF font",
        });
    }
}
