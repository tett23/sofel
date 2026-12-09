//! FreeType's glyph slot metrics without hinting or scaling, the
//! charmaps of a face (sofel ADR 0103), and the lookups in a charmap
//! (sofel ADR 0104).
//!
//! Ported from FreeType 2.15.0 (commit
//! 37515cf56ba3349656049edbed89ffc6f6466f2d): `src/truetype/ttgload.c`
//! (`compute_glyph_metrics` and the VARC branch of `TT_Load_Glyph`),
//! `src/cff/cffgload.c` (`cff_slot_load`), `src/sfnt/ttcmap.c`
//! (`tt_face_build_cmaps`, `tt_face_build_dmaps` and the functions that
//! find a DMAP subtable), `src/sfnt/sfobjs.c` (`sfnt_find_encoding` and
//! the charmaps of `sfnt_load_face`), `src/cff/cffobjs.c` (the charmaps
//! of `cff_face_init`), `src/cff/cffcmap.c` (`cff_cmap_encoding_char_index`
//! and `cff_cmap_encoding_char_next`), `src/base/ftobjs.c`
//! (`FT_Set_Charmap`, `FT_Get_Char_Index`, `FT_Get_Next_Char`) and
//! `src/psnames/psmodule.c` (`ps_unicode_value`, `ps_unicodes_init`,
//! `ps_unicodes_char_index`, `ps_unicodes_char_next`). Copyright (C) 1996-2026 by David Turner, Robert
//! Wilhelm, and Werner Lemberg. Used under the FreeType License (FTL); see
//! THIRD_PARTY_NOTICES.md.

use alloc::vec::Vec;

use sofel_read::cff::ft;
use sofel_read::{GlyphId, Severity, Tag, be, cmap, hhea, hmtx};

use crate::var::Instance;
use crate::{CffMatrix, Font};
use sofel_read::cff::Version;

/// FreeType's `FT_Glyph_Metrics` after `FT_Load_Glyph` with
/// `FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING`, in font units.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FtGlyphMetrics {
    /// `width`: the width of the outline's control box.
    pub width: i32,
    /// `height`: the height of the outline's control box.
    pub height: i32,
    /// `horiBearingX`: the left of the control box.
    pub hori_bearing_x: i32,
    /// `horiBearingY`: the top of the control box.
    pub hori_bearing_y: i32,
    /// `horiAdvance`.
    pub hori_advance: i32,
    /// `vertBearingX`.
    pub vert_bearing_x: i32,
    /// `vertBearingY`.
    pub vert_bearing_y: i32,
    /// `vertAdvance`.
    pub vert_advance: i32,
}

impl FtGlyphMetrics {
    /// The values in the order of the fields: `width`, `height`,
    /// `hori_bearing_x`, `hori_bearing_y`, `hori_advance`,
    /// `vert_bearing_x`, `vert_bearing_y`, `vert_advance`.
    pub fn to_array(&self) -> [i32; 8] {
        [
            self.width,
            self.height,
            self.hori_bearing_x,
            self.hori_bearing_y,
            self.hori_advance,
            self.vert_bearing_x,
            self.vert_bearing_y,
            self.vert_advance,
        ]
    }
}

/// How FreeType loaded the outline whose control box is given to
/// [`Instance::ft_glyph_metrics`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FtGlyphOutline {
    /// A `glyf` (or `GLYF`) glyph, by the TrueType driver.
    Glyf,
    /// A glyph of the `VARC` table, by the driver of the font (the CFF
    /// driver for an `OTTO` font, else the TrueType driver).
    Varc,
    /// A CFF or CFF2 charstring, by the CFF driver.
    Cff {
        /// The charstring's width in 16.16: `defaultWidthX`, or the
        /// width operand plus `nominalWidthX`.
        width: i32,
        /// The matrix of the glyph's subfont.
        matrix: CffMatrix,
        /// `glyph->x_scale` and `glyph->y_scale` of `cff_slot_load`:
        /// 0x10000, or the ratio of the Top DICT's units per em to the
        /// subfont's when they differ.
        scale: (i64, i64),
    },
}

/// `(FT_Short) v`.
fn short(v: i32) -> i16 {
    let b = v.to_le_bytes();
    i16::from_le_bytes([b[0], b[1]])
}

/// `(FT_UShort) v`.
fn ushort(v: i32) -> u16 {
    let b = v.to_le_bytes();
    u16::from_le_bytes([b[0], b[1]])
}

fn mul_fix(a: i32, b: i64) -> i32 {
    ft::to_i32(ft::mul_fix(i64::from(a), b))
}

impl Instance<'_, '_, '_, '_> {
    /// FreeType's glyph slot metrics after `FT_Load_Glyph(face, glyph,
    /// FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING)` on a face at this location
    /// opened with the CFF driver's `random-seed` property 0, given the control box `cbox`
    /// (`x_min`, `y_min`, `x_max`, `y_max`) of the outline FreeType loaded
    /// as `outline` says (sofel ADR 0103). `sofel_outline` loads the
    /// outline and calls this. `None` when the glyph id is not below the
    /// glyph count, or the phantom points of a `glyf` glyph cannot be
    /// read.
    pub fn ft_glyph_metrics(
        &self,
        glyph: GlyphId,
        outline: FtGlyphOutline,
        cbox: [i32; 4],
    ) -> Option<FtGlyphMetrics> {
        let font = self.font();
        let [x_min, y_min, x_max, y_max] = cbox;
        let mut m = FtGlyphMetrics {
            width: x_max.wrapping_sub(x_min),
            height: y_max.wrapping_sub(y_min),
            hori_bearing_x: x_min,
            hori_bearing_y: y_max,
            ..FtGlyphMetrics::default()
        };
        let vertical = font
            .ft_vertical()
            .is_some_and(|(v, _)| v.number_of_h_metrics() > 0);
        match outline {
            FtGlyphOutline::Glyf => {
                let [pp1, pp2, pp3, pp4] = crate::ft_glyf::phantoms(
                    *self,
                    glyph,
                    &mut crate::FtAdvanceScratch::default(),
                )?;
                m.hori_advance = pp2.x.wrapping_sub(pp1.x);
                let (top, advance) = if vertical {
                    let top = i32::from(short(pp3.y.wrapping_sub(y_max)));
                    let advance = if pp3.y <= pp4.y {
                        0
                    } else {
                        i32::from(ushort(pp3.y.wrapping_sub(pp4.y)))
                    };
                    (top, advance)
                } else {
                    let height = i32::from(short(y_max.wrapping_sub(y_min)));
                    let advance = self.ft_line_advance();
                    (advance.wrapping_sub(height) / 2, advance)
                };
                m.vert_bearing_x = x_min.wrapping_sub(m.hori_advance / 2);
                m.vert_bearing_y = top;
                m.vert_advance = advance;
            }
            FtGlyphOutline::Varc => {
                let mut advance = i32::from(self.ft_h_advance_before_gvar(glyph)?);
                if font.sfnt().version() != u32::from_be_bytes(*b"OTTO") {
                    // `TT_Load_Glyph` adjusts the advance by HVAR once more
                    // after `TT_Get_HMetrics` has.
                    advance = i32::from(ushort(advance.wrapping_add(self.ft_hvar_delta(glyph))));
                    m.vert_advance = i32::from(self.ft_v_advance_before_gvar(glyph)?);
                } else if vertical {
                    m.vert_advance = i32::from(self.ft_v_advance_before_gvar(glyph)?);
                }
                m.hori_advance = advance;
            }
            FtGlyphOutline::Cff {
                width,
                matrix,
                scale: (x_scale, y_scale),
            } => {
                let long_metrics = crate::ft::ft_hea(
                    &font.sfnt(),
                    [hhea::TAG, hmtx::TAG, hhea::TAG_WIDE, hmtx::TAG_WIDE],
                )
                .map_or(0, |(h, _)| h.number_of_h_metrics());
                let mut h = if long_metrics != 0 {
                    i32::from(self.ft_h_advance_before_gvar(glyph)?)
                } else {
                    // cf2_fixedToInt
                    let b = width.cast_unsigned().wrapping_add(0x8000) >> 16;
                    i32::from(short(b.cast_signed()))
                };
                let (mut v, tsb) = if vertical {
                    (
                        i32::from(self.ft_v_advance_before_gvar(glyph)?),
                        i32::from(self.ft_top_side_bearing(glyph, 0)?),
                    )
                } else {
                    (self.ft_line_advance(), 0)
                };
                if !matrix.is_identity() {
                    let [xx, _, _, yy] = matrix.m;
                    h = mul_fix(h, xx);
                    v = mul_fix(v, yy);
                }
                let (ox, oy) = (ft::to_i32(matrix.offset.0), ft::to_i32(matrix.offset.1));
                h = h.wrapping_add(ox);
                v = v.wrapping_add(oy);
                if (x_scale, y_scale) != (0x1_0000, 0x1_0000) {
                    h = mul_fix(h, x_scale);
                    v = mul_fix(v, y_scale);
                }
                m.hori_advance = h;
                m.vert_advance = v;
                if vertical {
                    m.vert_bearing_x = x_min.wrapping_sub(h / 2);
                    m.vert_bearing_y = mul_fix(tsb, y_scale);
                }
            }
        }
        Some(m)
    }

    /// The vertical advance FreeType makes up for a face without
    /// vertical metrics: `sTypoAscender - sTypoDescender` of `OS/2`
    /// (after MVAR), else `Ascender - Descender` of `hhea`.
    fn ft_line_advance(&self) -> i32 {
        let font = self.font();
        if let Some(o) = font.ft_os2() {
            let ascender = o.s_typo_ascender().wrapping_add(self.ft_mvar(*b"hasc"));
            let descender = o.s_typo_descender().wrapping_add(self.ft_mvar(*b"hdsc"));
            return i32::from(ascender).wrapping_sub(i32::from(descender));
        }
        crate::ft::ft_hea(
            &font.sfnt(),
            [hhea::TAG, hmtx::TAG, hhea::TAG_WIDE, hmtx::TAG_WIDE],
        )
        .map_or(0, |(h, _)| {
            i32::from(h.ascender()).wrapping_sub(i32::from(h.descender()))
        })
    }

    fn ft_mvar(&self, tag: [u8; 4]) -> i16 {
        self.ft_mvar_delta(Tag::new(&tag))
    }
}

// ---------------------------------------------------------------- charmaps

/// Where the mappings of an [`FtCharmap`] come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FtCharmapSource {
    /// The subtable at this offset in `cmap`.
    Cmap(u32),
    /// The subtable at this offset in `DMAP`, which FreeType adds because
    /// `cmap` has no charmap of its encoding.
    Dmap(u32),
    /// Made by FreeType from the glyph names (`post` or the CFF charset).
    GlyphNames,
    /// Made by FreeType's CFF driver from the CFF Encoding.
    CffEncoding,
    /// The encoding of a BDF, PCF or Windows FNT face, which FreeType's
    /// BDF, PCF and Windows FNT drivers wrap in a charmap (root ADRs 0193
    /// and 0197).
    Bitmap,
}

/// One of FreeType's charmaps of a face (`face->charmaps`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FtCharmap {
    /// `platform_id`.
    pub platform_id: u16,
    /// `encoding_id`.
    pub encoding_id: u16,
    /// `FT_Get_CMap_Format`: the subtable format, or -1 for a charmap
    /// FreeType makes itself.
    pub format: i32,
    /// Where the mappings come from.
    pub source: FtCharmapSource,
}

/// `FT_Encoding`, as far as FreeType compares encodings here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Encoding {
    None,
    Unicode,
    MsSymbol,
    Other(u16, u16),
}

/// `sfnt_find_encoding`.
fn find_encoding(platform: u16, encoding: u16) -> Encoding {
    match (platform, encoding) {
        (0 | 2, _) | (3, 1 | 10) => Encoding::Unicode,
        (3, 0) => Encoding::MsSymbol,
        (1, 0) | (3, 2..=6) => Encoding::Other(platform, encoding),
        _ => Encoding::None,
    }
}

/// A subtable FreeType keeps from a `cmap`-shaped table.
#[derive(Clone, Copy, Debug)]
struct Sub {
    platform: u16,
    encoding: u16,
    format: u16,
    offset: u32,
}

impl Sub {
    fn encoding(&self) -> Encoding {
        find_encoding(self.platform, self.encoding)
    }

    /// `tt_cmap_is_variation`.
    fn is_variation(&self) -> bool {
        self.format == 14 || self.format == 15
    }
}

/// `tt_face_build_cmaps_from_table`: the subtables of a supported format
/// that pass the validator at `FT_VALIDATE_DEFAULT`, in record order.
/// `None` when the table is shorter than its header.
fn build_cmaps(table: &[u8], num_glyphs: u32) -> Option<Vec<Sub>> {
    build_cmaps_up_to(table, num_glyphs, usize::MAX)
}

/// [`build_cmaps`], stopping after `limit` subtables. Records that share
/// a subtable validate it once.
fn build_cmaps_up_to(table: &[u8], num_glyphs: u32, limit: usize) -> Option<Vec<Sub>> {
    if table.len() < 4 {
        return None;
    }
    let declared = usize::from(be::u16_at(table, 2)?);
    let size = table.len();
    let mut checked: Vec<(u32, bool)> = Vec::new();
    let subs = (0..declared)
        .map_while(|i| {
            let at = i.checked_mul(8)?.checked_add(4)?;
            (at.checked_add(8)? <= size).then_some(at)
        })
        .filter_map(|at| {
            let platform = be::u16_at(table, at)?;
            let encoding = be::u16_at(table, at.saturating_add(2))?;
            let offset = be::u32_at(table, at.saturating_add(4))?;
            let off = usize::try_from(offset).ok()?;
            if offset == 0 || off > size.saturating_sub(2) {
                return None;
            }
            let format = be::u16_at(table, off)?;
            if !matches!(format, 0 | 2 | 4 | 6 | 8 | 10 | 12 | 13 | 14 | 15) {
                return None;
            }
            let broken = match checked.iter().find(|(o, _)| *o == offset) {
                Some(&(_, b)) => b,
                None => {
                    let mut broken = false;
                    cmap::validate_subtable(table, offset, Some(num_glyphs), &mut |d| {
                        broken |= d.severity == Severity::Error;
                    });
                    checked.push((offset, broken));
                    broken
                }
            };
            (!broken).then_some(Sub {
                platform,
                encoding,
                format,
                offset,
            })
        })
        .take(limit)
        .collect();
    Some(subs)
}

/// `tt_face_find_unicode_dmap`: the index in `dmaps` of the Unicode
/// subtable a Unicode charmap takes.
fn find_unicode_dmap(dmaps: &[Option<Sub>]) -> Option<usize> {
    let unicode = |d: &Sub| !d.is_variation() && d.encoding() == Encoding::Unicode;
    let full = |d: &Sub| {
        matches!(
            (d.platform, d.encoding, d.format),
            (3, 10, _) | (0, 4, _) | (0, 6, 13)
        )
    };
    let last =
        |keep: &dyn Fn(&Sub) -> bool| dmaps.iter().rposition(|d| d.as_ref().is_some_and(keep));
    last(&|d| unicode(d) && full(d)).or_else(|| last(&unicode))
}

impl Font<'_> {
    /// FreeType's charmaps of this face (`face->charmaps`), in FreeType's
    /// order (sofel ADR 0103): the `cmap` subtables FreeType accepts, those
    /// of `DMAP` whose encoding `cmap` lacks, the Unicode charmap FreeType
    /// makes from glyph names when there is none, and for CFF the charmap
    /// of the CFF Encoding (platform 7). FreeType leaves out the encoding
    /// records whose subtable it does not read: an offset out of the
    /// table, an unknown format, or a subtable its validator rejects at
    /// `FT_VALIDATE_DEFAULT`. The length is FreeType's
    /// `face->num_charmaps`.
    pub fn ft_charmaps(&self) -> Vec<FtCharmap> {
        let charmap = |s: &Sub, source: FtCharmapSource| FtCharmap {
            platform_id: s.platform,
            encoding_id: s.encoding,
            format: i32::from(s.format),
            source,
        };
        let subs = self.ft_table_charmaps();
        let mut out: Vec<FtCharmap> = subs.iter().map(|(s, src)| charmap(s, *src)).collect();
        self.ft_add_made_charmaps(&mut out);
        out
    }

    /// The first charmaps of [`Font::ft_charmaps`]: those of `cmap` and
    /// `DMAP` (`tt_face_build_cmaps` and `tt_face_build_dmaps`).
    fn ft_table_charmaps(&self) -> Vec<(Sub, FtCharmapSource)> {
        let cmaps = self
            .table(cmap::TAG)
            .and_then(|t| build_cmaps(t, self.num_glyphs));
        let mut subs: Vec<(Sub, FtCharmapSource)> = cmaps
            .iter()
            .flatten()
            .map(|s| (*s, FtCharmapSource::Cmap(s.offset)))
            .collect();
        if cmaps.is_some()
            && let Some(dmap) = self.table(Tag::new(b"DMAP"))
        {
            let mut dmaps: Vec<Option<Sub>> = build_cmaps(dmap, self.num_glyphs)
                .unwrap_or_default()
                .into_iter()
                .map(Some)
                .collect();
            // `tt_face_build_dmaps`: expose a DMAP subtable for each
            // encoding that no charmap has.
            for j in 0..dmaps.len() {
                let Some(d) = dmaps.get(j).copied().flatten() else {
                    continue;
                };
                if d.is_variation() {
                    continue;
                }
                let found = subs
                    .iter()
                    .any(|(s, _)| !s.is_variation() && s.encoding() == d.encoding());
                if found {
                    continue;
                }
                let best = if d.encoding() == Encoding::Unicode {
                    find_unicode_dmap(&dmaps)
                } else {
                    Some(j)
                };
                if let Some(slot) = best.and_then(|b| dmaps.get_mut(b))
                    && let Some(s) = slot.take()
                {
                    subs.push((s, FtCharmapSource::Dmap(s.offset)));
                }
            }
            if !subs.iter().any(|(s, _)| s.is_variation())
                && let Some(s) = dmaps
                    .iter()
                    .rev()
                    .flatten()
                    .find(|d| d.is_variation())
                    .copied()
            {
                subs.push((s, FtCharmapSource::Dmap(s.offset)));
            }
        }
        subs
    }

    /// The charmaps FreeType makes itself, after those of the tables.
    fn ft_add_made_charmaps(&self, out: &mut Vec<FtCharmap>) {
        let names = FtCharmap {
            platform_id: 3,
            encoding_id: 1,
            format: -1,
            source: FtCharmapSource::GlyphNames,
        };
        // `sfnt_load_face`: a Unicode charmap from the `post` names when
        // no charmap has a Unicode or symbol encoding.
        let has_unicode = out.iter().any(|c| {
            matches!(
                find_encoding(c.platform_id, c.encoding_id),
                Encoding::Unicode | Encoding::MsSymbol
            )
        });
        if !has_unicode
            && (0..self.num_glyphs).any(|g| {
                self.ft_post_glyph_name(GlyphId(g), self.num_glyphs, &|k| self.ft_post_string(k))
                    .is_some_and(ps_has_unicode)
            })
        {
            out.push(names);
        }
        // `cff_face_init`.
        if self.sfnt().version() == u32::from_be_bytes(*b"OTTO")
            && let Ok(cff) = crate::Cff::new(self)
        {
            let has_unicode = out
                .iter()
                .any(|c| (c.platform_id, c.encoding_id) == (3, 1) || c.platform_id == 0);
            let charset = (cff.version() == Version::Cff)
                .then(|| cff.charset())
                .flatten();
            if !has_unicode
                && charset.is_some()
                && (0..cff.num_glyphs()).any(|g| {
                    cff.charset_string(None, GlyphId(g))
                        .is_some_and(|n| ps_has_unicode(n.split(|&b| b == 0).next().unwrap_or(n)))
                })
            {
                out.push(names);
            }
            if let (Some(encoding), Some(charset)) = (cff.encoding(), charset)
                && encoding.ft_has_count(&charset)
            {
                let id = match cff.top_dict().encoding {
                    0 => 0,
                    1 => 1,
                    _ => 2,
                };
                out.push(FtCharmap {
                    platform_id: 7,
                    encoding_id: id,
                    format: -1,
                    source: FtCharmapSource::CffEncoding,
                });
            }
        }
    }
}

/// Whether `ps_unicodes_init` maps a glyph of this name: a non-empty name
/// whose `ps_unicode_value`, without the variant bit, is not 0.
fn ps_has_unicode(name: &[u8]) -> bool {
    !name.is_empty() && ps_unicode_value(name) != 0
}

/// `ps_unicode_value` without the variant bit.
fn ps_unicode_value(name: &[u8]) -> u32 {
    base_glyph(ps_unicode_value_with_variant(name))
}

/// `ps_unicode_value`: `uniXXXX` (four upper-case hexadecimal digits),
/// `uXXXX` to `uXXXXXX`, each optionally followed by a suffix after a
/// dot, or a name of the Adobe Glyph List up to its first dot, which
/// must not be the first character; 0 for none. A suffix after a dot
/// sets [`VARIANT_BIT`].
fn ps_unicode_value_with_variant(name: &[u8]) -> u32 {
    let hex = |digits: &[u8], max: usize| {
        let mut value = 0u32;
        let mut count = 0usize;
        for &c in digits.iter().take(max) {
            let d = match c {
                b'0'..=b'9' => c.wrapping_sub(b'0'),
                b'A'..=b'F' => c.wrapping_sub(b'A').wrapping_add(10),
                _ => break,
            };
            value = value.wrapping_shl(4).wrapping_add(u32::from(d));
            count = count.saturating_add(1);
        }
        (value, count)
    };
    let ends = |value: u32, rest: Option<&u8>| match rest {
        None => Some(value),
        Some(b'.') => Some(value | VARIANT_BIT),
        Some(_) => None,
    };
    if let Some(digits) = name.strip_prefix(b"uni") {
        let (value, count) = hex(digits, 4);
        if count == 4
            && let Some(v) = ends(value, digits.get(4))
        {
            return v;
        }
    }
    if let Some(digits) = name.strip_prefix(b"u") {
        let (value, count) = hex(digits, 6);
        if count >= 4
            && let Some(v) = ends(value, digits.get(count))
        {
            return v;
        }
    }
    let dot = name.iter().position(|&b| b == b'.');
    let base = name.get(..dot.unwrap_or(name.len())).unwrap_or(name);
    if base.is_empty() {
        return 0;
    }
    let value = sofel_type1::type42::adobe_glyph_list_unicode(base).unwrap_or(0);
    if dot.is_some() {
        value | VARIANT_BIT
    } else {
        value
    }
}

// ------------------------------------------- lookups in a charmap

/// The charmap number given to [`Font::ft_charmap_glyph`] or
/// [`Font::ft_charmap_next`] names no charmap FreeType can select: it is
/// not below the length of [`Font::ft_charmaps`], or the charmap has
/// format 14 or 15, which `FT_Set_Charmap` refuses (sofel ADR 0104).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InvalidCharmap;

impl Font<'_> {
    /// The glyph of `code` in charmap `charmap` of [`Font::ft_charmaps`]:
    /// FreeType's `FT_Get_Char_Index` after `FT_Set_Charmap` with that
    /// charmap (sofel ADR 0104). `None` when FreeType gives 0, which it
    /// also gives for a glyph not below the face's glyph count.
    pub fn ft_charmap_glyph(
        &self,
        charmap: usize,
        code: u32,
    ) -> Result<Option<GlyphId>, InvalidCharmap> {
        let (lookup, num_glyphs) = self.ft_charmap_lookup(charmap)?;
        Ok(lookup
            .char_index(code)
            .filter(|&g| g != 0 && g < num_glyphs)
            .map(GlyphId))
    }

    /// The first code above `code` that charmap `charmap` of
    /// [`Font::ft_charmaps`] maps to a glyph other than 0, with that
    /// glyph: FreeType's `FT_Get_Next_Char` after `FT_Set_Charmap`, which
    /// skips the codes whose glyph is not below the face's glyph count
    /// (sofel ADR 0104). `None` when there is none, and always after
    /// 0xFFFFFFFF.
    pub fn ft_charmap_next(
        &self,
        charmap: usize,
        code: u32,
    ) -> Result<Option<(u32, GlyphId)>, InvalidCharmap> {
        let (lookup, num_glyphs) = self.ft_charmap_lookup(charmap)?;
        Ok(ft_next(&lookup, num_glyphs, code).0)
    }

    /// The lookup of charmap `charmap` and FreeType's `face->num_glyphs`.
    fn ft_charmap_lookup(&self, charmap: usize) -> Result<(Lookup<'_>, u32), InvalidCharmap> {
        // The charmaps of the tables come first. When `charmap` is one of
        // `cmap`'s, only the subtables up to it are validated; the made
        // charmaps, which read the glyph names or the CFF font, are
        // listed only when `charmap` is past those of the tables.
        let first = self
            .table(cmap::TAG)
            .and_then(|t| build_cmaps_up_to(t, self.num_glyphs, charmap.saturating_add(1)))
            .and_then(|subs| subs.get(charmap).copied());
        let subs = match first {
            Some(s) => alloc::vec![(s, FtCharmapSource::Cmap(s.offset))],
            None => self.ft_table_charmaps(),
        };
        let index = if first.is_some() { 0 } else { charmap };
        let source = match subs.get(index) {
            // `FT_Set_Charmap` refuses formats 14 and 15.
            Some((s, _)) if s.is_variation() => return Err(InvalidCharmap),
            Some((_, source)) => *source,
            None => {
                let charmaps = self.ft_charmaps();
                charmaps.get(charmap).ok_or(InvalidCharmap)?.source
            }
        };
        let subtable = |tag: Tag, at: u32| {
            self.table(tag)
                .and_then(|t| cmap::Subtable::new(t, at).ok())
                .map_or(Lookup::Empty, Lookup::Subtable)
        };
        let lookup = match source {
            FtCharmapSource::Cmap(at) => subtable(cmap::TAG, at),
            FtCharmapSource::Dmap(at) => subtable(Tag::new(b"DMAP"), at),
            FtCharmapSource::GlyphNames => Lookup::Names(self.ft_names_charmap(&subs)),
            FtCharmapSource::CffEncoding => Lookup::Codes(self.ft_cff_encoding_codes()),
            FtCharmapSource::Bitmap => Lookup::Empty,
        };
        Ok((lookup, self.ft_face_num_glyphs()))
    }

    /// FreeType's `face->num_glyphs`: for an `OTTO` font the CFF driver's
    /// count (`cff_face_init`), except that `maxp`'s stays when CFF2 with
    /// `VARC` has no more glyphs; else `maxp`'s.
    fn ft_face_num_glyphs(&self) -> u32 {
        if self.sfnt().version() != u32::from_be_bytes(*b"OTTO") {
            return self.num_glyphs;
        }
        let cff2 = self.table(sofel_read::cff::TAG2).is_some();
        match crate::Cff::glyph_count(self) {
            // VARC can define glyphs beyond the CFF2 CharStrings INDEX.
            Some(n) if cff2 && self.table(Tag::new(b"VARC")).is_some() && n <= self.num_glyphs => {
                self.num_glyphs
            }
            Some(n) => n,
            None => self.num_glyphs,
        }
    }

    /// The table of the Unicode charmap FreeType makes from glyph names:
    /// from the `post` names when `sfnt_load_face` made it, else from the
    /// CFF charset (`cff_face_init`).
    fn ft_names_charmap(&self, subs: &[(Sub, FtCharmapSource)]) -> Vec<(u32, u32)> {
        let from_tables = subs
            .iter()
            .any(|(s, _)| matches!(s.encoding(), Encoding::Unicode | Encoding::MsSymbol));
        if !from_tables {
            // `tt_cmap_unicode_init`: `tt_face_get_ps_name` over the
            // glyphs of `maxp`.
            let mut index = alloc::vec![0u32; self.glyph_names_len()];
            let names = self.glyph_names(&mut index);
            let string = |k: usize| match &names {
                Some(n) => self.ft_post_string_indexed(k, n),
                None => self.ft_post_string(k),
            };
            let table = ps_unicodes(
                (0..self.num_glyphs)
                    .map(|g| self.ft_post_glyph_name(GlyphId(g), self.num_glyphs, &string)),
            );
            if !table.is_empty() {
                return table;
            }
        }
        // `cff_cmap_unicode_init`: the charset names of the CFF glyphs.
        match crate::Cff::new(self) {
            Ok(cff) if cff.version() == Version::Cff && cff.charset().is_some() => {
                ps_unicodes((0..cff.num_glyphs()).map(|g| cff.charset_string(None, GlyphId(g))))
            }
            _ => Vec::new(),
        }
    }

    /// `encoding->codes` of the CFF font: the glyph of each code 0 to 255.
    fn ft_cff_encoding_codes(&self) -> Vec<u32> {
        let Ok(cff) = crate::Cff::new(self) else {
            return Vec::new();
        };
        match (cff.encoding(), cff.charset()) {
            (Some(encoding), Some(charset)) => (0..=255u8)
                .map(|code| encoding.glyph(code, &charset))
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// How a charmap maps codes: FreeType's `char_index` and `char_next` of
/// its class.
enum Lookup<'a> {
    /// A charmap whose subtable sofel cannot read (none in practice: FreeType
    /// keeps only those its validator accepts).
    Empty,
    /// A `cmap` or `DMAP` subtable (`src/sfnt/ttcmap.c`).
    Subtable(cmap::Subtable<'a>),
    /// FreeType's table of Unicode values and glyphs made from glyph
    /// names (`PS_Unicodes`), sorted as `ps_unicodes_init` sorts it.
    Names(Vec<(u32, u32)>),
    /// The glyph of each code 0 to 255 (`cff_cmap_encoding_class_rec`).
    Codes(Vec<u32>),
}

impl Lookup<'_> {
    /// `char_index`: the glyph of `code`, as stored (0 is none).
    fn char_index(&self, code: u32) -> Option<u32> {
        match self {
            Lookup::Empty => None,
            Lookup::Subtable(s) => s.glyph(code).map(|g| g.0),
            Lookup::Names(maps) => ps_unicodes_char_index(maps, code),
            Lookup::Codes(codes) => codes.get(usize::try_from(code).ok()?).copied(),
        }
    }

    /// `char_next`: the first code above `code` with a glyph other than
    /// 0, with that glyph, and the number of codes a `cmap` subtable
    /// looked at. A subtable skips the glyphs not below `num_glyphs`, as
    /// `FT_Get_Next_Char` does, and the rest of a group of formats 8, 12
    /// and 13 as FreeType's `char_next` of those formats does (root ADR
    /// 0175). `code` is below 0xFFFFFFFF.
    fn char_next(&self, code: u32, num_glyphs: u32) -> (Option<(u32, u32)>, u64) {
        let Some(from) = code.checked_add(1) else {
            return (None, 0);
        };
        match self {
            Lookup::Empty => (None, 0),
            Lookup::Subtable(s) => {
                let mut pairs = s.mappings_in(from, u32::MAX, num_glyphs);
                let next = pairs.next().map(|(c, g)| (c, g.0));
                (next, pairs.probes())
            }
            Lookup::Names(maps) => (ps_unicodes_char_next(maps, code), 0),
            Lookup::Codes(codes) => (
                (from..256).find_map(|c| {
                    let g = *codes.get(usize::try_from(c).ok()?)?;
                    (g != 0).then_some((c, g))
                }),
                0,
            ),
        }
    }
}

/// `FT_Get_Next_Char` on `lookup` for a face of `num_glyphs` glyphs: the
/// first code above `code` whose glyph is not 0 and is below
/// `num_glyphs`, calling `char_next` again while it gives a glyph not
/// below the count, with the number of codes the `cmap` subtable looked
/// at (root ADR 0175 I6).
fn ft_next(lookup: &Lookup<'_>, num_glyphs: u32, code: u32) -> (Option<(u32, GlyphId)>, u64) {
    if num_glyphs == 0 {
        return (None, 0);
    }
    let mut at = code;
    let mut probes = 0u64;
    while at != u32::MAX {
        let (next, looked) = lookup.char_next(at, num_glyphs);
        probes = probes.saturating_add(looked);
        let Some((next, glyph)) = next else {
            return (None, probes);
        };
        if glyph < num_glyphs {
            return (Some((next, GlyphId(glyph))), probes);
        }
        at = next;
    }
    (None, probes)
}

/// `VARIANT_BIT` of `src/psnames/psmodule.c`: set in the value of a glyph
/// name with a suffix after a dot.
const VARIANT_BIT: u32 = 0x8000_0000;

/// `BASE_GLYPH`.
fn base_glyph(unicode: u32) -> u32 {
    unicode & !VARIANT_BIT
}

/// The names `ps_unicodes_init` adds when the glyphs of their Unicode
/// values are missing, with those values (`ft_extra_glyph_names`).
const EXTRA_GLYPHS: [(&[u8], u32); 10] = [
    (b"Delta", 0x0394),
    (b"Omega", 0x03A9),
    (b"fraction", 0x2215),
    (b"hyphen", 0x00AD),
    (b"macron", 0x02C9),
    (b"mu", 0x03BC),
    (b"periodcentered", 0x2219),
    (b"space", 0x00A0),
    (b"Tcommaaccent", 0x021A),
    (b"tcommaaccent", 0x021B),
];

/// `ps_unicodes_init`: the `(unicode, glyph)` pairs of the glyph names
/// (one per glyph, `None` for none), with the extra glyphs, sorted as
/// `compare_uni_maps` sorts them. Empty when no name has a Unicode value.
fn ps_unicodes<'n>(names: impl Iterator<Item = Option<&'n [u8]>>) -> Vec<(u32, u32)> {
    // 0: not seen, 1: a candidate (with its glyph), 2: its value is mapped.
    let mut extra = [(0u8, 0u32); 10];
    let mut maps: Vec<(u32, u32)> = Vec::new();
    for (glyph, name) in (0u32..).zip(names) {
        let Some(name) = name.map(|n| n.split(|&b| b == 0).next().unwrap_or(n)) else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        if let Some(state) = EXTRA_GLYPHS
            .iter()
            .position(|(n, _)| *n == name)
            .and_then(|i| extra.get_mut(i))
            && state.0 == 0
        {
            *state = (1, glyph);
        }
        let unicode = ps_unicode_value_with_variant(name);
        if base_glyph(unicode) != 0 {
            if let Some(state) = EXTRA_GLYPHS
                .iter()
                .position(|&(_, u)| u == unicode)
                .and_then(|i| extra.get_mut(i))
            {
                state.0 = 2;
            }
            maps.push((unicode, glyph));
        }
    }
    maps.extend(
        EXTRA_GLYPHS
            .iter()
            .zip(extra)
            .filter(|(_, (state, _))| *state == 1)
            .map(|(&(_, unicode), (_, glyph))| (unicode, glyph)),
    );
    // `compare_uni_maps`: by base value, the base glyph before its
    // variants.
    maps.sort_by(|a, b| {
        base_glyph(a.0)
            .cmp(&base_glyph(b.0))
            .then_with(|| a.0.cmp(&b.0))
    });
    maps
}

/// `ps_unicodes_char_index`: a binary search that prefers the entry
/// without the variant bit.
fn ps_unicodes_char_index(maps: &[(u32, u32)], unicode: u32) -> Option<u32> {
    let mut result = None;
    let (mut min, mut max) = (0usize, maps.len());
    let mut mid = max / 2;
    while min < max {
        let &(value, glyph) = maps.get(mid)?;
        if value == unicode {
            return Some(glyph);
        }
        let base = base_glyph(value);
        if base == unicode {
            result = Some(glyph);
        }
        if base < unicode {
            min = mid.saturating_add(1);
        } else {
            max = mid;
        }
        // The prediction in a continuous block: the pointer moves by the
        // unsigned difference, so a negative one leaves the range.
        let step = usize::try_from(unicode.wrapping_sub(base)).unwrap_or(usize::MAX);
        mid = match mid.checked_add(step) {
            Some(m) if m < max && m >= min => m,
            _ => min.saturating_add(max.saturating_sub(min) / 2),
        };
    }
    result
}

/// `ps_unicodes_char_next` for a `code` below 0xFFFFFFFF.
fn ps_unicodes_char_next(maps: &[(u32, u32)], code: u32) -> Option<(u32, u32)> {
    let char_code = code.checked_add(1)?;
    let mut result = 0u32;
    // `min`, `max` and `mid` are `FT_UInt`: the prediction wraps.
    let count = u32::try_from(maps.len()).ok()?;
    let (mut min, mut max) = (0u32, count);
    let mut mid = max / 2;
    while min < max {
        let &(value, glyph) = maps.get(usize::try_from(mid).ok()?)?;
        if value == char_code {
            return (glyph != 0).then_some((char_code, glyph));
        }
        let base = base_glyph(value);
        if base == char_code {
            result = glyph;
        }
        if base < char_code {
            min = mid.saturating_add(1);
        } else {
            max = mid;
        }
        mid = mid.wrapping_add(char_code.wrapping_sub(base));
        if mid >= max || mid < min {
            mid = min.saturating_add(max.saturating_sub(min) / 2);
        }
    }
    if result != 0 {
        return Some((char_code, result));
    }
    let &(value, glyph) = maps.get(usize::try_from(min).ok()?)?;
    (glyph != 0).then_some((base_glyph(value), glyph))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_unicode_values() {
        assert_eq!(ps_unicode_value(b"uni0041"), 0x41);
        assert_eq!(ps_unicode_value(b"uni0041.sc"), 0x41);
        assert_eq!(ps_unicode_value(b"uni00410042"), 0);
        assert_eq!(ps_unicode_value(b"u1F600"), 0x1F600);
        assert_eq!(ps_unicode_value(b"uacute"), 0xFA);
        assert_eq!(ps_unicode_value(b"A.swash"), 0x41);
        assert_eq!(ps_unicode_value(b".notdef"), 0);
        assert_eq!(ps_unicode_value(b"glyph1"), 0);
        assert_eq!(ps_unicode_value(b"uni0000"), 0);
    }

    /// One case: format, groups, glyph count and the walk from 0.
    type Case = (u16, Vec<(u32, u32, u32)>, u32, Vec<(u32, u32)>);

    /// A `cmap` table with one (3, 10) record of format 8, 12 or 13 with
    /// `groups`.
    #[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
    fn groups_cmap(format: u16, groups: &[(u32, u32, u32)]) -> Vec<u8> {
        let head: usize = if format == 8 { 8208 } else { 16 };
        let length = u32::try_from(head + 12 * groups.len()).unwrap();
        let mut sub = Vec::new();
        sub.extend_from_slice(&format.to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes());
        sub.extend_from_slice(&length.to_be_bytes());
        sub.extend_from_slice(&0u32.to_be_bytes());
        if format == 8 {
            sub.extend_from_slice(&[0u8; 8192]);
        }
        sub.extend_from_slice(&u32::try_from(groups.len()).unwrap().to_be_bytes());
        for (s, e, g) in groups {
            for v in [s, e, g] {
                sub.extend_from_slice(&v.to_be_bytes());
            }
        }
        let mut table = alloc::vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12];
        table.extend_from_slice(&sub);
        table
    }

    /// Root ADR 0175 I4 and I6: `FT_Get_Next_Char` over the subtable does
    /// not return the rest of a group whose glyph overflows or reaches the
    /// glyph count, nor a format 13 group of glyph 0 or past the count,
    /// and one call looks at no more codes than the groups plus the valid
    /// pairs it looks at before the code it returns.
    #[test]
    #[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
    fn adr0175_i4_i6_group_skip() {
        // (format, groups, num_glyphs, the walk from 0)
        let cases: [Case; 5] = [
            // Format 12: the glyph reaches the count in a group.
            (
                12,
                alloc::vec![(0x41, 0xFFFF_FFFF, 1)],
                5,
                alloc::vec![(0x41, 1), (0x42, 2), (0x43, 3), (0x44, 4)],
            ),
            // Format 12: the glyph overflows in a group.
            (
                12,
                alloc::vec![(0x20, 0x21, 3), (0x50, 0xFFFF_FFFF, 0xFFFF_FFF0)],
                10,
                alloc::vec![(0x20, 3), (0x21, 4)],
            ),
            // Format 8: a group of 2^31 codes.
            (
                8,
                alloc::vec![(0x1000_0000, 0x8FFF_FFFF, 1)],
                3,
                alloc::vec![(0x1000_0000, 1), (0x1000_0001, 2)],
            ),
            // Format 13: 0 to 0xFFFFFFFF to glyph 0.
            (13, alloc::vec![(0, 0xFFFF_FFFF, 0)], 10, alloc::vec![]),
            // Format 13: a group past the count, then a good one.
            (
                13,
                alloc::vec![(0x10, 0x8FFF_FFFF, 10), (0x9000_0000, 0x9000_0001, 2)],
                10,
                alloc::vec![(0x9000_0000, 2), (0x9000_0001, 2)],
            ),
        ];
        for (i, (format, groups, n, want)) in cases.into_iter().enumerate() {
            let table = groups_cmap(format, &groups);
            let lookup = Lookup::Subtable(cmap::Subtable::new(&table, 12).unwrap());
            let mut walk = Vec::new();
            let mut code = 0u32;
            loop {
                let (next, probes) = ft_next(&lookup, n, code);
                // One call returns the first valid pair after `code`.
                let bound = u64::try_from(groups.len()).unwrap() + u64::from(next.is_some());
                assert!(probes <= bound, "case {i}: {probes} probes after {code:#x}");
                let Some((c, g)) = next else { break };
                walk.push((c, g.0));
                code = c;
            }
            assert_eq!(walk, want, "case {i}");
        }
    }
}
