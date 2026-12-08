//! Unhinted CID-keyed Type 1 charstring outlines (sofel ADR 0065).

use alloc::vec::Vec;

use sofel_font::CidFace;
use sofel_font::read::cff::dict::PrivateDict;
use sofel_font::read::cff::{Type1BlueSettings, Type1HorizontalStemMap};
use sofel_geom::{Command, FnPen, Pen, Point, mul_fix};

use crate::outline_limits::Count;
use crate::type1_limits::{MAX_SUBR_DEPTH, Subrs, Tokens};
use crate::{CBox, HintProperties, HintTarget, OutlineError, OutlineInfo, Scale, ps_native};

/// Draw a CID-keyed Type 1 glyph with the PostScript properties of this load.
pub fn draw_cid_native_with_properties(
    face: &CidFace,
    cid: usize,
    scale: Scale,
    target: HintTarget,
    properties: &HintProperties,
    pen: &mut impl Pen,
) -> Result<(OutlineInfo, i32), OutlineError> {
    properties
        .validate()
        .map_err(|_| OutlineError::InvalidHintProperties)?;
    if properties.t1cid.no_stem_darkening {
        return draw_cid_native(face, cid, scale, target, pen);
    }
    if face.glyph_is_empty(cid) == Some(true) {
        return Ok((OutlineInfo::default(), 0));
    }
    let program = face
        .glyph_program(cid)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let matrix = face.matrix(cid).ok_or(OutlineError::InvalidGlyphIndex)?;
    let affine = [
        matrix.xx, matrix.yx, matrix.xy, matrix.yy, matrix.dx, matrix.dy,
    ];
    let mut commands: Vec<Command> = Vec::new();
    let mut raw_pen = FnPen(|command| commands.push(command));
    let mut raw = State::new(
        Scale::Unscaled,
        [65536, 0, 0, 65536, 0, 0],
        false,
        &mut raw_pen,
    );
    let decrypt = |index| face.subroutine_program(cid, index);
    run(&mut Subrs::new(&decrypt), &program, &mut raw)?;
    if raw.unsupported_stem_map {
        return Err(OutlineError::UnsupportedFormat);
    }
    let mut groups = raw.hint_groups;
    groups.push(raw.h_stems);
    let groups = groups
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .map(|(position, width)| (i64::from(position) << 16, i64::from(width) << 16))
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let switches = raw.hint_switches;
    let mut private = PrivateDict::defaults();
    if let Some(zones) = face.native_blue_zones(cid) {
        private.blue_values = crate::type1_darkening::blue_array(&zones.blue_values)?;
        private.other_blues = crate::type1_darkening::blue_array(&zones.other_blues)?;
        private.family_blues = crate::type1_darkening::blue_array(&zones.family_blues)?;
        private.family_other_blues = crate::type1_darkening::blue_array(&zones.family_other_blues)?;
        private.blue_scale = zones.blue_scale;
        private.blue_shift = zones.blue_shift;
        private.blue_fuzz = zones.blue_fuzz;
        private.language_group = zones.language_group;
        private.std_hw = zones.std_hw;
        private.std_vw = zones.std_vw;
    }
    let advance = face
        .glyph_metrics(cid)
        .ok_or(OutlineError::InvalidCharString)?
        .advance_x;
    crate::type1_darkening::draw_with_data(
        crate::type1_darkening::DarkeningInput {
            groups: &groups,
            switches: &switches,
            commands: &commands,
            private: &private,
            advance,
            units_per_em: face.units_per_em(),
            matrix: affine,
            parameters: properties.t1cid.darkening_parameters,
        },
        scale,
        pen,
    )
}

/// Draw a CID-keyed Type 1 glyph using its CID as glyph index.
/// Malformed Type 1 operators return [`OutlineError::InvalidCharString`].
pub fn draw_cid(
    face: &CidFace,
    cid: usize,
    scale: Scale,
    pen: &mut impl Pen,
) -> Result<OutlineInfo, OutlineError> {
    let program = face
        .glyph_program(cid)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let matrix = face.matrix(cid).ok_or(OutlineError::InvalidGlyphIndex)?;
    let mut state = State::new(
        scale,
        [
            matrix.xx, matrix.yx, matrix.xy, matrix.yy, matrix.dx, matrix.dy,
        ],
        false,
        pen,
    );
    let decrypt = |index| face.subroutine_program(cid, index);
    run(&mut Subrs::new(&decrypt), &program, &mut state)?;
    Ok(state.info())
}

/// Draw a CID-keyed Type 1 glyph at Adobe's native path scale and return its
/// grid-fitted horizontal advance. Horizontal stems declared before the path
/// and Font DICT blue zones are supported for every load target.
pub fn draw_cid_native(
    face: &CidFace,
    cid: usize,
    scale: Scale,
    _target: HintTarget,
    pen: &mut impl Pen,
) -> Result<(OutlineInfo, i32), OutlineError> {
    let Scale::Scaled { x, y } = scale else {
        return Err(OutlineError::InvalidOutline);
    };
    if face.glyph_is_empty(cid) == Some(true) {
        return Ok((OutlineInfo::default(), 0));
    }
    let program = face
        .glyph_program(cid)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let matrix = face.matrix(cid).ok_or(OutlineError::InvalidGlyphIndex)?;
    let matrix = [
        matrix.xx, matrix.yx, matrix.xy, matrix.yy, matrix.dx, matrix.dy,
    ];
    let mut null_pen = FnPen(|_| {});
    let mut scan = State::new(Scale::Unscaled, matrix, false, &mut null_pen);
    let decrypt = |index| face.subroutine_program(cid, index);
    let mut subrs = Subrs::new(&decrypt);
    run(&mut subrs, &program, &mut scan)?;
    let blue_zones = face.native_blue_zones(cid);
    let has_blue_zones = blue_zones.is_some_and(|zones| {
        !zones.blue_values.is_empty()
            || !zones.other_blues.is_empty()
            || !zones.family_blues.is_empty()
            || !zones.family_other_blues.is_empty()
    });
    let groups = if scan.hint_groups.is_empty() {
        Vec::new()
    } else {
        let mut groups = scan.hint_groups.clone();
        groups.push(scan.h_stems.clone());
        groups
    };
    if scan.has_stems && (scan.unsupported_stem_map || blue_zones.is_none()) {
        return Err(OutlineError::UnsupportedFormat);
    }
    let mut state = State::new(scale, matrix, true, pen);
    if !groups.is_empty() {
        let blue_zones = blue_zones.ok_or(OutlineError::UnsupportedFormat)?;
        let mut maps = Vec::new();
        for group in &groups {
            if group.is_empty() {
                maps.push(None);
                continue;
            }
            let stems: Vec<_> = group
                .iter()
                .map(|&(position, width)| (position.wrapping_shl(16), width.wrapping_shl(16)))
                .collect();
            let map = Type1HorizontalStemMap::new_with_zones_and_initial(
                &stems,
                ps_native::path_scale(y),
                &blue_zones.blue_values,
                &blue_zones.other_blues,
                &blue_zones.family_blues,
                &blue_zones.family_other_blues,
                Type1BlueSettings {
                    blue_scale: blue_zones.blue_scale,
                    blue_shift: blue_zones.blue_shift,
                    blue_fuzz: blue_zones.blue_fuzz,
                    language_group: blue_zones.language_group,
                },
                has_blue_zones
                    .then(|| maps.first().and_then(Option::as_ref))
                    .flatten(),
            )
            .ok_or(OutlineError::UnsupportedFormat)?;
            maps.push(Some(map));
        }
        state.h_stem_map = maps.first().copied().flatten();
        state.replacement_maps = maps.into_iter().skip(1).collect();
    } else if !scan.h_stems.is_empty() && (scan.h_stems.len() > 1 || has_blue_zones) {
        let blue_zones = blue_zones.ok_or(OutlineError::UnsupportedFormat)?;
        let stems: Vec<_> = scan
            .h_stems
            .iter()
            .map(|&(position, width)| (position.wrapping_shl(16), width.wrapping_shl(16)))
            .collect();
        state.h_stem_map = Type1HorizontalStemMap::new_with_zones(
            &stems,
            ps_native::path_scale(y),
            &blue_zones.blue_values,
            &blue_zones.other_blues,
            &blue_zones.family_blues,
            &blue_zones.family_other_blues,
            Type1BlueSettings {
                blue_scale: blue_zones.blue_scale,
                blue_shift: blue_zones.blue_shift,
                blue_fuzz: blue_zones.blue_fuzz,
                language_group: blue_zones.language_group,
            },
        )
        .ok_or(OutlineError::UnsupportedFormat)
        .map(Some)?;
    } else if let Some((position, width)) = scan.h_stem {
        state.h_stem_shift =
            ps_native::single_hstem_shift(i64::from(position) << 16, i64::from(width) << 16, y)
                .ok_or(OutlineError::UnsupportedFormat)?;
    }
    run(&mut subrs, &program, &mut state)?;
    let metrics = face
        .glyph_metrics(cid)
        .ok_or(OutlineError::InvalidCharString)?;
    Ok((state.info(), ps_native::advance(metrics.advance_x, x)))
}

/// Interpret one main charstring, counting its tokens from 0 (ADR 0176).
fn run<P: Pen>(
    subrs: &mut Subrs<'_>,
    program: &[u8],
    state: &mut State<'_, P>,
) -> Result<(), OutlineError> {
    decode_program(
        subrs,
        program,
        state,
        &mut Vec::new(),
        &mut Tokens::default(),
        0,
    )
}

/// Interpret a charstring at subroutine nesting `depth`, where the main
/// charstring is at 0.
fn decode_program<P: Pen>(
    subrs: &mut Subrs<'_>,
    program: &[u8],
    state: &mut State<'_, P>,
    stack: &mut Vec<i32>,
    tokens: &mut Tokens,
    depth: usize,
) -> Result<(), OutlineError> {
    let subroutine = depth > 0;
    let mut at = 0usize;
    while let Some(&op) = program.get(at) {
        at = at.checked_add(1).ok_or(OutlineError::InvalidCharString)?;
        tokens.count(op)?;
        match op {
            32..=246 => stack.push(i32::from(op).saturating_sub(139)),
            247..=250 => {
                let next = i32::from(*program.get(at).ok_or(OutlineError::InvalidCharString)?);
                at = at.checked_add(1).ok_or(OutlineError::InvalidCharString)?;
                stack.push(
                    i32::from(op)
                        .saturating_sub(247)
                        .saturating_mul(256)
                        .saturating_add(next)
                        .saturating_add(108),
                );
            }
            251..=254 => {
                let next = i32::from(*program.get(at).ok_or(OutlineError::InvalidCharString)?);
                at = at.checked_add(1).ok_or(OutlineError::InvalidCharString)?;
                stack.push(
                    i32::from(op)
                        .saturating_sub(251)
                        .saturating_mul(256)
                        .saturating_add(next)
                        .saturating_add(108)
                        .saturating_neg(),
                );
            }
            255 => {
                let end = at.checked_add(4).ok_or(OutlineError::InvalidCharString)?;
                let bytes: [u8; 4] = program
                    .get(at..end)
                    .ok_or(OutlineError::InvalidCharString)?
                    .try_into()
                    .map_err(|_| OutlineError::InvalidCharString)?;
                stack.push(i32::from_be_bytes(bytes));
                at = end;
            }
            1 | 3 => {
                state.has_stems = true;
                if stack.len() >= 2 && stack.len().is_multiple_of(2) {
                    if op == 1
                        && (!state.ever_emitted || (!state.native && !state.hint_groups.is_empty()))
                    {
                        let mut edge = 0i32;
                        for &[delta, width] in stack.as_chunks::<2>().0 {
                            edge = edge
                                .checked_add(delta)
                                .ok_or(OutlineError::InvalidCharString)?;
                            let stem = (edge, width);
                            state.h_stem.get_or_insert(stem);
                            if !state.h_stems.contains(&stem) {
                                state.h_stems.push(stem);
                            }
                            edge = edge
                                .checked_add(width)
                                .ok_or(OutlineError::InvalidCharString)?;
                        }
                    }
                } else {
                    state.unsupported_stem_map = true;
                }
                stack.clear();
            }
            13 => {
                let [side, _advance] = take(stack)?;
                state.x = side;
                state.y = 0;
            }
            21 => {
                let [dx, dy] = take(stack)?;
                state.move_by(dx, dy)?;
            }
            22 => {
                let [dx] = take(stack)?;
                state.move_by(dx, 0)?;
            }
            4 => {
                let [dy] = take(stack)?;
                state.move_by(0, dy)?;
            }
            5 => {
                let [dx, dy] = take(stack)?;
                state.line_by(dx, dy)?;
            }
            6 => {
                let [dx] = take(stack)?;
                state.line_by(dx, 0)?;
            }
            7 => {
                let [dy] = take(stack)?;
                state.line_by(0, dy)?;
            }
            8 => {
                let [dx1, dy1, dx2, dy2, dx3, dy3] = take(stack)?;
                state.curve_by(dx1, dy1, dx2, dy2, dx3, dy3)?;
            }
            30 => {
                let [dy1, dx2, dy2, dx3] = take(stack)?;
                state.curve_by(0, dy1, dx2, dy2, dx3, 0)?;
            }
            31 => {
                let [dx1, dx2, dy2, dy3] = take(stack)?;
                state.curve_by(dx1, 0, dx2, dy2, 0, dy3)?;
            }
            9 => {
                if !stack.is_empty() {
                    return Err(OutlineError::InvalidCharString);
                }
                state.close()?;
            }
            10 => {
                let index = stack.pop().ok_or(OutlineError::InvalidCharString)?;
                let index = usize::try_from(index).map_err(|_| OutlineError::InvalidCharString)?;
                if depth >= MAX_SUBR_DEPTH {
                    return Err(OutlineError::InvalidCharString);
                }
                let subr = subrs.get(index)?;
                decode_program(subrs, &subr, state, stack, tokens, depth.saturating_add(1))?;
            }
            11 if subroutine => return Ok(()),
            14 => {
                if subroutine {
                    return Err(OutlineError::InvalidCharString);
                }
                if !stack.is_empty() {
                    return Err(OutlineError::InvalidCharString);
                }
                tokens.end()?;
                state.close()?;
                return Ok(());
            }
            12 => {
                let escape = *program.get(at).ok_or(OutlineError::InvalidCharString)?;
                at = at.checked_add(1).ok_or(OutlineError::InvalidCharString)?;
                match escape {
                    0 => stack.clear(), // dotsection
                    1 | 2 => {
                        state.has_stems = true;
                        if let [p0, w0, p1, w1, p2, w2] = stack.as_slice() {
                            if escape == 2 && !state.ever_emitted {
                                for (position, width) in [(*p0, *w0), (*p1, *w1), (*p2, *w2)] {
                                    if !state.h_stems.contains(&(position, width)) {
                                        state.h_stems.push((position, width));
                                    }
                                }
                            }
                        } else {
                            state.unsupported_stem_map = true;
                        }
                        stack.clear();
                    }
                    16 => {
                        let subr_no = stack.pop().ok_or(OutlineError::InvalidCharString)?;
                        let arg_count = stack.pop().ok_or(OutlineError::InvalidCharString)?;
                        if subr_no != 3 || arg_count != 1 || stack.is_empty() {
                            return Err(OutlineError::InvalidCharString);
                        }
                        if state.native {
                            if let Some(map) = state.replacement_maps.get(state.replacement_index) {
                                state.h_stem_map = *map;
                                state.replacement_index = state.replacement_index.saturating_add(1);
                            }
                        } else {
                            state.hint_groups.push(core::mem::take(&mut state.h_stems));
                            state.hint_switches.push(state.command_count);
                            state.h_stem = None;
                        }
                        state.pending_pops = 1;
                    }
                    17 if state.pending_pops > 0 => {
                        state.pending_pops = state.pending_pops.saturating_sub(1);
                    }
                    18 => {
                        stack.pop().ok_or(OutlineError::InvalidCharString)?;
                    }
                    7 => {
                        let [sx, sy, _wx, _wy] = take(stack)?;
                        state.x = sx;
                        state.y = sy;
                    }
                    12 => {
                        let [a, b] = take(stack)?;
                        if b == 0 {
                            return Err(OutlineError::InvalidCharString);
                        }
                        stack.push(a.checked_div(b).ok_or(OutlineError::InvalidCharString)?);
                    }
                    38..=255 => stack.clear(), // FreeType psintrp.c ignores reserved escapes.
                    _ => return Err(OutlineError::InvalidCharString),
                }
            }
            _ => return Err(OutlineError::InvalidCharString),
        }
        if stack.len() > 48 {
            return Err(OutlineError::InvalidCharString);
        }
    }
    Err(OutlineError::InvalidCharString)
}

fn take<const N: usize>(stack: &mut Vec<i32>) -> Result<[i32; N], OutlineError> {
    let args = stack
        .as_slice()
        .try_into()
        .map_err(|_| OutlineError::InvalidCharString)?;
    stack.clear();
    Ok(args)
}

struct State<'a, P: Pen> {
    scale: Scale,
    matrix: [i32; 6],
    pen: &'a mut P,
    x: i32,
    y: i32,
    start: Option<(i32, i32)>,
    start_point: Option<Point>,
    emitted: bool,
    ever_emitted: bool,
    box_: Option<CBox>,
    has_stems: bool,
    native: bool,
    h_stem: Option<(i32, i32)>,
    h_stems: Vec<(i32, i32)>,
    hint_groups: Vec<Vec<(i32, i32)>>,
    hint_switches: Vec<usize>,
    command_count: usize,
    replacement_maps: Vec<Option<Type1HorizontalStemMap>>,
    replacement_index: usize,
    pending_pops: usize,
    h_stem_shift: i64,
    h_stem_map: Option<Type1HorizontalStemMap>,
    unsupported_stem_map: bool,
    /// The points and contours FreeType's builder holds (root ADR 0179).
    count: Count,
}

impl<'a, P: Pen> State<'a, P> {
    fn new(scale: Scale, matrix: [i32; 6], native: bool, pen: &'a mut P) -> Self {
        Self {
            scale,
            matrix,
            pen,
            x: 0,
            y: 0,
            start: None,
            start_point: None,
            emitted: false,
            ever_emitted: false,
            box_: None,
            has_stems: false,
            native,
            h_stem: None,
            h_stems: Vec::new(),
            hint_groups: Vec::new(),
            hint_switches: Vec::new(),
            command_count: 0,
            replacement_maps: Vec::new(),
            replacement_index: 0,
            pending_pops: 0,
            h_stem_shift: 0,
            h_stem_map: None,
            unsupported_stem_map: false,
            count: Count::default(),
        }
    }

    fn point(&mut self, x: i32, y: i32) -> Point {
        let [xx, yx, xy, yy, dx, dy] = self.matrix;
        if self.native
            && let Scale::Scaled { x: sx, y: sy } = self.scale
        {
            let (px, py) = (
                ps_native::coordinate(x, sx),
                self.h_stem_map.map_or_else(
                    || {
                        ps_native::coordinate_fixed_shifted(
                            i64::from(y) << 16,
                            sy,
                            self.h_stem_shift,
                        )
                    },
                    |map| map.map(y.wrapping_shl(16)) >> 10,
                ),
            );
            let p = Point {
                x: mul_fix(px, xx)
                    .saturating_add(mul_fix(py, xy))
                    .saturating_add(dx),
                y: mul_fix(px, yx)
                    .saturating_add(mul_fix(py, yy))
                    .saturating_add(dy),
            };
            self.update_box(p);
            return p;
        }
        let transformed_x = mul_fix(x, xx)
            .saturating_add(mul_fix(y, xy))
            .saturating_add(dx);
        let transformed_y = mul_fix(x, yx)
            .saturating_add(mul_fix(y, yy))
            .saturating_add(dy);
        let p = match self.scale {
            Scale::Unscaled => Point {
                x: transformed_x,
                y: transformed_y,
            },
            Scale::Scaled { x: sx, y: sy } => Point {
                x: mul_fix(transformed_x, sx.0),
                y: mul_fix(transformed_y, sy.0),
            },
        };
        self.update_box(p);
        p
    }

    fn update_box(&mut self, p: Point) {
        match &mut self.box_ {
            Some(bounds) => {
                bounds.x_min = bounds.x_min.min(p.x);
                bounds.y_min = bounds.y_min.min(p.y);
                bounds.x_max = bounds.x_max.max(p.x);
                bounds.y_max = bounds.y_max.max(p.y);
            }
            None => {
                self.box_ = Some(CBox {
                    x_min: p.x,
                    y_min: p.y,
                    x_max: p.x,
                    y_max: p.y,
                })
            }
        }
    }

    fn move_by(&mut self, dx: i32, dy: i32) -> Result<(), OutlineError> {
        self.close()?;
        self.x = self
            .x
            .checked_add(dx)
            .ok_or(OutlineError::InvalidCharString)?;
        self.y = self
            .y
            .checked_add(dy)
            .ok_or(OutlineError::InvalidCharString)?;
        self.start = Some((self.x, self.y));
        self.emitted = false;
        Ok(())
    }

    fn ensure_started(&mut self) -> Result<(), OutlineError> {
        let (x, y) = self.start.ok_or(OutlineError::InvalidCharString)?;
        if !self.emitted {
            self.count.start()?;
            let p = self.point(x, y);
            self.start_point = Some(p);
            self.pen.move_to(p);
            self.command_count = self.command_count.saturating_add(1);
            self.emitted = true;
            self.ever_emitted = true;
        }
        Ok(())
    }

    fn line_by(&mut self, dx: i32, dy: i32) -> Result<(), OutlineError> {
        self.ensure_started()?;
        self.x = self
            .x
            .checked_add(dx)
            .ok_or(OutlineError::InvalidCharString)?;
        self.y = self
            .y
            .checked_add(dy)
            .ok_or(OutlineError::InvalidCharString)?;
        self.count.add(1, 0)?;
        let p = self.point(self.x, self.y);
        self.pen.line_to(p);
        self.command_count = self.command_count.saturating_add(1);
        Ok(())
    }

    fn curve_by(
        &mut self,
        dx1: i32,
        dy1: i32,
        dx2: i32,
        dy2: i32,
        dx3: i32,
        dy3: i32,
    ) -> Result<(), OutlineError> {
        self.ensure_started()?;
        let x1 = self
            .x
            .checked_add(dx1)
            .ok_or(OutlineError::InvalidCharString)?;
        let y1 = self
            .y
            .checked_add(dy1)
            .ok_or(OutlineError::InvalidCharString)?;
        let x2 = x1.checked_add(dx2).ok_or(OutlineError::InvalidCharString)?;
        let y2 = y1.checked_add(dy2).ok_or(OutlineError::InvalidCharString)?;
        self.x = x2.checked_add(dx3).ok_or(OutlineError::InvalidCharString)?;
        self.y = y2.checked_add(dy3).ok_or(OutlineError::InvalidCharString)?;
        self.count.add(3, 0)?;
        let p1 = self.point(x1, y1);
        let p2 = self.point(x2, y2);
        let p3 = self.point(self.x, self.y);
        self.pen.cubic_to(p1, p2, p3);
        self.command_count = self.command_count.saturating_add(1);
        Ok(())
    }

    /// Closes the open contour. A closing line counts against the point
    /// limit as FreeType's does, then is dropped again (root ADR 0179).
    fn close(&mut self) -> Result<(), OutlineError> {
        if let Some((x, y)) = self.start.take() {
            if self.emitted {
                if (self.x, self.y) != (x, y) {
                    self.count.close_with_line()?;
                    let p = self.start_point.unwrap_or_else(|| self.point(x, y));
                    self.pen.line_to(p);
                    self.command_count = self.command_count.saturating_add(1);
                }
                self.pen.close();
                self.command_count = self.command_count.saturating_add(1);
            }
            self.emitted = false;
            self.start_point = None;
        }
        Ok(())
    }

    fn info(&self) -> OutlineInfo {
        OutlineInfo {
            overlap: false,
            cbox: self.box_.unwrap_or_default(),
        }
    }
}
