//! CFF and CFF2 glyphs as FreeType's `cff_slot_load` loads them without
//! hinting (ADR 0021) and with the Adobe engine's hinting (sofel ADR
//! 0064): the charstring decoded by FreeType's Adobe engine
//! (`sofel_read::cff::charstring`), the points built as `ps_builder_*`
//! builds them (`src/psaux/psobjs.c`, `src/psaux/psft.c`), then the
//! FontMatrix, its translation and, without hinting, the scale.
//!
//! Ported from FreeType 2.15.0. Copyright 2007-2014 Adobe Systems
//! Incorporated, and Copyright (C) 1996-2026 by David Turner, Robert
//! Wilhelm, and Werner Lemberg. Used under the FreeType License (FTL)
//! with the Adobe patent license; see THIRD_PARTY_NOTICES.md.

use alloc::vec::Vec;

use sofel_font::read::GlyphId;
use sofel_font::read::cff::charstring::{
    self, CharStringError, Context, DarkeningRecorder, HintMapSnapshot, PathSink, RecordedPathOp,
};
use sofel_font::read::cff::dict::BlendWeights;
use sofel_font::read::cff::plain;
use sofel_font::read::cff::{Hinting, ft};
use sofel_font::var::Location;
use sofel_font::{Cff, CffAccel, Font, Subfont};
use sofel_geom::{Fixed, Pen, Point};

use crate::outline_limits::{self, Limit};
use crate::{CBox, OutlineError, OutlineInfo, Scale, Scratch, TAG_CUBIC, TAG_ON, control_box};

#[derive(Clone, Debug, Default)]
pub(crate) struct DarkeningTape {
    maps: Vec<HintMapSnapshot>,
    ops: Vec<RecordedPathOp>,
}

impl DarkeningTape {
    fn clear(&mut self) {
        self.maps.clear();
        self.ops.clear();
    }
}

impl DarkeningRecorder for DarkeningTape {
    fn record_map(&mut self, map: &HintMapSnapshot) -> u32 {
        if let Some(last) = self.maps.last()
            && last == map
        {
            return u32::try_from(self.maps.len().saturating_sub(1)).unwrap_or(0);
        }
        let id = u32::try_from(self.maps.len()).unwrap_or(u32::MAX);
        self.maps.push(*map);
        id
    }

    fn record_op(&mut self, op: RecordedPathOp) {
        self.ops.push(op);
    }
}

struct DirectCffPenSink<'a, P: Pen, const COMPUTE_CBOX: bool> {
    pen: &'a mut P,
    matrix: sofel_font::CffMatrix,
    apply_matrix: bool,
    offset: (i32, i32),
    scale: (i64, i64),
    apply_scale: bool,
    points_count: usize,
    contours_count: usize,
    limit: Option<Limit>,
    cbox: Option<CBox>,
    first_raw: Option<Point>,
    first_transformed: Point,
    pending_move: Option<Point>,
    contour_points: usize,
    last_raw: Point,
    last_was_cubic: bool,
}

impl<'a, P: Pen, const COMPUTE_CBOX: bool> DirectCffPenSink<'a, P, COMPUTE_CBOX> {
    fn new(
        pen: &'a mut P,
        matrix: sofel_font::CffMatrix,
        scale: (i64, i64),
        apply_scale: bool,
    ) -> Self {
        let offset = (ft::to_i32(matrix.offset.0), ft::to_i32(matrix.offset.1));
        Self {
            pen,
            apply_matrix: !matrix.is_identity(),
            matrix,
            offset,
            scale,
            apply_scale,
            points_count: 0,
            contours_count: 0,
            limit: None,
            cbox: None,
            first_raw: None,
            first_transformed: Point::default(),
            pending_move: None,
            contour_points: 0,
            last_raw: Point::default(),
            last_was_cubic: false,
        }
    }

    #[inline]
    fn transform_point(&self, raw: Point) -> Point {
        let mut pt = raw;
        if self.apply_matrix {
            let [xx, yx, xy, yy] = self.matrix.m;
            pt = Point {
                x: mul_fix(pt.x, xx).wrapping_add(mul_fix(pt.y, xy)),
                y: mul_fix(pt.x, yx).wrapping_add(mul_fix(pt.y, yy)),
            };
        }
        if self.offset.0 != 0 || self.offset.1 != 0 {
            pt.x = pt.x.wrapping_add(self.offset.0);
            pt.y = pt.y.wrapping_add(self.offset.1);
        }
        if self.apply_scale {
            pt.x = mul_fix(pt.x, self.scale.0);
            pt.y = mul_fix(pt.y, self.scale.1);
        }
        pt
    }

    #[inline]
    fn update_cbox(&mut self, pt: Point) {
        if COMPUTE_CBOX {
            self.cbox = Some(match self.cbox {
                None => CBox {
                    x_min: pt.x,
                    y_min: pt.y,
                    x_max: pt.x,
                    y_max: pt.y,
                },
                Some(b) => CBox {
                    x_min: b.x_min.min(pt.x),
                    y_min: b.y_min.min(pt.y),
                    x_max: b.x_max.max(pt.x),
                    y_max: b.y_max.max(pt.y),
                },
            });
        }
    }

    fn room(&mut self, points: usize, contours: usize) -> bool {
        if self.limit.is_some() {
            return false;
        }
        outline_limits::check(self.points_count, self.contours_count, points, contours)
            .map_err(|limit| self.limit = Some(limit))
            .is_ok()
    }

    fn start_point(&mut self, p: (i32, i32)) -> bool {
        if self.first_raw.is_none() {
            if !self.room(0, 1) {
                return false;
            }
            self.contours_count = self.contours_count.saturating_add(1);
            if !self.room(1, 0) {
                return false;
            }
            self.points_count = self.points_count.saturating_add(1);
            let raw = point(p);
            let tp = self.transform_point(raw);
            self.first_raw = Some(raw);
            self.first_transformed = tp;
            self.pending_move = Some(tp);
            self.contour_points = 1;
            self.last_raw = raw;
            self.last_was_cubic = false;
        }
        true
    }

    #[inline]
    fn flush_pending_move(&mut self) {
        if let Some(m) = self.pending_move.take() {
            self.update_cbox(m);
            self.pen.move_to(m);
            if self.contour_points == 2 {
                self.pen.line_to(m);
            }
        }
    }

    fn close_contour(&mut self) {
        let Some(first_raw) = self.first_raw.take() else {
            return;
        };
        if self.contour_points == 2 && !self.last_was_cubic && self.last_raw == first_raw {
            self.points_count = self.points_count.saturating_sub(2);
            self.contours_count = self.contours_count.saturating_sub(1);
            self.pending_move = None;
            self.contour_points = 0;
            return;
        }
        self.flush_pending_move();
        if self.last_raw == first_raw {
            self.points_count = self.points_count.saturating_sub(1);
        } else {
            self.pen.line_to(self.first_transformed);
        }
        self.pen.close();
        self.contour_points = 0;
    }
}

impl<P: Pen, const COMPUTE_CBOX: bool> PathSink for DirectCffPenSink<'_, P, COMPUTE_CBOX> {
    fn move_to(&mut self) {
        self.close_contour();
    }

    fn line_to(&mut self, from: (i32, i32), to: (i32, i32)) {
        if self.start_point(from) && self.room(1, 0) {
            self.points_count = self.points_count.saturating_add(1);
            let raw = point(to);
            if self.contour_points == 1 && Some(raw) == self.first_raw {
                self.contour_points = 2;
                self.last_raw = raw;
                self.last_was_cubic = false;
                return;
            }
            self.flush_pending_move();
            let tp = self.transform_point(raw);
            self.update_cbox(tp);
            self.pen.line_to(tp);
            self.contour_points = self.contour_points.saturating_add(1);
            self.last_raw = raw;
            self.last_was_cubic = false;
        }
    }

    fn cubic_to(&mut self, from: (i32, i32), c1: (i32, i32), c2: (i32, i32), to: (i32, i32)) {
        if self.start_point(from) && self.room(3, 0) {
            self.points_count = self.points_count.saturating_add(3);
            self.flush_pending_move();
            let tc1 = self.transform_point(point(c1));
            let tc2 = self.transform_point(point(c2));
            let raw_to = point(to);
            let tto = self.transform_point(raw_to);
            self.update_cbox(tc1);
            self.update_cbox(tc2);
            self.update_cbox(tto);
            self.pen.cubic_to(tc1, tc2, tto);
            self.contour_points = self.contour_points.saturating_add(3);
            self.last_raw = raw_to;
            self.last_was_cubic = true;
        }
    }

    fn failed(&self) -> bool {
        self.limit.is_some()
    }
}

/// FreeType's `PS_Builder` over the scratch's point arrays. `ends`
/// holds an entry for the open contour too, as FreeType's `contours`.
struct Builder<'s> {
    points: &'s mut Vec<Point>,
    tags: &'s mut Vec<u8>,
    ends: &'s mut Vec<usize>,
    path_begun: bool,
    /// The limit of root ADR 0179 that refused a point or a contour.
    limit: Option<Limit>,
}

fn point(p: (i32, i32)) -> Point {
    Point {
        x: p.0 >> 10,
        y: p.1 >> 10,
    }
}

impl Builder<'_> {
    fn add_point(&mut self, p: (i32, i32), on: bool) {
        self.points.push(point(p));
        self.tags.push(if on { TAG_ON } else { TAG_CUBIC });
    }

    /// `ps_builder_add_contour`.
    fn add_contour(&mut self) {
        let n = self.points.len();
        if let Some(last) = self.ends.last_mut() {
            *last = n.wrapping_sub(1);
        }
        self.ends.push(n.wrapping_sub(1));
    }

    /// `FT_GlyphLoader_CheckPoints` (root ADR 0179): whether the loader
    /// has room for `points` and `contours` more.
    fn room(&mut self, points: usize, contours: usize) -> bool {
        if self.limit.is_some() {
            return false;
        }
        outline_limits::check(self.points.len(), self.ends.len(), points, contours)
            .map_err(|limit| self.limit = Some(limit))
            .is_ok()
    }

    /// `ps_builder_start_point`; false when the loader is full.
    fn start_point(&mut self, p: (i32, i32)) -> bool {
        if !self.path_begun {
            self.path_begun = true;
            if !self.room(0, 1) {
                return false;
            }
            self.add_contour();
            if !self.room(1, 0) {
                return false;
            }
            self.add_point(p, true);
        }
        true
    }

    /// `ps_builder_close_contour`.
    fn close_contour(&mut self) {
        let n_contours = self.ends.len();
        let first = if n_contours <= 1 {
            0
        } else {
            self.ends
                .get(n_contours.saturating_sub(2))
                .map_or(0, |e| e.wrapping_add(1))
        };
        if n_contours > 0 && first == self.points.len() {
            self.ends.pop();
            return;
        }
        let n = self.points.len();
        if n > 1 {
            let (p1, p2) = (self.points.get(first), self.points.last());
            if p1.is_some() && p1 == p2 && self.tags.last() == Some(&TAG_ON) {
                self.points.pop();
                self.tags.pop();
            }
        }
        if n_contours > 0 {
            let n = self.points.len();
            if first == n.wrapping_sub(1) {
                self.ends.pop();
                self.points.pop();
                self.tags.pop();
            } else if let Some(last) = self.ends.last_mut() {
                *last = n.wrapping_sub(1);
            }
        }
    }
}

impl PathSink for Builder<'_> {
    fn move_to(&mut self) {
        self.close_contour();
        self.path_begun = false;
    }

    fn line_to(&mut self, from: (i32, i32), to: (i32, i32)) {
        if self.start_point(from) && self.room(1, 0) {
            self.add_point(to, true);
        }
    }

    fn cubic_to(&mut self, from: (i32, i32), c1: (i32, i32), c2: (i32, i32), to: (i32, i32)) {
        if self.start_point(from) && self.room(3, 0) {
            self.add_point(c1, false);
            self.add_point(c2, false);
            self.add_point(to, true);
        }
    }

    fn failed(&self) -> bool {
        self.limit.is_some()
    }
}

fn mul_fix(a: i32, b: i64) -> i32 {
    ft::to_i32(ft::mul_fix(i64::from(a), b))
}

/// `cff_slot_load` with the Private DICT and charstring blend at `location`,
/// using the pre-resolved `CffAccel` cache.
pub(crate) fn load_cff_at_accel<'l>(
    font: &Font<'_>,
    prepared_location: impl FnOnce() -> &'l Location<'l>,
    accel: &CffAccel<'_>,
    glyph: GlyphId,
    scale: Scale,
    s: &mut Scratch,
) -> Result<OutlineInfo, OutlineError> {
    let scaled = matches!(scale, Scale::Scaled { .. });
    // cf2_checkTransform: FreeType rejects scaling with unitsPerEm above
    // 0x7FFF (Glyph_Too_Big, and the retry fails the same way).
    if scaled && font.units_per_em() > 0x7FFF {
        return Err(OutlineError::InvalidOutline);
    }
    let cff = accel.cff();
    if glyph.0 >= cff.num_glyphs() {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    if let Some(info) = load_plain(accel, glyph, scale, s) {
        return Ok(info);
    }
    let instance = font.instance(prepared_location());
    let blend = instance.ft_blend_weights(cff);
    let sub = accel
        .subfont(glyph)
        .copied()
        .ok_or(OutlineError::InvalidCharString)?;
    load_cff_with_subfont(cff, sub, glyph, scale, &blend, s, None).map(|(info, _)| info)
}

/// 1-pass streaming `cff_slot_load` without hinting, sending commands directly to `pen`.
pub(crate) fn draw_cff_at_accel<'l, P: Pen, const COMPUTE_CBOX: bool>(
    font: &Font<'_>,
    prepared_location: impl FnOnce() -> &'l Location<'l>,
    accel: &CffAccel<'_>,
    glyph: GlyphId,
    scale: Scale,
    s: &mut Scratch,
    pen: &mut P,
) -> Result<OutlineInfo, OutlineError> {
    let scaled = matches!(scale, Scale::Scaled { .. });
    if scaled && font.units_per_em() > 0x7FFF {
        return Err(OutlineError::InvalidOutline);
    }
    let cff = accel.cff();
    if glyph.0 >= cff.num_glyphs() {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    if let Some(info) = draw_plain::<P, COMPUTE_CBOX>(accel, glyph, scale, s, pen) {
        return Ok(info);
    }
    let instance = font.instance(prepared_location());
    let blend = instance.ft_blend_weights(cff);
    let sub = accel
        .subfont(glyph)
        .copied()
        .ok_or(OutlineError::InvalidCharString)?;
    draw_cff_with_subfont::<P, COMPUTE_CBOX>(cff, sub, glyph, scale, &blend, s, pen)
}

/// `cff_slot_load` with hinting at `location` (sofel ADR 0064): the
/// outline in 26.6 pixels and FreeType's `glyph->x_scale`, which scales
/// the advance.
#[allow(clippy::too_many_arguments)] // Matches the CFF face, load, and property inputs.
pub(crate) fn load_cff_hinted_accel(
    font: &Font<'_>,
    location: &Location<'_>,
    accel: &CffAccel<'_>,
    glyph: GlyphId,
    scale: Scale,
    ppem: u16,
    properties: crate::PostScriptHintProperties,
    s: &mut Scratch,
) -> Result<(OutlineInfo, i64), OutlineError> {
    // cf2_checkTransform fails with Glyph_Too_Big, and so does the retry
    // without hinting.
    if font.units_per_em() > 0x7FFF {
        s.clear();
        return Err(OutlineError::InvalidOutline);
    }
    let cff = accel.cff();
    if glyph.0 >= cff.num_glyphs() {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    let instance = font.instance(location);
    let blend = instance.ft_blend_weights(cff);
    let sub = accel
        .subfont(glyph)
        .copied()
        .ok_or(OutlineError::InvalidCharString)?;
    let upm = i32::from(font.units_per_em());
    load_cff_with_subfont(
        cff,
        sub,
        glyph,
        scale,
        &blend,
        s,
        Some((upm, ppem, properties)),
    )
}

pub(crate) fn draw_bare_cff<P: Pen>(
    cff: &Cff<'_>,
    glyph: GlyphId,
    scale: Scale,
    s: &mut Scratch,
    pen: &mut P,
) -> Result<OutlineInfo, OutlineError> {
    if matches!(scale, Scale::Scaled { .. }) && cff.head_units_per_em() > 0x7FFF {
        return Err(OutlineError::InvalidOutline);
    }
    let glyph = cff
        .bare_charstring_index(glyph)
        .ok_or(OutlineError::NoGlyphData)?;
    let blend = cff.default_blend();
    let sub = cff
        .subfont_with_blend(glyph, &blend)
        .ok_or(OutlineError::InvalidCharString)?;
    draw_cff_with_subfont::<P, true>(cff, sub, glyph, scale, &blend, s, pen)
}

pub(crate) fn load_bare_cff(
    cff: &Cff<'_>,
    glyph: GlyphId,
    scale: Scale,
    s: &mut Scratch,
) -> Result<OutlineInfo, OutlineError> {
    if matches!(scale, Scale::Scaled { .. }) && cff.head_units_per_em() > 0x7FFF {
        return Err(OutlineError::InvalidOutline);
    }
    let glyph = cff
        .bare_charstring_index(glyph)
        .ok_or(OutlineError::NoGlyphData)?;
    load_cff_with_blend(cff, glyph, scale, &cff.default_blend(), s, None).map(|(info, _)| info)
}

/// `cff_slot_load` with hinting for a bare CFF 1 face (sofel ADR 0064):
/// the face's units per em is the Top DICT's (`cffface->units_per_EM`),
/// and the outline is in 26.6 pixels. Returns `glyph->x_scale` with it.
pub(crate) fn load_bare_cff_hinted(
    cff: &Cff<'_>,
    glyph: GlyphId,
    ppem: u16,
    properties: crate::PostScriptHintProperties,
    s: &mut Scratch,
) -> Result<(OutlineInfo, i64), OutlineError> {
    // cff_face_init stores the Top DICT's units per em as an FT_UShort.
    let upm = i32::try_from(cff.top_matrix().units_per_em & 0xFFFF).unwrap_or(0);
    if upm == 0 {
        s.clear();
        return Err(OutlineError::InvalidOutline);
    }
    let index = cff
        .bare_charstring_index(glyph)
        .ok_or(OutlineError::NoGlyphData)?;
    // FT_Set_Pixel_Sizes: x_scale = FT_DivFix(ppem * 64, units_per_EM).
    let factor = Fixed(sofel_geom::div_fix(i32::from(ppem).saturating_mul(64), upm));
    load_cff_with_blend(
        cff,
        index,
        Scale::Scaled {
            x: factor,
            y: factor,
        },
        &cff.default_blend(),
        s,
        Some((upm, ppem, properties)),
    )
}

/// `cf2_checkTransform` for the hinted path scales: whether the Adobe
/// engine takes them. `None` is an error (`Invalid_Size_Handle`),
/// `Some(false)` is `Glyph_Too_Big`, after which `cff_slot_load` loads
/// the glyph again without hinting.
fn hinted_scales_fit(a: i32, d: i32, upm: i32) -> Option<bool> {
    if a <= 0 || d <= 0 {
        return None;
    }
    if upm > 0x7FFF {
        return Some(false);
    }
    let max = ft::to_i32(ft::div_fix(2000 << 16, i64::from(upm) << 16));
    Some(a <= max && d <= max)
}

fn cff_scales(cff: &Cff<'_>, m: sofel_font::CffMatrix, scale: Scale) -> (i64, i64, bool) {
    let (mut x_scale, mut y_scale) = match scale {
        Scale::Unscaled => (0x1_0000_i64, 0x1_0000_i64),
        Scale::Scaled { x, y } => (i64::from(x.0), i64::from(y.0)),
    };
    let mut force = false;
    if cff.num_font_dicts() > 0 {
        let top_upm = cff.top_matrix().units_per_em.cast_signed();
        let sub_upm = m.units_per_em.cast_signed();
        if top_upm != sub_upm {
            x_scale = ft::mul_div(x_scale, top_upm, sub_upm);
            y_scale = ft::mul_div(y_scale, top_upm, sub_upm);
            force = true;
        }
    }
    (x_scale, y_scale, force)
}

fn cff_context<'a>(
    cff: &'a Cff<'a>,
    sub: &Subfont<'a>,
    blend: &'a dyn BlendWeights,
) -> Context<'a> {
    let (global_subrs, global_subrs_sorted) = cff.global_subrs();
    let top = cff.top_dict();
    let p = &sub.private;
    Context {
        version: cff.version(),
        char_strings: cff.char_strings(),
        charset: cff.charset(),
        global_subrs,
        global_subrs_sorted,
        local_subrs: sub.local_subrs,
        local_subrs_sorted: cff.local_subrs_sorted(sub.fd),
        charstring_type: top.charstring_type,
        default_width_x: p.default_width_x,
        nominal_width_x: p.nominal_width_x,
        max_stack: top.maxstack,
        has_variations: cff.variation_store().is_some_and(|v| v.data_count() != 0),
        vsindex: p.vsindex,
        blend,
        // The CFF driver's seed is 0 (ft-dump sets the `random-seed`
        // property, ADR 0106), so the state starts from the Private DICT's
        // initialRandomSeed; it restarts at every draw (ADR 0021).
        random_seed: ft::low32(p.initial_random_seed.cast_unsigned()),
        scale: 0x400,
    }
}

/// Work area of the short charstring interpreter.
#[derive(Clone, Debug)]
pub(crate) struct PlainWork {
    stack: [i32; plain::STACK],
    points: Tape<Point>,
    steps: Tape<Step>,
}

/// A list that is written without moving its elements out of registers:
/// the first `len` of `items`, which only grows.
#[derive(Clone, Debug, Default)]
struct Tape<T> {
    items: Vec<T>,
    len: usize,
}

impl<T: Copy + Default> Tape<T> {
    #[inline(always)]
    fn push<const N: usize>(&mut self, values: [T; N]) {
        let len = self.len;
        if let Some(to) = self
            .items
            .get_mut(len..)
            .and_then(|items| items.first_chunk_mut::<N>())
        {
            *to = values;
            self.len = len.saturating_add(N);
        } else {
            self.push_slow(values);
        }
    }

    #[cold]
    #[inline(never)]
    fn push_slow<const N: usize>(&mut self, values: [T; N]) {
        let len = self.len;
        let end = len.saturating_add(N);
        if end > self.items.len() && self.items.len() < outline_limits::MAX_POINTS {
            let mut next = self.items.len().saturating_mul(2).saturating_add(256);
            if next < end {
                next = end;
            }
            self.items.resize(next, T::default());
        }
        if let Some(to) = self
            .items
            .get_mut(len..)
            .and_then(|items| items.first_chunk_mut::<N>())
        {
            *to = values;
            self.len = end;
        }
    }

    #[inline]
    fn as_slice(&self) -> &[T] {
        self.items.get(..self.len).unwrap_or(&[])
    }

    #[inline]
    fn as_mut_slice(&mut self) -> &mut [T] {
        self.items.get_mut(..self.len).unwrap_or(&mut [])
    }
}

impl Default for PlainWork {
    fn default() -> Self {
        PlainWork {
            stack: [0; plain::STACK],
            points: Tape::default(),
            steps: Tape::default(),
        }
    }
}

/// The calls to the pen, which take their points from
/// [`PlainWork::points`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
    #[default]
    Line,
    Cubic,
    /// The end of a contour.
    Close,
    /// The end of a contour after a line to its first point.
    CloseWithLine,
}

/// The path of a [`plain::Program`] as [`DirectCffPenSink`] draws it.
struct PlainPath {
    points: Tape<Point>,
    steps: Tape<Step>,
    contours: usize,
    /// Where the open contour starts in `points`; equals `points.len` when no
    /// point has been emitted for the current contour yet.
    first: usize,
    first_step: usize,
    /// The start of the contour and the current point in device space
    /// (`cf2_glyphpath_hintPoint` with the scale 0x400).
    start: (i32, i32),
    start_point: Point,
    device: (i32, i32),
}

/// `FT_MulFix (v, 0x400)`.
#[inline(always)]
#[allow(clippy::cast_possible_truncation, clippy::arithmetic_side_effects)]
fn device(v: i32) -> i32 {
    ((i64::from(v) + 32 + i64::from(v >> 31)) >> 6) as i32
}

/// `device(v) >> 10` in one shift (`(i64::from(v) + 32 + i64::from(v >> 31)) >> 16`).
#[inline(always)]
#[allow(clippy::cast_possible_truncation, clippy::arithmetic_side_effects)]
fn device_point(v: i32) -> i32 {
    ((i64::from(v) + 32 + i64::from(v >> 31)) >> 16) as i32
}

impl PlainPath {
    #[inline(always)]
    fn push_line_point(&mut self, p: Point) {
        if self.first == self.points.len {
            self.points.push([self.start_point, p]);
        } else {
            self.points.push([p]);
        }
        self.steps.push([Step::Line]);
    }

    #[inline(always)]
    fn close(&mut self) {
        if self.first >= self.points.len {
            return;
        }
        let Some(&first) = self.points.as_slice().get(self.first) else {
            return;
        };
        if self.device != self.start {
            self.points.push([self.start_point]);
            self.steps.push([Step::Line]);
        }
        let last = self.points.as_slice().last().copied().unwrap_or(first);
        if self.steps.len == self.first_step.saturating_add(1)
            && self.steps.as_slice().get(self.first_step) == Some(&Step::Line)
            && last == first
        {
            // `cf2_builder` drops a contour of one line that goes nowhere.
            self.points.len = self.first;
            self.steps.len = self.first_step;
            return;
        }
        self.steps.push([if last == first {
            Step::Close
        } else {
            Step::CloseWithLine
        }]);
        self.contours = self.contours.saturating_add(1);
        self.first = self.points.len;
        self.first_step = self.steps.len;
    }
}

impl plain::Sink<i32> for PlainPath {
    #[inline(always)]
    fn move_to(&mut self, x: i32, y: i32) {
        if self.first < self.points.len {
            self.close();
        }
        let d = (device(x), device(y));
        self.start = d;
        self.start_point = point(d);
        self.device = d;
    }

    #[inline(always)]
    fn line_to(&mut self, x: i32, y: i32) {
        let to = (device(x), device(y));
        if to != self.device {
            self.device = to;
            self.push_line_point(point(to));
        }
    }

    #[inline(always)]
    fn h_line_to(&mut self, x: i32, _y: i32) {
        let dx = device(x);
        if dx != self.device.0 {
            self.device.0 = dx;
            self.push_line_point(Point {
                x: dx >> 10,
                y: self.device.1 >> 10,
            });
        }
    }

    #[inline(always)]
    fn v_line_to(&mut self, _x: i32, y: i32) {
        let dy = device(y);
        if dy != self.device.1 {
            self.device.1 = dy;
            self.push_line_point(Point {
                x: self.device.0 >> 10,
                y: dy >> 10,
            });
        }
    }

    #[inline(always)]
    fn curve_to(&mut self, [x1, y1, x2, y2, x3, y3]: [i32; 6]) {
        let d3 = (device(x3), device(y3));
        self.device = d3;
        let p1 = Point {
            x: device_point(x1),
            y: device_point(y1),
        };
        let p2 = Point {
            x: device_point(x2),
            y: device_point(y2),
        };
        let p3 = point(d3);
        if self.first == self.points.len {
            self.points.push([self.start_point, p1, p2, p3]);
        } else {
            self.points.push([p1, p2, p3]);
        }
        self.steps.push([Step::Cubic]);
    }
}

/// The outline of a plain charstring before FontMatrix/scale transform.
struct PlainRawOutline<'s> {
    points: &'s mut [Point],
    steps: &'s [Step],
    contours: usize,
    width: i32,
    matrix: sofel_font::CffMatrix,
    scale: (i64, i64),
    apply_scale: bool,
}

/// Reads a glyph whose charstring is plain. `None` for others, and for
/// outlines near the limits.
fn plain_raw_outline<'s>(
    accel: &CffAccel<'_>,
    glyph: GlyphId,
    scale: Scale,
    work: &'s mut PlainWork,
) -> Option<PlainRawOutline<'s>> {
    let (program, sub) = accel.plain(glyph)?;
    let mut points = core::mem::take(&mut work.points);
    let mut steps = core::mem::take(&mut work.steps);
    points.len = 0;
    steps.len = 0;
    let mut path = PlainPath {
        points,
        steps,
        contours: 0,
        first: 0,
        first_step: 0,
        start: (0, 0),
        start_point: Point::default(),
        device: (0, 0),
    };
    let finished = program.run(&mut work.stack, &mut path);
    if finished.is_some() {
        path.close();
    }
    let contours = path.contours;
    work.points = path.points;
    work.steps = path.steps;
    let finished = finished?;
    let (points, steps) = (work.points.as_mut_slice(), work.steps.as_slice());
    // The builder also counts points that it drops: at most two for each
    // contour, and a contour with no point left has none here.
    if points.len() > outline_limits::MAX_POINTS / 2 || contours > outline_limits::MAX_CONTOURS / 2
    {
        return None;
    }
    let m = sub.matrix;
    let (x_scale, y_scale, force) = cff_scales(accel.cff(), m, scale);
    let apply_scale = force || matches!(scale, Scale::Scaled { .. });
    let private = &sub.private;
    let width = finished.width.map_or_else(
        || int_to_fixed(private.default_width_x),
        |width| width.wrapping_add(int_to_fixed(private.nominal_width_x)),
    );
    Some(PlainRawOutline {
        points,
        steps,
        contours,
        width,
        matrix: m,
        scale: (x_scale, y_scale),
        apply_scale,
    })
}

/// Draws a glyph whose charstring is plain. `None` before anything was
/// drawn for others.
fn draw_plain<P: Pen, const COMPUTE_CBOX: bool>(
    accel: &CffAccel<'_>,
    glyph: GlyphId,
    scale: Scale,
    s: &mut Scratch,
    pen: &mut P,
) -> Option<OutlineInfo> {
    let outline = plain_raw_outline(accel, glyph, scale, &mut s.plain)?;
    let offset = (
        ft::to_i32(outline.matrix.offset.0),
        ft::to_i32(outline.matrix.offset.1),
    );
    let cbox = if outline.matrix.is_identity() && offset == (0, 0) {
        if !outline.apply_scale {
            replay_unscaled::<P, COMPUTE_CBOX>(outline.points, outline.steps, pen)
        } else if let (Ok(sx), Ok(sy)) = (
            i32::try_from(outline.scale.0),
            i32::try_from(outline.scale.1),
        ) {
            replay_scaled::<P, COMPUTE_CBOX>(outline.points, outline.steps, sx, sy, pen)
        } else {
            transform(outline.points, &outline.matrix, Some(outline.scale));
            replay_unscaled::<P, COMPUTE_CBOX>(outline.points, outline.steps, pen)
        }
    } else {
        transform(
            outline.points,
            &outline.matrix,
            outline.apply_scale.then_some(outline.scale),
        );
        replay_unscaled::<P, COMPUTE_CBOX>(outline.points, outline.steps, pen)
    };
    s.limit = None;
    s.cff_slot = Some((outline.width, outline.matrix, outline.scale));
    Some(OutlineInfo {
        overlap: false,
        cbox,
    })
}

/// Loads a glyph whose charstring is plain into the point arrays, as
/// [`Builder`] does. `None` for others; the scratch is cleared then.
fn load_plain(
    accel: &CffAccel<'_>,
    glyph: GlyphId,
    scale: Scale,
    s: &mut Scratch,
) -> Option<OutlineInfo> {
    s.clear();
    let outline = plain_raw_outline(accel, glyph, scale, &mut s.plain)?;
    transform(
        outline.points,
        &outline.matrix,
        outline.apply_scale.then_some(outline.scale),
    );
    let slot = (outline.width, outline.matrix, outline.scale);
    if fill(
        outline.points,
        outline.steps,
        outline.contours,
        &mut s.points,
        &mut s.tags,
        &mut s.ends,
    )
    .is_none()
    {
        s.clear();
        return None;
    }
    s.cff_slot = Some(slot);
    Some(OutlineInfo {
        overlap: false,
        cbox: if s.points.is_empty() {
            CBox::default()
        } else {
            control_box(&s.points)
        },
    })
}

/// The points, their tags and the last point of each contour. `None` where
/// [`Builder::close_contour`] could drop more than one point of a contour:
/// it runs again for a contour that is over when no path follows a
/// `rmoveto`.
#[allow(clippy::arithmetic_side_effects)] // Counts of at most MAX_POINTS.
fn fill(
    outline_points: &[Point],
    outline_steps: &[Step],
    outline_contours: usize,
    points: &mut Vec<Point>,
    tags: &mut Vec<u8>,
    ends: &mut Vec<usize>,
) -> Option<()> {
    points.reserve(outline_points.len());
    tags.reserve(outline_points.len());
    ends.reserve(outline_contours);
    // Where the contour starts in the outline.
    let mut first = 0;
    let mut open = false;
    let mut at = 0;
    for step in outline_steps {
        if !open {
            open = true;
            first = at;
            at += 1;
            tags.push(TAG_ON);
        }
        match step {
            Step::Line => {
                at += 1;
                tags.push(TAG_ON);
            }
            Step::Cubic => {
                at += 3;
                tags.extend_from_slice(&[TAG_CUBIC, TAG_CUBIC, TAG_ON]);
            }
            Step::Close | Step::CloseWithLine => {
                let mut contour = outline_points.get(first..at)?;
                if let Step::Close = step {
                    // The last point is the first.
                    contour = contour.split_last()?.1;
                    tags.pop();
                    if tags.last() == Some(&TAG_ON) && contour.last() == contour.first() {
                        return None;
                    }
                }
                points.extend_from_slice(contour);
                ends.push(points.len().wrapping_sub(1));
                open = false;
            }
        }
    }
    Some(())
}

/// `cf2_intToFixed` of an `FT_Pos`.
fn int_to_fixed(v: i64) -> i32 {
    ft::to_i32(v).wrapping_shl(16)
}

/// [`mul_fix`] by a factor that fits.
#[inline]
#[allow(clippy::cast_possible_truncation, clippy::arithmetic_side_effects)]
fn mul_fix_32(a: i32, b: i32) -> i32 {
    let product = i64::from(a) * i64::from(b);
    ((product + 0x8000 + (product >> 63)) >> 16) as i32
}

/// The FontMatrix, its offset, then the scale.
fn transform(points: &mut [Point], m: &sofel_font::CffMatrix, scale: Option<(i64, i64)>) {
    if !m.is_identity() {
        let [xx, yx, xy, yy] = m.m;
        for p in &mut *points {
            *p = Point {
                x: mul_fix(p.x, xx).wrapping_add(mul_fix(p.y, xy)),
                y: mul_fix(p.x, yx).wrapping_add(mul_fix(p.y, yy)),
            };
        }
    }
    let offset = (ft::to_i32(m.offset.0), ft::to_i32(m.offset.1));
    if offset != (0, 0) {
        for p in &mut *points {
            p.x = p.x.wrapping_add(offset.0);
            p.y = p.y.wrapping_add(offset.1);
        }
    }
    let Some((x, y)) = scale else {
        return;
    };
    if let (Ok(x), Ok(y)) = (i32::try_from(x), i32::try_from(y)) {
        for p in points {
            *p = Point {
                x: mul_fix_32(p.x, x),
                y: mul_fix_32(p.y, y),
            };
        }
    } else {
        for p in points {
            *p = Point {
                x: mul_fix(p.x, x),
                y: mul_fix(p.y, y),
            };
        }
    }
}

#[inline]
fn cbox_update<const COMPUTE_CBOX: bool>(cbox: &mut CBox, p: Point) {
    if COMPUTE_CBOX {
        cbox.x_min = cbox.x_min.min(p.x);
        cbox.y_min = cbox.y_min.min(p.y);
        cbox.x_max = cbox.x_max.max(p.x);
        cbox.y_max = cbox.y_max.max(p.y);
    }
}

#[inline(always)]
fn replay_with<P: Pen, const COMPUTE_CBOX: bool>(
    points: &[Point],
    steps: &[Step],
    pen: &mut P,
    mut map: impl FnMut(Point) -> Point,
) -> CBox {
    if points.is_empty() {
        return CBox::default();
    }
    let mut cbox = CBox {
        x_min: i32::MAX,
        y_min: i32::MAX,
        x_max: i32::MIN,
        y_max: i32::MIN,
    };
    let mut rest = points;
    let mut first = None;
    for step in steps {
        let start = match first {
            Some(start) => start,
            None => {
                let Some((&raw_start, after)) = rest.split_first() else {
                    break;
                };
                rest = after;
                let start = map(raw_start);
                cbox_update::<COMPUTE_CBOX>(&mut cbox, start);
                first = Some(start);
                pen.move_to(start);
                start
            }
        };
        match step {
            Step::Line => {
                let Some((&raw_to, after)) = rest.split_first() else {
                    break;
                };
                rest = after;
                let to = map(raw_to);
                cbox_update::<COMPUTE_CBOX>(&mut cbox, to);
                pen.line_to(to);
            }
            Step::Cubic => {
                let Some((&[raw_a, raw_b, raw_to], after)) = rest.split_first_chunk::<3>() else {
                    break;
                };
                rest = after;
                let a = map(raw_a);
                let b = map(raw_b);
                let to = map(raw_to);
                cbox_update::<COMPUTE_CBOX>(&mut cbox, a);
                cbox_update::<COMPUTE_CBOX>(&mut cbox, b);
                cbox_update::<COMPUTE_CBOX>(&mut cbox, to);
                pen.cubic_to(a, b, to);
            }
            Step::Close => {
                pen.close();
                first = None;
            }
            Step::CloseWithLine => {
                pen.line_to(start);
                pen.close();
                first = None;
            }
        }
    }
    if COMPUTE_CBOX { cbox } else { CBox::default() }
}

/// Calls the pen and updates `CBox` in one pass without scaling.
fn replay_unscaled<P: Pen, const COMPUTE_CBOX: bool>(
    points: &[Point],
    steps: &[Step],
    pen: &mut P,
) -> CBox {
    replay_with::<P, COMPUTE_CBOX>(points, steps, pen, |p| p)
}

/// Calls the pen and updates `CBox` in one pass while scaling by `i32` factors.
fn replay_scaled<P: Pen, const COMPUTE_CBOX: bool>(
    points: &[Point],
    steps: &[Step],
    sx: i32,
    sy: i32,
    pen: &mut P,
) -> CBox {
    replay_with::<P, COMPUTE_CBOX>(points, steps, pen, move |p| Point {
        x: mul_fix_32(p.x, sx),
        y: mul_fix_32(p.y, sy),
    })
}

fn draw_cff_with_subfont<P: Pen, const COMPUTE_CBOX: bool>(
    cff: &Cff<'_>,
    sub: Subfont<'_>,
    glyph: GlyphId,
    scale: Scale,
    blend: &dyn BlendWeights,
    s: &mut Scratch,
    pen: &mut P,
) -> Result<OutlineInfo, OutlineError> {
    s.limit = None;
    s.cff_slot = None;
    if glyph.0 >= cff.num_glyphs() {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    let scaled = matches!(scale, Scale::Scaled { .. });
    let m = sub.matrix;
    let (x_scale, y_scale, force) = cff_scales(cff, m, scale);
    let data = cff
        .char_strings()
        .ft_element(glyph.0)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let ctx = cff_context(cff, &sub, blend);
    let mut sink =
        DirectCffPenSink::<P, COMPUTE_CBOX>::new(pen, m, (x_scale, y_scale), scaled || force);
    let decoded = charstring::decode(data, &ctx, &mut s.cff, &mut sink);
    let limit = sink.limit;
    let (Ok(decoded), None) = (decoded, limit) else {
        s.clear();
        s.limit = limit;
        return Err(OutlineError::InvalidCharString);
    };
    sink.close_contour();
    s.cff_slot = Some((decoded.width, m, (x_scale, y_scale)));
    Ok(OutlineInfo {
        overlap: false,
        cbox: sink.cbox.unwrap_or_default(),
    })
}

/// `cff_slot_load`: hinted when `hinted_upm` holds the face's units per
/// em. Returns the outline and `glyph->x_scale`.
pub(crate) fn load_cff_with_blend(
    cff: &Cff<'_>,
    glyph: GlyphId,
    scale: Scale,
    blend: &dyn BlendWeights,
    s: &mut Scratch,
    hinted_upm: Option<(i32, u16, crate::PostScriptHintProperties)>,
) -> Result<(OutlineInfo, i64), OutlineError> {
    s.clear();
    if glyph.0 >= cff.num_glyphs() {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    let sub = cff
        .subfont_with_blend(glyph, blend)
        .ok_or(OutlineError::InvalidCharString)?;
    load_cff_with_subfont(cff, sub, glyph, scale, blend, s, hinted_upm)
}

fn load_cff_with_subfont(
    cff: &Cff<'_>,
    sub: Subfont<'_>,
    glyph: GlyphId,
    scale: Scale,
    blend: &dyn BlendWeights,
    s: &mut Scratch,
    hinted_upm: Option<(i32, u16, crate::PostScriptHintProperties)>,
) -> Result<(OutlineInfo, i64), OutlineError> {
    s.clear();
    if glyph.0 >= cff.num_glyphs() {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    let scaled = matches!(scale, Scale::Scaled { .. });
    let m = sub.matrix;
    let (x_scale, y_scale, force) = cff_scales(cff, m, scale);
    // cf2_getScaleAndHintFlag and cf2_checkTransform.
    let hinting = match hinted_upm {
        Some((upm, ppem, properties)) if scaled => {
            let a = ft::to_i32(x_scale).wrapping_add(32) / 64;
            let d = ft::to_i32(y_scale).wrapping_add(32) / 64;
            match hinted_scales_fit(a, d, upm) {
                None => return Err(OutlineError::InvalidOutline),
                Some(true) => Some(if properties.no_stem_darkening {
                    Hinting::new(&sub.private, a, d)
                } else {
                    Hinting::new_with_darkening(
                        &sub.private,
                        a,
                        d,
                        u32::try_from(upm).unwrap_or(0),
                        ppem,
                        properties.darkening_parameters,
                    )
                }),
                Some(false) => None,
            }
        }
        _ => None,
    };
    let data = cff
        .char_strings()
        .ft_element(glyph.0)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let ctx = cff_context(cff, &sub, blend);
    let mut builder = Builder {
        points: &mut s.points,
        tags: &mut s.tags,
        ends: &mut s.ends,
        path_begun: false,
        limit: None,
    };
    let decoded = match &hinting {
        Some(h) if h.is_darkened() => {
            let hint_work = s.cff_hints.get_or_insert_with(Default::default);
            let mut tape = core::mem::take(&mut s.darkening_tape);
            tape.clear();
            let first = charstring::decode_hinted_recorded(
                data,
                &ctx,
                h,
                &mut s.cff,
                hint_work,
                &mut builder,
                &mut tape,
            );
            let result = if let Ok(decoded) = first
                && s.cff.winding_momentum() < 0
            {
                builder.points.clear();
                builder.tags.clear();
                builder.ends.clear();
                builder.path_begun = false;
                builder.limit = None;
                let reversed = h.with_reverse_winding();
                charstring::replay_darkened_ops(&tape.ops, &tape.maps, &reversed, &mut builder)
                    .map(|()| decoded)
                    .map_err(|kind| CharStringError {
                        kind,
                        position: 0,
                        depth: 0,
                    })
            } else {
                first
            };
            s.darkening_tape = tape;
            result
        }
        Some(h) => {
            let hint_work = s.cff_hints.get_or_insert_with(Default::default);
            charstring::decode_hinted(data, &ctx, h, &mut s.cff, hint_work, &mut builder)
        }
        None => charstring::decode(data, &ctx, &mut s.cff, &mut builder),
    };
    // The closing line of `endchar` can also find the loader full.
    let limit = builder.limit;
    let (Ok(decoded), None) = (decoded, limit) else {
        s.clear();
        s.limit = limit;
        return Err(OutlineError::InvalidCharString);
    };
    builder.close_contour();
    if !m.is_identity() {
        let [xx, yx, xy, yy] = m.m;
        for pt in &mut s.points {
            let (x, y) = (pt.x, pt.y);
            *pt = Point {
                x: mul_fix(x, xx).wrapping_add(mul_fix(y, xy)),
                y: mul_fix(x, yx).wrapping_add(mul_fix(y, yy)),
            };
        }
    }
    let (ox, oy) = (ft::to_i32(m.offset.0), ft::to_i32(m.offset.1));
    if ox != 0 || oy != 0 {
        for pt in &mut s.points {
            pt.x = pt.x.wrapping_add(ox);
            pt.y = pt.y.wrapping_add(oy);
        }
    }
    if (scaled || force) && hinting.is_none() {
        for pt in &mut s.points {
            pt.x = mul_fix(pt.x, x_scale);
            pt.y = mul_fix(pt.y, y_scale);
        }
    }
    s.cff_slot = Some((decoded.width, m, (x_scale, y_scale)));
    let info = OutlineInfo {
        overlap: false,
        cbox: if s.points.is_empty() {
            CBox::default()
        } else {
            control_box(&s.points)
        },
    };
    Ok((info, x_scale))
}
