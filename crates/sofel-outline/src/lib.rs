//! Glyph outlines from `glyf` and `GLYF`, the same as FreeType's without
//! hinting (ADR 0011).
//!
//! Ported from FreeType 2.15.0 (commit 37515cf56ba3349656049edbed89ffc6f6466f2d):
//! `src/truetype/ttgload.c` (`load_truetype_glyph`,
//! `TT_Process_Simple_Glyph`, `TT_Process_Composite_Component`),
//! `src/truetype/ttpload.c` (`tt_face_get_location`, `tt_face_load_loca`)
//! and `src/base/ftoutln.c` (`FT_Outline_Decompose`,
//! `FT_Outline_Get_CBox`). Copyright (C) 1996-2026 by David Turner,
//! Robert Wilhelm, and Werner Lemberg. Used under the FreeType License
//! (FTL); see THIRD_PARTY_NOTICES.md.
//!
//! Like FreeType, the loaded outline is moved left by phantom point 1,
//! `pp1.x = xMin - leftSideBearing` scaled like the points (ADR 0018).
//! Variable glyf outlines and all four phantom points follow ADR 0027;
//! [`Outlines::load_truetype_v35`] applies native TrueType hinting at a square pixel size.
//!
//! CFF and CFF2 outlines (ADR 0021) are ported from FreeType 2.15.0's
//! `src/psaux/psft.c` (the builder callbacks), `src/psaux/psobjs.c`
//! (`ps_builder_*`) and `src/cff/cffgload.c` (`cff_slot_load`); the
//! charstrings themselves are decoded by `sofel_read::cff::charstring`.
//! The Adobe files carry a patent license besides the FTL; see
//! THIRD_PARTY_NOTICES.md.
//!
//! `sofel-font` is re-exported as [`font`], through which `sofel-color`
//! uses fonts (ADR 0023).
//!
//! Points are in font units ([`Scale::Unscaled`]) or 26.6 fixed point
//! ([`Scale::Scaled`]), with y growing upwards as in the font.
//!
//! # Example
//!
//! Draw the outline of `A` at 16 pixels per em with an [`FnPen`]:
//!
//! ```no_run
//! use sofel_font::Font;
//! use sofel_geom::{Command, FnPen};
//! use sofel_outline::{Scale, Scratch, draw};
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let data = std::fs::read("font.ttf")?;
//!     let font = Font::new(&data, 0)?;
//!     let glyph = font.nominal_glyph(u32::from('A')).ok_or("no glyph for A")?;
//!
//!     // Keep the Scratch and reuse it for the next glyphs.
//!     let mut scratch = Scratch::default();
//!     let mut commands: Vec<Command> = Vec::new();
//!     let info = draw(
//!         font.default_instance(),
//!         glyph,
//!         Scale::pixels(&font, 16, 16),
//!         &mut scratch,
//!         &mut FnPen(|c| commands.push(c)),
//!     )?;
//!     println!("{} commands, control box {:?}", commands.len(), info.cbox);
//!     Ok(())
//! }
//! ```
//!
//! [`FnPen`]: sofel_geom::FnPen

#![no_std]
#![warn(missing_docs)]
#![deny(unsafe_code)]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod autofit;
mod hint_properties;
pub use hint_properties::{HintProperties, HintPropertyError, PostScriptHintProperties};
mod hb_cff;
mod pfr;
pub use pfr::draw_pfr;
mod type1;
mod type1_darkening;
mod type1_limits;
pub use type1::{draw_type1, draw_type1_native, draw_type1_native_with_properties};
#[cfg(test)]
mod adr0179_tests;
mod hb_draw;
mod outline_limits;
use outline_limits::Limit;
mod ps_native;
mod slot_synth;
mod stroke;
mod stroke_border;
mod stroke_line;
mod stroke_trig;
mod tt_hint;
mod tt_policy;
#[allow(unsafe_code)]
// Owns atomically published size preparations (root ADR 0144) and keyed glyph slot caches (root ADR 0422, root ADR 0428, root ADR 0442).
mod tt_prepared;
mod type1_cid;
pub use autofit::{
    AutoHintCache, AutoHintShapedCluster, AutoHintShapedGlyph, AutoHintShapingData,
    AutoHintStyleSpec,
};
pub use tt_hint::HintTarget;
mod varc_draw;

pub use sofel_font as font;

pub use hb_cff::{HbExtents, cff1_extents, cff2_extents, cff2_extents_at};
pub use slot_synth::SlotMetrics;
pub use sofel_geom::FloatCommand as HbOutlineCommand;
pub use stroke::{StrokeBorder, StrokeError, StrokeJoin, StrokeStyle};
pub use type1_cid::{draw_cid, draw_cid_native, draw_cid_native_with_properties};

use alloc::{boxed::Box, sync::Arc, vec, vec::Vec};
use core::fmt;
use tricky_cache::TrickyCache;
use tt_prepared::{
    AutoHintSlotCache, CffAccelSlot, NativeHintedSlotCache, NativePreparation, NativeSizeCache,
    NativeSlotData, PreparedLocationSlot,
};

use sofel_font::read::cff::charstring::Work;
use sofel_font::read::glyf::{self, Component, Glyph, SCALED_COMPONENT_OFFSET, USE_MY_METRICS};
use sofel_font::read::loca::{self, Loca};
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::Instance;
use sofel_font::var::gvar::{self, FtScratch};
use sofel_font::{Cff, CffAccel, CffError, Font, FtGlyphMetrics, FtGlyphOutline};
use sofel_geom::{Fixed, Matrix, Pen, Point, div_fix, mul_fix, transform, vector_length};

/// How to scale font units.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scale {
    /// Keep font units (`FT_LOAD_NO_SCALE`).
    Unscaled,
    /// Multiply x and y by these 16.16 factors with `FT_MulFix`, giving
    /// 26.6 coordinates (FreeType's `x_scale` and `y_scale`).
    Scaled {
        /// The horizontal factor, 16.16.
        x: Fixed,
        /// The vertical factor, 16.16.
        y: Fixed,
    },
}

impl Scale {
    /// The scale `FT_Set_Pixel_Sizes` sets: `FT_DivFix(ppem << 6, unitsPerEm)`
    /// for each axis, not rounded (as `FT_LOAD_NO_HINTING` uses it).
    pub fn pixels(font: &Font<'_>, x_ppem: u16, y_ppem: u16) -> Scale {
        let upem = i32::from(font.units_per_em());
        let s = |ppem: u16| Fixed(div_fix(i32::from(ppem).saturating_mul(64), upem));
        Scale::Scaled {
            x: s(x_ppem),
            y: s(y_ppem),
        }
    }
}

/// Hinting engine selected when loading an outline at a pixel size.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HintMode {
    /// Keep the outline unhinted.
    None,
    /// Use FreeType's TrueType v35 interpreter.
    NativeV35,
    /// Use FreeType's TrueType v40 interpreter.
    NativeV40,
    /// Use the automatic hinter.
    Auto,
}

/// The smallest box holding every point, off-curve ones included
/// (`FT_Outline_Get_CBox`); all zero for an empty outline. In the unit of
/// the points: font units or 26.6, y up.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CBox {
    /// The smallest x.
    pub x_min: i32,
    /// The smallest y.
    pub y_min: i32,
    /// The largest x.
    pub x_max: i32,
    /// The largest y.
    pub y_max: i32,
}

/// The first `n` entries of `buffer`, which grows to hold them. What they
/// hold is left over from earlier glyphs.
fn room<T: Copy + Default>(buffer: &mut Vec<T>, n: usize) -> &mut [T] {
    if buffer.len() < n {
        buffer.resize(n, T::default());
    }
    buffer.get_mut(..n).unwrap_or(&mut [])
}

/// FreeType's tag of a point with glyf flag `flag`.
fn point_tag(flag: u8, extended: bool) -> u8 {
    (flag & glyf::ON_CURVE)
        | if extended && flag & glyf::CUBIC != 0 {
            TAG_CUBIC
        } else {
            0
        }
}

/// What [`draw`] found besides the commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct OutlineInfo {
    /// FreeType's `FT_OUTLINE_OVERLAP`: a simple glyph whose first point
    /// has OVERLAP_SIMPLE, or a first component with OVERLAP_COMPOUND.
    pub overlap: bool,
    /// The control box of the loaded points, after the move by phantom
    /// point 1 and before any offset or multiplier given to
    /// [`Scratch::decompose`].
    pub cbox: CBox,
}

/// Why a glyph's outline could not be loaded or decomposed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OutlineError {
    /// The glyph id is not below the glyph count.
    InvalidGlyphIndex,
    /// The font has no glyf and loca (or GLYF and LOCA), or its loca
    /// format is unknown.
    NoGlyphData,
    /// A glyph's data is broken, or the points cannot form contours.
    InvalidOutline,
    /// A composite glyph is broken, recursive, or too deep.
    InvalidComposite,
    /// The font has no outline table this crate reads: an `OTTO` font
    /// without `CFF ` or `CFF2`, which FreeType cannot open (ADR 0021).
    UnsupportedFormat,
    /// The CFF or CFF2 table cannot be opened ([`Cff::new`] fails; FreeType
    /// cannot open the face).
    InvalidCff,
    /// A charstring cannot be decoded, or its Font DICT cannot be read.
    InvalidCharString,
    /// The automatic hinter does not handle this glyph: FreeType never
    /// auto-hints a glyph that VARC covers, and only glyf and CFF
    /// outlines are read through [`Outlines`].
    AutoHintUnsupported,
    /// The supplied module properties are invalid.
    InvalidHintProperties,
}

impl fmt::Display for OutlineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            OutlineError::InvalidGlyphIndex => "glyph id out of range",
            OutlineError::NoGlyphData => "no glyf and loca tables",
            OutlineError::InvalidOutline => "invalid outline",
            OutlineError::InvalidComposite => "invalid composite glyph",
            OutlineError::UnsupportedFormat => "no outline table",
            OutlineError::InvalidCff => "invalid CFF table",
            OutlineError::InvalidCharString => "invalid charstring",
            OutlineError::InvalidHintProperties => "invalid hint properties",
            OutlineError::AutoHintUnsupported => {
                "automatic hinting for this glyph is not implemented"
            }
        })
    }
}

impl core::error::Error for OutlineError {}

/// The work area of [`draw`] and [`load`]: the points, tags and contour
/// ends of the last loaded glyph, and the composite stack. The caller
/// owns it; keep one and reuse it across glyphs so its buffers are
/// allocated once. Each [`load`] clears it first, and a failed load
/// leaves it empty.
#[derive(Clone, Debug, Default)]
pub struct Scratch {
    points: Vec<Point>,
    /// FreeType's tags: bit 0 on-curve, bit 1 cubic.
    tags: Vec<u8>,
    /// The index of the last point of each contour.
    ends: Vec<usize>,
    components: Vec<Component>,
    /// Glyph ids of the composites being loaded, for cycle detection.
    stack: Vec<u32>,
    /// The component edges the current glyf load has followed (root ADR
    /// 0179).
    edges: usize,
    /// The limit that stopped the last load, if any (root ADR 0179).
    limit: Option<Limit>,
    /// The work area of the Type 2 charstring decoder (ADR 0021).
    cff: Work,
    plain: cff::PlainWork,
    /// The stems and hint maps of the CFF hinter (sofel ADR 0064), made
    /// at the first hinted CFF load.
    cff_hints: Option<alloc::boxed::Box<sofel_font::read::cff::charstring::HintWork>>,
    /// Recorded un-darkened CFF path ops for single-pass reverse-winding replay (ADR 0254).
    darkening_tape: cff::DarkeningTape,
    /// The points of the simple glyph being read, unscaled.
    simple: sofel_font::GlyfPoints,
    /// The points of the simple glyph that [`Outlines::draw`] reads; as
    /// long as the longest one so far.
    decoded: Vec<Point>,
    /// FreeType's reusable gvar buffers.
    gvar: FtScratch,
    /// FreeType's four phantom points for the current glyph.
    phantoms: [Point; 4],
    /// Reusable TrueType glyph-hinting buffers (root ADR 0250).
    tt_hint: tt_hint::Work,
    /// What `cff_slot_load` keeps of the last CFF glyph for its metrics:
    /// the charstring's width (16.16), the subfont's matrix and the
    /// scale (sofel ADR 0103).
    cff_slot: Option<(i32, sofel_font::CffMatrix, (i64, i64))>,
    /// Bounded cache of unhinted simple child glyphs decoded during composites (root ADR 0450).
    composite_cache: Option<Box<CompositeChildCache>>,
}

const COMPOSITE_CACHE_BUCKETS: usize = 512;
const COMPOSITE_CACHE_WAYS: usize = 2;
const COMPOSITE_PT_ARENA_CAP: usize = 16_384;
const COMPOSITE_END_ARENA_CAP: usize = 4_096;

#[derive(Clone, Copy, Debug)]
struct CompositeChildSlot {
    pt_offset: u64,
    end_offset: u64,
    glyph: u32,
    pp1_x: i32,
    n_points: u16,
    n_contours: u16,
    has_pp1: bool,
    overlap: bool,
}

impl CompositeChildSlot {
    const EMPTY: Self = Self {
        pt_offset: u64::MAX,
        end_offset: u64::MAX,
        glyph: 0,
        pp1_x: 0,
        n_points: 0,
        n_contours: 0,
        has_pp1: false,
        overlap: false,
    };
}

#[derive(Clone, Debug)]
struct CompositeChildCache {
    font_serial: u64,
    extended: bool,
    has_hvar: bool,
    is_raw: bool,
    is_default: bool,
    scale: Scale,
    coords_inline: [i32; 16],
    coords_len: u8,
    coords_extra: Vec<i32>,
    pt_head: u64,
    end_head: u64,
    slots: Box<[[CompositeChildSlot; COMPOSITE_CACHE_WAYS]]>,
    points: Box<[Point]>,
    tags: Box<[u8]>,
    ends: Box<[u16]>,
}

impl CompositeChildCache {
    #[cold]
    fn new() -> Box<Self> {
        Box::new(Self {
            font_serial: 0,
            extended: false,
            has_hvar: false,
            is_raw: false,
            is_default: true,
            scale: Scale::Unscaled,
            coords_inline: [0; 16],
            coords_len: 0,
            coords_extra: Vec::new(),
            pt_head: 0,
            end_head: 0,
            slots: vec![[CompositeChildSlot::EMPTY; COMPOSITE_CACHE_WAYS]; COMPOSITE_CACHE_BUCKETS]
                .into_boxed_slice(),
            points: vec![Point::default(); COMPOSITE_PT_ARENA_CAP].into_boxed_slice(),
            tags: vec![0; COMPOSITE_PT_ARENA_CAP].into_boxed_slice(),
            ends: vec![0; COMPOSITE_END_ARENA_CAP].into_boxed_slice(),
        })
    }

    #[inline]
    fn bucket(glyph: u32) -> usize {
        let mixed = (glyph.wrapping_mul(0x9E37_79B1) >> 23) & 0x1ff;
        usize::try_from(mixed).unwrap_or(0)
    }

    #[inline]
    fn invalidate(&mut self) {
        if self.pt_head > u64::MAX / 2 || self.end_head > u64::MAX / 2 {
            self.slots
                .fill([CompositeChildSlot::EMPTY; COMPOSITE_CACHE_WAYS]);
            self.pt_head = 0;
            self.end_head = 0;
        } else {
            self.pt_head = self.pt_head.wrapping_add(
                u64::try_from(COMPOSITE_PT_ARENA_CAP)
                    .unwrap_or(0)
                    .wrapping_add(1),
            );
            self.end_head = self.end_head.wrapping_add(
                u64::try_from(COMPOSITE_END_ARENA_CAP)
                    .unwrap_or(0)
                    .wrapping_add(1),
            );
        }
    }

    #[inline]
    fn coords_match(&self, ctx: &Context<'_, '_, '_>) -> bool {
        if let Some(raw) = ctx.raw_coords {
            if self.coords_len <= 16 {
                self.coords_inline.get(..usize::from(self.coords_len)) == Some(raw)
            } else {
                self.coords_extra.as_slice() == raw
            }
        } else {
            let ft = ctx.location.ft_coords();
            let stored = if self.coords_len <= 16 {
                self.coords_inline.get(..usize::from(self.coords_len))
            } else {
                Some(self.coords_extra.as_slice())
            };
            stored.is_some_and(|s| s.len() == ft.len() && s.iter().zip(ft).all(|(&a, &b)| a == b.0))
        }
    }

    fn prepare_context(&mut self, ctx: &Context<'_, '_, '_>) {
        let font_serial = ctx.font.serial();
        let is_raw = ctx.raw_coords.is_some();
        let is_default = ctx.is_default();
        if self.font_serial == font_serial
            && self.extended == ctx.extended
            && self.has_hvar == ctx.has_hvar
            && self.is_raw == is_raw
            && self.is_default == is_default
            && self.scale == ctx.scale
            && (is_default || self.coords_match(ctx))
        {
            return;
        }
        self.font_serial = font_serial;
        self.extended = ctx.extended;
        self.has_hvar = ctx.has_hvar;
        self.is_raw = is_raw;
        self.is_default = is_default;
        self.scale = ctx.scale;
        if !is_default {
            if let Some(raw) = ctx.raw_coords {
                if let Ok(len) = u8::try_from(raw.len())
                    && len <= 16
                {
                    self.coords_len = len;
                    if let Some(dst) = self.coords_inline.get_mut(..usize::from(len)) {
                        dst.copy_from_slice(raw);
                    }
                    self.coords_extra.clear();
                } else {
                    self.coords_len = u8::MAX;
                    self.coords_extra.clear();
                    self.coords_extra.extend_from_slice(raw);
                }
            } else {
                let ft = ctx.location.ft_coords();
                if let Ok(len) = u8::try_from(ft.len())
                    && len <= 16
                {
                    self.coords_len = len;
                    if let Some(dst) = self.coords_inline.get_mut(..usize::from(len)) {
                        for (d, &c) in dst.iter_mut().zip(ft) {
                            *d = c.0;
                        }
                    }
                    self.coords_extra.clear();
                } else {
                    self.coords_len = u8::MAX;
                    self.coords_extra.clear();
                    self.coords_extra.extend(ft.iter().map(|c| c.0));
                }
            }
        } else {
            self.coords_len = 0;
            self.coords_extra.clear();
        }
        self.invalidate();
    }

    #[inline]
    fn is_valid_slot(&self, slot: &CompositeChildSlot) -> bool {
        let pt_ok = self
            .pt_head
            .checked_sub(slot.pt_offset)
            .is_some_and(|age| age <= u64::try_from(COMPOSITE_PT_ARENA_CAP).unwrap_or(0));
        let end_ok = self
            .end_head
            .checked_sub(slot.end_offset)
            .is_some_and(|age| age <= u64::try_from(COMPOSITE_END_ARENA_CAP).unwrap_or(0));
        pt_ok && end_ok
    }

    #[inline]
    fn lookup(&self, glyph: u32, need_metrics: bool) -> Option<CompositeChildSlot> {
        let bucket = self.slots.get(Self::bucket(glyph))?;
        bucket
            .iter()
            .find(|&&slot| {
                slot.glyph == glyph && self.is_valid_slot(&slot) && (!need_metrics || slot.has_pp1)
            })
            .copied()
    }

    #[inline]
    fn slices(&self, slot: CompositeChildSlot) -> Option<(&[Point], &[u8], &[u16])> {
        let pt_mask = u64::try_from(COMPOSITE_PT_ARENA_CAP)
            .ok()?
            .saturating_sub(1);
        let end_mask = u64::try_from(COMPOSITE_END_ARENA_CAP)
            .ok()?
            .saturating_sub(1);
        let pt_start = usize::try_from(slot.pt_offset & pt_mask).ok()?;
        let pt_end = pt_start.checked_add(usize::from(slot.n_points))?;
        let end_start = usize::try_from(slot.end_offset & end_mask).ok()?;
        let end_end = end_start.checked_add(usize::from(slot.n_contours))?;
        let pts = self.points.get(pt_start..pt_end)?;
        let tgs = self.tags.get(pt_start..pt_end)?;
        let ends = self.ends.get(end_start..end_end)?;
        Some((pts, tgs, ends))
    }

    #[allow(clippy::too_many_arguments)]
    fn insert(
        &mut self,
        glyph: u32,
        base: usize,
        pts: &[Point],
        tgs: &[u8],
        ends: &[usize],
        overlap: bool,
        need_metrics: bool,
        pp1_x: i32,
    ) {
        let n_pts = pts.len();
        let n_ends = ends.len();
        if n_pts != tgs.len() || n_pts > COMPOSITE_PT_ARENA_CAP || n_ends > COMPOSITE_END_ARENA_CAP
        {
            return;
        }
        let (Ok(n_points), Ok(n_contours)) = (u16::try_from(n_pts), u16::try_from(n_ends)) else {
            return;
        };
        if self.pt_head > u64::MAX / 2 || self.end_head > u64::MAX / 2 {
            self.slots
                .fill([CompositeChildSlot::EMPTY; COMPOSITE_CACHE_WAYS]);
            self.pt_head = 0;
            self.end_head = 0;
        }
        let pt_cap_u64 = u64::try_from(COMPOSITE_PT_ARENA_CAP).unwrap_or(0);
        let pt_mask = pt_cap_u64.saturating_sub(1);
        let mut ring_pt = usize::try_from(self.pt_head & pt_mask).unwrap_or(0);
        if ring_pt.saturating_add(n_pts) > COMPOSITE_PT_ARENA_CAP {
            let skip = u64::try_from(COMPOSITE_PT_ARENA_CAP.saturating_sub(ring_pt)).unwrap_or(0);
            self.pt_head = self.pt_head.wrapping_add(skip);
            ring_pt = 0;
        }
        let end_cap_u64 = u64::try_from(COMPOSITE_END_ARENA_CAP).unwrap_or(0);
        let end_mask = end_cap_u64.saturating_sub(1);
        let mut ring_end = usize::try_from(self.end_head & end_mask).unwrap_or(0);
        if ring_end.saturating_add(n_ends) > COMPOSITE_END_ARENA_CAP {
            let skip = u64::try_from(COMPOSITE_END_ARENA_CAP.saturating_sub(ring_end)).unwrap_or(0);
            self.end_head = self.end_head.wrapping_add(skip);
            ring_end = 0;
        }
        let Some(pt_dst) = self.points.get_mut(ring_pt..ring_pt.saturating_add(n_pts)) else {
            return;
        };
        let Some(tg_dst) = self.tags.get_mut(ring_pt..ring_pt.saturating_add(n_pts)) else {
            return;
        };
        let Some(end_dst) = self.ends.get_mut(ring_end..ring_end.saturating_add(n_ends)) else {
            return;
        };
        pt_dst.copy_from_slice(pts);
        tg_dst.copy_from_slice(tgs);
        for (dst, &end) in end_dst.iter_mut().zip(ends) {
            let Ok(rel) = u16::try_from(end.saturating_sub(base)) else {
                return;
            };
            *dst = rel;
        }

        let pt_offset = self.pt_head;
        let end_offset = self.end_head;
        self.pt_head = self.pt_head.wrapping_add(u64::try_from(n_pts).unwrap_or(0));
        self.end_head = self
            .end_head
            .wrapping_add(u64::try_from(n_ends).unwrap_or(0));

        let pt_head_now = self.pt_head;
        let end_head_now = self.end_head;
        let Some(bucket) = self.slots.get_mut(Self::bucket(glyph)) else {
            return;
        };
        let valid_slot = |slot: &CompositeChildSlot| {
            pt_head_now
                .checked_sub(slot.pt_offset)
                .is_some_and(|age| age <= pt_cap_u64)
                && end_head_now
                    .checked_sub(slot.end_offset)
                    .is_some_and(|age| age <= end_cap_u64)
        };
        let [s0, s1] = bucket;
        let target = if s0.glyph == glyph && s0.pt_offset != u64::MAX {
            s0
        } else if s1.glyph == glyph && s1.pt_offset != u64::MAX {
            s1
        } else if !valid_slot(s0) {
            s0
        } else if !valid_slot(s1) || s1.pt_offset <= s0.pt_offset {
            s1
        } else {
            s0
        };
        *target = CompositeChildSlot {
            pt_offset,
            end_offset,
            glyph,
            pp1_x,
            n_points,
            n_contours,
            has_pp1: need_metrics,
            overlap,
        };
    }
}

const TAG_ON: u8 = 1;
const TAG_CUBIC: u8 = 2;
/// FreeType fails composites nested deeper than this.
const MAX_RECURSION: usize = 100;

struct Context<'a, 'loc, 'source> {
    font: &'a Font<'a>,
    location: &'loc sofel_font::var::Location<'source>,
    glyf: &'a [u8],
    loca: Loca<'a>,
    num_glyphs: u32,
    extended: bool,
    has_hvar: bool,
    has_vvar: bool,
    hint: Option<(Arc<tt_hint::Interpreter>, usize)>,
    scale: Scale,
    native_metrics: bool,
    raw_coords: Option<&'loc [i32]>,
}

impl Context<'_, '_, '_> {
    fn is_default(&self) -> bool {
        self.raw_coords.map_or_else(
            || self.location.ft_default(),
            |coords| coords.iter().all(|&coord| coord == 0),
        )
    }
    /// Sums the gvar deltas of `points` and the four `phantoms` into
    /// `scratch`, zeros if there are none. The points are in font units;
    /// `ends` gives the last point of each contour.
    #[inline]
    fn gvar_deltas<I: Iterator<Item = usize>>(
        &self,
        glyph: u32,
        points: &[Point],
        phantoms: &[Point; 4],
        ends: impl Fn() -> I,
        scratch: &mut FtScratch,
    ) -> Result<(), gvar::GvarError> {
        let count = points.len().saturating_add(4);
        let varied = if let Some(coords) = self.raw_coords {
            let tag = if self.font.table(Tag::new(b"GVAR")).is_some() {
                Tag::new(b"GVAR")
            } else {
                Tag::new(b"gvar")
            };
            let coords: Vec<_> = coords.iter().map(|coord| coord.saturating_mul(4)).collect();
            match self.font.table(tag) {
                None => false,
                Some(bytes) => {
                    let table = sofel_font::read::gvar::Gvar::new(bytes, tag)
                        .map_err(|_| gvar::GvarError::InvalidLocation)?;
                    gvar::ft_deltas_at_points(
                        &table,
                        glyph,
                        &coords,
                        &[],
                        points,
                        phantoms,
                        ends,
                        scratch,
                    )?
                }
            }
        } else {
            self.font
                .instance(self.location)
                .ft_gvar_deltas_points(glyph, points, phantoms, ends, scratch)?
        };
        if !varied {
            scratch.no_deltas(count);
        }
        Ok(())
    }

    /// Moves the phantom points by their `deltas`, those that HVAR and VVAR
    /// leave to gvar, and scales them. Returns phantom point 1's x.
    #[inline]
    fn vary_phantoms(&self, phantoms: &mut [Point; 4], deltas: &[[i32; 2]]) -> i32 {
        if !self.native_metrics {
            let Some(&delta) = deltas.first() else {
                return phantoms[0].x;
            };
            phantoms[0] = if self.has_hvar {
                self.scale_point(phantoms[0].x, phantoms[0].y)
            } else {
                self.vary_point(phantoms[0], delta)
            };
            return phantoms[0].x;
        }
        for (index, (phantom, delta)) in phantoms.iter_mut().zip(deltas).enumerate() {
            *phantom = if (index < 2 && self.has_hvar) || (index >= 2 && self.has_vvar) {
                self.scale_point(phantom.x, phantom.y)
            } else {
                self.vary_point(*phantom, *delta)
            };
        }
        phantoms.first().map_or(0, |p| p.x)
    }

    /// A point in font units moved by a 16.16 delta, then scaled as
    /// `TT_Process_Simple_Glyph` does: from 26.6 font units.
    #[inline]
    fn vary_point(&self, p: Point, delta: [i32; 2]) -> Point {
        match self.scale {
            Scale::Unscaled => moved(p, delta),
            Scale::Scaled { x, y } => Point {
                x: varied(p.x, delta[0], x),
                y: varied(p.y, delta[1], y),
            },
        }
    }

    /// [`Context::vary_point`] for each point, then `x` less `pp1_x`.
    fn vary_points(&self, points: &mut [Point], deltas: &[[i32; 2]], pp1_x: i32) {
        let points = points.iter_mut().zip(deltas);
        // The scale is matched once, for loops of vector instructions.
        match self.scale {
            Scale::Unscaled => {
                if pp1_x == 0 {
                    for (point, &delta) in points {
                        *point = moved(*point, delta);
                    }
                } else {
                    for (point, &delta) in points {
                        let mut p = moved(*point, delta);
                        p.x = p.x.saturating_sub(pp1_x);
                        *point = p;
                    }
                }
            }
            Scale::Scaled { x, y } => {
                if pp1_x == 0 {
                    for (point, &delta) in points {
                        *point = Point {
                            x: varied(point.x, delta[0], x),
                            y: varied(point.y, delta[1], y),
                        };
                    }
                } else {
                    for (point, &delta) in points {
                        *point = Point {
                            x: varied(point.x, delta[0], x).saturating_sub(pp1_x),
                            y: varied(point.y, delta[1], y),
                        };
                    }
                }
            }
        }
    }

    /// `tt_face_get_location`: the byte range of a glyph.
    fn location(&self, glyph: u32) -> (usize, usize) {
        let len = self.glyf.len();
        let n = self.loca.num_locations();
        let g = usize::try_from(glyph).unwrap_or(usize::MAX);
        let (pos1, pos2) = if g < n {
            let p1 = self.loca.offset(g).unwrap_or(0) as usize;
            let p2 = self
                .loca
                .offset(g.saturating_add(1))
                .map_or(p1, |o| o as usize);
            (p1, p2)
        } else {
            (0, 0)
        };
        if pos1 > len {
            return (0, 0);
        }
        let pos2 = if pos2 > len {
            if g.saturating_add(2) == n {
                len
            } else {
                return (0, 0);
            }
        } else {
            pos2
        };
        if pos2 >= pos1 {
            (pos1, pos2.saturating_sub(pos1))
        } else {
            (pos1, len.saturating_sub(pos1))
        }
    }

    /// Phantom point 1's x for a glyph whose header says `x_min`
    /// (`tt_loader_set_pp`), scaled like the points.
    fn pp1_x(&self, glyph: u32, x_min: i16) -> i32 {
        let x = i32::from(x_min).saturating_sub(i32::from(
            self.font
                .instance(self.location)
                .ft_left_side_bearing(GlyphId(glyph)),
        ));
        if !self.is_default() {
            return x;
        }
        match self.scale {
            Scale::Unscaled => x,
            Scale::Scaled { x: sx, .. } => mul_fix(x, sx.0),
        }
    }

    fn phantoms(&self, glyph: u32, x_min: i16, y_max: i16) -> [Point; 4] {
        let left = self.pp1_x(glyph, x_min);
        // Only native hinting reads the other three.
        if self.is_default() || !self.native_metrics {
            return [
                Point { x: left, y: 0 },
                Point::default(),
                Point::default(),
                Point::default(),
            ];
        }
        self.design_phantoms(glyph, x_min, y_max)
    }

    /// The left and the right one of [`Self::design_phantoms`].
    fn horizontal_phantoms(&self, glyph: u32, x_min: i16) -> [Point; 2] {
        let instance = self.font.instance(self.location);
        let left =
            i32::from(x_min).wrapping_sub(i32::from(instance.ft_left_side_bearing(GlyphId(glyph))));
        let right = left.wrapping_add(i32::from(
            instance
                .ft_h_advance_before_gvar(GlyphId(glyph))
                .unwrap_or(0),
        ));
        [Point { x: left, y: 0 }, Point { x: right, y: 0 }]
    }

    /// [`Self::design_phantoms`], of which only a program can read the
    /// vertical ones: the glyph's own, or that of a composite glyph around
    /// it. They are zero unless there is one (`vertical`).
    fn phantoms_for_program(
        &self,
        glyph: u32,
        x_min: i16,
        y_max: i16,
        vertical: bool,
    ) -> [Point; 4] {
        if vertical {
            return self.design_phantoms(glyph, x_min, y_max);
        }
        let [left, right] = self.horizontal_phantoms(glyph, x_min);
        [left, right, Point::default(), Point::default()]
    }

    fn design_phantoms(&self, glyph: u32, x_min: i16, y_max: i16) -> [Point; 4] {
        let [left, right] = self.horizontal_phantoms(glyph, x_min);
        let instance = self.font.instance(self.location);
        let top = i32::from(y_max).wrapping_add(i32::from(
            instance
                .ft_top_side_bearing(GlyphId(glyph), y_max)
                .unwrap_or(0),
        ));
        let bottom = top.wrapping_sub(i32::from(
            instance
                .ft_v_advance_before_gvar(GlyphId(glyph))
                .unwrap_or(0),
        ));
        [
            left,
            right,
            Point { x: 0, y: top },
            Point { x: 0, y: bottom },
        ]
    }

    /// [`Context::scale_point`] for each point, then `x` less `pp1_x`.
    fn scale_points(&self, points: &mut [Point], pp1_x: i32) {
        match self.scale {
            Scale::Unscaled => {
                if pp1_x != 0 {
                    for p in points {
                        p.x = p.x.saturating_sub(pp1_x);
                    }
                }
            }
            Scale::Scaled { x: sx, y: sy } => {
                for p in points {
                    *p = Point {
                        x: mul_fix(p.x, sx.0).saturating_sub(pp1_x),
                        y: mul_fix(p.y, sy.0),
                    };
                }
            }
        }
    }

    fn scale_point(&self, x: i32, y: i32) -> Point {
        match self.scale {
            Scale::Unscaled => Point { x, y },
            Scale::Scaled { x: sx, y: sy } => Point {
                x: mul_fix(x, sx.0),
                y: mul_fix(y, sy.0),
            },
        }
    }
}

/// Draws `glyph` into `pen` as FreeType's `FT_Load_Glyph` with
/// `FT_LOAD_NO_HINTING` (and `FT_LOAD_NO_SCALE` for
/// [`Scale::Unscaled`]) followed by `FT_Outline_Decompose` would: [`load`]
/// and then [`Scratch::decompose`] with no offset. On an error, the
/// commands sent so far stay sent.
///
/// This picks the outline format at every call ([`Outlines::new`]); a
/// caller that draws many glyphs of a CFF font keeps an [`Outlines`].
pub fn draw(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
    pen: &mut impl Pen,
) -> Result<OutlineInfo, OutlineError> {
    let font = instance.font();
    if font.sfnt().version() != u32::from_be_bytes(*b"OTTO") {
        let varc_covered = font
            .table(Tag::new(b"VARC"))
            .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
            .is_some_and(|varc| varc.coverage().get(glyph).is_some());
        if !varc_covered {
            let tables = glyf_tables(font)?;
            let (has_hvar, has_vvar) = metric_var_tables(font);
            return draw_glyf::<_, true>(
                instance, tables, has_hvar, has_vvar, glyph, scale, scratch, pen,
            );
        }
    }
    Outlines::new(instance).draw(glyph, scale, scratch, pen)
}

/// Draws a glyph from a bare CFF 1 face without hinting.
///
/// The face is opened with [`Cff::from_bare`]. `Scale::Unscaled` returns
/// coordinates in the CFF design space, as the sfnt CFF path does.
pub fn draw_bare_cff(
    cff: &Cff<'_>,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
    pen: &mut impl Pen,
) -> Result<OutlineInfo, OutlineError> {
    cff::draw_bare_cff(cff, glyph, scale, scratch, pen)
}

/// Loads a bare CFF 1 glyph into `scratch` for decomposition or rasterization.
pub fn load_bare_cff(
    cff: &Cff<'_>,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
) -> Result<OutlineInfo, OutlineError> {
    cff::load_bare_cff(cff, glyph, scale, scratch)
}

/// Loads a glyph of a bare CFF 1 face with FreeType's CFF hinter (the
/// Adobe engine) at a square pixel size, as `FT_Load_Glyph` with
/// hinting on the face that `FT_New_Face` opens from the bare CFF data
/// would (sofel ADR 0064). Returns the outline in 26.6 pixels and the
/// horizontal advance rounded to whole pixels in 26.6.
///
/// The pixel size scales the Top DICT's units per em, as FreeType sets
/// the face's `units_per_EM` from the FontMatrix. `properties.cff`
/// holds the `cff` module's `no-stem-darkening` and
/// `darkening-parameters` for this load (sofel ADR 0086); other fields
/// are not used. The outline does not depend on the hinting target, as
/// on the sfnt CFF path. Invalid properties return
/// [`OutlineError::InvalidHintProperties`] before loading.
pub fn load_bare_cff_hinted(
    face: &sofel_font::BareCffFace<'_>,
    glyph: GlyphId,
    ppem: u16,
    properties: &HintProperties,
    scratch: &mut Scratch,
) -> Result<(OutlineInfo, i32), OutlineError> {
    properties
        .validate()
        .map_err(|_| OutlineError::InvalidHintProperties)?;
    let (info, x_scale) =
        cff::load_bare_cff_hinted(face.cff(), glyph, ppem, properties.cff, scratch)?;
    let advance = face.h_advance(glyph).map_or(0, |width| {
        sofel_font::read::cff::ft::to_i32(sofel_font::read::cff::ft::mul_fix(
            i64::from(width),
            x_scale,
        ))
    });
    Ok((info, advance.wrapping_add(32) & !63))
}

/// Loads a glyph of a face of root ADR 0100's common face API through
/// FreeType's automatic hinter at a square pixel size, as `FT_Load_Glyph`
/// with `FT_LOAD_FORCE_AUTOHINT | FT_LOAD_NO_BITMAP` and the load target
/// `target` would after `FT_Set_Pixel_Sizes(face, 0, ppem)` (sofel ADR
/// 0064), and returns the outline and the horizontal advance in 26.6
/// pixels. The points and tags in `scratch` are those of the slot before
/// rendering.
///
/// An sfnt face is loaded at its default location as
/// [`Outlines::load_auto_hinted_with_properties`] loads it. Type 1,
/// CID-keyed Type 1, Type 42, PFR and bare CFF faces are hinted from the
/// Unicode charmap, the unscaled outline and the unscaled advance that the
/// format's FreeType driver gives the automatic hinter. `cache` is made
/// with [`AutoHintCache::for_face`] from the same face. The automatic
/// hinter's module properties of `properties` apply to this load (sofel
/// ADR 0086); a fallback script that differs from the one the cache was
/// made with is used through the cache that `cache` keeps for the last
/// such script, as [`Outlines::load_auto_hinted_with_properties`] does
/// (root ADR 0172). Fixed-strike
/// faces and PFR faces without outlines, which FreeType does not hand to
/// the automatic hinter, return [`OutlineError::AutoHintUnsupported`];
/// invalid properties return [`OutlineError::InvalidHintProperties`].
pub fn load_face_auto_hinted(
    face: sofel_font::Face<'_>,
    glyph: GlyphId,
    ppem: u16,
    target: HintTarget,
    cache: &mut AutoHintCache,
    properties: &HintProperties,
    scratch: &mut Scratch,
) -> Result<(OutlineInfo, i32), OutlineError> {
    properties
        .validate()
        .map_err(|_| OutlineError::InvalidHintProperties)?;
    if let sofel_font::Face::Sfnt(font) = face {
        return Outlines::new(font.default_instance())
            .load_auto_hinted_with_properties(glyph, ppem, target, cache, scratch, properties);
    }
    let fallback_style = match properties.fallback_script {
        Some(script) => AutoHintCache::default_style_for_script(script)
            .ok_or(OutlineError::InvalidHintProperties)?,
        None => 86,
    };
    let configured = if fallback_style == cache.fallback_style() {
        cache
    } else {
        let default_style = properties.default_script.map_or(57, |script| {
            AutoHintCache::default_style_for_script(script).unwrap_or(u16::MAX)
        });
        cache
            .script_variant((fallback_style, default_style), |_| {
                AutoHintCache::for_face(face, properties).ok()
            })
            .ok_or(OutlineError::InvalidHintProperties)?
    };
    autofit::load_legacy(face, glyph, ppem, target, configured, scratch, properties)
}

/// How a font's outlines are read: chosen as FreeType chooses its driver.
#[derive(Clone, Copy, Debug)]
#[allow(clippy::large_enum_variant)]
enum Format<'a> {
    Glyf,
    Cff(Cff<'a>),
    Unsupported(OutlineError),
}

#[forbid(unsafe_code)]
mod tricky_cache {
    use core::sync::atomic::{AtomicU8, Ordering};

    /// Lazily cached per-face TrueType trickiness (`0` unjudged, `1` not
    /// tricky, `2` tricky).
    #[derive(Debug)]
    pub(super) struct TrickyCache(AtomicU8);

    impl TrickyCache {
        const UNJUDGED: u8 = 0;
        const NOT_TRICKY: u8 = 1;
        const TRICKY: u8 = 2;

        pub(super) const fn new() -> Self {
            Self(AtomicU8::new(Self::UNJUDGED))
        }

        pub(super) fn get_or_init(&self, init: impl FnOnce() -> bool) -> bool {
            match self.0.load(Ordering::Relaxed) {
                Self::NOT_TRICKY => false,
                Self::TRICKY => true,
                _ => {
                    let tricky = init();
                    let state = if tricky {
                        Self::TRICKY
                    } else {
                        Self::NOT_TRICKY
                    };
                    self.0.store(state, Ordering::Relaxed);
                    tricky
                }
            }
        }
    }

    impl Clone for TrickyCache {
        fn clone(&self) -> Self {
            Self(AtomicU8::new(self.0.load(Ordering::Relaxed)))
        }
    }
}

/// The outlines of a font: the caller's value, made once per font
/// (ADR 0021). The format is chosen as FreeType chooses its driver: a
/// font whose sfnt version is `OTTO` is read from `CFF2` or `CFF `
/// ([`Cff::new`]), any other from `glyf` and `loca` (or `GLYF` and
/// `LOCA`). For glyf fonts it costs nothing over [`draw`]; for CFF fonts
/// it keeps the opened table.
#[derive(Clone, Debug)]
pub struct Outlines<'data, 'loc, 'source> {
    font: Font<'data>,
    location: &'loc sofel_font::var::Location<'source>,
    format: Format<'data>,
    /// The tables of [`Format::Glyf`].
    glyf: Result<GlyfTables<'data>, OutlineError>,
    has_varc: bool,
    has_hvar: bool,
    has_vvar: bool,
    extents: HbExtents<'data, 'loc, 'source>,
    /// Whether the face is a face FreeType calls tricky
    /// (`FT_FACE_FLAG_TRICKY`), judged lazily on first use (ADR 0166,
    /// ADR 0240).
    tricky: TrickyCache,
    native_sizes: NativeSizeCache,
    native_slots: NativeHintedSlotCache,
    autohint_slots: AutoHintSlotCache,
    prepared_location: PreparedLocationSlot<'data>,
    cff_accel: CffAccelSlot<'data>,
}

impl<'data, 'loc, 'source> Outlines<'data, 'loc, 'source> {
    /// The outlines of `font`. Also builds HarfBuzz's CFF accelerators
    /// for [`Outlines::glyph_extents`] ([`HbExtents::new`]).
    pub fn new(instance: Instance<'_, 'data, 'loc, 'source>) -> Self {
        let font = instance.font();
        let format = if font.sfnt().version() == u32::from_be_bytes(*b"OTTO") {
            match Cff::new(font) {
                Ok(c) => Format::Cff(c),
                Err(CffError::NotCff) => Format::Unsupported(OutlineError::UnsupportedFormat),
                Err(_) => Format::Unsupported(OutlineError::InvalidCff),
            }
        } else {
            Format::Glyf
        };
        let has_varc = font.table(Tag::new(b"VARC")).is_some();
        let (has_hvar, has_vvar) = metric_var_tables(font);
        Outlines {
            font: *font,
            location: instance.location(),
            format,
            glyf: match format {
                Format::Glyf => glyf_tables(font),
                _ => Err(OutlineError::NoGlyphData),
            },
            has_varc,
            has_hvar,
            has_vvar,
            extents: HbExtents::new(instance),
            tricky: TrickyCache::new(),
            native_sizes: NativeSizeCache::new(),
            native_slots: NativeHintedSlotCache::new(),
            autohint_slots: AutoHintSlotCache::new(),
            prepared_location: PreparedLocationSlot::new(),
            cff_accel: CffAccelSlot::new(),
        }
    }

    /// Reuses the opened CFF and HarfBuzz views at another font location.
    pub fn with_location<'new_loc, 'new_source>(
        &self,
        location: &'new_loc sofel_font::var::Location<'new_source>,
    ) -> Outlines<'data, 'new_loc, 'new_source> {
        let cff_accel = if matches!(
            self.format,
            Format::Cff(c) if c.version() == sofel_font::read::cff::Version::Cff
        ) {
            self.cff_accel.clone()
        } else {
            CffAccelSlot::new()
        };
        Outlines {
            font: self.font,
            location,
            format: self.format,
            glyf: self.glyf,
            has_varc: self.has_varc,
            has_hvar: self.has_hvar,
            has_vvar: self.has_vvar,
            extents: self.extents.with_location(location),
            tricky: self.tricky.clone(),
            native_sizes: NativeSizeCache::new(),
            native_slots: NativeHintedSlotCache::new(),
            autohint_slots: AutoHintSlotCache::new(),
            prepared_location: PreparedLocationSlot::new(),
            cff_accel,
        }
    }

    pub(crate) fn cff_accel(&self, cff: &Cff<'data>) -> &Arc<CffAccel<'data>> {
        self.cff_accel
            .get_or_init(|| Arc::new(CffAccel::new_with_instance(*cff, self.prepared_instance())))
    }

    fn is_location_prepared(&self) -> bool {
        let loc = self.location;
        if !loc.is_store_prepared(&self.font, sofel_font::var::StoreKind::Hvar)
            || !loc.is_store_prepared(&self.font, sofel_font::var::StoreKind::Vvar)
            || !loc.is_store_prepared(&self.font, sofel_font::var::StoreKind::Mvar)
        {
            return false;
        }
        match &self.format {
            Format::Glyf => loc.is_gvar_prepared(&self.font),
            Format::Cff(_) => loc.is_store_prepared(&self.font, sofel_font::var::StoreKind::Cff2),
            Format::Unsupported(_) => true,
        }
    }

    pub(crate) fn prepared_location(&self) -> &sofel_font::var::Location<'_> {
        if self.is_location_prepared()
            || (!self.location.hb_nonzero() && self.location.ft_default())
        {
            return self.location;
        }
        self.prepared_location.get_or_init(|| {
            let mut prepared = self.location.clone_for_font(&self.font);
            prepared.prepare_store(&self.font, sofel_font::var::StoreKind::Hvar);
            prepared.prepare_store(&self.font, sofel_font::var::StoreKind::Vvar);
            prepared.prepare_store(&self.font, sofel_font::var::StoreKind::Mvar);
            match &self.format {
                Format::Glyf => prepared.prepare_gvar(&self.font),
                Format::Cff(cff) => prepared.prepare_cff2(&self.font, cff),
                Format::Unsupported(_) => {}
            }
            prepared
        })
    }

    pub(crate) fn prepared_instance(&self) -> Instance<'_, 'data, '_, '_> {
        self.font.instance(self.prepared_location())
    }

    /// Whether the native TrueType interpreter treats the face as tricky,
    /// judged lazily once per `Outlines` (ADR 0166, ADR 0240).
    fn native_tricky(&self) -> bool {
        self.tricky.get_or_init(|| tt_policy::tricky(&self.font))
    }

    /// Whether this `Outlines` is a `glyf` face FreeType treats as tricky,
    /// judged lazily once per `Outlines` (ADR 0166, ADR 0240).
    fn is_glyf_tricky(&self) -> bool {
        matches!(self.format, Format::Glyf) && self.native_tricky()
    }

    /// HarfBuzz's glyph box of `glyph`, unscaled
    /// (`hb_ot_get_glyph_extents` without color and bitmap glyphs, in the
    /// order VARC (component-only records), glyf, CFF2, CFF; ADR 0021 and
    /// sofel ADR 0067). It comes from
    /// HarfBuzz's own interpreter and may differ from the control box of
    /// [`Outlines::draw`], which follows FreeType.
    pub fn glyph_extents(&self, glyph: GlyphId) -> Option<sofel_font::GlyphExtents> {
        if self.has_varc
            && let Some(varc) = self
                .font
                .table(Tag::new(b"VARC"))
                .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
            && varc.coverage().get(glyph).is_some()
        {
            let mut scratch = Scratch::default();
            let mut pen = sofel_geom::FnPen(|_: sofel_geom::Command| {});
            let info = varc_draw::draw(self, &varc, glyph, Scale::Unscaled, &mut scratch, &mut pen)
                .ok()?;
            let b = info.cbox;
            return Some(sofel_font::GlyphExtents {
                x_bearing: b.x_min,
                y_bearing: b.y_max,
                width: b.x_max.saturating_sub(b.x_min),
                height: b.y_min.saturating_sub(b.y_max),
            });
        }
        self.extents.scaled_glyph_extents_with(
            glyph,
            &sofel_font::HbScale::unscaled(&self.font),
            self.prepared_instance(),
        )
    }

    /// The HarfBuzz glyph boxes this value holds.
    pub fn hb_extents(&self) -> &HbExtents<'data, 'loc, 'source> {
        &self.extents
    }

    /// Draw a VARC-covered glyph with HarfBuzz's floating-point coordinates.
    /// Returns `None` when the glyph is outside VARC coverage or the record is invalid.
    pub fn varc_glyph_path(
        &self,
        glyph: GlyphId,
        scale: sofel_font::HbScale,
    ) -> Option<Vec<HbOutlineCommand>> {
        let varc = self
            .font
            .table(Tag::new(b"VARC"))
            .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())?;
        varc.coverage().get(glyph)?;
        varc_draw::draw_float(self, &varc, glyph, scale, &mut Scratch::default()).ok()
    }

    /// The font.
    pub fn font(&self) -> &Font<'data> {
        &self.font
    }

    /// Whether the font has a `VARC` table.
    pub fn has_varc(&self) -> bool {
        self.has_varc
    }

    /// The font and location used by this outline collection.
    pub fn instance(&self) -> Instance<'_, 'data, 'loc, 'source> {
        self.font.instance(self.location)
    }

    /// The opened CFF or CFF2 table, for CFF fonts.
    pub fn cff(&self) -> Option<&Cff<'data>> {
        match &self.format {
            Format::Cff(c) => Some(c),
            _ => None,
        }
    }

    /// Draws `glyph` into `pen` as FreeType's `FT_Load_Glyph` with
    /// `FT_LOAD_NO_HINTING` (and `FT_LOAD_NO_SCALE` for
    /// [`Scale::Unscaled`]) followed by `FT_Outline_Decompose` would:
    /// [`Outlines::load`] and then [`Scratch::decompose`] with no offset.
    pub fn draw(
        &self,
        glyph: GlyphId,
        scale: Scale,
        scratch: &mut Scratch,
        pen: &mut impl Pen,
    ) -> Result<OutlineInfo, OutlineError> {
        self.draw_streaming::<true>(glyph, scale, scratch, pen)
    }

    #[allow(dead_code)] // Called with `true` by `draw` and available with `false` for box-free callers (ADR 0254).
    pub(crate) fn draw_streaming<const COMPUTE_CBOX: bool>(
        &self,
        glyph: GlyphId,
        scale: Scale,
        scratch: &mut Scratch,
        pen: &mut impl Pen,
    ) -> Result<OutlineInfo, OutlineError> {
        if self.has_varc
            && let Some(varc) = self
                .font
                .table(Tag::new(b"VARC"))
                .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
            && varc.coverage().get(glyph).is_some()
        {
            return varc_draw::draw(self, &varc, glyph, scale, scratch, pen);
        }
        match &self.format {
            Format::Glyf => draw_glyf::<_, COMPUTE_CBOX>(
                self.prepared_instance(),
                self.glyf?,
                self.has_hvar,
                self.has_vvar,
                glyph,
                scale,
                scratch,
                pen,
            ),
            Format::Cff(c) => {
                let accel = self.cff_accel(c);
                cff::draw_cff_at_accel::<_, COMPUTE_CBOX>(
                    &self.font,
                    || self.prepared_location(),
                    accel,
                    glyph,
                    scale,
                    scratch,
                    pen,
                )
            }
            Format::Unsupported(e) => {
                scratch.clear();
                Err(*e)
            }
        }
    }

    /// Loads a TrueType outline with the v35 interpreter and monochrome target.
    pub fn load_truetype_mono(
        &self,
        glyph: GlyphId,
        ppem: u16,
        scratch: &mut Scratch,
    ) -> Result<OutlineInfo, OutlineError> {
        self.load_truetype_v35(glyph, ppem, HintTarget::Mono, scratch)
    }

    /// Loads a grid-fitted outline at a square pixel size using the v35
    /// TrueType interpreter. The target is independent of subsequent rasterization.
    pub fn load_truetype_v35(
        &self,
        glyph: GlyphId,
        ppem: u16,
        target: HintTarget,
        scratch: &mut Scratch,
    ) -> Result<OutlineInfo, OutlineError> {
        self.load_truetype_v35_with_advance(glyph, ppem, target, scratch)
            .map(|(info, _)| info)
    }

    /// Loads a native TrueType v35 outline and its grid-fitted horizontal advance in 26.6 pixels.
    pub fn load_truetype_v35_with_advance(
        &self,
        glyph: GlyphId,
        ppem: u16,
        target: HintTarget,
        scratch: &mut Scratch,
    ) -> Result<(OutlineInfo, i32), OutlineError> {
        self.load_native_truetype(glyph, ppem, target, scratch, 35)
    }

    /// Loads a native TrueType v40 outline and its grid-fitted horizontal advance in 26.6 pixels.
    pub fn load_truetype_v40(
        &self,
        glyph: GlyphId,
        ppem: u16,
        target: HintTarget,
        scratch: &mut Scratch,
    ) -> Result<(OutlineInfo, i32), OutlineError> {
        self.load_native_truetype(glyph, ppem, target, scratch, 40)
    }

    fn varc_covers(&self, glyph: GlyphId) -> bool {
        self.font
            .table(Tag::new(b"VARC"))
            .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
            .is_some_and(|varc| varc.coverage().get(glyph).is_some())
    }

    /// Loads an outline and horizontal advance in 26.6 pixels with the
    /// selected hinting engine and target. Rasterization is a separate step.
    ///
    /// With [`HintMode::Auto`], each call makes the style of every glyph
    /// and the metrics of the glyph's style again (root ADR 0172). To load
    /// glyphs one after another, make an [`AutoHintCache`] once and load
    /// with [`Outlines::load_auto_hinted`].
    pub fn load_with_hint(
        &self,
        glyph: GlyphId,
        ppem: u16,
        mode: HintMode,
        target: HintTarget,
        scratch: &mut Scratch,
    ) -> Result<(OutlineInfo, i32), OutlineError> {
        self.load_with_hint_properties(
            glyph,
            ppem,
            mode,
            target,
            scratch,
            &HintProperties::default(),
        )
    }

    /// Loads with a hinting mode, target, and module properties supplied for this call.
    ///
    /// With [`HintMode::Auto`], each call makes the style of every glyph
    /// and the metrics of the glyph's style again (root ADR 0172). To load
    /// glyphs one after another, make an [`AutoHintCache`] once and load
    /// with [`Outlines::load_auto_hinted`] or
    /// [`Outlines::load_auto_hinted_with_properties`].
    pub fn load_with_hint_properties(
        &self,
        glyph: GlyphId,
        ppem: u16,
        mode: HintMode,
        target: HintTarget,
        scratch: &mut Scratch,
        properties: &HintProperties,
    ) -> Result<(OutlineInfo, i32), OutlineError> {
        properties
            .validate()
            .map_err(|_| OutlineError::InvalidHintProperties)?;
        if self.varc_covers(glyph) {
            let scale = Scale::pixels(&self.font, ppem, ppem);
            let info = self.load(glyph, scale, scratch)?;
            let Scale::Scaled { x, .. } = scale else {
                return Err(OutlineError::InvalidOutline);
            };
            let advance = self
                .prepared_instance()
                .ft_h_advance(glyph)
                .map_or(0, |width| mul_fix(i32::from(width), x.0));
            let advance = if mode == HintMode::None || scratch.points.is_empty() {
                advance
            } else {
                advance.wrapping_add(32) & !63
            };
            return Ok((info, advance));
        }
        match mode {
            HintMode::None => {
                let scale = Scale::pixels(&self.font, ppem, ppem);
                let info = self.load(glyph, scale, scratch)?;
                let Scale::Scaled { x, .. } = scale else {
                    return Err(OutlineError::InvalidOutline);
                };
                let advance = self
                    .prepared_instance()
                    .ft_h_advance(glyph)
                    .map_or(0, |width| mul_fix(i32::from(width), x.0));
                Ok((info, advance))
            }
            HintMode::NativeV35 | HintMode::NativeV40 if matches!(self.format, Format::Cff(_)) => {
                let Format::Cff(cff) = self.format else {
                    return Err(OutlineError::UnsupportedFormat);
                };
                let scale = Scale::pixels(&self.font, ppem, ppem);
                let (info, x_scale) = cff::load_cff_hinted_accel(
                    &self.font,
                    self.prepared_location(),
                    self.cff_accel(&cff),
                    glyph,
                    scale,
                    ppem,
                    properties.cff,
                    scratch,
                )?;
                let advance = self
                    .prepared_instance()
                    .ft_h_advance(glyph)
                    .map_or(0, |width| {
                        sofel_font::read::cff::ft::to_i32(sofel_font::read::cff::ft::mul_fix(
                            i64::from(width),
                            x_scale,
                        ))
                    });
                Ok((info, advance.wrapping_add(32) & !63))
            }
            HintMode::NativeV35 => {
                self.load_truetype_v35_with_advance(glyph, ppem, target, scratch)
            }
            HintMode::NativeV40 => self.load_truetype_v40(glyph, ppem, target, scratch),
            HintMode::Auto => {
                let mut cache = AutoHintCache::new(self);
                self.load_auto_hinted_with_properties(
                    glyph, ppem, target, &mut cache, scratch, properties,
                )
            }
        }
    }

    /// Loads a glyph through FreeType's automatic hinter at a square
    /// pixel size, as `FT_Load_Glyph` with `FT_LOAD_FORCE_AUTOHINT` and the
    /// load target `target` would (sofel ADR 0064), and returns the
    /// outline and the horizontal advance in 26.6 pixels. The points and
    /// tags in `scratch` are those of the slot before rendering.
    ///
    /// `cache` holds the style of each glyph and the metrics of each
    /// style; make it with [`AutoHintCache::new`] from this value and keep
    /// it for the following glyphs. All writing systems of FreeType's
    /// automatic hinter without HarfBuzz are covered: Latin, CJK, Indic
    /// and the unhinted dummy. Glyphs that VARC covers are loaded without
    /// hinting, as FreeType does. Fonts of another format than glyf and
    /// CFF return [`OutlineError::AutoHintUnsupported`].
    pub fn load_auto_hinted(
        &self,
        glyph: GlyphId,
        ppem: u16,
        target: HintTarget,
        cache: &mut AutoHintCache,
        scratch: &mut Scratch,
    ) -> Result<(OutlineInfo, i32), OutlineError> {
        if self.varc_covers(glyph) {
            return self.load_with_hint(glyph, ppem, HintMode::Auto, target, scratch);
        }
        autofit::load(
            self,
            glyph,
            ppem,
            target,
            cache,
            scratch,
            &HintProperties::default(),
        )
    }

    /// Loads with per-call automatic hinting module properties.
    ///
    /// When `fallback_script` and `default_script` of `properties` give
    /// other styles than `cache` was made with, the load reads another
    /// cache for those styles that `cache` keeps inside: one for the last
    /// such styles, made again when they change. The styles and the
    /// metrics of `cache` itself never change for such a load, so a load
    /// without these properties afterwards reads `cache` as before (root
    /// ADR 0172).
    pub fn load_auto_hinted_with_properties(
        &self,
        glyph: GlyphId,
        ppem: u16,
        target: HintTarget,
        cache: &mut AutoHintCache,
        scratch: &mut Scratch,
        properties: &HintProperties,
    ) -> Result<(OutlineInfo, i32), OutlineError> {
        properties
            .validate()
            .map_err(|_| OutlineError::InvalidHintProperties)?;
        if self.varc_covers(glyph) {
            return self.load_with_hint(glyph, ppem, HintMode::Auto, target, scratch);
        }
        let fallback_style = match properties.fallback_script {
            Some(script) => AutoHintCache::default_style_for_script(script)
                .ok_or(OutlineError::InvalidHintProperties)?,
            None => 86,
        };
        let default_style = properties.default_script.map_or(57, |script| {
            AutoHintCache::default_style_for_script(script).unwrap_or(u16::MAX)
        });
        let styles = (fallback_style, default_style);
        let configured = if cache.has_shaping()
            && (fallback_style != cache.fallback_style() || default_style != cache.default_style())
        {
            cache
                .script_variant(styles, |cache| {
                    cache.with_script_styles(fallback_style, default_style)
                })
                .ok_or(OutlineError::InvalidHintProperties)?
        } else if fallback_style != cache.fallback_style() {
            cache
                .script_variant(styles, |_| {
                    AutoHintCache::new_with_properties(self, properties).ok()
                })
                .ok_or(OutlineError::InvalidHintProperties)?
        } else {
            cache
        };
        autofit::load(self, glyph, ppem, target, configured, scratch, properties)
    }

    fn load_native_truetype(
        &self,
        glyph: GlyphId,
        ppem: u16,
        target: HintTarget,
        scratch: &mut Scratch,
        version: u8,
    ) -> Result<(OutlineInfo, i32), OutlineError> {
        if self.varc_covers(glyph) {
            let mode = if version == 35 {
                HintMode::NativeV35
            } else {
                HintMode::NativeV40
            };
            return self.load_with_hint(glyph, ppem, mode, target, scratch);
        }
        let is_glyf = matches!(self.format, Format::Glyf);
        let key = (glyph.0, ppem, target, version);
        if is_glyf && let Some((info, advance)) = self.native_slots.lookup_into(key, scratch) {
            #[cfg(test)]
            NATIVE_SLOT_HITS.with(|hits| hits.set(hits.get().saturating_add(1)));
            return Ok((info, advance));
        }
        scratch.clear();
        let hint = self
            .native_sizes
            .get_or_prepare((ppem, target, version), || {
                self.prepare_native_size(ppem, target, version)
            })?;
        let device_width = hint
            .0
            .device_width_allowed()
            .then(|| tt_policy::device_width(&self.font, glyph.0, ppem))
            .flatten();
        let info = load_glyf(
            self.prepared_instance(),
            glyph,
            Scale::pixels(&self.font, ppem, ppem),
            scratch,
            Some(hint),
        )?;
        let [left, right, _, _] = scratch.phantoms;
        let advance =
            device_width.unwrap_or_else(|| right.x.wrapping_sub(left.x).wrapping_add(32) & !63);
        if is_glyf {
            self.native_slots.store_after_first_load(
                key,
                NativeSlotData {
                    points: &scratch.points,
                    tags: &scratch.tags,
                    ends: &scratch.ends,
                    phantoms: scratch.phantoms,
                    info,
                    advance,
                },
            );
        }
        Ok((info, advance))
    }

    fn prepare_native_size(&self, ppem: u16, target: HintTarget, version: u8) -> NativePreparation {
        #[cfg(test)]
        NATIVE_PREPARATIONS.with(|calls| calls.set(calls.get().saturating_add(1)));
        let tricky = version == 40 && self.native_tricky();
        tt_hint::Interpreter::native(self.instance(), ppem, target, version, tricky)
            .map(|(vm, limit)| (Arc::new(vm), limit))
    }

    /// Loads the points of `glyph` into `scratch` as `FT_Load_Glyph` with
    /// `FT_LOAD_NO_HINTING` would; see [`load`] for glyf fonts. CFF and
    /// CFF2 glyphs follow FreeType's Adobe engine without hinting: points
    /// in whole font units (fractions truncated), the FontMatrix applied,
    /// then the scale; never overlapping.
    pub fn load(
        &self,
        glyph: GlyphId,
        scale: Scale,
        scratch: &mut Scratch,
    ) -> Result<OutlineInfo, OutlineError> {
        if self.has_varc
            && let Some(varc) = self
                .font
                .table(Tag::new(b"VARC"))
                .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
            && varc.coverage().get(glyph).is_some()
        {
            return varc_draw::load(self, &varc, glyph, scale, scratch);
        }
        self.load_base(glyph, scale, scratch)
    }

    /// FreeType's glyph slot metrics of `glyph` after `FT_Load_Glyph`
    /// with `FT_LOAD_NO_SCALE | FT_LOAD_NO_HINTING` on a face opened with
    /// the CFF driver's `random-seed` property 0 (sofel ADR 0103): the outline is loaded into
    /// `scratch` as [`Outlines::load`] does with [`Scale::Unscaled`], and
    /// [`sofel_font::var::Instance::ft_glyph_metrics`] makes the metrics
    /// from its control box. The errors are [`Outlines::load`]'s, except
    /// that a glyph of a `glyf` font without `glyf` and `loca` is empty,
    /// as FreeType reads it.
    pub fn ft_glyph_metrics(
        &self,
        glyph: GlyphId,
        scratch: &mut Scratch,
    ) -> Result<FtGlyphMetrics, OutlineError> {
        let varc = self.has_varc
            && self
                .font
                .table(Tag::new(b"VARC"))
                .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
                .is_some_and(|varc| varc.coverage().get(glyph).is_some());
        let info = match self.load(glyph, Scale::Unscaled, scratch) {
            // FreeType's TrueType driver reads every glyph of a font
            // without glyf and loca as empty (`tt_face_get_location`).
            Err(OutlineError::NoGlyphData)
                if matches!(self.format, Format::Glyf) && glyph.0 < self.font.num_glyphs() =>
            {
                OutlineInfo::default()
            }
            loaded => loaded?,
        };
        let outline = match (&self.format, scratch.cff_slot) {
            _ if varc => FtGlyphOutline::Varc,
            (Format::Cff(_), Some((width, matrix, scale))) => FtGlyphOutline::Cff {
                width,
                matrix,
                scale,
            },
            (Format::Cff(_), None) => return Err(OutlineError::InvalidCharString),
            (Format::Glyf, _) => FtGlyphOutline::Glyf,
            (Format::Unsupported(e), _) => return Err(*e),
        };
        let b = info.cbox;
        self.prepared_instance()
            .ft_glyph_metrics(glyph, outline, [b.x_min, b.y_min, b.x_max, b.y_max])
            .ok_or(OutlineError::InvalidGlyphIndex)
    }

    fn load_base(
        &self,
        glyph: GlyphId,
        scale: Scale,
        scratch: &mut Scratch,
    ) -> Result<OutlineInfo, OutlineError> {
        match &self.format {
            Format::Glyf => load_glyf_with_tables(
                self.prepared_instance(),
                self.glyf?,
                Some((self.has_hvar, self.has_vvar)),
                glyph,
                scale,
                scratch,
                None,
                None,
            ),
            Format::Cff(c) => load_cff_at_accel(
                &self.font,
                || self.prepared_location(),
                self.cff_accel(c),
                glyph,
                scale,
                scratch,
            ),
            Format::Unsupported(e) => {
                scratch.clear();
                Err(*e)
            }
        }
    }
}

/// Loads the points of `glyph` into `scratch`, as `FT_Load_Glyph` with
/// `FT_LOAD_NO_HINTING` would, without sending any command: the points
/// end up moved left by phantom point 1, `pp1.x`, the scaled difference
/// between the `xMin` of the glyph header and FreeType's left side
/// bearing ([`sofel_font::var::Instance::ft_left_side_bearing`]). A composite glyph takes the
/// phantom point of its last component with USE_MY_METRICS, if any.
/// Use [`Scratch::decompose`] to draw them.
///
/// This picks the outline format at every call; see [`Outlines`].
pub fn load(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
) -> Result<OutlineInfo, OutlineError> {
    let font = instance.font();
    if font.sfnt().version() != u32::from_be_bytes(*b"OTTO") {
        let varc_covered = font
            .table(Tag::new(b"VARC"))
            .and_then(|data| sofel_font::read::varc::Varc::new(data).ok())
            .is_some_and(|varc| varc.coverage().get(glyph).is_some());
        if !varc_covered {
            return load_glyf(instance, glyph, scale, scratch, None);
        }
    }
    Outlines::new(instance).load(glyph, scale, scratch)
}

fn metric_var_tables(font: &Font<'_>) -> (bool, bool) {
    let vt = font.var_tables();
    if vt.has_fvar() {
        (vt.has_hvar(), vt.has_vvar())
    } else {
        (
            font.table(Tag::new(b"HVAR")).is_some(),
            font.table(Tag::new(b"VVAR")).is_some(),
        )
    }
}

fn load_glyf(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
    hint: Option<(Arc<tt_hint::Interpreter>, usize)>,
) -> Result<OutlineInfo, OutlineError> {
    load_glyf_with_coords(instance, glyph, scale, scratch, hint, None)
}

/// The tables a glyf outline is read from.
#[derive(Clone, Copy, Debug)]
struct GlyfTables<'a> {
    glyf: &'a [u8],
    loca: Loca<'a>,
    extended: bool,
}

fn glyf_tables<'a>(font: &Font<'a>) -> Result<GlyfTables<'a>, OutlineError> {
    let extended = font.table(glyf::TAG_WIDE).is_some();
    let (glyf_tag, loca_tag): (Tag, Tag) = if extended {
        (glyf::TAG_WIDE, loca::TAG_WIDE)
    } else {
        (glyf::TAG, loca::TAG)
    };
    let loca_data = font.table(loca_tag).ok_or(OutlineError::NoGlyphData)?;
    let loca = Loca::new(loca_data, font.head().index_to_loc_format())
        .map_err(|_| OutlineError::NoGlyphData)?;
    Ok(GlyfTables {
        glyf: font.table(glyf_tag).unwrap_or(&[]),
        loca,
        extended,
    })
}

fn glyf_context<'a, 'loc, 'source>(
    instance: Instance<'a, 'a, 'loc, 'source>,
    tables: GlyfTables<'a>,
    hint: Option<(Arc<tt_hint::Interpreter>, usize)>,
    scale: Scale,
    raw_coords: Option<&'loc [i32]>,
    cached_var: Option<(bool, bool)>,
) -> Context<'a, 'loc, 'source> {
    let font = instance.font();
    let (has_hvar, has_vvar) = if let Some(pair) = cached_var {
        pair
    } else {
        metric_var_tables(font)
    };
    Context {
        font,
        location: instance.location(),
        glyf: tables.glyf,
        loca: tables.loca,
        num_glyphs: font.num_glyphs(),
        extended: tables.extended,
        has_hvar,
        has_vvar,
        native_metrics: hint.is_some(),
        raw_coords,
        hint: hint.filter(|(vm, _)| !vm.disables_hinting()),
        scale,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_glyf<P: Pen, const COMPUTE_CBOX: bool>(
    instance: Instance<'_, '_, '_, '_>,
    tables: GlyfTables<'_>,
    has_hvar: bool,
    has_vvar: bool,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
    pen: &mut P,
) -> Result<OutlineInfo, OutlineError> {
    let ctx = glyf_context(
        instance,
        tables,
        None,
        scale,
        None,
        Some((has_hvar, has_vvar)),
    );
    scratch.limit = None;
    if !ctx.is_default() {
        scratch.phantoms = [Point::default(); 4];
    }
    if glyph.0 >= ctx.num_glyphs {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    let (offset, len) = ctx.location(glyph.0);
    if len == 0 {
        if !ctx.is_default() {
            scratch.phantoms = ctx.phantoms(glyph.0, 0, 0);
            let mut pp1_x = ctx.pp1_x(glyph.0, 0);
            vary_empty_phantoms(&ctx, scratch, glyph.0, &mut pp1_x)?;
        }
        return Ok(OutlineInfo::default());
    }
    let data = ctx
        .glyf
        .get(offset..offset.saturating_add(len))
        .ok_or(OutlineError::InvalidOutline)?;
    let g = Glyph::new(data).map_err(|_| OutlineError::InvalidOutline)?;
    let n = g.number_of_contours();
    if n == 0 {
        if !ctx.is_default() {
            scratch.phantoms = ctx.phantoms(glyph.0, 0, 0);
            let mut pp1_x = ctx.pp1_x(glyph.0, 0);
            vary_empty_phantoms(&ctx, scratch, glyph.0, &mut pp1_x)?;
        }
        return Ok(OutlineInfo::default());
    }
    if n > 0 {
        return draw_simple_streaming::<P, COMPUTE_CBOX>(&ctx, scratch, &g, glyph.0, pen);
    }
    // Composite glyph: reuse Scratch point assembly, then decompose.
    scratch.points.clear();
    scratch.tags.clear();
    scratch.ends.clear();
    scratch.components.clear();
    scratch.stack.clear();
    scratch.edges = 0;
    let mut overlap = false;
    let mut pp1_x = ctx.pp1_x(glyph.0, g.x_min());
    if !ctx.is_default() {
        scratch.phantoms = if ctx.native_metrics {
            ctx.design_phantoms(glyph.0, g.x_min(), g.y_max())
        } else {
            [
                Point { x: pp1_x, y: 0 },
                Point::default(),
                Point::default(),
                Point::default(),
            ]
        };
    }
    if let Err(e) = load_composite(
        &ctx,
        scratch,
        &g,
        glyph.0,
        0,
        false,
        None,
        &mut overlap,
        &mut pp1_x,
        true,
    ) {
        scratch.points.clear();
        scratch.tags.clear();
        scratch.ends.clear();
        scratch.phantoms = [Point::default(); 4];
        return Err(e);
    }
    if pp1_x != 0 {
        for p in &mut scratch.points {
            p.x = p.x.saturating_sub(pp1_x);
        }
    }
    let cbox = if COMPUTE_CBOX {
        control_box(&scratch.points)
    } else {
        CBox::default()
    };
    scratch.decompose(Point::default(), 1, pen)?;
    Ok(OutlineInfo { overlap, cbox })
}

fn load_glyf_with_coords(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
    hint: Option<(Arc<tt_hint::Interpreter>, usize)>,
    raw_coords: Option<&[i32]>,
) -> Result<OutlineInfo, OutlineError> {
    load_glyf_with_tables(
        instance,
        glyf_tables(instance.font())?,
        None,
        glyph,
        scale,
        scratch,
        hint,
        raw_coords,
    )
}

#[allow(clippy::too_many_arguments)]
fn load_glyf_with_tables(
    instance: Instance<'_, '_, '_, '_>,
    tables: GlyfTables<'_>,
    cached_var: Option<(bool, bool)>,
    glyph: GlyphId,
    scale: Scale,
    scratch: &mut Scratch,
    hint: Option<(Arc<tt_hint::Interpreter>, usize)>,
    raw_coords: Option<&[i32]>,
) -> Result<OutlineInfo, OutlineError> {
    let ctx = glyf_context(instance, tables, hint, scale, raw_coords, cached_var);
    scratch.points.clear();
    scratch.tags.clear();
    scratch.ends.clear();
    scratch.components.clear();
    scratch.stack.clear();
    scratch.edges = 0;
    scratch.limit = None;
    if !ctx.is_default() {
        scratch.phantoms = [Point::default(); 4];
    }
    if glyph.0 >= ctx.num_glyphs {
        return Err(OutlineError::InvalidGlyphIndex);
    }
    let mut overlap = false;
    let mut pp1_x = 0;
    let loaded = load_glyph(
        &ctx,
        scratch,
        glyph.0,
        0,
        false,
        &mut overlap,
        &mut pp1_x,
        true,
    );
    if let Err(e) = loaded {
        scratch.points.clear();
        scratch.tags.clear();
        scratch.ends.clear();
        scratch.phantoms = [Point::default(); 4];
        return Err(e);
    }
    // `TT_Load_Glyph`: whatever bit 1 of the head flags says.
    if pp1_x != 0 {
        for p in &mut scratch.points {
            p.x = p.x.saturating_sub(pp1_x);
        }
    }
    Ok(OutlineInfo {
        overlap,
        cbox: control_box(&scratch.points),
    })
}

impl Scratch {
    /// The points of the last loaded outline, including slot synthesis.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// FreeType point tags in the same order as [`Self::points`].
    pub fn point_tags(&self) -> &[u8] {
        &self.tags
    }

    /// Inclusive final point index of each loaded contour.
    pub fn contour_ends(&self) -> &[usize] {
        &self.ends
    }

    /// Apply FreeType's `FT_GlyphSlot_Oblique` to the loaded outline.
    /// The slot advance and metrics are unchanged.
    pub fn oblique_slot(&mut self) -> CBox {
        self.slant_slot(Fixed(0x0366A), Fixed(0))
    }

    /// Apply FreeType's `FT_GlyphSlot_Slant` 16.16 shear factors.
    /// The slot advance and metrics are unchanged.
    pub fn slant_slot(&mut self, xslant: Fixed, yslant: Fixed) -> CBox {
        let matrix = Matrix {
            xx: Fixed::ONE,
            xy: xslant,
            yx: Fixed(yslant.0.wrapping_neg()),
            yy: Fixed::ONE,
        };
        for point in &mut self.points {
            *point = transform(*point, &matrix);
        }
        control_box(&self.points)
    }
    fn clear(&mut self) {
        self.points.clear();
        self.tags.clear();
        self.ends.clear();
        self.components.clear();
        self.stack.clear();
        self.edges = 0;
        self.limit = None;
        self.phantoms = [Point::default(); 4];
        self.tt_hint.clear();
        self.cff_slot = None;
        if let Some(cache) = self.composite_cache.as_deref_mut() {
            cache.invalidate();
        }
    }

    fn restore_native_slot(
        &mut self,
        points: &[Point],
        tags: &[u8],
        ends: &[u16],
        phantoms: [Point; 4],
    ) {
        self.clear();
        self.points.extend_from_slice(points);
        self.tags.extend_from_slice(tags);
        self.ends.extend(ends.iter().map(|&end| usize::from(end)));
        self.phantoms = phantoms;
    }

    fn restore_autohint_compact(
        &mut self,
        n_points: usize,
        n_contours: usize,
        payload: &[u8],
    ) -> Option<CBox> {
        #[inline(always)]
        fn read_delta(kind: u8, cur: &mut &[u8]) -> Option<i32> {
            match kind {
                0 => Some(0),
                1 => {
                    let (&b0, rest) = cur.split_first()?;
                    *cur = rest;
                    Some(i32::from(i8::from_le_bytes([b0])))
                }
                2 => {
                    let (&bytes, rest) = cur.split_first_chunk::<2>()?;
                    *cur = rest;
                    Some(i32::from(i16::from_le_bytes(bytes)))
                }
                _ => {
                    let (&bytes, rest) = cur.split_first_chunk::<4>()?;
                    *cur = rest;
                    Some(i32::from_le_bytes(bytes))
                }
            }
        }

        self.clear();
        if n_points == 0 {
            return Some(CBox::default());
        }
        self.points.resize(n_points, Point::default());
        self.tags.resize(n_points, 0);
        self.ends.reserve(n_contours);

        let mut x = 0i32;
        let mut y = 0i32;
        let mut cbox = CBox {
            x_min: i32::MAX,
            y_min: i32::MAX,
            x_max: i32::MIN,
            y_max: i32::MIN,
        };
        let mut cur = payload;
        for (idx, (pt_dst, tag_dst)) in self.points.iter_mut().zip(self.tags.iter_mut()).enumerate()
        {
            let (&flag, after_flag) = cur.split_first()?;
            cur = after_flag;
            let dx = read_delta((flag >> 3) & 3, &mut cur)?;
            let dy = read_delta((flag >> 5) & 3, &mut cur)?;
            x = x.wrapping_add(dx);
            y = y.wrapping_add(dy);
            cbox.x_min = cbox.x_min.min(x);
            cbox.y_min = cbox.y_min.min(y);
            cbox.x_max = cbox.x_max.max(x);
            cbox.y_max = cbox.y_max.max(y);
            *pt_dst = Point { x, y };
            *tag_dst = flag & 3;
            if flag & 4 != 0 {
                self.ends.push(idx);
            }
        }
        if !cur.is_empty() || self.ends.len() != n_contours {
            self.clear();
            return None;
        }
        Some(cbox)
    }

    /// The limit of root ADR 0179 that stopped the last load, if any.
    #[cfg(test)]
    pub(crate) fn limit(&self) -> Option<Limit> {
        self.limit
    }

    /// Records that `limit` stopped the load and returns `error`.
    fn stop(&mut self, limit: Limit, error: OutlineError) -> OutlineError {
        self.limit = Some(limit);
        error
    }

    /// Sends the outline last loaded by [`load`] to `pen`, as
    /// `FT_Outline_Decompose` would after `FT_Outline_Translate` by
    /// `offset` and multiplying every point by `multiplier`. FreeType's
    /// smooth renderer decomposes the outline after moving it to the
    /// bitmap origin (and, for overlapping outlines, after multiplying it
    /// by 4); the implied on-curve points, `(a + b) / 2` truncated toward
    /// zero, depend on that, so renderers that must match FreeType pass
    /// the same offset and multiplier here.
    pub fn decompose(
        &self,
        offset: Point,
        multiplier: i32,
        pen: &mut impl Pen,
    ) -> Result<(), OutlineError> {
        decompose(
            &self.points,
            &self.tags,
            &self.ends,
            offset,
            multiplier,
            pen,
        )
    }
}

fn control_box(points: &[Point]) -> CBox {
    let Some(first) = points.first() else {
        return CBox::default();
    };
    points.iter().fold(
        CBox {
            x_min: first.x,
            y_min: first.y,
            x_max: first.x,
            y_max: first.y,
        },
        |b, p| CBox {
            x_min: b.x_min.min(p.x),
            y_min: b.y_min.min(p.y),
            x_max: b.x_max.max(p.x),
            y_max: b.y_max.max(p.y),
        },
    )
}

/// `load_truetype_glyph` without hinting; tracks all four phantom points.
#[allow(clippy::too_many_arguments)]
fn load_glyph(
    ctx: &Context<'_, '_, '_>,
    s: &mut Scratch,
    glyph: u32,
    depth: usize,
    vertical: bool,
    overlap: &mut bool,
    pp1_x: &mut i32,
    need_metrics: bool,
) -> Result<(), OutlineError> {
    if depth > MAX_RECURSION {
        return Err(OutlineError::InvalidComposite);
    }
    let (offset, len) = ctx.location(glyph);
    if len == 0 {
        if need_metrics || ctx.native_metrics {
            if ctx.native_metrics && ctx.is_default() {
                s.phantoms = ctx
                    .phantoms_for_program(glyph, 0, 0, vertical)
                    .map(|p| ctx.scale_point(p.x, p.y));
            }
            // An empty glyph's box is all zero.
            *pp1_x = ctx.pp1_x(glyph, 0);
            if !ctx.is_default() {
                s.phantoms = if ctx.native_metrics {
                    ctx.design_phantoms(glyph, 0, 0)
                } else {
                    [
                        Point { x: *pp1_x, y: 0 },
                        Point::default(),
                        Point::default(),
                        Point::default(),
                    ]
                };
                vary_empty_phantoms(ctx, s, glyph, pp1_x)?;
            }
        }
        return Ok(());
    }
    let data = ctx
        .glyf
        .get(offset..offset.saturating_add(len))
        .ok_or(OutlineError::InvalidOutline)?;
    let g = Glyph::new(data).map_err(|_| OutlineError::InvalidOutline)?;
    let n = g.number_of_contours();
    if n == 0 {
        if need_metrics || ctx.native_metrics {
            if ctx.native_metrics && ctx.is_default() {
                s.phantoms = ctx
                    .phantoms_for_program(glyph, 0, 0, vertical)
                    .map(|p| ctx.scale_point(p.x, p.y));
            }
            *pp1_x = ctx.pp1_x(glyph, 0);
            if !ctx.is_default() {
                s.phantoms = if ctx.native_metrics {
                    ctx.design_phantoms(glyph, 0, 0)
                } else {
                    [
                        Point { x: *pp1_x, y: 0 },
                        Point::default(),
                        Point::default(),
                        Point::default(),
                    ]
                };
                vary_empty_phantoms(ctx, s, glyph, pp1_x)?;
            }
        }
        return Ok(());
    }
    if n > 0 && ctx.hint.is_some() && ctx.is_default() {
        // It finds the phantom points itself.
        return load_simple(ctx, s, &g, glyph, vertical, pp1_x, overlap, need_metrics);
    }
    let code = match ctx.hint {
        Some(_) if n < 0 => Some(g.composite_instructions(ctx.extended)),
        _ => None,
    };
    let vertical = vertical || !matches!(code, Some(Ok([])));
    if need_metrics || ctx.native_metrics {
        let left = ctx.pp1_x(glyph, g.x_min());
        *pp1_x = left;
        if ctx.native_metrics && ctx.is_default() {
            s.phantoms = ctx
                .phantoms_for_program(glyph, g.x_min(), g.y_max(), vertical)
                .map(|p| ctx.scale_point(p.x, p.y));
        } else if !ctx.is_default() {
            s.phantoms = if ctx.native_metrics {
                ctx.design_phantoms(glyph, g.x_min(), g.y_max())
            } else {
                [
                    Point { x: left, y: 0 },
                    Point::default(),
                    Point::default(),
                    Point::default(),
                ]
            };
        }
    }
    if n > 0 {
        load_simple(ctx, s, &g, glyph, vertical, pp1_x, overlap, need_metrics)
    } else {
        load_composite(
            ctx,
            s,
            &g,
            glyph,
            depth,
            vertical,
            code,
            overlap,
            pp1_x,
            need_metrics,
        )
    }
}

fn vary_empty_phantoms(
    ctx: &Context<'_, '_, '_>,
    s: &mut Scratch,
    glyph: u32,
    pp1_x: &mut i32,
) -> Result<(), OutlineError> {
    if ctx.is_default() {
        return Ok(());
    }
    ctx.gvar_deltas(glyph, &[], &s.phantoms, core::iter::empty, &mut s.gvar)
        .map_err(|_| OutlineError::InvalidOutline)?;
    if !ctx.native_metrics {
        if !ctx.has_hvar
            && let Some(&delta) = s.gvar.deltas().first()
        {
            s.phantoms[0] = moved(s.phantoms[0], delta);
        }
        if let Scale::Scaled { x, .. } = ctx.scale {
            s.phantoms[0].x = mul_fix(s.phantoms[0].x, x.0);
        }
        *pp1_x = s.phantoms[0].x;
        return Ok(());
    }
    for (index, (phantom, delta)) in s.phantoms.iter_mut().zip(s.gvar.deltas()).enumerate() {
        if (index < 2 && ctx.has_hvar) || (index >= 2 && ctx.has_vvar) {
            continue;
        }
        *phantom = moved(*phantom, *delta);
    }
    if let Scale::Scaled { x, y } = ctx.scale {
        for phantom in &mut s.phantoms {
            phantom.x = mul_fix(phantom.x, x.0);
            phantom.y = mul_fix(phantom.y, y.0);
        }
    }
    *pp1_x = s.phantoms.first().map_or(0, |p| p.x);
    Ok(())
}

/// A coordinate with its 16.16 delta, scaled without rounding it first.
#[inline]
fn varied(v: i32, delta: i32, factor: Fixed) -> i32 {
    let unrounded = v
        .wrapping_shl(6)
        .wrapping_add(delta.wrapping_add(0x200) >> 10);
    mul_fix(unrounded, factor.0).wrapping_add(32) >> 6
}

/// A point in font units moved by a 16.16 delta, in whole font units.
#[inline]
fn moved(p: Point, [dx, dy]: [i32; 2]) -> Point {
    let whole =
        |v: i32, delta: i32| v.wrapping_shl(16).wrapping_add(delta).wrapping_add(0x8000) >> 16;
    Point {
        x: whole(p.x, dx),
        y: whole(p.y, dy),
    }
}

#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_arguments
)]
// The slice bounds are lengths recorded immediately above from the same vectors.
fn load_simple(
    ctx: &Context<'_, '_, '_>,
    s: &mut Scratch,
    g: &Glyph<'_>,
    glyph: u32,
    vertical: bool,
    pp1_x: &mut i32,
    overlap: &mut bool,
    need_metrics: bool,
) -> Result<(), OutlineError> {
    // `TT_Load_Simple_Glyph` checks room for the contours first, then
    // for the points and the four phantom points (root ADR 0179).
    let contours = usize::try_from(g.number_of_contours()).unwrap_or(0);
    if let Err(limit) = outline_limits::check(s.points.len(), s.ends.len(), 0, contours) {
        return Err(s.stop(limit, OutlineError::InvalidOutline));
    }
    let header = g
        .simple_header()
        .map_err(|_| OutlineError::InvalidOutline)?;
    let num_points = header.num_points();
    s.simple.read(&header).ok_or(OutlineError::InvalidOutline)?;
    let new_points = num_points.saturating_add(4);
    if let Err(limit) = outline_limits::check(s.points.len(), s.ends.len(), new_points, 0) {
        return Err(s.stop(limit, OutlineError::InvalidOutline));
    }
    let base = s.points.len();
    let contour_base = s.ends.len();
    let varied = !ctx.is_default();
    let flags = s.simple.flags();
    s.points
        .extend(s.simple.points().map(|(x, y)| Point { x, y }));
    let points = &mut s.points[base..];
    if !varied {
        ctx.scale_points(points, 0);
    }
    if !ctx.extended {
        s.tags.extend(flags.iter().map(|&f| f & glyf::ON_CURVE));
    } else {
        s.tags.extend(flags.iter().map(|&f| point_tag(f, true)));
    }
    s.ends.extend(
        header
            .end_points()
            .map(|e| base.saturating_add(usize::from(e))),
    );
    if varied {
        ctx.gvar_deltas(
            glyph,
            &s.points[base..],
            &s.phantoms,
            || header.end_points().map(usize::from),
            &mut s.gvar,
        )
        .map_err(|_| OutlineError::InvalidOutline)?;
        let (deltas, phantom_deltas) = s.gvar.deltas().split_at(num_points);
        if need_metrics || ctx.native_metrics {
            *pp1_x = ctx.vary_phantoms(&mut s.phantoms, phantom_deltas);
        }
        ctx.vary_points(&mut s.points[base..], deltas, 0);
    }
    if let Some((vm, limit)) = &ctx.hint {
        let deltas = s.gvar.deltas();
        let simple = header
            .simple(&mut [])
            .map_err(|_| OutlineError::InvalidOutline)?;
        let vertical = vertical || !simple.instructions().is_empty();
        let raw_phantoms = ctx.phantoms_for_program(glyph, g.x_min(), g.y_max(), vertical);
        if !varied {
            s.phantoms = raw_phantoms.map(|p| ctx.scale_point(p.x, p.y));
        }
        let raw = simple.points(ctx.extended).enumerate().map(|(i, p)| {
            if varied {
                moved(Point { x: p.x, y: p.y }, deltas[i])
            } else {
                Point { x: p.x, y: p.y }
            }
        });
        vm.hint_outline_with_work(
            &mut s.tt_hint,
            raw.chain(raw_phantoms),
            &mut s.points[base..],
            &mut s.tags[base..],
            &mut s.phantoms,
            &s.ends[contour_base..],
            base,
            simple.instructions(),
            *limit,
        )?;
        *pp1_x = s.phantoms[0].x;
    }
    let simple_overlap = s
        .simple
        .flags()
        .first()
        .is_some_and(|f| f & glyf::OVERLAP_SIMPLE != 0);
    if simple_overlap {
        *overlap = true;
    }
    if !s.stack.is_empty()
        && ctx.hint.is_none()
        && !ctx.native_metrics
        && (ctx.raw_coords.is_some() || ctx.location.ft_error().is_none())
        && let (Some(pts), Some(tgs), Some(ends)) = (
            s.points.get(base..),
            s.tags.get(base..),
            s.ends.get(contour_base..),
        )
    {
        let cache = s.composite_cache.get_or_insert_with(|| {
            let mut cache = CompositeChildCache::new();
            cache.prepare_context(ctx);
            cache
        });
        cache.insert(
            glyph,
            base,
            pts,
            tgs,
            ends,
            simple_overlap,
            need_metrics,
            *pp1_x,
        );
    }
    Ok(())
}

#[allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_arguments
)]
// Component and phantom indexes are bounded by the vectors built in this function.
fn load_composite(
    ctx: &Context<'_, '_, '_>,
    s: &mut Scratch,
    g: &Glyph<'_>,
    glyph: u32,
    depth: usize,
    vertical: bool,
    code: Option<Result<&[u8], sofel_font::read::ReadError>>,
    overlap: &mut bool,
    pp1_x: &mut i32,
    need_metrics: bool,
) -> Result<(), OutlineError> {
    if s.stack.contains(&glyph) {
        return Err(OutlineError::InvalidComposite);
    }
    // Read all records first, as FreeType does.
    let first_component = s.components.len();
    for c in g.components(ctx.extended) {
        let c = c.map_err(|_| OutlineError::InvalidComposite)?;
        if c.glyph.0 >= ctx.num_glyphs {
            return Err(OutlineError::InvalidComposite);
        }
        s.components.push(c);
    }
    let end_component = s.components.len();
    if depth == 0
        && s.components
            .get(first_component)
            .is_some_and(|c| c.flags & glyf::OVERLAP_COMPOUND != 0)
    {
        *overlap = true;
    }
    if !ctx.is_default() {
        let count = end_component - first_component;
        s.decoded.clear();
        s.decoded.extend(
            s.components[first_component..end_component]
                .iter()
                .map(|component| Point {
                    x: component.arg1,
                    y: component.arg2,
                }),
        );
        // Each component is a contour of its own.
        ctx.gvar_deltas(glyph, &s.decoded, &s.phantoms, || 0..count, &mut s.gvar)
            .map_err(|_| OutlineError::InvalidOutline)?;
        let (deltas, phantom_deltas) = s.gvar.deltas().split_at(count);
        for ((component, &offset), &delta) in s.components[first_component..end_component]
            .iter_mut()
            .zip(&s.decoded)
            .zip(deltas)
        {
            if component.args_are_xy() {
                let offset = moved(offset, delta);
                // FreeType keeps the offsets in 16 bits.
                #[allow(clippy::cast_possible_truncation)]
                let (x, y) = (offset.x as i16, offset.y as i16);
                component.arg1 = i32::from(x);
                component.arg2 = i32::from(y);
            }
        }
        if need_metrics || ctx.native_metrics {
            if !ctx.native_metrics {
                if !ctx.has_hvar
                    && let Some(&delta) = phantom_deltas.first()
                {
                    s.phantoms[0] = moved(s.phantoms[0], delta);
                }
                *pp1_x = s.phantoms[0].x;
            } else {
                for (index, (phantom, delta)) in
                    s.phantoms.iter_mut().zip(phantom_deltas).enumerate()
                {
                    if (index < 2 && ctx.has_hvar) || (index >= 2 && ctx.has_vvar) {
                        continue;
                    }
                    *phantom = moved(*phantom, *delta);
                }
                *pp1_x = s.phantoms.first().map_or(0, |p| p.x);
            }
        }
    }
    let use_cache = ctx.hint.is_none()
        && !ctx.native_metrics
        && (ctx.raw_coords.is_some() || ctx.location.ft_error().is_none());
    if depth == 0
        && use_cache
        && let Some(cache) = s.composite_cache.as_deref_mut()
    {
        cache.prepare_context(ctx);
    }
    s.stack.push(glyph);
    let start_point = s.points.len();
    let start_contour = s.ends.len();
    let mut metrics_component = false;
    for i in first_component..end_component {
        let Some(c) = s.components.get(i).copied() else {
            break;
        };
        // One more component edge in this load (root ADR 0179).
        s.edges = s.edges.saturating_add(1);
        if s.edges > outline_limits::MAX_COMPONENT_EDGES {
            return Err(s.stop(Limit::ComponentEdges, OutlineError::InvalidComposite));
        }
        let base = s.points.len();
        let saved_pp1 = *pp1_x;
        let saved = s.phantoms;
        let child_metrics = c.flags & USE_MY_METRICS != 0;
        let mut cache_hit = false;
        if use_cache
            && depth < MAX_RECURSION
            && !s.stack.contains(&c.glyph.0)
            && let Some(slot) = s
                .composite_cache
                .as_deref()
                .and_then(|cache| cache.lookup(c.glyph.0, child_metrics))
        {
            if let Err(limit) = outline_limits::check(
                s.points.len(),
                s.ends.len(),
                0,
                usize::from(slot.n_contours),
            ) {
                return Err(s.stop(limit, OutlineError::InvalidOutline));
            }
            if let Err(limit) = outline_limits::check(
                s.points.len(),
                s.ends.len(),
                usize::from(slot.n_points).saturating_add(4),
                0,
            ) {
                return Err(s.stop(limit, OutlineError::InvalidOutline));
            }
            if let Some((pts, tgs, ends)) = s
                .composite_cache
                .as_deref()
                .and_then(|cache| cache.slices(slot))
            {
                s.points.extend_from_slice(pts);
                s.tags.extend_from_slice(tgs);
                s.ends
                    .extend(ends.iter().map(|&e| base.saturating_add(usize::from(e))));
                if slot.overlap {
                    *overlap = true;
                }
                if child_metrics {
                    *pp1_x = slot.pp1_x;
                    s.phantoms[0].x = slot.pp1_x;
                    metrics_component = true;
                }
                cache_hit = true;
            }
        }
        if !cache_hit {
            load_glyph(
                ctx,
                s,
                c.glyph.0,
                depth.saturating_add(1),
                vertical,
                overlap,
                pp1_x,
                child_metrics,
            )?;
            // The component's phantom points stay only with USE_MY_METRICS;
            // its offset and transform do not move them.
            if !child_metrics {
                if need_metrics || ctx.native_metrics {
                    if ctx.is_default() {
                        s.phantoms = saved;
                        *pp1_x = saved_pp1;
                    } else {
                        s.phantoms = saved;
                        *pp1_x = s.phantoms.first().map_or(0, |p| p.x);
                    }
                }
            } else {
                metrics_component = true;
            }
        }
        if s.points.len() == base {
            continue;
        }
        place_component(ctx, s, &c, start_point, base)?;
    }
    s.stack.pop();
    s.components.truncate(first_component);
    if !ctx.is_default() && (need_metrics || ctx.native_metrics) && !metrics_component {
        if let Scale::Scaled { x, y } = ctx.scale {
            for phantom in &mut s.phantoms {
                phantom.x = mul_fix(phantom.x, x.0);
                phantom.y = mul_fix(phantom.y, y.0);
            }
        }
        *pp1_x = s.phantoms.first().map_or(0, |p| p.x);
    }
    if let Some((vm, limit)) = &ctx.hint {
        let code = code
            .unwrap_or_else(|| g.composite_instructions(ctx.extended))
            .map_err(|_| OutlineError::InvalidComposite)?;
        if !code.is_empty() && s.points.len() > start_point {
            vm.hint_composite_with_work(
                &mut s.tt_hint,
                &mut s.points[start_point..],
                &mut s.tags[start_point..],
                &mut s.phantoms,
                &s.ends[start_contour..],
                start_point,
                code,
                *limit,
            )?;
            *pp1_x = s.phantoms[0].x;
        }
    }
    Ok(())
}

/// `TT_Process_Composite_Component` without hinting.
fn place_component(
    ctx: &Context<'_, '_, '_>,
    s: &mut Scratch,
    c: &Component,
    start_point: usize,
    base: usize,
) -> Result<(), OutlineError> {
    let fixed = |v: i16| Fixed(i32::from(v).saturating_mul(4));
    let m = Matrix {
        xx: fixed(c.xx),
        xy: fixed(c.xy),
        yx: fixed(c.yx),
        yy: fixed(c.yy),
    };
    let points = s
        .points
        .get_mut(base..)
        .ok_or(OutlineError::InvalidComposite)?;
    if c.has_scale() {
        for p in points.iter_mut() {
            *p = transform(*p, &m);
        }
    }
    let (x, y) = if !c.args_are_xy() {
        let k = usize::try_from(c.arg1)
            .unwrap_or(usize::MAX)
            .saturating_add(start_point);
        let l = usize::try_from(c.arg2)
            .unwrap_or(usize::MAX)
            .saturating_add(base);
        if k >= base || l >= s.points.len() {
            return Err(OutlineError::InvalidComposite);
        }
        let (Some(p1), Some(p2)) = (s.points.get(k), s.points.get(l)) else {
            return Err(OutlineError::InvalidComposite);
        };
        (p1.x.saturating_sub(p2.x), p1.y.saturating_sub(p2.y))
    } else {
        let (mut x, mut y) = (c.arg1, c.arg2);
        if x == 0 && y == 0 {
            return Ok(());
        }
        if c.has_scale() && c.flags & SCALED_COMPONENT_OFFSET != 0 {
            x = mul_fix(x, vector_length(m.xx.0, m.xy.0));
            y = mul_fix(y, vector_length(m.yy.0, m.yx.0));
        }
        if let Scale::Scaled { x: sx, y: sy } = ctx.scale {
            x = mul_fix(x, sx.0);
            y = mul_fix(y, sy.0);
            if let Some((vm, _)) = &ctx.hint
                && c.flags & glyf::ROUND_XY_TO_GRID != 0
            {
                if !vm.subpixel() {
                    x = x.wrapping_add(32) & !63;
                }
                y = y.wrapping_add(32) & !63;
            }
        }
        (x, y)
    };
    if (x != 0 || y != 0)
        && let Some(points) = s.points.get_mut(base..)
    {
        for p in points {
            p.x = p.x.saturating_add(x);
            p.y = p.y.saturating_add(y);
        }
    }
    Ok(())
}

fn mid(a: Point, b: Point) -> Point {
    // C's `/ 2` truncates toward zero; so does Rust's on i64. Half of the
    // sum of two i32 fits i32.
    #[allow(clippy::cast_possible_truncation)]
    let h = |u: i32, v: i32| (i64::from(u).wrapping_add(i64::from(v)) / 2) as i32;
    Point {
        x: h(a.x, b.x),
        y: h(a.y, b.y),
    }
}

#[allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
fn draw_simple_streaming<P: Pen, const COMPUTE_CBOX: bool>(
    ctx: &Context<'_, '_, '_>,
    s: &mut Scratch,
    g: &Glyph<'_>,
    glyph: u32,
    pen: &mut P,
) -> Result<OutlineInfo, OutlineError> {
    let contours = usize::try_from(g.number_of_contours()).unwrap_or(0);
    if let Err(limit) = outline_limits::check(0, 0, 0, contours) {
        return Err(s.stop(limit, OutlineError::InvalidOutline));
    }
    let header = g
        .simple_header()
        .map_err(|_| OutlineError::InvalidOutline)?;
    let num_points = header.num_points();
    s.simple.read(&header).ok_or(OutlineError::InvalidOutline)?;
    let new_points = num_points.saturating_add(4);
    if let Err(limit) = outline_limits::check(0, 0, new_points, 0) {
        return Err(s.stop(limit, OutlineError::InvalidOutline));
    }
    let flags = s.simple.flags();
    let overlap = flags.first().is_some_and(|f| f & glyf::OVERLAP_SIMPLE != 0);
    let points = room(&mut s.decoded, num_points);
    s.simple.write(points, |x, y| Point { x, y });
    if ctx.is_default() {
        ctx.scale_points(points, ctx.pp1_x(glyph, g.x_min()));
    } else {
        s.phantoms = ctx.phantoms(glyph, g.x_min(), g.y_max());
        ctx.gvar_deltas(
            glyph,
            points,
            &s.phantoms,
            || header.end_points().map(usize::from),
            &mut s.gvar,
        )
        .map_err(|_| OutlineError::InvalidOutline)?;
        let (deltas, phantom_deltas) = s.gvar.deltas().split_at(num_points);
        let pp1_x = ctx.vary_phantoms(&mut s.phantoms, phantom_deltas);
        ctx.vary_points(points, deltas, pp1_x);
    }
    let cbox = if COMPUTE_CBOX {
        control_box(points)
    } else {
        CBox::default()
    };
    let quads = !ctx.extended || flags.iter().all(|f| f & glyf::CUBIC == 0);
    if !quads {
        s.tags.clear();
        s.tags
            .extend(flags.iter().map(|&f| point_tag(f, ctx.extended)));
    }
    let mut cursor = 0usize;
    // `simple` holds sorted end points whose last one is the last point.
    for end in header.end_points() {
        let end = usize::from(end) + 1;
        if quads {
            decompose_quads(&points[cursor..end], &flags[cursor..end], pen);
        } else {
            decompose_contour(
                &points[cursor..end],
                &s.tags[cursor..end],
                Point::default(),
                1,
                pen,
            )?;
        }
        cursor = end;
    }
    Ok(OutlineInfo { overlap, cbox })
}

/// [`decompose_contour`] for a contour without cubic points, moved nowhere:
/// a flag's bit 0 ([`glyf::ON_CURVE`], [`TAG_ON`]) says which points are on
/// the curve.
#[inline]
fn decompose_quads(points: &[Point], flags: &[u8], pen: &mut impl Pen) {
    let (Some((first, after_first)), Some((last, before_last))) =
        (points.split_first(), points.split_last())
    else {
        return;
    };
    let on = |flag: Option<&u8>| flag.is_some_and(|f| f & TAG_ON != 0);
    let (first, last) = (*first, *last);
    // Where the contour starts, and the points after that.
    let (start, rest, rest_flags) = if on(flags.first()) {
        (first, after_first, flags.get(1..).unwrap_or(&[]))
    } else if on(flags.last()) {
        (last, before_last, flags)
    } else {
        (mid(first, last), points, flags)
    };
    pen.move_to(start);
    let mut control = Point::default();
    let mut pending = false;
    for (&p, flag) in rest.iter().zip(rest_flags) {
        if flag & TAG_ON != 0 {
            if pending {
                pen.quad_to(control, p);
            } else {
                pen.line_to(p);
            }
            pending = false;
        } else {
            if pending {
                pen.quad_to(control, mid(control, p));
            }
            control = p;
            pending = true;
        }
    }
    if pending {
        pen.quad_to(control, start);
    } else {
        pen.line_to(start);
    }
    pen.close();
}

fn decompose_contour(
    points: &[Point],
    tags: &[u8],
    offset: Point,
    multiplier: i32,
    pen: &mut impl Pen,
) -> Result<(), OutlineError> {
    let invalid = OutlineError::InvalidOutline;
    if points.is_empty() || points.len() != tags.len() {
        return Err(invalid);
    }
    let place = |p: Point| Point {
        x: p.x.saturating_add(offset.x).saturating_mul(multiplier),
        y: p.y.saturating_add(offset.y).saturating_mul(multiplier),
    };
    let pt = |i: i64| {
        usize::try_from(i)
            .ok()
            .and_then(|i| points.get(i))
            .map(|p| place(*p))
            .ok_or(invalid)
    };
    let tg = |i: i64| {
        usize::try_from(i)
            .ok()
            .and_then(|i| tags.get(i))
            .map(|t| t & 3)
            .ok_or(invalid)
    };
    let last = i64::try_from(points.len().saturating_sub(1)).map_err(|_| invalid)?;
    let mut limit = last;
    let mut v_start = pt(0)?;
    let v_last = pt(last)?;
    let mut point: i64 = 0;
    let tag = tg(0)?;
    if tag != TAG_ON {
        let last_tag = tg(last)?;
        if last_tag == TAG_ON {
            v_start = v_last;
            limit = limit.saturating_sub(1);
        } else {
            if last_tag != tag {
                return Err(invalid);
            }
            v_start = mid(v_start, v_last);
        }
        point = point.saturating_sub(1);
    }
    pen.move_to(v_start);
    let mut closed = false;
    'contour: while point < limit {
        point = point.saturating_add(1);
        match tg(point)? {
            TAG_ON => pen.line_to(pt(point)?),
            0 => {
                let mut v_control = pt(point)?;
                loop {
                    if point < limit {
                        point = point.saturating_add(1);
                        let vec = pt(point)?;
                        let t = tg(point)?;
                        if t == TAG_ON {
                            pen.quad_to(v_control, vec);
                            continue 'contour;
                        }
                        if t != 0 {
                            return Err(invalid);
                        }
                        pen.quad_to(v_control, mid(v_control, vec));
                        v_control = vec;
                    } else {
                        pen.quad_to(v_control, v_start);
                        closed = true;
                        break 'contour;
                    }
                }
            }
            _ => {
                if point.saturating_add(1) > limit || tg(point.saturating_add(1))? != TAG_CUBIC {
                    return Err(invalid);
                }
                point = point.saturating_add(2);
                let vec1 = pt(point.saturating_sub(2))?;
                let vec2 = pt(point.saturating_sub(1))?;
                if point <= limit {
                    let t = tg(point)?;
                    let vec = match t {
                        TAG_CUBIC => mid(vec2, pt(point)?),
                        TAG_ON => pt(point)?,
                        _ => return Err(invalid),
                    };
                    pen.cubic_to(vec1, vec2, vec);
                    if t == TAG_CUBIC {
                        point = point.saturating_sub(1);
                    }
                } else {
                    pen.cubic_to(vec1, vec2, v_start);
                    closed = true;
                    break 'contour;
                }
            }
        }
    }
    if !closed {
        pen.line_to(v_start);
    }
    pen.close();
    Ok(())
}

/// `FT_Outline_Decompose` with shift 0 and delta 0, plus `close` at the
/// end of each contour. `point` mirrors FreeType's pointer: the index of
/// the last point consumed, which starts one before `first` when the
/// contour starts off the curve.
fn decompose(
    points: &[Point],
    tags: &[u8],
    ends: &[usize],
    offset: Point,
    multiplier: i32,
    pen: &mut impl Pen,
) -> Result<(), OutlineError> {
    let invalid = OutlineError::InvalidOutline;
    let fast_quads = offset == Point::default() && multiplier == 1;
    let mut last: i64 = -1;
    for &end in ends {
        let first = usize::try_from(last.saturating_add(1)).map_err(|_| invalid)?;
        last = i64::try_from(end).map_err(|_| invalid)?;
        let last_u = usize::try_from(last).map_err(|_| invalid)?;
        if last_u < first {
            return Err(invalid);
        }
        let contour_pts = points.get(first..=last_u).ok_or(invalid)?;
        let contour_tags = tags.get(first..=last_u).ok_or(invalid)?;
        if fast_quads && contour_tags.iter().all(|&t| t & TAG_CUBIC == 0) {
            decompose_quads(contour_pts, contour_tags, pen);
        } else {
            decompose_contour(contour_pts, contour_tags, offset, multiplier, pen)?;
        }
    }
    Ok(())
}

mod cff;
use cff::load_cff_at_accel;

#[cfg(test)]
std::thread_local! {
    static NATIVE_PREPARATIONS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    static NATIVE_SLOT_HITS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
    static AUTOHINT_SLOT_HITS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

#[test]
#[allow(clippy::unwrap_used)]
fn adr0144_i1_i2_retains_two_preparations_for_native_loads() {
    // A TrueType sfnt that can prepare a size but has no glyph outlines.
    let data = [
        0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0, b'm', b'a', b'x', b'p', 0, 0, 0, 0, 0, 0, 0, 28, 0, 0,
        0, 6, 0, 0, 0x50, 0, 0, 0,
    ];
    let font = Font::for_shaping(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    NATIVE_PREPARATIONS.with(|calls| calls.set(0));
    for (size, target, version) in [
        (12, HintTarget::Normal, 40),
        (12, HintTarget::Light, 40),
        (12, HintTarget::Normal, 40),
        (12, HintTarget::Light, 40),
        (12, HintTarget::Light, 35),
        (12, HintTarget::Normal, 40),
        (12, HintTarget::Light, 35),
        (12, HintTarget::Light, 40),
    ] {
        assert!(
            outlines
                .load_native_truetype(GlyphId(0), size, target, &mut scratch, version)
                .is_err()
        );
    }
    NATIVE_PREPARATIONS.with(|calls| assert_eq!(calls.get(), 4));
}

#[test]
fn adr0144_i3_outlines_are_send_and_sync() {
    fn assert_send_and_sync<T: Send + Sync>() {}
    assert_send_and_sync::<Outlines<'static, 'static, 'static>>();
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
#[test]
fn adr0422_i2_first_load_skips_alloc_and_normal_to_light_hits() {
    use alloc::vec;
    fn be16(v: u16) -> [u8; 2] {
        v.to_be_bytes()
    }
    fn be32(v: u32) -> [u8; 4] {
        v.to_be_bytes()
    }
    fn make_sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut sorted: Vec<_> = tables.iter().collect();
        sorted.sort_by_key(|(tag, _)| **tag);
        let n = u16::try_from(sorted.len()).unwrap();
        let dir_len = 12usize.saturating_add(16usize.saturating_mul(sorted.len()));
        let mut out = Vec::with_capacity(dir_len);
        out.extend_from_slice(&be32(0x0001_0000));
        out.extend_from_slice(&be16(n));
        out.extend_from_slice(&be16(64));
        out.extend_from_slice(&be16(2));
        out.extend_from_slice(&be16(0));
        let mut body = Vec::new();
        for &(tag, data) in &sorted {
            let off = u32::try_from(dir_len.saturating_add(body.len())).unwrap();
            let len = u32::try_from(data.len()).unwrap();
            out.extend_from_slice(*tag);
            out.extend_from_slice(&be32(0));
            out.extend_from_slice(&be32(off));
            out.extend_from_slice(&be32(len));
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        out.extend_from_slice(&body);
        out
    }
    fn put(buf: &mut [u8], at: usize, src: &[u8]) {
        buf.get_mut(at..at.saturating_add(src.len()))
            .unwrap()
            .copy_from_slice(src);
    }
    fn simple_triangle(instructions: &[u8]) -> Vec<u8> {
        let mut g = Vec::new();
        g.extend_from_slice(&1i16.to_be_bytes());
        g.extend_from_slice(&100i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&500i16.to_be_bytes());
        g.extend_from_slice(&500i16.to_be_bytes());
        g.extend_from_slice(&be16(2));
        g.extend_from_slice(&be16(u16::try_from(instructions.len()).unwrap()));
        g.extend_from_slice(instructions);
        g.extend_from_slice(&[1, 1, 1]);
        g.extend_from_slice(&100i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&400i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&500i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g
    }

    let g1 = simple_triangle(&[0x01, 0xb1, 0, 64, 0x48]);
    let g2 = simple_triangle(&[]);
    let glyphs = [Vec::new(), g1, g2];
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in &glyphs {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

    let mut head = vec![0u8; 54];
    put(&mut head, 0, &be32(0x0001_0000));
    put(&mut head, 12, &be32(0x5F0F_3CF5));
    put(&mut head, 18, &be16(1000));
    put(&mut head, 50, &1i16.to_be_bytes());

    let mut hhea = vec![0u8; 36];
    put(&mut hhea, 0, &be32(0x0001_0000));
    put(&mut hhea, 34, &be16(3));

    let mut hmtx = Vec::new();
    for (adv, lsb) in [(500u16, 0i16), (700, 100), (650, 100)] {
        hmtx.extend_from_slice(&be16(adv));
        hmtx.extend_from_slice(&lsb.to_be_bytes());
    }

    let mut maxp = vec![0u8; 32];
    put(&mut maxp, 0, &be32(0x0001_0000));
    put(&mut maxp, 4, &be16(3));
    put(&mut maxp, 6, &be16(8));
    put(&mut maxp, 8, &be16(2));
    put(&mut maxp, 22, &be16(16));

    let data = make_sfnt(&[
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"maxp", maxp),
        (b"glyf", glyf),
        (b"loca", loca),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();

    NATIVE_PREPARATIONS.with(|c| c.set(0));
    NATIVE_SLOT_HITS.with(|c| c.set(0));

    // 1st native load: no cache allocation.
    let first = outlines
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    assert!(outlines.native_slots.get().is_none());
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 0));
    NATIVE_PREPARATIONS.with(|c| assert_eq!(c.get(), 1));
    let expected_normal_pts = scratch.points().to_vec();

    // 2nd native load: allocates slot table and retains glyph 1 (Normal).
    let second = outlines
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(scratch.points(), expected_normal_pts.as_slice());
    let table = outlines.native_slots.get().unwrap();
    assert_eq!(table.stats().0, 1);
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 0));

    // 3rd native load (after oblique deformation): hits cache and skips VM preparation.
    let _ = scratch.oblique_slot();
    assert_ne!(scratch.points(), expected_normal_pts.as_slice());
    let third = outlines
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    assert_eq!(third, first);
    assert_eq!(scratch.points(), expected_normal_pts.as_slice());
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 1));
    NATIVE_PREPARATIONS.with(|c| assert_eq!(c.get(), 1));

    // Switching from Normal to Light on the same Outlines:
    // 1st Light load misses and stores Light without colliding/dropping;
    // 2nd Light load hits and skips VM execution.
    let light_1 = outlines
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Light, &mut scratch)
        .unwrap();
    let expected_light_pts = scratch.points().to_vec();
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 1));
    NATIVE_PREPARATIONS.with(|c| assert_eq!(c.get(), 2));

    let light_2 = outlines
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Light, &mut scratch)
        .unwrap();
    assert_eq!(light_1, light_2);
    assert_eq!(scratch.points(), expected_light_pts.as_slice());
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 2));
    NATIVE_PREPARATIONS.with(|c| assert_eq!(c.get(), 2));

    // Normal entry remains cached and hits on return.
    let back_to_normal = outlines
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    assert_eq!(back_to_normal, first);
    assert_eq!(scratch.points(), expected_normal_pts.as_slice());
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 3));

    // Changing ppem misses and invokes preparation; original slots remain intact.
    let _ = outlines
        .load_truetype_v40(GlyphId(1), 20, HintTarget::Normal, &mut scratch)
        .unwrap();
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 3));
    NATIVE_PREPARATIONS.with(|c| assert_eq!(c.get(), 3));

    // Clone shares the published Arc table and newly admitted entries.
    let cloned = outlines.clone();
    assert!(core::ptr::eq(cloned.native_slots.get().unwrap(), table));
    let _ = cloned
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 4));

    let _ = cloned
        .load_truetype_v40(GlyphId(2), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    let _ = outlines
        .load_truetype_v40(GlyphId(2), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 5));

    // with_location starts with an empty cache.
    let alt = outlines.with_location(sofel_font::var::Location::default_ref());
    assert!(alt.native_slots.get().is_none());
    let _ = alt
        .load_truetype_v40(GlyphId(1), 16, HintTarget::Normal, &mut scratch)
        .unwrap();
    assert!(alt.native_slots.get().is_none());
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 5));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
#[test]
fn adr0422_i3_roboto_normal_then_light_hits_without_collision_drop() {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata")
        });
    let path = dir.join("harfbuzz/perf/fonts/Roboto-Regular.ttf");
    let Ok(data) = std::fs::read(&path) else {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "missing {}",
            path.display()
        );
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let fresh = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    let mut fresh_scratch = Scratch::default();
    let total = u16::try_from(font.num_glyphs()).unwrap();

    // Pass 1: load all glyphs with Normal.
    for gid in 0..total {
        let _ = outlines
            .load_truetype_v40(
                GlyphId(u32::from(gid)),
                16,
                HintTarget::Normal,
                &mut scratch,
            )
            .unwrap();
    }

    // Pass 2: switch to Light on the same Outlines (1st Light pass populates Light slots).
    NATIVE_SLOT_HITS.with(|c| c.set(0));
    NATIVE_PREPARATIONS.with(|c| c.set(0));
    for gid in 0..total {
        let got = outlines
            .load_truetype_v40(GlyphId(u32::from(gid)), 16, HintTarget::Light, &mut scratch)
            .unwrap();
        let expected = fresh
            .load_truetype_v40(
                GlyphId(u32::from(gid)),
                16,
                HintTarget::Light,
                &mut fresh_scratch,
            )
            .unwrap();
        assert_eq!(got, expected);
        assert_eq!(scratch.points(), fresh_scratch.points());
    }
    NATIVE_SLOT_HITS.with(|c| assert_eq!(c.get(), 0));
    NATIVE_PREPARATIONS.with(|c| assert_eq!(c.get(), 2)); // 1 for outlines + 1 for fresh

    // Pass 3: 2nd Light pass must hit cached slots across Roboto's 3,359 glyphs with zero VM preparations.
    NATIVE_SLOT_HITS.with(|c| c.set(0));
    NATIVE_PREPARATIONS.with(|c| c.set(0));
    for gid in 0..total {
        let _ = outlines
            .load_truetype_v40(GlyphId(u32::from(gid)), 16, HintTarget::Light, &mut scratch)
            .unwrap();
    }
    let hits = NATIVE_SLOT_HITS.with(core::cell::Cell::get);
    let preps = NATIVE_PREPARATIONS.with(core::cell::Cell::get);
    assert_eq!(preps, 0);
    // Almost all of the 3,359 glyphs remain in the 16,384-slot / 332,000-pt cache (unlike 0% in 0366).
    assert!(
        hits >= usize::from(total).saturating_mul(98) / 100,
        "expected >=98% hits on 2nd Light pass, got {hits}/{total}"
    );
    let stats = outlines.native_slots.get().unwrap().stats();
    assert!(
        stats.0 > 3200 && stats.1 <= 4 * 1024 * 1024,
        "stats={stats:?}"
    );
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::cast_possible_truncation)]
#[test]
fn adr0428_i2_first_autohint_skips_alloc_and_second_caches() {
    use alloc::vec;
    fn be16(v: u16) -> [u8; 2] {
        v.to_be_bytes()
    }
    fn be32(v: u32) -> [u8; 4] {
        v.to_be_bytes()
    }
    fn make_sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut sorted: Vec<_> = tables.iter().collect();
        sorted.sort_by_key(|(tag, _)| **tag);
        let n = u16::try_from(sorted.len()).unwrap();
        let dir_len = 12usize.saturating_add(16usize.saturating_mul(sorted.len()));
        let mut out = Vec::with_capacity(dir_len);
        out.extend_from_slice(&be32(0x0001_0000));
        out.extend_from_slice(&be16(n));
        out.extend_from_slice(&be16(64));
        out.extend_from_slice(&be16(2));
        out.extend_from_slice(&be16(0));
        let mut body = Vec::new();
        for &(tag, data) in &sorted {
            let off = u32::try_from(dir_len.saturating_add(body.len())).unwrap();
            let len = u32::try_from(data.len()).unwrap();
            out.extend_from_slice(*tag);
            out.extend_from_slice(&be32(0));
            out.extend_from_slice(&be32(off));
            out.extend_from_slice(&be32(len));
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        out.extend_from_slice(&body);
        out
    }
    fn put(buf: &mut [u8], at: usize, src: &[u8]) {
        buf.get_mut(at..at.saturating_add(src.len()))
            .unwrap()
            .copy_from_slice(src);
    }
    fn simple_rect() -> Vec<u8> {
        let mut g = Vec::new();
        g.extend_from_slice(&1i16.to_be_bytes());
        g.extend_from_slice(&100i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&500i16.to_be_bytes());
        g.extend_from_slice(&600i16.to_be_bytes());
        g.extend_from_slice(&be16(3));
        g.extend_from_slice(&be16(0));
        g.extend_from_slice(&[1, 1, 1, 1]);
        g.extend_from_slice(&100i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&400i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&600i16.to_be_bytes());
        g.extend_from_slice(&(-400i16).to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g
    }

    let g1 = simple_rect();
    let g2 = simple_rect();
    let glyphs = [Vec::new(), g1, g2];
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in &glyphs {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

    let mut head = vec![0u8; 54];
    put(&mut head, 0, &be32(0x0001_0000));
    put(&mut head, 12, &be32(0x5F0F_3CF5));
    put(&mut head, 18, &be16(1000));
    put(&mut head, 50, &1i16.to_be_bytes());

    let mut hhea = vec![0u8; 36];
    put(&mut hhea, 0, &be32(0x0001_0000));
    put(&mut hhea, 34, &be16(3));

    let mut hmtx = Vec::new();
    for (adv, lsb) in [(500u16, 0i16), (700, 100), (650, 100)] {
        hmtx.extend_from_slice(&be16(adv));
        hmtx.extend_from_slice(&lsb.to_be_bytes());
    }

    let mut maxp = vec![0u8; 32];
    put(&mut maxp, 0, &be32(0x0001_0000));
    put(&mut maxp, 4, &be16(3));
    put(&mut maxp, 6, &be16(8));
    put(&mut maxp, 8, &be16(2));

    let data = make_sfnt(&[
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"maxp", maxp),
        (b"glyf", glyf),
        (b"loca", loca),
    ]);
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut cache = AutoHintCache::new(&outlines);
    let mut scratch = Scratch::default();

    AUTOHINT_SLOT_HITS.with(|c| c.set(0));

    // Error load must not advance cache allocation state.
    assert!(
        outlines
            .load_auto_hinted(
                GlyphId(999),
                16,
                HintTarget::Normal,
                &mut cache,
                &mut scratch
            )
            .is_err()
    );
    assert!(outlines.autohint_slots.get().is_none());

    // 1st autohint load: no table allocation yet.
    let first = outlines
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Normal, &mut cache, &mut scratch)
        .unwrap();
    assert!(outlines.autohint_slots.get().is_none());
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 0));
    let expected_normal_pts = scratch.points().to_vec();

    // 2nd autohint load: allocates table (<= 4 MiB) and stores glyph 1.
    let second = outlines
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Normal, &mut cache, &mut scratch)
        .unwrap();
    assert_eq!(first, second);
    assert_eq!(scratch.points(), expected_normal_pts.as_slice());
    let table = outlines.autohint_slots.get().unwrap();
    let (entries, bytes) = table.stats();
    assert_eq!(entries, 1);
    assert!(bytes <= 4 * 1024 * 1024);
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 0));

    // 3rd autohint load (even after oblique): hits cache.
    let _ = scratch.oblique_slot();
    let third = outlines
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Normal, &mut cache, &mut scratch)
        .unwrap();
    assert_eq!(third, first);
    assert_eq!(scratch.points(), expected_normal_pts.as_slice());
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 1));

    // Switching target to Light misses once, then hits on 2nd Light load.
    let light_1 = outlines
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Light, &mut cache, &mut scratch)
        .unwrap();
    let expected_light_pts = scratch.points().to_vec();
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 1));
    let light_2 = outlines
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Light, &mut cache, &mut scratch)
        .unwrap();
    assert_eq!(light_1, light_2);
    assert_eq!(scratch.points(), expected_light_pts.as_slice());
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 2));

    // Returning to Normal still hits.
    let back = outlines
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Normal, &mut cache, &mut scratch)
        .unwrap();
    assert_eq!(back, first);
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 3));

    // Clone shares published table; with_location starts empty.
    let cloned = outlines.clone();
    assert!(core::ptr::eq(cloned.autohint_slots.get().unwrap(), table));
    let _ = cloned
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Normal, &mut cache, &mut scratch)
        .unwrap();
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 4));

    let alt = outlines.with_location(sofel_font::var::Location::default_ref());
    assert!(alt.autohint_slots.get().is_none());
    let _ = alt
        .load_auto_hinted(GlyphId(1), 16, HintTarget::Normal, &mut cache, &mut scratch)
        .unwrap();
    assert!(alt.autohint_slots.get().is_none());
    AUTOHINT_SLOT_HITS.with(|c| assert_eq!(c.get(), 4));
}

#[test]
#[allow(clippy::unwrap_used)]
fn adr0442_i5_source_han_sans_hit_rate_and_retention() {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata")
        });
    let path = dir.join("harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf");
    let Ok(data) = std::fs::read(&path) else {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "missing {}",
            path.display()
        );
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let total = font.num_glyphs();
    assert_eq!(total, 10_452);

    for target in [HintTarget::Normal, HintTarget::Light] {
        let outlines = Outlines::new(font.default_instance());
        let mut cache = AutoHintCache::new(&outlines);
        let mut scratch = Scratch::default();

        for gid in 0..total {
            outlines
                .load_auto_hinted(GlyphId(gid), 16, target, &mut cache, &mut scratch)
                .unwrap();
        }
        let table = outlines.autohint_slots.get().unwrap();
        let (live_entries, allocated_bytes) = table.stats();
        assert!(
            allocated_bytes <= tt_prepared::AUTOHINT_CACHE_MAX_BYTES,
            "allocated_bytes={allocated_bytes}"
        );
        assert!(
            live_entries >= 10_000,
            "target={target:?} live_entries={live_entries} < 10_000"
        );

        AUTOHINT_SLOT_HITS.with(|c| c.set(0));
        for gid in 0..total {
            outlines
                .load_auto_hinted(GlyphId(gid), 16, target, &mut cache, &mut scratch)
                .unwrap();
        }
        let hits = AUTOHINT_SLOT_HITS.with(core::cell::Cell::get);
        assert!(
            hits * 100 >= usize::try_from(total).unwrap() * 98,
            "target={target:?} hits={hits}/{total} < 98%"
        );
    }
}

#[test]
fn adr0450_i3_composite_child_cache_layout_size() {
    assert_eq!(core::mem::size_of::<CompositeChildSlot>(), 32);
    #[cfg(target_pointer_width = "64")]
    assert_eq!(core::mem::size_of::<CompositeChildCache>(), 200);
    assert!(core::mem::size_of::<CompositeChildCache>() <= 200);
}
