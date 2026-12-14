//! Validators of the AAT tables that FreeType's gxvalid checks (ADR 0192):
//! `feat`, `trak`, `bsln`, `opbd`, `prop`, `lcar`, `just`, `mort`, `morx`
//! and `kern`.
//!
//! Each validator reports an `Error` for what gxvalid rejects at its
//! default level, and an `Warning` ([`Kind::AatStrictValue`] or
//! [`Kind::GlyphIdOutOfRange`]) for what only its stricter levels reject;
//! an AAT lookup unit out of order gets [`Kind::AatLookupNotSorted`]
//! (root ADR 0228).
//! Checks that are mistakes of gxvalid are not copied; the conformance
//! test lists them. The work of each table is bounded by a budget that
//! grows with its length.

mod just;
mod kern;
mod lookup;
mod morph;
mod state;
mod tables;

pub use just::just;
pub use kern::kern;
pub use morph::{mort, morx};
pub use tables::{bsln, feat, lcar, opbd, prop, trak};

use crate::be::{to_u32, to_usize};
use crate::{Diagnostic, Kind, Tag, be};

/// What the AAT validators need from the rest of the font.
pub struct AatFace<'a> {
    /// The number of glyphs (`maxp`).
    pub num_glyphs: u32,
    /// The `name` table, when the font has one.
    pub name: Option<&'a [u8]>,
    /// The number of points of the outline of a glyph below
    /// `num_glyphs`, when it can be counted (`glyf`).
    pub points: &'a dyn Fn(u32) -> Option<u32>,
    /// The horizontal advance of a glyph below `num_glyphs`, when the
    /// font has one (`hmtx`).
    pub advance: &'a dyn Fn(u32) -> Option<u32>,
}

impl AatFace<'_> {
    /// Whether FreeType lists a `name` record with this ID: one whose
    /// string is not empty and lies in the storage area, with a valid
    /// language tag in format 1.
    fn has_name(&self, id: u16) -> bool {
        let Some(data) = self.name else {
            return false;
        };
        let (Some(format), Some(count), Some(storage)) = (
            be::u16_at(data, 0),
            be::u16_at(data, 2),
            be::u16_at(data, 4),
        ) else {
            return false;
        };
        let records_end = usize::from(count).saturating_mul(12).saturating_add(6);
        let tags = if format == 1 {
            be::u16_at(data, records_end).unwrap_or(0)
        } else {
            0
        };
        let start = if format == 1 {
            records_end.saturating_add(usize::from(tags).saturating_mul(4).saturating_add(2))
        } else {
            records_end
        };
        let tag_ok = |language: u16| {
            let index = usize::from(language.wrapping_sub(0x8000));
            index < usize::from(tags)
                && be::u16_at(
                    data,
                    records_end.saturating_add(index.saturating_mul(4).saturating_add(2)),
                )
                .is_some_and(|l| l != 0)
        };
        (0..usize::from(count)).any(|i| {
            let at = 6usize.saturating_add(i.saturating_mul(12));
            let field = |k: usize| be::u16_at(data, at.saturating_add(k));
            let (Some(language), Some(name_id), Some(length), Some(offset)) =
                (field(4), field(6), field(8), field(10))
            else {
                return false;
            };
            let string = usize::from(storage).saturating_add(usize::from(offset));
            name_id == id
                && length != 0
                && string >= start
                && string.saturating_add(usize::from(length)) <= data.len()
                && (format != 1 || language < 0x8000 || tag_ok(language))
        })
    }
}

/// Collects the diagnostics of one table and bounds its work.
pub(crate) struct Sink<'r> {
    tag: Tag,
    report: &'r mut dyn FnMut(Diagnostic),
    budget: usize,
    exhausted: bool,
    emitted: usize,
    errors: usize,
}

impl<'r> Sink<'r> {
    pub(crate) fn new(tag: Tag, len: usize, report: &'r mut dyn FnMut(Diagnostic)) -> Self {
        Sink {
            tag,
            report,
            budget: len.saturating_mul(16).saturating_add(16_384),
            exhausted: false,
            emitted: 0,
            errors: 0,
        }
    }

    pub(crate) fn emit(&mut self, at: usize, kind: Kind) {
        self.emitted = self.emitted.saturating_add(1);
        if kind.severity() == crate::Severity::Error {
            self.errors = self.errors.saturating_add(1);
        }
        (self.report)(Diagnostic::new(self.tag, to_u32(at), kind));
    }

    /// The number of `Error`s reported so far.
    pub(crate) fn errors(&self) -> usize {
        self.errors
    }

    /// Spends `n` steps; false once the budget is spent, after one
    /// [`Kind::WorkLimitExceeded`].
    pub(crate) fn spend(&mut self, n: usize, at: usize) -> bool {
        if self.exhausted {
            return false;
        }
        match self.budget.checked_sub(n) {
            Some(rest) => {
                self.budget = rest;
                true
            }
            None => {
                self.exhausted = true;
                self.emit(at, Kind::WorkLimitExceeded);
                false
            }
        }
    }

    /// Reports [`Kind::Truncated`] unless `need` bytes start at `at`
    /// before `limit`.
    pub(crate) fn fits(&mut self, at: usize, need: usize, limit: usize) -> bool {
        if at.checked_add(need).is_some_and(|end| end <= limit) {
            true
        } else {
            self.emit(
                at,
                Kind::Truncated {
                    needed: to_u32(need),
                    available: to_u32(limit.saturating_sub(at)),
                },
            );
            false
        }
    }

    /// gxvalid's glyph id check: 0xFFFF passes, and a glyph id above the
    /// glyph count is rejected only by the paranoid level.
    pub(crate) fn glyph(&mut self, at: usize, glyph: u16, face: &AatFace<'_>) {
        if glyph != 0xFFFF && u32::from(glyph) > face.num_glyphs {
            self.emit(
                at,
                Kind::GlyphIdOutOfRange {
                    glyph: u32::from(glyph),
                    num_glyphs: face.num_glyphs,
                },
            );
        }
    }

    /// A `name` ID in `min..=max` that the `name` table has.
    pub(crate) fn name(&mut self, at: usize, id: u16, min: u16, max: u16, face: &AatFace<'_>) {
        if !(min..=max).contains(&id) || !face.has_name(id) {
            self.emit(
                at,
                Kind::NameIdMissing {
                    name_id: u32::from(id),
                },
            );
        }
    }

    /// A control point of a glyph: the glyph must load and have more
    /// points. Fonts whose outlines are not counted are not checked.
    pub(crate) fn control_point(&mut self, at: usize, glyph: u16, point: u16, face: &AatFace<'_>) {
        if u32::from(glyph) >= face.num_glyphs {
            self.emit(
                at,
                Kind::AatInvalidValue {
                    found: u32::from(glyph),
                },
            );
        } else if let Some(count) = (face.points)(u32::from(glyph))
            && u32::from(point) >= count
        {
            self.emit(
                at,
                Kind::ControlPointOutOfRange {
                    glyph: u32::from(glyph),
                    point: u32::from(point),
                    count,
                },
            );
        }
    }
}

/// A byte range of a table for gxvalid's overlap check; the length is
/// signed because gxvalid computes some lengths that wrap below zero.
#[derive(Clone, Copy)]
pub(crate) struct Range {
    pub(crate) start: i64,
    pub(crate) len: i64,
}

fn overlap(a: Range, b: Range) -> bool {
    use core::cmp::Ordering;
    match a.start.cmp(&b.start) {
        Ordering::Equal => a.len != 0 && b.len != 0,
        Ordering::Less => a.start.wrapping_add(a.len) > b.start,
        Ordering::Greater => a.start < b.start.wrapping_add(b.len),
    }
}

/// Reports [`Kind::SubtablesOverlap`] for the first range that overlaps
/// an earlier one.
pub(crate) fn overlaps(sink: &mut Sink<'_>, ranges: &[Range]) {
    let found = ranges.iter().enumerate().find(|(i, r)| {
        ranges
            .get(..*i)
            .is_some_and(|before| before.iter().any(|b| overlap(**r, *b)))
    });
    if let Some((_, r)) = found {
        let offset = u32::try_from(r.start).unwrap_or(0);
        sink.emit(to_usize(offset), Kind::SubtablesOverlap { offset });
    }
}
