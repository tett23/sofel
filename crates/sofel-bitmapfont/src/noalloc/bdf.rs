use core::fmt;

use crate::noalloc::{Event, GlyphHead, Problem};

/// A malformed or unsupported BDF face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BdfError;

impl fmt::Display for BdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid BDF font")
    }
}

impl core::error::Error for BdfError {}

/// The face values found by [`scan`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Summary {
    pub(crate) x_ppem_26_6: u32,
    pub(crate) y_ppem_26_6: u32,
    pub(crate) bits_per_pixel: u8,
    pub(crate) default_char: Option<u32>,
}

/// Read a BDF face, passing each glyph's pixel bytes to `byte` and then
/// the glyph to `glyph`, and each property line, as FreeType splits the
/// lines of the properties, to `property`. Fails with the first byte of
/// the failing line, or the end of the data.
pub(crate) fn scan<'a>(
    data: &'a [u8],
    event: &mut dyn FnMut(Event),
    property: &mut dyn FnMut(&'a str),
) -> Result<Summary, usize> {
    let text = core::str::from_utf8(data).map_err(|error| error.valid_up_to())?;
    let mut next_offset = 0usize;
    let mut offset = 0usize;
    let mut remaining = text;
    let lines = core::iter::from_fn(|| {
        offset = next_offset;
        if remaining.is_empty() {
            return None;
        }
        let end = remaining.find(['\r', '\n']).unwrap_or(remaining.len());
        let (line, suffix) = remaining.split_at(end);
        let separator = if suffix.starts_with("\r\n") || suffix.starts_with("\n\r") {
            2
        } else {
            usize::from(!suffix.is_empty())
        };
        remaining = suffix.get(separator..)?;
        next_offset = text.len().saturating_sub(remaining.len());
        Some(line.trim_end())
    });
    scan_lines(lines, data.len(), event, property).map_err(|_| offset)
}

fn scan_lines<'a>(
    mut lines: impl Iterator<Item = &'a str>,
    input_len: usize,
    event: &mut dyn FnMut(Event),
    property: &mut dyn FnMut(&'a str),
) -> Result<Summary, BdfError> {
    let first = lines.next().ok_or(BdfError)?;
    if !first.starts_with("STARTFONT ") {
        return Err(BdfError);
    }
    let mut size = None;
    let mut font_name = false;
    let mut font_box = false;
    let mut declared = None;
    let mut glyphs = 0usize;
    let mut default_char = None;
    let mut point_size = None;
    let mut pixel_size = 0;
    let mut resolution_x = None;
    let mut resolution_y = None;
    let mut ended = false;
    let mut in_properties = false;
    while let Some(line) = lines.next() {
        if line == "ENDFONT" {
            if in_properties {
                return Err(BdfError);
            }
            ended = true;
            break;
        }
        if in_properties {
            if line.starts_with("STARTPROPERTIES ") || line.starts_with("STARTCHAR ") {
                return Err(BdfError);
            }
            // FreeType ends a line at any control character, and skips
            // empty lines and lines that start with `#` (root ADR 0193).
            for part in line
                .split(|c: char| c < ' ')
                .filter(|part| !part.is_empty() && !part.starts_with('#'))
            {
                if !in_properties {
                    break;
                }
                if part.starts_with("ENDPROPERTIES") {
                    in_properties = false;
                    continue;
                }
                if part.starts_with("COMMENT") || part.starts_with("_XFREE86_GLYPH_RANGES") {
                    continue;
                }
                property(part);
                if let Some((key, value)) = part.split_once(' ') {
                    match key {
                        "POINT_SIZE" => {
                            point_size = Some(number(Some(value.trim()))?.unsigned_abs());
                        }
                        "PIXEL_SIZE" => {
                            pixel_size = number(Some(value.trim()))?.unsigned_abs().min(32767);
                        }
                        "RESOLUTION_X" => {
                            resolution_x = Some(number(Some(value.trim()))?.unsigned_abs());
                        }
                        "RESOLUTION_Y" => {
                            resolution_y = Some(number(Some(value.trim()))?.unsigned_abs());
                        }
                        "DEFAULT_CHAR" => {
                            default_char = u32::try_from(number(Some(value.trim()))?).ok();
                        }
                        _ => {}
                    }
                }
            }
            continue;
        }
        if line.starts_with("FONT ") {
            font_name = true;
        } else if let Some(fields) = line.strip_prefix("FONTBOUNDINGBOX ") {
            let mut parts = fields.split_ascii_whitespace();
            let width = number(parts.next())?;
            let height = number(parts.next())?;
            let _left = number(parts.next())?;
            let _bottom = number(parts.next())?;
            if width < 0 || height < 0 || parts.next().is_some() {
                return Err(BdfError);
            }
            font_box = true;
        } else if line.starts_with("STARTPROPERTIES ") {
            in_properties = true;
        } else if line == "ENDPROPERTIES" {
            return Err(BdfError);
        } else if let Some(fields) = line.strip_prefix("SIZE ") {
            let mut parts = fields.split_ascii_whitespace();
            let points = number(parts.next())?;
            let x_res = number(parts.next())?;
            let y_res = number(parts.next())?;
            let requested_bits = parts.next().map_or(Ok(1), |field| number(Some(field)))?;
            if points <= 0
                || x_res <= 0
                || y_res <= 0
                || requested_bits <= 0
                || parts.next().is_some()
            {
                return Err(BdfError);
            }
            let bits = if requested_bits > 4 {
                8
            } else if requested_bits > 2 {
                4
            } else if requested_bits > 1 {
                2
            } else {
                1
            };
            size = Some((
                u32::try_from(points).map_err(|_| BdfError)?,
                u32::try_from(x_res).map_err(|_| BdfError)?,
                u32::try_from(y_res).map_err(|_| BdfError)?,
                bits,
            ));
        } else if let Some(field) = line.strip_prefix("CHARS ") {
            let n = number(Some(field))?;
            declared = Some(usize::try_from(n).map_err(|_| BdfError)?);
        } else if let Some(field) = line.strip_prefix("DEFAULT_CHAR ") {
            default_char = u32::try_from(number(Some(field))?).ok();
        } else if line.starts_with("STARTCHAR ") {
            if declared.is_none_or(|n| glyphs >= n) {
                return Err(BdfError);
            }
            let head = parse_glyph(&mut lines, input_len, size.ok_or(BdfError)?.3, event)?;
            event(Event::Glyph(head));
            glyphs = glyphs.saturating_add(1);
        }
    }
    let (points, x_res, y_res, bits_per_pixel) = size.ok_or(BdfError)?;
    if !ended || !font_name || !font_box || declared != Some(glyphs) || glyphs == 0 {
        return Err(BdfError);
    }
    let mul_div = |a: u32, b: u32, divisor: u32| {
        let rounded = u64::from(a)
            .saturating_mul(u64::from(b))
            .saturating_add(u64::from(divisor / 2));
        u32::try_from(rounded.checked_div(u64::from(divisor)).ok_or(BdfError)?)
            .map_err(|_| BdfError)
    };
    let size = match point_size {
        Some(n) if n <= 0x504c2 => mul_div(n, 64 * 7200, 72270)?,
        None if points <= 32767 => points << 6,
        _ => 32767,
    };
    let x_res = resolution_x.unwrap_or(x_res).min(32767);
    let y_res = resolution_y.unwrap_or(y_res).min(32767);
    let y_ppem = match (pixel_size, y_res) {
        (0, 0) => size,
        (0, res) => mul_div(size, res, 72)?,
        (pixels, _) => pixels << 6,
    };
    let x_ppem = if x_res == 0 || y_res == 0 {
        y_ppem
    } else {
        mul_div(y_ppem, x_res, y_res)?
    };
    Ok(Summary {
        x_ppem_26_6: x_ppem,
        y_ppem_26_6: y_ppem,
        bits_per_pixel,
        default_char,
    })
}

/// Validate a BDF face: its header, properties, glyph count, and every
/// glyph's values and hexadecimal rows.
pub fn validate(data: &[u8], report: &mut dyn FnMut(Problem)) {
    if let Err(offset) = scan(data, &mut |_| {}, &mut |_| {}) {
        report(Problem {
            face: None,
            offset,
            reason: "invalid BDF font",
        });
    }
}

/// A BDF property value as FreeType reads it from a line (root ADR 0193).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RawProperty<'a> {
    /// The value with its spaces and quotes taken off; empty for none.
    Atom(&'a str),
    /// A decimal integer, cut to 32 bits.
    Integer(i32),
    /// A decimal integer without sign, cut to 32 bits.
    Cardinal(u32),
}

/// FreeType's built-in properties of type INTEGER (`bdflib.c`).
const INTEGERS: &[&str] = &[
    "AVERAGE_WIDTH",
    "AVG_CAPITAL_WIDTH",
    "AVG_LOWERCASE_WIDTH",
    "CAP_HEIGHT",
    "END_SPACE",
    "FIGURE_WIDTH",
    "FONT_ASCENT",
    "FONT_DESCENT",
    "ITALIC_ANGLE",
    "MAX_SPACE",
    "MIN_SPACE",
    "NORM_SPACE",
    "PIXEL_SIZE",
    "POINT_SIZE",
    "QUAD_WIDTH",
    "RAW_ASCENT",
    "RAW_AVERAGE_WIDTH",
    "RAW_AVG_CAPITAL_WIDTH",
    "RAW_AVG_LOWERCASE_WIDTH",
    "RAW_CAP_HEIGHT",
    "RAW_DESCENT",
    "RAW_END_SPACE",
    "RAW_FIGURE_WIDTH",
    "RAW_MAX_SPACE",
    "RAW_MIN_SPACE",
    "RAW_NORM_SPACE",
    "RAW_PIXEL_SIZE",
    "RAW_POINT_SIZE",
    "RAW_PIXELSIZE",
    "RAW_POINTSIZE",
    "RAW_QUAD_WIDTH",
    "RAW_SMALL_CAP_SIZE",
    "RAW_STRIKEOUT_ASCENT",
    "RAW_STRIKEOUT_DESCENT",
    "RAW_SUBSCRIPT_SIZE",
    "RAW_SUBSCRIPT_X",
    "RAW_SUBSCRIPT_Y",
    "RAW_SUPERSCRIPT_SIZE",
    "RAW_SUPERSCRIPT_X",
    "RAW_SUPERSCRIPT_Y",
    "RAW_UNDERLINE_POSITION",
    "RAW_UNDERLINE_THICKNESS",
    "RAW_X_HEIGHT",
    "RESOLUTION",
    "SMALL_CAP_SIZE",
    "STRIKEOUT_ASCENT",
    "STRIKEOUT_DESCENT",
    "SUBSCRIPT_SIZE",
    "SUBSCRIPT_X",
    "SUBSCRIPT_Y",
    "SUPERSCRIPT_SIZE",
    "SUPERSCRIPT_X",
    "SUPERSCRIPT_Y",
    "UNDERLINE_POSITION",
    "UNDERLINE_THICKNESS",
    "X_HEIGHT",
    "_MULE_BASELINE_OFFSET",
    "_MULE_RELATIVE_COMPOSE",
];

/// FreeType's built-in properties of type CARDINAL (`bdflib.c`).
const CARDINALS: &[&str] = &[
    "DEFAULT_CHAR",
    "DESTINATION",
    "RELATIVE_SETWIDTH",
    "RELATIVE_WEIGHT",
    "RESOLUTION_X",
    "RESOLUTION_Y",
    "WEIGHT",
];

/// The name and value of one property line, as FreeType's
/// `bdf_parse_properties_` reads it (root ADR 0193). The name ends at the
/// first space. A built-in INTEGER or CARDINAL name reads a decimal
/// number; any other name is an atom, whose value loses the separating
/// spaces, one leading `"`, the trailing spaces and then one trailing `"`.
pub(crate) fn property_line(line: &str) -> (&str, RawProperty<'_>) {
    let (name, rest) = line.split_at(line.find(' ').unwrap_or(line.len()));
    let digits = rest.trim_start_matches(' ');
    if INTEGERS.contains(&name) {
        return (name, RawProperty::Integer(signed_decimal(digits)));
    }
    if CARDINALS.contains(&name) {
        return (name, RawProperty::Cardinal(unsigned_decimal(digits)));
    }
    let value = rest.get(1..).unwrap_or_default().trim_start_matches(' ');
    let value = value
        .strip_prefix('"')
        .unwrap_or(value)
        .trim_end_matches(' ');
    (
        name,
        RawProperty::Atom(value.strip_suffix('"').unwrap_or(value)),
    )
}

/// The leading decimal digits of `text`, as FreeType's `bdf_atoul_` and
/// `bdf_atol_` read them: the value becomes `max` once one more digit
/// could overflow it.
fn decimal(text: &str, max: u64) -> u64 {
    let limit = max.saturating_sub(9) / 10;
    text.bytes()
        .take_while(u8::is_ascii_digit)
        .try_fold(0u64, |value, digit| {
            if value < limit {
                value
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(u64::from(digit.wrapping_sub(b'0'))))
                    .ok_or(max)
            } else {
                Err(max)
            }
        })
        .unwrap_or_else(|max| max)
}

/// The low 32 bits, as a C cast to a 32-bit type keeps them.
fn low_32(value: u64) -> u32 {
    u32::try_from(value & u64::from(u32::MAX)).unwrap_or_default()
}

/// FreeType's `bdf_atoul_` cut to 32 bits, as `FT_Get_BDF_Property` cuts
/// a CARDINAL.
fn unsigned_decimal(text: &str) -> u32 {
    low_32(decimal(text, u64::MAX))
}

/// FreeType's `bdf_atol_` (an optional `-` and decimal digits, at most
/// `i64::MAX` in size) cut to 32 bits, as `FT_Get_BDF_Property` cuts an
/// INTEGER.
fn signed_decimal(text: &str) -> i32 {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let magnitude = decimal(digits, i64::MAX.unsigned_abs());
    let value = if negative {
        0u64.wrapping_sub(magnitude)
    } else {
        magnitude
    };
    low_32(value).cast_signed()
}

fn number(field: Option<&str>) -> Result<i32, BdfError> {
    field.ok_or(BdfError)?.parse().map_err(|_| BdfError)
}

fn parse_glyph<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
    input_len: usize,
    bits: u8,
    event: &mut dyn FnMut(Event),
) -> Result<GlyphHead, BdfError> {
    let mut encoding = None;
    let mut advance = None;
    let mut box_data = None;
    while let Some(line) = lines.next() {
        if let Some(field) = line.strip_prefix("ENCODING ") {
            let mut fields = field.split_ascii_whitespace();
            let primary = number(fields.next())?;
            let value = if primary < 0 {
                fields
                    .next()
                    .map(|field| number(Some(field)))
                    .transpose()?
                    .unwrap_or(-1)
            } else {
                primary
            };
            encoding = Some(u32::try_from(value).ok().filter(|code| *code < 0x110000));
        } else if let Some(field) = line.strip_prefix("DWIDTH ") {
            advance = Some(number(field.split_ascii_whitespace().next())?);
        } else if let Some(field) = line.strip_prefix("BBX ") {
            let mut p = field.split_ascii_whitespace();
            let width = u16::try_from(number(p.next())?).map_err(|_| BdfError)?;
            let height = u16::try_from(number(p.next())?).map_err(|_| BdfError)?;
            let left = i16::try_from(number(p.next())?).map_err(|_| BdfError)?;
            let bottom = i16::try_from(number(p.next())?).map_err(|_| BdfError)?;
            let top = i16::try_from(
                i32::from(bottom)
                    .checked_add(i32::from(height))
                    .ok_or(BdfError)?,
            )
            .map_err(|_| BdfError)?;
            box_data = Some((width, height, left, top));
        } else if line == "BITMAP" {
            let (width, height, left, top) = box_data.ok_or(BdfError)?;
            let pitch = usize::from(width)
                .checked_mul(usize::from(bits))
                .and_then(|n| n.checked_add(7))
                .ok_or(BdfError)?
                / 8;
            let len = pitch.checked_mul(usize::from(height)).ok_or(BdfError)?;
            if len > input_len / 2 {
                return Err(BdfError);
            }
            for _ in 0..height {
                let row = lines.next().ok_or(BdfError)?;
                if row.len() != pitch.checked_mul(2).ok_or(BdfError)? {
                    return Err(BdfError);
                }
                for &[high, low] in row.as_bytes().as_chunks::<2>().0 {
                    let hi = hex(high).ok_or(BdfError)?;
                    let lo = hex(low).ok_or(BdfError)?;
                    event(Event::Pixel((hi << 4) | lo));
                }
            }
            if lines.next() != Some("ENDCHAR") {
                return Err(BdfError);
            }
            return Ok(GlyphHead {
                encoding: encoding.ok_or(BdfError)?,
                advance: advance.ok_or(BdfError)?,
                width,
                height,
                left,
                top,
            });
        }
    }
    Err(BdfError)
}

fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c.wrapping_sub(b'0')),
        b'a'..=b'f' => Some(c.wrapping_sub(b'a').wrapping_add(10)),
        b'A'..=b'F' => Some(c.wrapping_sub(b'A').wrapping_add(10)),
        _ => None,
    }
}
