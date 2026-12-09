//! gxvalid's checks of the AAT state tables: the classic one of `mort`,
//! `kern` and `just`, with 16-bit offsets and a class array, and the
//! extended one of `morx`, with 32-bit offsets and a class lookup.
//!
//! gxvalid reads the parts of a state table one after another and never
//! follows its transitions, so a table whose states point to themselves
//! costs no more than any other. Two of its checks are not copied, as
//! HarfBuzz reads such tables: a state array must hold the two predefined
//! states, and an entry whose new state is out of range is skipped
//! without its glyph offset, which shifts the entries after it.

use super::lookup::{self, Fmt4};
use super::{AatFace, Sink};
use crate::Kind;
use crate::be;

/// The layout of a state table.
#[derive(Clone, Copy)]
pub(crate) struct Spec {
    /// The extended (`morx`) form.
    pub(crate) extended: bool,
    /// The number of table offsets after the header (16 or 32 bits each,
    /// as the header's).
    pub(crate) extra: usize,
    /// The bytes of each entry after `newState` and `flags`.
    pub(crate) glyph_offset: usize,
}

/// One entry of the entry table.
#[derive(Clone, Copy)]
pub(crate) struct Entry {
    /// Its flags.
    pub(crate) flags: u16,
    /// Its glyph offset, big-endian in the low `glyph_offset` bytes.
    pub(crate) offset: u32,
    /// Where it starts.
    pub(crate) at: usize,
}

/// The tables after the header: `(offset, length)` from the start of the
/// state table, in the order of the header; unused ones are 0.
pub(crate) struct Parts {
    pub(crate) extra: [(u32, u32); 3],
}

/// The check of one entry.
pub(crate) type OnEntry<'e> = dyn FnMut(&mut Sink<'_>, &Parts, Entry) + 'e;

fn invalid(sink: &mut Sink<'_>, at: usize, found: u32) {
    sink.emit(at, Kind::AatInvalidValue { found });
}

/// gxvalid's lengths of the parts that start at `offsets` in a table of
/// `size` bytes: each runs to the next larger offset or the end, and is 0
/// when another offset or the end is equal. `None` when an offset is past
/// the end or a nonzero one has no length.
pub(crate) fn lengths<const N: usize>(offsets: [u32; N], size: u32) -> Option<[u32; N]> {
    if offsets.iter().any(|o| *o > size) {
        return None;
    }
    let mut out = [0u32; N];
    for (i, (o, slot)) in offsets.iter().zip(out.iter_mut()).enumerate() {
        let equal = *o == size || offsets.iter().enumerate().any(|(k, v)| k != i && v == o);
        let length = if equal {
            0
        } else {
            offsets
                .iter()
                .chain([&size])
                .filter(|v| **v > *o)
                .min()?
                .checked_sub(*o)?
        };
        if *o != 0 && length == 0 {
            return None;
        }
        *slot = length;
    }
    Some(out)
}

/// Validates the state table at `start`, whose reads stop at `limit`.
/// `None` after an error that stops gxvalid.
pub(crate) fn validate(
    data: &[u8],
    start: usize,
    limit: usize,
    face: &AatFace<'_>,
    spec: Spec,
    sink: &mut Sink<'_>,
    on_entry: &mut OnEntry<'_>,
) -> Option<Parts> {
    let width: usize = if spec.extended { 4 } else { 2 };
    let read = |at: usize| -> Option<u32> {
        if spec.extended {
            be::u32_at(data, at)
        } else {
            be::u16_at(data, at).map(u32::from)
        }
    };
    let header = width.saturating_mul(4);
    if !sink.fits(start, header, limit) {
        return None;
    }
    let (size, class, states, entries) = (
        read(start)?,
        read(start.checked_add(width)?)?,
        read(start.checked_add(width.saturating_mul(2))?)?,
        read(start.checked_add(width.saturating_mul(3))?)?,
    );
    let bad_size = if spec.extended {
        size > 0xFFFF
    } else {
        size > 0xFF
    };
    if bad_size {
        invalid(sink, start, size);
        return None;
    }
    let extra_at = start.checked_add(header)?;
    if !sink.fits(extra_at, width.checked_mul(spec.extra)?, limit) {
        return None;
    }
    let mut extra = [0u32; 3];
    for (i, slot) in extra.iter_mut().enumerate().take(spec.extra) {
        *slot = read(extra_at.checked_add(i.checked_mul(width)?)?)?;
    }
    let span = limit.saturating_sub(start);
    let table_size = if spec.extended {
        u32::try_from(span).unwrap_or(u32::MAX)
    } else {
        // gxvalid keeps the size of a classic state table in 16 bits.
        u32::try_from(span & 0xFFFF).unwrap_or(0)
    };
    let [e0, e1, e2] = extra;
    let offsets = [class, states, entries, e0, e1, e2];
    let Some(lens) = lengths(offsets, table_size) else {
        invalid(sink, start, table_size);
        return None;
    };
    let len = |i: usize| lens.get(i).copied().unwrap_or(0);
    let at = |offset: u32| start.checked_add(be::to_usize(offset));
    let errors = sink.errors();
    let max_class: u32 = if class == 0 {
        if spec.extended {
            size.wrapping_sub(1) & 0xFFFF
        } else {
            size.wrapping_sub(1) & 0xFF
        }
    } else if spec.extended {
        extended_classes(data, at(class)?, len(0), size, face, sink)?
    } else {
        classic_classes(data, at(class)?, len(0), size, face, sink)?
    };
    if sink.errors() != errors {
        return None;
    }
    let cell = if spec.extended { 2 } else { 1 };
    let max_entry = if states == 0 {
        0
    } else {
        state_array(data, at(states)?, len(1), max_class, cell, sink)
    };
    if max_entry > 0 && entries == 0 {
        invalid(sink, start.checked_add(width.saturating_mul(3))?, 0);
        return None;
    }
    let parts = Parts {
        extra: [(e0, len(3)), (e1, len(4)), (e2, len(5))],
    };
    if entries != 0 {
        let table = EntryTable {
            at: at(entries)?,
            length: len(2),
            max_entry,
            states,
            states_length: len(1),
            max_class,
        };
        entry_table(data, &table, spec, &parts, sink, on_entry)?;
    }
    Some(parts)
}

/// The class array of a classic state table; returns the largest class
/// in use.
fn classic_classes(
    data: &[u8],
    at: usize,
    length: u32,
    size: u32,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<u32> {
    let limit = at.saturating_add(be::to_usize(length));
    if !sink.fits(at, 4, limit) {
        return None;
    }
    let first = be::u16_at(data, at)?;
    let count = be::u16_at(data, at.checked_add(2)?)?;
    if count == 0 {
        return Some(3);
    }
    sink.glyph(at, first.wrapping_add(count), face);
    let mut used = [false; 256];
    for i in 0..usize::from(count) {
        let p = at.checked_add(4)?.checked_add(i)?;
        if !sink.spend(1, p) {
            return None;
        }
        if !sink.fits(p, 1, limit) {
            return None;
        }
        let class = *data.get(p)?;
        // Classes 0, 2 and 3 are the predefined end of text, out of
        // bounds and end of line, which no glyph has.
        if matches!(class, 0 | 2 | 3) || u32::from(class) >= size {
            invalid(sink, p, u32::from(class));
            return None;
        }
        *used.get_mut(usize::from(class))? = true;
    }
    Some(
        (4..size.min(256))
            .rev()
            .find(|c| used.get(be::to_usize(*c)).copied().unwrap_or(false))
            .unwrap_or(3),
    )
}

/// The class lookup of an extended state table; returns the largest
/// class.
fn extended_classes(
    data: &[u8],
    at: usize,
    length: u32,
    classes: u32,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<u32> {
    let mut max = 0u32;
    let limit = at.saturating_add(be::to_usize(length));
    lookup::validate(
        data,
        at,
        limit,
        face,
        Fmt4::FromLookup,
        sink,
        &mut |sink, _, v, p| {
            if u32::from(v) >= classes {
                invalid(sink, p, u32::from(v));
            }
            max = max.max(u32::from(v));
        },
    )?;
    Some(max)
}

/// The state array: rows of `max_class + 1` cells of `cell` bytes while
/// whole rows fit. Returns the largest entry index.
fn state_array(
    data: &[u8],
    at: usize,
    length: u32,
    max_class: u32,
    cell: usize,
    sink: &mut Sink<'_>,
) -> u32 {
    let limit = at.saturating_add(be::to_usize(length));
    let cells = be::to_usize(max_class).saturating_add(1);
    let row = cells.saturating_mul(cell);
    let mut max = 0u32;
    let mut p = at;
    while p.saturating_add(row) <= limit {
        if !sink.spend(cells, p) {
            break;
        }
        max = (0..cells)
            .filter_map(|i| {
                let q = p.checked_add(i.checked_mul(cell)?)?;
                if cell == 2 {
                    be::u16_at(data, q).map(u32::from)
                } else {
                    data.get(q).map(|b| u32::from(*b))
                }
            })
            .fold(max, u32::max);
        p = p.saturating_add(row);
    }
    max
}

struct EntryTable {
    at: usize,
    length: u32,
    max_entry: u32,
    states: u32,
    states_length: u32,
    max_class: u32,
}

fn entry_table(
    data: &[u8],
    t: &EntryTable,
    spec: Spec,
    parts: &Parts,
    sink: &mut Sink<'_>,
    on_entry: &mut OnEntry<'_>,
) -> Option<()> {
    let size = 4usize.saturating_add(spec.glyph_offset);
    let limit = t.at.saturating_add(be::to_usize(t.length));
    let needed = be::to_usize(t.max_entry)
        .saturating_add(1)
        .saturating_mul(size);
    let mut max_entry = t.max_entry;
    if needed > be::to_usize(t.length) {
        if spec.extended {
            sink.fits(t.at, needed, limit);
            return None;
        }
        // The default level shrinks the entries to the table.
        sink.emit(t.at, Kind::AatStrictValue { found: t.max_entry });
        max_entry = u32::try_from(
            be::to_usize(t.length)
                .checked_div(size)
                .unwrap_or(0)
                .wrapping_sub(1)
                & 0xFF,
        )
        .unwrap_or(0);
    }
    let classes = t.max_class.saturating_add(1);
    for e in 0..=max_entry {
        let p = t.at.checked_add(be::to_usize(e).checked_mul(size)?)?;
        if !sink.spend(1, p) {
            return Some(());
        }
        if !sink.fits(p, 4, limit) {
            return None;
        }
        let new_state = u32::from(be::u16_at(data, p)?);
        let flags = be::u16_at(data, p.checked_add(2)?)?;
        let offset = (0..spec.glyph_offset).fold(0u32, |v, i| {
            let byte = p
                .checked_add(4usize.saturating_add(i))
                .and_then(|q| data.get(q))
                .copied()
                .unwrap_or(0);
            v.wrapping_shl(8) | u32::from(byte)
        });
        // The new state is a row of the extended state array and a byte
        // offset into the classic one. gxvalid takes the extended one for
        // a cell, so its stricter levels warn about every state but the
        // first; sofel checks the row.
        let (start_of_row, in_range) = if spec.extended {
            (
                true,
                new_state.saturating_mul(classes).saturating_mul(2) < t.states_length,
            )
        } else {
            match new_state.checked_sub(t.states) {
                Some(r) => (r.is_multiple_of(classes), r <= t.states_length),
                None => (true, false),
            }
        };
        if !start_of_row || !in_range {
            sink.emit(p, Kind::AatStrictValue { found: new_state });
            // gxvalid's default level skips such a classic entry.
            if !spec.extended {
                continue;
            }
        }
        on_entry(
            sink,
            parts,
            Entry {
                flags,
                offset,
                at: p,
            },
        );
    }
    Some(())
}
