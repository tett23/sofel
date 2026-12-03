//! The `JSTF` (justification) table, version 1.0 (ADR 0114).
//!
//! The header lists [`JstfScript`]s by script tag. Each script has the
//! glyphs that extend a line ([`ExtenderGlyphs`]), a default
//! [`JstfLangSys`] and one per language system tag. A [`JstfLangSys`] is
//! a list of [`JstfPriority`] tables, in the order a justifier tries
//! them; each priority has, for shrinkage and for extension, the GSUB
//! and GPOS lookups to enable and to disable ([`JstfModList`]) and a
//! [`JstfMax`] of GPOS lookups that limit the adjustment.
//!
//! Only version 1.0 is read: [`Jstf::new`] fails for any other version,
//! as FreeType's validator does, and does not read HarfBuzz's version 1.1
//! extension for tables beyond 64 KiB.
//!
//! Methods that follow an offset return `Ok(None)` for a null offset
//! and an error when the table it points to cannot be read. The `find`
//! methods search the records with HarfBuzz's binary search, so that
//! unsorted records give what HarfBuzz finds.
//!
//! Specification: <https://learn.microsoft.com/typography/opentype/spec/jstf>

use crate::be::{self, to_u32};
use crate::layout::walk::Walker;
use crate::layout::{Lookup, counted, follow, hb_bsearch, need, record};
use crate::{Diagnostic, GlyphId, Kind, ReadError, Tag};

/// The `JSTF` tag.
pub const TAG: Tag = Tag::new(b"JSTF");
/// Version 1.0, the only version read.
pub const VERSION_1_0: u32 = 0x0001_0000;
/// The size of a JstfPriority table.
pub const PRIORITY_SIZE: usize = 20;

/// The tag of a 6-byte tag record (tag and 16-bit offset).
fn record_tag(records: &[u8], i: usize) -> Option<Tag> {
    record(records, i, 6)
        .and_then(|r| r.first_chunk::<4>())
        .map(|t| Tag(*t))
}

/// The offset of a 6-byte tag record.
fn record_offset(records: &[u8], i: usize) -> Option<u16> {
    record(records, i, 6).and_then(|r| be::u16_at(r, 4))
}

/// The table at the 16-bit offset read at `at` in `data`, relative to
/// the start of `data`.
fn follow16<'a, T>(
    data: &'a [u8],
    at: usize,
    make: impl FnOnce(&'a [u8]) -> Result<T, ReadError>,
) -> Result<Option<T>, ReadError> {
    follow(data, u32::from(be::u16_at(data, at).unwrap_or(0)), make)
}

/// The index of the record whose tag is `tag`, by HarfBuzz's search.
fn find(records: &[u8], len: usize, tag: Tag) -> Option<usize> {
    hb_bsearch(len, |i| record_tag(records, i).map(|t| tag.cmp(&t)))
}

/// A view over the `JSTF` header.
#[derive(Clone, Copy, Debug)]
pub struct Jstf<'a> {
    data: &'a [u8],
    records: &'a [u8],
}

impl<'a> Jstf<'a> {
    /// A view over the header and the JstfScriptRecords.
    ///
    /// Fails with [`ReadError::UnknownVersion`] if the version is not
    /// 1.0, and with [`ReadError::Truncated`] if the header or the
    /// records do not fit.
    pub fn new(data: &'a [u8]) -> Result<Jstf<'a>, ReadError> {
        need(data, 6)?;
        let version = be::u32_at(data, 0).unwrap_or(0);
        if version != VERSION_1_0 {
            return Err(ReadError::UnknownVersion(version));
        }
        let (_, records) = counted(data, 4, 2, 6)?;
        Ok(Jstf { data, records })
    }
    /// The bytes of the table.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
    /// The number of JstfScriptRecords.
    pub fn len(&self) -> usize {
        self.records.len() / 6
    }
    /// Whether there are no JstfScriptRecords.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
    /// The script tag of record `index`.
    pub fn tag(&self, index: usize) -> Option<Tag> {
        record_tag(self.records, index)
    }
    /// The offset of the JstfScript of record `index`.
    pub fn script_offset(&self, index: usize) -> Option<u16> {
        record_offset(self.records, index)
    }
    /// The JstfScript of record `index`; `Ok(None)` for a null offset
    /// or no such record.
    pub fn script(&self, index: usize) -> Result<Option<JstfScript<'a>>, ReadError> {
        let offset = self.script_offset(index).unwrap_or(0);
        follow(self.data, u32::from(offset), JstfScript::new)
    }
    /// The index of the record of `tag`, found by HarfBuzz's search.
    pub fn find(&self, tag: Tag) -> Option<usize> {
        find(self.records, self.len(), tag)
    }
}

/// A view over a JstfScript table.
#[derive(Clone, Copy, Debug)]
pub struct JstfScript<'a> {
    data: &'a [u8],
    records: &'a [u8],
}

impl<'a> JstfScript<'a> {
    /// A view over the header and the JstfLangSysRecords. Fails with
    /// [`ReadError::Truncated`] if they do not fit.
    pub fn new(data: &'a [u8]) -> Result<JstfScript<'a>, ReadError> {
        need(data, 6)?;
        let (_, records) = counted(data, 4, 2, 6)?;
        Ok(JstfScript { data, records })
    }
    /// The bytes from the start of the table.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
    /// `extenderGlyphOffset`; 0 for none.
    pub fn extender_glyph_offset(&self) -> u16 {
        be::u16_at(self.data, 0).unwrap_or(0)
    }
    /// The glyphs that extend a line.
    pub fn extender_glyphs(&self) -> Result<Option<ExtenderGlyphs<'a>>, ReadError> {
        follow16(self.data, 0, ExtenderGlyphs::new)
    }
    /// `defJstfLangSysOffset`; 0 for none.
    pub fn default_lang_sys_offset(&self) -> u16 {
        be::u16_at(self.data, 2).unwrap_or(0)
    }
    /// The default JstfLangSys.
    pub fn default_lang_sys(&self) -> Result<Option<JstfLangSys<'a>>, ReadError> {
        follow16(self.data, 2, JstfLangSys::new)
    }
    /// The number of JstfLangSysRecords.
    pub fn len(&self) -> usize {
        self.records.len() / 6
    }
    /// Whether there are no JstfLangSysRecords.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
    /// The language system tag of record `index`.
    pub fn lang_sys_tag(&self, index: usize) -> Option<Tag> {
        record_tag(self.records, index)
    }
    /// The offset of the JstfLangSys of record `index`.
    pub fn lang_sys_offset(&self, index: usize) -> Option<u16> {
        record_offset(self.records, index)
    }
    /// The JstfLangSys of record `index`; `Ok(None)` for a null offset
    /// or no such record.
    pub fn lang_sys(&self, index: usize) -> Result<Option<JstfLangSys<'a>>, ReadError> {
        let offset = self.lang_sys_offset(index).unwrap_or(0);
        follow(self.data, u32::from(offset), JstfLangSys::new)
    }
    /// The index of the record of `tag`, found by HarfBuzz's search.
    pub fn find_lang_sys(&self, tag: Tag) -> Option<usize> {
        find(self.records, self.len(), tag)
    }
}

/// A count and that many 16-bit values: the ExtenderGlyph table and
/// JstfModList.
fn u16_array(data: &[u8]) -> Result<&[u8], ReadError> {
    counted(data, 0, 2, 2).map(|(_, values)| values)
}

/// A view over an ExtenderGlyph table.
#[derive(Clone, Copy, Debug)]
pub struct ExtenderGlyphs<'a> {
    glyphs: &'a [u8],
}

impl<'a> ExtenderGlyphs<'a> {
    /// A view over the count and the glyph ids. Fails with
    /// [`ReadError::Truncated`] if they do not fit.
    pub fn new(data: &'a [u8]) -> Result<ExtenderGlyphs<'a>, ReadError> {
        u16_array(data).map(|glyphs| ExtenderGlyphs { glyphs })
    }
    /// The number of glyphs.
    pub fn len(&self) -> usize {
        self.glyphs.len() / 2
    }
    /// Whether there are no glyphs.
    pub fn is_empty(&self) -> bool {
        self.glyphs.is_empty()
    }
    /// Glyph `index`.
    pub fn get(&self, index: usize) -> Option<GlyphId> {
        be::u16_at(self.glyphs, index.checked_mul(2)?).map(|g| GlyphId(u32::from(g)))
    }
}

/// A view over a JstfLangSys table.
#[derive(Clone, Copy, Debug)]
pub struct JstfLangSys<'a> {
    data: &'a [u8],
    offsets: &'a [u8],
}

impl<'a> JstfLangSys<'a> {
    /// A view over the count and the JstfPriority offsets. Fails with
    /// [`ReadError::Truncated`] if they do not fit.
    pub fn new(data: &'a [u8]) -> Result<JstfLangSys<'a>, ReadError> {
        u16_array(data).map(|offsets| JstfLangSys { data, offsets })
    }
    /// The number of priorities.
    pub fn len(&self) -> usize {
        self.offsets.len() / 2
    }
    /// Whether there are no priorities.
    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }
    /// The offset of priority `index`.
    pub fn priority_offset(&self, index: usize) -> Option<u16> {
        be::u16_at(self.offsets, index.checked_mul(2)?)
    }
    /// Priority `index`; `Ok(None)` for a null offset or no such
    /// priority.
    pub fn priority(&self, index: usize) -> Result<Option<JstfPriority<'a>>, ReadError> {
        let offset = self.priority_offset(index).unwrap_or(0);
        follow(self.data, u32::from(offset), JstfPriority::new)
    }
}

/// Shrinkage (making a line shorter) or extension (making it longer).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JstfSide {
    /// The shrinkage fields.
    Shrinkage,
    /// The extension fields.
    Extension,
}

/// One of the four JstfModLists of a side of a JstfPriority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JstfModKind {
    /// The GSUB lookups to enable.
    EnableGsub,
    /// The GSUB lookups to disable.
    DisableGsub,
    /// The GPOS lookups to enable.
    EnableGpos,
    /// The GPOS lookups to disable.
    DisableGpos,
}

impl JstfModKind {
    /// The four lists in field order.
    pub const ALL: [JstfModKind; 4] = [
        JstfModKind::EnableGsub,
        JstfModKind::DisableGsub,
        JstfModKind::EnableGpos,
        JstfModKind::DisableGpos,
    ];

    /// Whether the list holds GPOS lookup indices.
    pub fn is_gpos(self) -> bool {
        matches!(self, JstfModKind::EnableGpos | JstfModKind::DisableGpos)
    }
}

/// The position of the first field of `side` in a JstfPriority.
fn side_base(side: JstfSide) -> usize {
    match side {
        JstfSide::Shrinkage => 0,
        JstfSide::Extension => 10,
    }
}

/// The position of the offset of the `kind` list of `side`.
pub fn mod_list_field(side: JstfSide, kind: JstfModKind) -> usize {
    let index = match kind {
        JstfModKind::EnableGsub => 0,
        JstfModKind::DisableGsub => 2,
        JstfModKind::EnableGpos => 4,
        JstfModKind::DisableGpos => 6,
    };
    side_base(side).saturating_add(index)
}

/// The position of the offset of the JstfMax of `side`.
pub fn jstf_max_field(side: JstfSide) -> usize {
    side_base(side).saturating_add(8)
}

/// A view over a JstfPriority table.
#[derive(Clone, Copy, Debug)]
pub struct JstfPriority<'a> {
    data: &'a [u8],
}

impl<'a> JstfPriority<'a> {
    /// A view over the 20-byte table. Fails with
    /// [`ReadError::Truncated`] if it does not fit.
    pub fn new(data: &'a [u8]) -> Result<JstfPriority<'a>, ReadError> {
        need(data, PRIORITY_SIZE)?;
        Ok(JstfPriority { data })
    }
    /// The bytes from the start of the table.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
    /// The `kind` JstfModList of `side`.
    pub fn mod_list(
        &self,
        side: JstfSide,
        kind: JstfModKind,
    ) -> Result<Option<JstfModList<'a>>, ReadError> {
        follow16(self.data, mod_list_field(side, kind), JstfModList::new)
    }
    /// The JstfMax of `side`.
    pub fn jstf_max(&self, side: JstfSide) -> Result<Option<JstfMax<'a>>, ReadError> {
        follow16(self.data, jstf_max_field(side), JstfMax::new)
    }
}

/// A view over a JstfModList table (lookup indices).
#[derive(Clone, Copy, Debug)]
pub struct JstfModList<'a> {
    indices: &'a [u8],
}

impl<'a> JstfModList<'a> {
    /// A view over the count and the lookup indices. Fails with
    /// [`ReadError::Truncated`] if they do not fit.
    pub fn new(data: &'a [u8]) -> Result<JstfModList<'a>, ReadError> {
        u16_array(data).map(|indices| JstfModList { indices })
    }
    /// The number of lookup indices.
    pub fn len(&self) -> usize {
        self.indices.len() / 2
    }
    /// Whether there are no lookup indices.
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
    /// Lookup index `index`.
    pub fn get(&self, index: usize) -> Option<u16> {
        be::u16_at(self.indices, index.checked_mul(2)?)
    }
}

/// A view over a JstfMax table (GPOS lookups).
#[derive(Clone, Copy, Debug)]
pub struct JstfMax<'a> {
    data: &'a [u8],
    offsets: &'a [u8],
}

impl<'a> JstfMax<'a> {
    /// A view over the count and the lookup offsets. Fails with
    /// [`ReadError::Truncated`] if they do not fit.
    pub fn new(data: &'a [u8]) -> Result<JstfMax<'a>, ReadError> {
        u16_array(data).map(|offsets| JstfMax { data, offsets })
    }
    /// The number of lookups.
    pub fn len(&self) -> usize {
        self.offsets.len() / 2
    }
    /// Whether there are no lookups.
    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }
    /// The offset of lookup `index`.
    pub fn lookup_offset(&self, index: usize) -> Option<u16> {
        be::u16_at(self.offsets, index.checked_mul(2)?)
    }
    /// Lookup `index`, a GPOS lookup; `Ok(None)` for a null offset or no
    /// such lookup.
    pub fn lookup(&self, index: usize) -> Result<Option<Lookup<'a>>, ReadError> {
        let offset = self.lookup_offset(index).unwrap_or(0);
        follow(self.data, u32::from(offset), Lookup::new)
    }
}

/// Checks a `JSTF` table: a version other than 1.0 and truncation of the
/// header (and nothing else then), offsets whose tables do not fit,
/// JstfScriptRecords and JstfLangSysRecords whose tags do not ascend,
/// lookup indices of the JstfModLists not below `gsub_lookups` or
/// `gpos_lookups` (the lookup counts of GSUB and GPOS, 0 without them),
/// extender glyph ids not below `num_glyphs` (when known), and
/// the lookups of JstfMax tables as GPOS lookups. Offsets are those of
/// the offset fields that point to the bad tables, or of the records.
pub fn validate(
    data: &[u8],
    gsub_lookups: usize,
    gpos_lookups: usize,
    num_glyphs: Option<u32>,
    report: &mut dyn FnMut(Diagnostic),
) {
    let jstf = match Jstf::new(data) {
        Ok(j) => j,
        Err(ReadError::UnknownVersion(found)) => {
            return report(Diagnostic::new(TAG, 0, Kind::UnknownVersion { found }));
        }
        Err(ReadError::Truncated { needed, .. }) => {
            return report(Diagnostic::new(
                TAG,
                0,
                Kind::Truncated {
                    needed: to_u32(needed),
                    available: to_u32(data.len()),
                },
            ));
        }
        Err(_) => return,
    };
    let mut w = Walker::new(TAG, data, report);
    let counts = Counts {
        gsub: gsub_lookups,
        gpos: gpos_lookups,
        glyphs: num_glyphs,
    };
    sorted(&mut w, 6, jstf.len(), |i| jstf.tag(i));
    for i in 0..jstf.len() {
        let field = 6usize.saturating_add(i.saturating_mul(6)).saturating_add(4);
        if let Some((at, script)) = w.follow(field, 0, 2, JstfScript::new) {
            validate_script(&mut w, at, &script, &counts);
        }
    }
}

/// What lookup indices and glyph ids must be below.
struct Counts {
    gsub: usize,
    gpos: usize,
    glyphs: Option<u32>,
}

/// Reports records whose tags do not ascend; `first` is the position of
/// the first 6-byte record.
fn sorted(w: &mut Walker<'_, '_>, first: usize, len: usize, tag: impl Fn(usize) -> Option<Tag>) {
    let mut previous: Option<Tag> = None;
    for i in 0..len {
        let Some(t) = tag(i) else { continue };
        if previous.is_some_and(|p| t <= p) {
            w.emit(
                first.saturating_add(i.saturating_mul(6)),
                Kind::TagsNotSorted { index: to_u32(i) },
            );
        }
        previous = Some(t);
    }
}

fn validate_script(w: &mut Walker<'_, '_>, at: usize, script: &JstfScript<'_>, counts: &Counts) {
    if let Some((eat, glyphs)) = w.follow(at, at, 2, ExtenderGlyphs::new)
        && let Some(num_glyphs) = counts.glyphs
    {
        for i in 0..glyphs.len() {
            let Some(glyph) = glyphs.get(i) else { continue };
            if glyph.0 >= num_glyphs {
                w.emit(
                    eat.saturating_add(2).saturating_add(i.saturating_mul(2)),
                    Kind::ExtenderGlyphOutOfRange {
                        glyph: glyph.0,
                        num_glyphs,
                    },
                );
            }
        }
    }
    if let Some((lat, lang_sys)) = w.follow(at.saturating_add(2), at, 2, JstfLangSys::new) {
        validate_lang_sys(w, lat, &lang_sys, counts);
    }
    let first = at.saturating_add(6);
    sorted(w, first, script.len(), |i| script.lang_sys_tag(i));
    for i in 0..script.len() {
        let field = first.saturating_add(i.saturating_mul(6)).saturating_add(4);
        if let Some((lat, lang_sys)) = w.follow(field, at, 2, JstfLangSys::new) {
            validate_lang_sys(w, lat, &lang_sys, counts);
        }
    }
}

fn validate_lang_sys(
    w: &mut Walker<'_, '_>,
    at: usize,
    lang_sys: &JstfLangSys<'_>,
    counts: &Counts,
) {
    for i in 0..lang_sys.len() {
        let field = at.saturating_add(2).saturating_add(i.saturating_mul(2));
        if let Some((pat, _)) = w.follow(field, at, 2, JstfPriority::new) {
            validate_priority(w, pat, counts);
        }
    }
}

fn validate_priority(w: &mut Walker<'_, '_>, at: usize, counts: &Counts) {
    for side in [JstfSide::Shrinkage, JstfSide::Extension] {
        for kind in JstfModKind::ALL {
            let field = at.saturating_add(mod_list_field(side, kind));
            let Some((lat, list)) = w.follow(field, at, 2, JstfModList::new) else {
                continue;
            };
            let count = if kind.is_gpos() {
                counts.gpos
            } else {
                counts.gsub
            };
            for i in 0..list.len() {
                let Some(index) = list.get(i) else { continue };
                if usize::from(index) >= count {
                    w.emit(
                        lat.saturating_add(2).saturating_add(i.saturating_mul(2)),
                        Kind::LookupIndexOutOfRange {
                            index: u32::from(index),
                            count: to_u32(count),
                        },
                    );
                }
            }
        }
        let field = at.saturating_add(jstf_max_field(side));
        let Some((mat, max)) = w.follow(field, at, 2, JstfMax::new) else {
            continue;
        };
        for i in 0..max.len() {
            let field = mat.saturating_add(2).saturating_add(i.saturating_mul(2));
            if let Some((lat, lookup)) = w.follow(field, mat, 2, Lookup::new) {
                crate::gpos::walk_lookup(w, lat, &lookup);
            }
        }
    }
}
