//! Type 1 outlines through the shared Adobe Type 2 glyph path when darkening is requested.

use alloc::vec::Vec;

use sofel_font::Type1Face;
use sofel_font::read::cff::charstring::{self, Context, HintWork, PathSink, Work};
use sofel_font::read::cff::dict::{Deltas, NoBlend, PrivateDict};
use sofel_font::read::cff::{Hinting, Index, Version};
use sofel_geom::{Command, FnPen, Pen, Point, mul_fix};

use crate::type1_limits::Subrs;
use crate::{CBox, OutlineError, OutlineInfo, Scale, ps_native, type1};

fn number(value: i32, out: &mut Vec<u8>) -> Result<(), OutlineError> {
    let short = i16::try_from(value).map_err(|_| OutlineError::UnsupportedFormat)?;
    out.push(28);
    out.extend_from_slice(&short.to_be_bytes());
    Ok(())
}

pub(super) fn blue_array<const N: usize>(values: &[i32]) -> Result<Deltas<N>, OutlineError> {
    let len = u8::try_from(values.len()).map_err(|_| OutlineError::UnsupportedFormat)?;
    if values.len() > N {
        return Err(OutlineError::UnsupportedFormat);
    }
    let mut result = Deltas {
        len,
        ..Deltas::default()
    };
    for (&value, slot) in values.iter().zip(result.values.iter_mut()) {
        *slot = i64::from(value) << 16;
    }
    Ok(result)
}

fn write_mask(bytes: &mut Vec<u8>, stems: &[(i64, i64)], active: &[(i64, i64)]) {
    bytes.push(19); // hintmask
    for chunk in stems.chunks(8) {
        let mut mask = 0u8;
        for (bit, stem) in chunk.iter().enumerate() {
            if active.contains(stem) {
                mask |= 0x80 >> bit;
            }
        }
        bytes.push(mask);
    }
}

fn to_type2(
    groups: &[Vec<(i64, i64)>],
    switches: &[usize],
    commands: &[Command],
) -> Result<Vec<u8>, OutlineError> {
    let mut stems = Vec::new();
    for group in groups {
        for &stem in group {
            if !stems.contains(&stem) {
                stems.push(stem);
            }
        }
    }
    if stems.len() > 96 || switches.len().saturating_add(1) != groups.len() {
        return Err(OutlineError::UnsupportedFormat);
    }
    let mut bytes = Vec::new();
    let mut edge = 0i32;
    for &(position, width) in &stems {
        let position =
            i32::try_from(position >> 16).map_err(|_| OutlineError::UnsupportedFormat)?;
        let width = i32::try_from(width >> 16).map_err(|_| OutlineError::UnsupportedFormat)?;
        number(
            position
                .checked_sub(edge)
                .ok_or(OutlineError::UnsupportedFormat)?,
            &mut bytes,
        )?;
        number(width, &mut bytes)?;
        edge = position
            .checked_add(width)
            .ok_or(OutlineError::UnsupportedFormat)?;
    }
    if !stems.is_empty() {
        bytes.push(1); // hstem
    }
    if groups.len() > 1 && !stems.is_empty() {
        let first = groups.first().ok_or(OutlineError::UnsupportedFormat)?;
        write_mask(&mut bytes, &stems, first);
    }
    let mut current = Point { x: 0, y: 0 };
    let mut next_switch = 0;
    for (index, command) in commands.iter().enumerate() {
        while switches.get(next_switch) == Some(&index) {
            if !stems.is_empty() {
                let group = groups
                    .get(next_switch.saturating_add(1))
                    .ok_or(OutlineError::UnsupportedFormat)?;
                write_mask(&mut bytes, &stems, group);
            }
            next_switch = next_switch.saturating_add(1);
        }
        match *command {
            Command::MoveTo(point) => {
                number(
                    point
                        .x
                        .checked_sub(current.x)
                        .ok_or(OutlineError::UnsupportedFormat)?,
                    &mut bytes,
                )?;
                number(
                    point
                        .y
                        .checked_sub(current.y)
                        .ok_or(OutlineError::UnsupportedFormat)?,
                    &mut bytes,
                )?;
                bytes.push(21);
                current = point;
            }
            Command::LineTo(point) => {
                number(
                    point
                        .x
                        .checked_sub(current.x)
                        .ok_or(OutlineError::UnsupportedFormat)?,
                    &mut bytes,
                )?;
                number(
                    point
                        .y
                        .checked_sub(current.y)
                        .ok_or(OutlineError::UnsupportedFormat)?,
                    &mut bytes,
                )?;
                bytes.push(5);
                current = point;
            }
            Command::CubicTo(c1, c2, point) => {
                for (from, to) in [(current, c1), (c1, c2), (c2, point)] {
                    number(
                        to.x.checked_sub(from.x)
                            .ok_or(OutlineError::UnsupportedFormat)?,
                        &mut bytes,
                    )?;
                    number(
                        to.y.checked_sub(from.y)
                            .ok_or(OutlineError::UnsupportedFormat)?,
                        &mut bytes,
                    )?;
                }
                bytes.push(8);
                current = point;
            }
            Command::Close => {}
            _ => return Err(OutlineError::UnsupportedFormat),
        }
    }
    if switches.get(next_switch) == Some(&commands.len()) {
        next_switch = next_switch.saturating_add(1);
    }
    if next_switch != switches.len() {
        return Err(OutlineError::UnsupportedFormat);
    }
    bytes.push(14); // endchar closes the last contour.
    Ok(bytes)
}

struct Sink<'a, P: Pen> {
    pen: &'a mut P,
    matrix: [i32; 6],
    open: bool,
    box_: Option<CBox>,
}

impl<P: Pen> Sink<'_, P> {
    fn point(&mut self, value: (i32, i32)) -> Point {
        let x = value.0 >> 10;
        let y = value.1 >> 10;
        let [xx, yx, xy, yy, dx, dy] = self.matrix;
        let p = Point {
            x: mul_fix(x, xx)
                .saturating_add(mul_fix(y, xy))
                .saturating_add(dx),
            y: mul_fix(x, yx)
                .saturating_add(mul_fix(y, yy))
                .saturating_add(dy),
        };
        self.box_ = Some(match self.box_ {
            Some(b) => CBox {
                x_min: b.x_min.min(p.x),
                y_min: b.y_min.min(p.y),
                x_max: b.x_max.max(p.x),
                y_max: b.y_max.max(p.y),
            },
            None => CBox {
                x_min: p.x,
                y_min: p.y,
                x_max: p.x,
                y_max: p.y,
            },
        });
        p
    }

    fn start(&mut self, from: (i32, i32)) {
        if !self.open {
            let point = self.point(from);
            self.pen.move_to(point);
            self.open = true;
        }
    }

    fn finish(&mut self) -> OutlineInfo {
        if self.open {
            self.pen.close();
            self.open = false;
        }
        OutlineInfo {
            overlap: false,
            cbox: self.box_.unwrap_or_default(),
        }
    }
}

impl<P: Pen> PathSink for Sink<'_, P> {
    fn move_to(&mut self) {
        if self.open {
            self.pen.close();
            self.open = false;
        }
    }

    fn line_to(&mut self, from: (i32, i32), to: (i32, i32)) {
        self.start(from);
        let point = self.point(to);
        self.pen.line_to(point);
    }

    fn cubic_to(&mut self, from: (i32, i32), c1: (i32, i32), c2: (i32, i32), to: (i32, i32)) {
        self.start(from);
        let a = self.point(c1);
        let b = self.point(c2);
        let c = self.point(to);
        self.pen.cubic_to(a, b, c);
    }
}

pub(super) fn draw<P: Pen>(
    face: &Type1Face<'_>,
    glyph: usize,
    scale: Scale,
    parameters: [i32; 8],
    pen: &mut P,
) -> Result<(OutlineInfo, i32), OutlineError> {
    let decrypt = |index| face.subroutine_program(index);
    let mut subrs = Subrs::new(&decrypt);
    let (groups, switches) = type1::darkening_hints(face, &mut subrs, glyph)?;
    let mut commands = Vec::new();
    type1::draw_type1_raw(
        face,
        &mut subrs,
        glyph,
        &mut FnPen(|command| commands.push(command)),
    )?;
    let mut private = PrivateDict::defaults();
    if let Some(zones) = face.native_blue_zones() {
        private.blue_values = blue_array(&zones.blue_values)?;
        private.other_blues = blue_array(&zones.other_blues)?;
        private.family_blues = blue_array(&zones.family_blues)?;
        private.family_other_blues = blue_array(&zones.family_other_blues)?;
        private.blue_scale = zones.blue_scale;
        private.blue_shift = zones.blue_shift;
        private.blue_fuzz = zones.blue_fuzz;
        private.language_group = zones.language_group;
        private.std_hw = zones.std_hw;
        private.std_vw = zones.std_vw;
    }
    let advance = face
        .glyph_metrics(glyph)
        .ok_or(OutlineError::InvalidGlyphIndex)?
        .advance_x;
    let matrix = face.matrix();
    draw_with_data(
        DarkeningInput {
            groups: &groups,
            switches: &switches,
            commands: &commands,
            private: &private,
            advance,
            units_per_em: face.units_per_em(),
            matrix: [
                matrix.xx, matrix.yx, matrix.xy, matrix.yy, matrix.dx, matrix.dy,
            ],
            parameters,
        },
        scale,
        pen,
    )
}

pub(super) struct DarkeningInput<'a> {
    pub groups: &'a [Vec<(i64, i64)>],
    pub switches: &'a [usize],
    pub commands: &'a [Command],
    pub private: &'a PrivateDict,
    pub advance: i32,
    pub units_per_em: u16,
    pub matrix: [i32; 6],
    pub parameters: [i32; 8],
}

pub(super) fn draw_with_data<P: Pen>(
    data: DarkeningInput<'_>,
    scale: Scale,
    pen: &mut P,
) -> Result<(OutlineInfo, i32), OutlineError> {
    let DarkeningInput {
        groups,
        switches,
        commands,
        private,
        advance,
        units_per_em,
        matrix,
        parameters,
    } = data;
    let Scale::Scaled { x, y } = scale else {
        return Err(OutlineError::InvalidOutline);
    };
    let charstring = to_type2(groups, switches, commands)?;
    let sx = ps_native::path_scale(x);
    let sy = ps_native::path_scale(y);
    let ppem = i32::try_from(
        i64::from(y.0)
            .saturating_mul(i64::from(units_per_em))
            .saturating_add(32768)
            >> 16,
    )
    .unwrap_or(i32::MAX)
        / 64;
    let ppem = u16::try_from(ppem).map_err(|_| OutlineError::InvalidOutline)?;
    let hinting =
        Hinting::new_with_darkening(private, sx, sy, u32::from(units_per_em), ppem, parameters);
    let ctx = Context {
        version: Version::Cff,
        char_strings: Index::empty(Version::Cff),
        charset: None,
        global_subrs: Index::empty(Version::Cff),
        global_subrs_sorted: true,
        local_subrs: Index::empty(Version::Cff),
        local_subrs_sorted: true,
        charstring_type: 2,
        default_width_x: i64::from(advance),
        nominal_width_x: 0,
        max_stack: 48,
        has_variations: false,
        vsindex: 0,
        blend: &NoBlend,
        random_seed: 0,
        scale: sx,
    };
    /// Geometry-collecting no-op sink used on the first darkening pass so
    /// `work.winding_momentum()` is computed without recording commands (ADR 0252).
    struct WindingSink;

    impl PathSink for WindingSink {
        fn move_to(&mut self) {}
        fn line_to(&mut self, _: (i32, i32), _: (i32, i32)) {}
        fn cubic_to(&mut self, _: (i32, i32), _: (i32, i32), _: (i32, i32), _: (i32, i32)) {}
    }

    let mut work = Work::default();
    let mut hints = HintWork::default();
    charstring::decode_hinted(
        &charstring,
        &ctx,
        &hinting,
        &mut work,
        &mut hints,
        &mut WindingSink,
    )
    .map_err(|_| OutlineError::InvalidCharString)?;
    let hinting = if work.winding_momentum() < 0 {
        hinting.with_reverse_winding()
    } else {
        hinting
    };
    let mut sink = Sink {
        pen,
        matrix,
        open: false,
        box_: None,
    };
    charstring::decode_hinted(
        &charstring,
        &ctx,
        &hinting,
        &mut work,
        &mut hints,
        &mut sink,
    )
    .map_err(|_| OutlineError::InvalidCharString)?;
    let info = sink.finish();
    Ok((info, ps_native::advance(advance, x)))
}
