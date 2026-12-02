//! Character and glyph access to a bare CFF 1 face.

use sofel_read::GlyphId;
use sofel_read::cff::charstring::{self, Context, NullSink, Work};
use sofel_read::cff::ft;
use sofel_type1::type42::glyph_unicode;

use crate::{Cff, CffError};

/// A standalone CFF 1 face or a CEF face without OpenType metrics.
#[derive(Clone, Copy, Debug)]
pub struct BareCffFace<'a> {
    cff: Cff<'a>,
}

impl<'a> BareCffFace<'a> {
    /// Opens a bare face by Name INDEX or face zero in a CEF wrapper.
    pub fn new(data: &'a [u8], index: u32) -> Result<Self, CffError> {
        let data = if data.starts_with(b"OTTO") {
            let sfnt = sofel_read::sfnt::Sfnt::new(data).map_err(|_| CffError::Header)?;
            if !sofel_read::cff::is_cef(&sfnt) {
                return Err(CffError::NotCff);
            }
            if index != 0 {
                return Err(CffError::Names);
            }
            sfnt.table(sofel_read::cff::TAG)
                .ok_or(CffError::OutOfBounds)?
        } else {
            data
        };
        Ok(Self {
            cff: Cff::from_bare(data, index)?,
        })
    }

    /// Size of the public glyph index range, including gaps in a CID-keyed charset.
    pub fn num_glyphs(&self) -> u32 {
        if self.cff.is_cid_keyed() {
            self.cff
                .charset()
                .and_then(|cs| cs.sids().max())
                .map_or(1, |cid| u32::from(cid).saturating_add(1))
        } else {
            self.cff.num_glyphs()
        }
    }

    /// Glyph selected by the PostScript glyph name's Unicode value.
    pub fn nominal_glyph(&self, codepoint: u32) -> Option<GlyphId> {
        if self.cff.is_cid_keyed() {
            return None;
        }
        (1..self.num_glyphs())
            .map(GlyphId)
            .find(|&glyph| self.glyph_name(glyph).and_then(glyph_unicode) == Some(codepoint))
    }

    /// The (code point, glyph) pairs of [`BareCffFace::nominal_glyph`] in
    /// code point order, as FreeType's `FT_Get_First_Char` and
    /// `FT_Get_Next_Char` list them on the Unicode charmap; empty for a
    /// CID-keyed face.
    ///
    /// Allocates the returned list.
    pub fn unicode_mappings(&self) -> alloc::vec::Vec<(u32, GlyphId)> {
        if self.cff.is_cid_keyed() {
            return alloc::vec::Vec::new();
        }
        let mut codepoints: alloc::vec::Vec<u32> = (1..self.num_glyphs())
            .filter_map(|glyph| self.glyph_name(GlyphId(glyph)).and_then(glyph_unicode))
            .collect();
        codepoints.sort_unstable();
        codepoints.dedup();
        codepoints
            .into_iter()
            .filter_map(|codepoint| Some((codepoint, self.nominal_glyph(codepoint)?)))
            .collect()
    }

    /// Glyph selected by the CFF eight-bit Encoding.
    pub fn encoded_glyph(&self, code: u8) -> Option<GlyphId> {
        let glyph = self.cff.encoding()?.glyph(code, &self.cff.charset()?);
        (glyph != 0).then_some(GlyphId(glyph))
    }

    /// PostScript glyph name at an index.
    pub fn glyph_name(&self, glyph: GlyphId) -> Option<&'a [u8]> {
        self.cff.ft_glyph_name(glyph)
    }

    /// Unscaled horizontal advance decoded from the Type 2 charstring.
    pub fn h_advance(&self, glyph: GlyphId) -> Option<i32> {
        let glyph = self.cff.bare_charstring_index(glyph)?;
        let sub = self.cff.subfont(glyph)?;
        let data = self.cff.char_strings().ft_element(glyph.0)?;
        let (global_subrs, global_subrs_sorted) = self.cff.global_subrs();
        let top = self.cff.top_dict();
        let private = &sub.private;
        let blend = self.cff.default_blend();
        let context = Context {
            version: self.cff.version(),
            char_strings: self.cff.char_strings(),
            charset: self.cff.charset(),
            global_subrs,
            global_subrs_sorted,
            local_subrs: sub.local_subrs,
            local_subrs_sorted: self.cff.local_subrs_sorted(sub.fd),
            charstring_type: top.charstring_type,
            default_width_x: private.default_width_x,
            nominal_width_x: private.nominal_width_x,
            max_stack: top.maxstack,
            has_variations: false,
            vsindex: private.vsindex,
            blend: &blend,
            random_seed: ft::low32(private.initial_random_seed.cast_unsigned()),
            scale: 0x400,
        };
        let decoded =
            charstring::decode(data, &context, &mut Work::default(), &mut NullSink).ok()?;
        let width = i64::from(decoded.width >> 16);
        let transformed = ft::mul_fix(width, sub.matrix.m[0]);
        i32::try_from(transformed.checked_add(sub.matrix.offset.0)?).ok()
    }

    /// Parsed CFF data for outline drawing and CFF queries.
    pub fn cff(&self) -> &Cff<'a> {
        &self.cff
    }
}
