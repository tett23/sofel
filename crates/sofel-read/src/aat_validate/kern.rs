//! The `kern` table of Apple and Microsoft: version 0 with 16-bit
//! subtable headers, version 1 (Apple) with 32-bit ones, and subtable
//! formats 0 to 3.
//!
//! Three mistakes of gxvalid are not copied: it reads the state table of
//! a format 1 subtable from the start of the subtable instead of after
//! its header, it rejects every format 1 entry without a kerning value,
//! and it keeps only the low byte of the class offsets of format 2. Its
//! first format 0 pair also must not be glyphs 0 and 0; sofel does not
//! require that.

use super::lookup;
use super::state::{self, Spec};
use super::{AatFace, Range, Sink, overlaps};
use crate::{Diagnostic, Kind, Tag, be};

fn invalid(sink: &mut Sink<'_>, at: usize, found: u32) {
    sink.emit(at, Kind::AatInvalidValue { found });
}

#[derive(Clone, Copy, PartialEq)]
enum Dialect {
    Apple,
    Microsoft,
    Unknown,
}

/// The `kern` table.
pub fn kern(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"kern"), data.len(), report);
    subtables(data, face, &mut sink);
}

fn subtables(data: &[u8], face: &AatFace<'_>, sink: &mut Sink<'_>) -> Option<()> {
    let end = data.len();
    if !sink.fits(0, 2, end) {
        return None;
    }
    let version = be::u16_at(data, 0)?;
    let (new, count, mut p) = match version {
        0 => {
            if !sink.fits(2, 2, end) {
                return None;
            }
            (false, u32::from(be::u16_at(data, 2)?), 4usize)
        }
        1 => {
            if !sink.fits(2, 6, end) {
                return None;
            }
            if be::u16_at(data, 2)? != 0 {
                sink.emit(
                    0,
                    Kind::UnknownVersion {
                        found: be::u32_at(data, 0)?,
                    },
                );
                return None;
            }
            (true, be::u32_at(data, 4)?, 8usize)
        }
        _ => {
            sink.emit(
                0,
                Kind::UnknownVersion {
                    found: u32::from(version),
                },
            );
            return None;
        }
    };
    for _ in 0..count {
        if !sink.spend(1, p) {
            return None;
        }
        let errors = sink.errors();
        let length = subtable(data, p, new, face, sink)?;
        if sink.errors() != errors {
            return None;
        }
        p = p.checked_add(be::to_usize(length))?;
    }
    Some(())
}

/// The dialect and format of a subtable from its coverage.
fn dialect(coverage: u16, new: bool) -> (Dialect, u16) {
    if new {
        return if coverage & 0x1FFC == 0 {
            (Dialect::Apple, coverage & 3)
        } else {
            (Dialect::Unknown, 0)
        };
    }
    // A classic Apple coverage has one of its high bits set and is not of
    // format 1.
    let apple = coverage & 0xFD00 != 0 && coverage & 0x02FC == 0 && coverage & 3 != 1;
    if apple {
        (Dialect::Apple, coverage & 3)
    } else if coverage & 0xFDF0 == 0 {
        (Dialect::Microsoft, (coverage >> 8) & 3)
    } else {
        (Dialect::Unknown, 0)
    }
}

/// One subtable; returns its length.
fn subtable(
    data: &[u8],
    at: usize,
    new: bool,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<u32> {
    let end = data.len();
    if !sink.fits(at, 6, end) {
        return None;
    }
    let high = be::u16_at(data, at)?;
    let low = be::u16_at(data, at.checked_add(2)?)?;
    let coverage = be::u16_at(data, at.checked_add(4)?)?;
    let (dialect, format) = dialect(coverage, new);
    let length = match dialect {
        Dialect::Apple => (u32::from(high) << 16) | u32::from(low),
        Dialect::Microsoft | Dialect::Unknown => u32::from(low),
    };
    if dialect == Dialect::Unknown {
        return Some(length);
    }
    if new && !sink.fits(at.checked_add(6)?, 2, end) {
        return None;
    }
    let header = if new { 8 } else { 6 };
    let limit = at.saturating_add(be::to_usize(length)).min(end);
    let body = at.checked_add(header)?;
    match format {
        0 => format0(data, body, limit, face, sink),
        1 => format1(data, body, limit, face, sink),
        2 => format2(data, at, body, limit, face, sink),
        _ => format3(data, body, limit, face, sink),
    };
    Some(length)
}

/// Ordered pairs after a binary search header of 6-byte units.
fn format0(
    data: &[u8],
    body: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    if !sink.fits(body, 8, limit) {
        return None;
    }
    let field = |k: usize| be::u16_at(data, body.saturating_add(k));
    let pairs = field(0)?;
    if !lookup::search(sink, body, 6, pairs, [field(2)?, field(4)?, field(6)?]) {
        return None;
    }
    let mut last: Option<(u16, u16)> = None;
    for i in 0..usize::from(pairs) {
        let p = body.checked_add(8)?.checked_add(i.checked_mul(6)?)?;
        // gxvalid reads the pairs without bounds; past the table is an
        // error here.
        if !sink.spend(1, p) || !sink.fits(p, 6, data.len()) {
            return None;
        }
        let pair = (be::u16_at(data, p)?, be::u16_at(data, p.checked_add(2)?)?);
        sink.glyph(p, pair.0, face);
        sink.glyph(p, pair.1, face);
        if last.is_some_and(|l| l >= pair) {
            invalid(sink, p, u32::from(pair.0));
            return None;
        }
        last = Some(pair);
    }
    Some(())
}

/// A state table whose entries point into the kerning values.
fn format1(
    data: &[u8],
    body: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let spec = Spec {
        extended: false,
        extra: 1,
        glyph_offset: 0,
    };
    state::validate(
        data,
        body,
        limit,
        face,
        spec,
        sink,
        &mut |sink, parts, e| {
            let value = u32::from(e.flags & 0x3FFF);
            let Some(&(values, length)) = parts.extra.first() else {
                return;
            };
            if value == 0 {
                return;
            }
            if value < values {
                invalid(sink, e.at, value);
                return;
            }
            let end = body
                .saturating_add(be::to_usize(values))
                .saturating_add(be::to_usize(length));
            sink.fits(body.saturating_add(be::to_usize(value)), 2, end);
        },
    )
    .map(|_| ())
}

/// A class table of format 2: `(first glyph, offsets)`; returns the range
/// of the offsets and of the table, or `None` after an error.
fn class_table(
    data: &[u8],
    at: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<(u32, u32, Range)> {
    if !sink.fits(at, 4, limit) {
        return None;
    }
    let first = be::u16_at(data, at)?;
    let count = be::u16_at(data, at.checked_add(2)?)?;
    sink.glyph(at, first, face);
    sink.glyph(at, first.wrapping_add(count).wrapping_sub(1), face);
    let (mut min, mut max) = (0xFFFFu32, 0u32);
    for i in 0..usize::from(count) {
        let p = at.checked_add(4)?.checked_add(i.checked_mul(2)?)?;
        if !sink.spend(1, p) || !sink.fits(p, 2, limit) {
            return None;
        }
        let v = u32::from(be::u16_at(data, p)?);
        min = min.min(v);
        max = max.max(v);
    }
    let range = Range {
        start: i64::try_from(at).ok()?,
        len: i64::from(count).saturating_mul(2),
    };
    Some((min, max, range))
}

/// A two-dimensional array indexed by the sums of left and right class
/// offsets.
fn format2(
    data: &[u8],
    at: usize,
    body: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    if !sink.fits(body, 8, limit) {
        return None;
    }
    let field = |k: usize| be::u16_at(data, body.saturating_add(k)).map(usize::from);
    let (left, right, array) = (field(2)?, field(4)?, field(6)?);
    let after = body.checked_add(8)?;
    for offset in [left, right, array] {
        if !sink.fits(after, offset, limit) {
            return None;
        }
    }
    let (left_min, left_max, left_range) =
        class_table(data, at.checked_add(left)?, limit, face, sink)?;
    let (right_min, right_max, right_range) =
        class_table(data, at.checked_add(right)?, limit, face, sink)?;
    if left_min.saturating_add(right_min) < be::to_u32(array) {
        invalid(sink, body.checked_add(6)?, be::to_u32(array));
        return None;
    }
    let array_range = Range {
        start: i64::try_from(at.checked_add(array)?).ok()?,
        len: i64::from(left_max)
            .saturating_add(i64::from(right_max))
            .saturating_sub(i64::try_from(array).ok()?),
    };
    overlaps(sink, &[left_range, right_range, array_range]);
    Some(())
}

/// Class arrays and an index array into the kerning values.
fn format3(
    data: &[u8],
    body: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    if !sink.fits(body, 6, limit) {
        return None;
    }
    let glyphs = be::u16_at(data, body)?;
    let byte = |k: usize| data.get(body.saturating_add(k)).copied();
    let (values, left, right) = (byte(2)?, byte(3)?, byte(4)?);
    if u32::from(glyphs) != face.num_glyphs {
        sink.emit(
            body,
            Kind::AatStrictValue {
                found: u32::from(glyphs),
            },
        );
    }
    let mut p = body.checked_add(6)?;
    if !sink.fits(p, usize::from(values) * 2, limit) {
        return None;
    }
    p = p.checked_add(usize::from(values) * 2)?;
    for count in [left, right] {
        if !sink.spend(usize::from(glyphs), p) || !sink.fits(p, usize::from(glyphs), limit) {
            return None;
        }
        let max = data
            .get(p..p.checked_add(usize::from(glyphs))?)?
            .iter()
            .copied()
            .max()
            .unwrap_or(0);
        if count < max {
            invalid(sink, p, u32::from(max));
            return None;
        }
        p = p.checked_add(usize::from(glyphs))?;
    }
    let cells = usize::from(left).saturating_mul(usize::from(right));
    if !sink.spend(cells, p) || !sink.fits(p, cells, limit) {
        return None;
    }
    let index = data.get(p..p.checked_add(cells)?)?;
    if let Some(i) = index.iter().position(|v| *v > values) {
        invalid(sink, p.saturating_add(i), u32::from(*index.get(i)?));
        return None;
    }
    Some(())
}
