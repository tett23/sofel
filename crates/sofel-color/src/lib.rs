//! Color glyphs through the [`Painter`] (ADR 0023): `CPAL` palettes,
//! `COLR` layers and paints, `SVG ` documents and the PNG glyphs of
//! `CBDT` and `sbix`, as HarfBuzz 15.1.0 paints them; the glyph boxes
//! HarfBuzz gives for them; and the queries that font fallback needs.
//!
//! Ported from HarfBuzz 15.1.0 (commit
//! 3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372): `src/hb-ot-font.cc`
//! (`hb_ot_paint_glyph_or_fail`, `hb_ot_get_glyph_extents`),
//! `src/OT/Color/COLR/COLR.hh`, `src/OT/Color/CPAL/CPAL.hh`,
//! `src/OT/Color/svg/svg.hh`, `src/hb-ot-color.cc`,
//! `src/hb-paint-extents.hh` and `src/hb-paint-bounded.hh`. Copyright ©
//! the HarfBuzz authors. Used under HarfBuzz's "Old MIT" license; see
//! THIRD_PARTY_NOTICES.md.
//!
//! The commands are in font units with y growing upwards, without
//! HarfBuzz's root scale: the caller puts its scale and position in its
//! own transform. Numbers are `f32`, computed in HarfBuzz's order.
//!
//! # Example
//!
//! Record the commands of a glyph and look at them:
//!
//! ```no_run
//! use sofel_color::{PaintOptions, Painted, Recording, Scratch, paint_recording};
//! use sofel_outline::font::Font;
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let data = std::fs::read("emoji.ttf")?;
//!     let font = Font::new(&data, 0)?;
//!     let glyph = font.nominal_glyph(0x1F600).ok_or("no glyph")?;
//!     let mut scratch = Scratch::default();
//!     let mut rec = Recording::new();
//!     let painted = paint_recording(&font, glyph.0, &PaintOptions::default(), &mut scratch, &mut rec);
//!     if painted != Painted::None {
//!         println!("{painted:?}: {} commands", rec.commands().len());
//!     }
//!     Ok(())
//! }
//! ```

#![no_std]
#![warn(missing_docs)]
#![forbid(unsafe_code)]

extern crate alloc;

mod extents;
mod index;
pub use index::ColorIndex;
mod ft_paint;
pub use ft_paint::{FtPaint, FtPaintGraph};
mod paint;
mod palette;
mod raw;
mod record;
mod v1;

use sofel_outline::Outlines;
use sofel_outline::font::geom::{GlyphExtents, Image, Painter, Transform};
use sofel_outline::font::read::colr::FOREGROUND;
use sofel_outline::font::{Font, HbScale};

use crate::extents::{Extents, ExtentsPainter, ExtentsStacks, GlyphBox};
use crate::paint::{
    Direct, colr, direct, paint_any, paint_any_tables, paint_colr_only, svg, svg_doc_of,
    svg_document_of,
};
use crate::palette::cpal;

pub use paint::Painted;
pub use palette::{
    PaintOptions, Palette, find_palette, palette_color_name_id, palette_colors, palette_count,
    palette_entry_count, palette_flags, palette_name_id,
};
pub use raw::{PaintRef, RawPaintGraph, base_paint, clip_box, layer_paint, layer_paint_count};
pub use record::{PaintCommand, RecordedBrush, Recording};
pub use sofel_outline::font::read::colr::{
    Affine, ClipBox, ColorLine as RawColorLine, ColorStop as RawColorStop, Paint,
};

pub(crate) const COLR_FITS_SLOTS: usize = 16;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct ColrFitsEntry {
    ptr: usize,
    len: usize,
    fits: bool,
    stamp: u32,
}

#[derive(Clone, Default, Debug)]
pub(crate) struct ColrFitsCache {
    entries: [Option<ColrFitsEntry>; COLR_FITS_SLOTS],
    clock: u32,
    last: usize,
}

impl ColrFitsCache {
    fn clear(&mut self) {
        self.entries = [None; COLR_FITS_SLOTS];
        self.clock = 0;
        self.last = 0;
    }

    fn next_stamp(&mut self) -> u32 {
        if self.clock == u32::MAX {
            let mut order: [usize; COLR_FITS_SLOTS] = core::array::from_fn(|i| i);
            order.sort_by_key(|&i| self.entries.get(i).and_then(|s| *s).map_or(0, |e| e.stamp));
            let mut next = 1u32;
            for i in order {
                if let Some(Some(entry)) = self.entries.get_mut(i) {
                    entry.stamp = next;
                    next = next.saturating_add(1);
                }
            }
            self.clock = next;
            return next;
        }
        self.clock = self.clock.saturating_add(1);
        self.clock
    }

    fn get_or_insert(&mut self, colr: &sofel_outline::font::read::colr::Colr<'_>) -> bool {
        let ptr = colr.data().as_ptr().addr();
        let len = colr.data().len();
        if let Some(Some(entry)) = self.entries.get(self.last)
            && entry.ptr == ptr
            && entry.len == len
        {
            return entry.fits;
        }
        if let Some(idx) = self
            .entries
            .iter()
            .position(|slot| matches!(slot, Some(entry) if entry.ptr == ptr && entry.len == len))
        {
            let stamp = self.next_stamp();
            if let Some(Some(entry)) = self.entries.get_mut(idx) {
                entry.stamp = stamp;
                self.last = idx;
                return entry.fits;
            }
        }
        let fits = colr.v1_fits();
        let stamp = self.next_stamp();
        let mut target = 0usize;
        let mut oldest = u32::MAX;
        for (i, slot) in self.entries.iter().enumerate() {
            match slot {
                None => {
                    target = i;
                    break;
                }
                Some(entry) if entry.stamp <= oldest => {
                    oldest = entry.stamp;
                    target = i;
                }
                Some(_) => {}
            }
        }
        if let Some(slot) = self.entries.get_mut(target) {
            *slot = Some(ColrFitsEntry {
                ptr,
                len,
                fits,
                stamp,
            });
            self.last = target;
        }
        fits
    }
}

/// The work memory of [`paint`] and [`glyph_extents`]: color stops and
/// the glyphs and layers being walked. Keep it and reuse it across
/// glyphs (ADR 0003).
#[derive(Clone, Default, Debug)]
pub struct Scratch {
    pub(crate) v1: v1::V1Stacks,
    pub(crate) extents: ExtentsStacks,
    pub(crate) outline: sofel_outline::Scratch,
    pub(crate) glyph: sofel_outline::font::GlyphScratch,
    pub(crate) colr_fits: ColrFitsCache,
}

/// Disjoint borrow of [`Scratch`] for COLR paint execution while
/// [`ExtentsPainter`] holds `extents`, `outline`, and `glyph`.
pub(crate) struct PaintScratch<'s> {
    pub(crate) v1: &'s mut v1::V1Stacks,
    pub(crate) colr_fits: &'s mut ColrFitsCache,
}

impl Scratch {
    /// Forgets the remembered `COLR` check and compiled `COLRv1` tape cache.
    /// The caches are keyed by table addresses and lengths, so call this
    /// (or use a new value) before drawing from a font placed where a freed
    /// one was (ADR 0165).
    pub fn clear(&mut self) {
        self.colr_fits.clear();
        self.v1.clear();
        self.glyph.clear();
    }

    /// Whether the version 1 paints of `colr` fit, remembered in a 16-entry
    /// LRU cache.
    pub(crate) fn v1_fits(&mut self, colr: &sofel_outline::font::read::colr::Colr<'_>) -> bool {
        self.colr_fits.get_or_insert(colr)
    }
}

/// Pre-parsed sfnt color and bitmap table views borrowed from `Font<'a>`.
#[derive(Clone, Copy, Debug)]
pub struct ColorTables<'a> {
    pub(crate) colr: Option<sofel_outline::font::read::colr::Colr<'a>>,
    pub(crate) cpal: Option<sofel_outline::font::read::cpal::Cpal<'a>>,
    pub(crate) svg: Option<sofel_outline::font::read::svg::Svg<'a>>,
    pub(crate) cbdt: Option<sofel_bitmap::CbdtTable<'a>>,
    pub(crate) sbix: Option<sofel_bitmap::SbixTable<'a>>,
    pub(crate) has_ebdt: bool,
    pub(crate) hb_upem: u16,
    pub(crate) num_glyphs: u32,
}

impl<'a> ColorTables<'a> {
    /// Parses the color and bitmap table directory entries of `font` once.
    pub fn new(font: &Font<'a>) -> Self {
        use sofel_bitmap::{CbdtTable, SbixTable, StrikeTable};
        Self {
            colr: colr(font),
            cpal: cpal(font),
            svg: svg(font),
            cbdt: CbdtTable::parse(font),
            sbix: SbixTable::parse(font),
            has_ebdt: sofel_bitmap::strikes(font)
                .any(|s| matches!(s.table, StrikeTable::Eblc | StrikeTable::Bloc)),
            hb_upem: font.hb_units_per_em(),
            num_glyphs: font.num_glyphs(),
        }
    }

    pub(crate) fn unscaled_scale(&self) -> HbScale {
        let upem = i32::from(self.hb_upem);
        HbScale::new(upem, upem, self.hb_upem)
    }

    pub(crate) fn bitmap_extents(
        &self,
        glyph: u32,
        ppem: u16,
        scale: &HbScale,
    ) -> Option<GlyphExtents> {
        self.sbix
            .and_then(|s| s.extents(glyph, ppem, self.hb_upem, self.num_glyphs, scale))
            .or_else(|| {
                self.cbdt
                    .and_then(|c| c.extents(glyph, ppem, self.hb_upem, scale))
            })
    }

    /// The format [`ColorTables::paint`] would paint `glyph` from, without
    /// walking the paint.
    pub fn glyph_color_format(&self, glyph: u32) -> Option<ColorFormat> {
        if let Some(c) = self.colr {
            if c.version() >= 1 && c.base_glyph_paint(glyph).is_some() {
                return Some(ColorFormat::ColrV1);
            }
            if c.find_base_glyph(glyph)
                .is_some_and(|r| u32::from(r.glyph) == glyph)
            {
                return Some(ColorFormat::ColrV0);
            }
        }
        if svg_doc_of(self.svg, glyph).is_some() {
            return Some(ColorFormat::Svg);
        }
        if self.cbdt.is_some_and(|cbdt| cbdt.png(glyph, 0).is_some()) {
            return Some(ColorFormat::Cbdt);
        }
        if self
            .sbix
            .is_some_and(|sbix| sbix.png(glyph, 0, self.num_glyphs).is_some())
        {
            return Some(ColorFormat::Sbix);
        }
        None
    }

    /// The pre-parsed `COLR` table of this font, if present and usable.
    pub fn colr(&self) -> Option<sofel_outline::font::read::colr::Colr<'a>> {
        self.colr
    }

    /// The pre-parsed `CPAL` table of this font, if present.
    pub fn cpal(&self) -> Option<sofel_outline::font::read::cpal::Cpal<'a>> {
        self.cpal
    }

    /// [`svg_document`] of `glyph` from this pre-parsed `SVG ` table.
    pub fn svg_document(&self, glyph: u32) -> Option<SvgDocument<'a>> {
        svg_document_of(self.svg, glyph)
    }

    /// [`layers`] of `glyph` from these pre-parsed tables.
    pub fn layers(&self, glyph: u32) -> impl Iterator<Item = (u32, Option<u16>)> + 'a {
        self.colr
            .into_iter()
            .flat_map(move |c| c.glyph_layers(glyph))
            .map(layer_entry)
    }

    /// The color and bitmap formats of the font, with the `COLR` version 1
    /// check remembered in `scratch`.
    pub fn color_formats(&self, scratch: &mut Scratch) -> ColorFormats {
        let mut bits = 0u8;
        if self.colr.is_some_and(|c| c.num_base_glyphs() > 0) {
            bits |= ColorFormats::COLR_V0;
        }
        if self.colr.is_some_and(|c| {
            c.version() >= 1 && c.num_base_glyph_paints() > 0 && scratch.v1_fits(&c)
        }) {
            bits |= ColorFormats::COLR_V1;
        }
        if self.cpal.is_some_and(|c| c.num_palettes() > 0) {
            bits |= ColorFormats::CPAL;
        }
        if self.svg.is_some() {
            bits |= ColorFormats::SVG;
        }
        if self.cbdt.is_some() {
            bits |= ColorFormats::CBDT;
        }
        if self.sbix.is_some() {
            bits |= ColorFormats::SBIX;
        }
        if self.has_ebdt {
            bits |= ColorFormats::EBDT;
        }
        ColorFormats(bits)
    }

    /// Paints `glyph` at `instance` using these pre-parsed tables.
    pub fn paint<'f, 'l, 's: 'l>(
        &self,
        instance: sofel_outline::font::var::Instance<'f, 'a, 'l, 's>,
        glyph: u32,
        options: &PaintOptions<'a>,
        scratch: &mut Scratch,
        painter: &mut impl Painter,
    ) -> Painted {
        paint_any_tables(
            self,
            instance,
            glyph,
            options,
            scratch,
            &mut direct(painter),
        )
    }

    /// Paints `glyph` at `instance`, passing borrowed [`Image<'a>`] values
    /// directly to `on_image`.
    pub fn paint_at_with_image<P: Painter>(
        &self,
        instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
        glyph: u32,
        options: &PaintOptions<'a>,
        scratch: &mut Scratch,
        painter: &mut P,
        on_image: impl FnMut(&mut P, Image<'a>) -> bool,
    ) -> Painted {
        paint_any_tables(
            self,
            instance,
            glyph,
            options,
            scratch,
            &mut Direct { painter, on_image },
        )
    }

    /// Records color glyph commands at `instance` using these pre-parsed tables.
    pub fn paint_recording_at(
        &self,
        instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
        glyph: u32,
        options: &PaintOptions<'a>,
        scratch: &mut Scratch,
        recording: &mut Recording<'a>,
    ) -> Painted {
        paint_any_tables(self, instance, glyph, options, scratch, recording)
    }

    /// HarfBuzz's glyph box of `glyph` at the default scale using these
    /// pre-parsed tables.
    pub fn glyph_extents(
        &self,
        outlines: &Outlines<'_, '_, '_>,
        glyph: u32,
        scratch: &mut Scratch,
    ) -> Option<GlyphExtents> {
        self.scaled_glyph_extents(outlines, glyph, &self.unscaled_scale(), scratch)
    }

    /// [`ColorTables::glyph_extents`] at `scale` (HarfBuzz's font scale).
    pub fn scaled_glyph_extents(
        &self,
        outlines: &Outlines<'_, '_, '_>,
        glyph: u32,
        scale: &HbScale,
        scratch: &mut Scratch,
    ) -> Option<GlyphExtents> {
        if let Some(e) = self.bitmap_extents(glyph, 0, scale) {
            return Some(e);
        }
        if let Some(e) = colr_extents(self, outlines, glyph, scale, scratch) {
            return Some(e);
        }
        outlines
            .hb_extents()
            .scaled_glyph_extents(sofel_outline::font::read::GlyphId(glyph), scale)
    }
}

/// Paints `glyph` into `painter` as HarfBuzz's `hb_ot_paint_glyph_or_fail`
/// does: from `COLR`, else `SVG `, else `CBDT`, else `sbix`. Returns the
/// format used; [`Painted::None`] (nothing painted) for glyphs that are
/// not color glyphs, which a caller may fill with the foreground color
/// as HarfBuzz's `hb_font_paint_glyph` does.
pub fn paint<'f, 'a: 'f, 'l, 's: 'l>(
    font: impl Into<sofel_outline::font::var::Instance<'f, 'a, 'l, 's>>,
    glyph: u32,
    options: &PaintOptions<'a>,
    scratch: &mut Scratch,
    painter: &mut impl Painter,
) -> Painted {
    paint_any(font.into(), glyph, options, scratch, &mut direct(painter))
}

/// Paints color glyph commands at `instance` into `painter`, passing any
/// font-borrowed [`Image<'a>`] directly to `on_image` so callers can keep
/// `'static` command buffers across glyphs (ADR 0245).
pub fn paint_at_with_image<'a, P: Painter>(
    instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
    glyph: u32,
    options: &PaintOptions<'a>,
    scratch: &mut Scratch,
    painter: &mut P,
    on_image: impl FnMut(&mut P, Image<'a>) -> bool,
) -> Painted {
    paint_any(
        instance,
        glyph,
        options,
        scratch,
        &mut Direct { painter, on_image },
    )
}

/// [`paint`] into a [`Recording`], which keeps images (their data
/// borrows the font).
pub fn paint_recording<'f, 'a: 'f, 'l, 's: 'l>(
    font: impl Into<sofel_outline::font::var::Instance<'f, 'a, 'l, 's>>,
    glyph: u32,
    options: &PaintOptions<'a>,
    scratch: &mut Scratch,
    recording: &mut Recording<'a>,
) -> Painted {
    paint_any(font.into(), glyph, options, scratch, recording)
}

/// Records color glyph commands at the supplied variation location.
pub fn paint_recording_at<'a>(
    instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
    glyph: u32,
    options: &PaintOptions<'a>,
    scratch: &mut Scratch,
    recording: &mut Recording<'a>,
) -> Painted {
    paint_any(instance, glyph, options, scratch, recording)
}

/// Paint with HarfBuzz's synthetic slant around the glyph commands.
/// The image callback's deprecated slant argument stays zero; the
/// surrounding transform carries the shear for every paint format.
pub fn paint_recording_at_with_slant<'a>(
    instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
    glyph: u32,
    options: &PaintOptions<'a>,
    slant_xy: f32,
    scratch: &mut Scratch,
    recording: &mut Recording<'a>,
) -> Painted {
    if slant_xy != 0.0 {
        recording.push_transform(Transform {
            xy: slant_xy,
            ..Transform::IDENTITY
        });
    }
    let painted = paint_any(instance, glyph, options, scratch, recording);
    if slant_xy != 0.0 {
        recording.pop_transform();
    }
    painted
}

/// The `COLR` version 0 layers of `glyph`: each layer's glyph and its
/// palette entry, `None` for the foreground color
/// (`hb_ot_color_glyph_get_layers`, `FT_Get_Color_Glyph_Layer`).
pub fn layers<'a>(font: &Font<'a>, glyph: u32) -> impl Iterator<Item = (u32, Option<u16>)> + 'a {
    colr(font)
        .into_iter()
        .flat_map(move |c| c.glyph_layers(glyph))
        .map(layer_entry)
}

/// A layer record's glyph and palette entry, `None` for the foreground.
#[inline]
fn layer_entry((glyph, entry): (u16, u16)) -> (u32, Option<u16>) {
    (u32::from(glyph), (entry != FOREGROUND).then_some(entry))
}

/// The SVG document of a glyph.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SvgDocument<'a> {
    /// The document as stored (gzip-compressed when it starts with
    /// 0x1F 0x8B).
    pub data: &'a [u8],
    /// The document's index in the table.
    pub index: u32,
    /// The first glyph the document covers.
    pub start_glyph: u32,
    /// The last glyph the document covers.
    pub end_glyph: u32,
}

/// The SVG document of `glyph` (`hb_ot_color_glyph_reference_svg`,
/// `hb_ot_color_glyph_get_svg_document_index`,
/// `hb_ot_color_get_svg_document_glyph_range`). The glyph is the
/// element with `id="glyph<id>"` in it.
pub fn svg_document<'a>(font: &Font<'a>, glyph: u32) -> Option<SvgDocument<'a>> {
    svg_document_of(svg(font), glyph)
}

/// A color or bitmap format a font or glyph has.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColorFormat {
    /// `COLR` version 1 paints.
    ColrV1,
    /// `COLR` version 0 layers.
    ColrV0,
    /// `SVG ` documents.
    Svg,
    /// `CBDT` bitmaps.
    Cbdt,
    /// `sbix` bitmaps.
    Sbix,
}

/// The color and bitmap formats of a font, as bits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ColorFormats(pub u8);

impl ColorFormats {
    /// `COLR` version 0 layers (`hb_ot_color_has_layers`).
    pub const COLR_V0: u8 = 1;
    /// `COLR` version 1 paints (`hb_ot_color_has_paint`).
    pub const COLR_V1: u8 = 2;
    /// `CPAL` palettes (`hb_ot_color_has_palettes`).
    pub const CPAL: u8 = 4;
    /// `SVG ` (`hb_ot_color_has_svg`).
    pub const SVG: u8 = 8;
    /// `CBDT` (`hb_ot_color_has_png`).
    pub const CBDT: u8 = 16;
    /// `sbix` (`hb_ot_color_has_png`).
    pub const SBIX: u8 = 32;
    /// Strikes of `EBLC` or `bloc` (FreeType's `FT_HAS_FIXED_SIZES` for
    /// fonts without color bitmaps).
    pub const EBDT: u8 = 64;

    /// Whether every bit of `bits` is set.
    pub fn has(&self, bits: u8) -> bool {
        self.0 & bits == bits
    }
}

/// The color and bitmap formats `font` has, for choosing fonts.
pub fn color_formats(font: &Font<'_>) -> ColorFormats {
    color_formats_with(font, &mut Scratch::default())
}

/// [`color_formats`], with the `COLR` version 1 check remembered in
/// `scratch` as [`paint`] remembers it (ADR 0165).
pub fn color_formats_with(font: &Font<'_>, scratch: &mut Scratch) -> ColorFormats {
    ColorTables::new(font).color_formats(scratch)
}

/// The format [`paint`] would paint `glyph` from, without walking the
/// paint: a `COLR` version 1 record, a version 0 record, an `SVG `
/// document, a `CBDT` PNG or an `sbix` PNG in the largest strike. It
/// does not check that the table's version 1 paints fit
/// ([`color_formats`] does): for a broken table whose paints HarfBuzz
/// drops, it may say [`ColorFormat::ColrV1`] where [`paint`] paints
/// from version 0 or nothing.
pub fn glyph_color_format(font: &Font<'_>, glyph: u32) -> Option<ColorFormat> {
    ColorTables::new(font).glyph_color_format(glyph)
}

/// `(float) v`.
fn to_f32(v: i32) -> f32 {
    // Rounds to nearest, as C's conversion does.
    #[allow(clippy::cast_precision_loss)]
    let f = v as f32;
    f
}

/// HarfBuzz's glyph box of `glyph` (`hb_font_get_glyph_extents` at the
/// default scale, `hb_ot_get_glyph_extents`): from `sbix`, `CBDT` (the
/// largest strikes) or `COLR`, else from the outlines
/// ([`Outlines::glyph_extents`]). In font units.
pub fn glyph_extents(
    outlines: &Outlines<'_, '_, '_>,
    glyph: u32,
    scratch: &mut Scratch,
) -> Option<GlyphExtents> {
    ColorTables::new(outlines.font()).glyph_extents(outlines, glyph, scratch)
}

/// [`glyph_extents`] at `scale` (HarfBuzz's font scale).
pub fn scaled_glyph_extents(
    outlines: &Outlines<'_, '_, '_>,
    glyph: u32,
    scale: &HbScale,
    scratch: &mut Scratch,
) -> Option<GlyphExtents> {
    ColorTables::new(outlines.font()).scaled_glyph_extents(outlines, glyph, scale, scratch)
}

/// HarfBuzz's `COLR::get_extents`: the clip box, else the painted box.
fn colr_extents(
    tables: &ColorTables<'_>,
    outlines: &Outlines<'_, '_, '_>,
    glyph: u32,
    scale: &HbScale,
    scratch: &mut Scratch,
) -> Option<GlyphExtents> {
    let c = tables.colr?;
    if c.version() >= 1
        && let Some(b) = c.clip_box(glyph)
    {
        return Some(clip_extents(&b, outlines, &c, scale));
    }
    painted_extents(tables, outlines, glyph, scale, scratch)
}

/// The box of a clip box at the location of `outlines`.
fn clip_extents<'a>(
    b: &sofel_outline::font::read::colr::ClipBox,
    outlines: &Outlines<'_, 'a, '_>,
    colr: &sofel_outline::font::read::colr::Colr<'a>,
    scale: &HbScale,
) -> GlyphExtents {
    let [x_min, y_min, x_max, y_max] = v1::clip_edges(b, &v1::deltas(outlines.instance(), colr));
    scale.scale_glyph_extents(GlyphExtents {
        x_bearing: x_min,
        y_bearing: y_max,
        width: x_max.saturating_sub(x_min),
        height: y_min.saturating_sub(y_max),
    })
}

/// The painted box of a glyph without a clip box.
fn painted_extents(
    tables: &ColorTables<'_>,
    outlines: &Outlines<'_, '_, '_>,
    glyph: u32,
    scale: &HbScale,
    scratch: &mut Scratch,
) -> Option<GlyphExtents> {
    let c = tables.colr?;
    let has_v1 = c.version() >= 1
        && c.num_base_glyph_paints() > 0
        && scratch.v1_fits(&c)
        && (scratch
            .v1
            .has_tape(c.data().as_ptr().addr(), c.data().len(), glyph)
            || c.base_glyph_paint(glyph).is_some());
    if has_v1 {
        return painted_extents_known(tables, outlines, glyph, scale, scratch);
    }
    let record = c.find_base_glyph(glyph)?;
    if u32::from(record.glyph) != glyph {
        return None;
    }
    painted_extents_with(tables, outlines, scale, scratch, |_, sink| {
        crate::paint::paint_colr_v0_record(&c, record, None, sink);
        true
    })
}

pub(crate) struct OutlinesBox<'o, 'data, 'loc, 'source, 's> {
    outlines: &'o Outlines<'data, 'loc, 'source>,
    has_varc: bool,
    outline: &'s mut sofel_outline::Scratch,
    glyph: &'s mut sofel_outline::font::GlyphScratch,
}

impl GlyphBox for OutlinesBox<'_, '_, '_, '_, '_> {
    fn glyph_box(&mut self, g: u32) -> Option<Extents> {
        let instance = self.outlines.instance();
        if let Some(r) = instance.glyf_control_box(
            sofel_outline::font::read::GlyphId(g),
            self.has_varc,
            self.glyph,
        ) {
            return Some(Extents {
                x_min: r.x_min,
                y_min: r.y_min,
                x_max: r.x_max,
                y_max: r.y_max,
            });
        }
        let c = self
            .outlines
            .load(
                sofel_outline::font::read::GlyphId(g),
                sofel_outline::Scale::Unscaled,
                self.outline,
            )
            .ok()?
            .cbox;
        Some(Extents::from_glyph(&GlyphExtents {
            x_bearing: c.x_min,
            y_bearing: c.y_max,
            width: c.x_max.saturating_sub(c.x_min),
            height: c.y_min.saturating_sub(c.y_max),
        }))
    }
}

pub(crate) fn painted_extents_with<'o, 'data, 'loc, 'source>(
    tables: &ColorTables<'_>,
    outlines: &'o Outlines<'data, 'loc, 'source>,
    scale: &HbScale,
    scratch: &mut Scratch,
    paint: impl FnOnce(
        PaintScratch<'_>,
        &mut ExtentsPainter<'_, OutlinesBox<'o, 'data, 'loc, 'source, '_>>,
    ) -> bool,
) -> Option<GlyphExtents> {
    let upem = to_f32(i32::from(tables.hb_upem));
    let root = Transform::scale(
        to_f32(scale.x_scale()) / upem,
        to_f32(scale.y_scale()) / upem,
    );
    let Scratch {
        v1,
        extents,
        outline,
        glyph: glyph_scratch,
        colr_fits,
    } = scratch;
    let glyph_box = OutlinesBox {
        outlines,
        has_varc: outlines.has_varc(),
        outline,
        glyph: glyph_scratch,
    };
    let mut painter = ExtentsPainter::new(extents, glyph_box);
    painter.push_transform(root);
    let painted = paint(PaintScratch { v1, colr_fits }, &mut painter);
    let e = painter.extents();
    if !painted {
        return None;
    }
    Some(if e.is_void() {
        GlyphExtents::default()
    } else {
        Extents::to_glyph(e)
    })
}

pub(crate) fn painted_extents_known(
    tables: &ColorTables<'_>,
    outlines: &Outlines<'_, '_, '_>,
    glyph: u32,
    scale: &HbScale,
    scratch: &mut Scratch,
) -> Option<GlyphExtents> {
    painted_extents_with(tables, outlines, scale, scratch, |ps, sink| {
        paint_colr_only(tables, outlines.instance(), glyph, ps, sink).is_some()
    })
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::*;

    #[test]
    fn adr0434_i1_extents_preserve_scratch_capacity() {
        let mut scratch = Scratch::default();
        scratch.extents.reserve_for_test(64);
        let t_ptr = scratch.extents.transforms_ptr();
        let c_ptr = scratch.extents.clips_ptr();
        let g_ptr = scratch.extents.groups_ptr();
        let t_cap = scratch.extents.transforms_cap();
        let c_cap = scratch.extents.clips_cap();
        let g_cap = scratch.extents.groups_cap();

        let mut sfnt = alloc::vec![0, 1, 0, 0, 0, 4, 0, 64, 0, 2, 0, 0];
        let mut head = alloc::vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = alloc::vec![0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[35] = 1;
        let maxp = alloc::vec![0, 0, 0x50, 0, 0, 1];
        let hmtx = alloc::vec![0u8; 4];

        let tables_data: [(&[u8; 4], &[u8]); 4] = [
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut off = 12usize + tables_data.len() * 16;
        for (tag, data) in &tables_data {
            sfnt.extend_from_slice(*tag);
            sfnt.extend_from_slice(&0u32.to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(off).unwrap().to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
            off += data.len();
        }
        for (_, data) in &tables_data {
            sfnt.extend_from_slice(data);
        }

        let font = Font::new(&sfnt, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let tables = ColorTables::new(&font);
        let scale = tables.unscaled_scale();

        let ext = painted_extents_with(&tables, &outlines, &scale, &mut scratch, |ps, sink| {
            let _ = ps.colr_fits;
            let _ = ps.v1;
            sink.push_clip_rectangle(sofel_outline::font::geom::Rect {
                x_min: 10.0,
                y_min: 20.0,
                x_max: 50.0,
                y_max: 80.0,
            });
            sink.fill(&sofel_outline::font::geom::Brush::Solid(Default::default()));
            sink.pop_clip();
            true
        });
        assert_eq!(
            ext,
            Some(GlyphExtents {
                x_bearing: 10,
                y_bearing: 80,
                width: 40,
                height: -60,
            })
        );
        assert_eq!(scratch.extents.transforms_ptr(), t_ptr);
        assert_eq!(scratch.extents.clips_ptr(), c_ptr);
        assert_eq!(scratch.extents.groups_ptr(), g_ptr);
        assert!(scratch.extents.transforms_cap() >= t_cap);
        assert!(scratch.extents.clips_cap() >= c_cap);
        assert!(scratch.extents.groups_cap() >= g_cap);
    }
}
