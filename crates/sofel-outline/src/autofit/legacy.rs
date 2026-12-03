//! The face queries of the automatic hinter for root ADR 0100's common
//! faces that are not sfnt: Type 1, CID-keyed Type 1, Type 42, PFR and bare
//! CFF (sofel ADR 0064). Each query is what the format's FreeType driver
//! gives the automatic hinter: the Unicode charmap, `FT_Load_Glyph` with
//! `FT_LOAD_NO_SCALE` and the slot's unscaled advance, `units_per_EM`, and
//! the italic and fixed-width flags.

use alloc::vec::Vec;

use sofel_font::Face;
use sofel_font::read::GlyphId;
use sofel_geom::{Command, FnPen, Point};

use crate::{CBox, OutlineError, OutlineInfo, Outlines, Scale, Scratch, TAG_CUBIC, TAG_ON};

/// Whether the face is one this module serves: scalable and not an sfnt.
/// FreeType's `FT_Load_Glyph` calls the automatic hinter only for
/// scalable faces, so a PFR without outlines is left out.
pub(super) fn serves(face: Face<'_>) -> bool {
    match face {
        Face::BareCff(_) | Face::Type1(_) | Face::Cid(_) | Face::Type42(_) => true,
        Face::Pfr(pfr) => pfr.inner().has_outlines(),
        Face::Sfnt(_) | Face::Bitmap(_) => false,
    }
}

/// The face's `units_per_EM`.
pub(super) fn units_per_em(face: Face<'_>) -> i64 {
    match face {
        // `cffface->units_per_EM` is an `FT_UShort`.
        Face::BareCff(cff) => {
            i64::try_from(cff.cff().top_matrix().units_per_em & 0xFFFF).unwrap_or(0)
        }
        Face::Type1(type1) => i64::from(type1.units_per_em()),
        Face::Cid(cid) => i64::from(cid.units_per_em()),
        Face::Type42(type42) => i64::from(type42.units_per_em()),
        Face::Pfr(pfr) => i64::from(pfr.units_per_em()),
        Face::Sfnt(font) => i64::from(font.units_per_em()),
        Face::Bitmap(_) => 0,
    }
}

/// `FT_STYLE_FLAG_ITALIC` as each driver sets it: a non-zero
/// `ItalicAngle` (`t1objs.c`, `cidobjs.c`, `t42objs.c`, `cffobjs.c`); the
/// PFR driver never sets it.
pub(super) fn italic(face: Face<'_>) -> bool {
    match face {
        Face::BareCff(cff) => cff.cff().top_dict().italic_angle != 0,
        Face::Type1(type1) => type1.is_italic(),
        Face::Cid(cid) => cid.is_italic(),
        Face::Type42(type42) => type42.is_italic(),
        Face::Pfr(_) | Face::Sfnt(_) | Face::Bitmap(_) => false,
    }
}

/// `FT_FACE_FLAG_FIXED_WIDTH` as each driver sets it: `isFixedPitch`, or a
/// PFR physical font that is not proportional (`pfrobjs.c`).
pub(super) fn fixed_width(face: Face<'_>) -> bool {
    match face {
        Face::BareCff(cff) => cff.cff().top_dict().is_fixed_pitch != 0,
        Face::Type1(type1) => type1.is_fixed_pitch(),
        Face::Cid(cid) => cid.is_fixed_pitch(),
        Face::Type42(type42) => type42.is_fixed_pitch(),
        Face::Pfr(pfr) => pfr.is_fixed_width(),
        Face::Sfnt(_) | Face::Bitmap(_) => false,
    }
}

/// The (code point, glyph) pairs of the Unicode charmap, or `None` when
/// `FT_Select_Charmap(face, FT_ENCODING_UNICODE)` fails. The PostScript
/// drivers make the Unicode charmap from glyph names and make none when no
/// name has a Unicode value (`ps_unicodes_init`); the CID driver has no
/// charmap; the PFR driver always makes its Unicode charmap.
pub(super) fn unicode_mappings(face: Face<'_>) -> Option<Vec<(u32, GlyphId)>> {
    let mappings = match face {
        Face::Pfr(pfr) => return Some(pfr.unicode_mappings()),
        Face::BareCff(cff) => cff.unicode_mappings(),
        Face::Type1(type1) => type1
            .unicode_mappings()
            .into_iter()
            .filter_map(|(codepoint, glyph)| Some((codepoint, GlyphId(u32::try_from(glyph).ok()?))))
            .collect(),
        Face::Type42(type42) => type42.unicode_mappings(),
        Face::Cid(_) | Face::Sfnt(_) | Face::Bitmap(_) => Vec::new(),
    };
    (!mappings.is_empty()).then_some(mappings)
}

/// Whether the face has a Unicode charmap.
pub(super) fn has_unicode(face: Face<'_>) -> bool {
    match face {
        Face::Pfr(_) => true,
        Face::Cid(_) => false,
        _ => unicode_mappings(face).is_some(),
    }
}

/// `FT_Get_Char_Index` on the Unicode charmap, before the glyph count.
pub(super) fn char_index(face: Face<'_>, codepoint: u32) -> Option<GlyphId> {
    face.nominal_glyph(codepoint)
}

/// `FT_Load_Glyph` with `FT_LOAD_NO_SCALE` into `scratch`: the outline in
/// font units as the format's driver builds it.
pub(super) fn load_unscaled(
    face: Face<'_>,
    glyph: GlyphId,
    scratch: &mut Scratch,
) -> Result<OutlineInfo, OutlineError> {
    let index = || usize::try_from(glyph.0).map_err(|_| OutlineError::InvalidGlyphIndex);
    let mut commands = Vec::new();
    match face {
        Face::BareCff(cff) => {
            return crate::load_bare_cff(cff.cff(), glyph, Scale::Unscaled, scratch);
        }
        Face::Type42(type42) => {
            let embedded = type42
                .embedded_glyph(glyph)
                .ok_or(OutlineError::InvalidGlyphIndex)?;
            let inner = type42.inner_font();
            return Outlines::new(inner.default_instance()).load(
                embedded,
                Scale::Unscaled,
                scratch,
            );
        }
        Face::Type1(type1) => {
            crate::draw_type1(
                type1,
                index()?,
                Scale::Unscaled,
                &mut FnPen(|command| commands.push(command)),
            )?;
        }
        Face::Cid(cid) => {
            crate::draw_cid(
                cid,
                index()?,
                Scale::Unscaled,
                &mut FnPen(|command| commands.push(command)),
            )?;
        }
        Face::Pfr(pfr) => {
            crate::draw_pfr(pfr, glyph, &mut FnPen(|command| commands.push(command)))
                .map_err(|_| OutlineError::InvalidOutline)?;
        }
        Face::Sfnt(_) | Face::Bitmap(_) => return Err(OutlineError::AutoHintUnsupported),
    }
    let cbox = scratch.load_commands(&commands);
    Ok(OutlineInfo {
        overlap: false,
        cbox,
    })
}

/// The slot's unscaled horizontal advance after `FT_Load_Glyph` with
/// `FT_LOAD_NO_SCALE`; zero when the format has none for the glyph.
pub(super) fn unscaled_advance(face: Face<'_>, glyph: GlyphId) -> i64 {
    let index = usize::try_from(glyph.0).ok();
    match face {
        Face::BareCff(cff) => cff.h_advance(glyph).map_or(0, i64::from),
        Face::Type1(type1) => index
            .and_then(|index| type1.glyph_metrics(index))
            .map_or(0, |metrics| i64::from(metrics.advance_x)),
        Face::Cid(cid) => index
            .and_then(|index| cid.glyph_metrics(index))
            .map_or(0, |metrics| i64::from(metrics.advance_x)),
        Face::Type42(type42) => type42.embedded_glyph(glyph).map_or(0, |embedded| {
            let inner = type42.inner_font();
            super::unscaled_advance(&Outlines::new(inner.default_instance()), embedded)
        }),
        Face::Pfr(pfr) => pfr.advance(glyph).map_or(0, i64::from),
        Face::Sfnt(_) | Face::Bitmap(_) => 0,
    }
}

impl Scratch {
    /// Replaces the outline with the points, tags and contour ends that
    /// FreeType's PostScript and PFR builders make for a pen's commands:
    /// each segment adds its points, and a contour's last point is dropped
    /// when it repeats the first (`t1_builder_close_contour`), so the
    /// segment that closes a contour back to its first point adds none.
    /// Returns the control box of the points. The C ABI loads Type 1 and
    /// CID-keyed Type 1 native outlines into its work area with it (sofel
    /// ADR 0110).
    pub fn load_commands(&mut self, commands: &[Command]) -> CBox {
        self.clear();
        let mut start = 0;
        let push = |scratch: &mut Scratch, point: Point, tag: u8| {
            scratch.points.push(point);
            scratch.tags.push(tag);
        };
        for &command in commands {
            match command {
                Command::MoveTo(point) => {
                    start = self.points.len();
                    push(self, point, TAG_ON);
                }
                Command::LineTo(point) => push(self, point, TAG_ON),
                Command::QuadTo(control, point) => {
                    push(self, control, 0);
                    push(self, point, TAG_ON);
                }
                Command::CubicTo(first, second, point) => {
                    push(self, first, TAG_CUBIC);
                    push(self, second, TAG_CUBIC);
                    push(self, point, TAG_ON);
                }
                Command::Close => {
                    if self.points.len() > start.saturating_add(1)
                        && self.points.last() == self.points.get(start)
                    {
                        self.points.pop();
                        self.tags.pop();
                    }
                    if let Some(end) = self.points.len().checked_sub(1)
                        && end >= start
                    {
                        self.ends.push(end);
                    }
                }
            }
        }
        crate::control_box(&self.points)
    }
}
