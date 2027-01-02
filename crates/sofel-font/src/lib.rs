//! One font, read once (ADR 0010).
//!
//! [`Font`] opens an sfnt font or a font in a TTC/OTC collection and keeps
//! what shaping and drawing share: the glyph count, the cmap subtable used
//! for characters, and the horizontal metrics. The policies for broken or
//! missing data follow HarfBuzz 15.1.0, the reference for shaping
//! (ADR 0005). `sofel-read` is re-exported as [`read`]; other crates use
//! table views through it instead of reading bytes (ADR 0003). Likewise
//! `sofel-geom` is re-exported as [`geom`] (ADR 0023).
//!
//! [`crate::var::Instance::ft_left_side_bearing`] reads the left side bearing the way
//! FreeType does for outlines instead (ADR 0018). It is ported from
//! FreeType 2.15.0 (commit 37515cf56ba3349656049edbed89ffc6f6466f2d):
//! `src/sfnt/ttmtx.c` (`tt_face_load_hhea`, `tt_face_load_hmtx`,
//! `tt_face_get_metrics`) and `src/sfnt/sfobjs.c` (`sfnt_load_face`).
//! Copyright (C) 1996-2026 by David Turner, Robert Wilhelm, and Werner
//! Lemberg. Used under the FreeType License (FTL); see
//! THIRD_PARTY_NOTICES.md.
//!
//! # Example
//!
//! Open a font, map a character to its glyph and get the advance:
//!
//! ```no_run
//! use sofel_font::Font;
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let data = std::fs::read("font.ttf")?;
//!     let font = Font::new(&data, 0)?;
//!     let glyph = font.nominal_glyph(u32::from('A')).ok_or("no glyph for A")?;
//!     println!(
//!         "glyph {} advances {} of {} units per em",
//!         glyph.0,
//!         font.default_instance().advance(glyph),
//!         font.units_per_em(),
//!     );
//!     Ok(())
//! }
//! ```

#![no_std]
#![warn(missing_docs)]
#![forbid(unsafe_code)]

extern crate alloc;

pub use sofel_geom as geom;
pub use sofel_read as read;
pub use sofel_type1::{face::Type1Face, source::Type1Source};

mod bare_cff;
mod base_sanitize;
pub mod baseline;
mod bitmap_face;
mod math_sanitize;
pub use bitmap_face::{BitmapFace, BitmapFormat};
pub use sofel_bitmapfont::BdfProperty;
mod cff;
mod cmap_index;
mod face;
pub use face::{Face, TrackKerning};
mod face_data;
pub use face_data::{FaceData, FaceError, OpenedFace};
mod face_kern;
mod ft;
mod ft_glyf;
mod ft_slot;
mod glyf_data;
mod glyf_points;
mod hb_glyf;
pub use cmap_index::CmapIndex;
pub use ft_glyf::FtAdvanceScratch;
#[doc(hidden)]
pub use glyf_points::GlyfPoints;
pub use hb_glyf::GlyphScratch;
mod hb_cff;
pub mod inspect;
pub mod jstf;
mod layout;
pub mod layout_query;
mod metrics;
mod pfr;
pub use pfr::PfrFace;
pub use sofel_pfr::{self, BitmapProgram as PfrBitmapProgram};
mod name_language;
mod names;
pub mod remap;
mod table_query;
pub use table_query::{AatSelector, AatSelectors, FeatureNameIds, GlyphClass, SizeParams};
mod tables;
pub mod validate;
pub mod var;

pub use bare_cff::BareCffFace;
pub use cff::{Cff, CffAccel, CffError, CffMatrix, CidError, PsFontInfo, Ros, Subfont, fs_type};
pub use ft::FtFaceMetrics;
pub use ft_slot::{FtCharmap, FtCharmapSource, FtGlyphMetrics, FtGlyphOutline, InvalidCharmap};
pub use hb_cff::{HbCff1, HbCff2};
pub use layout::Direction;
pub use metrics::{FontExtents, GlyphExtents, HbScale, MetricsTag};
pub use names::{GlyphNames, LangTagError, Language, NameEntry, NameLength, Names, SfntName};
pub use sofel_type1::cid::CidFace;

use core::fmt;

use sofel_read::base::Base;
use sofel_read::cmap::{Cmap, EncodingRecord, Subtable, VariantGlyph};
use sofel_read::head::Head;
use sofel_read::hhea::Hhea;
use sofel_read::hmtx::Hmtx;
use sofel_read::math::Math;
use sofel_read::maxp::Maxp;
use sofel_read::os2::Os2;
use sofel_read::post::Post;
use sofel_read::sfnt::{FontFile, Sfnt};
use sofel_read::vorg::Vorg;
use sofel_read::{CountWidth, GlyphId, ReadError, Tag, head, post};

/// Why a font could not be opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FontError {
    /// The file is not an sfnt or collection that can be read.
    Read(ReadError),
    /// The font has no readable `head` table.
    NoHead,
    /// No font with this index in the file.
    IndexOutOfRange,
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FontError::Read(e) => write!(f, "{e}"),
            FontError::NoHead => f.write_str("no readable head table"),
            FontError::IndexOutOfRange => f.write_str("no font with this index"),
        }
    }
}

impl core::error::Error for FontError {}

/// Horizontal or vertical metrics, with the counts HarfBuzz derives from
/// the data (`hb-ot-hmtx-table.hh`, `accelerator_t`).
#[derive(Clone, Copy, Debug)]
struct Metrics<'a> {
    hmtx: Option<Hmtx<'a>>,
    /// Glyphs below this have an advance in the table.
    num_bearings: u32,
    /// 0 when there is no metrics data at all.
    num_advances: u32,
}

impl<'a> Metrics<'a> {
    fn new(data: Option<&'a [u8]>, long_metrics: u32, num_glyphs: u32) -> Metrics<'a> {
        let mut len = data.map_or(0, |d| u32::try_from(d.len()).unwrap_or(u32::MAX)) & !1;
        let nlm = long_metrics.min(len / 4);
        len = len.saturating_sub(nlm.saturating_mul(4));
        let mut nb = num_glyphs.max(nlm);
        if nb.saturating_sub(nlm).saturating_mul(2) > len {
            nb = nlm.saturating_add(len / 2);
        }
        len = len.saturating_sub(nb.saturating_sub(nlm).saturating_mul(2));
        if nlm == 0 {
            nb = 0;
        }
        let num_advances = nb.saturating_add(len / 2);
        let hmtx = data
            .and_then(|d| Hmtx::new(d, nlm, nb).ok())
            .filter(|_| nlm > 0);
        Metrics {
            hmtx,
            num_bearings: nb,
            num_advances,
        }
    }

    /// HarfBuzz's pair of tables (`hb_dual_accelerator_t`): the wide
    /// tables when they give any metrics, otherwise the narrow ones. The
    /// header must pass HarfBuzz's checks (version 1, all fields
    /// present); otherwise it counts as giving no long metrics.
    fn dual_parsed(
        narrow: (Option<Hhea<'a>>, Option<&'a [u8]>),
        wide: (Option<Hhea<'a>>, Option<&'a [u8]>),
        num_glyphs: u32,
    ) -> Metrics<'a> {
        if wide.1.is_some() {
            let upper = Metrics::new(
                wide.1,
                wide.0.map_or(0, |h| h.number_of_h_metrics()),
                num_glyphs,
            );
            if upper.num_bearings != 0 {
                return upper;
            }
        }
        Metrics::new(
            narrow.1,
            narrow.0.map_or(0, |h| h.number_of_h_metrics()),
            num_glyphs,
        )
    }

    /// HarfBuzz's `get_advance_without_var_unscaled`; `default` when the
    /// table gives no advances at all.
    #[inline]
    fn advance(&self, glyph: GlyphId, default: u16) -> u16 {
        if glyph.0 < self.num_bearings {
            return self
                .hmtx
                .as_ref()
                .and_then(|h| h.advance(glyph))
                .unwrap_or(0);
        }
        if self.num_advances == 0 {
            return default;
        }
        0
    }

    /// [`Metrics::advance`] where a long metric gives it.
    #[inline]
    fn known_advance(&self, glyph: GlyphId) -> Option<u16> {
        if glyph.0 >= self.num_bearings {
            return None;
        }
        self.hmtx.as_ref()?.long_advance(glyph)
    }

    /// Gives `each` the [`Metrics::advance`] of the glyphs in order.
    #[inline]
    fn advances(&self, glyphs: impl Iterator<Item = u32>, default: u16, mut each: impl FnMut(u16)) {
        // Read once, not for every glyph.
        let metrics = *self;
        for glyph in glyphs {
            each(metrics.advance(GlyphId(glyph), default));
        }
    }

    /// HarfBuzz's `get_leading_bearing_without_var_unscaled`: 0 past
    /// the bearings.
    fn bearing(&self, glyph: GlyphId) -> i16 {
        if glyph.0 >= self.num_bearings {
            return 0;
        }
        self.hmtx
            .and_then(|h| h.left_side_bearing(glyph))
            .unwrap_or(0)
    }

    /// HarfBuzz's `has_data`.
    fn has_data(&self) -> bool {
        self.num_bearings != 0
    }
}

/// The first-match slices collected in one linear pass over `sfnt.records()`.
#[derive(Default)]
struct FontTables<'a> {
    head: Option<&'a [u8]>,
    bhed: Option<&'a [u8]>,
    maxp: Option<&'a [u8]>,
    maxp_wide: Option<&'a [u8]>,
    hhea: Option<&'a [u8]>,
    hhea_wide: Option<&'a [u8]>,
    hmtx: Option<&'a [u8]>,
    hmtx_wide: Option<&'a [u8]>,
    vhea: Option<&'a [u8]>,
    vhea_wide: Option<&'a [u8]>,
    vmtx: Option<&'a [u8]>,
    vmtx_wide: Option<&'a [u8]>,
    cmap: Option<&'a [u8]>,
    os2: Option<&'a [u8]>,
    post: Option<&'a [u8]>,
    vorg: Option<&'a [u8]>,
    base: Option<&'a [u8]>,
    math: Option<&'a [u8]>,
    glyf: Option<&'a [u8]>,
    glyf_wide: Option<&'a [u8]>,
    loca: Option<&'a [u8]>,
    loca_wide: Option<&'a [u8]>,
    cff: Option<&'a [u8]>,
    cff2: Option<&'a [u8]>,
    sbix: Option<&'a [u8]>,
    fvar: Option<&'a [u8]>,
    mvar: Option<&'a [u8]>,
    hvar: Option<&'a [u8]>,
    vvar: Option<&'a [u8]>,
    gvar: Option<&'a [u8]>,
    gvar_wide: Option<&'a [u8]>,
}

impl<'a> FontTables<'a> {
    /// Collects all tables needed by [`Font::open`] in one pass over the SFNT
    /// directory, preserving first-match semantics even when a directory is
    /// unsorted or has duplicate tags with an out-of-bounds first record.
    fn collect(sfnt: &Sfnt<'a>) -> Self {
        let mut t = Self::default();
        let mut seen = 0u32;
        let file = sfnt.file();
        const HEAD: u32 = u32::from_be_bytes(*b"head");
        const BHED: u32 = u32::from_be_bytes(*b"bhed");
        const MAXP: u32 = u32::from_be_bytes(*b"maxp");
        const MAXP_W: u32 = u32::from_be_bytes(*b"MAXP");
        const HHEA: u32 = u32::from_be_bytes(*b"hhea");
        const HHEA_W: u32 = u32::from_be_bytes(*b"HHEA");
        const HMTX: u32 = u32::from_be_bytes(*b"hmtx");
        const HMTX_W: u32 = u32::from_be_bytes(*b"HMTX");
        const VHEA: u32 = u32::from_be_bytes(*b"vhea");
        const VHEA_W: u32 = u32::from_be_bytes(*b"VHEA");
        const VMTX: u32 = u32::from_be_bytes(*b"vmtx");
        const VMTX_W: u32 = u32::from_be_bytes(*b"VMTX");
        const CMAP: u32 = u32::from_be_bytes(*b"cmap");
        const OS2: u32 = u32::from_be_bytes(*b"OS/2");
        const POST: u32 = u32::from_be_bytes(*b"post");
        const VORG: u32 = u32::from_be_bytes(*b"VORG");
        const BASE: u32 = u32::from_be_bytes(*b"BASE");
        const MATH: u32 = u32::from_be_bytes(*b"MATH");
        const GLYF: u32 = u32::from_be_bytes(*b"glyf");
        const GLYF_W: u32 = u32::from_be_bytes(*b"GLYF");
        const LOCA: u32 = u32::from_be_bytes(*b"loca");
        const LOCA_W: u32 = u32::from_be_bytes(*b"LOCA");
        const CFF: u32 = u32::from_be_bytes(*b"CFF ");
        const CFF2: u32 = u32::from_be_bytes(*b"CFF2");
        const SBIX: u32 = u32::from_be_bytes(*b"sbix");
        const FVAR: u32 = u32::from_be_bytes(*b"fvar");
        const MVAR: u32 = u32::from_be_bytes(*b"MVAR");
        const HVAR: u32 = u32::from_be_bytes(*b"HVAR");
        const VVAR: u32 = u32::from_be_bytes(*b"VVAR");
        const GVAR: u32 = u32::from_be_bytes(*b"gvar");
        const GVAR_W: u32 = u32::from_be_bytes(*b"GVAR");
        for r in sfnt.records() {
            let (bit, slot) = match r.tag.to_u32() {
                HEAD => (1 << 0, &mut t.head),
                BHED => (1 << 1, &mut t.bhed),
                MAXP => (1 << 2, &mut t.maxp),
                MAXP_W => (1 << 3, &mut t.maxp_wide),
                HHEA => (1 << 4, &mut t.hhea),
                HHEA_W => (1 << 5, &mut t.hhea_wide),
                HMTX => (1 << 6, &mut t.hmtx),
                HMTX_W => (1 << 7, &mut t.hmtx_wide),
                VHEA => (1 << 8, &mut t.vhea),
                VHEA_W => (1 << 9, &mut t.vhea_wide),
                VMTX => (1 << 10, &mut t.vmtx),
                VMTX_W => (1 << 11, &mut t.vmtx_wide),
                CMAP => (1 << 12, &mut t.cmap),
                OS2 => (1 << 13, &mut t.os2),
                POST => (1 << 14, &mut t.post),
                VORG => (1 << 15, &mut t.vorg),
                BASE => (1 << 16, &mut t.base),
                MATH => (1 << 17, &mut t.math),
                GLYF => (1 << 18, &mut t.glyf),
                GLYF_W => (1 << 19, &mut t.glyf_wide),
                LOCA => (1 << 20, &mut t.loca),
                LOCA_W => (1 << 21, &mut t.loca_wide),
                CFF => (1 << 22, &mut t.cff),
                CFF2 => (1 << 23, &mut t.cff2),
                SBIX => (1 << 24, &mut t.sbix),
                FVAR => (1 << 25, &mut t.fvar),
                MVAR => (1 << 26, &mut t.mvar),
                HVAR => (1 << 27, &mut t.hvar),
                VVAR => (1 << 28, &mut t.vvar),
                GVAR => (1 << 29, &mut t.gvar),
                GVAR_W => (1 << 30, &mut t.gvar_wide),
                _ => continue,
            };
            if seen & bit == 0 {
                seen |= bit;
                *slot = r.data(file);
            }
        }
        t
    }

    fn has_outline(&self) -> bool {
        self.glyf.is_some() || self.glyf_wide.is_some() || self.cff.is_some() || self.cff2.is_some()
    }
}

/// The horizontal metrics as FreeType reads them (`tt_face_load_hhea`,
/// `tt_face_load_hmtx`): the `hmtx` or `HMTX` bytes and
/// `numberOfHMetrics`, unchecked.
#[derive(Clone, Copy, Debug, Default)]
struct FtMetrics<'a> {
    hmtx: &'a [u8],
    long_metrics: u32,
}

impl<'a> FtMetrics<'a> {
    /// With `GLYF`, `HHEA` and `HMTX`; otherwise `hhea` and `hmtx`, or
    /// `HHEA` and `HMTX` when there is no `hhea`. Empty when the header
    /// cannot be read or the metrics table is missing (FreeType then
    /// fails to open the face).
    fn from_tables(
        tables: &FontTables<'a>,
        hhea_narrow: Option<Hhea<'a>>,
        hhea_wide: Option<Hhea<'a>>,
    ) -> FtMetrics<'a> {
        let wide = tables.glyf_wide.is_some() || tables.hhea.is_none();
        let (long_metrics, hmtx) = if wide {
            (hhea_wide.map(|h| h.number_of_h_metrics()), tables.hmtx_wide)
        } else {
            (hhea_narrow.map(|h| h.number_of_h_metrics()), tables.hmtx)
        };
        match (long_metrics, hmtx) {
            (Some(long_metrics), Some(hmtx)) => FtMetrics { hmtx, long_metrics },
            _ => FtMetrics::default(),
        }
    }

    /// `tt_face_get_metrics` for the bearing, without variations.
    fn left_side_bearing(&self, glyph: GlyphId) -> i16 {
        crate::ft::ft_metrics_bearing(self.hmtx, self.long_metrics, glyph)
    }
}

/// FreeType's `has_outline` (`sfnt_load_face`): `glyf`, `GLYF`, `CFF `
/// or `CFF2`.
fn has_outline(sfnt: &Sfnt<'_>) -> bool {
    [b"glyf", b"GLYF", b"CFF ", b"CFF2"]
        .iter()
        .any(|t| sfnt.table(Tag::new(t)).is_some())
}

static NEXT_FONT_SERIAL: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

fn next_font_serial() -> u64 {
    loop {
        let serial = NEXT_FONT_SERIAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        if serial != 0 {
            return serial;
        }
    }
}

/// A font. Built once by [`Font::new`]; immutable and cheap to copy.
#[derive(Clone, Copy, Debug)]
pub struct Font<'a> {
    sfnt: Sfnt<'a>,
    face_index: u32,
    serial: u64,
    head: Head<'a>,
    /// HarfBuzz's head: `head` when it passes `head::sanitize` (root ADR 0220).
    hb_head: Option<Head<'a>>,
    num_glyphs: u32,
    metrics: Metrics<'a>,
    vmetrics: Metrics<'a>,
    has_variable_h_extents: bool,
    ft_metrics: FtMetrics<'a>,
    cmap: Option<Subtable<'a>>,
    remap: Remap,
    uvs: Option<Subtable<'a>>,
    os2: Option<Os2<'a>>,
    hhea: Option<Hhea<'a>>,
    /// See [`metrics::hb_h_line`].
    hb_h_line: Option<[i16; 3]>,
    vhea: Option<Hhea<'a>>,
    post_data: Option<&'a [u8]>,
    vorg: Option<Vorg<'a>>,
    /// glyf and loca as FreeType's path reads them, with the formats of
    /// [`Font::head`].
    glyf: Option<glyf_data::Glyf<'a>>,
    /// glyf and loca as HarfBuzz's path reads them, with the formats of
    /// [`Font::hb_head`] (0 without it; root ADR 0220).
    hb_glyf: Option<glyf_data::Glyf<'a>>,
    /// Raw `BASE` bytes, sanitized on demand in [`Font::base`] (ADR 0017).
    base_data: Option<&'a [u8]>,
    /// `MATH`, when HarfBuzz's sanitizer keeps it (ADR 0091, ADR 0261).
    math: Option<Math<'a>>,
    /// Pre-assessed `GDEF`, `GSUB`, and `GPOS` slices cached on request (ADR 0256).
    shaping_tables: Option<ShapingTables<'a>>,
    /// Pre-opened metric and glyph variation tables (ADR 0254).
    var_tables: var::VarTables<'a>,
}

/// A Type 42 wrapper's PostScript glyph indices mapped to its embedded font.
pub mod type42;

/// The OpenType layout table whose FeatureList is queried (sofel ADR 0075).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutTable {
    /// Glyph substitution table.
    Gsub,
    /// Glyph positioning table.
    Gpos,
}

impl LayoutTable {
    fn tag(self) -> Tag {
        match self {
            Self::Gsub => Tag::new(b"GSUB"),
            Self::Gpos => Tag::new(b"GPOS"),
        }
    }
}

/// Sanitized `GDEF`, `GSUB`, and `GPOS` slices evaluated once for shaping
/// (root ADR 0244).
///
/// Keeping this [`Copy`] value avoids re-running `sanitize::assess` across
/// multiple [`ShapePlan`](https://docs.rs/sofel-shape) constructions while
/// keeping [`Font`] immutable and [`Copy`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShapingTables<'a> {
    gdef: Option<&'a [u8]>,
    gsub: Option<&'a [u8]>,
    gpos: Option<&'a [u8]>,
}

impl<'a> ShapingTables<'a> {
    /// Sanitized `GDEF` table bytes before GDEF blocklist filtering.
    pub fn gdef(&self) -> Option<&'a [u8]> {
        self.gdef
    }

    /// Sanitized `GSUB` table bytes.
    pub fn gsub(&self) -> Option<&'a [u8]> {
        self.gsub
    }

    /// Sanitized `GPOS` table bytes.
    pub fn gpos(&self) -> Option<&'a [u8]> {
        self.gpos
    }

    /// Sanitized bytes for `tag` (`GDEF`, `GSUB`, or `GPOS`), matching
    /// [`Font::shaping_table`].
    pub fn table(&self, tag: Tag) -> Option<&'a [u8]> {
        const GDEF: u32 = sofel_read::gdef::TAG.to_u32();
        const GSUB: u32 = sofel_read::gsub::TAG.to_u32();
        const GPOS: u32 = sofel_read::gpos::TAG.to_u32();
        match tag.to_u32() {
            GDEF => self.gdef,
            GSUB => self.gsub,
            GPOS => self.gpos,
            _ => None,
        }
    }
}

impl<'a> From<&Font<'a>> for ShapingTables<'a> {
    fn from(font: &Font<'a>) -> Self {
        font.shaping_tables()
    }
}

impl<'a> From<Font<'a>> for ShapingTables<'a> {
    fn from(font: Font<'a>) -> Self {
        font.shaping_tables()
    }
}

/// HarfBuzz's order of preference (`find_best_subtable`). `ANY` matches
/// every encoding.
const ANY: u16 = 0xFFFF;
const CMAP_ORDER: [(u16, u16); 11] = [
    (3, 0),
    (3, 10),
    (0, 6),
    (0, 4),
    (3, 1),
    (0, 3),
    (0, 2),
    (0, 1),
    (0, 0),
    (1, 0),
    (1, ANY),
];

/// How HarfBuzz looks characters up in the chosen subtable
/// (`cmap::accelerator_t`, ADR 0016).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Remap {
    /// As they are.
    None,
    /// A symbol font ((3, 0)): U+0000..U+00FF also as U+F000..U+F0FF.
    Symbol,
    /// A symbol font of OS/2's simplified Arabic font page.
    ArabicSimplified,
    /// A symbol font of OS/2's traditional Arabic font page.
    ArabicTraditional,
    /// (1, 0): ASCII, then Unicode converted to MacRoman.
    MacRoman,
    /// Another Macintosh encoding: ASCII only.
    Ascii,
}

/// HarfBuzz's `find_subtable`: the record that `hb_bsearch_impl` finds
/// for `key` among the `count` records in table order, comparing as
/// `EncodingRecord::cmp` does (the encoding only when the key's is not
/// [`ANY`]). `None` when no record is found or the found record's offset
/// is 0. The records need not be sorted; when they are not, the search
/// may miss a record that is there, as HarfBuzz's does (root ADR 0220).
fn find_record<'a>(c: &Cmap<'a>, count: usize, key: (u16, u16)) -> Option<EncodingRecord<'a>> {
    use core::cmp::Ordering;
    let (mut min, mut max) = (0i64, i64::try_from(count).ok()?.saturating_sub(1));
    while min <= max {
        // Both are in 0..count here, so this is HarfBuzz's unsigned mean.
        let mid = min.saturating_add(max) / 2;
        let r = c.record(usize::try_from(mid).ok()?)?;
        let order = key.0.cmp(&r.platform_id).then_with(|| {
            if key.1 == ANY {
                Ordering::Equal
            } else {
                key.1.cmp(&r.encoding_id)
            }
        });
        match order {
            Ordering::Less => max = mid.saturating_sub(1),
            Ordering::Greater => min = mid.saturating_add(1),
            Ordering::Equal => return (r.offset != 0).then_some(r),
        }
    }
    None
}

/// HarfBuzz's `find_best_subtable` (root ADR 0220): nothing for a cmap
/// whose version is not 0 (`cmap::sanitize` rejects it); otherwise the
/// first entry of [`CMAP_ORDER`] for which [`find_record`] finds a
/// record, with that record's subtable, or `None` for the subtable when
/// it cannot be read or is of format 14 or 15 (HarfBuzz does not go on
/// to other records then).
fn best_subtable<'a>(c: &Cmap<'a>) -> Option<(Option<Subtable<'a>>, (u16, u16))> {
    if c.version() != 0 {
        return None;
    }
    let count = c.records().count();
    CMAP_ORDER.iter().find_map(|&key| {
        find_record(c, count, key).map(|r| {
            let subtable = r.subtable().ok().filter(|s| !matches!(s.format(), 14 | 15));
            (subtable, key)
        })
    })
}

/// HarfBuzz's `unicode_to_macroman`. Like HarfBuzz on little-endian
/// machines, it looks up the low 16 bits of the code point (HarfBuzz
/// reads the 32-bit key through a 16-bit comparison).
fn unicode_to_macroman(c: u32) -> Option<u32> {
    let key = u16::try_from(c & 0xFFFF).ok()?;
    MACROMAN
        .binary_search_by_key(&key, |&(u, _)| u)
        .ok()
        .and_then(|i| MACROMAN.get(i))
        .map(|&(_, m)| u32::from(m))
}

/// `(Unicode, MacRoman)` of HarfBuzz's `unicode_to_macroman`, sorted.
const MACROMAN: [(u16, u8); 128] = [
    (0x00A0, 0xCA),
    (0x00A1, 0xC1),
    (0x00A2, 0xA2),
    (0x00A3, 0xA3),
    (0x00A5, 0xB4),
    (0x00A7, 0xA4),
    (0x00A8, 0xAC),
    (0x00A9, 0xA9),
    (0x00AA, 0xBB),
    (0x00AB, 0xC7),
    (0x00AC, 0xC2),
    (0x00AE, 0xA8),
    (0x00AF, 0xF8),
    (0x00B0, 0xA1),
    (0x00B1, 0xB1),
    (0x00B4, 0xAB),
    (0x00B5, 0xB5),
    (0x00B6, 0xA6),
    (0x00B7, 0xE1),
    (0x00B8, 0xFC),
    (0x00BA, 0xBC),
    (0x00BB, 0xC8),
    (0x00BF, 0xC0),
    (0x00C0, 0xCB),
    (0x00C1, 0xE7),
    (0x00C2, 0xE5),
    (0x00C3, 0xCC),
    (0x00C4, 0x80),
    (0x00C5, 0x81),
    (0x00C6, 0xAE),
    (0x00C7, 0x82),
    (0x00C8, 0xE9),
    (0x00C9, 0x83),
    (0x00CA, 0xE6),
    (0x00CB, 0xE8),
    (0x00CC, 0xED),
    (0x00CD, 0xEA),
    (0x00CE, 0xEB),
    (0x00CF, 0xEC),
    (0x00D1, 0x84),
    (0x00D2, 0xF1),
    (0x00D3, 0xEE),
    (0x00D4, 0xEF),
    (0x00D5, 0xCD),
    (0x00D6, 0x85),
    (0x00D8, 0xAF),
    (0x00D9, 0xF4),
    (0x00DA, 0xF2),
    (0x00DB, 0xF3),
    (0x00DC, 0x86),
    (0x00DF, 0xA7),
    (0x00E0, 0x88),
    (0x00E1, 0x87),
    (0x00E2, 0x89),
    (0x00E3, 0x8B),
    (0x00E4, 0x8A),
    (0x00E5, 0x8C),
    (0x00E6, 0xBE),
    (0x00E7, 0x8D),
    (0x00E8, 0x8F),
    (0x00E9, 0x8E),
    (0x00EA, 0x90),
    (0x00EB, 0x91),
    (0x00EC, 0x93),
    (0x00ED, 0x92),
    (0x00EE, 0x94),
    (0x00EF, 0x95),
    (0x00F1, 0x96),
    (0x00F2, 0x98),
    (0x00F3, 0x97),
    (0x00F4, 0x99),
    (0x00F5, 0x9B),
    (0x00F6, 0x9A),
    (0x00F7, 0xD6),
    (0x00F8, 0xBF),
    (0x00F9, 0x9D),
    (0x00FA, 0x9C),
    (0x00FB, 0x9E),
    (0x00FC, 0x9F),
    (0x00FF, 0xD8),
    (0x0131, 0xF5),
    (0x0152, 0xCE),
    (0x0153, 0xCF),
    (0x0178, 0xD9),
    (0x0192, 0xC4),
    (0x02C6, 0xF6),
    (0x02C7, 0xFF),
    (0x02D8, 0xF9),
    (0x02D9, 0xFA),
    (0x02DA, 0xFB),
    (0x02DB, 0xFE),
    (0x02DC, 0xF7),
    (0x02DD, 0xFD),
    (0x03A9, 0xBD),
    (0x03C0, 0xB9),
    (0x2013, 0xD0),
    (0x2014, 0xD1),
    (0x2018, 0xD4),
    (0x2019, 0xD5),
    (0x201A, 0xE2),
    (0x201C, 0xD2),
    (0x201D, 0xD3),
    (0x201E, 0xE3),
    (0x2020, 0xA0),
    (0x2021, 0xE0),
    (0x2022, 0xA5),
    (0x2026, 0xC9),
    (0x2030, 0xE4),
    (0x2039, 0xDC),
    (0x203A, 0xDD),
    (0x2044, 0xDA),
    (0x20AC, 0xDB),
    (0x2122, 0xAA),
    (0x2202, 0xB6),
    (0x2206, 0xC6),
    (0x220F, 0xB8),
    (0x2211, 0xB7),
    (0x221A, 0xC3),
    (0x221E, 0xB0),
    (0x222B, 0xBA),
    (0x2248, 0xC5),
    (0x2260, 0xAD),
    (0x2264, 0xB2),
    (0x2265, 0xB3),
    (0x25CA, 0xD7),
    (0xF8FF, 0xF0),
    (0xFB01, 0xDE),
    (0xFB02, 0xDF),
];

/// The (0, 5) variation sequence subtable: format 15 first, otherwise the
/// last format 14 (`find_variation_selector_subtable`). Nothing for a
/// cmap whose version is not 0 (root ADR 0220).
fn uvs_subtable<'a>(c: &Cmap<'a>) -> Option<Subtable<'a>> {
    if c.version() != 0 {
        return None;
    }
    let mut format14 = None;
    for s in c
        .records()
        .filter(|r| r.platform_id == 0 && r.encoding_id == 5)
        .filter_map(|r| r.subtable().ok())
    {
        match s.format() {
            15 => return Some(s),
            14 => format14 = Some(s),
            _ => {}
        }
    }
    format14
}

impl<'a> Font<'a> {
    /// Opens a logical face of a Portable Font Resource.
    pub fn from_pfr(data: &'a [u8], index: u32) -> Result<PfrFace<'a>, FontError> {
        PfrFace::read(data, index).map_err(FontError::Read)
    }

    /// Opens a Type 42 wrapper and its embedded sfnt.
    ///
    /// The source must outlive the returned face. Its PostScript encoding and
    /// CharStrings determine the public glyph indices.
    pub fn from_type42(
        source: &'a sofel_type1::type42::Type42Source,
        index: u32,
    ) -> Result<type42::Type42Face<'a>, FontError> {
        type42::Type42Face::new(source, index)
    }

    /// Opens font `index` of `data`: 0 for a single sfnt, any index of a
    /// collection. Reads the glyph count, picks the cmap subtables and
    /// prepares the horizontal metrics once; a missing or broken `maxp`,
    /// `hhea`, `hmtx` or `cmap` is not an error.
    ///
    /// # Errors
    ///
    /// [`FontError::Read`] if `data` is not a readable sfnt or collection
    /// (or the chosen font in it cannot be read),
    /// [`FontError::IndexOutOfRange`] if there is no font `index`, and
    /// [`FontError::NoHead`] if the font has no readable `head`.
    pub fn new(data: &'a [u8], index: u32) -> Result<Font<'a>, FontError> {
        Self::open(data, index, None)
    }

    /// Opens a shaping face. When the header is unavailable, HarfBuzz uses
    /// 1000 design units per em. Table queries still return the source bytes.
    pub fn for_shaping(data: &'a [u8], index: u32) -> Result<Self, FontError> {
        // Only the typed header view needs a default. Other tables continue
        // to be read and validated independently from the original directory.
        const HEADER: [u8; 54] = {
            let mut bytes = [0; 54];
            bytes[1] = 1;
            bytes[18] = 3;
            bytes[19] = 232;
            bytes
        };
        Self::open(data, index, Head::new(&HEADER).ok()).map(|font| font.with_shaping_tables())
    }

    fn open(data: &'a [u8], index: u32, fallback: Option<Head<'a>>) -> Result<Self, FontError> {
        let sfnt = match FontFile::new(data).map_err(FontError::Read)? {
            FontFile::Sfnt(s) if index == 0 => s,
            FontFile::Sfnt(_) => return Err(FontError::IndexOutOfRange),
            FontFile::Collection(c) if index < c.num_fonts() => {
                c.font(index).map_err(FontError::Read)?
            }
            FontFile::Collection(_) => return Err(FontError::IndexOutOfRange),
            FontFile::Dfont(d) if index < d.num_fonts() => {
                d.font(index).map_err(FontError::Read)?
            }
            FontFile::Dfont(_) => return Err(FontError::IndexOutOfRange),
        };
        let tables = FontTables::collect(&sfnt);
        // FreeType reads Apple's `bhed` instead of `head` for fonts
        // without outlines, unless they have `sbix` (sfobjs.c).
        let apple_sbit = !tables.has_outline() && tables.sbix.is_none();
        let head_view = tables.head.and_then(|d| Head::new(d).ok());
        let head = apple_sbit
            .then(|| tables.bhed.and_then(|d| Head::new(d).ok()))
            .flatten()
            .or(head_view)
            .or(fallback)
            .ok_or(FontError::NoHead)?;
        let hb_head = head_view.filter(|h| h.magic_number() == head::MAGIC_NUMBER);

        let glyphs = |data: Option<&'a [u8]>, width| {
            data.and_then(|d| Maxp::new(d, width).ok())
                .map(|m| m.num_glyphs())
        };
        let num_glyphs = glyphs(tables.maxp_wide, CountWidth::U24)
            .or_else(|| glyphs(tables.maxp, CountWidth::U16))
            .unwrap_or(0);

        let hhea_wide = tables
            .hhea_wide
            .and_then(|d| Hhea::new(d, CountWidth::U24).ok());
        let hhea_narrow = tables.hhea.and_then(|d| Hhea::new(d, CountWidth::U16).ok());
        let vhea_wide = tables
            .vhea_wide
            .and_then(|d| Hhea::new(d, CountWidth::U24).ok());
        let vhea_narrow = tables.vhea.and_then(|d| Hhea::new(d, CountWidth::U16).ok());

        let metrics = Metrics::dual_parsed(
            (hhea_narrow, tables.hmtx),
            (hhea_wide, tables.hmtx_wide),
            num_glyphs,
        );
        let vmetrics = Metrics::dual_parsed(
            (vhea_narrow, tables.vmtx),
            (vhea_wide, tables.vmtx_wide),
            num_glyphs,
        );

        let cmap_table = tables.cmap.and_then(|d| Cmap::new(d).ok());
        let best = cmap_table.as_ref().and_then(best_subtable);
        let os2_view = tables.os2.and_then(|d| Os2::new(d).ok());
        // OS2::get_font_page: the high byte of fsSelection in version 0.
        let page = os2_view
            .filter(|o| o.version() == 0)
            .map_or(0, |o| o.fs_selection() & 0xFF00);
        let remap = match best.map(|(_, k)| k) {
            Some((3, 0)) => match page {
                0 => Remap::Symbol,
                0xB200 => Remap::ArabicSimplified,
                0xB300 => Remap::ArabicTraditional,
                _ => Remap::None,
            },
            Some((1, 0)) => Remap::MacRoman,
            Some((1, _)) => Remap::Ascii,
            _ => Remap::None,
        };
        let cmap = best.and_then(|(s, _)| s);
        let uvs = cmap_table.as_ref().and_then(uvs_subtable);

        let has_variable_h_extents = tables
            .mvar
            .and_then(|data| sofel_read::mvar::Mvar::new(data).ok())
            .is_some_and(|mvar| {
                [b"hasc", b"hdsc", b"hlgp"]
                    .iter()
                    .any(|tag| mvar.find(Tag::new(tag)).is_some())
            });

        // The two glyf views differ only when the formats differ.
        let ft_formats = (head.index_to_loc_format(), head.glyph_data_format());
        let hb_formats =
            hb_head.map_or((0, 0), |h| (h.index_to_loc_format(), h.glyph_data_format()));
        let glyf = glyf_data::Glyf::from_tables(
            tables.glyf,
            tables.loca,
            tables.glyf_wide,
            tables.loca_wide,
            ft_formats,
            num_glyphs,
        );
        let hb_glyf = if hb_formats == ft_formats {
            glyf
        } else {
            glyf_data::Glyf::from_tables(
                tables.glyf,
                tables.loca,
                tables.glyf_wide,
                tables.loca_wide,
                hb_formats,
                num_glyphs,
            )
        };
        let wide_glyf = tables.glyf_wide.is_some();
        let var_tables = if tables.fvar.is_some() {
            var::VarTables::open_from_tables(
                tables.hvar,
                tables.vvar,
                tables.mvar.is_some(),
                if wide_glyf {
                    tables.gvar_wide
                } else {
                    tables.gvar
                },
                wide_glyf,
            )
        } else {
            var::VarTables::default()
        };

        let hhea = hhea_wide.or(hhea_narrow);
        let ft_metrics = FtMetrics::from_tables(&tables, hhea_narrow, hhea_wide);
        Ok(Font {
            sfnt,
            face_index: index,
            serial: next_font_serial(),
            head,
            hb_head,
            num_glyphs,
            metrics,
            vmetrics,
            has_variable_h_extents,
            ft_metrics,
            cmap,
            remap,
            uvs,
            os2: os2_view,
            hhea,
            hb_h_line: metrics::hb_h_line(os2_view, hhea),
            vhea: vhea_wide.or(vhea_narrow),
            post_data: tables.post,
            vorg: tables.vorg.and_then(|d| Vorg::new(d).ok()),
            glyf,
            hb_glyf,
            base_data: tables.base,
            math: tables
                .math
                .filter(|d| math_sanitize::sane(d))
                .and_then(|d| Math::new(d).ok()),
            shaping_tables: None,
            var_tables,
        })
    }

    /// Whether the font has outlines as FreeType decides
    /// (`sfnt_load_face`): `glyf`, `GLYF`, `CFF ` or `CFF2`, and no `CBLC`
    /// or `CBDT` (FreeType ignores the outlines of fonts with color
    /// bitmaps).
    pub fn has_outlines(&self) -> bool {
        has_outline(&self.sfnt)
            && self.sfnt.table(Tag::new(b"CBLC")).is_none()
            && self.sfnt.table(Tag::new(b"CBDT")).is_none()
    }

    /// Whether the font has embedded bitmaps: `CBLC`, `EBLC`, `bloc` or
    /// `sbix` (the tables FreeType reads strikes from).
    pub fn has_bitmaps(&self) -> bool {
        [b"CBLC", b"EBLC", b"bloc", b"sbix"]
            .iter()
            .any(|t| self.sfnt.table(Tag::new(t)).is_some())
    }

    /// Whether HarfBuzz can read vertical advances from `vmtx` or `VMTX`.
    pub fn has_vertical_metrics(&self) -> bool {
        self.vmetrics.has_data()
    }

    /// Whether vertical origins come directly from `VORG` or `vmtx` and `glyf`
    /// without querying outline extents.
    #[doc(hidden)]
    #[inline]
    pub fn has_direct_vertical_origins(&self) -> bool {
        self.vorg.is_some() || (self.vmetrics.has_data() && self.hb_glyf.is_some())
    }

    /// Internal font serial for buffer cache invalidation.
    #[doc(hidden)]
    #[inline]
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The sfnt the font was opened from: for a collection, the one font
    /// chosen by the index.
    pub fn sfnt(&self) -> Sfnt<'a> {
        self.sfnt
    }

    /// The effective header, as FreeType reads it: `bhed` first for a
    /// font without outlines or `sbix`, then `head`.
    /// [`Font::for_shaping`] supplies a default when needed.
    pub fn head(&self) -> Head<'a> {
        self.head
    }

    /// The header as HarfBuzz reads it (root ADR 0220): the `head` table
    /// (never `bhed`) when it passes HarfBuzz's `head::sanitize` (at
    /// least 54 bytes, major version 1 and `magicNumber` 0x5F0F3CF5),
    /// whichever of [`Font::new`] and [`Font::for_shaping`] opened the
    /// font. `None` otherwise: HarfBuzz then reads an all-zero header.
    pub fn hb_head(&self) -> Option<Head<'a>> {
        self.hb_head
    }

    /// `numGlyphs` of `MAXP` if present, else of `maxp`, else 0.
    pub fn num_glyphs(&self) -> u32 {
        self.num_glyphs
    }

    /// `unitsPerEm` as stored, even outside 16..=16384.
    #[inline]
    pub fn units_per_em(&self) -> u16 {
        self.head.units_per_em()
    }

    /// Pre-opened metric and glyph variation tables borrowed from this font (ADR 0254).
    #[inline]
    pub fn var_tables(&self) -> var::VarTables<'a> {
        self.var_tables
    }

    #[inline]
    pub(crate) fn var_tables_ref(&self) -> &var::VarTables<'a> {
        &self.var_tables
    }

    /// The bytes of a table.
    pub fn table(&self, tag: Tag) -> Option<&'a [u8]> {
        self.sfnt.table(tag)
    }

    /// Raw layout bytes retained by HarfBuzz's shaping-time checks.
    pub fn shaping_table(&self, tag: Tag) -> Option<&'a [u8]> {
        if let Some(tables) = self.shaping_tables {
            return tables.table(tag);
        }
        self.assess_shaping_table(tag)
    }

    fn assess_shaping_table(&self, tag: Tag) -> Option<&'a [u8]> {
        use sofel_read::layout::sanitize::{Admission, assess};
        self.table(tag)
            .filter(|d| assess(tag, Some(d)) == Admission::Accepted)
    }

    /// Evaluates `GDEF`, `GSUB`, and `GPOS` admission once and returns a
    /// [`Copy`] handle for reuse across multiple shaping plans (root ADR 0244).
    pub fn shaping_tables(&self) -> ShapingTables<'a> {
        use sofel_read::layout::sanitize::{Admission, assess};

        if let Some(tables) = self.shaping_tables {
            return tables;
        }
        let file = self.sfnt.file();
        let mut gdef_raw = None;
        let mut gsub_raw = None;
        let mut gpos_raw = None;
        let mut seen = 0u8;
        const GDEF: u32 = sofel_read::gdef::TAG.to_u32();
        const GSUB: u32 = sofel_read::gsub::TAG.to_u32();
        const GPOS: u32 = sofel_read::gpos::TAG.to_u32();
        for record in self.sfnt.records() {
            match record.tag.to_u32() {
                GDEF if seen & 1 == 0 => {
                    seen |= 1;
                    gdef_raw = record.data(file);
                }
                GSUB if seen & 2 == 0 => {
                    seen |= 2;
                    gsub_raw = record.data(file);
                }
                GPOS if seen & 4 == 0 => {
                    seen |= 4;
                    gpos_raw = record.data(file);
                }
                _ => continue,
            }
            if seen == 0b111 {
                break;
            }
        }
        ShapingTables {
            gdef: gdef_raw
                .filter(|d| assess(sofel_read::gdef::TAG, Some(d)) == Admission::Accepted),
            gsub: gsub_raw
                .filter(|d| assess(sofel_read::gsub::TAG, Some(d)) == Admission::Accepted),
            gpos: gpos_raw
                .filter(|d| assess(sofel_read::gpos::TAG, Some(d)) == Admission::Accepted),
        }
    }

    /// Evaluates `GDEF`, `GSUB`, and `GPOS` admission once and embeds the
    /// result inside a copied [`Font`] so repeated [`Self::shaping_tables`]
    /// and [`Self::shaping_table`] calls skip `sanitize::assess` (ADR 0256).
    #[must_use]
    pub fn with_shaping_tables(&self) -> Self {
        if self.shaping_tables.is_some() {
            return *self;
        }
        Self {
            shaping_tables: Some(self.shaping_tables()),
            ..*self
        }
    }

    /// Copy a page of FeatureList tags in record order, preserving duplicates.
    /// Returns `(written, total)`; a missing or rejected table is empty.
    pub fn feature_tags(&self, table: LayoutTable, start: u32, out: &mut [Tag]) -> (usize, usize) {
        let Some(features) = self
            .shaping_table(table.tag())
            .and_then(|data| sofel_read::layout::LayoutTable::new(data).ok())
            .and_then(|layout| layout.feature_list().ok().flatten())
        else {
            return (0, 0);
        };
        let total = features.len();
        let start = usize::try_from(start).unwrap_or(usize::MAX).min(total);
        let mut written = 0usize;
        for (dest, index) in out.iter_mut().zip(start..total) {
            let Some(tag) = features.tag(index) else {
                break;
            };
            *dest = tag;
            written = written.saturating_add(1);
        }
        (written, total)
    }

    /// The glyph for a character, from the chosen cmap subtable (in
    /// HarfBuzz's order of preference, `find_best_subtable`), looked up
    /// as HarfBuzz does (ADR 0016). As in HarfBuzz (root ADR 0220), a
    /// cmap whose version is not 0 maps nothing, and each entry of the
    /// order finds one encoding record by HarfBuzz's binary search over
    /// the records in table order, so an unsorted record array can hide
    /// a record; a found record with offset 0 counts as not found, and
    /// the first record found is used even when its subtable cannot be
    /// read or is of format 14 or 15 (then nothing is mapped). Formats
    /// 4, 12 and 13 also search their segments or groups by HarfBuzz's
    /// binary search (`hb_bsearch_impl`) in stored order (root ADR 0237).
    /// In a symbol font ((3, 0)), a
    /// character without a glyph is looked up again as U+F000 + c for
    /// U+0000..U+00FF, or through HarfBuzz's Arabic PUA maps when OS/2's
    /// font page is simplified or traditional Arabic; with (1, 0),
    /// characters past ASCII are converted to MacRoman; with other
    /// Macintosh encodings only ASCII is looked up. Glyph ids not below
    /// the glyph count count as unmapped (ADR 0010). `None` also when the
    /// font has no usable subtable.
    pub fn nominal_glyph(&self, c: u32) -> Option<GlyphId> {
        self.lookup(c).filter(|g| g.0 < self.num_glyphs)
    }

    /// The glyph for a character as HarfBuzz's `hb_font_get_nominal_glyph`
    /// with the `ot` font functions gives it, for shaping (ADR 0020):
    /// [`Font::nominal_glyph`] (with its cmap version check and binary
    /// search of the records and subtable segments/groups, root ADR 0220,
    /// root ADR 0237) with every glyph id the
    /// subtable gives,
    /// glyph ids not below the glyph count included (their advances are
    /// 0 and they have no outlines), and nothing from subtables of
    /// formats 2 and 8, which HarfBuzz does not look up
    /// (`CmapSubtable::get_glyph`).
    pub fn nominal_glyph_raw(&self, c: u32) -> Option<GlyphId> {
        if matches!(self.cmap.map(|s| s.format()), Some(2 | 8)) {
            return None;
        }
        self.lookup(c)
    }

    /// The lookup of [`Font::nominal_glyph`], before the glyph count.
    fn lookup(&self, c: u32) -> Option<GlyphId> {
        let s = self.cmap?;
        let again = |m: u32| (m != 0).then(|| s.glyph_hb(m)).flatten();
        match self.remap {
            Remap::None => s.glyph_hb(c),
            Remap::Symbol => s
                .glyph_hb(c)
                .or_else(|| (c <= 0xFF).then(|| s.glyph_hb(0xF000 | c)).flatten()),
            Remap::ArabicSimplified => s
                .glyph_hb(c)
                .or_else(|| again(tables::arabic_pua::simp_map(c))),
            Remap::ArabicTraditional => s
                .glyph_hb(c)
                .or_else(|| again(tables::arabic_pua::trad_map(c))),
            Remap::MacRoman => (c < 0x80)
                .then(|| s.glyph_hb(c))
                .flatten()
                .or_else(|| unicode_to_macroman(c).and_then(|m| s.glyph_hb(m))),
            Remap::Ascii => (c < 0x80).then(|| s.glyph_hb(c)).flatten(),
        }
    }

    /// `BASE`, when HarfBuzz's sanitizer keeps it (ADR 0017).
    pub(crate) fn base(&self) -> Option<Base<'a>> {
        self.base_data
            .filter(|d| base_sanitize::sane(d))
            .and_then(|d| Base::new(d).ok())
    }

    /// `post` (versions 1.0, 2.0, and 3.0).
    pub(crate) fn post(&self) -> Option<Post<'a>> {
        self.post_data.and_then(|d| Post::new(d).ok()).filter(|p| {
            matches!(
                p.version(),
                post::VERSION_1 | post::VERSION_2 | post::VERSION_3
            )
        })
    }

    /// The glyph for the variation sequence `c` + `selector`, from the
    /// (0, 5) subtable: format 15 if present, else the last format 14,
    /// the records read in table order without a binary search. A cmap
    /// whose version is not 0 maps nothing (root ADR 0220). A default
    /// variation falls back to [`Font::nominal_glyph`]'s subtable; glyph
    /// ids not below the glyph count count as unmapped.
    pub fn variation_glyph(&self, c: u32, selector: u32) -> Option<GlyphId> {
        match self.uvs?.variant(c, selector)? {
            VariantGlyph::Default => self.lookup(c),
            VariantGlyph::Glyph(g) => Some(g),
        }
        .filter(|g| g.0 < self.num_glyphs)
    }

    /// [`Font::variation_glyph`] with every glyph id, as HarfBuzz's
    /// `hb_font_get_variation_glyph` gives it (see
    /// [`Font::nominal_glyph_raw`]); nothing for a cmap whose version is
    /// not 0 (root ADR 0220).
    pub fn variation_glyph_raw(&self, c: u32, selector: u32) -> Option<GlyphId> {
        match self.uvs?.variant(c, selector)? {
            VariantGlyph::Default => self.nominal_glyph_raw(c),
            VariantGlyph::Glyph(g) => Some(g),
        }
    }

    /// `unitsPerEm` as HarfBuzz uses it (`hb_face_get_upem`): that of
    /// [`Font::hb_head`], or 1000 when there is no such header or its
    /// value is outside 16..=16384 (root ADR 0220).
    #[inline]
    pub fn hb_units_per_em(&self) -> u16 {
        self.hb_head
            .map(|h| h.units_per_em())
            .filter(|upem| (16..=16384).contains(upem))
            .unwrap_or(1000)
    }

    /// The `OS/2` table, if it can be read (ADR 0016).
    pub fn os2(&self) -> Option<Os2<'a>> {
        self.os2
    }

    /// The embedding permissions, as FreeType's `FT_Get_FSType_Flags`
    /// gives them for sfnt fonts: `fsType` of `OS/2`, or 0 when the
    /// table cannot be read or its version is 0xFFFF (FreeType's mark of
    /// a missing table).
    pub fn fs_type(&self) -> u16 {
        self.os2
            .filter(|o| o.version() != 0xFFFF)
            .map_or(0, |o| o.fs_type())
    }
}
