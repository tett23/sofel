//! The characters of a font in a table of pages, for callers that look up
//! many.

use alloc::vec;
use alloc::vec::Vec;

use sofel_read::GlyphId;
use sofel_read::be::to_usize;

use crate::{Font, MACROMAN, Remap};

/// Characters in a page.
const PAGE: usize = 256;
/// Pages of Unicode.
const PAGES: usize = 0x11_0000 / PAGE;

/// [`Font::nominal_glyph`] as a table: the caller's value (ADR 0003),
/// built once with [`Font::cmap_index`]. It takes 1 KiB for each 256
/// characters among which the font has one.
#[derive(Clone, Debug)]
pub struct CmapIndex<'a> {
    font: Font<'a>,
    /// Where the glyphs of each page start in `glyphs`.
    pages: Vec<u32>,
    /// The glyph of each character, 0 for none. The first page is empty.
    glyphs: Vec<u32>,
}

impl<'a> Font<'a> {
    /// Looks up every character that the cmap subtable can map.
    pub fn cmap_index(&self) -> CmapIndex<'a> {
        // How many more ranges start than end at each page.
        let mut changes = vec![0i64; PAGES.saturating_add(1)];
        let mut cover = |first: u32, last: u32| {
            let first = to_usize(first) / PAGE;
            let last = (to_usize(last) / PAGE).min(PAGES.saturating_sub(1));
            if first <= last {
                if let Some(change) = changes.get_mut(first) {
                    *change = change.saturating_add(1);
                }
                if let Some(change) = changes.get_mut(last.saturating_add(1)) {
                    *change = change.saturating_sub(1);
                }
            }
        };
        if let Some(subtable) = self.cmap {
            if self.remap != Remap::None {
                // The other characters that a remap looks up are here.
                cover(0, 0xFFFF);
            }
            if self.remap == Remap::MacRoman {
                // `unicode_to_macroman` looks at the low 16 bits only.
                for plane in 1..=0x10u32 {
                    for &(c, _) in &MACROMAN {
                        let c = (plane << 16) | u32::from(c);
                        cover(c, c);
                    }
                }
            }
            for (first, last) in subtable.ranges() {
                cover(first, last);
            }
        }
        let mut pages = vec![0u32; PAGES];
        let mut glyphs = vec![0u32; PAGE];
        let mut open = 0i64;
        for ((page, change), start) in pages.iter_mut().zip(changes).zip((0u32..).step_by(PAGE)) {
            open = open.saturating_add(change);
            if open <= 0 {
                continue;
            }
            let at = glyphs.len();
            glyphs.extend(
                (start..start.saturating_add(256))
                    .map(|c| self.nominal_glyph(c).map_or(0, |glyph| glyph.0)),
            );
            if glyphs.iter().skip(at).all(|&glyph| glyph == 0) {
                glyphs.truncate(at);
            } else {
                *page = u32::try_from(at).unwrap_or(0);
            }
        }
        CmapIndex {
            font: *self,
            pages,
            glyphs,
        }
    }
}

impl CmapIndex<'_> {
    /// [`Font::nominal_glyph`] of the indexed font.
    #[inline]
    pub fn nominal_glyph(&self, c: u32) -> Option<GlyphId> {
        let Some(&page) = self.pages.get(to_usize(c >> 8)) else {
            return self.font.nominal_glyph(c);
        };
        let glyph = *self.glyphs.get(to_usize(page | (c & 0xFF)))?;
        (glyph != 0).then_some(GlyphId(glyph))
    }
}
