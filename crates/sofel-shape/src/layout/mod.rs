//! The OpenType layout tables as shaping reads them (ADR 0020, データ構造):
//! `GDEF` glyph properties and mark glyph sets, the `GSUB` and `GPOS`
//! script, language system and feature lists, and an accelerator per
//! lookup with its subtables resolved through extensions and a digest
//! of the glyphs each can start at.
//!
//! Where a table, offset or subtable cannot be read, the behaviour is
//! that of HarfBuzz's `Null` objects for neutered offsets: an empty
//! table, no lookups, no subtable.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-layout.cc`,
//! `src/hb-ot-layout-common.hh`, `src/hb-ot-layout-gsubgpos.hh`
//! (`hb_ot_layout_lookup_accelerator_t`) and `src/OT/Layout/GDEF/GDEF.hh`,
//! MIT; see THIRD_PARTY_NOTICES.md.

pub(crate) mod apply;
pub(crate) mod gpos;
pub(crate) mod gsub;
pub(crate) mod map;
pub(crate) mod variations;
pub(crate) mod would;

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::feature_variations::FeatureVariations;
use sofel_font::read::gdef::{self, Gdef as GdefView, MarkGlyphSets};
use sofel_font::read::gpos::{self as gpos_view, PosSubtable};
use sofel_font::read::gsub::{self as gsub_view, SubstSubtable};
use sofel_font::read::layout::{
    ChainedSequenceContext, ClassDef, Coverage, FeatureList, LangSys, LayoutTable, LookupList,
    ScriptList, SequenceContext, lookup_flag,
};
use sofel_font::read::{GlyphId, Tag};

use crate::buffer::gprops;
use crate::digest::{Digest, DigestBlock};

/// `GSUB`.
pub(crate) const GSUB: usize = 0;
/// `GPOS`.
pub(crate) const GPOS: usize = 1;

/// `HB_OT_TAG_DEFAULT_SCRIPT`.
const DFLT: Tag = Tag(*b"DFLT");
/// `HB_OT_TAG_DEFAULT_LANGUAGE`.
const DFLT_LANG: Tag = Tag(*b"dflt");
/// `HB_OT_TAG_LATIN_SCRIPT`.
const LATN: Tag = Tag(*b"latn");

/// The `GDEF` data shaping uses (`GDEF::accelerator_t`).
#[derive(Clone, Debug)]
pub(crate) struct Gdef<'a> {
    glyph_classes: Option<ClassDef<'a>>,
    mark_attach: Option<ClassDef<'a>>,
    mark_sets: Option<MarkGlyphSets<'a>>,
    mark_set_count: usize,
    mark_set_index: Option<MarkSetIndex>,
}

/// Small mark filtering sets stored consecutively in glyph order.
/// `None` denotes a set that must use the original Coverage search.
#[derive(Clone, Debug)]
struct MarkSetIndex {
    sets: Vec<Option<(usize, usize)>>,
    glyphs: Vec<u16>,
    dense: Option<DenseMarkSets>,
}

#[derive(Clone, Debug)]
struct DenseMarkSets {
    words: Vec<u64>,
    stride: usize,
}

impl DenseMarkSets {
    const MAX_WORDS: usize = 32_768;

    fn from_sparse(sets: &[Option<(usize, usize)>], glyphs: &[u16]) -> Option<Self> {
        let max = usize::from(glyphs.iter().copied().max()?);
        let stride = (max >> 6).wrapping_add(1);
        let words = sets.len().checked_mul(stride)?;
        if words > Self::MAX_WORDS {
            return None;
        }
        let mut words = alloc::vec![0; words];
        for (set, &(start, end)) in sets
            .iter()
            .enumerate()
            .filter_map(|(i, range)| range.as_ref().map(|range| (i, range)))
        {
            for &glyph in glyphs.get(start..end)? {
                let glyph = usize::from(glyph);
                let word = set.wrapping_mul(stride).wrapping_add(glyph >> 6);
                *words.get_mut(word)? |= 1u64 << (glyph & 63);
            }
        }
        Some(Self { words, stride })
    }

    fn covers(&self, set: usize, glyph: u16) -> bool {
        let glyph = usize::from(glyph);
        let word = glyph >> 6;
        word < self.stride
            && self
                .words
                .get(set.wrapping_mul(self.stride).wrapping_add(word))
                .is_some_and(|bits| bits & (1u64 << (glyph & 63)) != 0)
    }
}

impl MarkSetIndex {
    fn new(mark_sets: MarkGlyphSets<'_>) -> Self {
        let mut index = Self {
            sets: Vec::with_capacity(mark_sets.len()),
            glyphs: Vec::new(),
            dense: None,
        };
        for set in 0..mark_sets.len() {
            let start = index.glyphs.len();
            let mut valid = false;
            if let Ok(Some(coverage)) = mark_sets.coverage(set) {
                valid = true;
                let mut previous_end = None;
                for record in 0..coverage.num_records() {
                    let pair = match coverage.format() {
                        1 | 3 => coverage.glyph(record).map(|g| (g.0, g.0)),
                        2 | 4 => coverage
                            .range(record)
                            .map(|(first, last, _)| (first.0, last.0)),
                        _ => None,
                    };
                    let Some((first, last)) = pair else {
                        valid = false;
                        break;
                    };
                    let Some(size) = last.checked_sub(first).and_then(|n| n.checked_add(1)) else {
                        valid = false;
                        break;
                    };
                    let (Ok(size), Ok(first16), Ok(last16)) = (
                        usize::try_from(size),
                        u16::try_from(first),
                        u16::try_from(last),
                    ) else {
                        valid = false;
                        break;
                    };
                    if previous_end.is_some_and(|end| first <= end)
                        || size > 1024usize.saturating_sub(index.glyphs.len().saturating_sub(start))
                        || size > 65_536usize.saturating_sub(index.glyphs.len())
                    {
                        valid = false;
                        break;
                    }
                    index.glyphs.extend(first16..=last16);
                    previous_end = Some(last);
                }
            }
            if valid {
                index.sets.push(Some((start, index.glyphs.len())));
            } else {
                index.glyphs.truncate(start);
                index.sets.push(None);
            }
        }
        index.dense = DenseMarkSets::from_sparse(&index.sets, &index.glyphs);
        index
    }

    fn covers(&self, set: usize, glyph: u32) -> Option<bool> {
        let (start, end) = self.sets.get(set).copied().flatten()?;
        Some(u16::try_from(glyph).is_ok_and(|g| {
            match &self.dense {
                Some(dense) => dense.covers(set, g),
                None => self
                    .glyphs
                    .get(start..end)
                    .is_some_and(|slice| slice.binary_search(&g).is_ok()),
            }
        }))
    }
}

impl<'a> Gdef<'a> {
    fn empty() -> Gdef<'a> {
        Gdef {
            glyph_classes: None,
            mark_attach: None,
            mark_sets: None,
            mark_set_count: 0,
            mark_set_index: None,
        }
    }

    fn new(font: &Font<'a>) -> Gdef<'a> {
        let len = |t: &[u8; 4]| font.table(Tag(*t)).map_or(0, <[u8]>::len);
        let Some(data) = font.shaping_table(gdef::TAG) else {
            return Gdef::empty();
        };
        if gdef::is_blocklisted(data.len(), len(b"GSUB"), len(b"GPOS")) {
            return Gdef::empty();
        }
        let Ok(g) = GdefView::new(data) else {
            return Gdef::empty();
        };
        let mark_sets = g.mark_glyph_sets().ok().flatten();
        Gdef {
            glyph_classes: g.glyph_class_def().ok().flatten(),
            mark_attach: g.mark_attach_class_def().ok().flatten(),
            mark_set_count: mark_sets.map_or(0, |m| m.len()),
            mark_sets,
            mark_set_index: None,
        }
    }

    pub(crate) fn prepare_mark_index(&mut self) {
        self.mark_set_index = self.mark_sets.map(MarkSetIndex::new);
    }

    /// `hb_ot_layout_has_glyph_classes`.
    pub(crate) fn has_glyph_classes(&self) -> bool {
        self.glyph_classes.is_some()
    }

    /// `GDEF::get_glyph_props`: the class bits, and for marks the mark
    /// attachment class in the high byte.
    pub(crate) fn glyph_props(&self, glyph: u32) -> u16 {
        let class = self.glyph_classes.map_or(0, |c| c.get(GlyphId(glyph)));
        match class {
            1 => gprops::BASE_GLYPH,
            2 => gprops::LIGATURE,
            3 => {
                let attach = self.mark_attach.map_or(0, |c| c.get(GlyphId(glyph)));
                let low = u16::try_from(attach & 0xFF).unwrap_or(0);
                gprops::MARK | (low << 8)
            }
            _ => 0,
        }
    }

    /// The dense membership data for one validated, representable set.
    pub(crate) fn mark_set_bitmap(&self, set: u32) -> Option<&[u64]> {
        let set = usize::try_from(set).ok()?;
        let index = self.mark_set_index.as_ref()?;
        index.sets.get(set)?.as_ref()?;
        let dense = index.dense.as_ref()?;
        let start = set.checked_mul(dense.stride)?;
        dense.words.get(start..start.checked_add(dense.stride)?)
    }

    /// `mark_set_covers`.
    pub(crate) fn mark_set_covers(&self, set: u32, glyph: u32) -> bool {
        let Ok(set) = u16::try_from(set) else {
            return false;
        };
        self.mark_set_index
            .as_ref()
            .and_then(|index| index.covers(usize::from(set), glyph))
            .unwrap_or_else(|| {
                self.mark_sets
                    .is_some_and(|m| m.covers(set, GlyphId(glyph)))
            })
    }

    /// `sanitize_lookup_props`: drops a mark filtering set that does not
    /// exist.
    pub(crate) fn sanitize_lookup_props(&self, props: u32) -> u32 {
        let flag = u32::from(lookup_flag::USE_MARK_FILTERING_SET);
        if props & flag != 0
            && usize::try_from(props >> 16).unwrap_or(usize::MAX) >= self.mark_set_count
        {
            props & !flag
        } else {
            props
        }
    }
}

/// A subtable with the digest of the glyphs it may start at.
#[derive(Clone, Debug)]
pub(crate) struct Sub<S> {
    pub(crate) table: S,
    pub(crate) digest: Digest,
}

/// A lookup's accelerator (`hb_ot_layout_lookup_accelerator_t`).
#[derive(Clone, Debug)]
pub(crate) struct LookupAccel<S> {
    /// `get_props`: the lookup flag and the mark filtering set in the
    /// high 16 bits.
    pub(crate) props: u32,
    /// Whether it is a reverse chaining single substitution lookup.
    pub(crate) reverse: bool,
    pub(crate) subtables: Vec<Sub<S>>,
    pub(crate) digest: Digest,
    candidates: Option<SubtableCandidates>,
}

const SUBTABLE_CANDIDATE_BUDGET: usize = 192 * 1024;

#[derive(Clone, Debug)]
struct SubtableCandidates(Box<[DigestBlock]>);

impl SubtableCandidates {
    fn new<S>(subtables: &[Sub<S>], budget: &mut usize) -> Option<Self> {
        if subtables.len() < 24 {
            return None;
        }
        let bytes = subtables
            .len()
            .div_ceil(DigestBlock::LEN)
            .checked_mul(core::mem::size_of::<DigestBlock>())?;
        *budget = budget.checked_sub(bytes)?;
        Some(Self(
            subtables
                .chunks(DigestBlock::LEN)
                .map(|chunk| DigestBlock::new(chunk.iter().map(|subtable| subtable.digest)))
                .collect(),
        ))
    }

    /// A failed application returns the current glyph. If it changed, the
    /// remaining candidates must be selected using the new glyph.
    #[inline(never)]
    fn apply<S>(
        &self,
        subtables: &[Sub<S>],
        glyph: u32,
        mut apply: impl FnMut(&S) -> Option<u32>,
    ) -> bool {
        for (block_index, block) in self.0.iter().enumerate() {
            let mut candidates = block.candidates(glyph);
            while candidates != 0 {
                let bit = usize::try_from(candidates.trailing_zeros()).unwrap_or_default();
                let index = block_index.wrapping_mul(DigestBlock::LEN).wrapping_add(bit);
                let Some(subtable) = subtables.get(index) else {
                    break;
                };
                let Some(mut current) = apply(&subtable.table) else {
                    return true;
                };
                if current != glyph {
                    return subtables
                        .iter()
                        .skip(index.wrapping_add(1))
                        .any(|subtable| {
                            if !subtable.digest.may_have(current) {
                                return false;
                            }
                            let Some(next) = apply(&subtable.table) else {
                                return true;
                            };
                            current = next;
                            false
                        });
                }
                candidates &= candidates.wrapping_sub(1);
            }
        }
        false
    }
}

/// Adds the glyphs of a coverage to a digest (`collect_coverage`).
pub(crate) fn add_coverage(d: &mut Digest, c: &Coverage<'_>) {
    d.add_ranges(c.ranges().map(|(first, last)| (first.0, last.0)));
}

fn context_coverage<'a>(c: &SequenceContext<'a>) -> Coverage<'a> {
    match c {
        SequenceContext::Glyphs { coverage, .. } | SequenceContext::Classes { coverage, .. } => {
            *coverage
        }
        SequenceContext::Coverages { coverages, .. } => {
            coverages.get(0).ok().flatten().unwrap_or(Coverage::empty())
        }
    }
}

fn chain_coverage<'a>(c: &ChainedSequenceContext<'a>) -> Coverage<'a> {
    match c {
        ChainedSequenceContext::Glyphs { coverage, .. }
        | ChainedSequenceContext::Classes { coverage, .. } => *coverage,
        ChainedSequenceContext::Coverages { input, .. } => {
            input.get(0).ok().flatten().unwrap_or(Coverage::empty())
        }
    }
}

/// The coverage of a `GSUB` subtable's first glyph (`get_coverage`).
pub(crate) fn subst_coverage<'a>(s: &SubstSubtable<'a>) -> Coverage<'a> {
    match s {
        SubstSubtable::SingleDelta { coverage, .. }
        | SubstSubtable::SingleList { coverage, .. }
        | SubstSubtable::Multiple { coverage, .. }
        | SubstSubtable::Alternate { coverage, .. }
        | SubstSubtable::Ligature { coverage, .. }
        | SubstSubtable::ReverseChainSingle { coverage, .. } => *coverage,
        SubstSubtable::Context(c) => context_coverage(c),
        SubstSubtable::ChainContext(c) => chain_coverage(c),
    }
}

/// The coverage of a `GPOS` subtable's first glyph (`get_coverage`).
pub(crate) fn pos_coverage<'a>(s: &PosSubtable<'a>) -> Coverage<'a> {
    match s {
        PosSubtable::Single { coverage, .. }
        | PosSubtable::SingleArray { coverage, .. }
        | PosSubtable::PairGlyphs { coverage, .. }
        | PosSubtable::PairClasses { coverage, .. }
        | PosSubtable::Cursive { coverage, .. } => *coverage,
        PosSubtable::MarkBase { mark_coverage, .. }
        | PosSubtable::MarkLig { mark_coverage, .. } => *mark_coverage,
        PosSubtable::MarkMark { mark1_coverage, .. } => *mark1_coverage,
        PosSubtable::Context(c) => context_coverage(c),
        PosSubtable::ChainContext(c) => chain_coverage(c),
    }
}

/// A `GSUB` or `GPOS` table: its lists for planning and its lookups'
/// accelerators.
#[derive(Clone, Debug)]
pub(crate) struct Table<'a, S> {
    /// `has_data`: the table is there.
    pub(crate) has_data: bool,
    scripts: Option<ScriptList<'a>>,
    features: Option<FeatureList<'a>>,
    pub(crate) variations: Option<FeatureVariations<'a>>,
    lookup_count: usize,
    pub(crate) lookups: Vec<LookupAccel<S>>,
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl<'a, S> Table<'a, S> {
    fn empty() -> Table<'a, S> {
        Table {
            has_data: false,
            scripts: None,
            features: None,
            variations: None,
            lookup_count: 0,
            lookups: Vec::new(),
        }
    }

    fn new(
        data: Option<&'a [u8]>,
        extension: u16,
        subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<S>,
        coverage: impl Fn(&S) -> Coverage<'a>,
        reverse_type: Option<u16>,
    ) -> Table<'a, S> {
        let Some(t) = data.and_then(|d| LayoutTable::new(d).ok()) else {
            return Table::empty();
        };
        let list: Option<LookupList<'a>> = t.lookup_list().ok().flatten();
        let lookup_count = list.map_or(0, |l| l.len());
        let mut candidate_budget = SUBTABLE_CANDIDATE_BUDGET;
        let lookups = (0..lookup_count)
            .map(|i| {
                let lookup = list.and_then(|l| l.lookup(i).ok().flatten());
                let Some(lookup) = lookup.filter(|l| l.extension_types_agree(extension)) else {
                    return LookupAccel {
                        props: 0,
                        reverse: false,
                        subtables: Vec::new(),
                        digest: Digest::default(),
                        candidates: None,
                    };
                };
                let flag = u32::from(lookup.flag());
                let props = match lookup.mark_filtering_set() {
                    Some(set) => flag.wrapping_add(u32::from(set) << 16),
                    None => flag,
                };
                let subtables: Vec<Sub<S>> = (0..lookup.num_subtables())
                    .filter_map(|k| subtable(&lookup, k))
                    .map(|table| {
                        let mut digest = Digest::default();
                        add_coverage(&mut digest, &coverage(&table));
                        Sub { table, digest }
                    })
                    .collect();
                let mut digest = Digest::default();
                for s in &subtables {
                    digest.union(&s.digest);
                }
                let candidates = SubtableCandidates::new(&subtables, &mut candidate_budget);
                LookupAccel {
                    props,
                    reverse: reverse_type.is_some_and(|r| lookup.effective_type(extension) == r),
                    subtables,
                    digest,
                    candidates,
                }
            })
            .collect();
        Table {
            has_data: true,
            scripts: t.script_list().ok().flatten(),
            features: t.feature_list().ok().flatten(),
            variations: t.feature_variations().ok().flatten(),
            lookup_count,
            lookups,
        }
    }

    /// `get_lookup_count`.
    pub(crate) fn lookup_count(&self) -> usize {
        self.lookup_count
    }

    /// `find_script_index`.
    fn find_script(&self, tag: Tag) -> Option<usize> {
        self.scripts.and_then(|s| s.find(tag))
    }

    /// `hb_ot_layout_table_select_script`: whether one of `tags` was
    /// found, the script index and the chosen tag.
    pub(crate) fn select_script(&self, tags: &[Tag]) -> (bool, Option<usize>, Option<Tag>) {
        if let Some((i, t)) = tags
            .iter()
            .find_map(|&t| self.find_script(t).map(|i| (i, t)))
        {
            return (true, Some(i), Some(t));
        }
        for t in [DFLT, DFLT_LANG, LATN] {
            if let Some(i) = self.find_script(t) {
                return (false, Some(i), Some(t));
            }
        }
        (false, None, None)
    }

    /// `hb_ot_layout_script_select_language`: the language system
    /// index; `None` for the default one.
    pub(crate) fn select_language(&self, script: Option<usize>, tags: &[Tag]) -> Option<usize> {
        let s = script.and_then(|i| self.scripts.and_then(|l| l.script(i).ok().flatten()))?;
        tags.iter()
            .chain(core::iter::once(&DFLT_LANG))
            .find_map(|&t| s.find_lang_sys(t))
    }

    /// `get_script (script).get_lang_sys (language)`.
    fn lang_sys(&self, script: Option<usize>, language: Option<usize>) -> Option<LangSys<'a>> {
        let s = script.and_then(|i| self.scripts.and_then(|l| l.script(i).ok().flatten()))?;
        match language {
            Some(i) => s.lang_sys(i).ok().flatten(),
            None => s.default_lang_sys().ok().flatten(),
        }
    }

    /// The tag of feature `index`; `None` for `HB_TAG_NONE`.
    pub(crate) fn feature_tag(&self, index: u16) -> Option<Tag> {
        self.features.and_then(|f| f.tag(usize::from(index)))
    }

    /// `hb_ot_layout_language_get_required_feature`.
    pub(crate) fn required_feature(
        &self,
        script: Option<usize>,
        language: Option<usize>,
    ) -> Option<u16> {
        self.lang_sys(script, language)
            .map(|l| l.required_feature_index())
            .filter(|&i| i != 0xFFFF)
    }

    /// `hb_ot_layout_collect_features_map`: feature tag to index, the
    /// first entry of a tag winning.
    pub(crate) fn features_map(
        &self,
        script: Option<usize>,
        language: Option<usize>,
    ) -> BTreeMap<Tag, u16> {
        let mut map = BTreeMap::new();
        if let Some(l) = self.lang_sys(script, language) {
            for i in (0..l.num_features()).rev() {
                let Some(index) = l.feature_index(i) else {
                    break;
                };
                let tag = self.feature_tag(index).unwrap_or(Tag([0; 4]));
                map.insert(tag, index);
            }
        }
        map
    }

    /// `hb_ot_layout_language_find_feature`.
    pub(crate) fn language_find_feature(
        &self,
        script: Option<usize>,
        language: Option<usize>,
        tag: Tag,
    ) -> Option<u16> {
        let l = self.lang_sys(script, language)?;
        (0..l.num_features())
            .filter_map(|i| l.feature_index(i))
            .find(|&f| self.feature_tag(f) == Some(tag))
    }

    /// `hb_ot_layout_table_find_feature`.
    pub(crate) fn find_feature(&self, tag: Tag) -> Option<u16> {
        let f = self.features?;
        (0..f.len())
            .find(|&i| f.tag(i) == Some(tag))
            .and_then(|i| u16::try_from(i).ok())
    }

    /// The lookup indices of feature `index` (none for an index past the
    /// list or a feature that cannot be read).
    pub(crate) fn feature_lookups(&self, index: u16, variation_index: Option<u32>) -> Vec<u16> {
        let replacement = self.variations.and_then(|variations| {
            variation_index
                .and_then(|selected| variations::substituted_feature(variations, selected, index))
        });
        let Some(f) = replacement.or_else(|| {
            self.features
                .and_then(|l| l.feature(usize::from(index)).ok().flatten())
        }) else {
            return Vec::new();
        };
        (0..f.num_lookups())
            .filter_map(|i| f.lookup_index(i))
            .collect()
    }

    /// The accelerator of lookup `index`.
    pub(crate) fn lookup(&self, index: usize) -> Option<&LookupAccel<S>> {
        self.lookups.get(index)
    }
}

/// The layout tables of a font.
#[derive(Clone, Debug)]
pub(crate) struct Layout<'a> {
    pub(crate) gdef: Gdef<'a>,
    pub(crate) gsub: Table<'a, SubstSubtable<'a>>,
    pub(crate) gpos: Table<'a, PosSubtable<'a>>,
}

impl<'a> Layout<'a> {
    pub(crate) fn new(font: &Font<'a>) -> Layout<'a> {
        Layout {
            gdef: Gdef::new(font),
            gsub: Table::new(
                font.shaping_table(gsub_view::TAG),
                gsub_view::EXTENSION,
                |l, i| gsub_view::subtable(l, i).ok(),
                subst_coverage,
                Some(gsub_view::REVERSE_CHAIN_SINGLE),
            ),
            gpos: Table::new(
                font.shaping_table(gpos_view::TAG),
                gpos_view::EXTENSION,
                |l, i| gpos_view::subtable(l, i).ok(),
                pos_coverage,
                None,
            ),
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::panic
)]
mod adr0122_tests {
    extern crate std;

    use super::{Gdef, MarkGlyphSets};
    use alloc::vec;
    use alloc::vec::Vec;
    use sofel_font::read::GlyphId;

    fn u16be(v: u16) -> [u8; 2] {
        v.to_be_bytes()
    }
    fn u24be(v: u32) -> [u8; 3] {
        [(v >> 16) as u8, (v >> 8) as u8, v as u8]
    }

    fn glyphs(ids: &[u32], wide: bool) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(u16be(if wide { 3 } else { 1 }));
        if wide {
            b.extend(u24be(ids.len() as u32));
        } else {
            b.extend(u16be(ids.len() as u16));
        }
        for &id in ids {
            if wide {
                b.extend(u24be(id));
            } else {
                b.extend(u16be(id as u16));
            }
        }
        b
    }

    fn ranges(items: &[(u32, u32)], wide: bool) -> Vec<u8> {
        let mut b = Vec::new();
        b.extend(u16be(if wide { 4 } else { 2 }));
        if wide {
            b.extend(u24be(items.len() as u32));
        } else {
            b.extend(u16be(items.len() as u16));
        }
        let mut start_index = 0;
        for &(first, last) in items {
            if wide {
                b.extend(u24be(first));
                b.extend(u24be(last));
                b.extend(u24be(start_index));
            } else {
                b.extend(u16be(first as u16));
                b.extend(u16be(last as u16));
                b.extend(u16be(start_index as u16));
            }
            start_index += last.saturating_sub(first).saturating_add(1);
        }
        b
    }

    fn sets(items: &[Option<Vec<u8>>]) -> Vec<u8> {
        let mut b = Vec::from([0, 1]);
        b.extend(u16be(items.len() as u16));
        let mut data: Vec<u8> = Vec::new();
        for item in items {
            if let Some(coverage) = item {
                b.extend(((4 + 4 * items.len() + data.len()) as u32).to_be_bytes());
                data.extend(coverage);
            } else {
                b.extend(0u32.to_be_bytes());
            }
        }
        b.extend(data);
        b
    }

    fn indexed(data: &[u8]) -> Gdef<'_> {
        let mut g = Gdef::empty();
        let marks = MarkGlyphSets::new(data).unwrap();
        g.mark_set_count = marks.len();
        g.mark_sets = Some(marks);
        g.prepare_mark_index();
        g
    }

    fn check(g: &Gdef<'_>, glyphs: &[u32]) {
        let marks = g.mark_sets.unwrap();
        for set in 0..marks.len() + 1 {
            for &glyph in glyphs {
                assert_eq!(
                    g.mark_set_covers(set as u32, glyph),
                    marks.covers(set as u16, GlyphId(glyph)),
                    "set {set} glyph {glyph}"
                );
            }
        }
    }

    #[test]
    fn adr0122_i1_i2_empty_one_and_per_set_boundary() {
        let all = [
            Some(glyphs(&[], false)),
            Some(glyphs(&[9], false)),
            Some(glyphs(&(0..1024).collect::<Vec<_>>(), false)),
            Some(glyphs(&(0..1025).collect::<Vec<_>>(), false)),
        ];
        let data = sets(&all);
        let g = indexed(&data);
        assert!(g.mark_set_index.as_ref().unwrap().sets[0].is_some());
        assert!(g.mark_set_index.as_ref().unwrap().sets[1].is_some());
        assert!(g.mark_set_index.as_ref().unwrap().sets[2].is_some());
        assert!(g.mark_set_index.as_ref().unwrap().sets[3].is_none());
        assert_eq!(g.mark_set_index.as_ref().unwrap().glyphs.len(), 1025);
        check(&g, &[0, 1, 9, 1023, 1024, 1025, u32::MAX]);
    }

    #[test]
    fn adr0122_i1_i2_total_boundary_and_missing_sets() {
        let mut items = vec![Some(ranges(&[(0, 1023)], false)); 64];
        items.push(Some(glyphs(&[1024], false)));
        items.push(None);
        let data = sets(&items);
        let g = indexed(&data);
        assert_eq!(g.mark_set_index.as_ref().unwrap().glyphs.len(), 65_536);
        assert!(g.mark_set_index.as_ref().unwrap().sets[64].is_none());
        assert!(g.mark_set_index.as_ref().unwrap().sets[65].is_none());
        check(&g, &[0, 1023, 1024, 65535]);
    }

    #[test]
    fn adr0122_i1_unsupported_unsorted_duplicate_and_wide_coverage() {
        let items = [
            Some(vec![0, 9, 0, 0]),
            Some(glyphs(&[3, 2], false)),
            Some(glyphs(&[2, 2], false)),
            Some(ranges(&[(4, 3)], false)),
            Some(ranges(&[(1, 3), (3, 4)], false)),
            Some(glyphs(&[4, 65535], true)),
            Some(glyphs(&[4, 65536], true)),
            Some(ranges(&[(5, 6)], true)),
            Some(ranges(&[(65535, 65536)], true)),
            Some(vec![0, 1, 0, 2, 0, 1]),
        ];
        let data = sets(&items);
        let g = indexed(&data);
        let index = g.mark_set_index.as_ref().unwrap();
        for (set, item) in index.sets.iter().take(5).enumerate() {
            assert!(item.is_none(), "{set}");
        }
        assert!(index.sets[5].is_some());
        assert!(index.sets[6].is_none());
        assert!(index.sets[7].is_some());
        assert!(index.sets[8].is_none());
        assert!(index.sets[9].is_none());
        check(&g, &[0, 2, 3, 4, 5, 6, 65535, 65536, u32::MAX]);
        assert!(!g.mark_set_covers(u32::MAX, 4));
    }

    #[test]
    fn adr0122_i2_same_set_number_is_face_local() {
        let data_a = sets(&[Some(glyphs(&[1], false))]);
        let data_b = sets(&[Some(glyphs(&[2], false))]);
        let a = indexed(&data_a);
        let b = indexed(&data_b);
        assert!(a.mark_set_covers(0, 1));
        assert!(!b.mark_set_covers(0, 1));
        assert!(!a.mark_set_covers(0, 2));
        assert!(b.mark_set_covers(0, 2));
    }

    #[test]
    fn adr0122_i1_i2_duployan_all_marks_match_original() {
        let path = std::env::var_os("SOFEL_TESTDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata")
            })
            .join("harfbuzz/perf/fonts/NotoSansDuployan-Regular.otf");
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    && std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none() =>
            {
                std::eprintln!("{}: no test data; skipped", path.display());
                return;
            }
            Err(error) => panic!("{}: {error}", path.display()),
        };
        let font = sofel_font::Font::new(&bytes, 0).unwrap();
        let mut g = Gdef::new(&font);
        g.prepare_mark_index();
        let marks = g.mark_sets.unwrap();
        let index = g.mark_set_index.as_ref().unwrap();
        assert_eq!(marks.len(), 123);
        assert_eq!(index.sets.iter().filter(|set| set.is_some()).count(), 123);
        assert_eq!(index.glyphs.len(), 3847);
        for set in 0..marks.len() {
            for glyph in 0..font.num_glyphs() {
                assert_eq!(
                    g.mark_set_covers(set as u32, glyph),
                    marks.covers(set as u16, GlyphId(glyph))
                );
            }
        }
        std::println!(
            "ADR 0122: sets={} indexed={} glyphs={} capacity_bytes={}",
            marks.len(),
            index.sets.iter().filter(|set| set.is_some()).count(),
            index.glyphs.len(),
            index.sets.capacity() * core::mem::size_of::<Option<(usize, usize)>>()
                + index.glyphs.capacity() * core::mem::size_of::<u16>()
        );
    }
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
mod adr0140_tests {
    use super::*;

    fn subtable(id: usize, digest: Digest) -> Sub<usize> {
        Sub { table: id, digest }
    }

    fn digest(glyph: u32) -> Digest {
        let mut digest = Digest::default();
        digest.add(glyph);
        digest
    }

    #[test]
    fn adr0140_i1_candidates_match_digest_across_blocks() {
        let subtables: Vec<_> = (0..130)
            .map(|id| {
                let digest = match id % 3 {
                    0 => Digest::default(),
                    1 => Digest::full(),
                    _ => digest(id as u32 * 63),
                };
                subtable(id, digest)
            })
            .collect();
        let mut budget = SUBTABLE_CANDIDATE_BUDGET;
        let candidates = SubtableCandidates::new(&subtables, &mut budget).unwrap();
        for glyph in (0..=65535).chain([65536, 0x10ffff, u32::MAX]) {
            let expected: Vec<_> = subtables
                .iter()
                .filter(|subtable| subtable.digest.may_have(glyph))
                .map(|subtable| subtable.table)
                .collect();
            let mut actual = Vec::new();
            assert!(!candidates.apply(&subtables, glyph, |id| {
                actual.push(*id);
                Some(glyph)
            }));
            assert_eq!(actual, expected, "glyph {glyph}");
        }
    }

    #[test]
    fn adr0140_i2_rescans_only_the_suffix_when_a_failed_subtable_changes_the_glyph() {
        let mut subtables: Vec<_> = (0..130).map(|id| subtable(id, Digest::default())).collect();
        for (id, glyph) in [(3, 4), (63, 4), (64, 17), (100, 4), (127, 17), (128, 17)] {
            subtables[id].digest = digest(glyph);
        }
        let mut budget = SUBTABLE_CANDIDATE_BUDGET;
        let candidates = SubtableCandidates::new(&subtables, &mut budget).unwrap();
        let mut called = Vec::new();
        assert!(candidates.apply(&subtables, 4, |id| {
            called.push(*id);
            match id {
                3 => Some(4),
                63 | 64 => Some(17),
                127 => None,
                _ => panic!("unexpected subtable {id}"),
            }
        }));
        assert_eq!(called, [3, 63, 64, 127]);
    }

    #[test]
    fn adr0140_i3_budget_is_shared_and_only_charged_for_an_index() {
        let subtables: Vec<_> = (0..65).map(|id| subtable(id, Digest::full())).collect();
        let mut budget = SUBTABLE_CANDIDATE_BUDGET;
        assert!(SubtableCandidates::new(&subtables[..23], &mut budget).is_none());
        assert_eq!(budget, 192 * 1024);
        for _ in 0..63 {
            assert!(SubtableCandidates::new(&subtables, &mut budget).is_some());
        }
        assert_eq!(budget, 3072);
        assert!(SubtableCandidates::new(&subtables, &mut budget).is_some());
        assert_eq!(budget, 0);
        assert!(SubtableCandidates::new(&subtables, &mut budget).is_none());
    }
}
