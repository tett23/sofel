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

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::feature_variations::FeatureVariations;
use sofel_font::read::gdef::{self, Gdef as GdefView, MarkGlyphSets};
use sofel_font::read::gpos::{self as gpos_view, PosSubtable};
use sofel_font::read::gsub::{self as gsub_view, SubstSubtable};
use sofel_font::read::layout::{
    ChainRule, ChainRuleSets, ChainedSequenceContext, ClassDef, Coverage, FeatureList, LangSys,
    LayoutTable, LookupList, ScriptList, SequenceContext, lookup_flag,
};
use sofel_font::read::{GlyphId, Tag};

use crate::buffer::gprops;
use crate::digest::Digest;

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
}

impl<'a> Gdef<'a> {
    fn empty() -> Gdef<'a> {
        Gdef {
            glyph_classes: None,
            mark_attach: None,
            mark_sets: None,
            mark_set_count: 0,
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
        }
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

    /// `mark_set_covers`.
    pub(crate) fn mark_set_covers(&self, set: u32, glyph: u32) -> bool {
        let Ok(set) = u16::try_from(set) else {
            return false;
        };
        self.mark_sets
            .is_some_and(|m| m.covers(set, GlyphId(glyph)))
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
        let lookups = (0..lookup_count)
            .map(|i| {
                let lookup = list.and_then(|l| l.lookup(i).ok().flatten());
                let Some(lookup) = lookup.filter(|l| l.extension_types_agree(extension)) else {
                    return LookupAccel {
                        props: 0,
                        reverse: false,
                        subtables: Vec::new(),
                        digest: Digest::default(),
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
                LookupAccel {
                    props,
                    reverse: reverse_type.is_some_and(|r| lookup.effective_type(extension) == r),
                    subtables,
                    digest,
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

/// Borrowed, readable chained rules selected by the plan's final lookup map.
/// The key uses the accelerator's subtable position (after unreadable entries
/// have been omitted), which is also the position used during application.
type PreparedKey = (usize, usize, usize, usize);
type PreparedRange = (usize, usize, usize);

/// Only the values needed before the existing chaining rule matcher runs.
/// `u32::MAX` cannot occur in a 16- or 24-bit glyph/class value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RulePrefix {
    pub(crate) record: u16,
    pub(crate) input_len: u16,
    pub(crate) lookahead_len: u16,
    pub(crate) input0: u32,
    pub(crate) input1: u32,
    pub(crate) lookahead0: u32,
    pub(crate) lookahead1: u32,
}

impl RulePrefix {
    pub(crate) const ABSENT: u32 = u32::MAX;

    fn new(record: usize, rule: &ChainRule<'_>) -> Option<Self> {
        Some(Self {
            record: u16::try_from(record).ok()?,
            input_len: u16::try_from(rule.input.len()).ok()?,
            lookahead_len: u16::try_from(rule.lookahead.len()).ok()?,
            input0: rule.input.get(0).unwrap_or(Self::ABSENT),
            input1: rule.input.get(1).unwrap_or(Self::ABSENT),
            lookahead0: rule.lookahead.get(0).unwrap_or(Self::ABSENT),
            lookahead1: rule.lookahead.get(1).unwrap_or(Self::ABSENT),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PreparedChainRules {
    ranges: BTreeMap<PreparedKey, PreparedRange>,
    rules: Vec<RulePrefix>,
    /// Reused only while building; extension aliases can name the same set.
    shared: BTreeMap<PreparedKey, PreparedRange>,
}

impl PreparedChainRules {
    const LIMIT: usize = 32_768;

    pub(crate) fn new(layout: &Layout<'_>, map: &map::Map) -> Self {
        let mut result = Self::default();
        for table in [GSUB, GPOS] {
            let selected: BTreeSet<_> = map
                .lookups
                .get(table)
                .into_iter()
                .flatten()
                .map(|lookup| usize::from(lookup.index))
                .collect();
            for lookup_index in selected {
                if table == GSUB {
                    if let Some(lookup) = layout.gsub.lookup(lookup_index) {
                        for (subtable_index, subtable) in lookup.subtables.iter().enumerate() {
                            if let SubstSubtable::ChainContext(context) = &subtable.table {
                                result.prepare_context(
                                    table,
                                    lookup_index,
                                    subtable_index,
                                    context,
                                );
                            }
                        }
                    }
                } else if let Some(lookup) = layout.gpos.lookup(lookup_index) {
                    for (subtable_index, subtable) in lookup.subtables.iter().enumerate() {
                        if let PosSubtable::ChainContext(context) = &subtable.table {
                            result.prepare_context(table, lookup_index, subtable_index, context);
                        }
                    }
                }
            }
        }
        result.shared = BTreeMap::new();
        result
    }

    fn prepare_context(
        &mut self,
        table: usize,
        lookup: usize,
        subtable: usize,
        context: &ChainedSequenceContext<'_>,
    ) {
        let sets = match context {
            ChainedSequenceContext::Glyphs { rule_sets, .. }
            | ChainedSequenceContext::Classes { rule_sets, .. } => rule_sets,
            ChainedSequenceContext::Coverages { .. } => return,
        };
        for set in 0..sets.len() {
            self.prepare_set((table, lookup, subtable, set), sets, set, Self::LIMIT);
        }
    }

    fn prepare_set(
        &mut self,
        key: PreparedKey,
        sets: &ChainRuleSets<'_>,
        index: usize,
        limit: usize,
    ) {
        let Ok(Some(set)) = sets.get(index) else {
            return;
        };
        if set.len() <= 4 {
            return;
        }
        let (offset_width, value_width) = set.storage_widths();
        let identity = (
            set.data().as_ptr().addr(),
            set.data().len(),
            offset_width,
            value_width,
        );
        if let Some(&range) = self.shared.get(&identity) {
            self.ranges.insert(key, range);
            return;
        }
        let start = self.rules.len();
        let remaining = limit.saturating_sub(self.rules.len());
        for i in 0..set.len() {
            if let Ok(Some(rule)) = set.get(i) {
                if self.rules.len().saturating_sub(start) == remaining {
                    self.rules.truncate(start);
                    return;
                }
                let Some(prefix) = RulePrefix::new(i, &rule) else {
                    self.rules.truncate(start);
                    return;
                };
                self.rules.push(prefix);
            }
        }
        let count = self.rules.len().saturating_sub(start);
        let range = (start, count, set.len());
        self.ranges.insert(key, range);
        self.shared.insert(identity, range);
    }

    pub(crate) fn get(&self, key: PreparedKey) -> Option<(&[RulePrefix], usize)> {
        let (start, len, original_count) = *self.ranges.get(&key)?;
        Some((
            self.rules.get(start..start.checked_add(len)?)?,
            original_count,
        ))
    }

    #[cfg(test)]
    pub(crate) fn stats(&self) -> (usize, usize, usize) {
        (
            self.ranges.len(),
            self.rules.len(),
            self.rules
                .capacity()
                .saturating_mul(core::mem::size_of::<RulePrefix>()),
        )
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]
mod adr0123_tests {
    use super::*;
    use alloc::vec;
    extern crate std;

    fn sub(data: &[u8]) -> Sub<SubstSubtable<'_>> {
        Sub {
            table: SubstSubtable::ChainContext(ChainedSequenceContext::new(data).unwrap()),
            digest: Digest::default(),
        }
    }

    fn sets(count: usize, invalid: Option<usize>) -> Vec<u8> {
        let mut data = vec![0, 1, 0, 0, 0, 1, 0, 8];
        let start = data.len();
        data.extend_from_slice(&(count as u16).to_be_bytes());
        data.resize(data.len() + count * 2, 0);
        for i in 0..count {
            if Some(i) == invalid {
                continue;
            }
            let offset = (data.len() - start) as u16;
            data[start + 2 + i * 2..start + 4 + i * 2].copy_from_slice(&offset.to_be_bytes());
            data.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0]);
        }
        data
    }

    #[test]
    fn adr0123_i1_i3_original_count_order_and_full_set_limit() {
        let data = sets(5, Some(2));
        let ChainedSequenceContext::Glyphs { rule_sets, .. } =
            ChainedSequenceContext::new(&data).unwrap()
        else {
            panic!()
        };
        let mut prepared = PreparedChainRules::default();
        prepared.prepare_set((GSUB, 3, 1, 0), &rule_sets, 0, 5);
        let (rules, original) = prepared.get((GSUB, 3, 1, 0)).unwrap();
        assert_eq!((rules.len(), original), (4, 5));
        let expected: Vec<_> = (0..5)
            .filter_map(|i| {
                rule_sets
                    .get(0)
                    .unwrap()
                    .unwrap()
                    .get(i)
                    .ok()
                    .flatten()
                    .and_then(|rule| RulePrefix::new(i, &rule))
            })
            .collect();
        assert_eq!(rules, expected);
        assert_eq!(
            rules.iter().map(|r| r.record).collect::<Vec<_>>(),
            [0, 1, 3, 4]
        );
        assert!(prepared.get((GSUB, 3, 0, 0)).is_none());
        let mut huge = sets(5, None);
        for i in 1..5 {
            huge[10 + i * 2..12 + i * 2].copy_from_slice(&[0, 0]);
        }
        let ChainedSequenceContext::Glyphs { rule_sets, .. } =
            ChainedSequenceContext::new(&huge).unwrap()
        else {
            panic!()
        };
        prepared.prepare_set((GPOS, 2, 0, 0), &rule_sets, 0, 5);
        assert_eq!(prepared.get((GPOS, 2, 0, 0)).unwrap().0.len(), 1);
        prepared.prepare_set((GPOS, 2, 1, 0), &rule_sets, 0, 5);
        assert_eq!(prepared.get((GPOS, 2, 1, 0)).unwrap().0.len(), 1);
        let distinct = sets(5, None);
        let ChainedSequenceContext::Glyphs { rule_sets, .. } =
            ChainedSequenceContext::new(&distinct).unwrap()
        else {
            panic!()
        };
        prepared.prepare_set((GPOS, 2, 2, 0), &rule_sets, 0, 5);
        assert!(prepared.get((GPOS, 2, 2, 0)).is_none());
        assert_eq!(prepared.stats().0, 3);
        assert_eq!(prepared.stats().1, 5);
    }

    #[test]
    fn adr0123_i1_missing_empty_and_four_rule_sets() {
        let empty = sets(0, None);
        let four = sets(4, None);
        let mut missing = sets(1, None);
        missing[6..8].copy_from_slice(&[0, 0]);
        let mut prepared = PreparedChainRules::default();
        for (n, data) in [&empty, &four, &missing].into_iter().enumerate() {
            let ChainedSequenceContext::Glyphs { rule_sets, .. } =
                ChainedSequenceContext::new(data).unwrap()
            else {
                panic!()
            };
            prepared.prepare_set((GSUB, 0, n, 0), &rule_sets, 0, 32_768);
        }
        assert!(prepared.get((GSUB, 0, 0, 0)).is_none());
        assert!(prepared.get((GSUB, 0, 1, 0)).is_none());
        assert!(prepared.get((GSUB, 0, 2, 0)).is_none());
    }

    #[test]
    fn adr0123_i3_only_selected_lookup_and_distinct_subtables_are_prepared() {
        let a = sets(5, None);
        let b = sets(6, None);
        let c = sets(7, None);
        let lookup = |subtables| LookupAccel {
            props: 0,
            reverse: false,
            subtables,
            digest: Digest::default(),
        };
        let mut gsub = Table::empty();
        gsub.lookups = vec![lookup(vec![sub(&a)]), lookup(vec![sub(&b), sub(&c)])];
        let mut gpos = Table::empty();
        gpos.lookups = vec![LookupAccel {
            props: 0,
            reverse: false,
            subtables: vec![Sub {
                table: PosSubtable::ChainContext(ChainedSequenceContext::new(&a).unwrap()),
                digest: Digest::default(),
            }],
            digest: Digest::default(),
        }];
        let layout = Layout {
            gdef: Gdef::empty(),
            gsub,
            gpos,
        };
        let mut map = map::Map::default();
        map.lookups[GSUB].push(map::LookupMap {
            index: 1,
            auto_zwnj: false,
            auto_zwj: false,
            random: false,
            per_syllable: false,
            mask: 1,
            feature_tag: Tag(*b"liga"),
        });
        map.lookups[GPOS].push(map::LookupMap {
            index: 0,
            auto_zwnj: false,
            auto_zwj: false,
            random: false,
            per_syllable: false,
            mask: 1,
            feature_tag: Tag(*b"mark"),
        });
        let prepared = PreparedChainRules::new(&layout, &map);
        assert!(prepared.get((GSUB, 0, 0, 0)).is_none());
        assert_eq!(prepared.get((GSUB, 1, 0, 0)).unwrap().0.len(), 6);
        assert_eq!(prepared.get((GSUB, 1, 1, 0)).unwrap().0.len(), 7);
        assert_eq!(prepared.get((GPOS, 0, 0, 0)).unwrap().0.len(), 5);
        assert_eq!(prepared.stats().1, 18);
    }

    #[test]
    fn adr0123_i1_same_set_bytes_with_different_offset_width_do_not_alias() {
        let mut data = vec![0u8; 112];
        data[0..2].copy_from_slice(&1u16.to_be_bytes());
        data[4..6].copy_from_slice(&1u16.to_be_bytes());
        data[6..8].copy_from_slice(&64u16.to_be_bytes());
        data[16..18].copy_from_slice(&5u16.to_be_bytes());
        data[34..36].copy_from_slice(&1u16.to_be_bytes());
        data[36..39].copy_from_slice(&[0, 0, 48]);
        data[64..66].copy_from_slice(&5u16.to_be_bytes());
        data[66..69].copy_from_slice(&[0, 0, 20]);
        data[84..92].copy_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0]);
        let ChainedSequenceContext::Glyphs {
            rule_sets: narrow, ..
        } = ChainedSequenceContext::new(&data).unwrap()
        else {
            panic!()
        };
        let ChainedSequenceContext::Classes {
            rule_sets: wide, ..
        } = ChainedSequenceContext::new(&data[16..]).unwrap()
        else {
            panic!()
        };
        let narrow_set = narrow.get(0).unwrap().unwrap();
        let wide_set = wide.get(0).unwrap().unwrap();
        assert_eq!(narrow_set.data().as_ptr(), wide_set.data().as_ptr());
        assert_eq!(narrow_set.data().len(), wide_set.data().len());
        assert_ne!(narrow_set.storage_widths(), wide_set.storage_widths());
        let mut prepared = PreparedChainRules::default();
        prepared.prepare_set((GSUB, 0, 0, 0), &narrow, 0, 32_768);
        prepared.prepare_set((GSUB, 1, 0, 0), &wide, 0, 32_768);
        assert_eq!(prepared.get((GSUB, 0, 0, 0)).unwrap().0.len(), 0);
        assert_eq!(prepared.get((GSUB, 1, 0, 0)).unwrap().0.len(), 1);
    }

    #[test]
    #[ignore = "requires SOFEL_TESTDATA; measures the selected Gulzar plan"]
    fn adr0123_a1_gulzar_plan_storage() {
        let base = std::env::var("SOFEL_TESTDATA").unwrap();
        let path = std::path::Path::new(&base).join("harfbuzz/perf/fonts/Gulzar-Regular.ttf");
        let data = std::fs::read(path).unwrap();
        let font = Font::new(&data, 0).unwrap();
        let props = crate::props::ResolvedProperties {
            direction: crate::Direction::Rtl,
            script: sofel_unicode::Script::from_iso15924(b"Arab"),
            language: None,
        };
        let plan = crate::plan::ShapePlan::new(font.default_instance(), props, &[]);
        std::eprintln!(
            "prepared chain rules: {:?}",
            plan.prepared_chain_rules.stats()
        );
        for threshold in [1, 5, 16, 32, 64, 128] {
            let ranges = plan
                .prepared_chain_rules
                .ranges
                .values()
                .filter(|(_, len, _)| *len >= threshold)
                .collect::<Vec<_>>();
            std::eprintln!(
                "threshold {threshold}: keys={} rules={}",
                ranges.len(),
                ranges.iter().map(|(_, len, _)| len).sum::<usize>()
            );
        }
    }
}
