//! `mort` and `morx`: the chains, their feature lists, and the subtables
//! of types 0 to 5 (4 is a lookup, the others state tables).
//!
//! Some checks of gxvalid are not copied because they are mistakes of
//! gxvalid or reject tables that HarfBuzz reads: version 3 of `morx`, a
//! feature list whose last entry does not turn features off (gxvalid's
//! test passes when any one field matches), and the readings of the
//! `morx` contextual and insertion subtables, where gxvalid reads a
//! 16-bit substitution table offset and counts insertion lists from the
//! start of the subtable. Those subtables are checked as HarfBuzz reads
//! them.

use super::lookup::{self, Fmt4};
use super::state::{self, Entry, Parts, Spec};
use super::tables::REGISTRY;
use super::{AatFace, Sink};
use crate::{Diagnostic, Kind, Tag, be};

fn invalid(sink: &mut Sink<'_>, at: usize, found: u32) {
    sink.emit(at, Kind::AatInvalidValue { found });
}

/// The `mort` table.
pub fn mort(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"mort"), data.len(), report);
    chains(data, false, face, &mut sink);
}

/// The `morx` table, of version 2 or 3.
pub fn morx(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"morx"), data.len(), report);
    chains(data, true, face, &mut sink);
}

fn chains(data: &[u8], extended: bool, face: &AatFace<'_>, sink: &mut Sink<'_>) -> Option<()> {
    if !sink.fits(0, 8, data.len()) {
        return None;
    }
    let version = be::u32_at(data, 0)?;
    let known: &[u32] = if extended {
        // gxvalid rejects version 3, which HarfBuzz reads.
        &[0x0002_0000, 0x0003_0000]
    } else {
        &[0x0001_0000]
    };
    if !known.contains(&version) {
        sink.emit(0, Kind::UnknownVersion { found: version });
        return None;
    }
    let count = be::u32_at(data, 4)?;
    let mut p = 8usize;
    for _ in 0..count {
        if !sink.spend(1, p) {
            return None;
        }
        if !p.is_multiple_of(4) {
            invalid(sink, p, be::to_u32(p));
            return None;
        }
        let length = chain(data, p, extended, face, sink)?;
        p = p.checked_add(be::to_usize(length))?;
    }
    Some(())
}

/// One chain; returns its length.
fn chain(
    data: &[u8],
    at: usize,
    extended: bool,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<u32> {
    let end = data.len();
    let header = if extended { 16 } else { 12 };
    if !sink.fits(at, header, end) {
        return None;
    }
    let length = be::u32_at(data, at.checked_add(4)?)?;
    let (features, subtables) = if extended {
        (
            be::u32_at(data, at.checked_add(8)?)?,
            be::u32_at(data, at.checked_add(12)?)?,
        )
    } else {
        (
            u32::from(be::u16_at(data, at.checked_add(8)?)?),
            u32::from(be::u16_at(data, at.checked_add(10)?)?),
        )
    };
    let chain_end = at.saturating_add(be::to_usize(length)).min(end);
    // gxvalid bounds the features of a `morx` chain by the table and those
    // of a `mort` chain by the chain.
    let feature_limit = if extended { end } else { chain_end };
    let mut p = at.checked_add(header)?;
    for _ in 0..features {
        if !sink.spend(1, p) || !sink.fits(p, 12, feature_limit) {
            return None;
        }
        feature(data, p, sink)?;
        p = p.checked_add(12)?;
    }
    if subtables >= 0x1_0000 {
        invalid(sink, at.checked_add(12)?, subtables);
        return None;
    }
    let sub_header = if extended { 12 } else { 8 };
    for _ in 0..subtables {
        if !sink.spend(1, p) || !sink.fits(p, sub_header, chain_end) {
            return None;
        }
        let (sub_length, coverage) = if extended {
            (be::u32_at(data, p)?, be::u32_at(data, p.checked_add(4)?)?)
        } else {
            (
                u32::from(be::u16_at(data, p)?),
                u32::from(be::u16_at(data, p.checked_add(2)?)?),
            )
        };
        let start = p.checked_add(sub_header)?;
        let Some(rest) = be::to_usize(sub_length).checked_sub(sub_header) else {
            sink.emit(
                p,
                Kind::Truncated {
                    needed: be::to_u32(sub_header),
                    available: sub_length,
                },
            );
            return None;
        };
        if !sink.fits(start, rest, chain_end) {
            return None;
        }
        let limit = start.checked_add(rest)?;
        let kind = coverage & 7;
        let errors = sink.errors();
        match (kind, extended) {
            (0, false) => mort_rearrangement(data, start, limit, face, sink),
            (1, false) => mort_contextual(data, start, limit, face, sink),
            (2, false) => mort_ligature(data, start, limit, face, sink),
            (0, true) => morx_rearrangement(data, start, limit, face, sink),
            (1, true) => morx_contextual(data, start, limit, face, sink),
            (2, true) => morx_ligature(data, start, limit, face, sink),
            (4, _) => noncontextual(data, start, limit, face, sink),
            (5, false) => mort_insertion(data, start, limit, face, sink),
            (5, true) => morx_insertion(data, start, limit, face, sink),
            // gxvalid calls no validator for type 3 and crashes.
            _ => {
                sink.emit(p, Kind::UnknownFormat { found: kind });
                None
            }
        };
        if sink.errors() != errors {
            return None;
        }
        p = limit;
    }
    Some(length)
}

/// A feature of the feature list; the registry checks are `Warning`s.
fn feature(data: &[u8], at: usize, sink: &mut Sink<'_>) -> Option<()> {
    let kind = be::u16_at(data, at)?;
    let setting = be::u16_at(data, at.checked_add(2)?)?;
    let known = REGISTRY.iter().find(|r| r.0 == kind);
    let fine = known.is_some_and(|&(_, _, exclusive, settings)| {
        let max = if exclusive {
            settings.saturating_mul(2)
        } else {
            settings
        };
        setting <= max
    });
    if !fine {
        sink.emit(
            at,
            Kind::AatStrictValue {
                found: u32::from(kind),
            },
        );
    }
    Some(())
}

const CLASSIC: Spec = Spec {
    extended: false,
    extra: 0,
    glyph_offset: 0,
};

const EXTENDED: Spec = Spec {
    extended: true,
    extra: 0,
    glyph_offset: 0,
};

fn strict(sink: &mut Sink<'_>, at: usize, flags: u16) {
    sink.emit(
        at,
        Kind::AatStrictValue {
            found: u32::from(flags),
        },
    );
}

fn mort_rearrangement(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    state::validate(
        data,
        start,
        limit,
        face,
        CLASSIC,
        sink,
        &mut |sink, _, e: Entry| {
            let (mark_first, dont_advance, mark_last) = (
                e.flags & 0x8000 != 0,
                e.flags & 0x4000 != 0,
                e.flags & 0x2000 != 0,
            );
            if (mark_first && (mark_last || dont_advance)) || e.flags & 0x1FF0 != 0 {
                strict(sink, e.at, e.flags);
            }
        },
    )
    .map(|_| ())
}

fn mort_contextual(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let spec = Spec {
        extra: 1,
        glyph_offset: 4,
        ..CLASSIC
    };
    state::validate(data, start, limit, face, spec, sink, &mut |sink, _, e| {
        if e.flags & 0x3FFF != 0 {
            strict(sink, e.at, e.flags);
        }
    })
    .map(|_| ())
}

fn mort_ligature(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let spec = Spec {
        extra: 3,
        ..CLASSIC
    };
    let parts = state::validate(data, start, limit, face, spec, sink, &mut |sink, _, e| {
        let offset = e.flags & 0x3FFF;
        if offset != 0 && offset % 4 != 0 {
            invalid(sink, e.at, u32::from(offset));
        }
    })?;
    ligatures(data, start, &parts, face, true, sink)
}

/// The ligature glyphs of a ligature subtable: whole 16-bit glyphs, and
/// with `warn`, glyphs above the glyph count are `Warning`s (`mort`; the
/// check of gxvalid for `morx` is inverted).
fn ligatures(
    data: &[u8],
    start: usize,
    parts: &Parts,
    face: &AatFace<'_>,
    warn: bool,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let &(offset, length) = parts.extra.get(2)?;
    if offset == 0 {
        return Some(());
    }
    let at = start.checked_add(be::to_usize(offset))?;
    let limit = at.checked_add(be::to_usize(length))?;
    let mut p = at;
    while p < limit {
        if !sink.spend(1, p) || !sink.fits(p, 2, limit) {
            return None;
        }
        let glyph = be::u16_at(data, p)?;
        if warn && u32::from(glyph) > face.num_glyphs {
            sink.emit(
                p,
                Kind::GlyphIdOutOfRange {
                    glyph: u32::from(glyph),
                    num_glyphs: face.num_glyphs,
                },
            );
        }
        p = p.checked_add(2)?;
    }
    Some(())
}

fn noncontextual(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    lookup::validate(
        data,
        start,
        limit,
        face,
        Fmt4::FromLookup,
        sink,
        &mut |sink, _, v, p| sink.glyph(p, v, face),
    )
    .map(|_| ())
}

/// The insertion lists of an entry: `(index, count)` for the current
/// and the marked glyph.
fn insertions(e: &Entry) -> [(u16, u16); 2] {
    let [high, low] = halves(e.offset);
    [(high, (e.flags >> 5) & 0x1F), (low, e.flags & 0x1F)]
}

/// The high and low 16 bits of a glyph offset.
fn halves(v: u32) -> [u16; 2] {
    let [a, b, c, d] = v.to_be_bytes();
    [u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])]
}

fn mort_insertion(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let spec = Spec {
        glyph_offset: 4,
        ..CLASSIC
    };
    state::validate(data, start, limit, face, spec, sink, &mut |sink, _, e| {
        for (list, count) in insertions(&e) {
            if list != 0 && count != 0 {
                let at = start.saturating_add(usize::from(list));
                sink.fits(at, usize::from(count) * 2, limit);
            }
        }
    })
    .map(|_| ())
}

fn morx_rearrangement(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    state::validate(
        data,
        start,
        limit,
        face,
        EXTENDED,
        sink,
        &mut |sink, _, e| {
            if e.flags & 0x1FF0 != 0 {
                invalid(sink, e.at, u32::from(e.flags));
            }
        },
    )
    .map(|_| ())
}

fn morx_contextual(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let spec = Spec {
        extra: 1,
        glyph_offset: 4,
        ..EXTENDED
    };
    let mut lookups: i32 = 0;
    let parts = state::validate(data, start, limit, face, spec, sink, &mut |sink, _, e| {
        if e.flags & 0x3FFF != 0 {
            strict(sink, e.at, e.flags);
        }
        let [mark, current] =
            halves(e.offset).map(|h| i32::from(i16::from_be_bytes(h.to_be_bytes())));
        lookups = lookups
            .max(mark.saturating_add(1))
            .max(current.saturating_add(1));
    })?;
    let &(offset, length) = parts.extra.first()?;
    let base = start.checked_add(be::to_usize(offset))?;
    let table_limit = base.checked_add(be::to_usize(length))?;
    for i in 0..usize::try_from(lookups).unwrap_or(0) {
        let p = base.checked_add(i.checked_mul(4)?)?;
        if !sink.spend(1, p) || !sink.fits(p, 4, table_limit) {
            return None;
        }
        let at = base.checked_add(be::to_usize(be::u32_at(data, p)?))?;
        lookup::validate(
            data,
            at,
            table_limit,
            face,
            Fmt4::FromLookup,
            sink,
            &mut |sink, _, v, q| {
                if u32::from(v) > face.num_glyphs {
                    invalid(sink, q, u32::from(v));
                }
            },
        )?;
    }
    Some(())
}

fn morx_ligature(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let spec = Spec {
        extra: 3,
        glyph_offset: 2,
        ..EXTENDED
    };
    let parts = state::validate(
        data,
        start,
        limit,
        face,
        spec,
        sink,
        &mut |sink, parts, e| {
            let index = e.offset;
            let actions = parts.extra.first().map_or(0, |a| a.1);
            // gxvalid bounds the index by the offset of the action table
            // instead of its length.
            if index > 0 && index.saturating_mul(4).saturating_add(4) > actions {
                invalid(sink, e.at, index);
            }
        },
    )?;
    ligatures(data, start, &parts, face, false, sink)
}

fn morx_insertion(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<()> {
    let spec = Spec {
        extra: 1,
        glyph_offset: 4,
        ..EXTENDED
    };
    state::validate(
        data,
        start,
        limit,
        face,
        spec,
        sink,
        &mut |sink, parts, e| {
            let list = parts.extra.first().map_or(0, |l| be::to_usize(l.0));
            for (index, count) in insertions(&e) {
                if index != 0xFFFF && count != 0 {
                    let at = start
                        .saturating_add(list)
                        .saturating_add(usize::from(index) * 2);
                    sink.fits(at, usize::from(count) * 2, limit);
                }
            }
        },
    )
    .map(|_| ())
}
