//! Unhinted Type 1 charstring outlines (sofel ADR 0065).
//! Operator and contour behavior follows FreeType 2.15.0
//! `src/psaux/t1decode.c`, `src/psaux/psintrp.c`, and `src/psaux/psobjs.c` (FTL).

use alloc::vec::Vec;

use sofel_font::Type1Face;
use sofel_font::read::cff::{Type1BlueSettings, Type1HorizontalStemMap};
use sofel_geom::{FnPen, Pen, Point, mul_fix};

use crate::outline_limits::Count;
use crate::type1_limits::{MAX_SUBR_DEPTH, Subrs, Tokens};
use crate::{CBox, HintProperties, HintTarget, OutlineError, OutlineInfo, Scale, ps_native};

/// Draw a Type 1 glyph using the PostScript properties of this load.
pub fn draw_type1_native_with_properties(
    face: &Type1Face<'_>,
    glyph: usize,
    scale: Scale,
    target: HintTarget,
    properties: &HintProperties,
    pen: &mut impl Pen,
) -> Result<(OutlineInfo, i32), OutlineError> {
    properties
        .validate()
        .map_err(|_| OutlineError::InvalidHintProperties)?;
    if !properties.type1.no_stem_darkening {
        return crate::type1_darkening::draw(
            face,
            glyph,
            scale,
            properties.type1.darkening_parameters,
            pen,
        );
    }
    draw_type1_native(face, glyph, scale, target, pen)
}

pub(super) fn darkening_hints(
    face: &Type1Face<'_>,
    subrs: &mut Subrs<'_>,
    glyph: usize,
) -> Result<DarkeningHints, OutlineError> {
    let program = face
        .glyph_program(glyph)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let mut null = FnPen(|_| {});
    let mut scan = State::new(
        Scale::Unscaled,
        [65536, 0, 0, 65536, 0, 0],
        false,
        &mut null,
    );
    run(face, subrs, &program, &mut scan)?;
    if scan.unsupported_stem_map {
        return Err(OutlineError::UnsupportedFormat);
    }
    let mut groups = scan.hint_groups;
    groups.push(scan.h_stems);
    Ok((groups, scan.hint_switches))
}

type DarkeningHints = (Vec<Vec<(i64, i64)>>, Vec<usize>);

/// Draw one PFA or PFB Type 1 glyph by glyph index.
/// Malformed Type 1 operators return [`OutlineError::InvalidCharString`].
pub fn draw_type1(
    face: &Type1Face<'_>,
    glyph: usize,
    scale: Scale,
    pen: &mut impl Pen,
) -> Result<OutlineInfo, OutlineError> {
    let program = face
        .glyph_program(glyph)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let matrix = face.matrix();
    let mut state = State::new(
        scale,
        [
            matrix.xx, matrix.yx, matrix.xy, matrix.yy, matrix.dx, matrix.dy,
        ],
        false,
        pen,
    );
    let decrypt = |index| face.subroutine_program(index);
    run(face, &mut Subrs::new(&decrypt), &program, &mut state)?;
    Ok(state.info())
}

pub(super) fn draw_type1_raw(
    face: &Type1Face<'_>,
    subrs: &mut Subrs<'_>,
    glyph: usize,
    pen: &mut impl Pen,
) -> Result<OutlineInfo, OutlineError> {
    let program = face
        .glyph_program(glyph)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let mut state = State::new(Scale::Unscaled, [65536, 0, 0, 65536, 0, 0], false, pen);
    run(face, subrs, &program, &mut state)?;
    Ok(state.info())
}

/// Draw a Type 1 glyph at Adobe's native path scale and return its
/// grid-fitted horizontal advance. Horizontal stems declared before the
/// path are supported for every load target, including Type 1 blue-zone arrays.
/// The caller supplies FreeType's 16.16 size scale.
pub fn draw_type1_native(
    face: &Type1Face<'_>,
    glyph: usize,
    scale: Scale,
    _target: HintTarget,
    pen: &mut impl Pen,
) -> Result<(OutlineInfo, i32), OutlineError> {
    let Scale::Scaled { x, y } = scale else {
        return Err(OutlineError::InvalidOutline);
    };
    let program = face
        .glyph_program(glyph)
        .ok_or(OutlineError::InvalidGlyphIndex)?;
    let mut null_pen = FnPen(|_| {});
    let mut scan = State::new(
        Scale::Unscaled,
        [65536, 0, 0, 65536, 0, 0],
        false,
        &mut null_pen,
    );
    let decrypt = |index| face.subroutine_program(index);
    let mut subrs = Subrs::new(&decrypt);
    run(face, &mut subrs, &program, &mut scan)?;
    let blue_zones = face.native_blue_zones();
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
    let matrix = face.matrix();
    let mut state = State::new(
        scale,
        [
            matrix.xx, matrix.yx, matrix.xy, matrix.yy, matrix.dx, matrix.dy,
        ],
        true,
        pen,
    );
    if !groups.is_empty() {
        let blue_zones = blue_zones.ok_or(OutlineError::UnsupportedFormat)?;
        let mut maps = Vec::new();
        for group in &groups {
            if group.is_empty() {
                maps.push(None);
                continue;
            }
            let stems = group
                .iter()
                .map(|&(position, width)| {
                    Ok((
                        i32::try_from(position).map_err(|_| OutlineError::UnsupportedFormat)?,
                        i32::try_from(width).map_err(|_| OutlineError::UnsupportedFormat)?,
                    ))
                })
                .collect::<Result<Vec<_>, OutlineError>>()?;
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
        let stems = scan
            .h_stems
            .iter()
            .map(|&(position, width)| {
                Ok((
                    i32::try_from(position).map_err(|_| OutlineError::UnsupportedFormat)?,
                    i32::try_from(width).map_err(|_| OutlineError::UnsupportedFormat)?,
                ))
            })
            .collect::<Result<Vec<_>, OutlineError>>()?;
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
        state.h_stem_shift = ps_native::single_hstem_shift(position, width, y)
            .ok_or(OutlineError::UnsupportedFormat)?;
    }
    run(face, &mut subrs, &program, &mut state)?;
    let metrics = face
        .glyph_metrics(glyph)
        .ok_or(OutlineError::InvalidCharString)?;
    Ok((state.info(), ps_native::advance(metrics.advance_x, x)))
}

/// Interpret one main charstring, counting its tokens from 0 (ADR 0176).
fn run<P: Pen>(
    face: &Type1Face<'_>,
    subrs: &mut Subrs<'_>,
    program: &[u8],
    state: &mut State<'_, P>,
) -> Result<(), OutlineError> {
    decode_program(
        face,
        subrs,
        program,
        state,
        &mut Vec::new(),
        &mut Tokens::default(),
        0,
    )
}

/// Interpret a charstring at subroutine nesting `depth`, where the main
/// charstring and the `seac` components are at 0.
fn decode_program<P: Pen>(
    face: &Type1Face<'_>,
    subrs: &mut Subrs<'_>,
    program: &[u8],
    state: &mut State<'_, P>,
    stack: &mut Vec<i64>,
    tokens: &mut Tokens,
    depth: usize,
) -> Result<(), OutlineError> {
    let subroutine = depth > 0;
    let mut at = 0usize;
    while let Some(&op) = program.get(at) {
        at = at.checked_add(1).ok_or(OutlineError::InvalidCharString)?;
        tokens.count(op)?;
        match op {
            32..=246 => stack.push(i64::from(i32::from(op).saturating_sub(139)) << 16),
            247..=250 => {
                let next = i32::from(*program.get(at).ok_or(OutlineError::InvalidCharString)?);
                at = at.checked_add(1).ok_or(OutlineError::InvalidCharString)?;
                stack.push(
                    i64::from(
                        i32::from(op)
                            .saturating_sub(247)
                            .saturating_mul(256)
                            .saturating_add(next)
                            .saturating_add(108),
                    ) << 16,
                );
            }
            251..=254 => {
                let next = i32::from(*program.get(at).ok_or(OutlineError::InvalidCharString)?);
                at = at.checked_add(1).ok_or(OutlineError::InvalidCharString)?;
                stack.push(
                    i64::from(
                        i32::from(op)
                            .saturating_sub(251)
                            .saturating_mul(256)
                            .saturating_add(next)
                            .saturating_add(108)
                            .saturating_neg(),
                    ) << 16,
                );
            }
            255 => {
                let end = at.checked_add(4).ok_or(OutlineError::InvalidCharString)?;
                let bytes: [u8; 4] = program
                    .get(at..end)
                    .ok_or(OutlineError::InvalidCharString)?
                    .try_into()
                    .map_err(|_| OutlineError::InvalidCharString)?;
                stack.push(i64::from(i32::from_be_bytes(bytes)) << 16);
                at = end;
            }
            1 | 3 => {
                state.has_stems = true;
                if stack.len() >= 2 && stack.len().is_multiple_of(2) {
                    if op == 1
                        && (!state.ever_emitted || (!state.native && !state.hint_groups.is_empty()))
                    {
                        let mut edge = 0i64;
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
                state.side_bearing = side;
                state.x = state.origin.0.saturating_add(side);
                state.y = state.origin.1;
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
                let index =
                    usize::try_from(index >> 16).map_err(|_| OutlineError::InvalidCharString)?;
                if depth >= MAX_SUBR_DEPTH {
                    return Err(OutlineError::InvalidCharString);
                }
                let subr = subrs.get(index)?;
                decode_program(
                    face,
                    subrs,
                    &subr,
                    state,
                    stack,
                    tokens,
                    depth.saturating_add(1),
                )?;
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
                        let subr_no = stack.pop().ok_or(OutlineError::InvalidCharString)? >> 16;
                        let arg_count = usize::try_from(
                            stack.pop().ok_or(OutlineError::InvalidCharString)? >> 16,
                        )
                        .map_err(|_| OutlineError::InvalidCharString)?;
                        if subr_no == 1 {
                            if arg_count != 0 || state.flex.is_some() {
                                return Err(OutlineError::InvalidCharString);
                            }
                            if state.start.is_none() {
                                state.start = Some((state.x, state.y));
                            }
                            state.ensure_started()?;
                            state.flex = Some(Flex::default());
                            continue;
                        }
                        if subr_no == 2 {
                            if arg_count != 0 {
                                return Err(OutlineError::InvalidCharString);
                            }
                            state.flex_add()?;
                            continue;
                        }
                        if subr_no == 0 {
                            if arg_count != 3
                                || state.flex.as_ref().is_none_or(|flex| flex.count != 7)
                                || stack.len() < 3
                            {
                                return Err(OutlineError::InvalidCharString);
                            }
                            let remaining = stack
                                .len()
                                .checked_sub(3)
                                .ok_or(OutlineError::InvalidCharString)?;
                            stack.truncate(remaining);
                            stack.extend([state.x, state.y]);
                            state.pending_pops = 2;
                            continue;
                        }
                        if subr_no == 3 {
                            if arg_count != 1 || stack.is_empty() {
                                return Err(OutlineError::InvalidCharString);
                            }
                            if state.native {
                                if let Some(map) =
                                    state.replacement_maps.get(state.replacement_index)
                                {
                                    state.h_stem_map = *map;
                                    state.replacement_index =
                                        state.replacement_index.saturating_add(1);
                                }
                            } else {
                                state.hint_groups.push(core::mem::take(&mut state.h_stems));
                                state.hint_switches.push(state.command_count);
                                state.h_stem = None;
                            }
                            state.pending_pops = 1;
                            continue;
                        }
                        let points = match subr_no {
                            14..=17 => usize::try_from(
                                subr_no
                                    .checked_sub(13)
                                    .ok_or(OutlineError::InvalidCharString)?,
                            )
                            .map_err(|_| OutlineError::InvalidCharString)?,
                            18 => 6,
                            _ => return Err(OutlineError::InvalidCharString),
                        };
                        let weights = face
                            .master_weights()
                            .ok_or(OutlineError::InvalidCharString)?;
                        if arg_count != points.saturating_mul(weights.len())
                            || arg_count > stack.len()
                        {
                            return Err(OutlineError::InvalidCharString);
                        }
                        let start = stack
                            .len()
                            .checked_sub(arg_count)
                            .ok_or(OutlineError::InvalidCharString)?;
                        let args = stack.split_off(start);
                        for point in 0..points {
                            let mut value =
                                *args.get(point).ok_or(OutlineError::InvalidCharString)?;
                            for master in 1..weights.len() {
                                let index = weights
                                    .len()
                                    .checked_sub(1)
                                    .and_then(|n| point.checked_mul(n))
                                    .and_then(|n| points.checked_add(n))
                                    .and_then(|n| n.checked_add(master))
                                    .and_then(|n| n.checked_sub(1))
                                    .ok_or(OutlineError::InvalidCharString)?;
                                let delta =
                                    *args.get(index).ok_or(OutlineError::InvalidCharString)?;
                                let weighted = delta
                                    .checked_mul(i64::from(
                                        *weights
                                            .get(master)
                                            .ok_or(OutlineError::InvalidCharString)?,
                                    ))
                                    .and_then(|n| {
                                        n.checked_add(32768i64.checked_sub(i64::from(n < 0))?)
                                    })
                                    .ok_or(OutlineError::InvalidCharString)?
                                    >> 16;
                                value = value
                                    .checked_add(weighted)
                                    .ok_or(OutlineError::InvalidCharString)?;
                            }
                            stack.push(value);
                        }
                        state.pending_pops = points;
                    }
                    17 if state.pending_pops > 0 => {
                        state.pending_pops = state
                            .pending_pops
                            .checked_sub(1)
                            .ok_or(OutlineError::InvalidCharString)?
                    }
                    18 => {
                        stack.pop().ok_or(OutlineError::InvalidCharString)?;
                    }
                    33 => {
                        let [x, y] = take(stack)?;
                        state.x = x;
                        state.y = y;
                        state.flex = None;
                    }
                    7 => {
                        let [sx, sy, _wx, _wy] = take(stack)?;
                        state.side_bearing = sx;
                        state.x = state.origin.0.saturating_add(sx);
                        state.y = state.origin.1.saturating_add(sy);
                    }
                    6 => {
                        // seac: FreeType 2.15.0 `cf2_escSEAC` (psintrp.c).
                        let [asb, adx, ady, bchar, achar] = take(stack)?;
                        if state.in_seac {
                            return Err(OutlineError::InvalidCharString);
                        }
                        // "seac weirdness": adx counts from the side bearing
                        // of the seac glyph.
                        let adx = adx.saturating_add(state.side_bearing);
                        let base = standard_code_glyph(face, bchar >> 16)
                            .ok_or(OutlineError::InvalidCharString)?;
                        let accent = standard_code_glyph(face, achar >> 16)
                            .ok_or(OutlineError::InvalidCharString)?;
                        let base = face
                            .glyph_program(base)
                            .ok_or(OutlineError::InvalidCharString)?;
                        let accent = face
                            .glyph_program(accent)
                            .ok_or(OutlineError::InvalidCharString)?;
                        // cf2 has no second pass for the seac glyph and
                        // interprets each component from 0 tokens and depth 0.
                        tokens.seac();
                        state.in_seac = true;
                        state.origin = (0, 0);
                        run(face, subrs, &base, state)?;
                        state.origin = (adx.saturating_sub(asb), ady);
                        run(face, subrs, &accent, state)?;
                        state.origin = (0, 0);
                        state.in_seac = false;
                        return Ok(());
                    }
                    12 => {
                        let [a, b] = take(stack)?;
                        if b == 0 {
                            return Err(OutlineError::InvalidCharString);
                        }
                        stack.push(
                            a.checked_mul(65536)
                                .and_then(|n| n.checked_div(b))
                                .ok_or(OutlineError::InvalidCharString)?,
                        );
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

/// The glyph whose name StandardEncoding gives to `code`, searched by name
/// in glyph order (FreeType's `t1_lookup_glyph_by_stdcharcode_ps`).
fn standard_code_glyph(face: &Type1Face<'_>, code: i64) -> Option<usize> {
    let code = usize::try_from(code).ok().filter(|&c| c <= 255)?;
    let sid = *sofel_font::read::cff::STANDARD_ENCODING.get(code)?;
    let name = sofel_font::read::cff::STANDARD_STRINGS.get(usize::from(sid))?;
    (0..face.num_glyphs()).find(|&g| face.glyph_name(g) == Some(name.as_bytes()))
}

fn take<const N: usize>(stack: &mut Vec<i64>) -> Result<[i64; N], OutlineError> {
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
    x: i64,
    y: i64,
    start: Option<(i64, i64)>,
    start_point: Option<Point>,
    emitted: bool,
    ever_emitted: bool,
    box_: Option<CBox>,
    pending_pops: usize,
    has_stems: bool,
    native: bool,
    /// Where a `seac` component starts (16.16 font units).
    origin: (i64, i64),
    /// The side bearing set by the last `hsbw` or `sbw`.
    side_bearing: i64,
    /// Inside a `seac` component, where `seac` may not nest.
    in_seac: bool,
    h_stem: Option<(i64, i64)>,
    h_stems: Vec<(i64, i64)>,
    hint_groups: Vec<Vec<(i64, i64)>>,
    hint_switches: Vec<usize>,
    command_count: usize,
    replacement_maps: Vec<Option<Type1HorizontalStemMap>>,
    replacement_index: usize,
    h_stem_shift: i64,
    h_stem_map: Option<Type1HorizontalStemMap>,
    unsupported_stem_map: bool,
    flex: Option<Flex>,
    /// The points and contours FreeType's builder holds (root ADR 0179).
    count: Count,
}

#[derive(Default)]
struct Flex {
    count: usize,
    points: [(i64, i64); 6],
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
            pending_pops: 0,
            has_stems: false,
            native,
            origin: (0, 0),
            side_bearing: 0,
            in_seac: false,
            h_stem: None,
            h_stems: Vec::new(),
            hint_groups: Vec::new(),
            hint_switches: Vec::new(),
            command_count: 0,
            replacement_maps: Vec::new(),
            replacement_index: 0,
            h_stem_shift: 0,
            h_stem_map: None,
            unsupported_stem_map: false,
            flex: None,
            count: Count::default(),
        }
    }

    fn point(&mut self, x: i64, y: i64) -> Point {
        if self.native
            && let Scale::Scaled { x: sx, y: sy } = self.scale
        {
            let px = ps_native::coordinate_fixed(x, sx);
            let py = self.h_stem_map.map_or_else(
                || ps_native::coordinate_fixed_shifted(y, sy, self.h_stem_shift),
                |map| map.map(sofel_font::read::cff::ft::to_i32(y)) >> 10,
            );
            let [xx, yx, xy, yy, dx, dy] = self.matrix;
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
        let x = i32::try_from(x >> 16).unwrap_or(if x < 0 { i32::MIN } else { i32::MAX });
        let y = i32::try_from(y >> 16).unwrap_or(if y < 0 { i32::MIN } else { i32::MAX });
        let [xx, yx, xy, yy, dx, dy] = self.matrix;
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

    fn move_by(&mut self, dx: i64, dy: i64) -> Result<(), OutlineError> {
        if self.flex.is_none() {
            self.close()?;
        }
        self.x = self
            .x
            .checked_add(dx)
            .ok_or(OutlineError::InvalidCharString)?;
        self.y = self
            .y
            .checked_add(dy)
            .ok_or(OutlineError::InvalidCharString)?;
        if self.flex.is_none() {
            self.start = Some((self.x, self.y));
            self.emitted = false;
        }
        Ok(())
    }

    fn flex_add(&mut self) -> Result<(), OutlineError> {
        let flex = self.flex.as_mut().ok_or(OutlineError::InvalidCharString)?;
        let index = flex.count;
        if index >= 7 {
            return Err(OutlineError::InvalidCharString);
        }
        flex.count = flex.count.saturating_add(1);
        if index == 0 {
            return Ok(());
        }
        let slot = index
            .checked_sub(1)
            .and_then(|slot| flex.points.get_mut(slot))
            .ok_or(OutlineError::InvalidCharString)?;
        *slot = (self.x, self.y);
        if index == 3 || index == 6 {
            let offset = if index == 3 { 0 } else { 3 };
            let points = self
                .flex
                .as_ref()
                .ok_or(OutlineError::InvalidCharString)?
                .points;
            let [a, b, c] = *points
                .get(offset..)
                .and_then(|rest| rest.first_chunk::<3>())
                .ok_or(OutlineError::InvalidCharString)?;
            self.count.add(3, 0)?;
            let a = self.point(a.0, a.1);
            let b = self.point(b.0, b.1);
            let c = self.point(c.0, c.1);
            self.pen.cubic_to(a, b, c);
            self.command_count = self.command_count.saturating_add(1);
        }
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

    fn line_by(&mut self, dx: i64, dy: i64) -> Result<(), OutlineError> {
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
        dx1: i64,
        dy1: i64,
        dx2: i64,
        dy2: i64,
        dx3: i64,
        dy3: i64,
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
