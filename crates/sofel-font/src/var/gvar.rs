//! Applying gvar tuples with HarfBuzz and FreeType arithmetic (ADR 0030).

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_arguments
)]
// Point indexes are checked against the input length when each tuple is decoded.

use alloc::vec::Vec;
use sofel_geom::{div_fix, mul_div, mul_fix};
use sofel_read::glyf;
use sofel_read::gvar::{self, GlyphVariationData, Gvar, Tuple, TupleVariation};

use crate::{
    Font,
    var::{Fixed, Instance, ScratchKey},
};

/// Opens the variation table matching the selected glyf table.
pub(crate) fn table<'a>(font: &Font<'a>) -> Option<Gvar<'a>> {
    table_with_bytes(font).map(|(table, _)| table)
}

pub(crate) fn table_with_bytes<'a>(font: &Font<'a>) -> Option<(Gvar<'a>, &'a [u8])> {
    let vt = font.var_tables_ref();
    if let Some(table) = vt.gvar {
        return Some((table, table.data()));
    }
    if vt.has_fvar {
        return None;
    }
    let tag = if font.table(glyf::TAG_WIDE).is_some() {
        gvar::GVAR_TAG
    } else {
        gvar::TAG
    };
    let bytes = font.table(tag)?;
    Some((Gvar::new(bytes, tag).ok()?, bytes))
}

#[cfg(test)]
trait AxisCoords {
    fn axis_len(&self) -> usize;
    fn axis_coord(&self, axis: usize) -> Option<i16>;
}

#[cfg(test)]
impl AxisCoords for [i16] {
    #[inline]
    fn axis_len(&self) -> usize {
        self.len()
    }

    #[inline]
    fn axis_coord(&self, axis: usize) -> Option<i16> {
        self.get(axis).copied()
    }
}

#[cfg(test)]
impl AxisCoords for Tuple<'_> {
    #[inline]
    fn axis_len(&self) -> usize {
        self.len()
    }

    #[inline]
    fn axis_coord(&self, axis: usize) -> Option<i16> {
        (axis < self.len()).then(|| self.axis(axis).unwrap_or(0))
    }
}

pub(crate) fn shared_hb(table: &Gvar<'_>, coords: &[i32]) -> Vec<f32> {
    (0..table.shared_tuple_count())
        .map(|index| {
            table
                .shared_tuple(index)
                .map(|peak| tuple_scalar_hb_tuple(coords, &peak, None))
                .unwrap_or(0.0)
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn shared_ft(table: &Gvar<'_>, coords: &[i32]) -> Vec<i32> {
    (0..table.shared_tuple_count())
        .map(|index| {
            table
                .shared_tuple(index)
                .map(|peak| tuple_scalar_ft_tuple(coords, &peak, None))
                .unwrap_or(0)
        })
        .collect()
}

pub(crate) fn shared_ft_fixed(table: &Gvar<'_>, coords: &[Fixed]) -> Vec<i32> {
    (0..table.shared_tuple_count())
        .map(|index| {
            table
                .shared_tuple(index)
                .map(|peak| tuple_scalar_ft_tuple(coords, &peak, None))
                .unwrap_or(0)
        })
        .collect()
}

/// `TupleVariationHeader::calculate_scalar`, folding in axis order.
#[cfg(test)]
pub(crate) fn tuple_scalar_hb(
    coords: &[i32],
    peak: &[i16],
    intermediate: Option<(&[i16], &[i16])>,
) -> f32 {
    tuple_scalar_hb_axes(coords, peak, intermediate)
}

#[cfg(test)]
fn tuple_scalar_hb_axes<P: AxisCoords + ?Sized, M: AxisCoords + ?Sized>(
    coords: &[i32],
    peak: &P,
    intermediate: Option<(&M, &M)>,
) -> f32 {
    let mut scalar = 1.0f32;
    for axis in 0..peak.axis_len() {
        let peak = i32::from(peak.axis_coord(axis).unwrap_or(0));
        if peak == 0 {
            continue;
        }
        let coord = coords.get(axis).copied().unwrap_or(0);
        if coord == 0 {
            return 0.0;
        }
        if coord == peak {
            continue;
        }
        if let Some((starts, ends)) = intermediate {
            let (Some(start), Some(end)) = (starts.axis_coord(axis), ends.axis_coord(axis)) else {
                return 0.0;
            };
            let (start, end) = (i32::from(start), i32::from(end));
            if start > peak || peak > end || (start < 0 && end > 0) {
                continue;
            }
            if coord < start || coord > end {
                return 0.0;
            }
            if coord < peak && peak != start {
                scalar *= (coord - start) as f32 / (peak - start) as f32;
            } else if coord > peak && peak != end {
                scalar *= (end - coord) as f32 / (end - peak) as f32;
            }
        } else {
            if coord < peak.min(0) || coord > peak.max(0) {
                return 0.0;
            }
            scalar *= coord as f32 / peak as f32;
        }
    }
    scalar
}

/// FreeType normalized coordinate value.
pub(crate) trait FtCoord: Copy {
    fn raw(self) -> i32;
}

impl FtCoord for i32 {
    #[inline]
    fn raw(self) -> i32 {
        self
    }
}

impl FtCoord for Fixed {
    #[inline]
    fn raw(self) -> i32 {
        self.0
    }
}

#[inline]
fn tuple_scalar_hb_tuple(
    coords: &[i32],
    peak: &Tuple<'_>,
    intermediate: Option<(&Tuple<'_>, &Tuple<'_>)>,
) -> f32 {
    let mut scalar = 1.0f32;
    let peak = peak.coords();
    let mut coord_iter = coords.iter();
    if let Some((starts, ends)) = intermediate {
        let (starts, ends) = (starts.coords(), ends.coords());
        if starts.len() < peak.len() || ends.len() < peak.len() {
            return 0.0;
        }
        for ((&p_bytes, &s_bytes), &e_bytes) in peak.iter().zip(starts).zip(ends) {
            let coord = coord_iter.next().copied().unwrap_or(0);
            let peak = i32::from(i16::from_be_bytes(p_bytes));
            if peak == 0 {
                continue;
            }
            if coord == 0 {
                return 0.0;
            }
            if coord == peak {
                continue;
            }
            let start = i32::from(i16::from_be_bytes(s_bytes));
            let end = i32::from(i16::from_be_bytes(e_bytes));
            if start > peak || peak > end || (start < 0 && end > 0) {
                continue;
            }
            if coord < start || coord > end {
                return 0.0;
            }
            if coord < peak && peak != start {
                scalar *= (coord - start) as f32 / (peak - start) as f32;
            } else if coord > peak && peak != end {
                scalar *= (end - coord) as f32 / (end - peak) as f32;
            }
        }
    } else {
        for &p_bytes in peak {
            let coord = coord_iter.next().copied().unwrap_or(0);
            let peak = i32::from(i16::from_be_bytes(p_bytes));
            if peak == 0 || coord == peak {
                continue;
            }
            if coord == 0 || coord < peak.min(0) || coord > peak.max(0) {
                return 0.0;
            }
            scalar *= coord as f32 / peak as f32;
        }
    }
    scalar
}

/// `ft_var_apply_tuple`, including cumulative `FT_MulDiv` rounding.
#[cfg(test)]
pub(crate) fn tuple_scalar_ft(
    coords: &[i32],
    peak: &[i16],
    intermediate: Option<(&[i16], &[i16])>,
) -> i32 {
    tuple_scalar_ft_axes(coords, peak, intermediate)
}

#[inline]
fn tuple_scalar_ft_tuple<C: FtCoord>(
    coords: &[C],
    peak: &Tuple<'_>,
    intermediate: Option<(&Tuple<'_>, &Tuple<'_>)>,
) -> i32 {
    let mut scalar = 0x10000;
    let peak = peak.coords();
    let mut coord_iter = coords.iter();
    if let Some((starts, ends)) = intermediate {
        let (starts, ends) = (starts.coords(), ends.coords());
        if starts.len() < peak.len() || ends.len() < peak.len() {
            return 0;
        }
        for (i, &p_bytes) in peak.iter().enumerate() {
            if p_bytes != [0, 0] && coords.get(i).is_none_or(|c| c.raw() == 0) {
                return 0;
            }
        }
        for ((&p_bytes, &s_bytes), &e_bytes) in peak.iter().zip(starts).zip(ends) {
            let coord = coord_iter.next().map_or(0, |c| c.raw());
            let peak = i32::from(i16::from_be_bytes(p_bytes)) * 4;
            if peak == 0 {
                continue;
            }
            if coord == 0 {
                return 0;
            }
            if coord == peak {
                continue;
            }
            let start = i32::from(i16::from_be_bytes(s_bytes)) * 4;
            let end = i32::from(i16::from_be_bytes(e_bytes)) * 4;
            if coord <= start || coord >= end {
                return 0;
            }
            scalar = if coord < peak {
                mul_div(scalar, coord - start, peak - start)
            } else {
                mul_div(scalar, end - coord, end - peak)
            };
        }
    } else {
        for &p_bytes in peak {
            let coord = coord_iter.next().map_or(0, |c| c.raw());
            let peak = i32::from(i16::from_be_bytes(p_bytes)) * 4;
            if peak == 0 || coord == peak {
                continue;
            }
            if coord == 0 {
                return 0;
            }
            if (peak > coord && coord > 0) || (peak < coord && coord < 0) {
                scalar = mul_div(scalar, coord, peak);
            } else {
                return 0;
            }
        }
    }
    scalar
}

#[cfg(test)]
fn tuple_scalar_ft_axes<P: AxisCoords + ?Sized, M: AxisCoords + ?Sized>(
    coords: &[i32],
    peak: &P,
    intermediate: Option<(&M, &M)>,
) -> i32 {
    let mut scalar = 0x10000;
    for axis in 0..peak.axis_len() {
        let peak = i32::from(peak.axis_coord(axis).unwrap_or(0)) * 4;
        if peak == 0 {
            continue;
        }
        let coord = coords.get(axis).copied().unwrap_or(0);
        if coord == 0 {
            return 0;
        }
        if coord == peak {
            continue;
        }
        if let Some((starts, ends)) = intermediate {
            let (Some(start), Some(end)) = (starts.axis_coord(axis), ends.axis_coord(axis)) else {
                return 0;
            };
            let (start, end) = (i32::from(start) * 4, i32::from(end) * 4);
            if coord <= start || coord >= end {
                return 0;
            }
            scalar = if coord < peak {
                mul_div(scalar, coord - start, peak - start)
            } else {
                mul_div(scalar, end - coord, end - peak)
            };
        } else if (peak > coord && coord > 0) || (peak < coord && coord < 0) {
            scalar = mul_div(scalar, coord, peak);
        } else {
            return 0;
        }
    }
    scalar
}

/// An outline point in the arithmetic type of the selected engine.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point<T> {
    /// Horizontal coordinate.
    pub x: T,
    /// Vertical coordinate.
    pub y: T,
    /// The final point of an outline contour. Phantom points leave this false.
    pub end: bool,
}

/// Errors that prevent an entire glyph from being returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GvarError {
    /// A tuple or its serialized deltas cannot be read.
    InvalidData,
    /// HarfBuzz's per-glyph calculation budget ran out.
    BudgetExceeded,
    /// The location was rejected by FreeType.
    InvalidLocation,
}

/// Reused HarfBuzz work area.
#[derive(Clone, Debug, Default)]
pub struct HbScratch {
    working: Vec<[f32; 2]>,
    original: Vec<[f32; 2]>,
    pending: Vec<[f32; 2]>,
    work: TupleWork<f32>,
}

/// Reused FreeType work area.
#[derive(Clone, Debug, Default)]
pub struct FtScratch {
    /// The sums of the tuples, one for each point.
    deltas: Vec<[i32; 2]>,
    work: TupleWork<i32>,
    cache: GvarCacheEntry<Fixed, i32>,
}

impl FtScratch {
    /// The 16.16 deltas that the last [`Instance::ft_gvar_deltas`] summed
    /// for each point: x, then y.
    pub fn deltas(&self) -> &[[i32; 2]] {
        &self.deltas
    }

    /// Makes [`FtScratch::deltas`] zero for `count` points.
    pub fn no_deltas(&mut self, count: usize) {
        self.deltas.clear();
        self.deltas.resize(count, [0; 2]);
    }
}

/// The decoded runs of the tuple being applied.
#[derive(Clone, Debug, Default)]
struct TupleWork<V> {
    /// The glyph's shared point numbers, once `shared_read`.
    shared: Vec<u32>,
    shared_read: bool,
    shared_within: bool,
    private: Vec<u32>,
    xs: Vec<i32>,
    ys: Vec<i32>,
    /// The scaled deltas of the listed points.
    listed: Vec<[V; 2]>,
    /// The listed points without repeats, if there are any.
    merged: Vec<u32>,
    /// The first and last point of each contour, once `contours_read`.
    contours: Vec<(usize, usize)>,
    contours_read: bool,
}

type FillEnds<'a> = &'a mut dyn FnMut(&mut Vec<(usize, usize)>);

#[inline]
fn fill_contour_ends<I: Iterator<Item = usize>>(
    ends: impl Fn() -> I,
    contours: &mut Vec<(usize, usize)>,
) {
    let mut first = 0;
    for last in ends() {
        contours.push((first, last));
        first = last + 1;
    }
}

/// Which points a tuple's deltas are for.
#[derive(Clone, Copy, PartialEq)]
enum Listed {
    All,
    Shared(usize),
    Private(usize),
}

/// The arithmetic of one engine.
trait Engine {
    /// A coordinate or a delta.
    type Value: Copy + Default + PartialEq;
    /// How the points between two listed ones move on one axis.
    type Between: Copy;
    fn add(a: Self::Value, b: Self::Value) -> Self::Value;
    /// `prev` and `next` are the unmoved listed points, which move by
    /// `prev_delta` and `next_delta`.
    fn between(
        prev: Self::Value,
        next: Self::Value,
        prev_delta: Self::Value,
        next_delta: Self::Value,
    ) -> Self::Between;
    /// The infer step of one engine.
    fn infer(between: &Self::Between, value: Self::Value) -> Self::Value;
}

trait OriginalPoints<V: Copy> {
    fn point(&self, index: usize) -> [V; 2];

    #[inline]
    fn infer_gap<E: Engine<Value = V>>(
        &self,
        _first: usize,
        _last: usize,
        prev: usize,
        next: usize,
        prev_delta: [V; 2],
        next_delta: [V; 2],
        gaps: [core::ops::Range<usize>; 2],
        out: &mut impl FnMut(usize, [V; 2]),
    ) {
        let (a, b) = (self.point(prev), self.point(next));
        let x = E::between(a[0], b[0], prev_delta[0], next_delta[0]);
        let y = E::between(a[1], b[1], prev_delta[1], next_delta[1]);
        for gap in gaps {
            for index in gap {
                let value = self.point(index);
                out(index, [E::infer(&x, value[0]), E::infer(&y, value[1])]);
            }
        }
    }
}

impl OriginalPoints<f32> for &[[f32; 2]] {
    #[inline]
    fn point(&self, index: usize) -> [f32; 2] {
        self[index]
    }
}

struct FnOriginal<F>(F);

impl<F: Fn(usize) -> [i32; 2]> OriginalPoints<i32> for FnOriginal<F> {
    #[inline]
    fn point(&self, index: usize) -> [i32; 2] {
        (self.0)(index)
    }
}

impl OriginalPoints<i32> for &[Point<i32>] {
    #[inline]
    fn point(&self, index: usize) -> [i32; 2] {
        let p = self[index];
        [p.x, p.y]
    }
}

struct FontUnitPoints<'a>(&'a [sofel_geom::Point], &'a [sofel_geom::Point; 4]);

impl OriginalPoints<i32> for FontUnitPoints<'_> {
    #[inline]
    fn point(&self, index: usize) -> [i32; 2] {
        let point = self
            .0
            .get(index)
            .or_else(|| self.1.get(index.wrapping_sub(self.0.len())))
            .copied()
            .unwrap_or_default();
        [point.x.wrapping_shl(16), point.y.wrapping_shl(16)]
    }

    #[inline]
    fn infer_gap<E: Engine<Value = i32>>(
        &self,
        _first: usize,
        last: usize,
        prev: usize,
        next: usize,
        prev_delta: [i32; 2],
        next_delta: [i32; 2],
        gaps: [core::ops::Range<usize>; 2],
        out: &mut impl FnMut(usize, [i32; 2]),
    ) {
        if prev <= last
            && next <= last
            && let Some(pts) = self.0.get(..=last)
            && let (Some(&pa), Some(&pb)) = (pts.get(prev), pts.get(next))
        {
            let shift = |p: sofel_geom::Point| [p.x.wrapping_shl(16), p.y.wrapping_shl(16)];
            let (a, b) = (shift(pa), shift(pb));
            let x = E::between(a[0], b[0], prev_delta[0], next_delta[0]);
            let y = E::between(a[1], b[1], prev_delta[1], next_delta[1]);
            for gap in gaps {
                let start = gap.start;
                if let Some(slice) = pts.get(gap) {
                    for (index, &p) in (start..).zip(slice) {
                        let value = shift(p);
                        out(index, [E::infer(&x, value[0]), E::infer(&y, value[1])]);
                    }
                }
            }
            return;
        }
        self.infer_gap_fallback::<E>(prev, next, prev_delta, next_delta, gaps, out);
    }
}

impl FontUnitPoints<'_> {
    #[cold]
    #[inline(never)]
    fn infer_gap_fallback<E: Engine<Value = i32>>(
        &self,
        prev: usize,
        next: usize,
        prev_delta: [i32; 2],
        next_delta: [i32; 2],
        gaps: [core::ops::Range<usize>; 2],
        out: &mut impl FnMut(usize, [i32; 2]),
    ) {
        let (a, b) = (self.point(prev), self.point(next));
        let x = E::between(a[0], b[0], prev_delta[0], next_delta[0]);
        let y = E::between(a[1], b[1], prev_delta[1], next_delta[1]);
        for gap in gaps {
            for index in gap {
                let value = self.point(index);
                out(index, [E::infer(&x, value[0]), E::infer(&y, value[1])]);
            }
        }
    }
}

impl<V: Copy + Default + PartialEq> TupleWork<V> {
    fn start_glyph(&mut self) {
        self.shared_read = false;
        self.shared_within = false;
        self.contours_read = false;
    }

    /// Decodes the point list and the deltas of a tuple, its data and
    /// whether it has private points, for `count` points,
    /// failing where [`TupleVariation::deltas`] does.
    #[inline(never)]
    fn read(
        &mut self,
        (mut data, private): (&[u8], bool),
        shared: Option<gvar::PackedPoints<'_>>,
        count: usize,
    ) -> Option<Listed> {
        // The numbers never decrease: the last one is the largest.
        let within = |list: &[u32]| {
            list.last()
                .is_none_or(|&last| usize::try_from(last).is_ok_and(|last| last < count))
        };
        let (listed, len) = if private {
            let (len, hdr) = gvar::packed_point_header(data)?;
            let list = room(&mut self.private, len);
            let used = gvar::read_packed_points_body(data, hdr, list)?;
            if !within(list) {
                return None;
            }
            data = data.get(used..)?;
            if len == 0 {
                (Listed::All, count)
            } else {
                (Listed::Private(len), len)
            }
        } else if let Some(points) = shared.filter(|points| !points.is_all()) {
            let len = points.len();
            if !self.shared_read {
                let list = room(&mut self.shared, len);
                points.read_into(list)?;
                self.shared.truncate(len);
                self.shared_read = true;
                self.shared_within = within(&self.shared);
            }
            if !self.shared_within {
                return None;
            }
            (Listed::Shared(len), len)
        } else {
            (Listed::All, count)
        };
        // Room for the padding of `read_packed_deltas_padded`.
        let padded = len.saturating_add(8);
        let used = gvar::read_packed_deltas_padded(data, room(&mut self.xs, padded), len)?;
        data = data.get(used..)?;
        let used = gvar::read_packed_deltas_padded(data, room(&mut self.ys, padded), len)?;
        (used == data.len()).then_some(listed)
    }

    /// Gives `out` the delta of each point that a listed tuple moves: the
    /// scaled deltas of the listed points, the sum for a repeated one, and
    /// what they imply for the other points of their contours. `fill_ends`
    /// populates `self.contours` on first call and `original` gives unmoved points.
    #[inline(never)]
    fn spread<E: Engine<Value = V>, O: OriginalPoints<V>>(
        &mut self,
        listed: Listed,
        fill_ends: FillEnds<'_>,
        original: &O,
        scale: impl Fn(i32) -> V,
        mut out: impl FnMut(usize, [V; 2]),
    ) {
        let list = match listed {
            Listed::All => return,
            Listed::Shared(len) => &self.shared[..len],
            Listed::Private(len) => &self.private[..len],
        };
        self.listed.clear();
        self.listed.extend(
            self.xs[..list.len()]
                .iter()
                .zip(&self.ys)
                .map(|(&x, &y)| [scale(x), scale(y)]),
        );
        let mut list = list;
        if list.windows(2).any(|pair| pair[0] == pair[1]) {
            self.merged.clear();
            for (k, &point) in list.iter().enumerate() {
                let delta = self.listed[k];
                if self.merged.last() == Some(&point) {
                    let sum = &mut self.listed[self.merged.len() - 1];
                    *sum = [E::add(sum[0], delta[0]), E::add(sum[1], delta[1])];
                } else {
                    self.listed[self.merged.len()] = delta;
                    self.merged.push(point);
                }
            }
            list = &self.merged;
        }
        let deltas = &self.listed[..list.len()];
        for (&point, &delta) in list.iter().zip(deltas) {
            out(point as usize, delta);
        }
        if !self.contours_read {
            self.contours.clear();
            fill_ends(&mut self.contours);
            self.contours_read = true;
        }
        let mut k = 0;
        for &(first, last) in &self.contours {
            let from = k;
            while k < list.len() && list[k] as usize <= last {
                k += 1;
            }
            let (points, deltas) = (&list[from..k], &deltas[from..k]);
            if points.is_empty() || points.len() > last - first {
                // Nothing listed, or everything.
                continue;
            }
            if let [point] = points {
                for index in (first..=last).filter(|&index| index != *point as usize) {
                    out(index, deltas[0]);
                }
                continue;
            }
            // From the last listed point around the end of the contour.
            let mut prev = points[points.len() - 1] as usize;
            let mut prev_delta = deltas[points.len() - 1];
            for (&next, &next_delta) in points.iter().zip(deltas) {
                let next = next as usize;
                // The gap, in two parts for the one around the end.
                let gaps = if next > prev {
                    [prev + 1..next, 0..0]
                } else {
                    [prev + 1..last + 1, first..next]
                };
                if !gaps[0].is_empty() || !gaps[1].is_empty() {
                    if prev_delta == next_delta {
                        for gap in gaps {
                            for index in gap {
                                out(index, prev_delta);
                            }
                        }
                    } else {
                        original.infer_gap::<E>(
                            first, last, prev, next, prev_delta, next_delta, gaps, &mut out,
                        );
                    }
                }
                (prev, prev_delta) = (next, next_delta);
            }
        }
    }
}

/// HarfBuzz's float arithmetic.
struct HbEngine;

#[derive(Clone, Copy)]
struct HbBetween {
    /// The listed points by coordinate, and the deltas of the points not
    /// between them.
    low: f32,
    high: f32,
    low_delta: f32,
    high_delta: f32,
    /// The previous point, the way to the next one, and the same for their
    /// deltas.
    prev: f32,
    span: f32,
    prev_delta: f32,
    span_delta: f32,
}

impl Engine for HbEngine {
    type Value = f32;
    type Between = HbBetween;
    #[inline]
    fn add(a: f32, b: f32) -> f32 {
        a + b
    }
    #[inline]
    fn between(prev: f32, next: f32, prev_delta: f32, next_delta: f32) -> HbBetween {
        let (low, high, low_delta, high_delta) = if prev == next {
            // Listed points that part leave the others where they are.
            let delta = if prev_delta == next_delta {
                prev_delta
            } else {
                0.0
            };
            (prev, next, delta, delta)
        } else if prev < next {
            (prev, next, prev_delta, next_delta)
        } else {
            (next, prev, next_delta, prev_delta)
        };
        HbBetween {
            low,
            high,
            low_delta,
            high_delta,
            prev,
            span: next - prev,
            prev_delta,
            span_delta: next_delta - prev_delta,
        }
    }
    #[inline]
    fn infer(between: &HbBetween, value: f32) -> f32 {
        // Selections, as which one it is has no pattern.
        let inside =
            between.prev_delta + ((value - between.prev) / between.span) * between.span_delta;
        let from_low = if value >= between.high {
            between.high_delta
        } else {
            inside
        };
        if value <= between.low {
            between.low_delta
        } else {
            from_low
        }
    }
}

/// FreeType's 16.16 arithmetic.
struct FtEngine;

#[derive(Clone, Copy)]
struct FtBetween {
    /// The listed points by coordinate, and their deltas.
    first: i32,
    last: i32,
    first_delta: i32,
    last_delta: i32,
    /// The 16.16 factor from the first point on.
    scale: i32,
}

impl Engine for FtEngine {
    type Value = i32;
    type Between = FtBetween;
    #[inline]
    fn add(a: i32, b: i32) -> i32 {
        a.wrapping_add(b)
    }
    #[inline]
    fn between(prev: i32, next: i32, prev_delta: i32, next_delta: i32) -> FtBetween {
        let (first, last, first_delta, last_delta) = if prev <= next {
            (prev, next, prev_delta, next_delta)
        } else {
            (next, prev, next_delta, prev_delta)
        };
        let scale = if first == last || first_delta == last_delta {
            // With equal deltas the factor is 1.
            if first == last { 0 } else { 0x10000 }
        } else {
            div_fix(
                last.wrapping_add(last_delta)
                    .wrapping_sub(first.wrapping_add(first_delta)),
                last.wrapping_sub(first),
            )
        };
        if first == last && first_delta != last_delta {
            // Both listed points are at the same coordinate and part: the
            // points between them stay.
            return FtBetween {
                first,
                last,
                first_delta: 0,
                last_delta: 0,
                scale,
            };
        }
        FtBetween {
            first,
            last,
            first_delta,
            last_delta,
            scale,
        }
    }
    #[inline]
    fn infer(between: &FtBetween, value: i32) -> i32 {
        // Selections, as which one it is has no pattern.
        let inside = between
            .first
            .wrapping_add(between.first_delta)
            .wrapping_add(mul_fix(value.wrapping_sub(between.first), between.scale))
            .wrapping_sub(value);
        let from_first = if value >= between.last {
            between.last_delta
        } else {
            inside
        };
        if value <= between.first {
            between.first_delta
        } else {
            from_first
        }
    }
}

/// The first `n` entries of `buffer`, which grows to hold them. What they
/// hold is left over.
#[inline]
fn room<T: Copy + Default>(buffer: &mut Vec<T>, n: usize) -> &mut [T] {
    if buffer.len() < n {
        buffer.resize(n, T::default());
    }
    &mut buffer[..n]
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GvarCacheEntry<C, S> {
    pub(crate) key: ScratchKey<C>,
    shared: Vec<S>,
}

/// Pre-resolved `gvar` table and shared tuple scalars for a HarfBuzz outline walk.
pub(crate) struct ResolvedHbGvar<'a> {
    table: Gvar<'a>,
    coords: &'a [i32],
    shared: &'a [f32],
}

impl Instance<'_, '_, '_, '_> {
    /// Apply HarfBuzz gvar deltas to floating point outline and phantom points.
    pub fn apply_gvar_hb(
        &self,
        glyph: u32,
        points: &mut [Point<f32>],
        scratch: &mut HbScratch,
        phantom_only: bool,
        budget: &mut i64,
    ) -> Result<bool, GvarError> {
        self.with_gvar_hb(None, |table, coords, shared| {
            apply_hb(
                table,
                glyph,
                coords,
                shared,
                points,
                scratch,
                phantom_only,
                budget,
            )
        })
    }

    /// Moves `points`, the phantom points last, by HarfBuzz's gvar deltas.
    /// `ends` gives the last point of each contour in order. On an error
    /// the points are partly moved.
    pub(crate) fn hb_gvar_points<I: Iterator<Item = usize>>(
        &self,
        glyph: u32,
        points: &mut [[f32; 2]],
        ends: impl Fn() -> I,
        scratch: &mut HbScratch,
        gvar_cache: &mut GvarCacheEntry<i32, f32>,
        phantom_only: bool,
        budget: &mut i64,
    ) -> Result<bool, GvarError> {
        self.with_gvar_hb(Some(gvar_cache), |table, coords, shared| {
            let mut fill_ends = |out: &mut Vec<(usize, usize)>| fill_contour_ends(&ends, out);
            hb_tuples(
                table,
                glyph,
                coords,
                shared,
                points,
                &mut fill_ends,
                scratch,
                phantom_only,
                budget,
            )
        })
    }

    /// Resolves the `gvar` table, coordinates and shared scalars once across
    /// a composite outline walk.
    #[inline]
    pub(crate) fn resolve_hb_gvar<'a>(
        &'a self,
        gvar_cache: Option<&'a mut GvarCacheEntry<i32, f32>>,
    ) -> Option<ResolvedHbGvar<'a>> {
        if !self.location.hb_nonzero {
            return None;
        }
        let (table, table_bytes) = table_with_bytes(self.font)?;
        let location_shared = self
            .location
            .gvar_prepared
            .then_some(self.location.source)
            .flatten()
            .filter(|source| source.matches(self.font.sfnt.file(), self.font.face_index))
            .map(|_| self.location.gvar_hb.as_slice());
        let shared = if let Some(shared) = location_shared {
            shared
        } else if let Some(cache) = gvar_cache {
            if cache
                .key
                .update_if_miss(self.font, table_bytes, true, &self.location.hb_coords)
            {
                cache.shared = shared_hb(&table, &self.location.hb_coords);
            }
            cache.shared.as_slice()
        } else {
            &[]
        };
        Some(ResolvedHbGvar {
            table,
            coords: &self.location.hb_coords,
            shared,
        })
    }

    /// Moves `points` using an already resolved `gvar` table and shared scalars.
    #[inline]
    pub(crate) fn hb_gvar_points_resolved<I: Iterator<Item = usize>>(
        resolved: &ResolvedHbGvar<'_>,
        glyph: u32,
        points: &mut [[f32; 2]],
        ends: impl Fn() -> I,
        scratch: &mut HbScratch,
        phantom_only: bool,
        budget: &mut i64,
    ) -> Result<bool, GvarError> {
        let mut fill_ends = |out: &mut Vec<(usize, usize)>| fill_contour_ends(&ends, out);
        hb_tuples(
            &resolved.table,
            glyph,
            resolved.coords,
            resolved.shared,
            points,
            &mut fill_ends,
            scratch,
            phantom_only,
            budget,
        )
    }

    /// Calls `apply` with the gvar table, the location and its shared
    /// scalars, unless there is nothing to move.
    #[inline]
    fn with_gvar_hb(
        &self,
        gvar_cache: Option<&mut GvarCacheEntry<i32, f32>>,
        apply: impl FnOnce(&Gvar<'_>, &[i32], &[f32]) -> Result<bool, GvarError>,
    ) -> Result<bool, GvarError> {
        let Some(resolved) = self.resolve_hb_gvar(gvar_cache) else {
            return Ok(false);
        };
        apply(&resolved.table, resolved.coords, resolved.shared)
    }

    /// Apply FreeType gvar deltas to 16.16 outline and phantom points.
    pub fn apply_gvar_ft(
        &self,
        glyph: u32,
        points: &mut [Point<i32>],
        scratch: &mut FtScratch,
    ) -> Result<bool, GvarError> {
        let varied = self.ft_gvar_deltas_with(
            glyph,
            points.len(),
            || point_ends(points),
            &(&*points),
            scratch,
        )?;
        if varied {
            for (point, delta) in points.iter_mut().zip(&scratch.deltas) {
                point.x = point.x.wrapping_add(delta[0]);
                point.y = point.y.wrapping_add(delta[1]);
            }
        }
        Ok(varied)
    }

    /// Sums the 16.16 gvar deltas of [`Instance::apply_gvar_ft`] without
    /// applying them. When this returns `true`, [`FtScratch::deltas`] has
    /// them; when it returns `false`, there are none. The glyph has
    /// `count` points, the last four being the phantom points; `ends`
    /// gives the last point of each contour in order, and `original`
    /// where a point is, in 16.16.
    #[inline]
    pub fn ft_gvar_deltas<I: Iterator<Item = usize>>(
        &self,
        glyph: u32,
        count: usize,
        ends: impl Fn() -> I,
        original: impl Fn(usize) -> [i32; 2],
        scratch: &mut FtScratch,
    ) -> Result<bool, GvarError> {
        self.ft_gvar_deltas_with(glyph, count, ends, &FnOriginal(original), scratch)
    }

    /// Sums the 16.16 gvar deltas of [`Instance::apply_gvar_ft`] for
    /// font-unit `points` and four `phantoms` without a closure.
    #[inline]
    pub fn ft_gvar_deltas_points<I: Iterator<Item = usize>>(
        &self,
        glyph: u32,
        points: &[sofel_geom::Point],
        phantoms: &[sofel_geom::Point; 4],
        ends: impl Fn() -> I,
        scratch: &mut FtScratch,
    ) -> Result<bool, GvarError> {
        self.ft_gvar_deltas_with(
            glyph,
            points.len().saturating_add(4),
            ends,
            &FontUnitPoints(points, phantoms),
            scratch,
        )
    }

    #[inline]
    fn ft_gvar_deltas_with<I: Iterator<Item = usize>, O: OriginalPoints<i32>>(
        &self,
        glyph: u32,
        count: usize,
        ends: impl Fn() -> I,
        original: &O,
        scratch: &mut FtScratch,
    ) -> Result<bool, GvarError> {
        if self.location.ft_error.is_some() {
            return Err(GvarError::InvalidLocation);
        }
        if !self.location.ft_coords_supplied
            || self.location.ft_coords.iter().all(|coord| coord.0 == 0)
        {
            return Ok(false);
        }
        let Some((table, table_bytes)) = table_with_bytes(self.font) else {
            return Ok(false);
        };
        let location_shared = self
            .location
            .gvar_prepared
            .then_some(self.location.source)
            .flatten()
            .filter(|source| source.matches(self.font.sfnt.file(), self.font.face_index))
            .map(|_| self.location.gvar_ft.as_slice());
        let shared = if let Some(shared) = location_shared {
            shared
        } else {
            if scratch.cache.key.update_if_miss(
                self.font,
                table_bytes,
                self.location.ft_coords_supplied,
                &self.location.ft_coords,
            ) {
                scratch.cache.shared = shared_ft_fixed(&table, &self.location.ft_coords);
            }
            scratch.cache.shared.as_slice()
        };
        let FtScratch { deltas, work, .. } = scratch;
        let mut fill_ends = |out: &mut Vec<(usize, usize)>| fill_contour_ends(&ends, out);
        ft_deltas_parts(
            &table,
            glyph,
            &self.location.ft_coords,
            shared,
            count,
            &mut fill_ends,
            original,
            deltas,
            work,
        )
    }

    pub(crate) fn apply_gvar_ft_phantoms_cached(
        &self,
        glyph: u32,
        outline_count: usize,
        phantoms: &mut [Point<i32>; 4],
        _scratch: &mut FtScratch,
        gvar_cache: Option<&mut GvarCacheEntry<Fixed, i32>>,
    ) -> Result<bool, GvarError> {
        if self.location.ft_error.is_some() {
            return Err(GvarError::InvalidLocation);
        }
        if !self.location.ft_coords_supplied
            || self.location.ft_coords.iter().all(|coord| coord.0 == 0)
        {
            return Ok(false);
        }
        let Some((table, table_bytes)) = table_with_bytes(self.font) else {
            return Ok(false);
        };
        let location_shared = self
            .location
            .gvar_prepared
            .then_some(self.location.source)
            .flatten()
            .filter(|source| source.matches(self.font.sfnt.file(), self.font.face_index))
            .map(|_| self.location.gvar_ft.as_slice());
        let shared = if let Some(shared) = location_shared {
            shared
        } else if let Some(cache) = gvar_cache {
            if cache.key.update_if_miss(
                self.font,
                table_bytes,
                self.location.ft_coords_supplied,
                &self.location.ft_coords,
            ) {
                cache.shared = shared_ft_fixed(&table, &self.location.ft_coords);
            }
            cache.shared.as_slice()
        } else {
            &[]
        };
        apply_ft_phantoms(
            &table,
            glyph,
            &self.location.ft_coords,
            shared,
            outline_count,
            phantoms,
        )
    }
}

fn apply_ft_phantoms<C: FtCoord>(
    table: &Gvar<'_>,
    glyph: u32,
    coords: &[C],
    shared: &[i32],
    outline_count: usize,
    phantoms: &mut [Point<i32>; 4],
) -> Result<bool, GvarError> {
    let Some(data) = glyph_data(table, glyph)? else {
        return Ok(false);
    };
    let total = outline_count.checked_add(4).ok_or(GvarError::InvalidData)?;
    let mut deltas = [Point::<i32>::default(); 4];
    for tuple in data.tuples() {
        let tuple = tuple.ok_or(GvarError::InvalidData)?;
        let scalar = scalar_ft(table, &tuple, coords, shared)?;
        if scalar == 0 {
            continue;
        }
        let shared_points = data.shared_points();
        let (x, y) = tuple
            .deltas(total, shared_points)
            .ok_or(GvarError::InvalidData)?;
        let points = tuple.points().or(shared_points);
        if let Some(points) = points.filter(|points| !points.is_all()) {
            for ((index, dx), dy) in points.iter().zip(x.iter()).zip(y.iter()) {
                let index = usize::try_from(index).map_err(|_| GvarError::InvalidData)?;
                if index >= outline_count {
                    let delta = deltas
                        .get_mut(index - outline_count)
                        .ok_or(GvarError::InvalidData)?;
                    delta.x = delta.x.wrapping_add(mul_fix(i32::from(dx) << 16, scalar));
                    delta.y = delta.y.wrapping_add(mul_fix(i32::from(dy) << 16, scalar));
                }
            }
        } else {
            for ((index, dx), dy) in x.iter().enumerate().zip(y.iter()) {
                if index >= outline_count {
                    let delta = deltas
                        .get_mut(index - outline_count)
                        .ok_or(GvarError::InvalidData)?;
                    delta.x = delta.x.wrapping_add(mul_fix(i32::from(dx) << 16, scalar));
                    delta.y = delta.y.wrapping_add(mul_fix(i32::from(dy) << 16, scalar));
                }
            }
        }
    }
    for (point, delta) in phantoms.iter_mut().zip(deltas) {
        point.x = point.x.wrapping_add(delta.x);
        point.y = point.y.wrapping_add(delta.y);
    }
    Ok(true)
}

fn resolve_tuple_peak<'a>(
    table: Option<&Gvar<'a>>,
    tuple: &TupleVariation<'a>,
) -> Result<Tuple<'a>, GvarError> {
    tuple
        .embedded_peak()
        .or_else(|| {
            tuple
                .shared_peak_index()
                .and_then(|index| table?.shared_tuple(index))
        })
        .ok_or(GvarError::InvalidData)
}

fn scalar_ft<C: FtCoord>(
    table: &Gvar<'_>,
    tuple: &TupleVariation<'_>,
    coords: &[C],
    shared: &[i32],
) -> Result<i32, GvarError> {
    if tuple.embedded_peak().is_none()
        && tuple.intermediate().is_none()
        && let Some(value) = tuple
            .shared_peak_index()
            .and_then(|index| shared.get(usize::from(index)))
    {
        return Ok(*value);
    }
    let peak = resolve_tuple_peak(Some(table), tuple)?;
    let middle = tuple.intermediate();
    Ok(tuple_scalar_ft_tuple(
        coords,
        &peak,
        middle.as_ref().map(|(start, end)| (start, end)),
    ))
}

fn glyph_data<'a>(
    table: &Gvar<'a>,
    glyph: u32,
) -> Result<Option<GlyphVariationData<'a>>, GvarError> {
    table
        .try_glyph_data_with(glyph, |_| false, |_| {})
        .map_err(|_| GvarError::InvalidData)
}

fn flush_hb(points: &mut [[f32; 2]], deltas: &[[f32; 2]], start: usize) {
    for (point, delta) in points.iter_mut().zip(deltas).skip(start) {
        point[0] += delta[0];
        point[1] += delta[1];
    }
}

/// Apply HarfBuzz's gvar tuples. On error, the caller's points stay intact.
pub fn apply_hb(
    table: &Gvar<'_>,
    glyph: u32,
    coords: &[i32],
    shared: &[f32],
    points: &mut [Point<f32>],
    scratch: &mut HbScratch,
    phantom_only: bool,
    budget: &mut i64,
) -> Result<bool, GvarError> {
    let mut working = core::mem::take(&mut scratch.working);
    working.clear();
    working.extend(points.iter().map(|point| [point.x, point.y]));
    let mut fill_ends =
        |out: &mut Vec<(usize, usize)>| fill_contour_ends(|| point_ends(points), out);
    let applied = hb_tuples(
        table,
        glyph,
        coords,
        shared,
        &mut working,
        &mut fill_ends,
        scratch,
        phantom_only,
        budget,
    );
    if applied == Ok(true) {
        for (point, &[x, y]) in points.iter_mut().zip(&working) {
            point.x = x;
            point.y = y;
        }
    }
    scratch.working = working;
    applied
}

/// Applies HarfBuzz's gvar tuples to `points`, the phantom points last.
/// `fill_ends` gives the last point of each contour in order. On an error the
/// points are partly moved.
fn hb_tuples(
    table: &Gvar<'_>,
    glyph: u32,
    coords: &[i32],
    shared: &[f32],
    working: &mut [[f32; 2]],
    fill_ends: FillEnds<'_>,
    scratch: &mut HbScratch,
    phantom_only: bool,
    budget: &mut i64,
) -> Result<bool, GvarError> {
    let HbScratch {
        original,
        pending,
        work,
        ..
    } = scratch;
    let Some(mut scanner) = table
        .scan_tuples(glyph)
        .map_err(|_| GvarError::InvalidData)?
    else {
        return Ok(false);
    };
    let count = working.len();
    if count < 4 {
        return Err(GvarError::InvalidData);
    }
    let start = if phantom_only { count - 4 } else { 0 };
    let shared_points = scanner.shared_points();
    let shared_is_all = shared_points.is_none_or(|p| p.is_all());
    work.start_glyph();
    original.clear();
    // Zero for every point once a tuple is not for all points.
    pending.clear();
    let mut private_any = None;
    let mut flush = false;
    let cost = i64::try_from(count - start).map_err(|_| GvarError::BudgetExceeded)?;
    while let Some((tuple_bytes, private, scalar)) = scanner
        .next_active(
            table,
            shared,
            |s| s == 0.0,
            |peak, middle| tuple_scalar_hb_tuple(coords, peak, middle),
        )
        .map_err(|_| GvarError::InvalidData)?
    {
        if *budget < cost {
            return Err(GvarError::BudgetExceeded);
        }
        *budget -= cost;
        if let Some(delta_bytes) = all_points_delta_bytes(tuple_bytes, private, shared_is_all)? {
            let private_any = if phantom_only {
                false
            } else {
                *private_any.get_or_insert_with(|| {
                    let any = scanner.saw_private() || scanner.remaining_has_private_points();
                    if any {
                        pending.resize(count, [0.0; 2]);
                    }
                    any
                })
            };
            let sums = if private_any {
                flush = true;
                &mut *pending
            } else {
                &mut *working
            };
            add_packed_deltas_hb(delta_bytes, sums, start, count, scalar)
                .ok_or(GvarError::InvalidData)?;
            continue;
        }
        let listed = work
            .read((tuple_bytes, private), shared_points, count)
            .ok_or(GvarError::InvalidData)?;
        if listed == Listed::All {
            let private_any = if phantom_only {
                false
            } else {
                *private_any.get_or_insert_with(|| {
                    let any = scanner.saw_private() || scanner.remaining_has_private_points();
                    if any {
                        pending.resize(count, [0.0; 2]);
                    }
                    any
                })
            };
            // Added to the points at once if every tuple is for all points.
            let sums = if private_any {
                flush = true;
                &mut *pending
            } else {
                &mut *working
            };
            let sums_slice = sums.get_mut(start..count).unwrap_or(&mut []);
            let xs = work.xs.get(start..count).unwrap_or(&[]);
            let ys = work.ys.get(start..count).unwrap_or(&[]);
            for ((sum, &x), &y) in sums_slice.iter_mut().zip(xs).zip(ys) {
                sum[0] += delta_f32(x) * scalar;
                sum[1] += delta_f32(y) * scalar;
            }
            continue;
        }
        if original.is_empty() && !phantom_only {
            original.extend_from_slice(working);
        }
        if flush {
            flush_hb(working, pending, start);
            pending.fill([0.0; 2]);
        }
        pending.resize(count, [0.0; 2]);
        flush = true;
        if phantom_only {
            let list = match listed {
                Listed::Shared(len) => &work.shared[..len],
                Listed::Private(len) => &work.private[..len],
                Listed::All => &[],
            };
            // The numbers never decrease: the phantom points are at the end.
            let from = list.partition_point(|&point| (point as usize) < start);
            for ((&point, &x), &y) in list[from..]
                .iter()
                .zip(&work.xs[from..])
                .zip(&work.ys[from..])
            {
                let sum = &mut pending[point as usize];
                sum[0] += delta_f32(x) * scalar;
                sum[1] += delta_f32(y) * scalar;
            }
            continue;
        }
        work.spread::<HbEngine, _>(
            listed,
            fill_ends,
            &original.as_slice(),
            |delta| delta_f32(delta) * scalar,
            |index, delta| pending[index] = delta,
        );
    }
    if flush {
        flush_hb(working, pending, start);
    }
    Ok(true)
}

/// A packed delta, which has 16 bits.
#[inline]
fn delta_f32(delta: i32) -> f32 {
    delta as f32
}

#[inline]
fn all_points_delta_bytes(
    tuple_bytes: &[u8],
    private: bool,
    shared_is_all: bool,
) -> Result<Option<&[u8]>, GvarError> {
    if !private {
        return Ok(shared_is_all.then_some(tuple_bytes));
    }
    let (len, hdr) = gvar::packed_point_header(tuple_bytes).ok_or(GvarError::InvalidData)?;
    if len == 0 {
        Ok(Some(tuple_bytes.get(hdr..).ok_or(GvarError::InvalidData)?))
    } else {
        Ok(None)
    }
}

#[inline]
fn add_packed_deltas_hb(
    data: &[u8],
    sums: &mut [[f32; 2]],
    start: usize,
    count: usize,
    scalar: f32,
) -> Option<()> {
    let sums = sums.get_mut(..count)?;
    if start == 0 {
        let mut dst = &mut *sums;
        let mut ok = true;
        let used_x = gvar::visit_packed_deltas(data, count, |from, to, run| {
            let Some((head, tail)) = core::mem::take(&mut dst).split_at_mut_checked(to - from)
            else {
                ok = false;
                return;
            };
            dst = tail;
            match run {
                gvar::PackedDeltaRun::Zero => {}
                gvar::PackedDeltaRun::Bytes(bytes) => {
                    for (p, &b) in head.iter_mut().zip(bytes) {
                        p[0] += delta_f32(i32::from(b.cast_signed())) * scalar;
                    }
                }
                gvar::PackedDeltaRun::Words(words) => {
                    for (p, &w) in head.iter_mut().zip(words) {
                        p[0] += delta_f32(i32::from(i16::from_be_bytes(w))) * scalar;
                    }
                }
            }
        })?;
        if !ok || !dst.is_empty() {
            return None;
        }
        let rem = data.get(used_x..)?;
        let mut dst = sums;
        let mut ok = true;
        let used_y = gvar::visit_packed_deltas(rem, count, |from, to, run| {
            let Some((head, tail)) = core::mem::take(&mut dst).split_at_mut_checked(to - from)
            else {
                ok = false;
                return;
            };
            dst = tail;
            match run {
                gvar::PackedDeltaRun::Zero => {}
                gvar::PackedDeltaRun::Bytes(bytes) => {
                    for (p, &b) in head.iter_mut().zip(bytes) {
                        p[1] += delta_f32(i32::from(b.cast_signed())) * scalar;
                    }
                }
                gvar::PackedDeltaRun::Words(words) => {
                    for (p, &w) in head.iter_mut().zip(words) {
                        p[1] += delta_f32(i32::from(i16::from_be_bytes(w))) * scalar;
                    }
                }
            }
        })?;
        return (ok && dst.is_empty() && used_y == rem.len()).then_some(());
    }
    let used_x = gvar::visit_packed_deltas(data, count, |from, to, run| {
        if to <= start {
            return;
        }
        let skip = start.saturating_sub(from);
        let dst = &mut sums[from + skip..to];
        match run {
            gvar::PackedDeltaRun::Zero => {}
            gvar::PackedDeltaRun::Bytes(bytes) => {
                for (p, &b) in dst.iter_mut().zip(&bytes[skip..]) {
                    p[0] += delta_f32(i32::from(b.cast_signed())) * scalar;
                }
            }
            gvar::PackedDeltaRun::Words(words) => {
                for (p, &w) in dst.iter_mut().zip(&words[skip..]) {
                    p[0] += delta_f32(i32::from(i16::from_be_bytes(w))) * scalar;
                }
            }
        }
    })?;
    let rem = data.get(used_x..)?;
    let used_y = gvar::visit_packed_deltas(rem, count, |from, to, run| {
        if to <= start {
            return;
        }
        let skip = start.saturating_sub(from);
        let dst = &mut sums[from + skip..to];
        match run {
            gvar::PackedDeltaRun::Zero => {}
            gvar::PackedDeltaRun::Bytes(bytes) => {
                for (p, &b) in dst.iter_mut().zip(&bytes[skip..]) {
                    p[1] += delta_f32(i32::from(b.cast_signed())) * scalar;
                }
            }
            gvar::PackedDeltaRun::Words(words) => {
                for (p, &w) in dst.iter_mut().zip(&words[skip..]) {
                    p[1] += delta_f32(i32::from(i16::from_be_bytes(w))) * scalar;
                }
            }
        }
    })?;
    (used_y == rem.len()).then_some(())
}

#[inline]
fn init_packed_deltas_ft_small(
    data: &[u8],
    sums: &mut Vec<[i32; 2]>,
    count: usize,
    scalar: i32,
) -> Option<()> {
    const ZEROS8: [[i32; 2]; 8] = [[0; 2]; 8];
    sums.reserve(count);
    let used_x = gvar::visit_packed_deltas(data, count, |from, to, run| match run {
        gvar::PackedDeltaRun::Zero => {
            if let Some(zeros) = ZEROS8.get(..to - from) {
                sums.extend_from_slice(zeros);
            } else {
                sums.resize(to, [0; 2]);
            }
        }
        gvar::PackedDeltaRun::Bytes(bytes) => {
            sums.extend(
                bytes
                    .iter()
                    .map(|&b| [i32::from(b.cast_signed()).wrapping_mul(scalar), 0]),
            );
        }
        gvar::PackedDeltaRun::Words(words) => {
            sums.extend(
                words
                    .iter()
                    .map(|&w| [i32::from(i16::from_be_bytes(w)).wrapping_mul(scalar), 0]),
            );
        }
    })?;
    let rem = data.get(used_x..)?;
    if sums.len() != count {
        return None;
    }
    let mut dst = sums.get_mut(..count)?;
    let mut ok = true;
    let used_y = gvar::visit_packed_deltas(rem, count, |from, to, run| {
        let Some((head, tail)) = core::mem::take(&mut dst).split_at_mut_checked(to - from) else {
            ok = false;
            return;
        };
        dst = tail;
        match run {
            gvar::PackedDeltaRun::Zero => {}
            gvar::PackedDeltaRun::Bytes(bytes) => {
                for (p, &b) in head.iter_mut().zip(bytes) {
                    p[1] = i32::from(b.cast_signed()).wrapping_mul(scalar);
                }
            }
            gvar::PackedDeltaRun::Words(words) => {
                for (p, &w) in head.iter_mut().zip(words) {
                    p[1] = i32::from(i16::from_be_bytes(w)).wrapping_mul(scalar);
                }
            }
        }
    })?;
    (ok && dst.is_empty() && used_y == rem.len()).then_some(())
}

#[inline]
fn add_packed_deltas_ft(
    data: &[u8],
    sums: &mut [[i32; 2]],
    count: usize,
    scalar: i32,
    small: bool,
) -> Option<()> {
    let sums = sums.get_mut(..count)?;
    let mut dst = &mut *sums;
    let mut ok = true;
    let used_x = if small {
        gvar::visit_packed_deltas(data, count, |from, to, run| {
            let Some((head, tail)) = core::mem::take(&mut dst).split_at_mut_checked(to - from)
            else {
                ok = false;
                return;
            };
            dst = tail;
            match run {
                gvar::PackedDeltaRun::Zero => {}
                gvar::PackedDeltaRun::Bytes(bytes) => {
                    for (p, &b) in head.iter_mut().zip(bytes) {
                        p[0] = p[0].wrapping_add(i32::from(b.cast_signed()).wrapping_mul(scalar));
                    }
                }
                gvar::PackedDeltaRun::Words(words) => {
                    for (p, &w) in head.iter_mut().zip(words) {
                        p[0] = p[0]
                            .wrapping_add(i32::from(i16::from_be_bytes(w)).wrapping_mul(scalar));
                    }
                }
            }
        })?
    } else {
        gvar::visit_packed_deltas(data, count, |from, to, run| {
            let Some((head, tail)) = core::mem::take(&mut dst).split_at_mut_checked(to - from)
            else {
                ok = false;
                return;
            };
            dst = tail;
            match run {
                gvar::PackedDeltaRun::Zero => {}
                gvar::PackedDeltaRun::Bytes(bytes) => {
                    for (p, &b) in head.iter_mut().zip(bytes) {
                        p[0] = p[0].wrapping_add(mul_fix(i32::from(b.cast_signed()) << 16, scalar));
                    }
                }
                gvar::PackedDeltaRun::Words(words) => {
                    for (p, &w) in head.iter_mut().zip(words) {
                        p[0] = p[0]
                            .wrapping_add(mul_fix(i32::from(i16::from_be_bytes(w)) << 16, scalar));
                    }
                }
            }
        })?
    };
    if !ok || !dst.is_empty() {
        return None;
    }
    let rem = data.get(used_x..)?;
    let mut dst = sums;
    let mut ok = true;
    let used_y = if small {
        gvar::visit_packed_deltas(rem, count, |from, to, run| {
            let Some((head, tail)) = core::mem::take(&mut dst).split_at_mut_checked(to - from)
            else {
                ok = false;
                return;
            };
            dst = tail;
            match run {
                gvar::PackedDeltaRun::Zero => {}
                gvar::PackedDeltaRun::Bytes(bytes) => {
                    for (p, &b) in head.iter_mut().zip(bytes) {
                        p[1] = p[1].wrapping_add(i32::from(b.cast_signed()).wrapping_mul(scalar));
                    }
                }
                gvar::PackedDeltaRun::Words(words) => {
                    for (p, &w) in head.iter_mut().zip(words) {
                        p[1] = p[1]
                            .wrapping_add(i32::from(i16::from_be_bytes(w)).wrapping_mul(scalar));
                    }
                }
            }
        })?
    } else {
        gvar::visit_packed_deltas(rem, count, |from, to, run| {
            let Some((head, tail)) = core::mem::take(&mut dst).split_at_mut_checked(to - from)
            else {
                ok = false;
                return;
            };
            dst = tail;
            match run {
                gvar::PackedDeltaRun::Zero => {}
                gvar::PackedDeltaRun::Bytes(bytes) => {
                    for (p, &b) in head.iter_mut().zip(bytes) {
                        p[1] = p[1].wrapping_add(mul_fix(i32::from(b.cast_signed()) << 16, scalar));
                    }
                }
                gvar::PackedDeltaRun::Words(words) => {
                    for (p, &w) in head.iter_mut().zip(words) {
                        p[1] = p[1]
                            .wrapping_add(mul_fix(i32::from(i16::from_be_bytes(w)) << 16, scalar));
                    }
                }
            }
        })?
    };
    (ok && dst.is_empty() && used_y == rem.len()).then_some(())
}

/// [`Instance::ft_gvar_deltas`] at 16.16 coordinates that are not those of a
/// location. `shared` has the scalars of the shared tuples, or nothing.
pub fn ft_deltas_at<I: Iterator<Item = usize>>(
    table: &Gvar<'_>,
    glyph: u32,
    coords: &[i32],
    shared: &[i32],
    count: usize,
    ends: impl Fn() -> I,
    original: impl Fn(usize) -> [i32; 2],
    scratch: &mut FtScratch,
) -> Result<bool, GvarError> {
    let mut fill_ends = |out: &mut Vec<(usize, usize)>| fill_contour_ends(&ends, out);
    ft_deltas_parts(
        table,
        glyph,
        coords,
        shared,
        count,
        &mut fill_ends,
        &FnOriginal(original),
        &mut scratch.deltas,
        &mut scratch.work,
    )
}

/// [`Instance::ft_gvar_deltas_points`] at 16.16 coordinates that are not those
/// of a location. `shared` has the scalars of the shared tuples, or nothing.
pub fn ft_deltas_at_points<I: Iterator<Item = usize>>(
    table: &Gvar<'_>,
    glyph: u32,
    coords: &[i32],
    shared: &[i32],
    points: &[sofel_geom::Point],
    phantoms: &[sofel_geom::Point; 4],
    ends: impl Fn() -> I,
    scratch: &mut FtScratch,
) -> Result<bool, GvarError> {
    let mut fill_ends = |out: &mut Vec<(usize, usize)>| fill_contour_ends(&ends, out);
    ft_deltas_parts(
        table,
        glyph,
        coords,
        shared,
        points.len().saturating_add(4),
        &mut fill_ends,
        &FontUnitPoints(points, phantoms),
        &mut scratch.deltas,
        &mut scratch.work,
    )
}

/// Apply FreeType's gvar tuples to 16.16 original points.
pub fn apply_ft(
    table: &Gvar<'_>,
    glyph: u32,
    coords: &[i32],
    shared: &[i32],
    points: &mut [Point<i32>],
    scratch: &mut FtScratch,
) -> Result<bool, GvarError> {
    let mut fill_ends =
        |out: &mut Vec<(usize, usize)>| fill_contour_ends(|| point_ends(points), out);
    if !ft_deltas_parts(
        table,
        glyph,
        coords,
        shared,
        points.len(),
        &mut fill_ends,
        &(&*points),
        &mut scratch.deltas,
        &mut scratch.work,
    )? {
        return Ok(false);
    }
    for (point, delta) in points.iter_mut().zip(&scratch.deltas) {
        point.x = point.x.wrapping_add(delta[0]);
        point.y = point.y.wrapping_add(delta[1]);
    }
    Ok(true)
}

#[inline]
fn ft_deltas_parts<C: FtCoord, O: OriginalPoints<i32>>(
    table: &Gvar<'_>,
    glyph: u32,
    coords: &[C],
    shared: &[i32],
    count: usize,
    fill_ends: FillEnds<'_>,
    original: &O,
    sums: &mut Vec<[i32; 2]>,
    work: &mut TupleWork<i32>,
) -> Result<bool, GvarError> {
    sums.clear();
    let Some(mut scanner) = table
        .scan_tuples(glyph)
        .map_err(|_| GvarError::InvalidData)?
    else {
        return Ok(false);
    };
    if count < 4 {
        return Err(GvarError::InvalidData);
    }
    let shared_points = scanner.shared_points();
    let shared_is_all = shared_points.is_none_or(|p| p.is_all());
    work.start_glyph();
    while let Some((tuple_bytes, private, scalar)) = scanner
        .next_active(
            table,
            shared,
            |s| s == 0,
            |peak, middle| tuple_scalar_ft_tuple(coords, peak, middle),
        )
        .map_err(|_| GvarError::InvalidData)?
    {
        // A 16-bit delta times a factor up to 1 fits; mul_fix is exact.
        let small = (0..=0x10000).contains(&scalar);
        if let Some(delta_bytes) = all_points_delta_bytes(tuple_bytes, private, shared_is_all)? {
            if sums.is_empty() {
                if small {
                    init_packed_deltas_ft_small(delta_bytes, sums, count, scalar)
                        .ok_or(GvarError::InvalidData)?;
                    continue;
                }
                sums.resize(count, [0; 2]);
            }
            add_packed_deltas_ft(delta_bytes, sums, count, scalar, small)
                .ok_or(GvarError::InvalidData)?;
            continue;
        }
        let listed = work
            .read((tuple_bytes, private), shared_points, count)
            .ok_or(GvarError::InvalidData)?;
        if sums.is_empty() {
            if small && listed == Listed::All {
                let xs = work.xs.get(..count).unwrap_or(&[]);
                let ys = work.ys.get(..count).unwrap_or(&[]);
                sums.extend(
                    xs.iter()
                        .zip(ys)
                        .map(|(&x, &y)| [x.wrapping_mul(scalar), y.wrapping_mul(scalar)]),
                );
                continue;
            }
            sums.resize(count, [0; 2]);
        }
        if listed == Listed::All {
            let xs = work.xs.get(..count).unwrap_or(&[]);
            let ys = work.ys.get(..count).unwrap_or(&[]);
            let deltas = sums.iter_mut().zip(xs.iter().zip(ys));
            if small {
                for (sum, (&x, &y)) in deltas {
                    sum[0] = sum[0].wrapping_add(x.wrapping_mul(scalar));
                    sum[1] = sum[1].wrapping_add(y.wrapping_mul(scalar));
                }
            } else {
                for (sum, (&x, &y)) in deltas {
                    sum[0] = sum[0].wrapping_add(mul_fix(x << 16, scalar));
                    sum[1] = sum[1].wrapping_add(mul_fix(y << 16, scalar));
                }
            }
            continue;
        }
        work.spread::<FtEngine, _>(
            listed,
            fill_ends,
            original,
            |delta| {
                if small {
                    delta.wrapping_mul(scalar)
                } else {
                    mul_fix(delta << 16, scalar)
                }
            },
            |index, delta| {
                let sum = &mut sums[index];
                sum[0] = sum[0].wrapping_add(delta[0]);
                sum[1] = sum[1].wrapping_add(delta[1]);
            },
        );
    }
    if sums.is_empty() {
        // Every scalar was 0.
        sums.resize(count, [0; 2]);
    }
    Ok(true)
}

/// The points that end a contour.
fn point_ends<T>(points: &[Point<T>]) -> impl Iterator<Item = usize> + '_ {
    points
        .iter()
        .enumerate()
        .filter_map(|(index, point)| point.end.then_some(index))
}

fn contour_ranges<T>(
    points: &[Point<T>],
) -> impl Iterator<Item = core::ops::RangeInclusive<usize>> + '_ {
    let mut first = 0;
    points.iter().enumerate().filter_map(move |(last, point)| {
        if point.end {
            let range = first..=last;
            first = last + 1;
            Some(range)
        } else {
            None
        }
    })
}

/// Infer omitted contour deltas from the explicitly referenced points.
pub fn infer_hb(
    original: &[Point<f32>],
    deltas: &mut [Point<f32>],
    explicit: &[bool],
) -> Result<(), GvarError> {
    let mut scratch = Vec::new();
    infer_hb_with_scratch(original, deltas, explicit, &mut scratch)
}

fn infer_hb_with_scratch(
    original: &[Point<f32>],
    deltas: &mut [Point<f32>],
    explicit: &[bool],
    indices: &mut Vec<usize>,
) -> Result<(), GvarError> {
    if original.len() != deltas.len() || original.len() != explicit.len() {
        return Err(GvarError::InvalidData);
    }
    for range in contour_ranges(original) {
        indices.clear();
        indices.extend(range.clone().filter(|&index| explicit[index]));
        if indices.len() == 1 {
            let one = deltas[indices[0]];
            for index in range {
                if !explicit[index] {
                    deltas[index].x = one.x;
                    deltas[index].y = one.y;
                }
            }
        } else if indices.len() > 1 {
            for pair in 0..indices.len() {
                let prev = indices[pair];
                let next = indices[(pair + 1) % indices.len()];
                let mut index = if prev == *range.end() {
                    *range.start()
                } else {
                    prev + 1
                };
                while index != next {
                    deltas[index].x = infer_hb_axis(
                        original[index].x,
                        original[prev].x,
                        original[next].x,
                        deltas[prev].x,
                        deltas[next].x,
                    );
                    deltas[index].y = infer_hb_axis(
                        original[index].y,
                        original[prev].y,
                        original[next].y,
                        deltas[prev].y,
                        deltas[next].y,
                    );
                    index = if index == *range.end() {
                        *range.start()
                    } else {
                        index + 1
                    };
                }
            }
        }
    }
    Ok(())
}

fn infer_hb_axis(value: f32, prev: f32, next: f32, prev_delta: f32, next_delta: f32) -> f32 {
    if prev == next {
        return if prev_delta == next_delta {
            prev_delta
        } else {
            0.0
        };
    }
    if value <= prev.min(next) {
        return if prev < next { prev_delta } else { next_delta };
    }
    if value >= prev.max(next) {
        return if prev > next { prev_delta } else { next_delta };
    }
    prev_delta + ((value - prev) / (next - prev)) * (next_delta - prev_delta)
}

#[cfg(test)]
fn infer_ft(original: &[Point<i32>], out: &mut [Point<i32>], explicit: &[bool]) {
    let mut scratch = Vec::new();
    infer_ft_with_scratch(original, out, explicit, &mut scratch);
}

#[cfg(test)]
fn infer_ft_with_scratch(
    original: &[Point<i32>],
    out: &mut [Point<i32>],
    explicit: &[bool],
    indices: &mut Vec<usize>,
) {
    for range in contour_ranges(original) {
        indices.clear();
        indices.extend(range.clone().filter(|&index| explicit[index]));
        if indices.len() == 1 {
            let one = indices[0];
            let dx = out[one].x.wrapping_sub(original[one].x);
            let dy = out[one].y.wrapping_sub(original[one].y);
            for index in range {
                if !explicit[index] {
                    out[index].x = original[index].x.wrapping_add(dx);
                    out[index].y = original[index].y.wrapping_add(dy);
                }
            }
        } else if indices.len() > 1 {
            for pair in 0..indices.len() {
                let prev = indices[pair];
                let next = indices[(pair + 1) % indices.len()];
                let mut index = if prev == *range.end() {
                    *range.start()
                } else {
                    prev + 1
                };
                while index != next {
                    out[index].x = infer_ft_axis(
                        original[index].x,
                        original[prev].x,
                        original[next].x,
                        out[prev].x,
                        out[next].x,
                        out[index].x,
                    );
                    out[index].y = infer_ft_axis(
                        original[index].y,
                        original[prev].y,
                        original[next].y,
                        out[prev].y,
                        out[next].y,
                        out[index].y,
                    );
                    index = if index == *range.end() {
                        *range.start()
                    } else {
                        index + 1
                    };
                }
            }
        }
    }
}

#[cfg(test)]
fn infer_ft_axis(
    value: i32,
    prev: i32,
    next: i32,
    prev_out: i32,
    next_out: i32,
    current: i32,
) -> i32 {
    let (first, last, first_out, last_out) = if prev <= next {
        (prev, next, prev_out, next_out)
    } else {
        (next, prev, next_out, prev_out)
    };
    if first == last && first_out != last_out {
        return current;
    }
    let d1 = first_out.wrapping_sub(first);
    let d2 = last_out.wrapping_sub(last);
    if value <= first {
        return value.wrapping_add(d1);
    }
    if value >= last {
        return value.wrapping_add(d2);
    }
    let scale = if first == last {
        0
    } else {
        div_fix(last_out.wrapping_sub(first_out), last.wrapping_sub(first))
    };
    first_out.wrapping_add(mul_fix(value.wrapping_sub(first), scale))
}

#[cfg(test)]
mod tests {
    use super::{
        FtScratch, HbScratch, Point, apply_ft, apply_ft_phantoms, apply_hb, infer_ft, infer_hb,
        tuple_scalar_ft, tuple_scalar_hb,
    };
    use alloc::{vec, vec::Vec};
    use sofel_read::gvar::{Gvar, TAG};

    fn one_all_points_tuple() -> Vec<u8> {
        let mut data = vec![
            0, 1, 0, 0, // version 1
            0, 1, 0, 0, // one axis, no shared tuple
            0, 0, 0, 24, // shared tuple offset
            0, 1, 0, 0, // one glyph, short offsets
            0, 0, 0, 24, // glyph data offset
            0, 0, 0, 8, // glyph bytes are 16 bytes
            0, 1, 0, 10, // one tuple, serialized data at 10
            0, 6, 0x80, 0, 0x40, 0, // embedded peak, one axis
            3, 10, 20, 30, 40, 0x83, // x deltas and zero y deltas
        ];
        assert_eq!(data.len(), 40);
        data.shrink_to_fit();
        data
    }

    #[test]
    fn adr0047_i3_active_private_and_zero_scalar_tuples_preserve_deltas() {
        let bytes = [
            0, 1, 0, 0, 0, 1, 0, 0, // version and one axis
            0, 0, 0, 24, 0, 1, 0, 0, // shared tuple offset and glyph count
            0, 0, 0, 24, 0, 0, 0, 21, // glyph data offset and 42-byte glyph
            0, 3, 0, 22, // three tuples, data after 18 header bytes
            0, 6, 0x80, 0, 0x40, 0, // all points, positive peak
            0, 7, 0xa0, 0, 0x40, 0, // private points, positive peak
            0, 7, 0xa0, 0, 0xc0, 0, // private points, negative peak
            3, 10, 20, 30, 40, 0x83, // first x and zero y deltas
            0, 3, 1, 1, 1, 1, 0x83, // private all points, positive deltas
            0, 3, 99, 99, 99, 99, 0x83, // zero-scalar tuple must not apply
            0,    // short-offset padding
        ];
        let parsed = Gvar::new(&bytes, TAG);
        assert!(parsed.is_ok());
        let Some(table) = parsed.ok() else { return };
        let mut hb = [Point::default(); 4];
        let mut budget = 8;
        assert_eq!(
            apply_hb(
                &table,
                0,
                &[0x2000],
                &[],
                &mut hb,
                &mut HbScratch::default(),
                false,
                &mut budget,
            ),
            Ok(true)
        );
        assert_eq!(hb.map(|point| point.x), [5.5, 10.5, 15.5, 20.5]);
        let mut ft = [Point::default(); 4];
        assert_eq!(
            apply_ft(
                &table,
                0,
                &[0x8000],
                &[],
                &mut ft,
                &mut FtScratch::default()
            ),
            Ok(true)
        );
        assert_eq!(
            ft.map(|point| point.x),
            [5, 10, 15, 20].map(|x| (x << 16) + 0x8000)
        );
    }

    #[test]
    fn adr0030_i1_ft_cumulative_tuple_rounding() {
        let peak = [0x4000, 0x6000];
        assert_eq!(tuple_scalar_ft(&[0x8000, 0x4000], &peak, None), 5461);
        assert_eq!(
            tuple_scalar_hb(&[0x2000, 0x1000], &peak, None).to_bits(),
            (1.0f32 / 12.0).to_bits()
        );
    }

    #[test]
    fn adr0030_i7_tuple_boundaries() {
        let peak = [0x2000];
        let middle = Some((&[0x2000][..], &[0x4000][..]));
        assert_eq!(tuple_scalar_hb(&[0x2000], &peak, middle), 1.0);
        assert_eq!(tuple_scalar_ft(&[0x8000], &peak, middle), 0x10000);
        assert_eq!(tuple_scalar_hb(&[0], &peak, None), 0.0);
        assert_eq!(tuple_scalar_ft(&[0], &peak, None), 0);
    }

    #[test]
    #[allow(
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::unwrap_used
    )]
    fn adr0030_i7_generated_phantom_deltas_and_ft_tuple_order() {
        // Two contour points followed by four phantoms. The first tuple
        // names every point; the second names only points 1, 2, and 5.
        let all_header = [0, 14, 0x80, 0, 0x40, 0];
        let private_header = [0, 13, 0xa0, 0, 0x40, 0];
        let mut seed = 29u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed.to_be_bytes()[0]
        };
        for case in 0..1000 {
            let mut all_data = Vec::new();
            let mut private_data = vec![3, 2, 1, 1, 3];
            for _ in 0..2 {
                all_data.push(5);
                all_data.extend((0..6).map(|_| next()));
                private_data.push(2);
                private_data.extend((0..3).map(|_| next()));
            }
            let coord = match case % 4 {
                0 => 0,
                1 => 16384,
                _ => i32::from(u16::from_be_bytes([next(), next()]) % 16385),
            };
            let bytes = |reverse| {
                let mut data = one_all_points_tuple();
                data.truncate(24);
                data[23] = 22; // 44 bytes of glyph data
                data.extend([0, 2, 0, 16]);
                let mut tuples = [(all_header, &all_data), (private_header, &private_data)];
                if reverse {
                    tuples.reverse();
                }
                for (header, _) in &tuples {
                    data.extend(header);
                }
                for (_, deltas) in tuples {
                    data.extend(deltas);
                }
                data.push(0);
                data
            };

            let forward = bytes(false);
            let table = Gvar::new(&forward, TAG).unwrap();
            let mut full_hb = [Point::default(); 6];
            full_hb[1].end = true;
            let mut only_hb = full_hb;
            for (points, only) in [(&mut full_hb, false), (&mut only_hb, true)] {
                apply_hb(
                    &table,
                    0,
                    &[coord],
                    &[],
                    points,
                    &mut HbScratch::default(),
                    only,
                    &mut 12,
                )
                .unwrap();
            }
            assert_eq!(full_hb[2..], only_hb[2..], "case {case}");

            let full_ft = |table: &Gvar<'_>| {
                let mut points = [Point::default(); 6];
                points[1].end = true;
                apply_ft(
                    table,
                    0,
                    &[coord * 4],
                    &[],
                    &mut points,
                    &mut FtScratch::default(),
                )
                .unwrap();
                points
            };
            let full = full_ft(&table);
            let mut only = [Point::default(); 4];
            apply_ft_phantoms(&table, 0, &[coord * 4], &[], 2, &mut only).unwrap();
            assert_eq!(full[2..], only, "case {case}");
            let reversed = bytes(true);
            assert_eq!(
                full,
                full_ft(&Gvar::new(&reversed, TAG).unwrap()),
                "case {case}"
            );
        }
    }

    #[test]
    fn adr0030_i7_all_points_and_phantom_only_match() {
        let bytes = one_all_points_tuple();
        let parsed = Gvar::new(&bytes, TAG);
        assert!(parsed.is_ok());
        let Some(gvar) = parsed.ok() else { return };
        let mut all = [Point::default(); 4];
        let mut only = all;
        let mut scratch = HbScratch::default();
        let mut budget = 4;
        assert_eq!(
            apply_hb(
                &gvar,
                0,
                &[0x2000],
                &[],
                &mut all,
                &mut scratch,
                false,
                &mut budget,
            ),
            Ok(true)
        );
        let mut budget = 4;
        assert_eq!(
            apply_hb(
                &gvar,
                0,
                &[0x2000],
                &[],
                &mut only,
                &mut scratch,
                true,
                &mut budget,
            ),
            Ok(true)
        );
        assert_eq!(all, only);
        assert_eq!(all.map(|point| point.x), [5.0, 10.0, 15.0, 20.0]);

        let mut ft = [Point::default(); 4];
        assert_eq!(
            apply_ft(&gvar, 0, &[0x8000], &[], &mut ft, &mut FtScratch::default()),
            Ok(true)
        );
        assert_eq!(ft.map(|point| point.x), [5, 10, 15, 20].map(|x| x << 16));
    }

    #[test]
    fn adr0048_i2_ft_phantom_only_matches_full_at_zero_outline_points() {
        let bytes = one_all_points_tuple();
        let Ok(gvar) = Gvar::new(&bytes, TAG) else {
            return;
        };
        let mut full = [Point::default(); 4];
        let mut only = full;
        assert_eq!(
            apply_ft(
                &gvar,
                0,
                &[0x8000],
                &[],
                &mut full,
                &mut FtScratch::default()
            ),
            Ok(true)
        );
        assert_eq!(
            apply_ft_phantoms(&gvar, 0, &[0x8000], &[], 0, &mut only),
            Ok(true)
        );
        assert_eq!(full, only);
    }

    #[test]
    fn adr0030_i10_gvar_budget_is_exact() {
        let bytes = one_all_points_tuple();
        let parsed = Gvar::new(&bytes, TAG);
        assert!(parsed.is_ok());
        let Some(gvar) = parsed.ok() else { return };
        let mut points = [Point::default(); 4];
        let mut budget = 3;
        assert!(
            apply_hb(
                &gvar,
                0,
                &[0x2000],
                &[],
                &mut points,
                &mut HbScratch::default(),
                false,
                &mut budget
            )
            .is_err()
        );
        assert_eq!(points, [Point::default(); 4]);
    }

    #[test]
    fn adr0030_i7_iup_two_references_and_single_reference() {
        let hb_original = [
            Point {
                x: 0.0,
                y: 0.0,
                end: false,
            },
            Point {
                x: 50.0,
                y: 0.0,
                end: false,
            },
            Point {
                x: 100.0,
                y: 0.0,
                end: true,
            },
        ];
        let mut hb_deltas = [
            Point {
                x: 10.0,
                ..Point::default()
            },
            Point::default(),
            Point {
                x: 20.0,
                ..Point::default()
            },
        ];
        assert!(infer_hb(&hb_original, &mut hb_deltas, &[true, false, true]).is_ok());
        assert_eq!(hb_deltas[1].x, 15.0);
        hb_deltas.fill(Point::default());
        hb_deltas[1].x = 7.0;
        assert!(infer_hb(&hb_original, &mut hb_deltas, &[false, true, false]).is_ok());
        assert_eq!(hb_deltas.map(|point| point.x), [7.0; 3]);

        let ft_original = [
            Point {
                x: 0,
                y: 0,
                end: false,
            },
            Point {
                x: 50 << 16,
                y: 0,
                end: false,
            },
            Point {
                x: 100 << 16,
                y: 0,
                end: true,
            },
        ];
        let mut ft_out = ft_original;
        ft_out[0].x += 10 << 16;
        ft_out[2].x += 20 << 16;
        infer_ft(&ft_original, &mut ft_out, &[true, false, true]);
        // FT_DivFix rounds the 1.1 slope to 16.16 before multiplying.
        assert_eq!(ft_out[1].x, (65 << 16) + 20);
        ft_out = ft_original;
        ft_out[1].x += 7 << 16;
        infer_ft(&ft_original, &mut ft_out, &[false, true, false]);
        assert_eq!(ft_out.map(|point| point.x), [7 << 16, 57 << 16, 107 << 16]);
    }
}

/// Apply HarfBuzz control-value deltas to big-endian FWORD entries.
pub fn apply_cvar_hb(cvt: &mut [u8], cvar: &[u8], coords: &[i32]) -> Result<(), GvarError> {
    let axes = u16::try_from(coords.len()).map_err(|_| GvarError::InvalidData)?;
    let Some(store) = gvar::GlyphVariationData::from_cvar(cvar, axes) else {
        return Ok(());
    };
    let mut sums = alloc::vec![0.0f32; cvt.len()/2];
    let shared = store.shared_points();
    for tuple in store.tuples() {
        let tuple = tuple.ok_or(GvarError::InvalidData)?;
        let Some(peak) = tuple.embedded_peak() else {
            continue;
        };
        let region = tuple.intermediate();
        let scalar = tuple_scalar_hb_tuple(coords, &peak, region.as_ref().map(|(s, e)| (s, e)));
        if scalar == 0.0 {
            continue;
        }
        let deltas = tuple
            .cvt_deltas(sums.len(), shared)
            .ok_or(GvarError::InvalidData)?;
        if let Some(indices) = tuple.points().or(shared).filter(|p| !p.is_all()) {
            for (i, d) in indices.iter().zip(deltas.iter()) {
                if let Some(sum) = sums.get_mut(i as usize) {
                    *sum += f32::from(d) * scalar;
                }
            }
        } else {
            for (sum, d) in sums.iter_mut().zip(deltas.iter()) {
                *sum += f32::from(d) * scalar;
            }
        }
    }
    for (word, delta) in cvt.as_chunks_mut::<2>().0.iter_mut().zip(sums) {
        let rounded = sofel_geom::float::hb_clamp_to_i32(sofel_geom::float::hb_roundf32(delta));
        let [_, _, a, b] = rounded.to_be_bytes();
        *word = i16::from_be_bytes(*word)
            .wrapping_add(i16::from_be_bytes([a, b]))
            .to_be_bytes();
    }
    Ok(())
}

/// Load the TrueType CVT in unscaled 26.6 font units, as tt_face_vary_cvt
/// does before the size-specific scaling step.
fn varied_cvt(
    cvt: &[u8],
    store: Option<gvar::GlyphVariationData<'_>>,
    gvar: Option<&Gvar<'_>>,
    coords: &[i32],
) -> Option<Vec<i32>> {
    let mut values: Vec<_> = cvt
        .as_chunks::<2>()
        .0
        .iter()
        .map(|v| i32::from(i16::from_be_bytes([v[0], v[1]])) << 6)
        .collect();
    let Some(store) = store else {
        return Some(values);
    };
    let mut adjustments = alloc::vec![0i64; values.len()];
    let shared = store.shared_points();
    for tuple in store.tuples() {
        let tuple = tuple?;
        let peak = resolve_tuple_peak(gvar, &tuple).ok()?;
        let middle = tuple.intermediate();
        let scalar = tuple_scalar_ft_tuple(coords, &peak, middle.as_ref().map(|(a, b)| (a, b)));
        if scalar == 0 {
            continue;
        }
        let points = if tuple.private_points() {
            tuple.points()
        } else {
            shared
        };
        let Some(points) = points else { continue };
        let Some(deltas) = tuple.cvt_deltas(values.len(), shared) else {
            continue;
        };
        if points.is_all() {
            for (sum, delta) in adjustments.iter_mut().zip(deltas.iter()) {
                *sum += i64::from(delta) * i64::from(scalar);
            }
        } else {
            for (index, delta) in points.iter().zip(deltas.iter()) {
                if let Some(sum) = adjustments.get_mut(index as usize) {
                    *sum += i64::from(delta) * i64::from(scalar);
                }
            }
        }
    }
    for (value, sum) in values.iter_mut().zip(adjustments) {
        *value = value.checked_add(i32::try_from((sum + 512) >> 10).ok()?)?;
    }
    Some(values)
}

impl Instance<'_, '_, '_, '_> {
    /// TrueType control values at the instance location, before ppem scaling,
    /// in 26.6 font units. Returns None for absent control values or an
    /// invalid tuple header.
    pub fn ft_control_values(&self) -> Option<Vec<i32>> {
        use sofel_read::{Tag, fvar};
        let font = self.font();
        let cvt = font.table(Tag::new(b"cvt "))?;
        let coords: Vec<_> = self.ft_coords().iter().map(|v| v.0).collect();
        if coords.iter().all(|v| *v == 0) {
            return varied_cvt(cvt, None, None, &coords);
        }
        let store = match font.table(Tag::new(b"cvar")) {
            Some(bytes) if bytes.starts_with(&[0, 1, 0, 0]) => {
                let axes = fvar::Fvar::new(font.table(fvar::TAG)?).ok()?.axis_count();
                Some(gvar::GlyphVariationData::from_cvar(
                    bytes,
                    u16::try_from(axes).ok()?,
                )?)
            }
            _ => None,
        };
        varied_cvt(cvt, store, table(font).as_ref(), &coords)
    }
}

#[cfg(test)]
mod cvt_tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn adr0064_i1_cvt_rounds_after_combining_active_tuples() {
        // Two identical tuples at 1/128 of the peak. Each gives half of
        // one 26.6 unit, so their sum must be rounded only once.
        let bytes = [
            0, 1, 0, 0, 0, 2, 0, 20, 0, 4, 0xa0, 0, 0x40, 0, 0, 4, 0xa0, 0, 0x40, 0, 0, 1, 1, 255,
            0, 1, 1, 255,
        ];
        let store = gvar::GlyphVariationData::from_cvar(&bytes, 1).unwrap();
        assert_eq!(
            varied_cvt(&[0, 10, 255, 246], Some(store), None, &[512]),
            Some(alloc::vec![641, -641])
        );
    }

    #[test]
    fn adr0248_i3_gvar_shared_scalars_match_reference() {
        let peak_vec = |tuple: Tuple<'_>| -> Vec<i16> {
            (0..tuple.len())
                .map(|axis| tuple.axis(axis).unwrap_or(0))
                .collect()
        };
        let mut bytes = alloc::vec![
            0, 1, 0, 0, // version 1
            0, 3, // 3 axes
            0, 4, // 4 shared tuples
            0, 0, 0, 24, // shared tuples offset
            0, 0, // 0 glyphs
            0, 0, // flags (short offsets)
            0, 0, 0, 48, // glyph data offset
            0, 0, // glyph offset 0
            0, 0, // padding
        ];
        let tuples: [[i16; 3]; 4] = [
            [0x4000, 0, 0],
            [0x2000, -0x3000, 0x1000],
            [0, 0, 0],
            [-0x4000, 0x4000, -0x2000],
        ];
        for tuple in tuples {
            for axis in tuple {
                bytes.extend_from_slice(&axis.to_be_bytes());
            }
        }
        let table = Gvar::new(&bytes, gvar::TAG).unwrap();
        for hb_coords in [
            [0x4000, 0, 0],
            [0x2000, -0x1800, 0x0800],
            [-0x2000, 0x2000, -0x1000],
            [0, 0, 0],
        ] {
            let expected_hb: Vec<f32> = (0..table.shared_tuple_count())
                .map(|index| {
                    table
                        .shared_tuple(index)
                        .map(|peak| tuple_scalar_hb(&hb_coords, &peak_vec(peak), None))
                        .unwrap_or(0.0)
                })
                .collect();
            assert_eq!(
                shared_hb(&table, &hb_coords)
                    .iter()
                    .map(|v| v.to_bits())
                    .collect::<Vec<_>>(),
                expected_hb.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
            );

            let ft_coords = hb_coords.map(|c| c * 4);
            let expected_ft: Vec<i32> = (0..table.shared_tuple_count())
                .map(|index| {
                    table
                        .shared_tuple(index)
                        .map(|peak| tuple_scalar_ft(&ft_coords, &peak_vec(peak), None))
                        .unwrap_or(0)
                })
                .collect();
            assert_eq!(shared_ft(&table, &ft_coords), expected_ft);
        }
    }
}
