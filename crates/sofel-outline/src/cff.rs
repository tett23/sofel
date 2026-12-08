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
use sofel_font::read::cff::charstring::{self, Context, PathSink};
use sofel_font::read::cff::dict::BlendWeights;
use sofel_font::read::cff::{Hinting, ft};
use sofel_font::var::Location;
use sofel_font::{Cff, Font};
use sofel_geom::{Fixed, Point};

use crate::outline_limits::{self, Limit};
use crate::{CBox, OutlineError, OutlineInfo, Scale, Scratch, TAG_CUBIC, TAG_ON, control_box};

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

/// `cff_slot_load` with the Private DICT and charstring blend at `location`.
pub(crate) fn load_cff_at(
    font: &Font<'_>,
    location: &Location<'_>,
    cff: &Cff<'_>,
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
    let instance = font.instance(location);
    let blend = instance.ft_blend_weights(cff);
    load_cff_with_blend(cff, glyph, scale, &blend, s, None).map(|(info, _)| info)
}

/// `cff_slot_load` with hinting at `location` (sofel ADR 0064): the
/// outline in 26.6 pixels and FreeType's `glyph->x_scale`, which scales
/// the advance.
#[allow(clippy::too_many_arguments)] // Matches the CFF face, load, and property inputs.
pub(crate) fn load_cff_hinted(
    font: &Font<'_>,
    location: &Location<'_>,
    cff: &Cff<'_>,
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
    let instance = font.instance(location);
    let blend = instance.ft_blend_weights(cff);
    let upm = i32::from(font.units_per_em());
    load_cff_with_blend(cff, glyph, scale, &blend, s, Some((upm, ppem, properties)))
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
    let scaled = matches!(scale, Scale::Scaled { .. });
    let sub = cff
        .subfont_with_blend(glyph, blend)
        .ok_or(OutlineError::InvalidCharString)?;
    let m = sub.matrix;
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
    let (global_subrs, global_subrs_sorted) = cff.global_subrs();
    let top = cff.top_dict();
    let p = &sub.private;
    let ctx = Context {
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
    };
    let mut builder = Builder {
        points: &mut s.points,
        tags: &mut s.tags,
        ends: &mut s.ends,
        path_begun: false,
        limit: None,
    };
    let decoded = match &hinting {
        Some(h) => {
            let hint_work = s.cff_hints.get_or_insert_with(Default::default);
            let first =
                charstring::decode_hinted(data, &ctx, h, &mut s.cff, hint_work, &mut builder);
            if first.is_ok() && h.is_darkened() && s.cff.winding_momentum() < 0 {
                builder.points.clear();
                builder.tags.clear();
                builder.ends.clear();
                builder.path_begun = false;
                builder.limit = None;
                let reversed = h.with_reverse_winding();
                charstring::decode_hinted(
                    data,
                    &ctx,
                    &reversed,
                    &mut s.cff,
                    hint_work,
                    &mut builder,
                )
            } else {
                first
            }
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
