//! The charset: the SID (in CID-keyed fonts, the CID) of each glyph.
//!
//! Read as FreeType 2.15.0 reads it (`cff_charset_load` in
//! `src/cff/cffload.c`).

use super::data::{EXPERT_CHARSET, EXPERT_SUBSET_CHARSET, ISO_ADOBE_CHARSET};
use crate::ReadError;
use crate::be::{self, to_usize};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind<'a> {
    Predefined(&'static [u16]),
    /// The SIDs of glyphs 1 and up.
    Format0(&'a [u8]),
    /// The ranges, after the format byte.
    Format1(&'a [u8]),
    Format2(&'a [u8]),
}

/// A view over a charset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Charset<'a> {
    kind: Kind<'a>,
    num_glyphs: u32,
}

impl<'a> Charset<'a> {
    /// The charset given by the Top DICT value `offset` (0 to 2 for the
    /// predefined ISOAdobe, Expert and ExpertSubset charsets, else from
    /// the start of `table`) for `num_glyphs` glyphs.
    ///
    /// As FreeType: a predefined charset needs at most 229, 166 or 87
    /// glyphs ([`ReadError::InvalidValue`]); formats 0, 1 and 2 must hold
    /// every glyph ([`ReadError::Truncated`]); other formats fail with
    /// [`ReadError::UnknownFormat`]. Building a format 1 or 2 view reads
    /// its ranges once.
    pub fn new(table: &'a [u8], offset: u64, num_glyphs: u32) -> Result<Charset<'a>, ReadError> {
        let n = to_usize(num_glyphs);
        let predefined = |set: &'static [u16]| {
            if n > set.len() {
                Err(ReadError::InvalidValue)
            } else {
                Ok(Charset {
                    kind: Kind::Predefined(set),
                    num_glyphs,
                })
            }
        };
        match offset {
            0 => return predefined(&ISO_ADOBE_CHARSET),
            1 => return predefined(&EXPERT_CHARSET),
            2 => return predefined(&EXPERT_SUBSET_CHARSET),
            _ => {}
        }
        let at = usize::try_from(offset).map_err(|_| ReadError::OutOfBounds)?;
        let format = be::u8_at(table, at).ok_or(ReadError::OutOfBounds)?;
        let rest = table.get(at.saturating_add(1)..).unwrap_or_default();
        let kind = match format {
            0 => {
                let len = n.saturating_sub(1).saturating_mul(2);
                let sids = rest.get(..len).ok_or(ReadError::truncated(
                    at.saturating_add(1).saturating_add(len),
                    table.len(),
                ))?;
                Kind::Format0(sids)
            }
            1 | 2 => {
                let wide = format == 2;
                let used = ranges_len(rest, wide, num_glyphs).ok_or(ReadError::truncated(
                    at.saturating_add(1)
                        .saturating_add(rest.len())
                        .saturating_add(1),
                    table.len(),
                ))?;
                let ranges = rest.get(..used).unwrap_or_default();
                if wide {
                    Kind::Format2(ranges)
                } else {
                    Kind::Format1(ranges)
                }
            }
            f => return Err(ReadError::UnknownFormat(u16::from(f))),
        };
        Ok(Charset { kind, num_glyphs })
    }

    /// The number of glyphs the charset was built for.
    pub fn num_glyphs(&self) -> u32 {
        self.num_glyphs
    }

    /// The format: 0, 1 or 2; `None` for a predefined charset.
    pub fn format(&self) -> Option<u8> {
        match self.kind {
            Kind::Predefined(_) => None,
            Kind::Format0(_) => Some(0),
            Kind::Format1(_) => Some(1),
            Kind::Format2(_) => Some(2),
        }
    }

    /// The bytes of a format 0, 1 or 2 charset after the format byte, as
    /// far as they are used.
    pub fn bytes(&self) -> &'a [u8] {
        match self.kind {
            Kind::Predefined(_) => &[],
            Kind::Format0(b) | Kind::Format1(b) | Kind::Format2(b) => b,
        }
    }

    /// The SID of `glyph` (in CID-keyed fonts, its CID): 0 for glyph 0,
    /// `None` for glyphs not below the glyph count. Formats 1 and 2 take
    /// time in proportion to the glyphs before `glyph`; to look up many
    /// glyphs, build a [`CharsetIndex`] with [`Charset::index_into`]
    /// (one pass over the ranges) and use [`CharsetIndex::sid`].
    pub fn sid(&self, glyph: u32) -> Option<u16> {
        if glyph >= self.num_glyphs {
            return None;
        }
        if glyph == 0 {
            return Some(0);
        }
        match self.kind {
            Kind::Predefined(set) => set.get(to_usize(glyph)).copied(),
            Kind::Format0(b) => be::u16_at(b, to_usize(glyph).saturating_sub(1).saturating_mul(2)),
            Kind::Format1(_) | Kind::Format2(_) => self.sids().nth(to_usize(glyph)),
        }
    }

    /// The SIDs of every glyph, in glyph id order.
    pub fn sids(&self) -> Sids<'a> {
        Sids {
            charset: *self,
            glyph: 0,
            at: 0,
            first: 0,
            left: 0,
        }
    }

    /// The number of ranges of a format 1 or 2 charset: those FreeType
    /// reads to cover the glyph count (ranges after them are not
    /// counted). 0 for format 0 and the predefined charsets, which need
    /// no index. The length [`Charset::index_into`] needs.
    pub fn num_ranges(&self) -> usize {
        match self.kind {
            Kind::Predefined(_) | Kind::Format0(_) => 0,
            Kind::Format1(b) => b.len() / 3,
            Kind::Format2(b) => b.len() / 4,
        }
    }

    /// An index for looking up many glyphs (ADR 0025): writes the first
    /// glyph id of each range to `starts` and returns a view borrowing
    /// it. Nothing is allocated; reading the ranges once is the cost.
    ///
    /// When `starts` is shorter than [`Charset::num_ranges`], nothing is
    /// written and the needed length is returned (`Err`). Extra words
    /// are left as they are. Charsets without ranges take any array,
    /// also an empty one.
    pub fn index_into<'b>(&self, starts: &'b mut [u32]) -> Result<CharsetIndex<'b>, usize>
    where
        'a: 'b,
    {
        let r = self.num_ranges();
        let Some(starts) = starts.get_mut(..r) else {
            return Err(r);
        };
        if let Some((b, size, wide)) = self.ranges() {
            let mut j = 1u32;
            for (k, slot) in starts.iter_mut().enumerate() {
                *slot = j;
                let at = k.saturating_mul(size);
                let first = be::u16_at(b, at).unwrap_or(0);
                let left = trim(first, range_left(b, at, wide).unwrap_or(0));
                j = j.saturating_add(left.saturating_add(1));
            }
        }
        Ok(CharsetIndex {
            charset: *self,
            starts,
        })
    }

    /// The range bytes, the size of a range and whether its count is
    /// 16-bit, for formats 1 and 2.
    fn ranges(&self) -> Option<(&'a [u8], usize, bool)> {
        match self.kind {
            Kind::Format1(b) => Some((b, 3, false)),
            Kind::Format2(b) => Some((b, 4, true)),
            Kind::Predefined(_) | Kind::Format0(_) => None,
        }
    }

    /// The first glyph whose SID is `sid`, searching in glyph id order.
    pub fn glyph(&self, sid: u16) -> Option<u32> {
        (0u32..)
            .zip(self.sids())
            .find(|&(_, s)| s == sid)
            .map(|(g, _)| g)
    }
}

/// The ranges a format 1 or 2 charset uses for `num_glyphs` glyphs, as
/// FreeType reads them: `None` when they do not all fit.
fn ranges_len(rest: &[u8], wide: bool, num_glyphs: u32) -> Option<usize> {
    let size = if wide { 4 } else { 3 };
    let mut j = 1u32;
    let mut at = 0usize;
    while j < num_glyphs {
        let first = be::u16_at(rest, at)?;
        let left = range_left(rest, at, wide)?;
        let left = trim(first, left);
        at = at.saturating_add(size);
        j = j.saturating_add(left.saturating_add(1));
    }
    Some(at)
}

fn range_left(rest: &[u8], at: usize, wide: bool) -> Option<u32> {
    if wide {
        be::u16_at(rest, at.saturating_add(2)).map(u32::from)
    } else {
        be::u8_at(rest, at.saturating_add(2)).map(u32::from)
    }
}

/// FreeType's "rescue": a range whose SIDs would pass 0xFFFF is cut there.
fn trim(first: u16, left: u32) -> u32 {
    let max = 0xFFFFu32.saturating_sub(u32::from(first));
    left.min(max)
}

/// The SIDs of a charset in glyph id order; see [`Charset::sids`].
#[derive(Clone, Debug)]
pub struct Sids<'a> {
    charset: Charset<'a>,
    glyph: u32,
    /// The next range (formats 1 and 2).
    at: usize,
    /// The SID of the next glyph in the current range.
    first: u32,
    /// The glyphs left in the current range.
    left: u32,
}

impl Iterator for Sids<'_> {
    type Item = u16;

    fn next(&mut self) -> Option<u16> {
        let g = self.glyph;
        if g >= self.charset.num_glyphs {
            return None;
        }
        self.glyph = g.saturating_add(1);
        if g == 0 {
            return Some(0);
        }
        match self.charset.kind {
            Kind::Predefined(set) => set.get(to_usize(g)).copied(),
            Kind::Format0(b) => be::u16_at(b, to_usize(g).saturating_sub(1).saturating_mul(2)),
            Kind::Format1(b) | Kind::Format2(b) => {
                let wide = matches!(self.charset.kind, Kind::Format2(_));
                if self.left == 0 {
                    let first = be::u16_at(b, self.at)?;
                    let left = trim(first, range_left(b, self.at, wide)?);
                    self.at = self.at.saturating_add(if wide { 4 } else { 3 });
                    self.first = u32::from(first);
                    self.left = left.saturating_add(1);
                }
                let sid = u16::try_from(self.first).ok();
                self.first = self.first.saturating_add(1);
                self.left = self.left.saturating_sub(1);
                sid
            }
        }
    }
}

/// A charset with the first glyph id of each of its ranges, for fast
/// lookups (ADR 0025); built by [`Charset::index_into`] over an array
/// the caller holds. Its answers always equal the [`Charset`] ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CharsetIndex<'a> {
    charset: Charset<'a>,
    /// The first glyph of each range, ascending.
    starts: &'a [u32],
}

impl<'a> CharsetIndex<'a> {
    /// The charset the index was built from.
    pub fn charset(&self) -> Charset<'a> {
        self.charset
    }

    /// Returns a cursor for fast sequential [`CharsetIndex::sid`] lookups.
    #[inline]
    pub fn cursor(&self) -> CharsetCursor<'a> {
        let c = &self.charset;
        let (range, start, end) =
            if matches!(c.kind, Kind::Format1(_) | Kind::Format2(_)) && c.num_glyphs > 0 {
                (usize::MAX, 0, 1)
            } else {
                (0, u32::MAX, 0)
            };
        CharsetCursor {
            index: *self,
            range,
            start,
            end,
            first: 0,
        }
    }

    /// [`Charset::sid`]: for formats 1 and 2, a binary search over the
    /// first glyphs of the ranges, then the range's first SID plus the
    /// glyph's place in the range (ranges cut at 0xFFFF as FreeType cuts
    /// them). Format 0 and the predefined charsets are read directly.
    #[inline]
    pub fn sid(&self, glyph: u32) -> Option<u16> {
        let c = &self.charset;
        if !matches!(c.kind, Kind::Format1(_) | Kind::Format2(_)) {
            return c.sid(glyph);
        }
        if glyph >= c.num_glyphs {
            return None;
        }
        if glyph == 0 {
            return Some(0);
        }
        let k = self
            .starts
            .partition_point(|&s| s <= glyph)
            .checked_sub(1)?;
        self.sid_in_range(k, glyph)
    }

    /// [`CharsetIndex::sid`] using `hint` as a starting range index for
    /// sequential or locally clustered queries, updating `hint` to the
    /// matched range.
    #[inline]
    pub fn sid_with_hint(&self, glyph: u32, hint: &mut usize) -> Option<u16> {
        let c = &self.charset;
        if !matches!(c.kind, Kind::Format1(_) | Kind::Format2(_)) {
            return c.sid(glyph);
        }
        if glyph >= c.num_glyphs {
            return None;
        }
        if glyph == 0 {
            return Some(0);
        }
        let k = *hint;
        let k = if let Some(&start) = self.starts.get(k) {
            if glyph >= start {
                let k1 = k.saturating_add(1);
                match self.starts.get(k1) {
                    None => k,
                    Some(&next) if glyph < next => k,
                    Some(_) => {
                        let k2 = k1.saturating_add(1);
                        if self.starts.get(k2).is_none_or(|&n2| glyph < n2) {
                            k1
                        } else {
                            let rest = self.starts.get(k2..).unwrap_or(&[]);
                            k1.saturating_add(rest.partition_point(|&s| s <= glyph))
                        }
                    }
                }
            } else {
                let prefix = self.starts.get(..k).unwrap_or(&[]);
                prefix.partition_point(|&s| s <= glyph).checked_sub(1)?
            }
        } else {
            self.starts
                .partition_point(|&s| s <= glyph)
                .checked_sub(1)?
        };
        *hint = k;
        self.sid_in_range(k, glyph)
    }

    #[inline]
    fn sid_in_range(&self, k: usize, glyph: u32) -> Option<u16> {
        let offset = glyph.checked_sub(*self.starts.get(k)?)?;
        let first = u32::from(range_first(&self.charset, k)?);
        u16::try_from(first.checked_add(offset)?).ok()
    }

    /// [`Charset::glyph`]: the first glyph whose SID is `sid`. For formats
    /// 1 and 2 the ranges are searched in order, in time in proportion to
    /// their number.
    pub fn glyph(&self, sid: u16) -> Option<u32> {
        let c = &self.charset;
        let Some((b, size, wide)) = c.ranges() else {
            return c.glyph(sid);
        };
        if c.num_glyphs == 0 {
            return None;
        }
        if sid == 0 {
            return Some(0);
        }
        self.starts.iter().enumerate().find_map(|(k, &start)| {
            let at = k.saturating_mul(size);
            let first = be::u16_at(b, at)?;
            let left = trim(first, range_left(b, at, wide)?);
            let offset = u32::from(sid.checked_sub(first)?);
            let glyph = start.checked_add(offset)?;
            (offset <= left && glyph < c.num_glyphs).then_some(glyph)
        })
    }
}

#[inline]
fn range_first(c: &Charset<'_>, k: usize) -> Option<u16> {
    let first = match c.kind {
        Kind::Format1(b) => b.as_chunks::<3>().0.get(k)?.first_chunk::<2>()?,
        Kind::Format2(b) => b.as_chunks::<4>().0.get(k)?.first_chunk::<2>()?,
        Kind::Predefined(_) | Kind::Format0(_) => return None,
    };
    Some(u16::from_be_bytes(*first))
}

/// A stateful cursor over a [`CharsetIndex`] for `O(1)` sequential
/// [`CharsetCursor::sid`] lookups.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CharsetCursor<'a> {
    index: CharsetIndex<'a>,
    range: usize,
    start: u32,
    end: u32,
    first: u16,
}

impl<'a> CharsetCursor<'a> {
    /// The index this cursor was created from.
    pub fn index(&self) -> CharsetIndex<'a> {
        self.index
    }

    /// [`CharsetIndex::sid`], caching the current range so ascending
    /// scans resolve without binary search.
    #[inline]
    pub fn sid(&mut self, glyph: u32) -> Option<u16> {
        if glyph >= self.start && glyph < self.end {
            #[allow(clippy::cast_possible_truncation)]
            return Some(
                self.first
                    .wrapping_add(glyph.wrapping_sub(self.start) as u16),
            );
        }
        self.sid_slow(glyph)
    }

    #[cold]
    fn sid_slow(&mut self, glyph: u32) -> Option<u16> {
        let c = &self.index.charset;
        if !matches!(c.kind, Kind::Format1(_) | Kind::Format2(_)) {
            return c.sid(glyph);
        }
        if glyph >= c.num_glyphs {
            return None;
        }
        if glyph == 0 {
            return Some(0);
        }
        let starts = self.index.starts;
        let k = if glyph >= self.end {
            let next_k = self.range.wrapping_add(1);
            let Some(&next_start) = starts.get(next_k) else {
                // Either still inside the final range past its 0xFFFF cap, or invalid.
                return None;
            };
            if glyph < next_start {
                return None;
            }
            let k2 = next_k.saturating_add(1);
            if starts.get(k2).is_none_or(|&n2| glyph < n2) {
                next_k
            } else {
                let rest = starts.get(k2..).unwrap_or(&[]);
                next_k.saturating_add(rest.partition_point(|&s| s <= glyph))
            }
        } else {
            let prefix = starts.get(..self.range).unwrap_or(&[]);
            prefix.partition_point(|&s| s <= glyph).checked_sub(1)?
        };
        let start = *starts.get(k)?;
        let first = range_first(c, k)?;
        let next_start = starts
            .get(k.saturating_add(1))
            .copied()
            .unwrap_or(c.num_glyphs)
            .min(c.num_glyphs);
        let max_end = start.saturating_add(0x1_0000_u32.saturating_sub(u32::from(first)));
        let end = next_start.min(max_end);
        self.range = k;
        self.start = start;
        self.end = end;
        self.first = first;
        if glyph >= start && glyph < end {
            #[allow(clippy::cast_possible_truncation)]
            Some(first.wrapping_add(glyph.wrapping_sub(start) as u16))
        } else {
            None
        }
    }
}
