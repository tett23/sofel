//! The color format, the `COLR` version 0 layers, and the clip box
//! offset of every glyph, looked up once (root ADR 0401).

use alloc::vec::Vec;

use sofel_outline::Outlines;
use sofel_outline::font::geom::Painter;
use sofel_outline::font::{GlyphExtents, HbScale};

use crate::{ColorFormat, ColorTables, PaintOptions, Painted, Scratch};

/// What [`ColorTables::glyph_color_format`] and [`ColorTables::layers`]
/// find for one glyph.
#[derive(Clone, Copy, Default, Debug)]
struct Entry {
    first_layer: u16,
    num_layers: u16,
    /// The offset of the clip box, 0 for none: `COLR` starts with its header.
    clip: u32,
    format: Option<ColorFormat>,
}

const _: () = assert!(core::mem::size_of::<Entry>() == 12);

/// The color format and the `COLR` version 0 layers of every glyph of a
/// font, so that a caller that asks for many glyphs does not search the
/// tables again for each. Make it once and keep it beside the
/// [`ColorTables`] it was made from; it holds 12 bytes for each glyph
/// between the first and the last color glyph.
#[derive(Clone, Debug, Default)]
pub struct ColorIndex<'a> {
    first: u32,
    /// Whether painting `COLR` version 1 glyphs may be tried.
    v1_fits: bool,
    entries: Vec<Entry>,
    layers: &'a [[u8; 4]],
}

impl<'a> ColorIndex<'a> {
    /// Looks up every glyph of the font of `tables`. Glyph ids above
    /// 65535 have no color format in any of the tables.
    pub fn new(tables: &ColorTables<'a>) -> Self {
        let mut index = ColorIndex {
            layers: tables.colr.map_or(&[][..], |c| c.layer_records()),
            v1_fits: tables
                .colr
                .is_some_and(|c| c.version() >= 1 && c.num_base_glyph_paints() > 0 && c.v1_fits()),
            ..ColorIndex::default()
        };
        for glyph in 0..=u32::from(u16::MAX) {
            let range = tables.colr.map_or(0..0, |c| c.glyph_layer_range(glyph));
            let clip = tables
                .colr
                .filter(|c| c.version() >= 1)
                .and_then(|c| c.clip_offset(glyph))
                .and_then(|at| u32::try_from(at).ok());
            let entry = Entry {
                first_layer: u16::try_from(range.start).unwrap_or(0),
                num_layers: u16::try_from(range.len()).unwrap_or(0),
                clip: clip.unwrap_or(0),
                format: tables.glyph_color_format(glyph),
            };
            if entry.format.is_none() && entry.num_layers == 0 && entry.clip == 0 {
                continue;
            }
            if index.entries.is_empty() {
                index.first = glyph;
            }
            let at = glyph.saturating_sub(index.first);
            index
                .entries
                .resize(usize::try_from(at).unwrap_or(0), Entry::default());
            index.entries.push(entry);
        }
        index
    }

    #[inline]
    fn entry(&self, glyph: u32) -> Option<&Entry> {
        let at = glyph.checked_sub(self.first)?;
        self.entries.get(usize::try_from(at).ok()?)
    }

    /// [`ColorTables::glyph_color_format`].
    #[inline]
    pub fn format(&self, glyph: u32) -> Option<ColorFormat> {
        self.entry(glyph)?.format
    }

    /// [`ColorTables::scaled_glyph_extents`] of the `tables` this index
    /// was made from.
    pub fn scaled_glyph_extents(
        &self,
        tables: &ColorTables<'a>,
        outlines: &Outlines<'_, '_, '_>,
        glyph: u32,
        scale: &HbScale,
        scratch: &mut Scratch,
    ) -> Option<GlyphExtents> {
        if let Some(e) = tables.bitmap_extents(glyph, 0, scale) {
            return Some(e);
        }
        if let (Some(entry), Some(colr)) = (self.entry(glyph), &tables.colr) {
            let clip = usize::try_from(entry.clip).unwrap_or(0);
            if clip != 0
                && let Some(b) = colr.clip_box_at(clip)
            {
                return Some(crate::clip_extents(&b, outlines, colr, scale));
            }
            match entry.format {
                Some(ColorFormat::ColrV1) => {
                    if let Some(e) =
                        crate::painted_extents_with(tables, outlines, scale, scratch, |ps, sink| {
                            if self.v1_fits
                                && crate::v1::paint(
                                    outlines.instance(),
                                    colr,
                                    glyph,
                                    None,
                                    ps.v1,
                                    false,
                                    sink,
                                )
                            {
                                return true;
                            }
                            crate::paint::paint_colr_v0(colr, glyph, None, sink)
                        })
                    {
                        return Some(e);
                    }
                }
                Some(ColorFormat::ColrV0) => {
                    if let Some(e) =
                        crate::painted_extents_with(tables, outlines, scale, scratch, |_, sink| {
                            if self.layers.len() <= usize::from(u16::MAX) {
                                for (g, _) in self.layers(glyph) {
                                    sink.fill_glyph(g, &Default::default());
                                }
                                return true;
                            }
                            crate::paint::paint_colr_v0(colr, glyph, None, sink)
                        })
                    {
                        return Some(e);
                    }
                }
                _ => {}
            }
        }
        outlines
            .hb_extents()
            .scaled_glyph_extents(sofel_outline::font::read::GlyphId(glyph), scale)
    }

    /// [`ColorTables::paint`] of the `tables` this index was made from.
    pub fn paint<'f, 'l, 's: 'l>(
        &self,
        tables: &ColorTables<'a>,
        instance: sofel_outline::font::var::Instance<'f, 'a, 'l, 's>,
        glyph: u32,
        options: &PaintOptions<'a>,
        scratch: &mut Scratch,
        painter: &mut impl Painter,
    ) -> Painted {
        let format = self.format(glyph);
        // The strike of another size may have a glyph this one lacks.
        if tables.cbdt.is_none() && tables.sbix.is_none() && format.is_none() {
            return Painted::None;
        }
        if self.v1_fits
            && format == Some(ColorFormat::ColrV1)
            && let Some(colr) = &tables.colr
        {
            let colors = crate::palette::Colors::from_cpal(tables.cpal, options);
            let sink = &mut crate::paint::direct(painter);
            if crate::v1::paint(
                instance,
                colr,
                glyph,
                Some(&colors),
                &mut scratch.v1,
                true,
                sink,
            ) {
                return Painted::ColrV1;
            }
        }
        if format == Some(ColorFormat::ColrV0) && self.layers.len() <= usize::from(u16::MAX) {
            let colors = crate::palette::Colors::from_cpal(tables.cpal, options);
            for (g, entry) in self.layers(glyph) {
                let solid = colors.solid(entry.unwrap_or(crate::FOREGROUND), 1.0);
                painter.fill_glyph(g, &solid);
            }
            return Painted::ColrV0;
        }
        tables.paint(instance, glyph, options, scratch, painter)
    }

    /// The number of layers [`ColorIndex::layers`] gives.
    #[inline]
    pub fn layer_count(&self, glyph: u32) -> usize {
        self.entry(glyph).map_or(0, |e| usize::from(e.num_layers))
    }

    /// [`ColorTables::layers`].
    #[inline]
    pub fn layers(
        &self,
        glyph: u32,
    ) -> impl ExactSizeIterator<Item = (u32, Option<u16>)> + use<'a> {
        let records = self
            .entry(glyph)
            .and_then(|e| {
                let first = usize::from(e.first_layer);
                self.layers
                    .get(first..first.saturating_add(usize::from(e.num_layers)))
            })
            .unwrap_or_default();
        records.iter().map(|r| {
            crate::layer_entry((
                u16::from_be_bytes([r[0], r[1]]),
                u16::from_be_bytes([r[2], r[3]]),
            ))
        })
    }
}
