//! Reading of each subtable format. `data` always runs from the start
//! of the subtable to the end of the `cmap` table.

use core::cmp::Ordering;

use crate::be::{self, to_usize};
use crate::cmap::VariantGlyph;
use crate::search::hb_bsearch;
use crate::{GlyphId, ReadError};

fn u16_of(a: [u8; 2]) -> u16 {
    u16::from_be_bytes(a)
}

/// `(a + b) mod 65536` for a glyph id and a signed delta.
fn add_delta(a: u32, delta: i16) -> u32 {
    a.wrapping_add_signed(i32::from(delta)) & 0xFFFF
}

// ---------------------------------------------------------------- format 0

/// Format 0: byte encoding table.
#[derive(Clone, Copy, Debug)]
pub struct Format0<'a> {
    language: u16,
    ids: &'a [u8; 256],
}

pub(crate) const F0_LEN: usize = 6 + 256;

impl<'a> Format0<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Format0<'a>, ReadError> {
        let h = data
            .first_chunk::<4>()
            .ok_or(ReadError::truncated(4, data.len()))?;
        let length = usize::from(u16::from_be_bytes([h[2], h[3]]));
        if length < F0_LEN {
            return Err(ReadError::truncated(F0_LEN, length));
        }
        if length > data.len() {
            return Err(ReadError::truncated(length, data.len()));
        }
        let language = be::u16_at(data, 4).ok_or(ReadError::truncated(F0_LEN, data.len()))?;
        let ids = be::array_at::<256>(data, 6).ok_or(ReadError::truncated(F0_LEN, data.len()))?;
        Ok(Format0 { language, ids })
    }

    /// The `language` field.
    pub fn language(&self) -> u32 {
        u32::from(self.language)
    }

    /// The raw glyph id stored for `cp`, before [`super::Subtable::glyph`]
    /// drops glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph(&self, cp: u32) -> Option<u32> {
        self.ids.get(to_usize(cp)).map(|&g| u32::from(g))
    }
}

// ---------------------------------------------------------------- format 2

/// Format 2: high-byte mapping through table.
#[derive(Clone, Copy, Debug)]
pub struct Format2<'a> {
    data: &'a [u8],
    language: u16,
    keys: &'a [[u8; 2]],
}

pub(crate) const F2_KEYS: usize = 6;
pub(crate) const F2_SUBS: usize = 6 + 512;

/// The number of sub-headers that the keys refer to.
pub(crate) fn f2_num_subs(keys: &[[u8; 2]]) -> usize {
    keys.iter()
        .map(|k| usize::from(u16_of(*k) >> 3))
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

impl<'a> Format2<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Format2<'a>, ReadError> {
        let h = data
            .first_chunk::<4>()
            .ok_or(ReadError::truncated(4, data.len()))?;
        let length = usize::from(u16::from_be_bytes([h[2], h[3]]));
        if length < F2_SUBS {
            return Err(ReadError::truncated(F2_SUBS, length));
        }
        if length > data.len() {
            return Err(ReadError::truncated(length, data.len()));
        }
        let language = be::u16_at(data, 4).ok_or(ReadError::truncated(F2_SUBS, data.len()))?;
        let keys = be::chunks_at::<2>(data, F2_KEYS, 256)
            .ok_or(ReadError::truncated(F2_SUBS, data.len()))?;
        let subs_end = f2_num_subs(keys).saturating_mul(8).saturating_add(F2_SUBS);
        if subs_end > data.len() {
            return Err(ReadError::truncated(subs_end, data.len()));
        }
        Ok(Format2 {
            data,
            language,
            keys,
        })
    }

    /// The `language` field.
    pub fn language(&self) -> u32 {
        u32::from(self.language)
    }

    fn key(&self, byte: u32) -> Option<u16> {
        self.keys.get(to_usize(byte)).map(|k| u16_of(*k))
    }

    /// The offset of the sub-header for `cp`, following FreeType's
    /// `tt_cmap2_get_subheader`.
    fn subheader(&self, cp: u32) -> Option<usize> {
        if cp > 0xFFFF {
            return None;
        }
        let hi = cp >> 8;
        let lo = cp & 0xFF;
        if hi == 0 {
            // A one-byte code is valid only if its key is sub-header 0.
            (self.key(lo)? == 0).then_some(F2_SUBS)
        } else {
            let k = usize::from(self.key(hi)? & !7);
            (k != 0).then(|| F2_SUBS.saturating_add(k))
        }
    }

    /// The raw glyph id stored for `cp`, before [`super::Subtable::glyph`]
    /// drops glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph(&self, cp: u32) -> Option<u32> {
        let sub = self.subheader(cp)?;
        let first = u32::from(be::u16_at(self.data, sub)?);
        let count = u32::from(be::u16_at(self.data, sub.checked_add(2)?)?);
        let delta = be::i16_at(self.data, sub.checked_add(4)?)?;
        let range_offset = usize::from(be::u16_at(self.data, sub.checked_add(6)?)?);
        let idx = (cp & 0xFF).checked_sub(first)?;
        if idx >= count || range_offset == 0 {
            return Some(0);
        }
        let pos = sub
            .checked_add(6)?
            .checked_add(range_offset)?
            .checked_add(to_usize(idx).checked_mul(2)?)?;
        let g = u32::from(be::u16_at(self.data, pos)?);
        Some(if g == 0 { 0 } else { add_delta(g, delta) })
    }

    pub(crate) fn range(&self, index: usize) -> Option<(u32, u32)> {
        if index == 0 {
            return Some((0, 0xFF));
        }
        // index 1.. are the lead bytes 1..=255 that have a sub-header.
        let hi = (1u32..256)
            .filter(|&hi| self.key(hi).is_some_and(|k| k & !7 != 0))
            .nth(index.checked_sub(1)?)?;
        let start = hi.checked_shl(8)?;
        Some((start, start | 0xFF))
    }
}

// ---------------------------------------------------------------- format 4

/// Format 4: segment mapping to delta values.
#[derive(Clone, Copy, Debug)]
pub struct Format4<'a> {
    data: &'a [u8],
    language: u16,
    ends: &'a [[u8; 2]],
    starts: &'a [[u8; 2]],
    deltas: &'a [[u8; 2]],
    range_offsets: &'a [[u8; 2]],
    /// Where idRangeOffset[0] is.
    range_offsets_at: usize,
}

pub(crate) struct F4Layout {
    pub segs: usize,
    pub ends: usize,
    pub starts: usize,
    pub deltas: usize,
    pub range_offsets: usize,
    pub glyph_ids: usize,
}

pub(crate) fn f4_layout(seg_count_x2: u16) -> F4Layout {
    let segs = usize::from(seg_count_x2 / 2);
    let two = segs.saturating_mul(2);
    F4Layout {
        segs,
        ends: 14,
        starts: two.saturating_add(16),
        deltas: two.saturating_mul(2).saturating_add(16),
        range_offsets: two.saturating_mul(3).saturating_add(16),
        glyph_ids: two.saturating_mul(4).saturating_add(16),
    }
}

impl<'a> Format4<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Format4<'a>, ReadError> {
        let h = data
            .first_chunk::<16>()
            .ok_or(ReadError::truncated(16, data.len()))?;
        let language = u16::from_be_bytes([h[4], h[5]]);
        let l = f4_layout(u16::from_be_bytes([h[6], h[7]]));
        let short = ReadError::truncated(l.glyph_ids, data.len());
        let ends = be::chunks_at::<2>(data, l.ends, l.segs).ok_or(short)?;
        let starts = be::chunks_at::<2>(data, l.starts, l.segs).ok_or(short)?;
        let deltas = be::chunks_at::<2>(data, l.deltas, l.segs).ok_or(short)?;
        let range_offsets = be::chunks_at::<2>(data, l.range_offsets, l.segs).ok_or(short)?;
        Ok(Format4 {
            data,
            language,
            ends,
            starts,
            deltas,
            range_offsets,
            range_offsets_at: l.range_offsets,
        })
    }

    /// The `language` field.
    pub fn language(&self) -> u32 {
        u32::from(self.language)
    }

    fn segment(&self, i: usize) -> Option<(u32, u32)> {
        Some((
            u32::from(u16_of(*self.starts.get(i)?)),
            u32::from(u16_of(*self.ends.get(i)?)),
        ))
    }

    /// Binary search on both ends of the segments, as FreeType does.
    fn find(&self, cp: u32) -> Option<usize> {
        let (mut min, mut max) = (0usize, self.ends.len());
        while min < max {
            let mid = min.midpoint(max);
            let (start, end) = self.segment(mid)?;
            if cp < start {
                max = mid;
            } else if cp > end {
                min = mid.checked_add(1)?;
            } else {
                return Some(mid);
            }
        }
        None
    }

    /// The raw glyph id stored for `cp`, before [`super::Subtable::glyph`]
    /// drops glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph(&self, cp: u32) -> Option<u32> {
        if cp > 0xFFFF {
            return None;
        }
        let Some(i) = self.find(cp) else {
            return Some(0);
        };
        self.glyph_in(i, cp)
    }

    /// The raw glyph id stored for `cp` within segment `i` when `start <= cp <= end`.
    pub(crate) fn glyph_in(&self, i: usize, cp: u32) -> Option<u32> {
        let (start, end) = self.segment(i)?;
        if cp < start || cp > end {
            return Some(0);
        }
        let mut delta = i16::from_be_bytes(*self.deltas.get(i)?);
        let mut range_offset = usize::from(u16_of(*self.range_offsets.get(i)?));
        let field = self.range_offsets_at.checked_add(i.checked_mul(2)?)?;
        let last = i.checked_add(1)? == self.ends.len();
        // FreeType: a final 0xFFFF segment whose glyph id lies outside the
        // table maps 0xFFFF to glyph 0.
        if last && start == 0xFFFF && end == 0xFFFF && range_offset != 0 {
            let reach = field.saturating_add(range_offset).saturating_add(2);
            if reach > self.data.len() {
                delta = 1;
                range_offset = 0;
            }
        }
        if range_offset == 0xFFFF {
            return Some(0);
        }
        if range_offset == 0 {
            return Some(add_delta(cp, delta));
        }
        let pos = field
            .checked_add(range_offset)?
            .checked_add(to_usize(cp.checked_sub(start)?).checked_mul(2)?)?;
        let g = u32::from(be::u16_at(self.data, pos)?);
        Some(if g == 0 { 0 } else { add_delta(g, delta) })
    }

    /// The first segment whose end code is not below `code`, for ascending
    /// format 4 subtables; skips all segments when `code > 0xFFFF`.
    pub(crate) fn first_segment(&self, code: u32) -> usize {
        if code > 0xFFFF {
            return self.ends.len();
        }
        self.ends
            .partition_point(|end| u32::from(u16_of(*end)) < code)
    }

    /// The raw glyph id stored for `cp` using HarfBuzz's
    /// `hb_bsearch_impl` and `CmapSubtableFormat4::accelerator_t::get_glyph`
    /// (`endCode` compared before `startCode`, `rangeOffset / 2` indexing
    /// into `glyphIdArray`), before [`super::Subtable::glyph_hb`] drops
    /// glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph_hb(&self, cp: u32) -> Option<u32> {
        if cp > 0xFFFF {
            return None;
        }
        let Some(i) = hb_bsearch(self.ends.len(), |i| {
            let (start, end) = self.segment(i)?;
            Some(if cp > end {
                Ordering::Greater
            } else if cp < start {
                Ordering::Less
            } else {
                Ordering::Equal
            })
        }) else {
            return Some(0);
        };
        let (start, _) = self.segment(i)?;
        let delta = i16::from_be_bytes(*self.deltas.get(i)?);
        let range_offset = usize::from(u16_of(*self.range_offsets.get(i)?));
        if range_offset == 0 {
            return Some(add_delta(cp, delta));
        }
        // HarfBuzz: index = rangeOffset / 2 + (cp - startCount[i]) + i - segCount.
        let values_offset = 16usize.checked_add(self.ends.len().checked_mul(8)?)?;
        let glyph_id_array_len = self.data.len().saturating_sub(values_offset) / 2;
        let Some(index) = (range_offset / 2)
            .checked_add(to_usize(cp.checked_sub(start)?))?
            .checked_add(i)?
            .checked_sub(self.ends.len())
        else {
            return Some(0);
        };
        if index >= glyph_id_array_len {
            return Some(0);
        }
        let pos = values_offset.checked_add(index.checked_mul(2)?)?;
        let g = u32::from(be::u16_at(self.data, pos)?);
        Some(if g == 0 { 0 } else { add_delta(g, delta) })
    }

    pub(crate) fn range(&self, index: usize) -> Option<(u32, u32)> {
        self.segment(index)
    }
}

// ---------------------------------------------------------------- format 6

/// Format 6: trimmed table mapping.
#[derive(Clone, Copy, Debug)]
pub struct Format6<'a> {
    language: u16,
    first: u16,
    ids: &'a [[u8; 2]],
}

impl<'a> Format6<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Format6<'a>, ReadError> {
        let h = data
            .first_chunk::<10>()
            .ok_or(ReadError::truncated(10, data.len()))?;
        let length = usize::from(u16::from_be_bytes([h[2], h[3]]));
        let count = usize::from(u16::from_be_bytes([h[8], h[9]]));
        let need = count.saturating_mul(2).saturating_add(10);
        if length > data.len() {
            return Err(ReadError::truncated(length, data.len()));
        }
        if length < need {
            return Err(ReadError::truncated(need, length));
        }
        let ids =
            be::chunks_at::<2>(data, 10, count).ok_or(ReadError::truncated(need, data.len()))?;
        Ok(Format6 {
            language: u16::from_be_bytes([h[4], h[5]]),
            first: u16::from_be_bytes([h[6], h[7]]),
            ids,
        })
    }

    /// The `language` field.
    pub fn language(&self) -> u32 {
        u32::from(self.language)
    }

    /// The raw glyph id stored for `cp`, before [`super::Subtable::glyph`]
    /// drops glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph(&self, cp: u32) -> Option<u32> {
        let i = cp.checked_sub(u32::from(self.first))?;
        Some(
            self.ids
                .get(to_usize(i))
                .map_or(0, |g| u32::from(u16_of(*g))),
        )
    }

    pub(crate) fn range(&self) -> Option<(u32, u32)> {
        let n = u32::try_from(self.ids.len()).ok()?.checked_sub(1)?;
        let first = u32::from(self.first);
        Some((first, first.checked_add(n)?))
    }
}

// ---------------------------------------------------------------- groups

/// `(start, end, glyph)` triples, sorted by code.
fn group(g: &[u8; 12]) -> (u32, u32, u32) {
    (
        u32::from_be_bytes([g[0], g[1], g[2], g[3]]),
        u32::from_be_bytes([g[4], g[5], g[6], g[7]]),
        u32::from_be_bytes([g[8], g[9], g[10], g[11]]),
    )
}

/// The index of the first group that does not end below `code`, for
/// groups in ascending order.
fn first_group(groups: &[[u8; 12]], code: u32) -> usize {
    groups.partition_point(|g| group(g).1 < code)
}

fn find_group(groups: &[[u8; 12]], cp: u32) -> Option<(u32, u32, u32)> {
    search_group(groups, cp).0
}

/// The group that the binary search of [`find_group`] finds for `cp`,
/// and the last code from `cp` up whose search makes the same
/// comparisons, and so has the same result (root ADR 0202). The search
/// does not assume the groups are in order; the last code is the
/// smallest of the starts below which the search went left, less one,
/// and of the end of the group found.
fn search_group(groups: &[[u8; 12]], cp: u32) -> (Option<(u32, u32, u32)>, u32) {
    let (mut min, mut max, mut last) = (0usize, groups.len(), u32::MAX);
    while min < max {
        let mid = min.midpoint(max);
        let Some(g) = groups.get(mid).map(group) else {
            return (None, cp);
        };
        if cp < g.0 {
            // `g.0 > cp`, so `g.0 - 1` does not wrap.
            last = last.min(g.0.saturating_sub(1));
            max = mid;
        } else if cp > g.1 {
            min = mid.saturating_add(1);
        } else {
            return (Some(g), last.min(g.1));
        }
    }
    (None, last)
}

/// What a code of a group subtable maps to, and how far the same answer
/// holds (root ADR 0202).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Run {
    /// The codes from the one looked up to `last` all map to no glyph:
    /// no group holds them, the format 13 group has glyph 0, or the
    /// glyph of a format 8 or 12 group overflows.
    None { last: u32 },
    /// The code looked up maps to glyph 0 (the first code of a format 8
    /// or 12 group starting at glyph 0); the next code may not.
    Zero,
    /// The code looked up maps to this glyph, which is not 0.
    Glyph(u32),
}

/// The glyph of `cp` in a format 8 or 12 group from `start` at glyph
/// `id`, or `None` when it overflows.
fn glyph_at(start: u32, id: u32, cp: u32) -> Option<u32> {
    id.checked_add(cp.checked_sub(start)?)
}

/// The [`Run`] of `cp` in `groups`; `many_to_one` for format 13.
fn run(groups: &[[u8; 12]], cp: u32, many_to_one: bool) -> Run {
    match search_group(groups, cp) {
        (None, last) => Run::None { last },
        (Some((_, _, 0)), last) if many_to_one => Run::None { last },
        (Some((_, _, id)), _) if many_to_one => Run::Glyph(id),
        (Some((start, _, id)), last) => match glyph_at(start, id, cp) {
            None => Run::None { last },
            Some(0) => Run::Zero,
            Some(g) => Run::Glyph(g),
        },
    }
}

// ---------------------------------------------------------------- format 8

/// Format 8: mixed 16-bit and 32-bit coverage.
#[derive(Clone, Copy, Debug)]
pub struct Format8<'a> {
    language: u32,
    groups: &'a [[u8; 12]],
}

pub(crate) const F8_GROUPS: usize = 12 + 8192 + 4;

impl<'a> Format8<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Format8<'a>, ReadError> {
        if data.len() < F8_GROUPS {
            return Err(ReadError::truncated(F8_GROUPS, data.len()));
        }
        let length =
            to_usize(be::u32_at(data, 4).ok_or(ReadError::truncated(F8_GROUPS, data.len()))?);
        if length > data.len() {
            return Err(ReadError::truncated(length, data.len()));
        }
        if length < F8_GROUPS {
            return Err(ReadError::truncated(F8_GROUPS, length));
        }
        let n = to_usize(
            be::u32_at(data, F8_GROUPS.saturating_sub(4))
                .ok_or(ReadError::truncated(F8_GROUPS, data.len()))?,
        );
        let groups = be::chunks_at::<12>(data, F8_GROUPS, n).ok_or(ReadError::truncated(
            n.saturating_mul(12).saturating_add(F8_GROUPS),
            data.len(),
        ))?;
        let language = be::u32_at(data, 8).ok_or(ReadError::truncated(F8_GROUPS, data.len()))?;
        Ok(Format8 { language, groups })
    }

    /// The `language` field.
    pub fn language(&self) -> u32 {
        self.language
    }

    /// The raw glyph id stored for `cp`, before [`super::Subtable::glyph`]
    /// drops glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph(&self, cp: u32) -> Option<u32> {
        let Some((start, _, id)) = find_group(self.groups, cp) else {
            return Some(0);
        };
        glyph_at(start, id, cp)
    }

    pub(crate) fn range(&self, index: usize) -> Option<(u32, u32)> {
        let (s, e, _) = group(self.groups.get(index)?);
        Some((s, e))
    }

    /// The `(start, end, glyph)` of group `index`.
    pub(crate) fn group(&self, index: usize) -> Option<(u32, u32, u32)> {
        self.groups.get(index).map(group)
    }

    /// See [`first_group`].
    pub(crate) fn first_group(&self, code: u32) -> usize {
        first_group(self.groups, code)
    }

    /// The [`Run`] of `cp`.
    pub(crate) fn run(&self, cp: u32) -> Run {
        run(self.groups, cp, false)
    }
}

// ---------------------------------------------------------------- format 10

/// Format 10: trimmed array.
#[derive(Clone, Copy, Debug)]
pub struct Format10<'a> {
    language: u32,
    start: u32,
    ids: &'a [[u8; 2]],
}

impl<'a> Format10<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Result<Format10<'a>, ReadError> {
        let h = data
            .first_chunk::<20>()
            .ok_or(ReadError::truncated(20, data.len()))?;
        let length = to_usize(u32::from_be_bytes([h[4], h[5], h[6], h[7]]));
        let count = to_usize(u32::from_be_bytes([h[16], h[17], h[18], h[19]]));
        if length > data.len() {
            return Err(ReadError::truncated(length, data.len()));
        }
        let need = count.saturating_mul(2).saturating_add(20);
        if length < need {
            return Err(ReadError::truncated(need, length));
        }
        let ids =
            be::chunks_at::<2>(data, 20, count).ok_or(ReadError::truncated(need, data.len()))?;
        Ok(Format10 {
            language: u32::from_be_bytes([h[8], h[9], h[10], h[11]]),
            start: u32::from_be_bytes([h[12], h[13], h[14], h[15]]),
            ids,
        })
    }

    /// The `language` field.
    pub fn language(&self) -> u32 {
        self.language
    }

    /// The raw glyph id stored for `cp`, before [`super::Subtable::glyph`]
    /// drops glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph(&self, cp: u32) -> Option<u32> {
        let i = cp.checked_sub(self.start)?;
        Some(
            self.ids
                .get(to_usize(i))
                .map_or(0, |g| u32::from(u16_of(*g))),
        )
    }

    pub(crate) fn range(&self) -> Option<(u32, u32)> {
        let n = u32::try_from(self.ids.len()).ok()?.checked_sub(1)?;
        Some((self.start, self.start.checked_add(n)?))
    }
}

// ---------------------------------------------------------------- formats 12, 13

/// Formats 12 (segmented coverage) and 13 (many-to-one).
#[derive(Clone, Copy, Debug)]
pub struct Groups<'a> {
    language: u32,
    groups: &'a [[u8; 12]],
    many_to_one: bool,
}

impl<'a> Groups<'a> {
    pub(crate) fn new(data: &'a [u8], many_to_one: bool) -> Result<Groups<'a>, ReadError> {
        let h = data
            .first_chunk::<16>()
            .ok_or(ReadError::truncated(16, data.len()))?;
        let length = to_usize(u32::from_be_bytes([h[4], h[5], h[6], h[7]]));
        let n = to_usize(u32::from_be_bytes([h[12], h[13], h[14], h[15]]));
        if length > data.len() {
            return Err(ReadError::truncated(length, data.len()));
        }
        let need = n.saturating_mul(12).saturating_add(16);
        if length < need {
            return Err(ReadError::truncated(need, length));
        }
        let groups =
            be::chunks_at::<12>(data, 16, n).ok_or(ReadError::truncated(need, data.len()))?;
        Ok(Groups {
            language: u32::from_be_bytes([h[8], h[9], h[10], h[11]]),
            groups,
            many_to_one,
        })
    }

    /// The `language` field.
    pub fn language(&self) -> u32 {
        self.language
    }

    /// The raw glyph id stored for `cp`, before [`super::Subtable::glyph`]
    /// drops glyph 0. Unmapped codes give 0 or `None`.
    pub fn glyph(&self, cp: u32) -> Option<u32> {
        let Some((start, _, id)) = find_group(self.groups, cp) else {
            return Some(0);
        };
        if self.many_to_one {
            Some(id)
        } else {
            glyph_at(start, id, cp)
        }
    }

    /// The raw glyph id stored for `cp` using HarfBuzz's
    /// `hb_bsearch_impl` (`CmapSubtableLongGroup::cmp`: `startCharCode`
    /// compared before `endCharCode`), before
    /// [`super::Subtable::glyph_hb`] drops glyph 0. Unmapped codes give
    /// 0 or `None`.
    pub fn glyph_hb(&self, cp: u32) -> Option<u32> {
        let Some(i) = hb_bsearch(self.groups.len(), |i| {
            let (start, end, _) = self.groups.get(i).map(group)?;
            Some(if cp < start {
                Ordering::Less
            } else if cp > end {
                Ordering::Greater
            } else {
                Ordering::Equal
            })
        }) else {
            return Some(0);
        };
        let (start, _, id) = self.groups.get(i).map(group)?;
        if self.many_to_one {
            Some(id)
        } else {
            Some(id.wrapping_add(cp.checked_sub(start)?))
        }
    }

    pub(crate) fn range(&self, index: usize) -> Option<(u32, u32)> {
        let (s, e, _) = group(self.groups.get(index)?);
        Some((s, e))
    }

    /// The `(start, end, glyph)` of group `index`.
    pub(crate) fn group(&self, index: usize) -> Option<(u32, u32, u32)> {
        self.groups.get(index).map(group)
    }

    /// See [`first_group`].
    pub(crate) fn first_group(&self, code: u32) -> usize {
        first_group(self.groups, code)
    }

    /// The [`Run`] of `cp`.
    pub(crate) fn run(&self, cp: u32) -> Run {
        run(self.groups, cp, self.many_to_one)
    }
}

// ---------------------------------------------------------------- formats 14, 15

/// Formats 14 and 15 (variation sequences; 15 has 24-bit glyph ids).
#[derive(Clone, Copy, Debug)]
pub struct Uvs<'a> {
    data: &'a [u8],
    records: &'a [[u8; 11]],
    wide: bool,
}

impl<'a> Uvs<'a> {
    pub(crate) fn new(data: &'a [u8], wide: bool) -> Result<Uvs<'a>, ReadError> {
        let h = data
            .first_chunk::<10>()
            .ok_or(ReadError::truncated(10, data.len()))?;
        let length = to_usize(u32::from_be_bytes([h[2], h[3], h[4], h[5]]));
        let n = to_usize(u32::from_be_bytes([h[6], h[7], h[8], h[9]]));
        if length > data.len() {
            return Err(ReadError::truncated(length, data.len()));
        }
        let need = n.saturating_mul(11).saturating_add(10);
        if length < need {
            return Err(ReadError::truncated(need, length));
        }
        let records =
            be::chunks_at::<11>(data, 10, n).ok_or(ReadError::truncated(need, data.len()))?;
        Ok(Uvs {
            data,
            records,
            wide,
        })
    }

    fn record(&self, selector: u32) -> Option<(usize, usize)> {
        let i = self
            .records
            .binary_search_by_key(&selector, |r| be::u24([r[0], r[1], r[2]]))
            .ok()?;
        let r = self.records.get(i)?;
        Some((
            to_usize(u32::from_be_bytes([r[3], r[4], r[5], r[6]])),
            to_usize(u32::from_be_bytes([r[7], r[8], r[9], r[10]])),
        ))
    }

    /// The glyph for `cp` + `selector`; see [`super::Subtable::variant`].
    pub fn variant(&self, cp: u32, selector: u32) -> Option<VariantGlyph> {
        let (default, non_default) = self.record(selector)?;
        if default != 0 && self.in_default(default, cp) {
            return Some(VariantGlyph::Default);
        }
        if non_default != 0 {
            return self
                .non_default(non_default, cp)
                .map(|g| VariantGlyph::Glyph(GlyphId(g)));
        }
        None
    }

    fn in_default(&self, at: usize, cp: u32) -> bool {
        let Some(n) = be::u32_at(self.data, at) else {
            return false;
        };
        let Some(ranges) = be::chunks_at::<4>(self.data, at.saturating_add(4), to_usize(n)) else {
            return false;
        };
        // The last range starting at or before cp.
        let i = ranges.partition_point(|r| be::u24([r[0], r[1], r[2]]) <= cp);
        let Some(r) = i.checked_sub(1).and_then(|i| ranges.get(i)) else {
            return false;
        };
        let start = be::u24([r[0], r[1], r[2]]);
        cp.checked_sub(start).is_some_and(|d| d <= u32::from(r[3]))
    }

    fn non_default(&self, at: usize, cp: u32) -> Option<u32> {
        let n = to_usize(be::u32_at(self.data, at)?);
        let base = at.checked_add(4)?;
        if self.wide {
            let maps = be::chunks_at::<6>(self.data, base, n)?;
            let i = maps
                .binary_search_by_key(&cp, |m| be::u24([m[0], m[1], m[2]]))
                .ok()?;
            maps.get(i).map(|m| be::u24([m[3], m[4], m[5]]))
        } else {
            let maps = be::chunks_at::<5>(self.data, base, n)?;
            let i = maps
                .binary_search_by_key(&cp, |m| be::u24([m[0], m[1], m[2]]))
                .ok()?;
            maps.get(i)
                .map(|m| u32::from(u16::from_be_bytes([m[3], m[4]])))
        }
    }
}
