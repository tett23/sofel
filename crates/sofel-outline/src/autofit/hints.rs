//! Glyph hints shared by the writing systems of the automatic hinter.
//!
//! Ported from FreeType 2.15.0's `src/autofit/afhints.c` and
//! `src/autofit/afhints.h`. Copyright (C) 2003-2026 by David Turner,
//! Robert Wilhelm, and Werner Lemberg. Used under the FreeType License
//! (FTL); see THIRD_PARTY_NOTICES.md.
//!
//! FreeType links points, segments and edges with pointers; here they are
//! indices into the arrays of [`GlyphHints`]. Every write that FreeType
//! makes to a field, including the reuse of the `u` and `v` fields of the
//! points for unrelated purposes, is kept in the same order, since later
//! steps read whatever the earlier ones left.

// Point, segment and edge indices come from the loader's validated
// contours; the arithmetic is FreeType's on `FT_Pos` (64-bit `long`), whose
// values stay far from the limits for 16-bit font units.
// The casts are FreeType's: `FT_Short` fields truncate, and point and
// contour indices travel through signed `FT_Int` and `FT_Pos` values.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

use alloc::vec::Vec;

use sofel_geom::Point;

use super::calc::{corner_is_flat, div_fix, mul_fix};

pub(super) const DIR_NONE: i8 = 4;
pub(super) const DIR_RIGHT: i8 = 1;
pub(super) const DIR_LEFT: i8 = -1;
pub(super) const DIR_UP: i8 = 2;
pub(super) const DIR_DOWN: i8 = -2;

pub(super) const FLAG_CONIC: u16 = 1 << 0;
pub(super) const FLAG_CUBIC: u16 = 1 << 1;
pub(super) const FLAG_CONTROL: u16 = FLAG_CONIC | FLAG_CUBIC;
pub(super) const FLAG_TOUCH_X: u16 = 1 << 2;
pub(super) const FLAG_TOUCH_Y: u16 = 1 << 3;
pub(super) const FLAG_WEAK_INTERPOLATION: u16 = 1 << 4;
pub(super) const FLAG_IGNORE: u16 = 1 << 6;

pub(super) const EDGE_NORMAL: u8 = 0;
pub(super) const EDGE_ROUND: u8 = 1 << 0;
pub(super) const EDGE_SERIF: u8 = 1 << 1;
pub(super) const EDGE_DONE: u8 = 1 << 2;
pub(super) const EDGE_NEUTRAL: u8 = 1 << 3;
pub(super) const EDGE_NO_BLUE: u8 = 1 << 4;

pub(super) const SCALER_FLAG_NO_HORIZONTAL: u32 = 1;
pub(super) const SCALER_FLAG_NO_VERTICAL: u32 = 2;
pub(super) const SCALER_FLAG_NO_ADVANCE: u32 = 4;

/// `AF_DIMENSION_HORZ`: x coordinates, vertical segments and edges.
pub(super) const HORZ: usize = 0;
/// `AF_DIMENSION_VERT`: y coordinates, horizontal segments and edges.
pub(super) const VERT: usize = 1;

/// `AF_WidthRec`.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct Width {
    pub org: i64,
    pub cur: i64,
    pub fit: i64,
}

/// `AF_PointRec` without the positions, which [`GlyphHints`] keeps in
/// arrays of their own, and without `u` and `v`: see [`VSource`].
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct HintPoint {
    pub flags: u16,
    pub in_dir: i8,
    pub out_dir: i8,
    pub fx: i16,
    pub fy: i16,
    pub next: u32,
    pub prev: u32,
}

impl HintPoint {
    pub(super) fn next(&self) -> usize {
        self.next as usize
    }

    pub(super) fn prev(&self) -> usize {
        self.prev as usize
    }

    /// The coordinate along (`dim`) or across (`dim ^ 1`) the axis, in
    /// font units.
    #[inline(always)]
    pub(super) fn f(&self, dim: usize) -> i16 {
        if dim == HORZ { self.fx } else { self.fy }
    }
}

/// What FreeType's `v` field of every point holds. FreeType fills it as a
/// work area and a later step reads what the step before left; here the
/// step notes where the same value stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum VSource {
    /// The unscaled coordinate of this dimension.
    #[default]
    FontX,
    FontY,
    /// The original scaled coordinate of this dimension.
    ScaledX,
    ScaledY,
}

/// The index of a segment or an edge, or none. There are at most 1001
/// segments on an axis (see `find_segments`) and no more edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Link(u16);

impl Default for Link {
    fn default() -> Self {
        Self(u16::MAX)
    }
}

impl Link {
    fn new(index: Option<usize>) -> Self {
        Self(index.map_or(u16::MAX, |index| index as u16))
    }

    #[inline(always)]
    fn get(self) -> Option<usize> {
        (self.0 != u16::MAX).then_some(usize::from(self.0))
    }
}

macro_rules! links {
    ($($name:ident $set:ident),*) => {$(
        #[inline(always)]
        pub(super) fn $name(&self) -> Option<usize> {
            self.$name.get()
        }

        #[inline(always)]
        pub(super) fn $set(&mut self, index: Option<usize>) {
            self.$name = Link::new(index);
        }
    )*};
}

macro_rules! indexes {
    ($($name:ident $set:ident $int:ty),*) => {$(
        #[inline(always)]
        pub(super) fn $name(&self) -> usize {
            self.$name as usize
        }

        #[inline(always)]
        pub(super) fn $set(&mut self, index: usize) {
            self.$name = index as $int;
        }
    )*};
}

/// `AF_SegmentRec`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Segment {
    pub flags: u8,
    pub dir: i8,
    pub pos: i16,
    pub delta: i16,
    pub min_coord: i16,
    pub max_coord: i16,
    pub height: i16,
    edge: Link,
    edge_next: u16,
    link: Link,
    serif: Link,
    /// The distance or the demerits of the link, below 2^17.
    pub score: i32,
    pub len: i32,
    first: u32,
    last: u32,
}

impl Segment {
    links!(edge set_edge, link set_link, serif set_serif);
    indexes!(edge_next set_edge_next u16, last set_last u32);

    #[inline(always)]
    pub(super) fn first(&self) -> usize {
        self.first as usize
    }

    /// `seg0` of `af_latin_hints_compute_segments`.
    pub(super) fn new(dir: i8, point: usize) -> Segment {
        Segment {
            flags: EDGE_NORMAL,
            dir,
            pos: 0,
            delta: 0,
            min_coord: 0,
            max_coord: 0,
            height: 0,
            edge: Link::default(),
            edge_next: 0,
            link: Link::default(),
            serif: Link::default(),
            score: 32000,
            len: 0,
            first: point as u32,
            last: point as u32,
        }
    }
}

/// `AF_EdgeRec`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Edge {
    pub opos: i64,
    pub pos: i64,
    pub scale: i64,
    /// The fitted position of the blue zone width this edge is aligned to
    /// (`blue_edge->fit`).
    pub blue_edge: Option<i64>,
    pub fpos: i16,
    pub flags: u8,
    pub dir: i8,
    link: Link,
    serif: Link,
    first: u16,
    last: u16,
}

impl Edge {
    links!(link set_link, serif set_serif);
    indexes!(first set_first u16, last set_last u16);
}

/// `AF_AxisHintsRec`.
#[derive(Clone, Debug, Default)]
pub(super) struct Axis {
    pub segments: Vec<Segment>,
    pub edges: Vec<Edge>,
    pub major_dir: i8,
}

/// What `link_segments` compares of a segment, in 8 bytes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pos: i16,
    min: i16,
    max: i16,
    segment: u16,
}

impl Span {
    /// Fills `spans` with the segments that go in the direction `dir`.
    pub(super) fn collect(spans: &mut Vec<Self>, segments: &[Segment], dir: i8) {
        spans.clear();
        spans.extend(
            segments
                .iter()
                .zip(0..)
                .filter(|(seg, _)| seg.dir == dir)
                .map(|(seg, segment)| Self {
                    pos: seg.pos,
                    min: seg.min_coord,
                    max: seg.max_coord,
                    segment,
                }),
        );
    }

    /// The length that the span and `seg` share, when the span is at least
    /// at `pos` and the length at least `least`.
    #[inline(always)]
    pub(super) fn overlap(&self, pos: i32, seg: &Segment, least: i32) -> Option<i32> {
        let max = i32::from(self.max.min(seg.max_coord));
        let min = i32::from(self.min.max(seg.min_coord));
        let len = max - min;
        ((i32::from(self.pos) >= pos) & (len >= least)).then_some(len)
    }

    /// The length that the span and `seg` share, when `self.pos > pos`
    /// and the length is at least `least`.
    #[inline(always)]
    pub(super) fn overlap_after(&self, pos: i16, seg: &Segment, least: i32) -> Option<i32> {
        let max = i32::from(self.max.min(seg.max_coord));
        let min = i32::from(self.min.max(seg.min_coord));
        let len = max - min;
        ((self.pos > pos) & (len >= least)).then_some(len)
    }

    #[inline(always)]
    pub(super) fn segment(&self) -> usize {
        usize::from(self.segment)
    }
}

/// `AF_GlyphHintsRec`.
#[derive(Clone, Debug, Default)]
pub(super) struct GlyphHints {
    pub x_scale: i64,
    pub x_delta: i64,
    pub y_scale: i64,
    pub y_delta: i64,
    pub points: Vec<HintPoint>,
    /// `ox` and `oy` of the points: the original scaled positions.
    pub org: [Vec<i64>; 2],
    /// `x` and `y` of the points: the current positions.
    pub cur: [Vec<i64>; 2],
    pub v_source: VSource,
    /// `u` and `v` while [`GlyphHints::reload`] runs: the distance to the
    /// next and the previous point that is not near.
    pub far: Vec<[i32; 2]>,
    /// The work area of `link_segments`.
    pub spans: Vec<Span>,
    /// The first point of each contour.
    pub contours: Vec<usize>,
    pub contour_y_minima: Vec<i64>,
    pub contour_y_maxima: Vec<i64>,
    pub axis: [Axis; 2],
    pub scaler_flags: u32,
    pub other_flags: u32,
    /// `hints->metrics->scaler.face->units_per_EM`.
    pub units_per_em: i64,
}

/// An outline in the form `af_glyph_hints_reload` reads: FreeType
/// coordinates, tags, and inclusive contour ends.
pub(super) struct OutlineRef<'a> {
    pub points: &'a [Point],
    pub tags: &'a [u8],
    pub ends: &'a [usize],
}

/// `af_sort_pos`.
pub(super) fn sort_pos(table: &mut [i64]) {
    for i in 1..table.len() {
        let mut j = i;
        while j > 0 {
            if table[j] >= table[j - 1] {
                break;
            }
            table.swap(j, j - 1);
            j -= 1;
        }
    }
}

/// `af_sort_and_quantize_widths`; returns the new count.
pub(super) fn sort_and_quantize_widths(table: &mut [Width], count: usize, threshold: i64) -> usize {
    // FreeType returns 1 for both 0 and 1 widths.
    if count <= 1 {
        return 1;
    }
    let table = &mut table[..count];
    for i in 1..count {
        let mut j = i;
        while j > 0 {
            if table[j].org >= table[j - 1].org {
                break;
            }
            table.swap(j, j - 1);
            j -= 1;
        }
    }
    let mut cur_idx = 0;
    let mut cur_val = table[cur_idx].org;
    let mut i = 1;
    while i < count {
        if table[i].org - cur_val > threshold || i == count - 1 {
            let mut sum = 0;
            if table[i].org - cur_val <= threshold && i == count - 1 {
                i += 1;
            }
            let mut j = cur_idx;
            while j < i {
                sum += table[j].org;
                table[j].org = 0;
                j += 1;
            }
            table[cur_idx].org = sum / j as i64;
            if i < count - 1 {
                cur_idx = i + 1;
                cur_val = table[cur_idx].org;
            }
        }
        i += 1;
    }
    let mut cur_idx = 1;
    for i in 1..count {
        if table[i].org != 0 {
            table[cur_idx] = table[i];
            cur_idx += 1;
        }
    }
    cur_idx
}

/// `af_direction_compute`: the axis whose distance is more than 14 times
/// the other one, if any.
#[inline(always)]
fn direction_compute(dx: i32, dy: i32) -> i8 {
    let horizontal = dx.abs() > 14 * dy.abs();
    let vertical = dy.abs() > 14 * dx.abs();
    let right_left = if dx > 0 { DIR_RIGHT } else { DIR_LEFT };
    let up_down = if dy > 0 { DIR_UP } else { DIR_DOWN };
    let vertical = if vertical { up_down } else { DIR_NONE };
    if horizontal { right_left } else { vertical }
}

impl Axis {
    /// `af_axis_hints_new_edge` with the edge zeroed: inserts a new edge
    /// sorted by `fpos` and returns its index.
    pub(super) fn new_edge(&mut self, fpos: i64, dir: i8, top_to_bottom: bool) -> usize {
        let mut at = self.edges.len();
        while at > 0 {
            let prev = i64::from(self.edges[at - 1].fpos);
            if if top_to_bottom {
                prev > fpos
            } else {
                prev < fpos
            } {
                break;
            }
            if prev == fpos && dir == self.major_dir {
                break;
            }
            at -= 1;
        }
        self.edges.insert(at, Edge::default());
        at
    }
}

impl GlyphHints {
    /// `af_glyph_hints_reload`. The contours must cover the points in
    /// order; otherwise the outline is taken as empty.
    pub(super) fn reload(&mut self, outline: &OutlineRef<'_>, postscript: bool) {
        for axis in &mut self.axis {
            axis.segments.clear();
            axis.edges.clear();
        }
        self.points.clear();
        self.contours.clear();
        self.v_source = VSource::default();
        let nc = outline.ends.len();
        prepare_len(&mut self.contour_y_minima, nc, 0);
        prepare_len(&mut self.contour_y_maxima, nc, 0);

        self.axis[HORZ].major_dir = DIR_UP;
        self.axis[VERT].major_dir = DIR_LEFT;
        if postscript {
            self.axis[HORZ].major_dir = DIR_DOWN;
            self.axis[VERT].major_dir = DIR_RIGHT;
        }
        let n = outline.points.len();
        if n == 0 {
            for positions in self.org.iter_mut().chain(&mut self.cur) {
                positions.clear();
            }
            return;
        }
        let (x_scale, y_scale, x_delta, y_delta) =
            (self.x_scale, self.y_scale, self.x_delta, self.y_delta);
        let [org_x, org_y] = &mut self.org;
        let [cur_x, cur_y] = &mut self.cur;
        scale_both_into(
            org_x,
            org_y,
            cur_x,
            cur_y,
            outline.points,
            x_scale,
            y_scale,
            x_delta,
            y_delta,
        );

        const FLAGS: [u16; 4] = [FLAG_CONIC, 0, FLAG_CUBIC, 0];
        if self.far.len() < n {
            self.far.resize(n, [0; 2]);
        }
        self.points.reserve(n);
        self.contours.reserve(nc);
        let mut first = 0;
        for &last in outline.ends {
            self.contours.push(first);
            let (Some(points), Some(tags)) = (
                outline.points.get(first..=last),
                outline.tags.get(first..=last),
            ) else {
                break;
            };
            let start = self.points.len();
            self.points.extend(
                points
                    .iter()
                    .zip(tags)
                    .zip(first as u32..)
                    .map(|((p, tag), i)| HintPoint {
                        flags: FLAGS[usize::from(tag & 3)],
                        in_dir: DIR_NONE,
                        out_dir: DIR_NONE,
                        fx: p.x as i16,
                        fy: p.y as i16,
                        next: i + 1,
                        prev: i.wrapping_sub(1),
                    }),
            );
            let contour = &mut self.points[start..];
            if let Some(p) = contour.first_mut() {
                p.prev = last as u32;
            }
            if let Some(p) = contour.last_mut() {
                p.next = first as u32;
            }
            analyze_contour(contour, &mut self.far[first..=last], self.units_per_em);
            first = last + 1;
        }
    }

    /// The value FreeType's `v` field of point `p` holds.
    pub(super) fn v(&self, p: usize) -> i64 {
        match self.v_source {
            VSource::FontX => i64::from(self.points[p].fx),
            VSource::FontY => i64::from(self.points[p].fy),
            VSource::ScaledX => self.org[HORZ][p],
            VSource::ScaledY => self.org[VERT][p],
        }
    }

    /// `af_glyph_hints_align_edge_points`.
    pub(super) fn align_edge_points(&mut self, dim: usize) {
        let touch_flag = touch_flag(dim);
        let axis = &self.axis[dim];
        let cur = &mut self.cur[dim];
        for seg in &axis.segments {
            let Some(e) = seg.edge() else {
                continue;
            };
            let pos = axis.edges[e].pos;
            let mut point = seg.first();
            loop {
                cur[point] = pos;
                let p = &mut self.points[point];
                p.flags |= touch_flag;
                if point == seg.last() {
                    break;
                }
                point = p.next();
            }
        }
    }

    /// `af_glyph_hints_align_strong_points`.
    pub(super) fn align_strong_points(&mut self, dim: usize) {
        if dim == HORZ {
            self.align_strong::<HORZ>();
        } else {
            self.align_strong::<VERT>();
        }
    }

    /// Moves the strong points that no edge has along dimension `DIM`.
    fn align_strong<const DIM: usize>(&mut self) {
        let touch_flag = if DIM == HORZ {
            FLAG_TOUCH_X
        } else {
            FLAG_TOUCH_Y
        };
        let edges = &mut self.axis[DIM].edges[..];
        let (Some(&first), Some(&last)) = (edges.first(), edges.last()) else {
            return;
        };
        let edge_count = edges.len();
        let points_iter = self
            .points
            .iter_mut()
            .zip(&self.org[DIM])
            .zip(&mut self.cur[DIM]);
        if edge_count <= 8 {
            for ((point, &ou), cur) in points_iter {
                if point.flags & (touch_flag | FLAG_WEAK_INTERPOLATION) != 0 {
                    continue;
                }
                let fu16 = point.f(DIM);
                if first.fpos >= fu16 {
                    *cur = first.pos - (first.opos - ou);
                } else if fu16 >= last.fpos {
                    *cur = last.pos + (ou - last.opos);
                } else if let Some(u) = align_between_linear(fu16, edges) {
                    *cur = u;
                }
                point.flags |= touch_flag;
            }
        } else {
            for ((point, &ou), cur) in points_iter {
                if point.flags & (touch_flag | FLAG_WEAK_INTERPOLATION) != 0 {
                    continue;
                }
                let fu16 = point.f(DIM);
                if first.fpos >= fu16 {
                    *cur = first.pos - (first.opos - ou);
                } else if fu16 >= last.fpos {
                    *cur = last.pos + (ou - last.opos);
                } else if let Some(u) = align_between_binary(fu16, edges) {
                    *cur = u;
                }
                point.flags |= touch_flag;
            }
        }
    }

    /// `af_glyph_hints_align_weak_points`. FreeType works on copies in `u`
    /// and `v`; the points it moves are never the ones it reads, so the
    /// positions change in place.
    pub(super) fn align_weak_points(&mut self, dim: usize) {
        let touch_flag = touch_flag(dim);
        self.v_source = if dim == HORZ {
            VSource::ScaledX
        } else {
            VSource::ScaledY
        };
        for &first in &self.contours {
            let Some(start) = self.points.get(first) else {
                continue;
            };
            let range = first..=start.prev();
            let points = &self.points[range.clone()];
            let org = &self.org[dim][range.clone()];
            let cur = &mut self.cur[dim][range];
            let touched = |p: &HintPoint| p.flags & touch_flag != 0;
            let Some(first_touched) = points.iter().position(touched) else {
                continue;
            };
            let mut last = first_touched;
            for (point, p) in points.iter().enumerate().skip(first_touched + 1) {
                if touched(p) {
                    if last + 1 < point {
                        iup_interp(org, cur, last + 1..point, last, point);
                    }
                    last = point;
                }
            }
            if last == first_touched {
                let delta = cur[last] - org[last];
                if delta != 0 {
                    for (cur, org) in cur.iter_mut().zip(org) {
                        *cur = org + delta;
                    }
                }
            } else {
                iup_interp(org, cur, last + 1..points.len(), last, first_touched);
                iup_interp(org, cur, 0..first_touched, last, first_touched);
            }
        }
    }
}

fn touch_flag(dim: usize) -> u16 {
    if dim == HORZ {
        FLAG_TOUCH_X
    } else {
        FLAG_TOUCH_Y
    }
}

#[inline(always)]
fn align_between_linear(fu16: i16, edges: &mut [Edge]) -> Option<i64> {
    let mut min = 1;
    let len = edges.len();
    while min < len {
        let fpos = edges[min].fpos;
        if fpos >= fu16 {
            if fpos == fu16 {
                return Some(edges[min].pos);
            }
            return interpolate_edge(fu16, edges, min);
        }
        min += 1;
    }
    None
}

#[inline(always)]
fn align_between_binary(fu16: i16, edges: &mut [Edge]) -> Option<i64> {
    // Keep `min = 0` so duplicate `fpos` entries probe the exact same `mid`
    // index as FreeType's binary search.
    let mut min = 0;
    let mut max = edges.len();
    while min < max {
        let mid = (max + min) >> 1;
        let fpos = edges[mid].fpos;
        if fu16 < fpos {
            max = mid;
        } else if fu16 > fpos {
            min = mid + 1;
        } else {
            return Some(edges[mid].pos);
        }
    }
    interpolate_edge(fu16, edges, min)
}

#[inline(always)]
fn interpolate_edge(fu16: i16, edges: &mut [Edge], min: usize) -> Option<i64> {
    let [before, after] = edges.get_mut(min.checked_sub(1)?..=min)? else {
        return None;
    };
    if before.scale == 0 {
        before.scale = div_fix(
            after.pos - before.pos,
            i64::from(after.fpos) - i64::from(before.fpos),
        );
    }
    Some(before.pos + mul_fix(i64::from(fu16) - i64::from(before.fpos), before.scale))
}

#[inline(always)]
fn prepare_len<T: Copy>(v: &mut Vec<T>, n: usize, fill: T) {
    if v.len() < n {
        v.resize(n, fill);
    } else {
        v.truncate(n);
    }
}

/// Writes the scaled `x` and `y` coordinates of `points` into `org` and `cur`
/// in one pass.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn scale_both_into(
    org_x: &mut Vec<i64>,
    org_y: &mut Vec<i64>,
    cur_x: &mut Vec<i64>,
    cur_y: &mut Vec<i64>,
    points: &[Point],
    x_scale: i64,
    y_scale: i64,
    x_delta: i64,
    y_delta: i64,
) {
    let n = points.len();
    prepare_len(org_x, n, 0);
    prepare_len(org_y, n, 0);
    prepare_len(cur_x, n, 0);
    prepare_len(cur_y, n, 0);
    let ox = &mut org_x[..n];
    let oy = &mut org_y[..n];
    let cx = &mut cur_x[..n];
    let cy = &mut cur_y[..n];
    let iter = ox.iter_mut().zip(cx).zip(oy).zip(cy).zip(points);
    if let (Ok(xs), Ok(ys)) = (i32::try_from(x_scale), i32::try_from(y_scale)) {
        // The same product, from 32-bit factors that vector registers take.
        let (xs, ys) = (i64::from(xs), i64::from(ys));
        for ((((ox, cx), oy), cy), p) in iter {
            let sx = mul_fix(i64::from(p.x), xs) + x_delta;
            let sy = mul_fix(i64::from(p.y), ys) + y_delta;
            *ox = sx;
            *cx = sx;
            *oy = sy;
            *cy = sy;
        }
    } else {
        for ((((ox, cx), oy), cy), p) in iter {
            let sx = mul_fix(i64::from(p.x), x_scale) + x_delta;
            let sy = mul_fix(i64::from(p.y), y_scale) + y_delta;
            *ox = sx;
            *cx = sx;
            *oy = sy;
            *cy = sy;
        }
    }
}

/// `af_iup_interp`.
pub(super) fn iup_interp(
    org: &[i64],
    cur: &mut [i64],
    range: core::ops::Range<usize>,
    ref1: usize,
    ref2: usize,
) {
    if range.is_empty() {
        return;
    }
    let (ref1, ref2) = if org[ref1] > org[ref2] {
        (ref2, ref1)
    } else {
        (ref1, ref2)
    };
    let (v1, v2) = (org[ref1], org[ref2]);
    let (u1, u2) = (cur[ref1], cur[ref2]);
    let d1 = u1 - v1;
    let d2 = u2 - v2;
    let mut pairs = cur[range.clone()].iter_mut().zip(&org[range]);
    if u1 == u2 || v1 == v2 {
        for (c, &u) in pairs {
            *c = if u <= v1 {
                u + d1
            } else if u >= v2 {
                u + d2
            } else {
                u1
            };
        }
        return;
    }
    // Most ranges have no point between the two references; defer `div_fix`
    // until the first point strictly inside `(v1, v2)`.
    while let Some((c, &u)) = pairs.next() {
        if u <= v1 {
            *c = u + d1;
        } else if u >= v2 {
            *c = u + d2;
        } else {
            let scale = div_fix(u2 - u1, v2 - v1);
            *c = u1 + mul_fix(u - v1, scale);
            for (c, &u) in pairs {
                *c = if u <= v1 {
                    u + d1
                } else if u >= v2 {
                    u + d2
                } else {
                    u1 + mul_fix(u - v1, scale)
                };
            }
            return;
        }
    }
}

/// The directions and the weak points of one contour: the rest of
/// `af_glyph_hints_reload`. `far` holds `u` and `v`; every non-weak point
/// gets written before it is read.
pub(super) fn analyze_contour(points: &mut [HintPoint], far: &mut [[i32; 2]], units_per_em: i64) {
    let n = points.len();
    if n == 0 || far.len() != n {
        return;
    }
    let points = &mut points[..n];
    let far = &mut far[..n];
    let step_pts = |a: HintPoint, b: HintPoint| {
        (
            i32::from(b.fx) - i32::from(a.fx),
            i32::from(b.fy) - i32::from(a.fy),
        )
    };
    let near = |x: i32, y: i32, limit: i64| i64::from(x.abs() + y.abs()) < limit;
    let near_limit = 20 * units_per_em / 2048;
    let near_limit2 = 2 * near_limit - 1;

    // The first point after a step that is not near.
    let mut first = 0;
    if n > 1 {
        let (x, y) = step_pts(points[n - 1], points[0]);
        if near(x, y, near_limit2) {
            first = n - 1;
            for prev in (1..n - 1).rev() {
                let (x, y) = step_pts(points[prev], points[first]);
                if !near(x, y, near_limit2) {
                    break;
                }
                first = prev;
            }
        }
    }

    let next_of = |i: usize| {
        let next = i + 1;
        if next == n { 0 } else { next }
    };
    let distance = |from: usize, to: usize| to as i32 - from as i32;
    let mut curr = first;
    let (mut out_x, mut out_y) = (0, 0);
    let mut next = first;
    let mut point_pt = points[first];
    loop {
        next = next_of(next);
        let next_pt = points[next];
        let (x, y) = step_pts(point_pt, next_pt);
        point_pt = next_pt;
        out_x += x;
        out_y += y;
        if near(out_x, out_y, near_limit) {
            points[next].flags |= FLAG_WEAK_INTERPOLATION;
            if next == first {
                break;
            }
            continue;
        }
        let d = distance(curr, next);
        far[curr][0] = d;
        far[next][1] = -d;
        let out_dir = direction_compute(out_x, out_y);
        points[curr].out_dir = out_dir;
        curr = next_of(curr);
        if curr != next {
            if curr < next {
                for p in &mut points[curr..next] {
                    p.in_dir = out_dir;
                    p.out_dir = out_dir;
                }
            } else {
                for p in &mut points[curr..] {
                    p.in_dir = out_dir;
                    p.out_dir = out_dir;
                }
                for p in &mut points[..next] {
                    p.in_dir = out_dir;
                    p.out_dir = out_dir;
                }
            }
            curr = next;
        }
        points[next].in_dir = out_dir;
        let d_first = distance(curr, first);
        far[curr][0] = d_first;
        far[first][1] = -d_first;
        out_x = 0;
        out_y = 0;
        if next == first {
            break;
        }
    }

    let at = |p: usize, d: i32| (p as i32 + d) as usize;
    for p in 0..n {
        let point = points[p];
        if point.flags & FLAG_WEAK_INTERPOLATION != 0
            || point.in_dir != DIR_NONE
            || point.out_dir != DIR_NONE
        {
            continue;
        }
        let [du, dv] = far[p];
        let (next_u, prev_v) = (at(p, du), at(p, dv));
        let (in_x, in_y) = step_pts(points[prev_v], point);
        let (out_x, out_y) = step_pts(point, points[next_u]);
        if (in_x ^ out_x) >= 0 && (in_y ^ out_y) >= 0 {
            points[p].flags |= FLAG_WEAK_INTERPOLATION;
            let d = distance(prev_v, next_u);
            far[prev_v][0] = d;
            far[next_u][1] = -d;
        }
    }

    for p in 0..n {
        let point = points[p];
        if point.flags & FLAG_WEAK_INTERPOLATION != 0 {
            continue;
        }
        let weak = if point.flags & FLAG_CONTROL != 0 {
            true
        } else if point.out_dir != point.in_dir {
            point.in_dir == -point.out_dir
        } else if point.out_dir != DIR_NONE {
            true
        } else {
            let [du, dv] = far[p];
            let (next_u, prev_v) = (at(p, du), at(p, dv));
            let (in_x, in_y) = step_pts(points[prev_v], point);
            let (out_x, out_y) = step_pts(point, points[next_u]);
            let flat = corner_is_flat(in_x.into(), in_y.into(), out_x.into(), out_y.into());
            if flat {
                let d = distance(prev_v, next_u);
                far[prev_v][0] = d;
                far[next_u][1] = -d;
            }
            flat
        };
        if weak {
            points[p].flags |= FLAG_WEAK_INTERPOLATION;
        }
    }
}
