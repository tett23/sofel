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
pub(crate) mod chain_rules;
pub(crate) mod context_index;
pub(crate) mod gpos;
pub(crate) mod gsub;
pub(crate) mod map;
mod pair_index;
pub(crate) mod variations;
pub(crate) mod would;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use sofel_font::read::feature_variations::FeatureVariations;
use sofel_font::read::gdef::{self, Gdef as GdefView, MarkGlyphSets};
use sofel_font::read::gpos::{self as gpos_view, PosSubtable};
use sofel_font::read::gsub::{self as gsub_view, SubstSubtable};
use sofel_font::read::layout::{
    ChainedSequenceContext, ClassDef, Coverage, FeatureList, LangSys, LayoutTable, LookupList,
    ScriptList, SequenceContext, lookup_flag,
};
use sofel_font::read::{GlyphId, Tag};
use sofel_font::{Font, ShapingTables};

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
    /// The glyph classes expanded by the plan (root ADR 0211).
    glyph_class_index: Option<pair_index::ClassValues>,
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
}

impl MarkSetIndex {
    fn new(mark_sets: MarkGlyphSets<'_>) -> Self {
        let mut index = Self {
            sets: Vec::with_capacity(mark_sets.len()),
            glyphs: Vec::new(),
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
        index
    }

    fn covers(&self, set: usize, glyph: u32) -> Option<bool> {
        let (start, end) = self.sets.get(set).copied().flatten()?;
        Some(u16::try_from(glyph).is_ok_and(|g| {
            self.glyphs
                .get(start..end)
                .is_some_and(|slice| slice.binary_search(&g).is_ok())
        }))
    }
}

impl<'a> Gdef<'a> {
    fn empty() -> Gdef<'a> {
        Gdef {
            glyph_classes: None,
            glyph_class_index: None,
            mark_attach: None,
            mark_sets: None,
            mark_set_count: 0,
            mark_set_index: None,
        }
    }

    fn from_table(font: &Font<'a>, data: Option<&'a [u8]>) -> Gdef<'a> {
        let len = |t: &[u8; 4]| font.table(Tag(*t)).map_or(0, <[u8]>::len);
        let Some(data) = data else {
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
            glyph_class_index: None,
            mark_attach: g.mark_attach_class_def().ok().flatten(),
            mark_set_count: mark_sets.map_or(0, |m| m.len()),
            mark_sets,
            mark_set_index: None,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn new(font: &Font<'a>) -> Gdef<'a> {
        Self::from_table(font, font.shaping_table(gdef::TAG))
    }

    pub(crate) fn prepare_mark_index(&mut self) {
        self.mark_set_index = self.mark_sets.map(MarkSetIndex::new);
    }

    /// Expands a format 2 GlyphClassDef of at most 16,384 glyph ids into
    /// a `u16` array of at most 32 KiB (root ADR 0211). Other tables keep
    /// the ClassDef lookup.
    pub(crate) fn prepare_glyph_class_index(&mut self) {
        let mut budget = pair_index::GDEF_BUDGET;
        self.glyph_class_index = self.glyph_classes.and_then(|classes| {
            pair_index::ClassValues::with_span(&classes, &mut budget, pair_index::GDEF_MAX_SPAN)
        });
    }

    /// The GDEF glyph class of `glyph`, from the index when the plan
    /// built one.
    #[inline]
    fn glyph_class(&self, glyph: GlyphId) -> u32 {
        match &self.glyph_class_index {
            Some(index) => index.get(glyph),
            None => self.glyph_classes.map_or(0, |c| c.get(glyph)),
        }
    }

    /// `hb_ot_layout_has_glyph_classes`.
    pub(crate) fn has_glyph_classes(&self) -> bool {
        self.glyph_classes.is_some()
    }

    /// `GDEF::get_glyph_props`: the class bits, and for marks the mark
    /// attachment class in the high byte.
    pub(crate) fn glyph_props(&self, glyph: u32) -> u16 {
        let class = self.glyph_class(GlyphId(glyph));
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
pub(crate) struct Sub<S, I = ()> {
    pub(crate) table: S,
    pub(crate) digest: Digest,
    pub(crate) index: I,
    pub(crate) context: Option<context_index::ContextSubtableId>,
}

/// A lookup's accelerator (`hb_ot_layout_lookup_accelerator_t`).
#[derive(Clone, Debug)]
pub(crate) struct LookupAccel<S, I = ()> {
    /// `get_props`: the lookup flag and the mark filtering set in the
    /// high 16 bits.
    pub(crate) props: u32,
    /// Whether it is a reverse chaining single substitution lookup.
    pub(crate) reverse: bool,
    pub(crate) subtables: Vec<Sub<S, I>>,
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
/// accelerators (`None` when a lookup is unselected/unbuilt under
/// selective construction, ADR 0252).
#[derive(Clone, Debug)]
pub(crate) struct Table<'a, S, I = ()> {
    /// `has_data`: the table is there.
    pub(crate) has_data: bool,
    scripts: Option<ScriptList<'a>>,
    features: Option<FeatureList<'a>>,
    pub(crate) variations: Option<FeatureVariations<'a>>,
    lookup_count: usize,
    pub(crate) lookups: Vec<Option<LookupAccel<S, I>>>,
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl<'a, S, I> Table<'a, S, I> {
    fn empty() -> Self {
        Table {
            has_data: false,
            scripts: None,
            features: None,
            variations: None,
            lookup_count: 0,
            lookups: Vec::new(),
        }
    }

    fn build_lookup(
        list: Option<LookupList<'a>>,
        i: usize,
        extension: u16,
        subtable: &impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<(S, I)>,
        coverage: &impl Fn(&S) -> Coverage<'a>,
        reverse_type: Option<u16>,
    ) -> LookupAccel<S, I> {
        #[cfg(test)]
        adr0209_tests::PREPARED_LOOKUPS.with(|count| {
            count.set(count.get().saturating_add(1));
        });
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
        let subtables: Vec<Sub<S, I>> = (0..lookup.num_subtables())
            .filter_map(|k| subtable(&lookup, k))
            .map(|(table, index)| {
                let mut digest = Digest::default();
                add_coverage(&mut digest, &coverage(&table));
                Sub {
                    table,
                    digest,
                    index,
                    context: None,
                }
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
    }

    fn for_planning(data: Option<&'a [u8]>) -> (Self, Option<LookupList<'a>>) {
        let Some(t) = data.and_then(|d| LayoutTable::new(d).ok()) else {
            return (Table::empty(), None);
        };
        let list: Option<LookupList<'a>> = t.lookup_list().ok().flatten();
        let lookup_count = list.map_or(0, |l| l.len());
        (
            Table {
                has_data: true,
                scripts: t.script_list().ok().flatten(),
                features: t.feature_list().ok().flatten(),
                variations: t.feature_variations().ok().flatten(),
                lookup_count,
                lookups: Vec::new(),
            },
            list,
        )
    }

    fn new(
        data: Option<&'a [u8]>,
        extension: u16,
        subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<(S, I)>,
        coverage: impl Fn(&S) -> Coverage<'a>,
        reverse_type: Option<u16>,
    ) -> Self {
        let (mut table, list) = Self::for_planning(data);
        table.lookups = (0..table.lookup_count)
            .map(|i| {
                Some(Self::build_lookup(
                    list,
                    i,
                    extension,
                    &subtable,
                    &coverage,
                    reverse_type,
                ))
            })
            .collect();
        table
    }

    /// Builds `LookupAccel` and `Digest` only for lookups reachable from
    /// `initial` and their transitive `SequenceLookupRecord` closure;
    /// unreachable lookups remain `None` (ADR 0252).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_for_lookups(
        data: Option<&'a [u8]>,
        extension: u16,
        subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<(S, I)>,
        coverage: impl Fn(&S) -> Coverage<'a>,
        reverse_type: Option<u16>,
        initial: impl IntoIterator<Item = u16>,
        nested_of: impl Fn(&S, &mut dyn FnMut(u16) -> bool),
    ) -> Self {
        let (mut table, list) = Self::for_planning(data);
        table.prepare_lookups(
            list,
            extension,
            subtable,
            coverage,
            reverse_type,
            initial,
            nested_of,
        );
        table
    }

    #[allow(clippy::too_many_arguments)]
    fn prepare_lookups(
        &mut self,
        list: Option<LookupList<'a>>,
        extension: u16,
        subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<(S, I)>,
        coverage: impl Fn(&S) -> Coverage<'a>,
        reverse_type: Option<u16>,
        initial: impl IntoIterator<Item = u16>,
        nested_of: impl Fn(&S, &mut dyn FnMut(u16) -> bool),
    ) {
        if self.lookup_count == 0 {
            return;
        }
        let mut visited = chain_rules::VisitedLookups::default();
        let mut queue = Vec::new();
        let lookups = &mut self.lookups;
        let lookup_count = self.lookup_count;
        chain_rules::visit_reachable_lookups(
            lookup_count,
            initial,
            &mut visited,
            &mut queue,
            |lookup_idx, all_visited, visit| {
                if lookups.is_empty() {
                    lookups.resize_with(lookup_count, || None);
                }
                let accel = Self::build_lookup(
                    list,
                    lookup_idx,
                    extension,
                    &subtable,
                    &coverage,
                    reverse_type,
                );
                if !all_visited {
                    for sub in &accel.subtables {
                        visit(&sub.table);
                    }
                }
                if let Some(slot) = lookups.get_mut(lookup_idx) {
                    *slot = Some(accel);
                }
            },
            nested_of,
        );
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
    pub(crate) fn lookup(&self, index: usize) -> Option<&LookupAccel<S, I>> {
        self.lookups.get(index).and_then(Option::as_ref)
    }
}

/// The lookup lists retained between planning and selective accelerator build.
pub(crate) struct PlanningLists<'a> {
    gsub: Option<LookupList<'a>>,
    gpos: Option<LookupList<'a>>,
}

/// The layout tables of a font.
#[derive(Clone, Debug)]
pub(crate) struct Layout<'a> {
    pub(crate) gdef: Gdef<'a>,
    pub(crate) gsub: Table<'a, SubstSubtable<'a>>,
    pub(crate) gpos: Table<'a, PosSubtable<'a>, pair_index::Index>,
    pub(crate) context_coverages: context_index::ContextCoverages<'a>,
}

impl<'a> Layout<'a> {
    pub(crate) fn new(font: &Font<'a>) -> Layout<'a> {
        Self::from_shaping_tables(font, font.shaping_tables())
    }

    pub(crate) fn from_shaping_tables(font: &Font<'a>, tables: ShapingTables<'a>) -> Layout<'a> {
        Layout {
            gdef: Gdef::from_table(font, tables.gdef()),
            gsub: Table::new(
                tables.gsub(),
                gsub_view::EXTENSION,
                |l, i| gsub_view::subtable(l, i).ok().map(|table| (table, ())),
                subst_coverage,
                Some(gsub_view::REVERSE_CHAIN_SINGLE),
            ),
            gpos: Table::new(
                tables.gpos(),
                gpos_view::EXTENSION,
                pair_index::Index::read,
                pos_coverage,
                None,
            ),
            context_coverages: Default::default(),
        }
    }

    /// Reads the `GDEF`, script/feature/variation headers, and lookup list
    /// views from pre-assessed [`ShapingTables`] without building any
    /// `LookupAccel`s yet (root ADR 0244, root ADR 0252).
    pub(crate) fn for_planning_with_tables(
        font: &Font<'a>,
        tables: ShapingTables<'a>,
    ) -> (Layout<'a>, PlanningLists<'a>) {
        let (gsub, gsub_list) = Table::for_planning(tables.gsub());
        let (gpos, gpos_list) = Table::for_planning(tables.gpos());
        (
            Layout {
                gdef: Gdef::from_table(font, tables.gdef()),
                gsub,
                gpos,
                context_coverages: Default::default(),
            },
            PlanningLists {
                gsub: gsub_list,
                gpos: gpos_list,
            },
        )
    }

    /// Populates `LookupAccel` and `Digest` for lookups reachable from the
    /// planned `GSUB` and (when applied) `GPOS` maps (ADR 0252).
    pub(crate) fn prepare_selected_lookups(
        &mut self,
        lists: PlanningLists<'a>,
        gsub_lookups: &[map::LookupMap],
        gpos_lookups: Option<&[map::LookupMap]>,
    ) {
        self.gsub.prepare_lookups(
            lists.gsub,
            gsub_view::EXTENSION,
            |l, i| gsub_view::subtable(l, i).ok().map(|table| (table, ())),
            subst_coverage,
            Some(gsub_view::REVERSE_CHAIN_SINGLE),
            gsub_lookups.iter().map(|l| l.index),
            chain_rules::gsub_nested,
        );
        if let Some(gpos_lookups) = gpos_lookups {
            self.gpos.prepare_lookups(
                lists.gpos,
                gpos_view::EXTENSION,
                pair_index::Index::read,
                pos_coverage,
                None,
                gpos_lookups.iter().map(|l| l.index),
                chain_rules::gpos_nested,
            );
            self.prepare_selected_gpos_indexes(gpos_lookups);
        }
    }

    pub(crate) fn prepare_selected_gpos_indexes(&mut self, lookups: &[map::LookupMap]) {
        let mut budget = pair_index::PLAN_BUDGET;
        self.prepare_gpos_indexes(lookups, &mut budget);
    }

    pub(crate) fn prepare_context_coverages(
        &mut self,
        gsub_lookups: &[map::LookupMap],
        gpos_lookups: &[map::LookupMap],
    ) {
        self.context_coverages = context_index::ContextCoverages::prepare(
            &mut self.gsub,
            &mut self.gpos,
            [gsub_lookups, gpos_lookups],
        );
    }

    fn prepare_gpos_indexes(&mut self, lookups: &[map::LookupMap], budget: &mut usize) {
        for entry in lookups {
            let Some(lookup) = self
                .gpos
                .lookups
                .get_mut(usize::from(entry.index))
                .and_then(Option::as_mut)
            else {
                continue;
            };
            for subtable in &mut lookup.subtables {
                subtable.index.prepare(&subtable.table, budget);
            }
        }
    }

    /// Reads just the script lists needed to choose script and language tags.
    pub(crate) fn for_script_selection(font: &Font<'a>) -> Self {
        fn scripts_only<'a, S, I>(font: &Font<'a>, tag: Tag) -> Table<'a, S, I> {
            let Some(table) = font
                .shaping_table(tag)
                .and_then(|d| LayoutTable::new(d).ok())
            else {
                return Table::empty();
            };
            Table {
                has_data: true,
                scripts: table.script_list().ok().flatten(),
                ..Table::empty()
            }
        }

        Layout {
            gdef: Gdef::empty(),
            gsub: scripts_only(font, gsub_view::TAG),
            gpos: scripts_only(font, gpos_view::TAG),
            context_coverages: Default::default(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod adr0209_tests {
    extern crate std;

    use core::cell::Cell;
    use sofel_font::{Font, read::Tag};

    use crate::layout_selection;

    std::thread_local! {
        pub(super) static PREPARED_LOOKUPS: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn adr0209_i3_lookup_preparation_is_exclusive_to_shaping_plans() {
        #[rustfmt::skip]
        let data = [
            // A single GSUB table in an sfnt.
            0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0,
            b'G', b'S', b'U', b'B', 0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 54,
            // GSUB header and ScriptList containing latn.
            0, 1, 0, 0, 0, 10, 0, 28, 0, 30,
            0, 1, b'l', b'a', b't', b'n', 0, 8,
            0, 4, 0, 0, 0, 0, 0xFF, 0xFF, 0, 0,
            // Empty FeatureList, then a single substitution lookup.
            0, 0,
            0, 1, 0, 4, 0, 1, 0, 0, 0, 1, 0, 8,
            0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 1,
        ];
        let font = Font::for_shaping(&data, 0).unwrap();
        PREPARED_LOOKUPS.set(0);
        let selection = layout_selection(&font, &[Tag(*b"latn")], &[]);
        assert_eq!(selection.chosen_script, [Some(Tag(*b"latn")), None]);
        assert_eq!(PREPARED_LOOKUPS.get(), 0);

        let plan = super::Layout::new(&font);
        assert_eq!(plan.gsub.lookup(0).map(|l| l.subtables.len()), Some(1));
        assert_eq!(PREPARED_LOOKUPS.get(), 1);
    }

    #[test]
    fn adr0252_i4_i5_unselected_lookups_stay_none() {
        #[rustfmt::skip]
        let data = [
            0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0,
            b'G', b'S', b'U', b'B', 0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 76,
            // GSUB header: ScriptList=10, FeatureList=28, LookupList=30
            0, 1, 0, 0, 0, 10, 0, 28, 0, 30,
            // ScriptList: latn (18 bytes)
            0, 1, b'l', b'a', b't', b'n', 0, 8,
            0, 4, 0, 0, 0, 0, 0xFF, 0xFF, 0, 0,
            // Empty FeatureList (2 bytes)
            0, 0,
            // LookupList: 2 lookups at offsets 6 and 26 (46 bytes)
            0, 2, 0, 6, 0, 26,
            // lookup 0: SingleSubst (20 bytes)
            0, 1, 0, 0, 0, 1, 0, 8, 0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 1,
            // lookup 1: SingleSubst (20 bytes)
            0, 1, 0, 0, 0, 1, 0, 8, 0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 2,
        ];
        let font = Font::for_shaping(&data, 0).unwrap();
        let gsub_data = font.shaping_table(super::gsub_view::TAG);
        PREPARED_LOOKUPS.set(0);
        let selective = super::Table::new_for_lookups(
            gsub_data,
            super::gsub_view::EXTENSION,
            |l, i| {
                super::gsub_view::subtable(l, i)
                    .ok()
                    .map(|table| (table, ()))
            },
            super::subst_coverage,
            Some(super::gsub_view::REVERSE_CHAIN_SINGLE),
            [1u16],
            super::chain_rules::gsub_nested,
        );
        assert_eq!(PREPARED_LOOKUPS.get(), 1);
        assert!(selective.lookup(0).is_none());
        assert!(selective.lookup(1).is_some());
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
mod pair_index_tests;

#[cfg(test)]
mod chain_rules_tests;

#[cfg(test)]
mod context_index_tests;
