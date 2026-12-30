//! FreeType's automatic hinter (the `autofit` module), without HarfBuzz
//! (sofel ADR 0064).
//!
//! Ported from FreeType 2.15.0's `src/autofit/afloader.c` (the glyph
//! loader and the metrics of the hinted slot), `src/autofit/afglobal.c`
//! (the style coverage of each glyph from the Unicode cmap and the lazily
//! computed metrics of each style), `src/autofit/afshaper.c` (the path
//! without HarfBuzz), `src/autofit/afdummy.c` and `src/autofit/afindic.c`.
//! Copyright (C) 2003-2026 by David Turner, Robert Wilhelm, and Werner
//! Lemberg. Used under the FreeType License (FTL); see
//! THIRD_PARTY_NOTICES.md.
//!
//! The writing systems are in `latin` (`aflatin.c`) and `cjk`
//! (`afcjk.c`, also used by the Indic writing system); `hints` holds
//! `afhints.c`. The tables of scripts, styles, blue strings and
//! adjustments are generated from FreeType's sources by
//! tools/autofit-tables.

// Indices into the generated tables and the per-glyph arrays are bounded
// by their lengths; the arithmetic is FreeType's on 64-bit `FT_Pos`.
// The casts are FreeType's: `FT_Short` fields truncate, and point and
// contour indices travel through signed `FT_Int` and `FT_Pos` values.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]

mod calc;
mod cjk;
mod darkening;
mod hints;
mod latin;
mod legacy;
#[rustfmt::skip]
mod tables;

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;

use sofel_font::read::cmap::{self, Cmap, Subtable, TAG as CMAP_TAG};
use sofel_font::read::{GlyphId, Severity, Tag};
use sofel_geom::Point;

use self::calc::{div_fix, mul_fix, pix_round};
#[cfg(test)]
use self::hints::VERT;
use self::hints::{GlyphHints, HORZ, OutlineRef, SCALER_FLAG_NO_ADVANCE};
use self::tables::{SCRIPTS, STYLE_FALLBACK, STYLE_NONE_DFLT, STYLES};
use super::{
    CBox, Format, HintProperties, HintPropertyError, HintTarget, OutlineError, OutlineInfo,
    Outlines, Scale, Scratch,
    tt_prepared::{AutoHintSlotData, AutoHintSlotKey, autohint_config_tag},
};

/// `AF_WritingSystem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WritingSystem {
    Dummy,
    Latin,
    Cjk,
    Indic,
}

/// `AF_Blue_StringRec`.
#[derive(Clone, Copy, Debug)]
pub(super) struct BlueStringRec {
    pub string: u16,
    pub properties: u16,
}

/// `AF_ScriptClassRec`.
#[derive(Clone, Copy, Debug)]
pub(super) struct ScriptClass {
    pub ranges: &'static [(u32, u32)],
    pub nonbase_ranges: &'static [(u32, u32)],
    pub tag: &'static [u8; 4],
    pub top_to_bottom: bool,
    pub standard: &'static [u8],
}

/// `AF_StyleClassRec`.
#[derive(Clone, Copy, Debug)]
pub(super) struct StyleClass {
    pub writing_system: WritingSystem,
    pub script: u16,
    pub blue_stringset: u16,
    pub coverage: u16,
    pub default_coverage: bool,
}

/// The script, feature and blue-zone strings an OpenType shaper needs to
/// compute one FreeType automatic-hinter style's GSUB coverage.
#[derive(Clone, Debug)]
pub struct AutoHintStyleSpec {
    /// Index into FreeType's ordered style table.
    pub index: u16,
    /// ISO 15924 script tag.
    pub script: [u8; 4],
    /// Unicode ranges used for cmap coverage.
    pub ranges: &'static [(u32, u32)],
    /// Unicode ranges marked as non-base glyphs.
    pub nonbase_ranges: &'static [(u32, u32)],
    /// OpenType feature tag, or `None` for a script's default style.
    pub feature: Option<[u8; 4]>,
    /// UTF-8 blue-zone strings from the pinned FreeType table.
    pub blue_strings: Vec<&'static [u8]>,
    /// UTF-8 standard-character candidates from the pinned FreeType table.
    pub standard: &'static [u8],
}

/// A glyph shaped for an auto-hinter blue-zone or standard-character cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoHintShapedGlyph {
    /// The shaped glyph ID.
    pub glyph: u32,
    /// Horizontal advance in font units.
    pub x_advance: i32,
    /// Vertical offset in font units.
    pub y_offset: i32,
}

/// A UTF-8 cluster shaped for one automatic-hinter style.
#[derive(Clone, Debug)]
pub struct AutoHintShapedCluster {
    /// Index of the style this cluster belongs to.
    pub style: u16,
    /// UTF-8 source bytes without surrounding spaces.
    pub text: Vec<u8>,
    /// Glyphs in shaping order, empty if the style feature did not change IDs.
    pub glyphs: Vec<AutoHintShapedGlyph>,
}

/// Results of GSUB analysis and shaping supplied by `sofel-shape`.
#[derive(Clone, Debug)]
pub struct AutoHintShapingData {
    /// Style words, one per glyph, as FreeType's HarfBuzz-backed build assigns.
    pub glyph_styles: Vec<u16>,
    /// Default style selected when `glyph_styles` was computed.
    pub default_style: u16,
    /// Coverage for every default style; unassigned glyphs retain the 0x1fff marker.
    pub style_maps: Vec<(u16, Vec<u16>)>,
    /// Shaped standard-character, blue-zone, and digit clusters.
    pub clusters: Vec<AutoHintShapedCluster>,
    /// Per-style inverse GSUB entries for the accent adjustment database.
    pub reverse: Vec<(u16, u32, u32)>,
}

/// The load target as the scaler's `render_mode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RenderMode {
    #[default]
    Normal,
    Light,
    Mono,
    Lcd,
    LcdV,
}

/// `AF_ScalerRec`, with the `x_ppem` of the size it was made for.
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(test, derive(PartialEq))]
pub(super) struct Scaler {
    pub x_scale: i64,
    pub y_scale: i64,
    pub x_delta: i64,
    pub y_delta: i64,
    pub render_mode: RenderMode,
    pub flags: u32,
    pub x_ppem: u16,
    pub increase_x_height: u32,
}

const STYLE_MASK: u16 = 0x1FFF;
const STYLE_UNASSIGNED: u16 = STYLE_MASK;
const DIGIT: u16 = 0x8000;
const NONBASE: u16 = 0x4000;
const HAS_CMAP_ENTRY: u16 = 0x2000;

/// The metrics of one style (`AF_StyleMetrics` and the derived records).
#[derive(Clone, Debug)]
#[cfg_attr(test, derive(PartialEq))]
enum StyleMetrics {
    Dummy,
    Latin(latin::LatinMetrics),
    Cjk(cjk::CjkMetrics),
}

static NEXT_SHAPING_SERIAL: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

fn next_shaping_serial() -> u64 {
    loop {
        let serial = NEXT_SHAPING_SERIAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        if serial != 0 {
            return serial;
        }
    }
}

/// The automatic hinter's state for one font at one location, which the
/// caller keeps across glyph loads (FreeType's `face->autohint.data`, the
/// `AF_FaceGlobals`).
///
/// It holds the style of each glyph, found from the Unicode cmap when the
/// cache is made, and the unscaled metrics of each style (standard widths
/// and blue zones), computed when the first glyph of the style is
/// loaded. Make it with [`AutoHintCache::new`] from the same
/// [`Outlines`] that [`Outlines::load_auto_hinted`] is called on; at
/// another location or for another font, make a new cache.
///
/// It also keeps, for the glyphs that follow, the metrics scaled for the
/// last few combinations of style, ppem, load target and
/// `increase_x_height`, and the work area of the glyph analysis (root ADR
/// 0167). A glyph loaded with a combination that it does not hold scales
/// the style's metrics anew; the results never depend on what it holds.
/// The unscaled outlines read to compute the metrics share one work area
/// too (root ADR 0171).
///
/// A load whose script properties (`fallback_script` and
/// `default_script`) give other styles than the cache was made with reads
/// another cache made for those styles. The cache keeps the last one of
/// them and reads it again for the loads with the same styles; it never
/// changes its own styles and metrics for them (root ADR 0172).
#[derive(Clone, Debug)]
pub struct AutoHintCache {
    glyph_styles: Vec<u16>,
    fallback_style: u16,
    default_style: u16,
    /// Slot index inside `metrics` for each style in `STYLES`, or `u8::MAX`
    /// until that style's metrics are initialized (root ADR 0250).
    metric_slots: [u8; STYLES.len()],
    metrics: Vec<StyleMetrics>,
    italic: bool,
    fixed_width: bool,
    hints: GlyphHints,
    shaping: Option<Arc<AutoHintShapingData>>,
    shaping_serial: u64,
    /// The scaled metrics of the last keys, at most [`SCALED_SLOTS`].
    scaled: Vec<ScaledSlot>,
    /// The slot that the next new key replaces once all slots are used.
    next_slot: usize,
    /// The work area of the unscaled outlines that the metrics read.
    unscaled: UnscaledWork,
    /// The cache for the last script styles that differ from this
    /// cache's (root ADR 0172).
    script_variant: Option<Box<ScriptVariant>>,
}

/// A cache made for other script styles than the cache that keeps it.
#[derive(Clone, Debug)]
struct ScriptVariant {
    /// The fallback style and the default style it was made for.
    styles: (u16, u16),
    cache: AutoHintCache,
}

/// The number of scaled metrics an [`AutoHintCache`] keeps (root ADR
/// 0167).
const SCALED_SLOTS: usize = 8;

/// What the metrics of a style scaled by `af_*_metrics_scale` depend on:
/// the style, the scale (from the ppem and the units per em), the ppem,
/// the render mode and `increase_x_height`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScaleKey {
    style: usize,
    scale: i64,
    ppem: u16,
    render_mode: RenderMode,
    increase_x_height: u32,
}

/// The metrics of a style scaled for one key.
#[derive(Clone, Debug)]
struct ScaledSlot {
    key: ScaleKey,
    metrics: StyleMetrics,
}

impl AutoHintCache {
    /// The default-coverage style for a FreeType `AF_Script` enum value.
    /// Unknown values and scripts with only feature styles have no default style.
    pub fn default_style_for_script(script: u32) -> Option<u16> {
        STYLES
            .iter()
            .position(|style| style.default_coverage && u32::from(style.script) == script)
            .and_then(|index| u16::try_from(index).ok())
    }

    /// Codepoints consulted for accent adjustment in FreeType's database.
    pub fn adjustment_codepoints() -> Vec<u32> {
        tables::ADJUSTMENTS
            .iter()
            .map(|&(codepoint, _)| codepoint)
            .collect()
    }
    /// Style requests in FreeType's assignment order for a shaper to
    /// evaluate against the font's GSUB and GPOS tables.
    pub fn style_specs() -> Vec<AutoHintStyleSpec> {
        STYLES
            .iter()
            .enumerate()
            .map(|(index, style)| {
                let mut blue_strings = Vec::new();
                let mut position = usize::from(style.blue_stringset);
                while let Some(blue) = tables::BLUE_STRINGSETS.get(position) {
                    if blue.string == tables::BLUE_STRING_MAX {
                        break;
                    }
                    let bytes = tables::BLUE_STRINGS
                        .get(usize::from(blue.string)..)
                        .unwrap_or_default();
                    let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(0);
                    blue_strings.push(&bytes[..end]);
                    position += 1;
                }
                AutoHintStyleSpec {
                    index: index as u16,
                    script: *SCRIPTS[usize::from(style.script)].tag,
                    ranges: SCRIPTS[usize::from(style.script)].ranges,
                    nonbase_ranges: SCRIPTS[usize::from(style.script)].nonbase_ranges,
                    feature: tables::COVERAGE_TAGS
                        .get(usize::from(style.coverage))
                        .copied(),
                    blue_strings,
                    standard: SCRIPTS[usize::from(style.script)].standard,
                }
            })
            .collect()
    }

    /// The cache for `outlines`: assigns every glyph to a style through
    /// the Unicode cmap, as FreeType's
    /// `af_face_globals_compute_style_coverage` does without HarfBuzz.
    pub fn new(outlines: &Outlines<'_, '_, '_>) -> AutoHintCache {
        Self::with_fallback(outlines, STYLE_FALLBACK)
    }

    /// The cache for `outlines` with `fallback` as the style of the glyphs
    /// that the cmap does not cover: the style assignment is made once.
    fn with_fallback(outlines: &Outlines<'_, '_, '_>, fallback: u16) -> AutoHintCache {
        let face = Face::new(outlines).with_unicode_cmap();
        let font = outlines.font();
        let os2_italic = font.os2().map(|o| o.fs_selection() & (512 | 1) != 0);
        let italic = match (&outlines.format, os2_italic) {
            (_, Some(italic)) => italic,
            (_, None) => font.head().mac_style() & 2 != 0,
        };
        let fixed_width = font
            .table(Tag::new(b"post"))
            .and_then(|data| sofel_font::read::post::Post::new(data).ok())
            .is_some_and(|post| post.is_fixed_pitch() != 0);
        AutoHintCache {
            glyph_styles: compute_style_coverage(&face, fallback),
            fallback_style: fallback,
            default_style: 57,
            metric_slots: [u8::MAX; STYLES.len()],
            metrics: Vec::new(),
            italic,
            fixed_width,
            hints: GlyphHints::default(),
            shaping: None,
            shaping_serial: 0,
            scaled: Vec::new(),
            next_slot: 0,
            unscaled: UnscaledWork::default(),
            script_variant: None,
        }
    }

    /// Builds a cache with the requested fallback style for glyphs outside the cmap.
    pub fn new_with_properties(
        outlines: &Outlines<'_, '_, '_>,
        properties: &HintProperties,
    ) -> Result<AutoHintCache, HintPropertyError> {
        properties.validate()?;
        let fallback = properties
            .fallback_script
            .map_or(Ok(STYLE_FALLBACK), |script| {
                Self::default_style_for_script(script)
                    .ok_or(HintPropertyError::InvalidFallbackScript)
            })?;
        Ok(AutoHintCache::with_fallback(outlines, fallback))
    }

    /// The cache for a face of root ADR 0100's common face API, with the
    /// fallback style of `properties.fallback_script`: for an sfnt, the
    /// cache of [`AutoHintCache::new_with_properties`] at the default
    /// location; for Type 1, CID-keyed Type 1, Type 42, PFR and bare CFF,
    /// the style of each glyph from the Unicode charmap that the format's
    /// FreeType driver makes from glyph names or character codes (a CID
    /// face has none, so every glyph takes the fallback style), as
    /// `af_face_globals_compute_style_coverage` does without HarfBuzz.
    /// Use it with [`crate::load_face_auto_hinted`] on the same face.
    pub fn for_face(
        face: sofel_font::Face<'_>,
        properties: &HintProperties,
    ) -> Result<AutoHintCache, HintPropertyError> {
        if let sofel_font::Face::Sfnt(font) = face {
            return AutoHintCache::new_with_properties(
                &Outlines::new(font.default_instance()),
                properties,
            );
        }
        properties.validate()?;
        let fallback = properties
            .fallback_script
            .map_or(Ok(STYLE_FALLBACK), |script| {
                Self::default_style_for_script(script)
                    .ok_or(HintPropertyError::InvalidFallbackScript)
            })?;
        let glyph_styles = Face::legacy(face).map_or_else(
            || alloc::vec![fallback; usize::try_from(face.glyph_count()).unwrap_or(0)],
            |source| compute_style_coverage(&source, fallback),
        );
        Ok(AutoHintCache {
            glyph_styles,
            fallback_style: fallback,
            default_style: 57,
            metric_slots: [u8::MAX; STYLES.len()],
            metrics: Vec::new(),
            italic: legacy::italic(face),
            fixed_width: legacy::fixed_width(face),
            hints: GlyphHints::default(),
            shaping: None,
            shaping_serial: 0,
            scaled: Vec::new(),
            next_slot: 0,
            unscaled: UnscaledWork::default(),
            script_variant: None,
        })
    }

    /// Fallback style used when this cache's coverage was built.
    pub(crate) fn fallback_style(&self) -> u16 {
        self.fallback_style
    }

    /// Installs shaper results for the HarfBuzz-backed auto-hinter configuration.
    /// Returns `None` when the supplied style array has the wrong length.
    pub fn with_shaping_data(mut self, data: AutoHintShapingData) -> Option<Self> {
        if data.glyph_styles.len() != self.glyph_styles.len()
            || data
                .style_maps
                .iter()
                .any(|(_, map)| map.len() != self.glyph_styles.len())
        {
            return None;
        }
        self.glyph_styles.clone_from(&data.glyph_styles);
        self.default_style = data.default_style;
        self.shaping = Some(Arc::new(data));
        self.shaping_serial = next_shaping_serial();
        Some(self)
    }

    /// Copies the cache with one selected GSUB coverage and fallback style.
    pub(crate) fn with_script_styles(&self, fallback: u16, default: u16) -> Option<Self> {
        let raw = self
            .shaping
            .as_ref()?
            .style_maps
            .iter()
            .find(|(style, _)| *style == default)?
            .1
            .as_slice();
        #[cfg(test)]
        builds::coverage();
        let mut configured = self.clone();
        configured.script_variant = None;
        configured.glyph_styles = raw
            .iter()
            .map(|&word| {
                if word & 0x1fff == 0x1fff {
                    (word & !0x1fff) | fallback
                } else {
                    word
                }
            })
            .collect();
        configured.fallback_style = fallback;
        configured.default_style = default;
        Some(configured)
    }

    pub(crate) fn default_style(&self) -> u16 {
        self.default_style
    }

    /// The cache for the script styles `styles` (fallback, default) that
    /// differ from this cache's: the one kept for the last such styles
    /// when they are the same, else one made by `build` from this cache
    /// and kept in place of it. When `build` fails, the cache kept before
    /// stays and `None` is returned (root ADR 0172).
    pub(crate) fn script_variant(
        &mut self,
        styles: (u16, u16),
        build: impl FnOnce(&AutoHintCache) -> Option<AutoHintCache>,
    ) -> Option<&mut AutoHintCache> {
        if self
            .script_variant
            .as_ref()
            .is_none_or(|variant| variant.styles != styles)
        {
            let kept = self.script_variant.take();
            match build(self) {
                Some(cache) => {
                    self.script_variant = Some(Box::new(ScriptVariant { styles, cache }));
                }
                None => {
                    self.script_variant = kept;
                    return None;
                }
            }
        }
        self.script_variant
            .as_mut()
            .map(|variant| &mut variant.cache)
    }

    pub(crate) fn has_shaping(&self) -> bool {
        self.shaping.is_some()
    }

    /// The raw style word of `glyph` as FreeType's `glyph-to-script-map`
    /// property gives it: the low 13 bits hold the style index, then the
    /// cmap, non-base and digit flags. Styles whose metrics have failed
    /// are already moved to the dummy style.
    pub fn glyph_style(&self, glyph: GlyphId) -> Option<u16> {
        self.glyph_styles
            .get(usize::try_from(glyph.0).ok()?)
            .copied()
    }

    /// The cmap-based style words for a shaper to extend with GSUB coverage.
    pub fn glyph_styles(&self) -> &[u16] {
        &self.glyph_styles
    }
}

/// Where the automatic hinter reads a font's outlines and advances: an
/// sfnt through its [`Outlines`], or a face of another format through
/// root ADR 0100's common face (Type 1, CID-keyed Type 1, Type 42, PFR and
/// bare CFF).
#[derive(Clone, Copy)]
enum Source<'o, 'd, 'l, 's> {
    Outlines(&'o Outlines<'d, 'l, 's>),
    Legacy(sofel_font::Face<'o>),
}

/// A font as the automatic hinter queries it (`FT_Face` with its Unicode
/// charmap selected).
///
/// The Unicode subtable of an sfnt is read only when the cmap is queried
/// (root ADR 0167): the hinting of a glyph never queries it; the style
/// coverage and the metrics of a style do.
#[derive(Clone, Copy)]
struct Face<'o, 'd, 'l, 's> {
    source: Source<'o, 'd, 'l, 's>,
    shaping: Option<&'o AutoHintShapingData>,
    /// The Unicode subtable once read; `None` before.
    cmap: Option<Option<Subtable<'d>>>,
    num_glyphs: u32,
    units_per_em: i64,
}

/// An outline loaded with `FT_LOAD_NO_SCALE`.
#[derive(Clone, Debug, Default)]
struct Unscaled {
    points: Vec<Point>,
    x: Vec<i64>,
    y: Vec<i64>,
    tags: Vec<u8>,
    ends: Vec<usize>,
}

/// The work area of the unscaled loads of the style metrics: the
/// `Scratch` that reads the outline and the outline copied from it, both
/// reused from glyph to glyph (root ADR 0171).
#[derive(Clone, Debug, Default)]
struct UnscaledWork {
    scratch: Scratch,
    outline: Unscaled,
}

impl Unscaled {
    fn clear(&mut self) {
        self.points.clear();
        self.x.clear();
        self.y.clear();
        self.tags.clear();
        self.ends.clear();
    }

    /// Replaces the outline with the one that `scratch` holds.
    fn fill(&mut self, scratch: &Scratch) {
        self.clear();
        self.points.extend_from_slice(&scratch.points);
        self.x.extend(scratch.points.iter().map(|p| i64::from(p.x)));
        self.y.extend(scratch.points.iter().map(|p| i64::from(p.y)));
        self.tags.extend_from_slice(&scratch.tags);
        self.ends.extend_from_slice(&scratch.ends);
    }

    fn as_ref(&self) -> OutlineRef<'_> {
        OutlineRef {
            points: &self.points,
            tags: &self.tags,
            ends: &self.ends,
        }
    }

    /// `FT_Outline_Get_Orientation(outline) == FT_ORIENTATION_POSTSCRIPT`.
    fn postscript(&self) -> bool {
        orientation_is_postscript(&self.points, &self.ends)
    }
}

fn orientation_is_postscript(points: &[Point], ends: &[usize]) -> bool {
    let mut area: i64 = 0;
    let mut first = 0;
    for &last in ends {
        let Some(contour) = points.get(first..=last).filter(|c| !c.is_empty()) else {
            return false;
        };
        let mut prev = contour[contour.len() - 1];
        for &p in contour {
            let height = i64::from(p.y) - i64::from(prev.y);
            let width = i64::from(p.x) + i64::from(prev.x);
            area = area.wrapping_add(height.wrapping_mul(width));
            prev = p;
        }
        first = last + 1;
    }
    area > 0
}

/// The Unicode charmap the style assignment reads (see
/// [`Face::unicode_coverage`]).
enum UnicodeCoverage<'d> {
    /// The Unicode subtable of an sfnt.
    Cmap(Subtable<'d>),
    /// The pairs of the charmap of another format.
    Mappings(Vec<(u32, usize)>),
}

/// FreeType's `find_unicode_charmap`: the last valid UCS-4 subtable, else
/// the last valid Unicode subtable of another format than 14 and 15.
/// Like FreeType, which keeps only the subtables its validator accepts at
/// `FT_VALIDATE_DEFAULT`, the subtables in which
/// [`cmap::validate_subtable`] finds an error are not candidates (root
/// ADR 0175); a subtable shared by several records is validated once.
fn unicode_subtable<'d>(font: &sofel_font::Font<'d>) -> Option<Subtable<'d>> {
    let table = font.table(CMAP_TAG)?;
    let cmap = Cmap::new(table).ok()?;
    let mut checked: [Option<(u32, bool)>; 16] = [None; 16];
    let mut checked_len = 0usize;
    let mut valid = |offset: u32| {
        if let Some(&(_, is_valid)) = checked[..checked_len]
            .iter()
            .flatten()
            .find(|(o, _)| *o == offset)
        {
            return is_valid;
        }
        let mut broken = false;
        cmap::validate_subtable(table, offset, Some(font.num_glyphs()), &mut |d| {
            broken |= d.severity == Severity::Error;
        });
        let ok = !broken;
        if let Some(slot) = checked.get_mut(checked_len) {
            *slot = Some((offset, ok));
            checked_len = checked_len.saturating_add(1);
        }
        ok
    };
    let mut fallback: Option<Subtable<'d>> = None;
    for r in cmap.records().rev() {
        if !unicode(r.platform_id, r.encoding_id) {
            continue;
        }
        let Ok(s) = r.subtable() else {
            continue;
        };
        let is_ucs4 = (r.platform_id == 3 && r.encoding_id == 10)
            || (r.platform_id == 0 && r.encoding_id == 4)
            || (r.platform_id == 0 && r.encoding_id == 6 && s.format() == 13);
        let is_usable = !matches!(s.format(), 14 | 15);
        if !is_ucs4 && (!is_usable || fallback.is_some()) {
            continue;
        }
        if !valid(r.offset) {
            continue;
        }
        if is_ucs4 {
            return Some(s);
        }
        fallback = Some(s);
    }
    fallback
}

/// Whether a record of `platform` and `encoding` is a Unicode one for
/// `find_unicode_charmap`.
fn unicode(platform: u16, encoding: u16) -> bool {
    platform == 0 || platform == 2 || (platform == 3 && matches!(encoding, 1 | 10))
}

impl<'o, 'd, 'l, 's> Face<'o, 'd, 'l, 's> {
    fn new(outlines: &'o Outlines<'d, 'l, 's>) -> Self {
        let font = outlines.font();
        Face {
            source: Source::Outlines(outlines),
            shaping: None,
            cmap: None,
            num_glyphs: font.num_glyphs(),
            units_per_em: i64::from(font.units_per_em()),
        }
    }

    /// The face of another format than sfnt that FreeType's automatic
    /// hinter serves, or `None` for an sfnt, a fixed-strike face and a PFR
    /// without outlines.
    fn legacy(face: sofel_font::Face<'o>) -> Option<Self> {
        legacy::serves(face).then(|| Face {
            source: Source::Legacy(face),
            shaping: None,
            cmap: Some(None),
            num_glyphs: face.glyph_count(),
            units_per_em: legacy::units_per_em(face),
        })
    }

    /// The face with its Unicode subtable read, for the many queries of
    /// the style coverage and of the metrics of a style.
    fn with_unicode_cmap(mut self) -> Self {
        self.cmap = Some(self.unicode_cmap());
        self
    }

    /// The Unicode subtable of an sfnt; `None` for another format, whose
    /// queries the legacy face serves.
    fn unicode_cmap(&self) -> Option<Subtable<'d>> {
        self.cmap.unwrap_or_else(|| match self.source {
            Source::Outlines(outlines) => unicode_subtable(outlines.font()),
            Source::Legacy(_) => None,
        })
    }

    fn with_shaping(mut self, shaping: Option<&'o AutoHintShapingData>) -> Self {
        self.shaping = shaping;
        self
    }

    fn shaped_cluster(&self, style: usize, p: &[u8]) -> Option<&[AutoHintShapedGlyph]> {
        let len = p.iter().position(|&byte| byte == b' ').unwrap_or(p.len());
        self.shaping?
            .clusters
            .iter()
            .find(|cluster| usize::from(cluster.style) == style && cluster.text == p[..len])
            .map(|cluster| cluster.glyphs.as_slice())
    }

    /// Whether `FT_Select_Charmap(face, FT_ENCODING_UNICODE)` succeeds.
    fn has_unicode(&self) -> bool {
        match self.source {
            Source::Outlines(_) => self.unicode_cmap().is_some(),
            Source::Legacy(face) => legacy::has_unicode(face),
        }
    }

    /// The Unicode charmap that the style assignment reads; `None`
    /// without one. An sfnt's subtable is read range by range (root ADR
    /// 0175); the charmap of another format, which FreeType makes from
    /// glyph names or character codes, is listed whole as the (code
    /// point, glyph) pairs whose glyph is neither 0 nor at or above the
    /// glyph count, in code point order.
    fn unicode_coverage(&self) -> Option<UnicodeCoverage<'d>> {
        match self.source {
            Source::Outlines(_) => self.unicode_cmap().map(UnicodeCoverage::Cmap),
            Source::Legacy(face) => {
                let n = self.num_glyphs;
                let mappings: Vec<(u32, usize)> = legacy::unicode_mappings(face)?
                    .into_iter()
                    .filter(|&(_, g)| g.0 != 0 && g.0 < n)
                    .filter_map(|(c, g)| Some((c, usize::try_from(g.0).ok()?)))
                    .collect();
                #[cfg(test)]
                builds::vec_len(mappings.len());
                Some(UnicodeCoverage::Mappings(mappings))
            }
        }
    }

    /// `FT_Get_Char_Index` on the Unicode charmap.
    fn char_index(&self, c: u32) -> u32 {
        #[cfg(test)]
        builds::lookups(1);
        let glyph = match self.source {
            Source::Outlines(_) => self.unicode_cmap().and_then(|s| s.glyph(c)),
            Source::Legacy(face) => legacy::char_index(face, c),
        };
        glyph.map_or(0, |g| if g.0 < self.num_glyphs { g.0 } else { 0 })
    }

    /// `FT_Load_Glyph` with `FT_LOAD_NO_SCALE` into `scratch`.
    fn load_into(
        &self,
        glyph: GlyphId,
        scratch: &mut Scratch,
    ) -> Result<OutlineInfo, OutlineError> {
        match self.source {
            Source::Outlines(outlines) => outlines.load(glyph, Scale::Unscaled, scratch),
            Source::Legacy(face) => legacy::load_unscaled(face, glyph, scratch),
        }
    }

    /// `FT_Load_Glyph` with `FT_LOAD_NO_SCALE` into `work`, which keeps
    /// nothing of the glyph loaded before; `None` on an error.
    fn load_unscaled<'w>(&self, glyph: u32, work: &'w mut UnscaledWork) -> Option<&'w Unscaled> {
        let UnscaledWork { scratch, outline } = work;
        outline.clear();
        self.load_into(GlyphId(glyph), scratch).ok()?;
        outline.fill(scratch);
        Some(outline)
    }

    /// `FT_Get_Advance` with `FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING`.
    fn get_advance(&self, glyph: u32) -> i64 {
        match self.source {
            Source::Outlines(outlines) => outlines
                .instance()
                .ft_h_advance(GlyphId(glyph))
                .map_or(0, i64::from),
            Source::Legacy(face) => legacy::unscaled_advance(face, GlyphId(glyph)),
        }
    }

    /// The horizontal advance of the slot after `FT_Load_Glyph` with
    /// `FT_LOAD_NO_SCALE` (`slot->metrics.horiAdvance`).
    fn slot_advance(&self, glyph: GlyphId) -> i64 {
        match self.source {
            Source::Outlines(outlines) => unscaled_advance(outlines, glyph),
            Source::Legacy(face) => legacy::unscaled_advance(face, glyph),
        }
    }
}

/// `GET_UTF8_CHAR`.
fn utf8_char(p: &[u8]) -> (u32, &[u8]) {
    let Some((&b, mut rest)) = p.split_first() else {
        return (0, p);
    };
    let mut ch = u32::from(b);
    if ch >= 0x80 {
        let len = if ch < 0xE0 {
            ch &= 0x1F;
            1
        } else if ch < 0xF0 {
            ch &= 0x0F;
            2
        } else {
            ch &= 0x07;
            3
        };
        for _ in 0..len {
            let Some((&c, r)) = rest.split_first() else {
                break;
            };
            ch = (ch << 6) | u32::from(c & 0x3F);
            rest = r;
        }
    }
    (ch, rest)
}

/// `af_shaper_get_cluster` and `af_shaper_get_elem` without HarfBuzz:
/// skips spaces, reads one cluster up to the next space, and gives the
/// rest, the number of glyphs (0 for a cluster of several characters) and
/// the glyph of a single character.
fn next_cluster<'p>(
    face: &Face<'_, '_, '_, '_>,
    style: usize,
    mut p: &'p [u8],
) -> (&'p [u8], u32, u32) {
    while p.first() == Some(&b' ') {
        p = &p[1..];
    }
    if p.is_empty() {
        return (p, 0, 0);
    }
    if let Some(glyphs) = face.shaped_cluster(style, p) {
        let end = p.iter().position(|&byte| byte == b' ').unwrap_or(p.len());
        return (
            &p[end..],
            u32::try_from(glyphs.len()).unwrap_or(u32::MAX),
            glyphs.first().map_or(0, |glyph| glyph.glyph),
        );
    }
    let (ch, mut rest) = utf8_char(p);
    let mut dummy = 0;
    while !rest.is_empty() && rest[0] != b' ' {
        let (c, r) = utf8_char(rest);
        dummy = c;
        rest = r;
    }
    if dummy != 0 {
        (rest, 0, 0)
    } else {
        (rest, 1, face.char_index(ch))
    }
}

/// `af_face_globals_compute_style_coverage` without HarfBuzz.
fn compute_style_coverage(face: &Face<'_, '_, '_, '_>, fallback: u16) -> Vec<u16> {
    #[cfg(test)]
    builds::coverage();
    let n = usize::try_from(face.num_glyphs).unwrap_or(0);
    let mut gstyles = alloc::vec![STYLE_UNASSIGNED; n];
    #[cfg(test)]
    builds::vec_len(n);
    if let Some(unicode) = face.unicode_coverage() {
        // `FT_Get_Char_Index` of the first code point of a range, then
        // `FT_Get_Next_Char` up to its last.
        let each_in_range = |first: u32, last: u32, f: &mut dyn FnMut(usize)| match &unicode {
            UnicodeCoverage::Cmap(cmap) => {
                let mut pairs = cmap.mappings_in(first, last, face.num_glyphs);
                pairs
                    .by_ref()
                    .filter_map(|(_, g)| usize::try_from(g.0).ok())
                    .for_each(&mut *f);
                #[cfg(test)]
                builds::lookups(pairs.probes());
            }
            UnicodeCoverage::Mappings(mappings) => {
                let start = mappings.partition_point(|&(c, _)| c <= first);
                let head = face.char_index(first) as usize;
                (head != 0 && head < n)
                    .then_some(head)
                    .into_iter()
                    .chain(
                        mappings[start..]
                            .iter()
                            .take_while(|&&(c, _)| c <= last)
                            .map(|&(_, g)| g),
                    )
                    .for_each(f);
            }
        };
        for (ss, style) in STYLES.iter().enumerate() {
            if !style.default_coverage {
                continue;
            }
            let ss = ss as u16;
            let script = &SCRIPTS[usize::from(style.script)];
            for &(first, last) in script.ranges {
                each_in_range(first, last, &mut |g| {
                    if gstyles[g] & STYLE_MASK == STYLE_UNASSIGNED {
                        gstyles[g] = ss | HAS_CMAP_ENTRY;
                    }
                });
            }
            for &(first, last) in script.nonbase_ranges {
                each_in_range(first, last, &mut |g| {
                    if gstyles[g] & STYLE_MASK == ss {
                        gstyles[g] |= NONBASE;
                    }
                });
            }
        }
        for c in 0x30..=0x39 {
            let g = face.char_index(c) as usize;
            if g != 0 && g < n {
                gstyles[g] |= DIGIT;
            }
        }
    }
    for g in &mut gstyles {
        if *g & STYLE_MASK == STYLE_UNASSIGNED {
            *g &= !STYLE_MASK;
            *g |= fallback;
        }
    }
    gstyles
}

/// `af_*_metrics_init` for `style`, reading the unscaled outlines into
/// `work`; `None` for FreeType's internal error -1 (no blue zones).
fn init_style_metrics(
    face: &Face<'_, '_, '_, '_>,
    style: usize,
    work: &mut UnscaledWork,
) -> Option<StyleMetrics> {
    #[cfg(test)]
    builds::metrics();
    match STYLES[style].writing_system {
        WritingSystem::Dummy => Some(StyleMetrics::Dummy),
        WritingSystem::Latin => latin::metrics_init(face, style, work).map(StyleMetrics::Latin),
        WritingSystem::Cjk => Some(StyleMetrics::Cjk(cjk::metrics_init(
            face, style, true, work,
        ))),
        WritingSystem::Indic => Some(StyleMetrics::Cjk(cjk::metrics_init(
            face, style, false, work,
        ))),
    }
}

/// `af_face_globals_get_metrics`: the style of `glyph` and its unscaled
/// metrics, computed on first use.
fn style_metrics<'c>(
    cache: &'c mut AutoHintCache,
    face: &Face<'_, '_, '_, '_>,
    glyph: usize,
) -> (usize, &'c StyleMetrics) {
    const _: () = assert!(STYLES.len() < u8::MAX as usize);
    let mut style = usize::from(cache.glyph_styles[glyph] & STYLE_UNASSIGNED);
    loop {
        let slot = cache.metric_slots.get(style).copied().unwrap_or(u8::MAX);
        if usize::from(slot) < cache.metrics.len() {
            break;
        }
        let face = &face.with_unicode_cmap();
        match init_style_metrics(face, style, &mut cache.unscaled) {
            Some(m) => {
                let idx = cache.metrics.len();
                cache.metrics.push(m);
                if let (Some(dest), Ok(slot)) =
                    (cache.metric_slots.get_mut(style), u8::try_from(idx))
                {
                    *dest = slot;
                }
                break;
            }
            None => {
                // FreeType's internal error -1: no blue zones; the style's
                // glyphs move to the dummy style.
                for g in &mut cache.glyph_styles {
                    if usize::from(*g & STYLE_MASK) == style {
                        *g = STYLE_NONE_DFLT;
                    }
                }
                style = usize::from(cache.glyph_styles[glyph] & STYLE_UNASSIGNED);
            }
        }
    }
    let slot = cache.metric_slots.get(style).copied().unwrap_or(u8::MAX);
    let metrics = cache
        .metrics
        .get(usize::from(slot))
        .unwrap_or(&StyleMetrics::Dummy);
    (style, metrics)
}

/// The slot of `cache` that holds the metrics of `style` scaled by
/// `scaler`, scaled from the style's unscaled metrics when no slot holds
/// them; a new key replaces the slots in turn once all are used.
fn scaled_slot(cache: &mut AutoHintCache, style: usize, scaler: &Scaler) -> usize {
    let key = ScaleKey {
        style,
        scale: scaler.x_scale,
        ppem: scaler.x_ppem,
        render_mode: scaler.render_mode,
        increase_x_height: scaler.increase_x_height,
    };
    if let Some(slot) = cache.scaled.iter().position(|slot| slot.key == key) {
        return slot;
    }
    let slot = cache.metric_slots.get(style).copied().unwrap_or(u8::MAX);
    let mut metrics = cache
        .metrics
        .get(usize::from(slot))
        .cloned()
        .unwrap_or(StyleMetrics::Dummy);
    match &mut metrics {
        StyleMetrics::Dummy => {}
        StyleMetrics::Latin(m) => latin::metrics_scale(m, scaler),
        StyleMetrics::Cjk(m) => cjk::metrics_scale(m, scaler),
    }
    let scaled = ScaledSlot { key, metrics };
    if cache.scaled.len() < SCALED_SLOTS {
        cache.scaled.push(scaled);
        return cache.scaled.len() - 1;
    }
    let slot = cache.next_slot % SCALED_SLOTS;
    cache.scaled[slot] = scaled;
    cache.next_slot = (slot + 1) % SCALED_SLOTS;
    slot
}

fn render_mode(target: HintTarget) -> RenderMode {
    match target {
        HintTarget::Normal => RenderMode::Normal,
        HintTarget::Light => RenderMode::Light,
        HintTarget::Mono => RenderMode::Mono,
        HintTarget::Lcd => RenderMode::Lcd,
        HintTarget::VerticalLcd => RenderMode::LcdV,
    }
}

/// The horizontal advance of `FT_Load_Glyph` with `FT_LOAD_NO_SCALE`
/// (`slot->metrics.horiAdvance`): a composite glyf glyph takes the
/// phantom points of its last component with USE_MY_METRICS.
fn unscaled_advance(outlines: &Outlines<'_, '_, '_>, glyph: GlyphId) -> i64 {
    let instance = outlines.instance();
    let source = if matches!(outlines.format, Format::Glyf) && instance.location().ft_default() {
        instance.ft_metrics_glyph(glyph).unwrap_or(glyph)
    } else {
        glyph
    };
    instance.ft_h_advance(source).map_or(0, i64::from)
}

/// `af_loader_load_glyph` at `ppem` with the `target` load mode, for the
/// glyf and CFF formats of [`Outlines`].
pub(super) fn load(
    outlines: &Outlines<'_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
    cache: &mut AutoHintCache,
    scratch: &mut Scratch,
    properties: &HintProperties,
) -> Result<(OutlineInfo, i32), OutlineError> {
    let fail = |scratch: &mut Scratch, e: OutlineError| {
        scratch.clear();
        Err(e)
    };
    let font = outlines.font();
    let Ok(index) = usize::try_from(glyph.0) else {
        return fail(scratch, OutlineError::InvalidGlyphIndex);
    };
    if index >= cache.glyph_styles.len() || glyph.0 >= font.num_glyphs() {
        return fail(scratch, OutlineError::InvalidGlyphIndex);
    }
    // ftobjs.c never invokes the automatic hinter for a tricky face,
    // even with FT_LOAD_FORCE_AUTOHINT. The native driver loads it.
    // Judged lazily once per glyf Outlines (ADR 0166, ADR 0240).
    if outlines.is_glyf_tricky() {
        return outlines.load_truetype_v40(glyph, ppem, target, scratch);
    }
    if !matches!(outlines.format, Format::Glyf | Format::Cff(_)) {
        // The outline loader gives the format's error.
        outlines.load(glyph, Scale::Unscaled, scratch)?;
        return fail(scratch, OutlineError::AutoHintUnsupported);
    }
    // FreeType never auto-hints a glyph that VARC covers.
    if outlines.varc_covers(glyph) {
        return fail(scratch, OutlineError::AutoHintUnsupported);
    }
    let style = usize::from(cache.glyph_styles[index] & STYLE_UNASSIGNED);
    let style_ready = usize::from(cache.metric_slots.get(style).copied().unwrap_or(u8::MAX))
        < cache.metrics.len();
    if !style_ready {
        let shaping = cache.shaping.clone();
        let face = Face::new(outlines).with_shaping(shaping.as_deref());
        let _ = style_metrics(cache, &face, index);
    }
    let config_tag = autohint_config_tag(
        properties.increase_x_height,
        target,
        properties.autofitter,
        cache.fallback_style,
        cache.default_style,
        cache.shaping_serial,
    );
    let key = AutoHintSlotKey {
        glyph: glyph.0,
        ppem,
        target,
        config_tag,
    };
    if let Some((info, advance)) = outlines.autohint_slots.lookup_into(key, scratch) {
        #[cfg(test)]
        crate::AUTOHINT_SLOT_HITS.with(|hits| hits.set(hits.get().saturating_add(1)));
        return Ok((info, advance));
    }
    let shaping = cache.shaping.clone();
    let face = Face::new(outlines).with_shaping(shaping.as_deref());
    let (info, advance) = hint(&face, glyph, ppem, target, cache, scratch, properties)?;
    outlines.autohint_slots.store_after_first_load(
        key,
        AutoHintSlotData {
            points: &scratch.points,
            tags: &scratch.tags,
            ends: &scratch.ends,
            info,
            advance,
        },
    );
    Ok((info, advance))
}

/// `af_loader_load_glyph` for a face of root ADR 0100's common face API
/// that is not an sfnt (Type 1, CID-keyed Type 1, Type 42, PFR and bare
/// CFF), which FreeType's `FT_Load_Glyph` hands to the automatic hinter
/// with `FT_LOAD_FORCE_AUTOHINT` as it does a glyf or CFF sfnt.
pub(super) fn load_legacy(
    face: sofel_font::Face<'_>,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
    cache: &mut AutoHintCache,
    scratch: &mut Scratch,
    properties: &HintProperties,
) -> Result<(OutlineInfo, i32), OutlineError> {
    let Some(source) = Face::legacy(face) else {
        scratch.clear();
        return Err(OutlineError::AutoHintUnsupported);
    };
    let in_range = usize::try_from(glyph.0).is_ok_and(|index| index < cache.glyph_styles.len());
    if !in_range || glyph.0 >= source.num_glyphs {
        scratch.clear();
        return Err(OutlineError::InvalidGlyphIndex);
    }
    hint(&source, glyph, ppem, target, cache, scratch, properties)
}

/// The hinting of `af_loader_load_glyph` once the face is known to be
/// hinted: scales the style metrics, loads the unscaled outline, hints it
/// and computes the advance.
fn hint(
    face: &Face<'_, '_, '_, '_>,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
    cache: &mut AutoHintCache,
    scratch: &mut Scratch,
    properties: &HintProperties,
) -> Result<(OutlineInfo, i32), OutlineError> {
    let index = usize::try_from(glyph.0).map_err(|_| OutlineError::InvalidGlyphIndex)?;
    let upem = face.units_per_em;
    let scale = div_fix(i64::from(ppem) << 6, upem);
    let scaler = Scaler {
        x_scale: scale,
        y_scale: scale,
        x_delta: 0,
        y_delta: 0,
        render_mode: render_mode(target),
        flags: 0,
        x_ppem: ppem,
        increase_x_height: properties.increase_x_height,
    };
    let italic = cache.italic;
    let fixed_width = cache.fixed_width;
    let (style, _) = style_metrics(cache, face, index);
    let slot = scaled_slot(cache, style, &scaler);
    let style_class = STYLES[style];
    let top_to_bottom = SCRIPTS[usize::from(style_class.script)].top_to_bottom;
    let glyph_style = cache.glyph_styles[index];
    let AutoHintCache { hints, scaled, .. } = cache;
    let metrics = &scaled[slot].metrics;
    hints.units_per_em = upem;

    let (digits_have_same_width, metrics_scaler) = match metrics {
        StyleMetrics::Dummy => {
            hints.scaler_flags = scaler.flags;
            hints.other_flags = 0;
            hints.x_scale = scaler.x_scale;
            hints.y_scale = scaler.y_scale;
            hints.x_delta = scaler.x_delta;
            hints.y_delta = scaler.y_delta;
            (false, scaler)
        }
        StyleMetrics::Latin(m) => {
            latin::hints_init(hints, m, italic);
            (m.digits_have_same_width, m.scaler)
        }
        StyleMetrics::Cjk(m) => {
            cjk::hints_init(hints, m);
            (m.digits_have_same_width, m.scaler)
        }
    };

    let unscaled = face.load_into(glyph, scratch)?;
    if scaler.render_mode == RenderMode::Light {
        darkening::apply(
            &mut scratch.points,
            &scratch.ends,
            metrics,
            ppem,
            upem,
            scale,
            properties.autofitter,
        );
    }
    let hori_advance = face.slot_advance(glyph);

    let mut pp1x = hints.x_delta;
    let mut pp2x = mul_fix(hori_advance, hints.x_scale) + hints.x_delta;
    let cbox = if !scratch.points.is_empty() {
        let postscript = orientation_is_postscript(&scratch.points, &scratch.ends);
        let outline = OutlineRef {
            points: &scratch.points,
            tags: &scratch.tags,
            ends: &scratch.ends,
        };
        match metrics {
            StyleMetrics::Dummy => hints.reload(&outline, postscript),
            StyleMetrics::Latin(m) => latin::hints_apply(
                glyph.0,
                glyph_style & NONBASE != 0,
                hints,
                &outline,
                postscript,
                m,
                top_to_bottom,
            ),
            StyleMetrics::Cjk(m) => cjk::hints_apply(hints, &outline, postscript, m),
        }
        if scaler.render_mode != RenderMode::Light
            && hints.axis[HORZ].edges.len() > 1
            && hints.scaler_flags & SCALER_FLAG_NO_ADVANCE == 0
        {
            let axis = &hints.axis[HORZ];
            let edge1 = axis.edges[0];
            let edge2 = axis.edges[axis.edges.len() - 1];
            let old_rsb = pp2x - edge2.opos;
            let old_lsb = edge1.opos;
            let new_lsb = edge1.pos;
            let mut pp1x_uh = new_lsb - old_lsb;
            let mut pp2x_uh = edge2.pos + old_rsb;
            if old_lsb < 24 {
                pp1x_uh -= 8;
            }
            if old_rsb < 24 {
                pp2x_uh += 8;
            }
            pp1x = pix_round(pp1x_uh);
            pp2x = pix_round(pp2x_uh);
            if pp1x >= new_lsb && old_lsb > 0 {
                pp1x -= 64;
            }
            if pp2x <= edge2.pos && old_rsb > 0 {
                pp2x += 64;
            }
        } else {
            pp1x = pix_round(pp1x);
            pp2x = pix_round(pp2x);
        }
        // `af_glyph_hints_save`, with the outline moved by the first phantom
        // point, folding `control_box` into the write-back pass.
        let [cur_x, cur_y] = &hints.cur;
        let mut cbox = CBox {
            x_min: i32::MAX,
            y_min: i32::MAX,
            x_max: i32::MIN,
            y_max: i32::MIN,
        };
        for (point, (&x, &y)) in scratch.points.iter_mut().zip(cur_x.iter().zip(cur_y)) {
            let x = (x - pp1x) as i32;
            let y = y as i32;
            *point = Point { x, y };
            cbox.x_min = cbox.x_min.min(x);
            cbox.y_min = cbox.y_min.min(y);
            cbox.x_max = cbox.x_max.max(x);
            cbox.y_max = cbox.y_max.max(y);
        }
        // The tags without the bits above the point's kind.
        for tag in &mut scratch.tags {
            let kind = *tag & 3;
            *tag = if kind == 3 { 1 } else { kind };
        }
        cbox
    } else {
        CBox::default()
    };
    let mut advance = hori_advance;
    if scaler.render_mode != RenderMode::Light
        && (fixed_width || (glyph_style & DIGIT != 0 && digits_have_same_width))
    {
        advance = mul_fix(advance, metrics_scaler.x_scale);
    } else if advance != 0 {
        advance = pp2x - pp1x;
    }
    let advance = pix_round(advance);
    Ok((
        OutlineInfo {
            overlap: unscaled.overlap,
            cbox,
        },
        advance as i32,
    ))
}

/// The number of style assignments and of style metrics built on this
/// thread, in test builds only (root ADR 0172 I4). It is not a value of
/// the library, so root ADR 0003's rule against interior mutability does
/// not cover it.
#[cfg(test)]
mod builds {
    extern crate std;

    use core::cell::Cell;

    std::thread_local! {
        static COUNTS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
    }

    /// Counts one style assignment.
    pub(super) fn coverage() {
        COUNTS.with(|c| {
            let (coverage, metrics) = c.get();
            c.set((coverage.wrapping_add(1), metrics));
        });
    }

    /// Counts one style metrics.
    pub(super) fn metrics() {
        COUNTS.with(|c| {
            let (coverage, metrics) = c.get();
            c.set((coverage, metrics.wrapping_add(1)));
        });
    }

    /// The style assignments and the style metrics counted so far.
    pub(super) fn counts() -> (usize, usize) {
        COUNTS.with(Cell::get)
    }

    std::thread_local! {
        static CMAP: Cell<(u64, usize)> = const { Cell::new((0, 0)) };
    }

    /// Counts `n` codes looked up in the cmap (root ADR 0175 I1).
    pub(super) fn lookups(n: u64) {
        CMAP.with(|c| {
            let (lookups, lengths) = c.get();
            c.set((lookups.wrapping_add(n), lengths));
        });
    }

    /// Counts a `Vec` of `len` elements that the style assignment makes
    /// (root ADR 0175 I2).
    pub(super) fn vec_len(len: usize) {
        CMAP.with(|c| {
            let (lookups, lengths) = c.get();
            c.set((lookups, lengths.wrapping_add(len)));
        });
    }

    /// The codes looked up and the `Vec` elements counted so far.
    pub(super) fn cmap_counts() -> (u64, usize) {
        CMAP.with(Cell::get)
    }
}

#[cfg(test)]
mod tests;
