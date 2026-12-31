//! From a glyph to paint commands: HarfBuzz's `hb_ot_paint_glyph_or_fail`
//! (`src/hb-ot-font.cc`), which tries `COLR`, `SVG `, `CBDT` and `sbix`
//! in that order.

use sofel_outline::font::Font;
use sofel_outline::font::geom::{
    Brush, CompositeMode, GlyphExtents, Image, ImageFormat, Painter, Rect, Solid, Transform,
};
use sofel_outline::font::read::colr::{self, Colr};
use sofel_outline::font::read::svg::{self, Svg};

use crate::palette::{Colors, PaintOptions};
use crate::record::Recording;
use crate::{ColorTables, PaintScratch, Scratch};

/// The format [`crate::paint`] painted a glyph from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Painted {
    /// A `COLR` version 1 paint.
    ColrV1,
    /// `COLR` version 0 layers.
    ColrV0,
    /// An `SVG ` document.
    Svg,
    /// A `CBDT` PNG.
    Cbdt,
    /// An `sbix` PNG.
    Sbix,
    /// Not a color glyph: nothing was painted.
    None,
}

/// Where the commands go: a [`Painter`], and images whose data borrows
/// the font for `'a` (so that a [`Recording`] can keep them).
pub(crate) trait Sink<'a>: Painter {
    fn image_of(&mut self, image: Image<'a>) -> bool;
    fn expanded_svg(&mut self, data: alloc::vec::Vec<u8>) -> bool;
}

/// Any [`Painter`], passing font-borrowed images through `on_image`.
pub(crate) struct Direct<'p, P: ?Sized, F> {
    pub(crate) painter: &'p mut P,
    pub(crate) on_image: F,
}

fn forward_image<P: Painter + ?Sized>(painter: &mut P, image: Image<'_>) -> bool {
    painter.image(&image)
}

pub(crate) fn direct<P: Painter + ?Sized>(
    painter: &mut P,
) -> Direct<'_, P, fn(&mut P, Image<'_>) -> bool> {
    Direct {
        painter,
        on_image: forward_image::<P>,
    }
}

impl<P: Painter + ?Sized, F> Painter for Direct<'_, P, F> {
    fn push_transform(&mut self, t: Transform) {
        self.painter.push_transform(t);
    }
    fn pop_transform(&mut self) {
        self.painter.pop_transform();
    }
    fn push_clip_glyph(&mut self, glyph: u32) {
        self.painter.push_clip_glyph(glyph);
    }
    fn push_clip_rectangle(&mut self, r: Rect) {
        self.painter.push_clip_rectangle(r);
    }
    fn pop_clip(&mut self) {
        self.painter.pop_clip();
    }
    fn fill(&mut self, brush: &Brush<'_>) {
        self.painter.fill(brush);
    }
    fn fill_glyph(&mut self, glyph: u32, color: &Solid) {
        self.painter.fill_glyph(glyph, color);
    }
    fn image(&mut self, image: &Image<'_>) -> bool {
        self.painter.image(image)
    }
    fn push_group(&mut self, mode: CompositeMode) {
        self.painter.push_group(mode);
    }
    fn pop_group(&mut self, mode: CompositeMode) {
        self.painter.pop_group(mode);
    }
    fn color_glyph(&mut self, glyph: u32) -> bool {
        self.painter.color_glyph(glyph)
    }
}

impl<'a, P: Painter + ?Sized, F: FnMut(&mut P, Image<'a>) -> bool> Sink<'a> for Direct<'_, P, F> {
    fn expanded_svg(&mut self, data: alloc::vec::Vec<u8>) -> bool {
        self.painter.image(&svg_image(&data))
    }
    fn image_of(&mut self, image: Image<'a>) -> bool {
        (self.on_image)(self.painter, image)
    }
}

impl<'a> Sink<'a> for Recording<'a> {
    fn expanded_svg(&mut self, data: alloc::vec::Vec<u8>) -> bool {
        self.push_expanded_svg(data);
        true
    }
    fn image_of(&mut self, image: Image<'a>) -> bool {
        self.push_image(image);
        true
    }
}

pub(crate) fn colr<'a>(font: &Font<'a>) -> Option<Colr<'a>> {
    font.table(colr::TAG)
        .and_then(|d| Colr::new(d).ok())
        .filter(|c| c.num_base_glyphs() > 0 || c.version() != 0)
}

pub(crate) fn svg<'a>(font: &Font<'a>) -> Option<Svg<'a>> {
    font.table(svg::TAG).and_then(|d| {
        d.get(2..6)
            .is_some_and(|b| b.iter().any(|&x| x != 0))
            .then(|| Svg::new(d).ok())
            .flatten()
    })
}

/// Paint `COLR` version 0 layers from a looked-up `BaseGlyph` record.
pub(crate) fn paint_colr_v0_record<'a>(
    colr: &Colr<'a>,
    record: colr::BaseGlyph,
    colors: Option<&Colors<'a>>,
    sink: &mut impl Sink<'a>,
) {
    let layers = colr.layer_records();
    let first = usize::from(record.first_layer).min(layers.len());
    let end = first
        .saturating_add(usize::from(record.num_layers))
        .min(layers.len());
    if let Some(slice) = layers.get(first..end) {
        for r in slice {
            let g = u16::from_be_bytes([r[0], r[1]]);
            let index = u16::from_be_bytes([r[2], r[3]]);
            let solid = colors.map_or_else(Default::default, |c| c.solid(index, 1.0));
            sink.fill_glyph(u32::from(g), &solid);
        }
    }
}

/// Paint `COLR` version 0 layers of `glyph`, returning `false` if none.
pub(crate) fn paint_colr_v0<'a>(
    colr: &Colr<'a>,
    glyph: u32,
    colors: Option<&Colors<'a>>,
    sink: &mut impl Sink<'a>,
) -> bool {
    let Some(record) = colr.find_base_glyph(glyph) else {
        return false;
    };
    if u32::from(record.glyph) != glyph {
        return false;
    }
    paint_colr_v0_record(colr, record, colors, sink);
    true
}

/// `COLR`: version 1 paint first, then version 0 layers.
fn paint_colr<'a>(
    colr_table: Option<Colr<'a>>,
    instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
    glyph: u32,
    colors: Option<&Colors<'a>>,
    scratch: PaintScratch<'_>,
    spend: bool,
    sink: &mut impl Sink<'a>,
) -> Option<Painted> {
    let c = colr_table?;
    if c.version() >= 1
        && c.num_base_glyph_paints() > 0
        && scratch.colr_fits.get_or_insert(&c)
        && crate::v1::paint(instance, &c, glyph, colors, scratch.v1, spend, sink)
    {
        return Some(Painted::ColrV1);
    }
    paint_colr_v0(&c, glyph, colors, sink).then_some(Painted::ColrV0)
}

/// The document of `glyph` from a pre-parsed `SVG ` table.
pub(crate) fn svg_doc_of<'a>(svg: Option<Svg<'a>>, glyph: u32) -> Option<(usize, &'a [u8])> {
    let s = svg?;
    let i = s.find(glyph)?;
    Some((i, s.document(i)?))
}

/// The [`crate::SvgDocument`] of `glyph` from a pre-parsed `SVG ` table.
pub(crate) fn svg_document_of<'a>(
    svg: Option<Svg<'a>>,
    glyph: u32,
) -> Option<crate::SvgDocument<'a>> {
    let s = svg?;
    let i = s.find(glyph)?;
    let r = s.record(i)?;
    let data = s.document(i)?;
    Some(crate::SvgDocument {
        data,
        index: u32::try_from(i).ok()?,
        start_glyph: u32::from(r.start_glyph),
        end_glyph: u32::from(r.end_glyph),
    })
}

/// Only the `COLR` part of [`paint_any_tables`] (HarfBuzz's
/// `COLR::paint_glyph`, which `COLR::get_extents` uses). Palette colors
/// are skipped because callers only measure extents.
pub(crate) fn paint_colr_only<'a>(
    tables: &ColorTables<'a>,
    instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
    glyph: u32,
    scratch: PaintScratch<'_>,
    sink: &mut impl Sink<'a>,
) -> Option<Painted> {
    paint_colr(tables.colr, instance, glyph, None, scratch, false, sink)
}

/// The largest OT-SVG document painted, in bytes, plain or expanded:
/// HarfBuzz 15.1.0's `HB_SVG_MAX_DOCUMENT_SIZE` (ADR 0181).
pub(crate) const MAX_SVG_DOCUMENT_BYTES: usize = 16 << 20;

pub(crate) fn svg_image(data: &[u8]) -> Image<'_> {
    Image {
        format: ImageFormat::Svg { gzip: false },
        data,
        width: 0,
        height: 0,
        slant: 0.0,
        extents: None,
    }
}

pub(crate) fn paint_any_tables<'a>(
    tables: &ColorTables<'a>,
    instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
    glyph: u32,
    options: &PaintOptions<'a>,
    scratch: &mut Scratch,
    sink: &mut impl Sink<'a>,
) -> Painted {
    if tables.colr.is_some() {
        let colors = Colors::from_cpal(tables.cpal, options);
        let paint_scratch = PaintScratch {
            v1: &mut scratch.v1,
            colr_fits: &mut scratch.colr_fits,
        };
        if let Some(p) = paint_colr(
            tables.colr,
            instance,
            glyph,
            Some(&colors),
            paint_scratch,
            true,
            sink,
        ) {
            return p;
        }
    }
    if let Some((_, doc)) = svg_doc_of(tables.svg, glyph) {
        // A document larger than the limit, plain or expanded, is not
        // painted, as an expansion error (ADR 0181).
        let painted = match sofel_svg::document(doc, MAX_SVG_DOCUMENT_BYTES)
            .ok()
            .filter(|d| d.len() <= MAX_SVG_DOCUMENT_BYTES)
        {
            Some(alloc::borrow::Cow::Owned(data)) => sink.expanded_svg(data),
            Some(alloc::borrow::Cow::Borrowed(data)) => sink.image_of(svg_image(data)),
            None => false,
        };
        if painted {
            return Painted::Svg;
        }
    }
    let png = |p: sofel_bitmap::PngGlyph<'a>, extents: GlyphExtents| Image {
        format: ImageFormat::Png,
        data: p.data,
        width: p.pixel_extents.width.unsigned_abs(),
        height: p.pixel_extents.height.unsigned_abs(),
        slant: 0.0,
        extents: Some(extents),
    };
    if let Some(cbdt) = tables.cbdt {
        let scale = tables.unscaled_scale();
        if tables.sbix.is_none() {
            if let Some((p, e)) = cbdt.png_and_extents(glyph, options.ppem, tables.hb_upem, &scale)
                && sink.image_of(png(p, e))
            {
                return Painted::Cbdt;
            }
        } else if let Some(p) = cbdt.png(glyph, options.ppem)
            && let Some(e) = tables.bitmap_extents(glyph, options.ppem, &scale)
            && sink.image_of(png(p, e))
        {
            return Painted::Cbdt;
        }
    }
    if let Some(sbix) = tables.sbix {
        let scale = tables.unscaled_scale();
        if let Some((p, e)) = sbix.png_and_extents(
            glyph,
            options.ppem,
            tables.hb_upem,
            tables.num_glyphs,
            &scale,
        ) && sink.image_of(png(p, e))
        {
            return Painted::Sbix;
        }
    }
    Painted::None
}

pub(crate) fn paint_any<'a>(
    instance: sofel_outline::font::var::Instance<'_, 'a, '_, '_>,
    glyph: u32,
    options: &PaintOptions<'a>,
    scratch: &mut Scratch,
    sink: &mut impl Sink<'a>,
) -> Painted {
    let tables = ColorTables::new(instance.font());
    paint_any_tables(&tables, instance, glyph, options, scratch, sink)
}
