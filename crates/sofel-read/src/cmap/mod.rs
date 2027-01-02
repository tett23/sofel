//! The `cmap` table.
//!
//! Subtables are read the way FreeType reads them: the data of a
//! subtable extends to the end of the `cmap` table, and the checks that
//! FreeType makes at `FT_VALIDATE_DEFAULT` are the ones that make a
//! subtable unreadable here (ADR 0007, ADR 0008). Choosing a subtable,
//! remapping symbol fonts and converting Mac encodings are left to
//! `sofel-font`.
//!
//! Specification: <https://learn.microsoft.com/typography/opentype/spec/cmap>

mod check;
mod formats;

use crate::be::{self, to_usize};
use crate::{GlyphId, ReadError, Tag};

pub use check::{validate, validate_subtable};
use formats::{Format0, Format2, Format4, Format6, Format8, Format10, Groups, Run, Uvs};

/// The `cmap` tag.
pub const TAG: Tag = Tag::new(b"cmap");

const HEADER: usize = 4;
const RECORD: usize = 8;

/// A view over the `cmap` (character to glyph index mapping) table.
#[derive(Clone, Copy, Debug)]
pub struct Cmap<'a> {
    data: &'a [u8],
    version: u16,
    records: &'a [[u8; RECORD]],
}

/// One encoding record.
#[derive(Clone, Copy, Debug)]
pub struct EncodingRecord<'a> {
    /// `platformID`.
    pub platform_id: u16,
    /// `encodingID`.
    pub encoding_id: u16,
    /// Offset of the subtable from the start of the `cmap` table.
    pub offset: u32,
    cmap: &'a [u8],
}

impl<'a> EncodingRecord<'a> {
    /// The subtable this record points to; see [`Subtable::new`].
    pub fn subtable(&self) -> Result<Subtable<'a>, ReadError> {
        Subtable::new(self.cmap, self.offset)
    }
}

impl<'a> Cmap<'a> {
    /// Reads the header and the encoding records that are wholly present;
    /// like FreeType, a cut-short record array keeps its whole records.
    /// Fails with [`ReadError::Truncated`] only if the 4-byte header does
    /// not fit.
    pub fn new(data: &'a [u8]) -> Result<Cmap<'a>, ReadError> {
        let h = data
            .first_chunk::<HEADER>()
            .ok_or(ReadError::truncated(HEADER, data.len()))?;
        let version = u16::from_be_bytes([h[0], h[1]]);
        let declared = usize::from(u16::from_be_bytes([h[2], h[3]]));
        let all = be::tail_at(data, HEADER)
            .unwrap_or_default()
            .as_chunks::<RECORD>()
            .0;
        let records = all.get(..declared).unwrap_or(all);
        Ok(Cmap {
            data,
            version,
            records,
        })
    }

    /// `version` of the `cmap` header, as stored.
    pub fn version(&self) -> u16 {
        self.version
    }

    /// The encoding records that are wholly present, in table order.
    pub fn records(&self) -> impl DoubleEndedIterator<Item = EncodingRecord<'a>> + 'a {
        let cmap = self.data;
        self.records.iter().map(move |r| EncodingRecord {
            platform_id: u16::from_be_bytes([r[0], r[1]]),
            encoding_id: u16::from_be_bytes([r[2], r[3]]),
            offset: u32::from_be_bytes([r[4], r[5], r[6], r[7]]),
            cmap,
        })
    }

    /// The encoding record at `index` in table order, among those that
    /// are wholly present; `None` past them.
    pub fn record(&self, index: usize) -> Option<EncodingRecord<'a>> {
        self.records.get(index).map(|r| EncodingRecord {
            platform_id: u16::from_be_bytes([r[0], r[1]]),
            encoding_id: u16::from_be_bytes([r[2], r[3]]),
            offset: u32::from_be_bytes([r[4], r[5], r[6], r[7]]),
            cmap: self.data,
        })
    }

    /// The subtable of the first record with this platform and encoding.
    pub fn find(
        &self,
        platform_id: u16,
        encoding_id: u16,
    ) -> Option<Result<Subtable<'a>, ReadError>> {
        self.records()
            .find(|r| r.platform_id == platform_id && r.encoding_id == encoding_id)
            .map(|r| r.subtable())
    }
}

/// The result of a variation sequence lookup (formats 14 and 15).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VariantGlyph {
    /// Use the glyph that the default mapping gives the base character.
    Default,
    /// Use this glyph.
    Glyph(GlyphId),
}

/// A cmap subtable of any supported format.
#[derive(Clone, Copy, Debug)]
pub enum Subtable<'a> {
    /// Format 0: byte encoding table.
    Format0(Format0<'a>),
    /// Format 2: high-byte mapping through table.
    Format2(Format2<'a>),
    /// Format 4: segment mapping to delta values.
    Format4(Format4<'a>),
    /// Format 6: trimmed table mapping.
    Format6(Format6<'a>),
    /// Format 8: mixed 16-bit and 32-bit coverage.
    Format8(Format8<'a>),
    /// Format 10: trimmed array.
    Format10(Format10<'a>),
    /// Format 12: segmented coverage.
    Format12(Groups<'a>),
    /// Format 13: many-to-one range mappings.
    Format13(Groups<'a>),
    /// Format 14: Unicode variation sequences.
    Format14(Uvs<'a>),
    /// Format 15: variation sequences with 24-bit glyph ids.
    Format15(Uvs<'a>),
}

impl<'a> Subtable<'a> {
    /// The subtable at `offset` in the `cmap` table `cmap`.
    ///
    /// Fails with [`ReadError::OutOfBounds`] if `offset` is 0 or past the
    /// end, with [`ReadError::UnknownFormat`] for an unsupported format,
    /// and with [`ReadError::Truncated`] if the subtable's header or
    /// arrays do not fit.
    pub fn new(cmap: &'a [u8], offset: u32) -> Result<Subtable<'a>, ReadError> {
        let off = to_usize(offset);
        if off == 0 {
            return Err(ReadError::OutOfBounds);
        }
        let data = be::tail_at(cmap, off).ok_or(ReadError::OutOfBounds)?;
        let format = be::u16_at(data, 0).ok_or(ReadError::truncated(2, data.len()))?;
        Ok(match format {
            0 => Subtable::Format0(Format0::new(data)?),
            2 => Subtable::Format2(Format2::new(data)?),
            4 => Subtable::Format4(Format4::new(data)?),
            6 => Subtable::Format6(Format6::new(data)?),
            8 => Subtable::Format8(Format8::new(data)?),
            10 => Subtable::Format10(Format10::new(data)?),
            12 => Subtable::Format12(Groups::new(data, false)?),
            13 => Subtable::Format13(Groups::new(data, true)?),
            14 => Subtable::Format14(Uvs::new(data, false)?),
            15 => Subtable::Format15(Uvs::new(data, true)?),
            other => return Err(ReadError::UnknownFormat(other)),
        })
    }

    /// The subtable `format` number.
    pub fn format(&self) -> u16 {
        match self {
            Subtable::Format0(_) => 0,
            Subtable::Format2(_) => 2,
            Subtable::Format4(_) => 4,
            Subtable::Format6(_) => 6,
            Subtable::Format8(_) => 8,
            Subtable::Format10(_) => 10,
            Subtable::Format12(_) => 12,
            Subtable::Format13(_) => 13,
            Subtable::Format14(_) => 14,
            Subtable::Format15(_) => 15,
        }
    }

    /// The language field (0 for formats 14 and 15, which have none).
    pub fn language(&self) -> u32 {
        match self {
            Subtable::Format0(s) => s.language(),
            Subtable::Format2(s) => s.language(),
            Subtable::Format4(s) => s.language(),
            Subtable::Format6(s) => s.language(),
            Subtable::Format8(s) => s.language(),
            Subtable::Format10(s) => s.language(),
            Subtable::Format12(s) | Subtable::Format13(s) => s.language(),
            Subtable::Format14(_) | Subtable::Format15(_) => 0,
        }
    }

    /// The glyph for `codepoint`, or `None` when the code is unmapped or
    /// maps to glyph 0. Glyph ids are returned as stored, even when they
    /// are not below `numGlyphs`.
    pub fn glyph(&self, codepoint: u32) -> Option<GlyphId> {
        self.lookup(codepoint, false)
    }

    /// Like [`Subtable::glyph`], using HarfBuzz's `hb_bsearch_impl`
    /// binary search on formats 4, 12 and 13 (root ADR 0237).
    ///
    /// Formats 2 and 8 keep the same lookup as [`Subtable::glyph`];
    /// HarfBuzz does not implement those formats.
    pub fn glyph_hb(&self, codepoint: u32) -> Option<GlyphId> {
        self.lookup(codepoint, true)
    }

    fn lookup(&self, codepoint: u32, hb: bool) -> Option<GlyphId> {
        let g = match self {
            Subtable::Format0(s) => s.glyph(codepoint),
            Subtable::Format2(s) => s.glyph(codepoint),
            Subtable::Format4(s) if hb => s.glyph_hb(codepoint),
            Subtable::Format4(s) => s.glyph(codepoint),
            Subtable::Format6(s) => s.glyph(codepoint),
            Subtable::Format8(s) => s.glyph(codepoint),
            Subtable::Format10(s) => s.glyph(codepoint),
            Subtable::Format12(s) | Subtable::Format13(s) if hb => s.glyph_hb(codepoint),
            Subtable::Format12(s) | Subtable::Format13(s) => s.glyph(codepoint),
            Subtable::Format14(_) | Subtable::Format15(_) => None,
        }?;
        (g != 0).then_some(GlyphId(g))
    }

    /// The glyph for the variation sequence `codepoint` + `selector`
    /// (formats 14 and 15 only).
    pub fn variant(&self, codepoint: u32, selector: u32) -> Option<VariantGlyph> {
        match self {
            Subtable::Format14(s) | Subtable::Format15(s) => s.variant(codepoint, selector),
            _ => None,
        }
    }

    /// The mapped `(codepoint, glyph)` pairs in ascending code order.
    /// Glyph 0 is skipped. Every pair agrees with [`Subtable::glyph`].
    pub fn mappings(&self) -> Mappings<'a> {
        Mappings {
            sub: *self,
            range: 0,
            next: 0,
            probes: 0,
        }
    }

    /// [`Subtable::mappings`] from `code` up: the mapped pairs whose code
    /// is not below `code`, in ascending code order.
    pub fn mappings_from(&self, code: u32) -> Mappings<'a> {
        Mappings {
            sub: *self,
            range: 0,
            next: u64::from(code),
            probes: 0,
        }
    }

    /// The mapped `(codepoint, glyph)` pairs whose code is in
    /// `[first, last]` and whose glyph is neither 0 nor at or above
    /// `num_glyphs`, in ascending code order; the iterator stops past
    /// `last` and reads no code outside the range (root ADR 0175).
    ///
    /// On formats 8 and 12, as FreeType's `tt_cmap8_char_next` and
    /// `tt_cmap12_next`, the rest of a group is skipped once its glyph
    /// overflows or reaches `num_glyphs`; on format 13, as
    /// `tt_cmap13_next`, a group of glyph 0 or of a glyph not below
    /// `num_glyphs` is skipped whole. On a subtable that
    /// [`validate_subtable`] accepts, the pairs are those of
    /// [`Subtable::mappings_from`]`(first)` up to `last` without the
    /// glyphs not below `num_glyphs`.
    pub fn mappings_in(&self, first: u32, last: u32, num_glyphs: u32) -> MappingsIn<'a> {
        MappingsIn {
            sub: *self,
            range: self.first_range(first),
            next: u64::from(first),
            last,
            num_glyphs,
            probes: 0,
        }
    }

    /// The index of the first range that [`Subtable::mappings_in`] looks
    /// at for codes from `code`: for the groups of formats 8, 12 and 13,
    /// which a valid subtable keeps in ascending order, the first group
    /// that does not end below `code`; 0 for the other formats.
    fn first_range(&self, code: u32) -> usize {
        match self {
            Subtable::Format0(_) => usize::from(code > 0xFF),
            Subtable::Format2(_) | Subtable::Format6(_) if code > 0xFFFF => usize::MAX,
            Subtable::Format4(s) => s.first_segment(code),
            Subtable::Format8(s) => s.first_group(code),
            Subtable::Format12(s) | Subtable::Format13(s) => s.first_group(code),
            _ => 0,
        }
    }

    /// Code ranges, first to last code, outside of which nothing is
    /// mapped, as stored: they can overlap and be out of order or reversed.
    pub fn ranges(&self) -> impl Iterator<Item = (u32, u32)> + 'a {
        let subtable = *self;
        (0usize..).map_while(move |index| subtable.range(index))
    }

    /// The `index`-th code range to look at when listing mappings.
    fn range(&self, index: usize) -> Option<(u32, u32)> {
        match self {
            Subtable::Format0(_) => (index == 0).then_some((0, 0xFF)),
            Subtable::Format2(s) => s.range(index),
            Subtable::Format4(s) => s.range(index),
            Subtable::Format6(s) => (index == 0).then(|| s.range()).flatten(),
            Subtable::Format8(s) => s.range(index),
            Subtable::Format10(s) => (index == 0).then(|| s.range()).flatten(),
            Subtable::Format12(s) | Subtable::Format13(s) => s.range(index),
            Subtable::Format14(_) | Subtable::Format15(_) => None,
        }
    }
}

/// Iterator returned by [`Subtable::mappings_in`].
#[derive(Clone, Debug)]
pub struct MappingsIn<'a> {
    sub: Subtable<'a>,
    range: usize,
    /// The smallest code not yet looked at.
    next: u64,
    last: u32,
    num_glyphs: u32,
    probes: u64,
}

impl MappingsIn<'_> {
    /// The number of codes whose glyph the iterator has looked up so far:
    /// one for each code of formats 0, 2, 4, 6 and 10 it looks at, and
    /// one for each group of formats 8, 12 and 13 it skips and for each
    /// pair it returns from one.
    pub fn probes(&self) -> u64 {
        self.probes
    }
}

impl Iterator for MappingsIn<'_> {
    type Item = (u32, GlyphId);

    fn next(&mut self) -> Option<(u32, GlyphId)> {
        loop {
            let (start, end) = self.sub.range(self.range)?;
            let from = self.next.max(u64::from(start));
            if from > u64::from(end) {
                self.range = self.range.checked_add(1)?;
                continue;
            }
            let cp = u32::try_from(from).ok().filter(|&cp| cp <= self.last)?;
            self.probes = self.probes.saturating_add(1);
            match self.step(cp, end) {
                Step::Found(code, glyph) => {
                    if code > self.last {
                        return None;
                    }
                    self.next = u64::from(code).checked_add(1)?;
                    return Some((code, GlyphId(glyph)));
                }
                Step::NextCode => self.next = from.checked_add(1)?,
                Step::SkipRange => {
                    self.next = u64::from(end).checked_add(1)?;
                    self.range = self.range.checked_add(1)?;
                }
            }
        }
    }
}

/// What [`MappingsIn`] does after looking up the code `cp` of a range.
enum Step {
    /// Return this pair.
    Found(u32, u32),
    /// Go on with the code after `cp`.
    NextCode,
    /// Skip the rest of the range.
    SkipRange,
}

impl MappingsIn<'_> {
    /// Looks up `cp`, a code of the current range, which ends at `end`.
    fn step(&self, cp: u32, end: u32) -> Step {
        let n = self.num_glyphs;
        let group = match self.sub {
            Subtable::Format8(s) => s.group(self.range).map(|g| (g, false)),
            Subtable::Format12(s) => s.group(self.range).map(|g| (g, false)),
            Subtable::Format13(s) => s.group(self.range).map(|g| (g, true)),
            _ => None,
        };
        match group {
            // `tt_cmap13_next`: the glyph of the whole group.
            Some(((_, _, glyph), true)) => match glyph {
                0 => Step::SkipRange,
                g if g >= n => Step::SkipRange,
                g => Step::Found(cp, g),
            },
            // `tt_cmap8_char_next` and `tt_cmap12_next`: glyph 0 can only
            // be that of the first code, when the group starts at glyph 0.
            Some(((start, _, id), false)) => {
                let glyph = cp.checked_sub(start).and_then(|off| id.checked_add(off));
                match glyph {
                    Some(0) if cp < end => Step::Found(cp.saturating_add(1), 1).within(n),
                    Some(g) if g != 0 => Step::Found(cp, g).within(n),
                    _ => Step::SkipRange,
                }
            }
            None => {
                let glyph = match self.sub {
                    Subtable::Format4(s) => s.glyph_in(self.range, cp).filter(|&g| g != 0),
                    other => other.glyph(cp).map(|g| g.0),
                };
                match glyph {
                    Some(g) if g < n => Step::Found(cp, g),
                    _ => Step::NextCode,
                }
            }
        }
    }
}

impl Step {
    /// The step of a group of formats 8 and 12: once the glyph reaches
    /// `num_glyphs`, the rest of the group has no valid glyph either.
    fn within(self, num_glyphs: u32) -> Step {
        match self {
            Step::Found(_, g) if g >= num_glyphs => Step::SkipRange,
            other => other,
        }
    }
}

/// Iterator returned by [`Subtable::mappings`] and
/// [`Subtable::mappings_from`].
///
/// On formats 8, 12 and 13 it does not look codes up one by one: one
/// lookup tells how far the codes from the current one map to no glyph,
/// and the iterator goes past them at once (root ADR 0202).
#[derive(Clone, Debug)]
pub struct Mappings<'a> {
    sub: Subtable<'a>,
    range: usize,
    /// The smallest code not yet looked at.
    next: u64,
    probes: u64,
}

impl Mappings<'_> {
    /// The number of lookups the iterator has made so far: one for each
    /// code of formats 0, 2, 4, 6 and 10 it looks at, and one for each
    /// code of formats 8, 12 and 13 from which it returns a pair or goes
    /// past codes that map to no glyph. Moving on to the next range is
    /// not counted (root ADR 0202).
    pub fn probes(&self) -> u64 {
        self.probes
    }

    /// Looks up `cp`, a code of the current range, which ends at `end`,
    /// and returns the glyph of `cp` and the next code to look at.
    fn look_up(&self, cp: u32, end: u32) -> (Option<GlyphId>, u64) {
        let after = |last: u32| u64::from(last.min(end)).saturating_add(1);
        let run = match self.sub {
            Subtable::Format8(s) => Some(s.run(cp)),
            Subtable::Format12(s) | Subtable::Format13(s) => Some(s.run(cp)),
            _ => None,
        };
        match run {
            Some(Run::None { last }) => (None, after(last)),
            Some(Run::Zero) => (None, after(cp)),
            Some(Run::Glyph(g)) => (Some(GlyphId(g)), after(cp)),
            None => (self.sub.glyph(cp), after(cp)),
        }
    }
}

impl Iterator for Mappings<'_> {
    type Item = (u32, GlyphId);

    fn next(&mut self) -> Option<(u32, GlyphId)> {
        loop {
            let (start, end) = self.sub.range(self.range)?;
            let from = self.next.max(u64::from(start));
            if from > u64::from(end) {
                self.range = self.range.checked_add(1)?;
                continue;
            }
            let cp = u32::try_from(from).ok()?;
            self.probes = self.probes.saturating_add(1);
            let (glyph, next) = self.look_up(cp, end);
            self.next = next;
            if let Some(g) = glyph {
                return Some((cp, g));
            }
        }
    }
}
