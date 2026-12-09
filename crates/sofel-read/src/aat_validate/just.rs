//! The `just` table: the header, and for each direction the width delta
//! clusters, the postcompensation actions and the class state table.
//!
//! Three readings of gxvalid are not copied: it advances 44 bytes over a
//! width delta pair of 24, and it skips 2 bytes before the glyph count of
//! a decomposition action and 4 before the glyphs of an unconditional
//! add-glyph action. sofel reads them as laid out.

use super::lookup::{self, Fmt4};
use super::state::{self, Spec};
use super::{AatFace, Range, Sink, overlaps};
use crate::{Diagnostic, Kind, Tag, be};

fn invalid(sink: &mut Sink<'_>, at: usize, found: u32) {
    sink.emit(at, Kind::AatInvalidValue { found });
}

fn range(start: usize, len: usize) -> Option<Range> {
    Some(Range {
        start: i64::try_from(start).ok()?,
        len: i64::try_from(len).ok()?,
    })
}

/// The `just` table.
pub fn just(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"just"), data.len(), report);
    header(data, face, &mut sink);
}

fn header(data: &[u8], face: &AatFace<'_>, sink: &mut Sink<'_>) -> Option<()> {
    if !sink.fits(0, 10, data.len()) {
        return None;
    }
    let version = be::u32_at(data, 0)?;
    if version != 0x0001_0000 {
        sink.emit(0, Kind::UnknownVersion { found: version });
        return None;
    }
    let format = be::u16_at(data, 4)?;
    if format != 0 {
        sink.emit(
            4,
            Kind::UnknownFormat {
                found: u32::from(format),
            },
        );
        return None;
    }
    let mut ranges = [range(0, 10)?; 3];
    let mut n = 1;
    for at in [6, 8] {
        let offset = usize::from(be::u16_at(data, at)?);
        if offset != 0 {
            let length = justification(data, offset, face, sink)?;
            *ranges.get_mut(n)? = range(offset, length)?;
            n = n.saturating_add(1);
        }
    }
    overlaps(sink, ranges.get(..n)?);
    Some(())
}

/// The data of one direction; returns the length of its header and
/// lookup.
fn justification(data: &[u8], at: usize, face: &AatFace<'_>, sink: &mut Sink<'_>) -> Option<usize> {
    let end = data.len();
    if !sink.fits(at, 6, end) {
        return None;
    }
    let offset = |k: usize| be::u16_at(data, at.saturating_add(k)).map(usize::from);
    let (classes, clusters, postcomp) = (offset(0)?, offset(2)?, offset(4)?);
    let lookup_at = at.checked_add(6)?;
    let mut last_cluster = 0usize;
    let lookup_length = lookup::validate(
        data,
        lookup_at,
        end,
        face,
        Fmt4::FromLookup,
        sink,
        &mut |_, _, v, _| last_cluster = last_cluster.max(usize::from(v)),
    )?;
    let mut ranges = [range(lookup_at, lookup_length)?; 4];
    let mut n = 1;
    if clusters != 0 {
        *ranges.get_mut(n)? = range(clusters, width_deltas(data, clusters, last_cluster, sink)?)?;
        n = n.saturating_add(1);
    }
    if postcomp != 0 {
        *ranges.get_mut(n)? = range(postcomp, postcompensation(data, postcomp, face, sink)?)?;
        n = n.saturating_add(1);
    }
    if classes != 0 {
        *ranges.get_mut(n)? = range(classes, class_table(data, classes, face, sink)?)?;
        n = n.saturating_add(1);
    }
    overlaps(sink, ranges.get(..n)?);
    lookup_length.checked_add(6)
}

/// The width delta clusters up to the one at `last`; returns their
/// length.
fn width_deltas(data: &[u8], at: usize, last: usize, sink: &mut Sink<'_>) -> Option<usize> {
    let end = data.len();
    let last_at = at.saturating_add(last);
    if end <= last_at {
        invalid(sink, at, be::to_u32(last));
        return None;
    }
    let mut p = at;
    while p <= last_at {
        if !sink.spend(1, p) || !sink.fits(p, 4, end) {
            return None;
        }
        let count = be::u32_at(data, p)?;
        p = p.checked_add(4)?;
        for _ in 0..count {
            if !sink.spend(1, p) || !sink.fits(p, 24, end) {
                return None;
            }
            let class = be::u32_at(data, p)?;
            if class & 0xFFFF_FF80 != 0 {
                sink.emit(p, Kind::AatStrictValue { found: class });
            }
            p = p.checked_add(24)?;
        }
    }
    p.checked_sub(at)
}

/// The postcompensation lookup and the action record after it; returns
/// their length.
fn postcompensation(
    data: &[u8],
    at: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<usize> {
    let end = data.len();
    let length = lookup::validate(
        data,
        at,
        end,
        face,
        Fmt4::FromLookup,
        sink,
        &mut |_, _, _, _| {},
    )?;
    let mut p = at.checked_add(length)?;
    if !sink.fits(p, 4, end) {
        return None;
    }
    let count = be::u32_at(data, p)?;
    p = p.checked_add(4)?;
    for _ in 0..count {
        if !sink.spend(1, p) {
            return None;
        }
        let length = action(data, p, face, sink)?;
        p = p.checked_add(be::to_usize(length))?;
    }
    p.checked_sub(at)
}

/// A glyph of an action: gxvalid's paranoid level wants it below the
/// glyph count.
fn action_glyph(sink: &mut Sink<'_>, at: usize, glyph: u16, face: &AatFace<'_>) {
    if u32::from(glyph) >= face.num_glyphs {
        sink.emit(
            at,
            Kind::GlyphIdOutOfRange {
                glyph: u32::from(glyph),
                num_glyphs: face.num_glyphs,
            },
        );
    }
}

/// One action subrecord; returns its length.
fn action(data: &[u8], at: usize, face: &AatFace<'_>, sink: &mut Sink<'_>) -> Option<u32> {
    let end = data.len();
    if !sink.fits(at, 8, end) {
        return None;
    }
    let class = be::u16_at(data, at)?;
    let kind = be::u16_at(data, at.checked_add(2)?)?;
    let length = be::u32_at(data, at.checked_add(4)?)?;
    if class & 0xFF80 != 0 {
        sink.emit(
            at,
            Kind::AatStrictValue {
                found: u32::from(class),
            },
        );
    }
    let p = at.checked_add(8)?;
    let u16_at = |k: usize| be::u16_at(data, p.saturating_add(k));
    let i32_at = |k: usize| be::i32_at(data, p.saturating_add(k));
    match kind {
        0 => {
            if !sink.fits(p, 12, end) {
                return None;
            }
            if i32_at(0)? >= i32_at(4)? {
                sink.emit(p, Kind::AatStrictValue { found: 0 });
            }
            for i in 0..usize::from(u16_at(10)?) {
                let q = p.checked_add(12)?.checked_add(i.checked_mul(2)?)?;
                if !sink.spend(1, q) || !sink.fits(q, 2, end) {
                    return None;
                }
                action_glyph(sink, q, be::u16_at(data, q)?, face);
            }
        }
        1 => {
            if !sink.fits(p, 2, end) {
                return None;
            }
            action_glyph(sink, p, u16_at(0)?, face);
        }
        2 => {
            if !sink.fits(p, 8, end) {
                return None;
            }
            let (add, subst) = (u16_at(4)?, u16_at(6)?);
            if add != 0xFFFF {
                action_glyph(sink, p.checked_add(4)?, add, face);
            }
            action_glyph(sink, p.checked_add(6)?, subst, face);
        }
        3 => {}
        4 => {
            if !sink.fits(p, 16, end) {
                return None;
            }
            let (minimum, no_stretch, maximum) = (i32_at(4)?, i32_at(8)?, i32_at(12)?);
            if minimum > no_stretch || no_stretch > maximum {
                invalid(sink, p, u32::from_be_bytes(no_stretch.to_be_bytes()));
                return None;
            }
        }
        5 => {
            if !sink.fits(p, 4, end) {
                return None;
            }
            action_glyph(sink, p.checked_add(2)?, u16_at(2)?, face);
        }
        _ => {
            invalid(sink, at.checked_add(2)?, u32::from(kind));
            return None;
        }
    }
    Some(length)
}

/// The justification class state table; returns its length.
fn class_table(data: &[u8], at: usize, face: &AatFace<'_>, sink: &mut Sink<'_>) -> Option<usize> {
    let end = data.len();
    if !sink.fits(at, 8, end) {
        return None;
    }
    let length = usize::from(be::u16_at(data, at)?);
    let spec = Spec {
        extended: false,
        extra: 0,
        glyph_offset: 0,
    };
    let limit = at.saturating_add(length).min(end);
    state::validate(
        data,
        at.checked_add(8)?,
        limit,
        face,
        spec,
        sink,
        &mut |_, _, _| {},
    )?;
    Some(length)
}
