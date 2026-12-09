use core::fmt;

use crate::noalloc::Problem;
use crate::noalloc::text::offset_in;

/// Invalid or incomplete Adobe Font Metrics data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AfmError;

impl fmt::Display for AfmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid AFM metrics")
    }
}

impl core::error::Error for AfmError {}

/// One kerning pair, borrowing the glyph names from the input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pair<'a> {
    pub(crate) left: &'a [u8],
    pub(crate) right: &'a [u8],
    pub(crate) x: i32,
    pub(crate) y: i32,
}

/// One line of a `TrackKern` section, as FreeType's `afm_parse_track_kern`
/// keeps it (root ADR 0193). The sizes are in points and the sizes and
/// amounts are 16.16 fixed-point numbers, which FreeType keeps in a
/// `long`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackKern {
    /// The degree of tightness.
    pub degree: i32,
    /// The smallest point size of the line.
    pub min_point_size: i64,
    /// The amount at and below the smallest size.
    pub min_kern: i64,
    /// The largest point size of the line.
    pub max_point_size: i64,
    /// The amount at and above the largest size.
    pub max_kern: i64,
}

/// The keys of FreeType's AFM parser (`afmparse.c`), in its order.
const KEYS: [&[u8]; 74] = [
    b"Ascender",
    b"AxisLabel",
    b"AxisType",
    b"B",
    b"BlendAxisTypes",
    b"BlendDesignMap",
    b"BlendDesignPositions",
    b"C",
    b"CC",
    b"CH",
    b"CapHeight",
    b"CharWidth",
    b"CharacterSet",
    b"Characters",
    b"Descender",
    b"EncodingScheme",
    b"EndAxis",
    b"EndCharMetrics",
    b"EndComposites",
    b"EndDirection",
    b"EndFontMetrics",
    b"EndKernData",
    b"EndKernPairs",
    b"EndTrackKern",
    b"EscChar",
    b"FamilyName",
    b"FontBBox",
    b"FontName",
    b"FullName",
    b"IsBaseFont",
    b"IsCIDFont",
    b"IsFixedPitch",
    b"IsFixedV",
    b"ItalicAngle",
    b"KP",
    b"KPH",
    b"KPX",
    b"KPY",
    b"L",
    b"MappingScheme",
    b"MetricsSets",
    b"N",
    b"Notice",
    b"PCC",
    b"StartAxis",
    b"StartCharMetrics",
    b"StartComposites",
    b"StartDirection",
    b"StartFontMetrics",
    b"StartKernData",
    b"StartKernPairs",
    b"StartKernPairs0",
    b"StartKernPairs1",
    b"StartTrackKern",
    b"StdHW",
    b"StdVW",
    b"TrackKern",
    b"UnderlinePosition",
    b"UnderlineThickness",
    b"VV",
    b"VVector",
    b"Version",
    b"W",
    b"W0",
    b"W0X",
    b"W0Y",
    b"W1",
    b"W1X",
    b"W1Y",
    b"WX",
    b"WY",
    b"Weight",
    b"WeightVector",
    b"XHeight",
];

/// FreeType's `afm_tokenize`: from the first key with the same first
/// byte, the first key of that run that starts with `word`.
fn tokenize(word: &[u8]) -> Option<&'static [u8]> {
    let first = *word.first()?;
    KEYS.iter()
        .skip_while(|key| key.first() != Some(&first))
        .take_while(|key| key.first() == Some(&first))
        .find(|key| key.starts_with(word))
        .copied()
}

/// Where the scan is with respect to the `StartKernData` section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KernData {
    Before,
    Inside,
    After,
}

/// The state of an open `TrackKern` section: the declared count and the
/// lines seen.
#[derive(Clone, Copy, Debug)]
struct Tracks {
    declared: usize,
    seen: usize,
}

/// The words of a line up to its first `;`, as FreeType reads the values
/// of one column.
fn column(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    line.split(|byte| *byte == b';')
        .next()
        .unwrap_or_default()
        .split(|byte| *byte == b' ' || *byte == b'\t')
        .filter(|word| !word.is_empty())
}

/// Read an AFM file with checked pair counts and a required end marker,
/// passing each kerning pair to `pair` and each track kerning line to
/// `track`. Fails with the offset of the line in error, or the end of the
/// data when a marker is missing.
pub(crate) fn scan<'a>(
    data: &'a [u8],
    pair: &mut dyn FnMut(Pair<'a>),
    track: &mut dyn FnMut(TrackKern),
) -> Result<(), usize> {
    let mut lines = data.split(|byte| *byte == b'\n' || *byte == b'\r');
    let first = lines.next().ok_or(0usize)?;
    if !first.starts_with(b"StartFontMetrics ") {
        return Err(0);
    }
    let mut remaining = None;
    // FreeType reads track kerning only inside the first `StartKernData`
    // section, and stops reading at its end (root ADR 0193).
    let mut kern_data = KernData::Before;
    let mut tracks: Option<Tracks> = None;
    let mut had_tracks = false;
    for line in lines {
        let at = offset_in(data, line);
        let mut words = line
            .split(|byte| *byte == b' ' || *byte == b'\t')
            .filter(|word| !word.is_empty());
        let Some(key) = words.next() else { continue };
        if let Some(open) = tracks.as_mut() {
            // Inside a `TrackKern` section FreeType reads every key with
            // `afm_tokenize` and fails for a known key it does not expect.
            let mut values = column(line);
            let Some(word) = values.next() else { continue };
            match tokenize(word) {
                Some(b"TrackKern") => {
                    if open.seen >= open.declared {
                        return Err(at);
                    }
                    open.seen = open.seen.saturating_add(1);
                    let mut next = || values.next().ok_or(at);
                    let degree = next()?;
                    let sizes = [next()?, next()?, next()?, next()?].map(ps_fixed);
                    let [min_point_size, min_kern, max_point_size, max_kern] = sizes;
                    track(TrackKern {
                        degree: i32::try_from(ps_int(degree).0).map_err(|_| at)?,
                        min_point_size,
                        min_kern,
                        max_point_size,
                        max_kern,
                    });
                }
                Some(b"EndTrackKern" | b"EndKernData" | b"EndFontMetrics") => tracks = None,
                None => {}
                Some(_) => return Err(at),
            }
            continue;
        }
        match key {
            b"StartKernData" if kern_data == KernData::Before => kern_data = KernData::Inside,
            b"EndKernData" if kern_data == KernData::Inside => kern_data = KernData::After,
            b"StartTrackKern" if kern_data == KernData::Inside => {
                if had_tracks || remaining.is_some() {
                    return Err(at);
                }
                let word = column(line).nth(1).ok_or(at)?;
                let declared = usize::try_from(ps_int(word).0).map_err(|_| at)?;
                // FreeType needs at least 20 bytes after the count for each
                // line (`afm_parse_track_kern`).
                let cursor = offset_in(data, word)
                    .saturating_add(word.len())
                    .saturating_add(1)
                    .min(data.len());
                if data.len().saturating_sub(cursor) / 20 < declared {
                    return Err(at);
                }
                had_tracks = true;
                tracks = Some(Tracks { declared, seen: 0 });
            }
            b"StartKernPairs" | b"StartKernPairs0" | b"StartKernPairs1" => {
                if remaining.is_some() {
                    return Err(at);
                }
                let count = decimal(words.next().ok_or(at)?).map_err(|_| at)?;
                if count > data.len() / 10 {
                    return Err(at);
                }
                remaining = Some(count);
            }
            b"KP" | b"KPX" | b"KPY" => {
                let left = words.next().ok_or(at)?;
                let right = words.next().ok_or(at)?;
                let first = signed_decimal(words.next().ok_or(at)?).map_err(|_| at)?;
                let (x, y) = if key == b"KPY" {
                    (0, first)
                } else if key == b"KP" {
                    (
                        first,
                        signed_decimal(words.next().ok_or(at)?).map_err(|_| at)?,
                    )
                } else {
                    (first, 0)
                };
                if words.next().is_some() || left.is_empty() || right.is_empty() {
                    return Err(at);
                }
                let count = remaining.as_mut().ok_or(at)?;
                *count = count.checked_sub(1).ok_or(at)?;
                pair(Pair { left, right, x, y });
            }
            b"EndKernPairs" => {
                if remaining.take() != Some(0) {
                    return Err(at);
                }
            }
            b"EndFontMetrics" => {
                if remaining.is_some() {
                    return Err(at);
                }
                return Ok(());
            }
            _ => {}
        }
    }
    Err(data.len())
}

/// Validate AFM kerning data: the header, the pair lines and their counts,
/// the track kerning lines and their count, and the end marker.
pub fn validate(data: &[u8], report: &mut dyn FnMut(Problem)) {
    if let Err(offset) = scan(data, &mut |_| {}, &mut |_| {}) {
        report(Problem {
            offset,
            reason: "invalid AFM metrics",
        });
    }
}

fn decimal(data: &[u8]) -> Result<usize, AfmError> {
    if data.is_empty() {
        return Err(AfmError);
    }
    data.iter().try_fold(0usize, |value, byte| {
        if !byte.is_ascii_digit() {
            return Err(AfmError);
        }
        value
            .checked_mul(10)
            .and_then(|v| v.checked_add(usize::from(byte.checked_sub(b'0')?)))
            .ok_or(AfmError)
    })
}

fn signed_decimal(data: &[u8]) -> Result<i32, AfmError> {
    let (negative, digits) = if let Some(rest) = data.strip_prefix(b"-") {
        (true, rest)
    } else {
        (false, data)
    };
    let value = decimal(digits)?;
    let signed = i64::try_from(value).map_err(|_| AfmError)?;
    let signed = if negative {
        signed.checked_neg().ok_or(AfmError)?
    } else {
        signed
    };
    i32::try_from(signed).map_err(|_| AfmError)
}

/// Whether FreeType's PostScript number readers stop at `byte`
/// (`IS_PS_SPACE`, or a byte of 0x80 and above).
fn ends_number(byte: u8) -> bool {
    matches!(byte, b' ' | b'\r' | b'\n' | b'\t' | b'\x0c' | 0) || byte >= 0x80
}

/// The value of a digit in bases up to 36 (`ft_char_table`).
fn digit_value(byte: u8) -> Option<i64> {
    let value = match byte {
        b'0'..=b'9' => byte.wrapping_sub(b'0'),
        b'a'..=b'z' => byte.wrapping_sub(b'a').wrapping_add(10),
        b'A'..=b'Z' => byte.wrapping_sub(b'A').wrapping_add(10),
        _ => return None,
    };
    Some(i64::from(value))
}

/// FreeType's `PS_Conv_Strtol`: the value and the bytes read. A value
/// past `0x7FFFFFFF` becomes `0x7FFFFFFF` with its sign.
fn ps_strtol(text: &[u8], base: i64) -> (i64, usize) {
    if text.is_empty() || !(2..=36).contains(&base) {
        return (0, 0);
    }
    let (negative, start) = match text.first() {
        Some(b'-') => (true, 1),
        Some(b'+') => (false, 1),
        _ => (false, 0),
    };
    if start == 1 && matches!(text.get(1), None | Some(b'-' | b'+')) {
        return (0, 0);
    }
    let limit = 0x7FFF_FFFF_i64.checked_div(base).unwrap_or_default();
    let last = 0x7FFF_FFFF_i64.checked_rem(base).unwrap_or_default();
    let digits = text
        .get(start..)
        .unwrap_or_default()
        .iter()
        .take_while(|byte| !ends_number(**byte))
        .map_while(|byte| digit_value(*byte).filter(|digit| *digit < base));
    let (value, overflow, count) =
        digits.fold((0i64, false, 0usize), |(value, overflow, count), digit| {
            let count = count.saturating_add(1);
            if value > limit || (value == limit && digit > last) {
                (value, true, count)
            } else {
                (
                    value.saturating_mul(base).saturating_add(digit),
                    overflow,
                    count,
                )
            }
        });
    let value = if overflow { 0x7FFF_FFFF } else { value };
    (
        if negative {
            value.wrapping_neg()
        } else {
            value
        },
        start.saturating_add(count),
    )
}

/// FreeType's `PS_Conv_ToInt`: a decimal number, or `BASE#DIGITS`; the
/// value and the bytes read.
fn ps_int(text: &[u8]) -> (i64, usize) {
    let (value, read) = ps_strtol(text, 10);
    if read == 0 {
        return (0, 0);
    }
    if text.get(read) == Some(&b'#') {
        let after = read.saturating_add(1);
        let (value, more) = ps_strtol(text.get(after..).unwrap_or_default(), value);
        if more == 0 {
            return (0, 0);
        }
        return (value, after.saturating_add(more));
    }
    (value, read)
}

/// FreeType's `FT_DivFix` of two positive numbers.
fn div_fix(a: i64, b: i64) -> i64 {
    a.saturating_mul(0x1_0000)
        .saturating_add(b / 2)
        .checked_div(b)
        .unwrap_or(0x7FFF_FFFF)
}

/// FreeType's `PS_Conv_ToFixed` with no power of ten: a PostScript real
/// number as a 16.16 fixed-point number (root ADR 0193).
fn ps_fixed(text: &[u8]) -> i64 {
    const BIG: i64 = 0xCCC_CCCC;
    let (negative, mut at) = match text.first() {
        None => return 0,
        Some(b'-') => (true, 1usize),
        Some(b'+') => (false, 1usize),
        Some(_) => (false, 0usize),
    };
    if at == 1 && matches!(text.get(1), None | Some(b'-' | b'+')) {
        return 0;
    }
    let rest = |at: usize| text.get(at..).unwrap_or_default();
    let mut integral = 0i64;
    let mut overflow = false;
    if text.get(at) != Some(&b'.') {
        let (value, read) = ps_int(rest(at));
        if read == 0 {
            return 0;
        }
        at = at.saturating_add(read);
        if value > 0x7FFF {
            overflow = true;
        } else {
            // FreeType shifts the value as an `FT_UInt32`.
            let low = u32::try_from(value & 0xFFFF_FFFF).unwrap_or_default();
            integral = i64::from(low.wrapping_shl(16));
        }
    }
    let mut decimal = 0i64;
    let mut divider = 1i64;
    if text.get(at) == Some(&b'.') {
        at = at.saturating_add(1);
        let digits = rest(at)
            .iter()
            .take_while(|byte| !ends_number(**byte))
            .map_while(|byte| digit_value(*byte).filter(|digit| *digit < 10));
        for digit in digits {
            at = at.saturating_add(1);
            if divider < BIG && decimal < BIG {
                decimal = decimal.saturating_mul(10).saturating_add(digit);
                divider = divider.saturating_mul(10);
            }
        }
    }
    let mut power = 0i64;
    let mut underflow = false;
    if at.saturating_add(1) < text.len() && matches!(text.get(at), Some(b'e' | b'E')) {
        let (exponent, read) = ps_int(rest(at.saturating_add(1)));
        if read == 0 {
            return 0;
        }
        if exponent > 1000 {
            overflow = true;
        } else if exponent < -1000 {
            underflow = true;
        } else {
            power = exponent;
        }
    }
    if integral == 0 && decimal == 0 {
        return 0;
    }
    let signed = |value: i64| {
        if negative {
            value.wrapping_neg()
        } else {
            value
        }
    };
    if overflow {
        return signed(0x7FFF_FFFF);
    }
    if underflow {
        return 0;
    }
    while power > 0 {
        if integral >= BIG {
            return signed(0x7FFF_FFFF);
        }
        integral = integral.saturating_mul(10);
        if decimal >= BIG {
            if divider == 1 {
                return signed(0x7FFF_FFFF);
            }
            divider /= 10;
        } else {
            decimal = decimal.saturating_mul(10);
        }
        power = power.saturating_sub(1);
    }
    while power < 0 {
        integral /= 10;
        if divider < BIG {
            divider = divider.saturating_mul(10);
        } else {
            decimal /= 10;
        }
        if integral == 0 && decimal == 0 {
            return 0;
        }
        power = power.saturating_add(1);
    }
    if decimal != 0 {
        integral = integral.saturating_add(div_fix(decimal, divider));
    }
    signed(integral)
}
