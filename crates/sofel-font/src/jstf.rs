//! Queries of the JSTF table (ADR 0114).
//!
//! The values of JSTF do not depend on the size or the variation
//! location, so the queries are on [`Font`]. Only version 1.0 is read;
//! for any other version, and without JSTF, [`Font::jstf`] returns
//! `None`. Scripts and languages are looked up by tag with HarfBuzz's
//! binary search, as HarfBuzz's internal `OT::JSTF` looks them up (HarfBuzz
//! 15.1.0 has no public JSTF function). A table that an offset points to
//! but that cannot be read is read as empty. HarfBuzz's sanitizer zeroes
//! such an offset when it points inside the table, and drops the whole
//! table when it points outside; sofel does not drop the table. [`JstfSide`] and [`JstfModKind`] are those of
//! `sofel_read::jstf`.

use alloc::vec::Vec;
use sofel_read::jstf::{self, JstfLangSys, JstfModKind, JstfScript, JstfSide};
use sofel_read::{GlyphId, Tag};

use crate::Font;

/// The JSTF table of a font.
#[derive(Clone, Copy, Debug)]
pub struct Jstf<'a> {
    table: jstf::Jstf<'a>,
}

/// The lookups of one JstfPriority.
#[derive(Clone, Copy, Debug)]
pub struct JstfPriority<'a> {
    priority: Option<jstf::JstfPriority<'a>>,
}

impl<'a> Font<'a> {
    /// The JSTF table, when the font has one of version 1.0 (ADR 0114).
    pub fn jstf(&self) -> Option<Jstf<'a>> {
        self.table(jstf::TAG)
            .and_then(|data| jstf::Jstf::new(data).ok())
            .map(|table| Jstf { table })
    }
}

impl<'a> Jstf<'a> {
    /// The JstfScript of `script`, when a record has the tag.
    fn script(&self, script: Tag) -> Option<JstfScript<'a>> {
        let index = self.table.find(script)?;
        self.table.script(index).ok().flatten()
    }

    /// The default JstfLangSys for `None`, or that of the language
    /// system tag.
    fn lang_sys(&self, script: Tag, language: Option<Tag>) -> Option<JstfLangSys<'a>> {
        let script = self.script(script)?;
        match language {
            None => script.default_lang_sys(),
            Some(tag) => script.lang_sys(script.find_lang_sys(tag)?),
        }
        .ok()
        .flatten()
    }

    /// The script tags of the JstfScriptRecords, in record order.
    pub fn scripts(&self) -> impl Iterator<Item = Tag> + '_ {
        (0..self.table.len()).filter_map(|i| self.table.tag(i))
    }

    /// The glyphs that extend a line of `script`, in table order; empty
    /// for an unknown script or none.
    pub fn extender_glyphs(&self, script: Tag) -> Vec<GlyphId> {
        self.script(script)
            .and_then(|s| s.extender_glyphs().ok().flatten())
            .map(|glyphs| (0..glyphs.len()).filter_map(|i| glyphs.get(i)).collect())
            .unwrap_or_default()
    }

    /// The language system tags of the JstfLangSysRecords of `script`,
    /// in record order. The default language system is not included.
    pub fn languages(&self, script: Tag) -> impl Iterator<Item = Tag> + 'a {
        let script = self.script(script);
        let count = script.map_or(0, |s| s.len());
        (0..count).filter_map(move |i| script.and_then(|s| s.lang_sys_tag(i)))
    }

    /// The number of priorities of the default JstfLangSys of `script`
    /// (`language` `None`) or of that of a language system tag; 0 for an
    /// unknown script or language system.
    pub fn priority_count(&self, script: Tag, language: Option<Tag>) -> usize {
        self.lang_sys(script, language).map_or(0, |l| l.len())
    }

    /// Priority `index` of the JstfLangSys that [`Jstf::priority_count`]
    /// counts, or `None` when `index` is not below that count.
    pub fn priority(
        &self,
        script: Tag,
        language: Option<Tag>,
        index: usize,
    ) -> Option<JstfPriority<'a>> {
        let lang_sys = self.lang_sys(script, language)?;
        (index < lang_sys.len()).then(|| JstfPriority {
            priority: lang_sys.priority(index).ok().flatten(),
        })
    }
}

impl JstfPriority<'_> {
    /// The lookup indices of the `kind` JstfModList of `side`, in table
    /// order; empty for a null offset.
    pub fn lookups(&self, side: JstfSide, kind: JstfModKind) -> Vec<u16> {
        self.priority
            .and_then(|p| p.mod_list(side, kind).ok().flatten())
            .map(|list| (0..list.len()).filter_map(|i| list.get(i)).collect())
            .unwrap_or_default()
    }

    /// The number of lookups of the JstfMax of `side`; 0 for a null
    /// offset.
    pub fn max_lookup_count(&self, side: JstfSide) -> usize {
        self.priority
            .and_then(|p| p.jstf_max(side).ok().flatten())
            .map_or(0, |max| max.len())
    }
}
