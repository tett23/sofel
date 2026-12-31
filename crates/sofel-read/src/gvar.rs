//! The `gvar` and `GVAR` glyph variation tables (ADR 0027).
//!
//! Views borrow the table bytes and decode packed runs without allocation.
//! Specification: <https://learn.microsoft.com/typography/opentype/spec/gvar>

use crate::be::{self, to_u32, to_usize};
use crate::{Diagnostic, Kind, ReadError, Tag};
use sofel_simd::packed_deltas;

/// The standard glyph variations table tag.
pub const TAG: Tag = Tag::new(b"gvar");
/// The 24-bit glyph-count extension used with `GLYF`.
pub const GVAR_TAG: Tag = Tag::new(b"GVAR");

/// A borrowed glyph variations table, in either glyph-count format.
#[derive(Clone, Copy, Debug)]
pub struct Gvar<'a> {
    data: &'a [u8],
    tag: Tag,
    axes: u16,
    glyphs: u32,
    shared_count: u16,
    shared_at: usize,
    offsets_at: usize,
    data_at: usize,
    long_offsets: bool,
}

impl<'a> Gvar<'a> {
    /// Opens a `gvar` or `GVAR` table, checking the complete header, offset
    /// array, and shared tuple array. Glyph data is checked when accessed.
    pub fn new(data: &'a [u8], tag: Tag) -> Result<Self, ReadError> {
        let large = tag == GVAR_TAG;
        let header = if large { 21usize } else { 20 };
        let trunc = |needed: usize| ReadError::truncated(needed, data.len());
        let version = be::u32_at(data, 0).ok_or(trunc(header))?;
        if version != 0x0001_0000 {
            return Err(ReadError::UnknownVersion(version));
        }
        let axes = be::u16_at(data, 4).ok_or(trunc(header))?;
        let shared_count = be::u16_at(data, 6).ok_or(trunc(header))?;
        let shared_at = to_usize(be::u32_at(data, 8).ok_or(trunc(header))?);
        let glyphs = if large {
            be::u24_at(data, 12).ok_or(trunc(header))?
        } else {
            u32::from(be::u16_at(data, 12).ok_or(trunc(header))?)
        };
        let flags_at = if large { 15 } else { 14 };
        let long_offsets = be::u16_at(data, flags_at).ok_or(trunc(header))? & 1 != 0;
        let data_at = to_usize(be::u32_at(data, flags_at.saturating_add(2)).ok_or(trunc(header))?);
        let offset_size = if long_offsets { 4usize } else { 2 };
        let offsets_end = header
            .checked_add(
                to_usize(glyphs)
                    .checked_add(1)
                    .and_then(|n| n.checked_mul(offset_size))
                    .ok_or(trunc(usize::MAX))?,
            )
            .ok_or(trunc(usize::MAX))?;
        be::slice_at(data, header, offsets_end.saturating_sub(header)).ok_or(trunc(offsets_end))?;
        let shared_len = usize::from(axes)
            .checked_mul(usize::from(shared_count))
            .and_then(|n| n.checked_mul(2))
            .ok_or(trunc(usize::MAX))?;
        be::slice_at(data, shared_at, shared_len)
            .ok_or(trunc(shared_at.saturating_add(shared_len)))?;
        be::tail_at(data, data_at).ok_or(trunc(data_at))?;
        Ok(Self {
            data,
            tag,
            axes,
            glyphs,
            shared_count,
            shared_at,
            offsets_at: header,
            data_at,
            long_offsets,
        })
    }

    /// The table tag (`gvar` or `GVAR`).
    pub fn tag(&self) -> Tag {
        self.tag
    }
    /// The raw table bytes backing this `gvar`/`GVAR` view.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
    /// The number of variation axes.
    pub fn axis_count(&self) -> u16 {
        self.axes
    }
    /// The number of glyphs, up to 24 bits for `GVAR`.
    pub fn glyph_count(&self) -> u32 {
        self.glyphs
    }
    /// The number of shared peak tuples.
    pub fn shared_tuple_count(&self) -> u16 {
        self.shared_count
    }

    /// Shared peak tuple `i`.
    pub fn shared_tuple(&self, i: u16) -> Option<Tuple<'a>> {
        if i >= self.shared_count {
            return None;
        }
        let len = usize::from(self.axes).checked_mul(2)?;
        let at = self
            .shared_at
            .checked_add(usize::from(i).checked_mul(len)?)?;
        Some(Tuple {
            bytes: be::slice_at(self.data, at, len)?,
        })
    }

    /// Offset relative to the start of the glyph data array.
    pub fn glyph_offset(&self, glyph: u32) -> Option<usize> {
        if glyph > self.glyphs {
            return None;
        }
        let width = if self.long_offsets { 4usize } else { 2 };
        let at = self
            .offsets_at
            .checked_add(to_usize(glyph).checked_mul(width)?)?;
        if self.long_offsets {
            Some(to_usize(be::u32_at(self.data, at)?))
        } else {
            Some(usize::from(be::u16_at(self.data, at)?).checked_mul(2)?)
        }
    }

    /// Offset pair `(first, last)` relative to the start of the glyph data array.
    #[inline]
    fn glyph_offset_pair(&self, glyph: u32) -> Option<(usize, usize)> {
        if glyph >= self.glyphs {
            return None;
        }
        if self.long_offsets {
            let at = self
                .offsets_at
                .checked_add(to_usize(glyph).checked_mul(4)?)?;
            let &[a0, a1, a2, a3, b0, b1, b2, b3] = be::slice_at(self.data, at, 8)? else {
                return None;
            };
            Some((
                to_usize(u32::from_be_bytes([a0, a1, a2, a3])),
                to_usize(u32::from_be_bytes([b0, b1, b2, b3])),
            ))
        } else {
            let at = self
                .offsets_at
                .checked_add(to_usize(glyph).checked_mul(2)?)?;
            let &[a0, a1, b0, b1] = be::slice_at(self.data, at, 4)? else {
                return None;
            };
            Some((
                usize::from(u16::from_be_bytes([a0, a1])).wrapping_mul(2),
                usize::from(u16::from_be_bytes([b0, b1])).wrapping_mul(2),
            ))
        }
    }

    /// Variation data for a glyph. `None` means an empty or unreadable entry.
    pub fn glyph_data(&self, glyph: u32) -> Option<GlyphVariationData<'a>> {
        self.glyph_data_with(glyph, |_| false, |_| {})
    }

    /// [`Gvar::glyph_data`], which also gives `visit` each tuple variation
    /// as it checks them, except those with only a shared region whose index
    /// `skip` takes. What `visit` got means nothing without a result.
    #[inline]
    pub fn glyph_data_with(
        &self,
        glyph: u32,
        skip: impl Fn(u16) -> bool,
        visit: impl FnMut(TupleAt),
    ) -> Option<GlyphVariationData<'a>> {
        self.try_glyph_data_with(glyph, skip, visit).ok().flatten()
    }

    /// Like [`Gvar::glyph_data_with`], distinguishing an empty or out-of-range
    /// glyph (`Ok(None)`) from broken glyph variation data (`Err`).
    #[inline]
    pub fn try_glyph_data_with(
        &self,
        glyph: u32,
        skip: impl Fn(u16) -> bool,
        visit: impl FnMut(TupleAt),
    ) -> Result<Option<GlyphVariationData<'a>>, ReadError> {
        if glyph >= self.glyphs {
            return Ok(None);
        }
        let (first, last) = self
            .glyph_offset_pair(glyph)
            .ok_or(ReadError::OutOfBounds)?;
        if first == last {
            return Ok(None);
        }
        if first > last {
            return Err(ReadError::InvalidValue);
        }
        let at = self
            .data_at
            .checked_add(first)
            .ok_or(ReadError::OutOfBounds)?;
        let bytes =
            be::slice_at(self.data, at, last.wrapping_sub(first)).ok_or(ReadError::OutOfBounds)?;
        GlyphVariationData::new(bytes, self.axes, self.tag == GVAR_TAG, skip, visit)
            .map(Some)
            .ok_or(ReadError::InvalidValue)
    }

    /// Begins a single-pass scan of `glyph`'s tuple variations without
    /// allocating or staging intermediate headers.
    ///
    /// Returns `Ok(None)` when `glyph` has no variation data (out of range or
    /// empty slice), or `Err` on malformed headers or shared point numbers.
    #[inline]
    pub fn scan_tuples(&self, glyph: u32) -> Result<Option<TupleScanner<'a>>, ReadError> {
        if glyph >= self.glyphs {
            return Ok(None);
        }
        let (first, last) = self
            .glyph_offset_pair(glyph)
            .ok_or(ReadError::OutOfBounds)?;
        if first == last {
            return Ok(None);
        }
        if first > last {
            return Err(ReadError::InvalidValue);
        }
        let at = self
            .data_at
            .checked_add(first)
            .ok_or(ReadError::OutOfBounds)?;
        let bytes =
            be::slice_at(self.data, at, last.wrapping_sub(first)).ok_or(ReadError::OutOfBounds)?;
        let large = self.tag == GVAR_TAG;
        let count_flags = be::u16_at(bytes, 0).ok_or(ReadError::InvalidValue)?;
        let header_at = if large { 5usize } else { 4 };
        let data_at = if large {
            to_usize(be::u24_at(bytes, 2).ok_or(ReadError::InvalidValue)?)
        } else {
            usize::from(be::u16_at(bytes, 2).ok_or(ReadError::InvalidValue)?)
        };
        be::tail_at(bytes, data_at).ok_or(ReadError::InvalidValue)?;
        let tuple_len = usize::from(self.axes)
            .checked_mul(2)
            .ok_or(ReadError::InvalidValue)?;
        let mut data = data_at;
        let shared_points = if count_flags & 0x8000 != 0 {
            if be::u8_at(bytes, data) == Some(0) {
                data = data.checked_add(1).ok_or(ReadError::InvalidValue)?;
                Some(PackedPoints {
                    runs: &[],
                    count: 0,
                    all: true,
                })
            } else {
                let (points, used) =
                    PackedPoints::parse(be::tail_at(bytes, data).ok_or(ReadError::InvalidValue)?)
                        .ok_or(ReadError::InvalidValue)?;
                data = data.checked_add(used).ok_or(ReadError::InvalidValue)?;
                Some(points)
            }
        } else {
            None
        };
        let headers = bytes
            .get(header_at..data_at)
            .ok_or(ReadError::InvalidValue)?;
        Ok(Some(TupleScanner {
            bytes,
            headers,
            shared_points,
            tuple_len,
            data,
            remaining: usize::from(count_flags & 0x0fff),
            saw_private: false,
        }))
    }

    /// Streams active tuple variations of `glyph` in one pass, skipping tuples
    /// whose region scalar satisfies `is_zero` without staging intermediate
    /// headers or re-slicing tuple data.
    ///
    /// Returns `Ok(false)` when `glyph` has no variation data (out of range or
    /// empty slice), `Ok(true)` after validating all headers and data bounds
    /// and calling `visit` for every tuple with a non-zero scalar, or `Err` on
    /// malformed data (`bad_data()`) or a visitor error.
    #[inline]
    pub fn try_for_each_tuple<S: Copy, E>(
        &self,
        glyph: u32,
        shared: &[S],
        is_zero: impl Fn(S) -> bool,
        mut eval: impl FnMut(&Tuple<'a>, Option<(&Tuple<'a>, &Tuple<'a>)>) -> S,
        mut visit: impl FnMut(Option<PackedPoints<'a>>, &'a [u8], bool, S) -> Result<(), E>,
        bad_data: impl Fn() -> E,
    ) -> Result<bool, E> {
        let Some(mut scanner) = self.scan_tuples(glyph).map_err(|_| bad_data())? else {
            return Ok(false);
        };
        let shared_points = scanner.shared_points();
        while let Some((tuple_bytes, private, scalar)) = scanner
            .next_active(self, shared, &is_zero, &mut eval)
            .map_err(|_| bad_data())?
        {
            visit(shared_points, tuple_bytes, private, scalar)?;
        }
        Ok(true)
    }
}

/// One active tuple returned by [`TupleScanner::next_active`]: serialized data,
/// whether it carries private point numbers, and its region scalar.
pub type ActiveTuple<'a, S> = (&'a [u8], bool, S);

/// Single-pass scanner over a glyph's tuple variation headers and data.
#[derive(Clone, Copy, Debug)]
pub struct TupleScanner<'a> {
    bytes: &'a [u8],
    headers: &'a [u8],
    shared_points: Option<PackedPoints<'a>>,
    tuple_len: usize,
    data: usize,
    remaining: usize,
    saw_private: bool,
}

impl<'a> TupleScanner<'a> {
    /// Shared point numbers of this glyph, if any.
    #[inline]
    pub fn shared_points(&self) -> Option<PackedPoints<'a>> {
        self.shared_points
    }

    /// Returns whether any tuple header already scanned by [`Self::next_active`]
    /// declared private point numbers (`0x2000` flag).
    #[inline]
    pub fn saw_private(&self) -> bool {
        self.saw_private
    }

    /// Returns whether any remaining tuple header in this glyph declares
    /// private point numbers (`0x2000` flag).
    #[inline]
    pub fn remaining_has_private_points(&self) -> bool {
        self.remaining != 0 && self.scan_remaining_private_points()
    }

    #[inline(never)]
    fn scan_remaining_private_points(&self) -> bool {
        let mut headers = self.headers;
        let mut rem = self.remaining;
        while rem != 0 {
            while rem >= 4
                && let Some((chunk, rest)) = headers.split_first_chunk::<16>()
            {
                let [c0, c1] = chunk.as_chunks::<8>().0 else {
                    break;
                };
                let w0 = u64::from_be_bytes(*c0);
                let w1 = u64::from_be_bytes(*c1);
                if (w0 | w1) & 0x0000_e000_0000_e000 != 0 {
                    break;
                }
                headers = rest;
                rem = rem.wrapping_sub(4);
            }
            if rem == 0 {
                break;
            }
            rem = rem.wrapping_sub(1);
            let &[_, _, i0, i1, ref rest @ ..] = headers else {
                return false;
            };
            let index = u16::from_be_bytes([i0, i1]);
            if index & 0x2000 != 0 {
                return true;
            }
            if index & 0xc000 == 0 {
                headers = rest;
            } else {
                let embedded = index & 0x8000 != 0;
                let has_inter = index & 0x4000 != 0;
                let extra =
                    usize::from(embedded).wrapping_add(usize::from(has_inter).wrapping_mul(2));
                let Some(coord_len) = extra.checked_mul(self.tuple_len) else {
                    return false;
                };
                let Some(after) = rest.get(coord_len..) else {
                    return false;
                };
                headers = after;
            }
        }
        false
    }

    /// Advances to the next tuple whose region scalar does not satisfy
    /// `is_zero`, validating headers and data bounds in a single pass.
    #[inline]
    pub fn next_active<S: Copy>(
        &mut self,
        table: &Gvar<'a>,
        shared: &[S],
        is_zero: impl Fn(S) -> bool,
        mut eval: impl FnMut(&Tuple<'a>, Option<(&Tuple<'a>, &Tuple<'a>)>) -> S,
    ) -> Result<Option<ActiveTuple<'a, S>>, ReadError> {
        while self.remaining != 0 {
            while self.remaining >= 4
                && let Some((chunk, rest)) = self.headers.split_first_chunk::<16>()
            {
                let [c0, c1] = chunk.as_chunks::<8>().0 else {
                    break;
                };
                let w0 = u64::from_be_bytes(*c0);
                let w1 = u64::from_be_bytes(*c1);
                if (w0 | w1) & 0x0000_c000_0000_c000 != 0 {
                    break;
                }
                let k0 = usize::try_from((w0 >> 32) & 0x0fff).unwrap_or(usize::MAX);
                let k1 = usize::try_from(w0 & 0x0fff).unwrap_or(usize::MAX);
                let k2 = usize::try_from((w1 >> 32) & 0x0fff).unwrap_or(usize::MAX);
                let k3 = usize::try_from(w1 & 0x0fff).unwrap_or(usize::MAX);
                let (Some(&sc0), Some(&sc1), Some(&sc2), Some(&sc3)) = (
                    shared.get(k0),
                    shared.get(k1),
                    shared.get(k2),
                    shared.get(k3),
                ) else {
                    break;
                };
                if !(is_zero(sc0) && is_zero(sc1) && is_zero(sc2) && is_zero(sc3)) {
                    break;
                }
                let total_u64 = (w0 >> 48)
                    .wrapping_add((w0 >> 16) & 0xffff)
                    .wrapping_add(w1 >> 48)
                    .wrapping_add((w1 >> 16) & 0xffff);
                let Ok(total) = usize::try_from(total_u64) else {
                    break;
                };
                if total > self.bytes.len().saturating_sub(self.data) {
                    break;
                }
                self.data = self.data.wrapping_add(total);
                self.headers = rest;
                self.saw_private |= (w0 | w1) & 0x0000_2000_0000_2000 != 0;
                self.remaining = self.remaining.wrapping_sub(4);
            }
            if self.remaining == 0 {
                break;
            }
            self.remaining = self.remaining.wrapping_sub(1);
            let &[s0, s1, i0, i1, ref rest @ ..] = self.headers else {
                self.remaining = 0;
                return Err(ReadError::InvalidValue);
            };
            let size = u16::from_be_bytes([s0, s1]);
            let index = u16::from_be_bytes([i0, i1]);
            self.saw_private |= index & 0x2000 != 0;
            let data = self.data;
            let next_data = data
                .checked_add(usize::from(size))
                .ok_or(ReadError::InvalidValue)?;
            if next_data > self.bytes.len() {
                self.remaining = 0;
                return Err(ReadError::InvalidValue);
            }
            self.data = next_data;
            let scalar = if index & 0xc000 == 0 {
                self.headers = rest;
                let shared_index = index & 0x0fff;
                if let Some(&s) = shared.get(usize::from(shared_index)) {
                    s
                } else {
                    let peak = table
                        .shared_tuple(shared_index)
                        .ok_or(ReadError::InvalidValue)?;
                    eval(&peak, None)
                }
            } else {
                let embedded = index & 0x8000 != 0;
                let has_inter = index & 0x4000 != 0;
                let extra =
                    usize::from(embedded).wrapping_add(usize::from(has_inter).wrapping_mul(2));
                let coord_len = extra
                    .checked_mul(self.tuple_len)
                    .ok_or(ReadError::InvalidValue)?;
                let (coord_bytes, after) = rest
                    .split_at_checked(coord_len)
                    .ok_or(ReadError::InvalidValue)?;
                self.headers = after;
                let (peak_tuple, inter_bytes) = if embedded {
                    let (peak_bytes, rem) = coord_bytes
                        .split_at_checked(self.tuple_len)
                        .ok_or(ReadError::InvalidValue)?;
                    (Tuple { bytes: peak_bytes }, rem)
                } else {
                    (
                        table
                            .shared_tuple(index & 0x0fff)
                            .ok_or(ReadError::InvalidValue)?,
                        coord_bytes,
                    )
                };
                let intermediate = if has_inter {
                    let (start_bytes, end_bytes) = inter_bytes
                        .split_at_checked(self.tuple_len)
                        .ok_or(ReadError::InvalidValue)?;
                    Some((Tuple { bytes: start_bytes }, Tuple { bytes: end_bytes }))
                } else {
                    None
                };
                eval(&peak_tuple, intermediate.as_ref().map(|(s, e)| (s, e)))
            };
            if !is_zero(scalar) {
                let tuple_bytes = self
                    .bytes
                    .get(data..next_data)
                    .ok_or(ReadError::InvalidValue)?;
                return Ok(Some((tuple_bytes, index & 0x2000 != 0, scalar)));
            }
        }
        Ok(None)
    }
}

/// Where a tuple variation is in its glyph's data.
#[derive(Clone, Copy, Debug)]
pub struct TupleAt {
    header: usize,
    data: usize,
    size: u16,
    index: u16,
}

impl TupleAt {
    /// The shared peak tuple that alone gives the region: no embedded peak
    /// and no intermediate region.
    #[inline]
    pub fn shared_region(&self) -> Option<u16> {
        (self.index & 0xc000 == 0).then_some(self.index & 0x0fff)
    }
}

/// A normalized 2.14 tuple, with one coordinate per axis.
#[derive(Clone, Copy, Debug)]
pub struct Tuple<'a> {
    bytes: &'a [u8],
}

impl<'a> Tuple<'a> {
    /// The number of axes.
    pub fn len(&self) -> usize {
        self.bytes.len() / 2
    }
    /// Whether there are no axes.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
    /// Raw big-endian 2.14 coordinate pairs for each axis.
    #[inline]
    pub fn coords(&self) -> &'a [[u8; 2]] {
        self.bytes.as_chunks::<2>().0
    }
    /// Raw 2.14 coordinate of axis `i`.
    pub fn axis(&self, i: usize) -> Option<i16> {
        be::i16_at(self.bytes, i.checked_mul(2)?)
    }
}

/// One glyph's tuple headers and serialized variation data.
#[derive(Clone, Copy, Debug)]
pub struct GlyphVariationData<'a> {
    bytes: &'a [u8],
    axes: u16,
    count: u16,
    shared_points: Option<PackedPoints<'a>>,
    /// Whether any tuple has a private point list.
    private_points: bool,
    data_at: usize,
    /// The serialized data of the first tuple, after the shared points.
    tuples_at: usize,
    header_at: usize,
}

impl<'a> GlyphVariationData<'a> {
    #[inline]
    fn new(
        bytes: &'a [u8],
        axes: u16,
        large: bool,
        skip: impl Fn(u16) -> bool,
        visit: impl FnMut(TupleAt),
    ) -> Option<Self> {
        let count_flags = be::u16_at(bytes, 0)?;
        let header_at = if large { 5 } else { 4 };
        let data_at = if large {
            to_usize(be::u24_at(bytes, 2)?)
        } else {
            usize::from(be::u16_at(bytes, 2)?)
        };
        Self::from_offsets(bytes, axes, count_flags, header_at, data_at, skip, visit)
    }

    /// Read the tuple store from a complete version 1.0 control value
    /// variation table. Its data offset includes the four version bytes.
    pub fn from_cvar(bytes: &'a [u8], axes: u16) -> Option<Self> {
        (be::u32_at(bytes, 0)? == 0x0001_0000).then_some(())?;
        Self::from_offsets(
            bytes,
            axes,
            be::u16_at(bytes, 4)?,
            8,
            usize::from(be::u16_at(bytes, 6)?),
            |_| false,
            |_| {},
        )
    }

    #[inline]
    fn from_offsets(
        bytes: &'a [u8],
        axes: u16,
        count_flags: u16,
        header_at: usize,
        data_at: usize,
        skip: impl Fn(u16) -> bool,
        mut visit: impl FnMut(TupleAt),
    ) -> Option<Self> {
        be::tail_at(bytes, data_at)?;
        let mut this = Self {
            bytes,
            axes,
            count: count_flags & 0x0fff,
            shared_points: None,
            private_points: false,
            data_at,
            tuples_at: data_at,
            header_at,
        };
        let tuple_len = usize::from(axes).checked_mul(2)?;
        let mut data = data_at;
        if count_flags & 0x8000 != 0 {
            let (points, used) = PackedPoints::parse(be::tail_at(bytes, data)?)?;
            data = data.checked_add(used)?;
            this.shared_points = Some(points);
            this.tuples_at = data;
        }
        // The headers end before the data.
        let mut headers = bytes.get(header_at..data_at)?;
        let mut remaining = usize::from(this.count);
        let mut all_indices = 0u16;
        while remaining != 0 {
            remaining = remaining.wrapping_sub(1);
            let &[s0, s1, i0, i1, ref rest @ ..] = headers else {
                return None;
            };
            let size = u16::from_be_bytes([s0, s1]);
            let index = u16::from_be_bytes([i0, i1]);
            all_indices |= index;
            if index & 0xc000 == 0 {
                if !skip(index & 0x0fff) {
                    visit(TupleAt {
                        header: data_at.wrapping_sub(headers.len()),
                        data,
                        size,
                        index,
                    });
                }
                headers = rest;
            } else {
                visit(TupleAt {
                    header: data_at.wrapping_sub(headers.len()),
                    data,
                    size,
                    index,
                });
                let extra = usize::from(index >> 15)
                    .wrapping_add(usize::from((index >> 14) & 1).wrapping_mul(2));
                headers = rest.get(extra.checked_mul(tuple_len)?..)?;
            }
            data = data.checked_add(usize::from(size))?;
        }
        this.private_points = all_indices & 0x2000 != 0;
        (data <= bytes.len()).then_some(this)
    }

    /// The tuple variation that [`Gvar::glyph_data_with`] visited.
    pub fn tuple_visited(&self, at: TupleAt) -> Option<TupleVariation<'a>> {
        self.tuple_at(at.header, at.data, usize::from(at.size), at.index)
    }

    /// [`TupleVariation::data`] and [`TupleVariation::private_points`] of
    /// [`GlyphVariationData::tuple_visited`], without its region. `None` if
    /// the data is not in the table.
    #[inline]
    pub fn visited_data(&self, at: TupleAt) -> Option<(&'a [u8], bool)> {
        let data = be::slice_at(self.bytes, at.data, usize::from(at.size))?;
        Some((data, at.index & 0x2000 != 0))
    }

    fn header(&self, at: usize) -> Option<(usize, usize, u16)> {
        let size = usize::from(be::u16_at(self.bytes, at)?);
        let index = be::u16_at(self.bytes, at.checked_add(2)?)?;
        let tuple_len = usize::from(self.axes).checked_mul(2)?;
        let count = usize::from(index & 0x8000 != 0)
            .saturating_add(2usize.saturating_mul(usize::from(index & 0x4000 != 0)));
        let next = at
            .checked_add(4)?
            .checked_add(count.checked_mul(tuple_len)?)?;
        be::slice_at(self.bytes, at, next.checked_sub(at)?)?;
        Some((next, size, index))
    }

    /// Number of tuple variation records.
    pub fn tuple_count(&self) -> u16 {
        self.count
    }
    /// Whether a shared point-number list starts the serialized data.
    pub fn has_shared_points(&self) -> bool {
        self.shared_points.is_some()
    }
    /// Shared point numbers, if present.
    pub fn shared_points(&self) -> Option<PackedPoints<'a>> {
        self.shared_points
    }

    /// Whether any tuple variation record in this glyph has a private point list.
    pub fn has_private_points(&self) -> bool {
        self.private_points
    }

    /// Tuple variations in serialized order, without restarting the header scan.
    pub fn tuples(&self) -> TupleVariations<'a> {
        TupleVariations {
            glyph: *self,
            header_at: self.header_at,
            data_at: Some(self.tuples_at),
            remaining: self.count,
        }
    }

    fn tuple_at(
        &self,
        header: usize,
        data: usize,
        size: usize,
        index: u16,
    ) -> Option<TupleVariation<'a>> {
        let bytes = be::slice_at(self.bytes, data, size)?;
        let coordinate_at = header.checked_add(4)?;
        let coordinate_len = usize::from(self.axes).checked_mul(2)?;
        let embedded = index & 0x8000 != 0;
        let peak = if embedded {
            Some(Tuple {
                bytes: be::slice_at(self.bytes, coordinate_at, coordinate_len)?,
            })
        } else {
            None
        };
        let mid = coordinate_at.checked_add(if embedded { coordinate_len } else { 0 })?;
        let intermediate = if index & 0x4000 != 0 {
            Some((
                Tuple {
                    bytes: be::slice_at(self.bytes, mid, coordinate_len)?,
                },
                Tuple {
                    bytes: be::slice_at(
                        self.bytes,
                        mid.checked_add(coordinate_len)?,
                        coordinate_len,
                    )?,
                },
            ))
        } else {
            None
        };
        Some(TupleVariation {
            bytes,
            index,
            peak,
            intermediate,
        })
    }

    /// Tuple variation `i`, with its own serialized-data slice.
    pub fn tuple(&self, i: u16) -> Option<TupleVariation<'a>> {
        if i >= self.count {
            return None;
        }
        let mut header = self.header_at;
        let mut data = self.tuples_at;
        for k in 0..=i {
            let (next, size, index) = self.header(header)?;
            if k == i {
                return self.tuple_at(header, data, size, index);
            }
            header = next;
            data = data.checked_add(size)?;
        }
        None
    }
}

/// Borrowed iterator over a glyph's tuple variations.
pub struct TupleVariations<'a> {
    glyph: GlyphVariationData<'a>,
    header_at: usize,
    data_at: Option<usize>,
    remaining: u16,
}

impl<'a> Iterator for TupleVariations<'a> {
    type Item = Option<TupleVariation<'a>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        self.remaining = self.remaining.saturating_sub(1);
        let tuple = (|| {
            let data = self.data_at?;
            let (next, size, index) = self.glyph.header(self.header_at)?;
            let tuple = self.glyph.tuple_at(self.header_at, data, size, index)?;
            self.header_at = next;
            self.data_at = data.checked_add(size);
            Some(tuple)
        })();
        if tuple.is_none() {
            self.remaining = 0;
        }
        Some(tuple)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = usize::from(self.remaining);
        (0, Some(remaining))
    }
}

impl<'a> TupleVariations<'a> {
    /// Advances to the next active tuple variation, skipping `TupleVariation`
    /// byte and tuple slicing for tuples whose scalar is zero.
    pub fn next_with_scalar<S: Copy>(
        &mut self,
        table: &Gvar<'a>,
        shared: &[S],
        is_zero: fn(S) -> bool,
        mut eval: impl FnMut(Tuple<'a>, Option<(Tuple<'a>, Tuple<'a>)>) -> S,
    ) -> Option<Result<(TupleVariation<'a>, S), ()>> {
        let tuple_len = usize::from(self.glyph.axes).checked_mul(2)?;
        while self.remaining != 0 {
            self.remaining = self.remaining.saturating_sub(1);
            let Some(data) = self.data_at else {
                self.remaining = 0;
                return Some(Err(()));
            };
            let header = self.header_at;
            let Some(size) = be::u16_at(self.glyph.bytes, header).map(usize::from) else {
                self.remaining = 0;
                return Some(Err(()));
            };
            let Some(index) = be::u16_at(self.glyph.bytes, header.saturating_add(2)) else {
                self.remaining = 0;
                return Some(Err(()));
            };
            let embedded = index & 0x8000 != 0;
            let has_inter = index & 0x4000 != 0;
            let extra =
                usize::from(embedded).saturating_add(2usize.saturating_mul(usize::from(has_inter)));
            let Some(next_header) = header
                .checked_add(4)
                .and_then(|h| h.checked_add(extra.checked_mul(tuple_len)?))
            else {
                self.remaining = 0;
                return Some(Err(()));
            };
            if next_header > self.glyph.data_at {
                self.remaining = 0;
                return Some(Err(()));
            }
            let next_data = data.checked_add(size);
            self.header_at = next_header;
            self.data_at = next_data;

            if !embedded
                && !has_inter
                && let Some(&scalar) = shared.get(usize::from(index & 0x0fff))
            {
                if is_zero(scalar) {
                    continue;
                }
                let Some(bytes) = be::slice_at(self.glyph.bytes, data, size) else {
                    self.remaining = 0;
                    return Some(Err(()));
                };
                return Some(Ok((
                    TupleVariation {
                        bytes,
                        index,
                        peak: None,
                        intermediate: None,
                    },
                    scalar,
                )));
            }

            let coordinate_at = header.saturating_add(4);
            let peak = if embedded {
                let Some(slice) = be::slice_at(self.glyph.bytes, coordinate_at, tuple_len) else {
                    self.remaining = 0;
                    return Some(Err(()));
                };
                Some(Tuple { bytes: slice })
            } else {
                None
            };
            let resolved_peak = match peak.or_else(|| table.shared_tuple(index & 0x0fff)) {
                Some(p) => p,
                None => {
                    self.remaining = 0;
                    return Some(Err(()));
                }
            };
            let intermediate = if has_inter {
                let mid = coordinate_at.saturating_add(if embedded { tuple_len } else { 0 });
                let Some(start) = be::slice_at(self.glyph.bytes, mid, tuple_len) else {
                    self.remaining = 0;
                    return Some(Err(()));
                };
                let Some(end) =
                    be::slice_at(self.glyph.bytes, mid.saturating_add(tuple_len), tuple_len)
                else {
                    self.remaining = 0;
                    return Some(Err(()));
                };
                Some((Tuple { bytes: start }, Tuple { bytes: end }))
            } else {
                None
            };
            let scalar = eval(resolved_peak, intermediate);
            if is_zero(scalar) {
                continue;
            }
            let Some(bytes) = be::slice_at(self.glyph.bytes, data, size) else {
                self.remaining = 0;
                return Some(Err(()));
            };
            return Some(Ok((
                TupleVariation {
                    bytes,
                    index,
                    peak,
                    intermediate,
                },
                scalar,
            )));
        }
        None
    }
}

#[cfg(test)]
mod tuple_iteration_tests {
    use super::GlyphVariationData;

    #[test]
    #[allow(clippy::unwrap_used)]
    fn adr0047_i5_tuple_cursors_only_advance() {
        let bytes = [
            0, 2, 0, 12, // two tuples, data begins after the two headers
            0, 2, 0, 0, // first two-byte data slice
            0, 2, 0, 0, // second two-byte data slice
            0xaa, 0xbb, 0xcc, 0xdd,
        ];
        let glyph = GlyphVariationData::new(&bytes, 1, false, |_| false, |_| {}).unwrap();
        let mut tuples = glyph.tuples();
        assert_eq!((tuples.header_at, tuples.data_at), (4, Some(12)));
        assert_eq!(tuples.next().unwrap().unwrap().data(), &[0xaa, 0xbb]);
        assert_eq!((tuples.header_at, tuples.data_at), (8, Some(14)));
        assert_eq!(tuples.next().unwrap().unwrap().data(), &[0xcc, 0xdd]);
        assert_eq!((tuples.header_at, tuples.data_at), (12, Some(16)));
        assert!(tuples.next().is_none());
    }
}

/// A glyph tuple's peak, optional intermediate region, point list and deltas.
#[derive(Clone, Copy, Debug)]
pub struct TupleVariation<'a> {
    bytes: &'a [u8],
    index: u16,
    peak: Option<Tuple<'a>>,
    intermediate: Option<(Tuple<'a>, Tuple<'a>)>,
}

impl<'a> TupleVariation<'a> {
    /// Index of a shared peak tuple, if no peak is embedded.
    pub fn shared_peak_index(&self) -> Option<u16> {
        self.peak.is_none().then_some(self.index & 0x0fff)
    }
    /// Embedded peak tuple.
    pub fn embedded_peak(&self) -> Option<Tuple<'a>> {
        self.peak
    }
    /// Optional start and end tuples of an intermediate region.
    pub fn intermediate(&self) -> Option<(Tuple<'a>, Tuple<'a>)> {
        self.intermediate
    }
    /// Whether point numbers are private to this tuple.
    pub fn private_points(&self) -> bool {
        self.index & 0x2000 != 0
    }
    /// Serialized point and delta bytes for this tuple.
    pub fn data(&self) -> &'a [u8] {
        self.bytes
    }
    /// The private point list, if present. Without one, use the glyph's
    /// shared point list; without either, deltas cover all points.
    pub fn points(&self) -> Option<PackedPoints<'a>> {
        self.private_points()
            .then(|| PackedPoints::parse(self.bytes).map(|p| p.0))
            .flatten()
    }

    /// Decode the single delta run used for control values. A private
    /// point list overrides the list shared by all tuples.
    pub fn cvt_deltas(
        &self,
        cvt_count: usize,
        shared: Option<PackedPoints<'a>>,
    ) -> Option<PackedDeltas<'a>> {
        let (points, start) = if self.private_points() {
            let (points, used) = PackedPoints::parse(self.bytes)?;
            (Some(points), used)
        } else {
            (shared, 0)
        };
        let count = points
            .filter(|p| !p.is_all())
            .map_or(cvt_count, |p| p.len());
        let bytes = be::tail_at(self.bytes, start)?;
        let (values, used) = PackedDeltas::parse(bytes, count)?;
        (bytes.len() == used).then_some(values)
    }

    /// Decode the x and y delta runs for a glyph with `point_count` outline
    /// and phantom points. The shared point list is ignored when this tuple
    /// has a private list. Returns `None` for an invalid point number, delta
    /// count, or serialized-data length.
    pub fn deltas(
        &self,
        point_count: usize,
        shared_points: Option<PackedPoints<'a>>,
    ) -> Option<(PackedDeltas<'a>, PackedDeltas<'a>)> {
        let (points, point_bytes) = if self.private_points() {
            let (points, bytes) = PackedPoints::parse(self.bytes)?;
            (Some(points), bytes)
        } else {
            (shared_points, 0)
        };
        let count = match points {
            Some(points) if !points.is_all() => {
                if points
                    .iter()
                    .any(|point| usize::try_from(point).ok().is_none_or(|i| i >= point_count))
                {
                    return None;
                }
                points.len()
            }
            _ => point_count,
        };
        let bytes = be::tail_at(self.bytes, point_bytes)?;
        let (x, used_x) = PackedDeltas::parse(bytes, count)?;
        let (y, used_y) = PackedDeltas::parse(be::tail_at(bytes, used_x)?, count)?;
        (point_bytes.checked_add(used_x)?.checked_add(used_y)? == self.bytes.len())
            .then_some((x, y))
    }
}

/// Packed point numbers, including the all-points sentinel.
#[derive(Clone, Copy, Debug)]
pub struct PackedPoints<'a> {
    runs: &'a [u8],
    count: u16,
    all: bool,
}

impl<'a> PackedPoints<'a> {
    /// Parses the complete point-number block, returning bytes consumed.
    #[inline]
    pub fn parse(data: &'a [u8]) -> Option<(Self, usize)> {
        let first = be::u8_at(data, 0)?;
        let (count, mut at) = if first & 0x80 != 0 {
            (
                u16::from(first & 0x7f)
                    .checked_mul(256)?
                    .checked_add(u16::from(be::u8_at(data, 1)?))?,
                2usize,
            )
        } else {
            (u16::from(first), 1usize)
        };
        if count == 0 {
            return Some((
                Self {
                    runs: &[],
                    count,
                    all: true,
                },
                at,
            ));
        }
        let start = at;
        let mut read = 0usize;
        while read < usize::from(count) {
            let control = be::u8_at(data, at)?;
            at = at.checked_add(1)?;
            let n = usize::from(control & 0x7f).wrapping_add(1);
            if n > usize::from(count).wrapping_sub(read) {
                return None;
            }
            let width = if control & 0x80 != 0 { 2usize } else { 1 };
            // At most 32767 point deltas of 16 bits fit in u32 without overflow.
            at = at.checked_add(n.checked_mul(width)?)?;
            be::tail_at(data, at)?;
            read = read.wrapping_add(n);
        }
        Some((
            Self {
                runs: be::slice_at(data, start, at.wrapping_sub(start))?,
                count,
                all: false,
            },
            at,
        ))
    }
    /// Decodes all point numbers into `out`, whose length must equal [`Self::len`].
    #[inline]
    pub fn read_into(&self, out: &mut [u32]) -> Option<()> {
        if self.all {
            return out.is_empty().then_some(());
        }
        if out.len() != usize::from(self.count) {
            return None;
        }
        decode_packed_point_runs(self.runs, out).map(|_| ())
    }
    /// Whether the count's zero sentinel denotes all points.
    pub fn is_all(&self) -> bool {
        self.all
    }
    /// Number of explicit point numbers.
    pub fn len(&self) -> usize {
        usize::from(self.count)
    }
    /// Whether the explicit list is empty (the all-points case).
    pub fn is_empty(&self) -> bool {
        self.all
    }
    /// Decodes points in order without allocating.
    pub fn iter(&self) -> PointIter<'a> {
        PointIter {
            data: self.runs,
            at: 0,
            remaining: usize::from(self.count),
            run: 0,
            words: false,
            point: 0,
        }
    }
}

/// The number of point numbers in the packed list at the start of `data`
/// (0: all points), and the header byte count (1 or 2).
#[inline]
pub fn packed_point_header(data: &[u8]) -> Option<(usize, usize)> {
    let first = be::u8_at(data, 0)?;
    if first & 0x80 != 0 {
        Some((
            usize::from(u16::from_be_bytes([first & 0x7f, be::u8_at(data, 1)?])),
            2,
        ))
    } else {
        Some((usize::from(first), 1))
    }
}

/// The number of point numbers in the packed list at the start of `data`
/// (0: all points), before anything else of it is read.
#[inline]
pub fn packed_point_count(data: &[u8]) -> Option<usize> {
    packed_point_header(data).map(|(count, _)| count)
}

/// Decodes packed point runs into `out`, returning the run bytes consumed.
#[inline]
fn decode_packed_point_runs(runs: &[u8], mut out: &mut [u32]) -> Option<usize> {
    let mut at = 0usize;
    let mut point = 0u32;
    while !out.is_empty() {
        let control = be::u8_at(runs, at)?;
        at = at.checked_add(1)?;
        let n = usize::from(control & 0x7f).saturating_add(1);
        let (run, rest) = out.split_at_mut_checked(n)?;
        if control & 0x80 != 0 {
            let len = n.checked_mul(2)?;
            let words = be::slice_at(runs, at, len)?.as_chunks::<2>().0;
            for (o, w) in run.iter_mut().zip(words) {
                // At most 32767 numbers of 16 bits.
                point = point.wrapping_add(u32::from(u16::from_be_bytes(*w)));
                *o = point;
            }
            at = at.checked_add(len)?;
        } else {
            for (o, b) in run.iter_mut().zip(be::slice_at(runs, at, n)?) {
                point = point.wrapping_add(u32::from(*b));
                *o = point;
            }
            at = at.checked_add(n)?;
        }
        out = rest;
    }
    Some(at)
}

/// Reads the packed list at the start of `data` into `out`, which must
/// have [`packed_point_count`] entries, and returns the bytes used. Fails
/// where [`PackedPoints::parse`] does. The numbers never decrease.
#[inline]
pub fn read_packed_points(data: &[u8], out: &mut [u32]) -> Option<usize> {
    let header = if be::u8_at(data, 0)? & 0x80 != 0 {
        be::u8_at(data, 1)?;
        2usize
    } else {
        1
    };
    read_packed_points_body(data, header, out)
}

/// Decodes the run body after a `header`-byte point count obtained from
/// [`packed_point_header`], returning total bytes consumed from `data`.
#[inline]
pub fn read_packed_points_body(data: &[u8], header: usize, out: &mut [u32]) -> Option<usize> {
    let used = decode_packed_point_runs(be::tail_at(data, header)?, out)?;
    header.checked_add(used)
}

/// Reads packed deltas from the start of `data` until `out` is full, and
/// returns the bytes used. Fails where [`PackedDeltas::parse`] does.
#[inline]
pub fn read_packed_deltas(data: &[u8], out: &mut [i32]) -> Option<usize> {
    let count = out.len();
    read_packed_deltas_padded(data, out, count)
}

/// One validated run of packed `gvar` deltas passed to [`visit_packed_deltas`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackedDeltaRun<'a> {
    /// A run of zeros.
    Zero,
    /// A run of signed 8-bit deltas.
    Bytes(&'a [u8]),
    /// A run of big-endian signed 16-bit deltas.
    Words(&'a [[u8; 2]]),
}

/// Streams `count` packed `gvar` deltas from `data` directly into `on_run`
/// without staging intermediate arrays, returning the bytes used or `None` on
/// truncation or count overflow.
#[inline(always)]
pub fn visit_packed_deltas<'a>(
    data: &'a [u8],
    count: usize,
    mut on_run: impl FnMut(usize, usize, PackedDeltaRun<'a>),
) -> Option<usize> {
    let mut at = 0usize;
    let mut idx = 0usize;
    while idx < count {
        let control = *data.get(at)?;
        at = at.wrapping_add(1);
        let n = usize::from(control & 0x3f).wrapping_add(1);
        let stop = idx.checked_add(n)?;
        if stop > count {
            return None;
        }
        let (run, next_at) = if control & 0x80 != 0 {
            (PackedDeltaRun::Zero, at)
        } else {
            let words = control & 0x40 != 0;
            let size = if words { n.wrapping_mul(2) } else { n };
            let (run_bytes, _) = data.get(at..)?.split_at_checked(size)?;
            let run = if words {
                PackedDeltaRun::Words(run_bytes.as_chunks::<2>().0)
            } else {
                PackedDeltaRun::Bytes(run_bytes)
            };
            (run, at.wrapping_add(size))
        };
        on_run(idx, stop, run);
        at = next_at;
        idx = stop;
    }
    Some(at)
}

/// [`read_packed_deltas`] of `count` deltas for an `out` that can be longer:
/// what it has after them means nothing then. With seven more slots every
/// run of eight deltas or less takes the short way.
#[inline]
pub fn read_packed_deltas_padded(data: &[u8], out: &mut [i32], count: usize) -> Option<usize> {
    if out.len() < count {
        return None;
    }
    let mut at = 0usize;
    let mut left = count;
    let mut out = out;
    while left != 0 {
        let control = *data.get(at)?;
        at = at.wrapping_add(1);
        let n = usize::from(control & 0x3f).wrapping_add(1);
        left = left.checked_sub(n)?;
        if control & 0x80 != 0 {
            if n <= 8
                && let Some(o) = out.first_chunk_mut::<8>()
            {
                *o = [0; 8];
                out = out.get_mut(n..)?;
            } else {
                let (head, tail) = out.split_at_mut_checked(n)?;
                head.fill(0);
                out = tail;
            }
            continue;
        }
        let words = control & 0x40 != 0;
        let size = if words { n.wrapping_mul(2) } else { n };
        let run = data.get(at..)?;
        let (run_bytes, _) = run.split_at_checked(size)?;
        if n <= 8
            && let Some(o) = out.first_chunk_mut::<8>()
            && let Some(window) = window(data, run)
        {
            // The kinds follow no pattern: no branch depends on them. What
            // is written past the run is written again or means nothing.
            packed_deltas(&window, false, words, o);
            out = out.get_mut(n..)?;
        } else {
            let (head, tail) = out.split_at_mut_checked(n)?;
            if words {
                for (o, w) in head.iter_mut().zip(run_bytes.as_chunks::<2>().0) {
                    *o = i32::from(i16::from_be_bytes(*w));
                }
            } else {
                for (o, b) in head.iter_mut().zip(run_bytes) {
                    *o = i32::from(i8::from_be_bytes([*b]));
                }
            }
            out = tail;
        }
        at = at.wrapping_add(size);
    }
    Some(at)
}

/// The first 16 bytes of `run`, a tail of `data`, with zeros after its end.
/// `None` if `data` is shorter than 16 bytes.
#[inline]
fn window(data: &[u8], run: &[u8]) -> Option<[u8; 16]> {
    if let Some(window) = run.first_chunk::<16>() {
        return Some(*window);
    }
    #[inline]
    fn at_end(data: &[u8], run: &[u8]) -> Option<[u8; 16]> {
        let last = u128::from_le_bytes(*data.last_chunk::<16>()?);
        let past = 16usize.saturating_sub(run.len());
        let bits = u32::try_from(past.wrapping_mul(8)).ok()?;
        Some(last.checked_shr(bits).unwrap_or(0).to_le_bytes())
    }
    at_end(data, run)
}

/// Iterator over cumulative packed point numbers.
pub struct PointIter<'a> {
    data: &'a [u8],
    at: usize,
    remaining: usize,
    run: usize,
    words: bool,
    point: u32,
}
impl Iterator for PointIter<'_> {
    type Item = u32;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        if self.run == 0 {
            let control = be::u8_at(self.data, self.at)?;
            self.at = self.at.checked_add(1)?;
            self.run = usize::from(control & 0x7f).checked_add(1)?;
            self.words = control & 0x80 != 0;
        }
        let delta = if self.words {
            u32::from(be::u16_at(self.data, self.at)?)
        } else {
            u32::from(be::u8_at(self.data, self.at)?)
        };
        self.at = self.at.checked_add(if self.words { 2 } else { 1 })?;
        self.run = self.run.checked_sub(1)?;
        self.remaining = self.remaining.checked_sub(1)?;
        self.point = self.point.checked_add(delta)?;
        Some(self.point)
    }
}

/// Packed signed delta values (8-bit, 16-bit, or a run of zeroes).
#[derive(Clone, Copy, Debug)]
pub struct PackedDeltas<'a> {
    runs: &'a [u8],
    count: usize,
}
impl<'a> PackedDeltas<'a> {
    /// Parses exactly `count` logical deltas, returning bytes consumed.
    pub fn parse(data: &'a [u8], count: usize) -> Option<(Self, usize)> {
        let mut at = 0usize;
        let mut read = 0usize;
        while read < count {
            let control = be::u8_at(data, at)?;
            at = at.checked_add(1)?;
            let n = usize::from(control & 0x3f) + 1;
            if n > count.checked_sub(read)? {
                return None;
            }
            let width = if control & 0x80 != 0 {
                0usize
            } else if control & 0x40 != 0 {
                2
            } else {
                1
            };
            at = at.checked_add(n.checked_mul(width)?)?;
            be::tail_at(data, at)?;
            read = read.checked_add(n)?;
        }
        Some((
            Self {
                runs: be::slice_at(data, 0, at)?,
                count,
            },
            at,
        ))
    }
    /// Number of logical deltas.
    pub fn len(&self) -> usize {
        self.count
    }
    /// Whether there are no deltas.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    /// Decodes the signed deltas without allocating.
    pub fn iter(&self) -> DeltaIter<'a> {
        DeltaIter {
            data: self.runs,
            at: 0,
            remaining: self.count,
            run: 0,
            width: 0,
        }
    }
}

/// Iterator over packed signed deltas.
pub struct DeltaIter<'a> {
    data: &'a [u8],
    at: usize,
    remaining: usize,
    run: usize,
    width: usize,
}
impl Iterator for DeltaIter<'_> {
    type Item = i16;
    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining == 0 {
            return None;
        }
        if self.run == 0 {
            let control = be::u8_at(self.data, self.at)?;
            self.at = self.at.checked_add(1)?;
            self.run = usize::from(control & 0x3f).checked_add(1)?;
            self.width = if control & 0x80 != 0 {
                0
            } else if control & 0x40 != 0 {
                2
            } else {
                1
            };
        }
        let value = match self.width {
            0 => 0,
            1 => {
                let v = i16::from(be::i8_at(self.data, self.at)?);
                self.at = self.at.checked_add(1)?;
                v
            }
            _ => {
                let v = be::i16_at(self.data, self.at)?;
                self.at = self.at.checked_add(2)?;
                v
            }
        };
        self.run = self.run.checked_sub(1)?;
        self.remaining = self.remaining.checked_sub(1)?;
        Some(value)
    }
}

/// Checks the header, shared tuples, glyph offsets, and tuple headers.
/// Use [`validate_with_points`] to check point numbers and delta counts too.
pub fn validate(
    data: &[u8],
    tag: Tag,
    fvar_axes: Option<u16>,
    maxp_glyphs: Option<u32>,
    report: &mut dyn FnMut(Diagnostic),
) {
    validate_with_points(data, tag, fvar_axes, maxp_glyphs, |_| None, report);
}

/// Validates packed point numbers and x/y deltas against the glyph's point
/// count, including four phantom points. A missing count skips that glyph's
/// packed-data checks while retaining table-structure checks.
pub fn validate_with_points(
    data: &[u8],
    tag: Tag,
    fvar_axes: Option<u16>,
    maxp_glyphs: Option<u32>,
    point_count: impl Fn(u32) -> Option<usize>,
    report: &mut dyn FnMut(Diagnostic),
) {
    let emit = |offset: usize, kind: Kind, report: &mut dyn FnMut(Diagnostic)| {
        report(Diagnostic::new(tag, to_u32(offset), kind))
    };
    let table = match Gvar::new(data, tag) {
        Ok(t) => t,
        Err(ReadError::UnknownVersion(found)) => {
            emit(0, Kind::UnknownVersion { found }, report);
            return;
        }
        Err(ReadError::Truncated { needed, available }) => {
            emit(
                0,
                Kind::Truncated {
                    needed: to_u32(needed),
                    available: to_u32(available),
                },
                report,
            );
            return;
        }
        Err(_) => {
            emit(
                0,
                Kind::Truncated {
                    needed: to_u32(data.len().saturating_add(1)),
                    available: to_u32(data.len()),
                },
                report,
            );
            return;
        }
    };
    if let Some(expected) = fvar_axes
        && expected != table.axes
    {
        emit(
            4,
            Kind::AxisCountMismatch {
                found: u32::from(table.axes),
                expected: u32::from(expected),
            },
            report,
        );
    }
    // Root ADR 0222: a glyphCount below the number of glyphs is read
    // differently by HarfBuzz (which reads the number of glyphs of
    // offsets), so it has its own kind; one above it is read alike.
    if let Some(expected) = maxp_glyphs {
        let found = table.glyphs;
        if found < expected {
            emit(
                12,
                Kind::GvarGlyphCountBelowNumGlyphs { found, expected },
                report,
            );
        } else if found > expected {
            emit(12, Kind::GlyphCountMismatch { found, expected }, report);
        }
    }
    for glyph in 0..table.glyphs {
        let first = table.glyph_offset(glyph).unwrap_or(usize::MAX);
        let last = table
            .glyph_offset(glyph.saturating_add(1))
            .unwrap_or(usize::MAX);
        if first > last
            || table
                .data_at
                .checked_add(last)
                .is_none_or(|end| end > data.len())
        {
            emit(
                table.offsets_at.saturating_add(
                    to_usize(glyph).saturating_mul(if table.long_offsets { 4 } else { 2 }),
                ),
                Kind::OffsetOutOfBounds {
                    offset: to_u32(first),
                    length: to_u32(last.saturating_sub(first)),
                    available: to_u32(data.len()),
                },
                report,
            );
            continue;
        }
        if first == last {
            continue;
        }
        let Some(glyph_data) = table.glyph_data(glyph) else {
            emit(
                table.data_at.saturating_add(first),
                Kind::Truncated {
                    needed: to_u32(last.saturating_sub(first)),
                    available: to_u32(
                        data.len()
                            .saturating_sub(table.data_at.saturating_add(first)),
                    ),
                },
                report,
            );
            continue;
        };
        let points = point_count(glyph);
        let shared_points = glyph_data.shared_points();
        for i in 0..glyph_data.tuple_count() {
            let Some(tuple) = glyph_data.tuple(i) else {
                break;
            };
            if let Some(index) = tuple.shared_peak_index()
                && index >= table.shared_count
            {
                emit(
                    table.data_at.saturating_add(first),
                    Kind::RegionIndexOutOfRange {
                        index: u32::from(index),
                        count: u32::from(table.shared_count),
                    },
                    report,
                );
            }
            if let Some(points) = points
                && tuple.deltas(points, shared_points).is_none()
            {
                emit(
                    table.data_at.saturating_add(first),
                    Kind::PointDeltaCountMismatch {
                        glyph,
                        tuple: u32::from(i),
                    },
                    report,
                );
            }
        }
    }
}

#[cfg(test)]
mod cvar_tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::GlyphVariationData;

    #[test]
    fn adr0064_i1_cvar_offsets_are_relative_to_the_table() {
        let table = [
            0, 1, 0, 0, 0, 1, 0, 14, 0, 4, 0xa0, 0, 0x40, 0, 0, 1, 7, 249,
        ];
        let store = GlyphVariationData::from_cvar(&table, 1).unwrap();
        let tuple = store.tuples().next().flatten().unwrap();
        let values = tuple.cvt_deltas(2, store.shared_points()).unwrap();
        assert!(values.iter().eq([7, -7]));
        assert!(tuple.cvt_deltas(3, None).is_none());
        assert!(GlyphVariationData::from_cvar(&table[..17], 1).is_none());
    }
}
