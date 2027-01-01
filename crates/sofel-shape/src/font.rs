//! The font as shaping queries it: HarfBuzz's `hb_font_t` with the `ot`
//! font functions, at a [`Scale`].
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-font.hh` and `src/hb-ot-font.cc`,
//! MIT; see THIRD_PARTY_NOTICES.md.

use alloc::boxed::Box;

use sofel_font::read::{GlyphId, device::Device};
use sofel_font::{GlyphExtents, GlyphScratch, HbScale, var::Instance};

use crate::buffer::{Pos, RecycledAdvanceCache};
use crate::scale::Scale;
use sofel_geom::float::{ceilf, floorf, hb_clamp_to_i32};

use crate::outline::GlyphOutline;

type KerningFn<'a> = dyn Fn(u32, u32) -> i32 + Send + Sync + 'a;
type VariationGlyphFn<'a> = dyn Fn(u32, u32) -> Option<u32> + Send + Sync + 'a;
type OriginFn<'a> = dyn Fn(u32) -> Option<(i32, i32)> + Send + Sync + 'a;

/// Per-query font functions and scale, with an optional parent font.
///
/// A child inherits the parent's settings at creation. An unset function
/// delegates to the parent; a set function supplies a value in this font's
/// scale, as with HarfBuzz's `hb_font_create_sub_font`.
pub struct SubFont<'p> {
    h_kerning: Option<Box<KerningFn<'p>>>,
    parent: Option<&'p SubFont<'p>>,
    scale: Scale,
    nominal_glyph: Option<Box<dyn Fn(u32) -> Option<u32> + Send + Sync + 'p>>,
    variation_glyph: Option<Box<VariationGlyphFn<'p>>>,
    h_advance: Option<Box<dyn Fn(u32) -> i32 + Send + Sync + 'p>>,
    v_advance: Option<Box<dyn Fn(u32) -> i32 + Send + Sync + 'p>>,
    h_origin: Option<Box<OriginFn<'p>>>,
    v_origin: Option<Box<OriginFn<'p>>>,
    glyph_extents: Option<Box<dyn Fn(u32) -> Option<GlyphExtents> + Send + Sync + 'p>>,
    outline: Option<Box<dyn Fn(u32) -> Option<GlyphOutline> + Send + Sync + 'p>>,
    x_embolden: f32,
    y_embolden: f32,
    embolden_in_place: bool,
    slant: f32,
}

impl<'p> SubFont<'p> {
    /// A root font using the built-in OpenType functions for unset queries.
    pub fn new(scale: Scale) -> Self {
        Self {
            parent: None,
            scale,
            h_kerning: None,
            nominal_glyph: None,
            variation_glyph: None,
            h_advance: None,
            v_advance: None,
            h_origin: None,
            v_origin: None,
            glyph_extents: None,
            outline: None,
            x_embolden: 0.0,
            y_embolden: 0.0,
            embolden_in_place: false,
            slant: 0.0,
        }
    }

    /// Creates a shaping font using the Type 1 glyph names, metrics and attached
    /// AFM or PFM pairs. The supplied scale converts design units to positions.
    pub fn from_type1(scale: Scale, face: &'p sofel_font::Type1Face<'_>) -> Self {
        let scale = Scale::new(
            HbScale::new(
                scale.scale.x_scale(),
                scale.scale.y_scale(),
                face.units_per_em(),
            )
            .with_ptem(scale.scale.ptem()),
            scale.x_ppem,
            scale.y_ppem,
        );
        let mut font = Self::new(scale);
        font.set_nominal_glyph_func(move |cp| u32::try_from(face.unicode_glyph(cp)?).ok());
        font.set_h_advance_func(move |gid| {
            usize::try_from(gid)
                .ok()
                .and_then(|g| face.glyph_metrics(g))
                .map_or(0, |m| scale.scale.em_scale_x(m.advance_x))
        });
        font.set_h_kerning_func(move |left, right| {
            let (Ok(left), Ok(right)) = (usize::try_from(left), usize::try_from(right)) else {
                return 0;
            };
            scale.scale.em_scale_x(face.kerning(left, right).0)
        });
        font
    }

    /// Provides horizontal pair kerning in this font's scaled units.
    pub fn set_h_kerning_func(&mut self, func: impl Fn(u32, u32) -> i32 + Send + Sync + 'p) {
        self.h_kerning = Some(Box::new(func));
    }

    fn has_h_kerning(&self) -> bool {
        self.h_kerning.is_some() || self.parent.is_some_and(Self::has_h_kerning)
    }

    pub(crate) fn pair_kern(&self, left: u32, right: u32) -> i32 {
        if let Some(func) = &self.h_kerning {
            return func(left, right);
        }
        self.parent.map_or(0, |parent| {
            parent_scale_distance(
                parent.pair_kern(left, right),
                parent.scale.scale.x_scale(),
                self.scale.scale.x_scale(),
            )
        })
    }

    /// Create a child, copying the scale and synthetic settings.
    pub fn child(&'p self) -> Self {
        Self {
            parent: Some(self),
            scale: self.scale,
            h_kerning: None,
            nominal_glyph: None,
            variation_glyph: None,
            h_advance: None,
            v_advance: None,
            h_origin: None,
            v_origin: None,
            glyph_extents: None,
            outline: None,
            x_embolden: self.x_embolden,
            y_embolden: self.y_embolden,
            embolden_in_place: self.embolden_in_place,
            slant: self.slant,
        }
    }

    /// Set the scale and pixels per em used by this font.
    pub fn set_scale(&mut self, scale: Scale) {
        self.scale = scale;
    }

    /// The current scale and pixels per em.
    pub fn scale(&self) -> Scale {
        self.scale
    }

    /// Override the nominal Unicode-to-glyph lookup.
    pub fn set_nominal_glyph_func(&mut self, func: impl Fn(u32) -> Option<u32> + Send + Sync + 'p) {
        self.nominal_glyph = Some(Box::new(func));
    }

    /// Override the variation-selector glyph lookup.
    pub fn set_variation_glyph_func(
        &mut self,
        func: impl Fn(u32, u32) -> Option<u32> + Send + Sync + 'p,
    ) {
        self.variation_glyph = Some(Box::new(func));
    }

    /// Override the horizontal advance in this font's scaled units.
    pub fn set_h_advance_func(&mut self, func: impl Fn(u32) -> i32 + Send + Sync + 'p) {
        self.h_advance = Some(Box::new(func));
    }

    /// Override the vertical advance in this font's scaled units.
    pub fn set_v_advance_func(&mut self, func: impl Fn(u32) -> i32 + Send + Sync + 'p) {
        self.v_advance = Some(Box::new(func));
    }

    /// Override the horizontal origin in this font's scaled units.
    pub fn set_h_origin_func(
        &mut self,
        func: impl Fn(u32) -> Option<(i32, i32)> + Send + Sync + 'p,
    ) {
        self.h_origin = Some(Box::new(func));
    }

    /// Override the vertical origin in this font's scaled units.
    pub fn set_v_origin_func(
        &mut self,
        func: impl Fn(u32) -> Option<(i32, i32)> + Send + Sync + 'p,
    ) {
        self.v_origin = Some(Box::new(func));
    }

    /// Override the glyph box in this font's scaled units.
    pub fn set_glyph_extents_func(
        &mut self,
        func: impl Fn(u32) -> Option<GlyphExtents> + Send + Sync + 'p,
    ) {
        self.glyph_extents = Some(Box::new(func));
    }

    /// Override the glyph outline in this font's scaled units.
    pub fn set_outline_func(
        &mut self,
        func: impl Fn(u32) -> Option<GlyphOutline> + Send + Sync + 'p,
    ) {
        self.outline = Some(Box::new(func));
    }

    /// Draw a glyph through this font's outline function, then apply
    /// HarfBuzz's synthetic slant and bold settings.
    pub fn glyph_outline(&self, glyph: u32) -> Option<GlyphOutline> {
        let mut outline = self.raw_outline(glyph)?;
        let x_scale = self.scale.scale.x_scale();
        let y_scale = self.scale.scale.y_scale();
        let slant_xy = if y_scale == 0 {
            0.0
        } else {
            self.slant * (x_scale as f32) / (y_scale as f32)
        };
        if slant_xy != 0.0 {
            let (xo, yo) = self.raw_h_origin(glyph, &|_, _| None).unwrap_or((0, 0));
            outline.translate(-(xo as f32), -(yo as f32));
            outline.slant(slant_xy);
            outline.translate(xo as f32, yo as f32);
        }
        let x_strength = round_to_i32((x_scale.saturating_abs() as f32) * self.x_embolden);
        let y_strength = round_to_i32((y_scale.saturating_abs() as f32) * self.y_embolden);
        if x_strength != 0 || y_strength != 0 {
            let mut x_shift = if self.embolden_in_place {
                0.0
            } else {
                (x_strength as f32) / 2.0
            };
            let mut y_shift = (y_strength as f32) / 2.0;
            if x_scale < 0 {
                x_shift = -x_shift;
            }
            if y_scale < 0 {
                y_shift = -y_shift;
            }
            outline.embolden(x_strength as f32, y_strength as f32, x_shift, y_shift);
        }
        Some(outline)
    }

    #[allow(clippy::arithmetic_side_effects)] // HarfBuzz scales draw coordinates by f32 ratios.
    fn raw_outline(&self, glyph: u32) -> Option<GlyphOutline> {
        if let Some(func) = &self.outline {
            return func(glyph);
        }
        if let Some(parent) = self.parent {
            let mut outline = parent.raw_outline(glyph)?;
            let x = if parent.scale.scale.x_scale() == 0 {
                0.0
            } else {
                (self.scale.scale.x_scale() as f32) / (parent.scale.scale.x_scale() as f32)
            };
            let y = if parent.scale.scale.y_scale() == 0 {
                0.0
            } else {
                (self.scale.scale.y_scale() as f32) / (parent.scale.scale.y_scale() as f32)
            };
            outline.scale(x, y);
            return Some(outline);
        }
        None
    }

    /// Set HarfBuzz's synthetic bold fractions and in-place setting.
    pub fn set_synthetic_bold(&mut self, x: f32, y: f32, in_place: bool) {
        self.x_embolden = x;
        self.y_embolden = y;
        self.embolden_in_place = in_place;
    }

    /// Set HarfBuzz's synthetic slant ratio.
    pub fn set_synthetic_slant(&mut self, slant: f32) {
        self.slant = slant;
    }

    fn nominal(&self, cp: u32, base: &dyn Fn(u32) -> Option<u32>) -> Option<u32> {
        if let Some(func) = &self.nominal_glyph {
            func(cp)
        } else if let Some(parent) = self.parent {
            parent.nominal(cp, base)
        } else {
            base(cp)
        }
    }

    fn variation(
        &self,
        cp: u32,
        selector: u32,
        base: &dyn Fn(u32, u32) -> Option<u32>,
    ) -> Option<u32> {
        if let Some(func) = &self.variation_glyph {
            func(cp, selector)
        } else if let Some(parent) = self.parent {
            parent.variation(cp, selector, base)
        } else {
            base(cp, selector)
        }
    }

    fn raw_h_advance(&self, glyph: u32, base: &mut dyn FnMut(Scale, u32) -> i32) -> i32 {
        if let Some(func) = &self.h_advance {
            func(glyph)
        } else if let Some(parent) = self.parent {
            let value = parent.raw_h_advance(glyph, base);
            parent_scale_distance(
                value,
                parent.scale.scale.x_scale(),
                self.scale.scale.x_scale(),
            )
        } else {
            base(self.scale, glyph)
        }
    }

    fn raw_v_advance(&self, glyph: u32, base: &mut dyn FnMut(&SubFont, u32) -> i32) -> i32 {
        if let Some(func) = &self.v_advance {
            func(glyph)
        } else if let Some(parent) = self.parent {
            let value = parent.raw_v_advance(glyph, base);
            parent_scale_distance(
                value,
                parent.scale.scale.y_scale(),
                self.scale.scale.y_scale(),
            )
        } else {
            base(self, glyph)
        }
    }

    fn raw_v_origin(
        &self,
        glyph: u32,
        base: &mut impl FnMut(&SubFont, u32) -> Option<(i32, i32)>,
    ) -> Option<(i32, i32)> {
        if let Some(func) = &self.v_origin {
            func(glyph)
        } else if let Some(parent) = self.parent {
            parent.raw_v_origin(glyph, base).map(|(x, y)| {
                (
                    parent_scale_distance(
                        x,
                        parent.scale.scale.x_scale(),
                        self.scale.scale.x_scale(),
                    ),
                    parent_scale_distance(
                        y,
                        parent.scale.scale.y_scale(),
                        self.scale.scale.y_scale(),
                    ),
                )
            })
        } else {
            base(self, glyph)
        }
    }

    /// Query a glyph's horizontal origin with parent delegation and scale conversion.
    pub fn horizontal_origin(&self, glyph: u32) -> Option<(i32, i32)> {
        self.raw_h_origin(glyph, &|_, _| Some((0, 0)))
            .map(|origin| self.synthetic_origin(origin))
    }

    fn raw_h_origin(
        &self,
        glyph: u32,
        base: &dyn Fn(Scale, u32) -> Option<(i32, i32)>,
    ) -> Option<(i32, i32)> {
        if let Some(func) = &self.h_origin {
            func(glyph)
        } else if let Some(parent) = self.parent {
            parent.raw_h_origin(glyph, base).map(|(x, y)| {
                (
                    parent_scale_distance(
                        x,
                        parent.scale.scale.x_scale(),
                        self.scale.scale.x_scale(),
                    ),
                    parent_scale_distance(
                        y,
                        parent.scale.scale.y_scale(),
                        self.scale.scale.y_scale(),
                    ),
                )
            })
        } else {
            base(self.scale, glyph)
        }
    }

    fn raw_glyph_extents(
        &self,
        glyph: u32,
        base: &mut dyn FnMut(Scale, u32) -> Option<GlyphExtents>,
    ) -> Option<GlyphExtents> {
        if let Some(func) = &self.glyph_extents {
            func(glyph)
        } else if let Some(parent) = self.parent {
            parent.raw_glyph_extents(glyph, base).map(|e| GlyphExtents {
                x_bearing: parent_scale_distance(
                    e.x_bearing,
                    parent.scale.scale.x_scale(),
                    self.scale.scale.x_scale(),
                ),
                y_bearing: parent_scale_distance(
                    e.y_bearing,
                    parent.scale.scale.y_scale(),
                    self.scale.scale.y_scale(),
                ),
                width: parent_scale_distance(
                    e.width,
                    parent.scale.scale.x_scale(),
                    self.scale.scale.x_scale(),
                ),
                height: parent_scale_distance(
                    e.height,
                    parent.scale.scale.y_scale(),
                    self.scale.scale.y_scale(),
                ),
            })
        } else {
            base(self.scale, glyph)
        }
    }

    /// Query the glyph box through this font's functions and synthetic settings.
    pub fn glyph_extents(&self, glyph: u32) -> Option<GlyphExtents> {
        self.glyph_extents_with_base(glyph, &mut |_, _| None)
    }

    fn glyph_extents_with_base(
        &self,
        glyph: u32,
        base: &mut dyn FnMut(Scale, u32) -> Option<GlyphExtents>,
    ) -> Option<GlyphExtents> {
        let raw = self.raw_glyph_extents(glyph, base);
        if self.slant == 0.0 && self.x_embolden == 0.0 && self.y_embolden == 0.0 {
            return raw.or_else(|| self.glyph_outline(glyph).map(|outline| outline.extents()));
        }
        if let Some(outline) = self.glyph_outline(glyph) {
            return Some(outline.extents());
        }
        raw.map(|extents| self.synthetic_glyph_extents(extents))
    }

    #[allow(clippy::arithmetic_side_effects)] // HarfBuzz negates the signed strength.
    fn synthetic_h_advance(&self, advance: i32) -> i32 {
        if self.embolden_in_place || self.x_embolden == 0.0 || advance == 0 {
            return advance;
        }
        let x_scale = self.scale.scale.x_scale();
        let strength = round_to_i32((x_scale.saturating_abs() as f32) * self.x_embolden);
        advance.wrapping_add(if x_scale < 0 { -strength } else { strength })
    }

    #[allow(clippy::arithmetic_side_effects)] // HarfBuzz negates the signed strength.
    fn synthetic_v_advance(&self, advance: i32) -> i32 {
        if self.embolden_in_place || self.y_embolden == 0.0 || advance == 0 {
            return advance;
        }
        let y_scale = self.scale.scale.y_scale();
        let strength = round_to_i32((y_scale.saturating_abs() as f32) * self.y_embolden);
        advance.wrapping_add(if y_scale < 0 { -strength } else { strength })
    }

    fn synthetic_ascender(&self, ascender: i32, y_scale: i32) -> i32 {
        let strength = round_to_i32(y_scale.saturating_abs() as f32 * self.y_embolden);
        ascender.wrapping_add(if y_scale < 0 {
            strength.wrapping_neg()
        } else {
            strength
        })
    }

    fn synthetic_origin(&self, (x, y): (i32, i32)) -> (i32, i32) {
        if self.embolden_in_place {
            return (x, y);
        }
        let x_scale = self.scale.scale.x_scale();
        let y_scale = self.scale.scale.y_scale();
        let x_strength = round_to_i32((x_scale.saturating_abs() as f32) * self.x_embolden);
        let y_strength = round_to_i32((y_scale.saturating_abs() as f32) * self.y_embolden);
        (
            x.wrapping_add(if x_scale < 0 {
                x_strength.wrapping_neg()
            } else {
                x_strength
            }),
            y.wrapping_add(if y_scale < 0 {
                y_strength.wrapping_neg()
            } else {
                y_strength
            }),
        )
    }

    #[allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation)] // HarfBuzz floorf/ceilf and bounded i32 coordinates.
    fn synthetic_glyph_extents(&self, mut extents: GlyphExtents) -> GlyphExtents {
        let x_scale = self.scale.scale.x_scale();
        let y_scale = self.scale.scale.y_scale();
        let slant_xy = if y_scale == 0 {
            0.0
        } else {
            self.slant * (x_scale as f32) / (y_scale as f32)
        };
        if slant_xy != 0.0 {
            let y1 = i64::from(extents.y_bearing);
            let y2 = y1 + i64::from(extents.height);
            let a = (y1 as f32) * slant_xy;
            let b = (y2 as f32) * slant_xy;
            let x1 = i64::from(extents.x_bearing) + floorf(a.min(b)) as i64;
            let x2 =
                i64::from(extents.x_bearing) + i64::from(extents.width) + ceilf(a.max(b)) as i64;
            extents.x_bearing = hb_clamp_to_i32(x1 as f64);
            extents.width = hb_clamp_to_i32((x2 - x1) as f64);
        }
        let x_strength = round_to_i32((x_scale.saturating_abs() as f32) * self.x_embolden);
        let y_strength = round_to_i32((y_scale.saturating_abs() as f32) * self.y_embolden);
        if x_strength != 0 || y_strength != 0 {
            let y_shift = if y_scale < 0 {
                y_strength.wrapping_neg()
            } else {
                y_strength
            };
            extents.y_bearing =
                hb_clamp_to_i32((i64::from(extents.y_bearing) + i64::from(y_shift)) as f64);
            extents.height =
                hb_clamp_to_i32((i64::from(extents.height) - i64::from(y_shift)) as f64);
            let x_shift = if x_scale < 0 {
                x_strength.wrapping_neg()
            } else {
                x_strength
            };
            if self.embolden_in_place {
                extents.x_bearing =
                    hb_clamp_to_i32((i64::from(extents.x_bearing) - i64::from(x_shift / 2)) as f64);
            }
            extents.width = hb_clamp_to_i32((i64::from(extents.width) + i64::from(x_shift)) as f64);
        }
        extents
    }
}

/// `hb_font_t::parent_scale_x_distance`: multiply before division and
/// truncate toward zero, except when the parent scale is zero.
#[allow(clippy::arithmetic_side_effects)] // parent != 0 and i32*i32 fits i64.
fn parent_scale_distance(value: i32, parent: i32, child: i32) -> i32 {
    if parent == 0 || parent == child {
        return value;
    }
    let scaled = i64::from(value)
        .wrapping_mul(i64::from(child))
        .wrapping_div(i64::from(parent));
    let b = scaled.to_le_bytes();
    i32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// A font with its scale and a source of glyph boxes in font units.
pub(crate) struct ShapeFont<'e, 'f, 'a, 'l, 's> {
    pub(crate) instance: Instance<'f, 'a, 'l, 's>,
    pub(crate) font: &'f sofel_font::Font<'a>,
    pub(crate) scale: Scale,
    extents: Option<&'e mut (dyn FnMut(GlyphId) -> Option<GlyphExtents> + 'e)>,
    advance_cache: Option<Box<RecycledAdvanceCache>>,
    pub(crate) varied: bool,
    subfont: Option<&'f SubFont<'f>>,
}

pub(crate) use sofel_geom::float::i32_to_f32;

/// The horizontal advance through the recycled advance cache when the
/// location varies and a cache is attached, else directly.
#[inline]
fn base_h_advance<'f, 'a, 'l, 's>(
    instance: &Instance<'f, 'a, 'l, 's>,
    cache: &mut Option<Box<RecycledAdvanceCache>>,
    varied: bool,
    scale: Scale,
    glyph: u32,
) -> i32 {
    let advance = if !varied {
        instance.advance(GlyphId(glyph))
    } else if let Some(c) = cache.as_deref_mut() {
        c.advance(instance, glyph)
    } else {
        instance.advance(GlyphId(glyph))
    };
    scale.scale.em_scale_x(advance.cast_signed())
}

/// HarfBuzz's `roundf` (`floor ((double) v + .5)`) cast to
/// `hb_position_t`, clamped.
pub(crate) fn round_to_i32(v: f32) -> i32 {
    sofel_geom::float::hb_clamp_to_i32(sofel_geom::float::hb_roundf32(v))
}

impl<'e, 'f, 'a, 'l, 's> ShapeFont<'e, 'f, 'a, 'l, 's> {
    #[inline]
    pub(crate) fn has_subfont(&self) -> bool {
        self.subfont.is_some()
    }

    pub(crate) fn kern_subfont(&self) -> Option<&SubFont<'f>> {
        self.subfont.filter(|s| s.has_h_kerning())
    }

    #[inline(always)]
    pub(crate) fn new(
        instance: Instance<'f, 'a, 'l, 's>,
        scale: Scale,
        extents: Option<&'e mut (dyn FnMut(GlyphId) -> Option<GlyphExtents> + 'e)>,
        subfont: Option<&'f SubFont<'f>>,
        mut advance_cache: Option<Box<RecycledAdvanceCache>>,
    ) -> ShapeFont<'e, 'f, 'a, 'l, 's> {
        let font = instance.font();
        let varied = instance.location().hb_nonzero();
        if varied && let Some(c) = advance_cache.as_deref_mut() {
            c.bind(&instance);
        }
        ShapeFont {
            instance,
            font,
            scale,
            extents,
            advance_cache,
            varied,
            subfont,
        }
    }

    #[inline(always)]
    pub(crate) fn take_advance_cache(&mut self) -> Option<Box<RecycledAdvanceCache>> {
        self.advance_cache.take()
    }

    #[inline]
    fn has_fast_vertical_metrics(&self) -> bool {
        self.subfont.is_none() && self.font.has_direct_vertical_origins()
    }

    pub(crate) fn ensure_advance_cache(&mut self, len: usize, shape_count: u32, horizontal: bool) {
        let need_v = !horizontal && self.has_fast_vertical_metrics();
        if !self.varied && !need_v {
            return;
        }
        if self.advance_cache.is_none() && (len >= 16 || shape_count > 0) {
            let mut cache = Box::new(RecycledAdvanceCache::new());
            if self.varied {
                cache.bind(&self.instance);
            }
            if need_v {
                cache.ensure_vertical(
                    &self.instance,
                    self.scale.scale.x_scale(),
                    self.scale.scale.y_scale(),
                );
            }
            self.advance_cache = Some(cache);
        } else if need_v && let Some(cache) = self.advance_cache.as_deref_mut() {
            cache.ensure_vertical(
                &self.instance,
                self.scale.scale.x_scale(),
                self.scale.scale.y_scale(),
            );
        }
    }

    /// `x_scale`.
    pub(crate) fn x_scale(&self) -> i32 {
        self.scale.scale.x_scale()
    }
    /// `y_scale`.
    pub(crate) fn y_scale(&self) -> i32 {
        self.scale.scale.y_scale()
    }

    /// `get_nominal_glyph`: glyph ids not below the glyph count
    /// included, as HarfBuzz's `ot` font functions give them.
    #[inline]
    pub(crate) fn nominal_glyph(&self, c: u32) -> Option<u32> {
        self.subfont.map_or_else(
            || self.font.nominal_glyph_raw(c).map(|g| g.0),
            |subfont| subfont.nominal(c, &|cp| self.font.nominal_glyph_raw(cp).map(|g| g.0)),
        )
    }
    /// `has_glyph`.
    #[inline]
    pub(crate) fn has_glyph(&self, c: u32) -> bool {
        self.nominal_glyph(c).is_some()
    }
    /// `get_variation_glyph`, as [`Self::nominal_glyph`].
    pub(crate) fn variation_glyph(&self, c: u32, selector: u32) -> Option<u32> {
        self.subfont.map_or_else(
            || self.font.variation_glyph_raw(c, selector).map(|g| g.0),
            |subfont| {
                subfont.variation(c, selector, &|cp, vs| {
                    self.font.variation_glyph_raw(cp, vs).map(|g| g.0)
                })
            },
        )
    }
    /// `get_glyph_h_advance`.
    #[inline]
    pub(crate) fn h_advance(&mut self, glyph: u32) -> i32 {
        let Some(font) = self.subfont else {
            return self.base_h_advance(self.scale, glyph);
        };
        let raw = font.raw_h_advance(glyph, &mut |s, g| self.base_h_advance(s, g));
        font.synthetic_h_advance(raw)
    }

    #[inline]
    fn base_h_advance(&mut self, scale: Scale, glyph: u32) -> i32 {
        base_h_advance(
            &self.instance,
            &mut self.advance_cache,
            self.varied,
            scale,
            glyph,
        )
    }

    /// Sets the advances of `pos` to those of `glyphs`.
    pub(crate) fn h_advances(&mut self, glyphs: &[u32], pos: &mut [Pos]) {
        if self.subfont.is_some() || self.varied {
            for (&glyph, p) in glyphs.iter().zip(pos) {
                p.x_advance = self.h_advance(glyph);
            }
            return;
        }
        let scale = self.scale.scale;
        let mut pos = pos.iter_mut();
        self.instance.advances(glyphs.iter().copied(), |advance| {
            if let Some(p) = pos.next() {
                p.x_advance = scale.em_scale_x(advance.cast_signed());
            }
        });
    }

    /// Zeroes `pos` while setting horizontal advances for `glyphs`, skipping `hmtx`
    /// lookups for `GDEF` mark glyphs whose advances will be zeroed without adjustment.
    pub(crate) fn h_advances_zeroed_skip_marks(
        &mut self,
        glyphs: &[u32],
        glyph_props: &[u16],
        pos: &mut [Pos],
    ) {
        if glyphs.len() != pos.len() || glyph_props.len() < pos.len() {
            pos.fill(Pos::default());
        }
        if self.subfont.is_some() || self.varied {
            for ((&glyph, &gp), p) in glyphs.iter().zip(glyph_props).zip(pos) {
                *p = if gp & crate::buffer::gprops::MARK != 0 {
                    Pos::default()
                } else {
                    Pos {
                        x_advance: self.h_advance(glyph),
                        ..Pos::default()
                    }
                };
            }
            return;
        }
        let scale = self.scale.scale;
        let mut pos_iter = pos.iter_mut().zip(glyph_props.iter());
        self.instance.advances(
            glyphs
                .iter()
                .zip(glyph_props.iter())
                .filter_map(|(&g, &gp)| (gp & crate::buffer::gprops::MARK == 0).then_some(g)),
            |advance| {
                for (p, &gp) in &mut pos_iter {
                    if gp & crate::buffer::gprops::MARK != 0 {
                        *p = Pos::default();
                    } else {
                        *p = Pos {
                            x_advance: scale.em_scale_x(advance.cast_signed()),
                            ..Pos::default()
                        };
                        break;
                    }
                }
            },
        );
        for (p, _) in pos_iter {
            *p = Pos::default();
        }
    }

    /// Zeroes `pos` while setting horizontal advances for `glyphs`.
    pub(crate) fn h_advances_zeroed(&mut self, glyphs: &[u32], pos: &mut [Pos]) {
        if glyphs.len() != pos.len() {
            pos.fill(Pos::default());
        }
        if self.subfont.is_some() || self.varied {
            for (&glyph, p) in glyphs.iter().zip(pos) {
                *p = Pos {
                    x_advance: self.h_advance(glyph),
                    ..Pos::default()
                };
            }
            return;
        }
        let scale = self.scale.scale;
        let mut pos = pos.iter_mut();
        self.instance.advances(glyphs.iter().copied(), |advance| {
            if let Some(p) = pos.next() {
                *p = Pos {
                    x_advance: scale.em_scale_x(advance.cast_signed()),
                    ..Pos::default()
                };
            }
        });
    }

    /// `get_glyph_v_advance`.
    pub(crate) fn v_advance(&mut self, glyph: u32) -> i32 {
        let instance = self.instance;
        let has_vertical_metrics = self.font.has_vertical_metrics();
        let varied = self.varied;
        let advance_cache = &mut self.advance_cache;
        let mut base = |scale: Scale, glyph: u32| {
            if !varied {
                instance.scaled_v_advance(&scale.scale, GlyphId(glyph))
            } else if let Some(c) = advance_cache.as_deref_mut() {
                instance.scaled_v_advance_with_scratch(&scale.scale, GlyphId(glyph), &mut c.scratch)
            } else {
                let mut tmp = GlyphScratch::default();
                instance.scaled_v_advance_with_scratch(&scale.scale, GlyphId(glyph), &mut tmp)
            }
        };
        let Some(subfont) = self.subfont else {
            return base(self.scale, glyph);
        };
        let advance = subfont.raw_v_advance(glyph, &mut |owner, glyph| {
            let advance = base(owner.scale, glyph);
            if has_vertical_metrics {
                advance
            } else {
                // Without vmtx, OT uses the owning font's synthetic
                // horizontal ascender when calculating the raw advance.
                advance.wrapping_sub(owner.synthetic_ascender(0, owner.scale.scale.y_scale()))
            }
        });
        subfont.synthetic_v_advance(advance)
    }

    /// Sets the vertical advances of `pos` to those of `glyphs`.
    pub(crate) fn v_advances(&mut self, glyphs: &[u32], pos: &mut [Pos]) {
        let scale = self.scale.scale;
        if self.subfont.is_none()
            && self.font.has_vertical_metrics()
            && let Some(c) = self.advance_cache.as_deref_mut()
            && let Some(vc) = c.vertical.as_mut()
        {
            let varied = self.varied;
            let instance = self.instance;
            let scratch = &mut c.scratch;
            for (&glyph, p) in glyphs.iter().zip(pos) {
                let adv = match vc.v_advance(glyph) {
                    Some(a) => a,
                    None => {
                        let a = if varied {
                            instance.scaled_v_advance_with_scratch(&scale, GlyphId(glyph), scratch)
                        } else {
                            instance.scaled_v_advance(&scale, GlyphId(glyph))
                        };
                        vc.put_v_advance(glyph, a);
                        a
                    }
                };
                p.y_advance = adv;
            }
            return;
        }
        if self.subfont.is_some() || self.varied {
            for (&glyph, p) in glyphs.iter().zip(pos) {
                p.y_advance = self.v_advance(glyph);
            }
            return;
        }
        if !self.font.has_vertical_metrics() {
            let extents = self.instance.scaled_h_extents(&scale);
            let adv = extents.descender.wrapping_sub(extents.ascender);
            for p in pos {
                p.y_advance = adv;
            }
            return;
        }
        for (&glyph, p) in glyphs.iter().zip(pos) {
            p.y_advance = self.instance.scaled_v_advance(&scale, GlyphId(glyph));
        }
    }

    /// Sets vertical advances and subtracts vertical glyph origins in one pass
    /// when `VORG` or `vmtx` + `glyf` supplies them directly without `extents`.
    pub(crate) fn v_advances_and_origins(&mut self, glyphs: &[u32], pos: &mut [Pos]) -> bool {
        if !self.has_fast_vertical_metrics() || !self.font.has_vertical_metrics() {
            return false;
        }
        let scale = self.scale.scale;
        let font = self.font;
        let varied = self.varied;
        let instance = self.instance;
        if let Some(c) = self.advance_cache.as_deref_mut()
            && let Some(vc) = c.vertical.as_mut()
        {
            let scratch = &mut c.scratch;
            for (&glyph, p) in glyphs.iter().zip(pos) {
                let (adv, (ox, oy)) = match vc.v_metrics(glyph) {
                    Some(m) => m,
                    None => {
                        let adv = match vc.v_advance(glyph) {
                            Some(a) => a,
                            None => {
                                let a = if varied {
                                    instance.scaled_v_advance_with_scratch(
                                        &scale,
                                        GlyphId(glyph),
                                        scratch,
                                    )
                                } else {
                                    instance.scaled_v_advance(&scale, GlyphId(glyph))
                                };
                                vc.put_v_advance(glyph, a);
                                a
                            }
                        };
                        let o = match vc.v_origin(glyph) {
                            Some(o) => o,
                            None => {
                                let o = if !varied {
                                    scale.v_origin_scaled(font, GlyphId(glyph), |_| None)
                                } else {
                                    instance.scaled_v_origin_with_scratch(
                                        &scale,
                                        GlyphId(glyph),
                                        |_| None,
                                        scratch,
                                    )
                                };
                                vc.put_v_origin(glyph, o.0, o.1);
                                o
                            }
                        };
                        (adv, o)
                    }
                };
                p.y_advance = adv;
                p.x_offset = p.x_offset.wrapping_sub(ox);
                p.y_offset = p.y_offset.wrapping_sub(oy);
            }
            return true;
        }
        if varied {
            return false;
        }
        for (&glyph, p) in glyphs.iter().zip(pos) {
            let adv = instance.scaled_v_advance(&scale, GlyphId(glyph));
            let (ox, oy) = scale.v_origin_scaled(font, GlyphId(glyph), |_| None);
            p.y_advance = adv;
            p.x_offset = p.x_offset.wrapping_sub(ox);
            p.y_offset = p.y_offset.wrapping_sub(oy);
        }
        true
    }

    /// Subtracts cached vertical glyph origins when `VORG` or `vmtx` + `glyf`
    /// supplies them directly without calling `extents`.
    pub(crate) fn v_origins(&mut self, glyphs: &[u32], pos: &mut [Pos]) -> bool {
        if !self.has_fast_vertical_metrics() {
            return false;
        }
        let Some(c) = self.advance_cache.as_deref_mut() else {
            return false;
        };
        let Some(vc) = c.vertical.as_mut() else {
            return false;
        };
        let scale = self.scale.scale;
        let font = self.font;
        let varied = self.varied;
        let instance = self.instance;
        let scratch = &mut c.scratch;
        for (&glyph, p) in glyphs.iter().zip(pos) {
            let (ox, oy) = match vc.v_origin(glyph) {
                Some(o) => o,
                None => {
                    let o = if !varied {
                        scale.v_origin_scaled(font, GlyphId(glyph), |_| None)
                    } else {
                        instance.scaled_v_origin_with_scratch(
                            &scale,
                            GlyphId(glyph),
                            |_| None,
                            scratch,
                        )
                    };
                    vc.put_v_origin(glyph, o.0, o.1);
                    o
                }
            };
            p.x_offset = p.x_offset.wrapping_sub(ox);
            p.y_offset = p.y_offset.wrapping_sub(oy);
        }
        true
    }

    pub(crate) fn has_h_origin(&self) -> bool {
        core::iter::successors(self.subfont, |font| font.parent).any(|font| font.h_origin.is_some())
    }

    fn lookup_origin(
        &mut self,
        glyph: u32,
        horizontal: bool,
        h_extents: Option<sofel_font::FontExtents>,
        tmp_scratch: &mut Option<GlyphScratch>,
    ) -> Option<(i32, i32)> {
        if horizontal {
            self.subfont
                .map_or(Some((0, 0)), |font| font.horizontal_origin(glyph))
        } else {
            self.lookup_v_origin(glyph, h_extents, tmp_scratch)
        }
    }

    /// HarfBuzz retries the whole batch in the other direction when any
    /// callback fails. The fallback shaper passes one glyph at a time.
    pub(crate) fn origins(
        &mut self,
        glyphs: impl Iterator<Item = u32> + Clone,
        horizontal: bool,
        output: &mut [(i32, i32)],
    ) {
        let mut tmp_scratch = None;
        let mut lookup = |direction: bool| {
            let h_extents = (!direction
                && self.subfont.is_none()
                && !self.font.has_vertical_metrics()
                && !self.font.has_direct_vertical_origins())
            .then(|| self.instance.scaled_h_extents(&self.scale.scale));
            let mut found = true;
            for (glyph, origin) in glyphs.clone().zip(output.iter_mut()) {
                if let Some(value) =
                    self.lookup_origin(glyph, direction, h_extents, &mut tmp_scratch)
                {
                    *origin = value;
                } else {
                    found = false;
                }
            }
            found
        };
        if lookup(horizontal) {
            return;
        }
        if !lookup(!horizontal) {
            output.fill((0, 0));
            return;
        }
        let mut ascender = self.instance.scaled_h_extents(&self.scale.scale).ascender;
        if let Some(font) = self.subfont {
            ascender = font.synthetic_ascender(ascender, self.scale.scale.y_scale());
        }
        for (glyph, (x, y)) in glyphs.zip(output) {
            let dx = self.h_advance(glyph) / 2;
            let adjust = if horizontal {
                i32::wrapping_sub
            } else {
                i32::wrapping_add
            };
            *x = adjust(*x, dx);
            *y = adjust(*y, ascender);
        }
    }

    fn lookup_v_origin(
        &mut self,
        glyph: u32,
        h_extents: Option<sofel_font::FontExtents>,
        tmp_scratch: &mut Option<GlyphScratch>,
    ) -> Option<(i32, i32)> {
        let instance = self.instance;
        let font = self.font;
        let shape_scale = self.scale;
        let mut extents = self.extents.as_deref_mut();
        let varied = self.varied;
        let advance_cache = &mut self.advance_cache;
        let mut base = |owner: Option<&SubFont>, glyph: u32| {
            let scale = owner.map_or(shape_scale, SubFont::scale);
            let mut get_ext = |g: GlyphId| {
                let raw = match extents.as_deref_mut() {
                    Some(f) => f(g),
                    None => instance.glyf_extents(g),
                };
                raw.map(|e| scale.scale.scale_glyph_extents(e))
            };
            if owner.is_none()
                && let Some(h) = h_extents
            {
                let x = if !varied {
                    scale.scale.h_advance(font, GlyphId(glyph)) / 2
                } else {
                    let adv = if let Some(c) = advance_cache.as_deref_mut() {
                        instance.advance_with_scratch(GlyphId(glyph), &mut c.scratch)
                    } else {
                        let scratch = tmp_scratch.get_or_insert_with(GlyphScratch::default);
                        instance.advance_with_scratch(GlyphId(glyph), scratch)
                    };
                    #[allow(clippy::cast_possible_wrap)]
                    let adv_i32 = adv as i32;
                    scale.scale.em_scale_x(adv_i32) / 2
                };
                let advance = i64::from(h.ascender).saturating_sub(i64::from(h.descender));
                let y = get_ext(GlyphId(glyph)).map_or(h.ascender, |bounds| {
                    let value = i64::from(bounds.y_bearing)
                        .saturating_add(advance.saturating_add(i64::from(bounds.height)) >> 1);
                    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)))
                        .unwrap_or(0)
                });
                return Some((x, y));
            }
            let (mut x, mut y) = if !varied {
                instance.scaled_v_origin(&scale.scale, GlyphId(glyph), &mut get_ext)
            } else if let Some(c) = advance_cache.as_deref_mut() {
                instance.scaled_v_origin_with_scratch(
                    &scale.scale,
                    GlyphId(glyph),
                    &mut get_ext,
                    &mut c.scratch,
                )
            } else {
                let scratch = tmp_scratch.get_or_insert_with(GlyphScratch::default);
                instance.scaled_v_origin_with_scratch(
                    &scale.scale,
                    GlyphId(glyph),
                    &mut get_ext,
                    scratch,
                )
            };
            if let Some(subfont) = owner {
                // HarfBuzz's OpenType vertical origin asks the font for
                // synthetic horizontal advances before halving them.
                x = subfont.synthetic_h_advance(subfont.raw_h_advance(glyph, &mut |s, g| {
                    base_h_advance(&instance, advance_cache, varied, s, g)
                })) / 2;
                if !font.has_vertical_metrics() {
                    let mut font_extents = instance.scaled_h_extents(&scale.scale);
                    font_extents.ascender =
                        subfont.synthetic_ascender(font_extents.ascender, scale.scale.y_scale());
                    let advance = i64::from(font_extents.ascender)
                        .saturating_sub(i64::from(font_extents.descender));
                    let glyph_extents = subfont.glyph_extents_with_base(glyph, &mut |s, g| {
                        let raw = match extents.as_deref_mut() {
                            Some(f) => f(GlyphId(g)),
                            None => instance.glyf_extents(GlyphId(g)),
                        };
                        raw.map(|value| s.scale.scale_glyph_extents(value))
                    });
                    y = glyph_extents.map_or(font_extents.ascender, |value| {
                        let result = i64::from(value.y_bearing)
                            .saturating_add(advance.saturating_add(i64::from(value.height)) >> 1);
                        i32::try_from(result.clamp(i64::from(i32::MIN), i64::from(i32::MAX)))
                            .unwrap_or(0)
                    });
                }
            }
            Some((x, y))
        };
        let Some(subfont) = self.subfont else {
            return base(None, glyph);
        };
        subfont
            .raw_v_origin(glyph, &mut |owner, g| base(Some(owner), g))
            .map(|origin| subfont.synthetic_origin(origin))
    }
    /// `get_glyph_extents`, scaled.
    pub(crate) fn glyph_extents(&mut self, glyph: u32) -> Option<GlyphExtents> {
        let instance = self.instance;
        let scale = self.scale;
        let extents = &mut self.extents;
        let mut base = |scale: Scale, glyph: u32| {
            let raw = match extents.as_deref_mut() {
                Some(f) => f(GlyphId(glyph)),
                None => instance.glyf_extents(GlyphId(glyph)),
            };
            raw.map(|e| scale.scale.scale_glyph_extents(e))
        };
        match self.subfont {
            Some(subfont) => subfont.glyph_extents_with_base(glyph, &mut base),
            None => base(scale, glyph),
        }
    }
    pub(crate) fn x_device_delta(&self, device: Option<&Device<'_>>) -> i32 {
        self.instance
            .layout_queries(self.scale.scale, self.scale.x_ppem, self.scale.y_ppem)
            .x_device_delta(device)
    }

    pub(crate) fn y_device_delta(&self, device: Option<&Device<'_>>) -> i32 {
        self.instance
            .layout_queries(self.scale.scale, self.scale.x_ppem, self.scale.y_ppem)
            .y_device_delta(device)
    }

    pub(crate) fn x_device_fdelta(&self, device: Option<&Device<'_>>) -> f32 {
        self.instance
            .layout_queries(self.scale.scale, self.scale.x_ppem, self.scale.y_ppem)
            .x_device_fdelta(device)
    }

    pub(crate) fn y_device_fdelta(&self, device: Option<&Device<'_>>) -> f32 {
        self.instance
            .layout_queries(self.scale.scale, self.scale.x_ppem, self.scale.y_ppem)
            .y_device_fdelta(device)
    }

    /// `em_scale_x`.
    pub(crate) fn em_scale_x(&self, v: i16) -> i32 {
        self.scale.scale.em_scale_x(i32::from(v))
    }
    /// `em_scale_y`.
    pub(crate) fn em_scale_y(&self, v: i16) -> i32 {
        self.scale.scale.em_scale_y(i32::from(v))
    }
    /// `em_fscale_x` and `em_fscale_y`.
    #[inline]
    pub(crate) fn em_fscale_xy(&self, x: i16, y: i16) -> (f32, f32) {
        let upem = f32::from(self.font.hb_units_per_em());
        (
            f32::from(x) * (i32_to_f32(self.scale.scale.x_scale()) / upem),
            f32::from(y) * (i32_to_f32(self.scale.scale.y_scale()) / upem),
        )
    }
}
