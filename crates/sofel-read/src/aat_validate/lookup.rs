//! gxvalid's checks of the AAT lookup table (formats 0, 2, 4, 6 and 8)
//! and of its binary search header.

use super::{AatFace, Sink};
use crate::Kind;
use crate::be;

/// Where a format 4 segment's values are.
#[derive(Clone, Copy)]
pub(crate) enum Fmt4 {
    /// 16-bit values at the segment's offset from the start of the lookup.
    FromLookup,
    /// 16-bit values at the segment's offset from the start of the table.
    FromTable,
    /// The value of glyph `first + i` is the segment's offset plus `8 i`
    /// (`opbd`, whose values are offsets themselves).
    Stride8,
}

/// The value check of one glyph: `(sink, glyph, value, at)`.
pub(crate) type Value<'v> = dyn FnMut(&mut Sink<'_>, u16, u16, usize) + 'v;

/// Validates the lookup at `start`; reads stop at `limit`. Returns its
/// length as gxvalid computes it, or `None` after an error that stops
/// gxvalid.
pub(crate) fn validate(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    fmt4: Fmt4,
    sink: &mut Sink<'_>,
    value: &mut Value<'_>,
) -> Option<usize> {
    if !sink.fits(start, 2, limit) {
        return None;
    }
    let format = be::u16_at(data, start)?;
    let body = start.checked_add(2)?;
    let end = match format {
        0 => format0(data, body, limit, face, sink, value),
        2 | 4 | 6 => segments(data, start, body, limit, format, face, fmt4, sink, value),
        8 => format8(data, body, limit, face, sink, value),
        _ => {
            sink.emit(
                start,
                Kind::UnknownFormat {
                    found: u32::from(format),
                },
            );
            None
        }
    }?;
    end.checked_sub(start)
}

fn format0(
    data: &[u8],
    body: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
    value: &mut Value<'_>,
) -> Option<usize> {
    let glyphs = be::to_usize(face.num_glyphs);
    if !sink.fits(body, glyphs.saturating_mul(2), limit) {
        return None;
    }
    let mut p = body;
    for glyph in 0..glyphs {
        // gxvalid stops one value early when the array ends at `limit`.
        if p.saturating_add(2) >= limit || !sink.spend(1, p) {
            break;
        }
        let v = be::u16_at(data, p)?;
        value(sink, u16::try_from(glyph).ok()?, v, p);
        p = p.checked_add(2)?;
    }
    Some(p)
}

fn format8(
    data: &[u8],
    body: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
    value: &mut Value<'_>,
) -> Option<usize> {
    if !sink.fits(body, 4, limit) {
        return None;
    }
    let first = be::u16_at(data, body)?;
    let count = be::u16_at(data, body.checked_add(2)?)?;
    sink.glyph(body, first, face);
    sink.glyph(body, first.wrapping_add(count), face);
    let mut p = body.checked_add(4)?;
    for i in 0..count {
        if !sink.fits(p, 2, limit) {
            return None;
        }
        if !sink.spend(1, p) {
            break;
        }
        let v = be::u16_at(data, p)?;
        value(sink, first.wrapping_add(i), v, p);
        p = p.checked_add(2)?;
    }
    Some(p)
}

/// The binary search header of formats 2, 4 and 6: `(unitSize, nUnits)`.
fn header(data: &[u8], at: usize, limit: usize, sink: &mut Sink<'_>) -> Option<(u16, u16)> {
    if !sink.fits(at, 10, limit) {
        return None;
    }
    let field = |k: usize| be::u16_at(data, at.saturating_add(k));
    let (size, units) = (field(0)?, field(2)?);
    search(sink, at, size, units, [field(4)?, field(6)?, field(8)?]).then_some((size, units))
}

/// gxvalid's check of a binary search header of `units` units of `size`
/// bytes with `[searchRange, entrySelector, rangeShift]`: false after an
/// error, a `Warning` when the last three are inconsistent.
pub(crate) fn search(
    sink: &mut Sink<'_>,
    at: usize,
    size: u16,
    units: u16,
    rest: [u16; 3],
) -> bool {
    if size == 0 || (units == 0 && rest != [0, 0, 0]) {
        sink.emit(
            at,
            Kind::AatInvalidValue {
                found: u32::from(size),
            },
        );
        return false;
    }
    if units != 0 {
        let mut expect_range: u16 = 1;
        let mut expect_selector: u16 = 0;
        while u32::from(expect_range) * 2 <= u32::from(units) && expect_range < 0x8000 {
            expect_range = expect_range.wrapping_mul(2);
            expect_selector = expect_selector.wrapping_add(1);
        }
        let expect_range = expect_range.wrapping_mul(size);
        let expect_shift = units.wrapping_mul(size).wrapping_sub(expect_range);
        if [expect_range, expect_selector, expect_shift] != rest {
            sink.emit(
                at,
                Kind::AatStrictValue {
                    found: u32::from(rest[0]),
                },
            );
        }
    }
    true
}

/// Formats 2, 4 and 6.
#[allow(clippy::too_many_arguments)]
fn segments(
    data: &[u8],
    start: usize,
    body: usize,
    limit: usize,
    format: u16,
    face: &AatFace<'_>,
    fmt4: Fmt4,
    sink: &mut Sink<'_>,
    value: &mut Value<'_>,
) -> Option<usize> {
    let (size, units) = header(data, body, limit, sink)?;
    let expected = if format == 6 { 4 } else { 6 };
    if size != expected && units != 0 {
        sink.emit(
            body,
            Kind::AatInvalidValue {
                found: u32::from(size),
            },
        );
        return None;
    }
    let mut p = body.checked_add(10)?;
    let mut previous: u16 = 0;
    for index in 0..units {
        p = if format == 6 {
            single(data, p, limit, face, index, &mut previous, sink, value)?
        } else {
            segment(
                data,
                start,
                p,
                limit,
                format,
                face,
                fmt4,
                index,
                &mut previous,
                sink,
                value,
            )?
        };
        if sink.exhausted {
            return Some(p);
        }
    }
    // gxvalid skips the end markers up to the end of the table.
    let marker = if format == 6 { 2 } else { 4 };
    while (if format == 6 {
        p < data.len()
    } else {
        p.saturating_add(4) < data.len()
    }) && be::slice_at(data, p, marker).is_some_and(|m| m.iter().all(|b| *b == 0xFF))
    {
        if !sink.spend(1, p) {
            break;
        }
        p = p.checked_add(usize::from(size))?;
    }
    Some(p)
}

/// One unit of format 6, the unit `index`; returns the position after it.
#[allow(clippy::too_many_arguments)]
fn single(
    data: &[u8],
    p: usize,
    limit: usize,
    face: &AatFace<'_>,
    index: u16,
    previous: &mut u16,
    sink: &mut Sink<'_>,
    value: &mut Value<'_>,
) -> Option<usize> {
    if !sink.fits(p, 4, limit) {
        return None;
    }
    let glyph = be::u16_at(data, p)?;
    let v = be::u16_at(data, p.checked_add(2)?)?;
    sink.glyph(p, glyph, face);
    if *previous > glyph {
        // Root ADR 0228: the binary search result depends on the
        // implementation.
        sink.emit(
            p,
            Kind::AatLookupNotSorted {
                index: u32::from(index),
            },
        );
    }
    *previous = glyph;
    if sink.spend(1, p) {
        value(sink, glyph, v, p);
    }
    p.checked_add(4)
}

/// One segment of format 2 or 4, the unit `index`; returns the position
/// after it.
#[allow(clippy::too_many_arguments)]
fn segment(
    data: &[u8],
    start: usize,
    p: usize,
    limit: usize,
    format: u16,
    face: &AatFace<'_>,
    fmt4: Fmt4,
    index: u16,
    previous: &mut u16,
    sink: &mut Sink<'_>,
    value: &mut Value<'_>,
) -> Option<usize> {
    if !sink.fits(p, if format == 2 { 6 } else { 4 }, limit) {
        return None;
    }
    let mut last = be::u16_at(data, p)?;
    let mut first = be::u16_at(data, p.checked_add(2)?)?;
    sink.glyph(p, first, face);
    sink.glyph(p, last, face);
    // Root ADR 0228: a segment below the one before it, or reversed, gets
    // one report, as the binary search result depends on the
    // implementation.
    if last < *previous || last < first {
        sink.emit(
            p,
            Kind::AatLookupNotSorted {
                index: u32::from(index),
            },
        );
    }
    if last < first {
        // gxvalid's default level swaps a reversed segment.
        core::mem::swap(&mut first, &mut last);
    }
    *previous = last;
    let at = p.checked_add(4)?;
    if !sink.fits(at, 2, limit) {
        return None;
    }
    let base = be::u16_at(data, at)?;
    // Glyph-dependent checks fail alike for every glyph from the glyph
    // count on, so a format 2 segment stops one glyph past it; format 4
    // reads a value for every glyph, as gxvalid does.
    let end = if format == 2 {
        u32::from(last).min(face.num_glyphs)
    } else {
        u32::from(last)
    };
    let before = sink.emitted;
    for glyph in u32::from(first)..=end {
        if !sink.spend(1, at) {
            break;
        }
        let glyph = u16::try_from(glyph).ok()?;
        let v = match (format, fmt4) {
            (2, _) => base,
            (_, Fmt4::Stride8) => base.wrapping_add(glyph.wrapping_sub(first).wrapping_mul(8)),
            (_, Fmt4::FromLookup | Fmt4::FromTable) => {
                let offset =
                    usize::from(base.wrapping_add(glyph.wrapping_sub(first).wrapping_mul(2)));
                let (q, bound) = match fmt4 {
                    Fmt4::FromLookup => (start.checked_add(offset)?, limit),
                    _ => (offset, data.len()),
                };
                if !sink.fits(q, 2, bound) {
                    return None;
                }
                be::u16_at(data, q)?
            }
        };
        value(sink, glyph, v, at);
        // One problem in a segment is enough to locate it.
        if sink.emitted != before {
            break;
        }
    }
    at.checked_add(2)
}
