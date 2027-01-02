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
pub(crate) mod context_trie;
pub(crate) mod glyph_lookups;
pub(crate) mod gpos;
pub(crate) mod gsub;
pub(crate) mod map;
pub(crate) mod pair_cache;
pub(crate) mod pair_index;
pub(crate) mod rules;
pub(crate) mod skip_links;
pub(crate) mod slots;
pub(crate) mod variations;
pub(crate) mod would;

use alloc::vec::Vec;

use sofel_font::read::feature_variations::FeatureVariations;
use sofel_font::read::gdef::{self, Gdef as GdefView, MarkGlyphSets};
use sofel_font::read::gpos::{self as gpos_view, PosSubtable};
use sofel_font::read::gsub::{self as gsub_view, SubstSubtable};
use sofel_font::read::item_variation::ItemVariationStore;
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
    pub(crate) glyph_classes: Option<ClassDef<'a>>,
    /// The glyph classes expanded by the plan (root ADR 0211).
    pub(crate) glyph_class_index: Option<pair_index::ClassValues>,
    pub(crate) mark_attach: Option<ClassDef<'a>>,
    mark_sets: Option<MarkGlyphSets<'a>>,
    mark_set_count: usize,
    mark_set_index: Option<MarkSetPages>,
    pub(crate) variation_store: Option<ItemVariationStore<'a>>,
}

/// 256 KiB total memory budget for O(1) mark filtering set bit pages (ADR 0256).
pub(crate) const MARK_SET_PAGE_BUDGET: usize = 256 * 1024;

/// 512 glyphs (64 bytes) of an O(1) mark set bit page (`hb_bit_page_t`).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BitPage([u64; 8]);

impl BitPage {
    #[inline]
    fn get(&self, bit: u32) -> bool {
        let word = usize::try_from((bit >> 6) & 7).unwrap_or(0);
        let mask = 1u64 << (bit & 63);
        (self.0.get(word).copied().unwrap_or(0) & mask) != 0
    }

    fn set_range(&mut self, lo: u32, hi: u32) {
        let w_lo = usize::try_from((lo >> 6) & 7).unwrap_or(0);
        let w_hi = usize::try_from((hi >> 6) & 7).unwrap_or(0);
        let lo_mask = u64::MAX << (lo & 63);
        let hi_mask = u64::MAX >> (63u32.wrapping_sub(hi & 63));
        if w_lo == w_hi {
            if let Some(word) = self.0.get_mut(w_lo) {
                *word |= lo_mask & hi_mask;
            }
            return;
        }
        if let Some(word) = self.0.get_mut(w_lo) {
            *word |= lo_mask;
        }
        if let Some(mid) = self.0.get_mut(w_lo.saturating_add(1)..w_hi) {
            mid.fill(u64::MAX);
        }
        if let Some(word) = self.0.get_mut(w_hi) {
            *word |= hi_mask;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct MarkSetDir {
    base_page: u16,
    page_count: u16,
    dir_start: u32,
}

#[derive(Clone, Copy, Debug)]
enum MarkSetState {
    Unbuilt,
    Fallback,
    Ready(MarkSetDir),
}

/// O(1) `hb_bit_page_t`-style mark filtering set index with a 256 KiB cap (ADR 0256).
#[derive(Clone, Debug)]
pub(crate) struct MarkSetPages {
    sets: Vec<MarkSetState>,
    dir: Vec<u16>,
    pages: Vec<BitPage>,
    budget_left: usize,
}

impl Default for MarkSetPages {
    fn default() -> Self {
        Self::new(0)
    }
}

impl MarkSetPages {
    pub(crate) fn new(set_count: usize) -> Self {
        Self {
            sets: alloc::vec![MarkSetState::Unbuilt; set_count],
            dir: Vec::new(),
            pages: Vec::new(),
            budget_left: MARK_SET_PAGE_BUDGET,
        }
    }

    pub(crate) fn set_count(&self) -> usize {
        self.sets.len()
    }

    pub(crate) fn reset(&mut self, set_count: usize) {
        self.sets.clear();
        self.sets.resize(set_count, MarkSetState::Unbuilt);
        self.dir.clear();
        self.pages.clear();
        self.budget_left = MARK_SET_PAGE_BUDGET;
    }

    fn prepare_all(mark_sets: MarkGlyphSets<'_>) -> Self {
        let mut pages = Self::new(mark_sets.len());
        for set in 0..mark_sets.len() {
            pages.ensure_set(mark_sets, set);
        }
        pages
    }

    fn ensure_set(&mut self, mark_sets: MarkGlyphSets<'_>, set: usize) -> MarkSetState {
        let Some(&state) = self.sets.get(set) else {
            return MarkSetState::Fallback;
        };
        if !matches!(state, MarkSetState::Unbuilt) {
            return state;
        }
        let built = self.build_set(mark_sets, set);
        if let Some(slot) = self.sets.get_mut(set) {
            *slot = built;
        }
        built
    }

    fn build_set(&mut self, mark_sets: MarkGlyphSets<'_>, set: usize) -> MarkSetState {
        let Ok(Some(coverage)) = mark_sets.coverage(set) else {
            return MarkSetState::Fallback;
        };
        let count = coverage.num_records();
        if count == 0 {
            return MarkSetState::Ready(MarkSetDir {
                base_page: 0,
                page_count: 0,
                dir_start: 0,
            });
        }
        let mut previous_end: Option<u32> = None;
        let mut base_page_opt: Option<u16> = None;
        let mut end_page: u16 = 0;
        let fmt = coverage.format();
        if !matches!(fmt, 1..=4) {
            return MarkSetState::Fallback;
        }
        for record in 0..count {
            let pair = match fmt {
                1 | 3 => coverage.glyph(record).map(|g| (g.0, g.0)),
                2 | 4 => coverage.range(record).map(|(a, b, _)| (a.0, b.0)),
                _ => None,
            };
            let Some((first, last)) = pair else {
                return MarkSetState::Fallback;
            };
            if last < first || previous_end.is_some_and(|end| first <= end) {
                return MarkSetState::Fallback;
            }
            let (Ok(p0), Ok(p1)) = (u16::try_from(first >> 9), u16::try_from(last >> 9)) else {
                return MarkSetState::Fallback;
            };
            if base_page_opt.is_none() {
                base_page_opt = Some(p0);
            }
            end_page = p1;
            previous_end = Some(last);
        }
        let Some(base_page) = base_page_opt else {
            return MarkSetState::Fallback;
        };
        let page_span = usize::from(end_page.saturating_sub(base_page)).saturating_add(1);
        let Ok(page_count) = u16::try_from(page_span) else {
            return MarkSetState::Fallback;
        };
        let Some(dir_bytes) = page_span.checked_mul(size_of::<u16>()) else {
            return MarkSetState::Fallback;
        };
        let Some(after_dir_budget) = self.budget_left.checked_sub(dir_bytes) else {
            return MarkSetState::Fallback;
        };
        let dir_start = self.dir.len();
        let Ok(dir_start_u32) = u32::try_from(dir_start) else {
            return MarkSetState::Fallback;
        };
        let pages_start = self.pages.len();
        let saved_budget = self.budget_left;

        self.budget_left = after_dir_budget;
        self.dir
            .resize(dir_start.saturating_add(page_span), u16::MAX);

        for record in 0..count {
            let (first, last) = match fmt {
                1 | 3 => match coverage.glyph(record) {
                    Some(g) => (g.0, g.0),
                    None => {
                        self.dir.truncate(dir_start);
                        self.pages.truncate(pages_start);
                        self.budget_left = saved_budget;
                        return MarkSetState::Fallback;
                    }
                },
                2 | 4 => match coverage.range(record) {
                    Some((a, b, _)) => (a.0, b.0),
                    None => {
                        self.dir.truncate(dir_start);
                        self.pages.truncate(pages_start);
                        self.budget_left = saved_budget;
                        return MarkSetState::Fallback;
                    }
                },
                _ => unreachable!(),
            };
            let first_page = first >> 9;
            let last_page = last >> 9;
            for page_num in first_page..=last_page {
                let rel = usize::try_from(page_num.saturating_sub(u32::from(base_page)))
                    .unwrap_or(usize::MAX);
                let Some(dir_slot) = self.dir.get_mut(dir_start.saturating_add(rel)) else {
                    self.dir.truncate(dir_start);
                    self.pages.truncate(pages_start);
                    self.budget_left = saved_budget;
                    return MarkSetState::Fallback;
                };
                let page_idx = if *dir_slot == u16::MAX {
                    let Some(rem) = self.budget_left.checked_sub(size_of::<BitPage>()) else {
                        self.dir.truncate(dir_start);
                        self.pages.truncate(pages_start);
                        self.budget_left = saved_budget;
                        return MarkSetState::Fallback;
                    };
                    let Ok(idx) = u16::try_from(self.pages.len()) else {
                        self.dir.truncate(dir_start);
                        self.pages.truncate(pages_start);
                        self.budget_left = saved_budget;
                        return MarkSetState::Fallback;
                    };
                    if idx == u16::MAX {
                        self.dir.truncate(dir_start);
                        self.pages.truncate(pages_start);
                        self.budget_left = saved_budget;
                        return MarkSetState::Fallback;
                    }
                    self.budget_left = rem;
                    self.pages.push(BitPage::default());
                    *dir_slot = idx;
                    idx
                } else {
                    *dir_slot
                };
                let lo = first.max(page_num << 9) & 511;
                let hi = last.min((page_num << 9) | 511) & 511;
                if let Some(page) = self.pages.get_mut(usize::from(page_idx)) {
                    page.set_range(lo, hi);
                }
            }
        }

        MarkSetState::Ready(MarkSetDir {
            base_page,
            page_count,
            dir_start: dir_start_u32,
        })
    }

    #[inline(always)]
    fn covers_dir(&self, dir: MarkSetDir, glyph: u32) -> bool {
        let page_num = glyph >> 9;
        let base = u32::from(dir.base_page);
        if page_num < base {
            return false;
        }
        let rel = page_num.wrapping_sub(base);
        if rel >= u32::from(dir.page_count) {
            return false;
        }
        let dir_idx = (dir.dir_start as usize).wrapping_add(rel as usize);
        let Some(&page_idx) = self.dir.get(dir_idx) else {
            return false;
        };
        if page_idx == u16::MAX {
            return false;
        }
        self.pages
            .get(usize::from(page_idx))
            .is_some_and(|p| p.get(glyph & 511))
    }

    #[inline(always)]
    pub(crate) fn covers_prepared(&self, set: usize, glyph: u32) -> Option<bool> {
        match self.sets.get(set).copied()? {
            MarkSetState::Ready(dir) => Some(self.covers_dir(dir, glyph)),
            MarkSetState::Unbuilt | MarkSetState::Fallback => None,
        }
    }

    #[inline(always)]
    pub(crate) fn needs_prepare(&self, set: u32) -> bool {
        let Ok(set_u16) = u16::try_from(set) else {
            return false;
        };
        let idx = usize::from(set_u16);
        self.budget_left > 0 && matches!(self.sets.get(idx), Some(MarkSetState::Unbuilt))
    }

    #[inline]
    pub(crate) fn ensure_prepared(&mut self, mark_sets: Option<MarkGlyphSets<'_>>, set: u32) {
        let Ok(set_u16) = u16::try_from(set) else {
            return;
        };
        let Some(marks) = mark_sets else {
            return;
        };
        let idx = usize::from(set_u16);
        if idx >= marks.len() {
            return;
        }
        if matches!(self.sets.get(idx), Some(MarkSetState::Unbuilt) | None) {
            if self.sets.len() < marks.len() {
                self.sets.resize(marks.len(), MarkSetState::Unbuilt);
            }
            let _ = self.ensure_set(marks, idx);
        }
    }

    #[inline(always)]
    pub(crate) fn covers(
        &mut self,
        mark_sets: Option<MarkGlyphSets<'_>>,
        set: u32,
        glyph: u32,
    ) -> bool {
        if let Some(&MarkSetState::Ready(dir)) = self.sets.get(set as usize) {
            return self.covers_dir(dir, glyph);
        }
        self.covers_slow(mark_sets, set, glyph)
    }

    #[cold]
    #[inline(never)]
    fn covers_slow(&mut self, mark_sets: Option<MarkGlyphSets<'_>>, set: u32, glyph: u32) -> bool {
        let Ok(set_u16) = u16::try_from(set) else {
            return false;
        };
        let Some(marks) = mark_sets else {
            return false;
        };
        let idx = usize::from(set_u16);
        if idx >= marks.len() {
            return false;
        }
        if self.sets.len() < marks.len() {
            self.sets.resize(marks.len(), MarkSetState::Unbuilt);
        }
        match self.ensure_set(marks, idx) {
            MarkSetState::Ready(dir) => self.covers_dir(dir, glyph),
            MarkSetState::Unbuilt | MarkSetState::Fallback => marks.covers(set_u16, GlyphId(glyph)),
        }
    }

    #[cfg(test)]
    pub(crate) fn budget_left(&self) -> usize {
        self.budget_left
    }
}

impl<'a> Gdef<'a> {
    pub(crate) fn empty() -> Gdef<'a> {
        Gdef {
            glyph_classes: None,
            glyph_class_index: None,
            mark_attach: None,
            mark_sets: None,
            mark_set_count: 0,
            mark_set_index: None,
            variation_store: None,
        }
    }

    pub(crate) fn from_table(
        font: &Font<'a>,
        data: Option<&'a [u8]>,
        gsub: Option<&'a [u8]>,
        gpos: Option<&'a [u8]>,
    ) -> Gdef<'a> {
        let Some(data) = data else {
            return Gdef::empty();
        };
        let len = |cached: Option<&'a [u8]>, t: &[u8; 4]| {
            cached
                .or_else(|| font.table(Tag(*t)))
                .map_or(0, <[u8]>::len)
        };
        if gdef::is_blocklisted(data.len(), len(gsub, b"GSUB"), len(gpos, b"GPOS")) {
            return Gdef::empty();
        }
        let Ok(g) = GdefView::new(data) else {
            return Gdef::empty();
        };
        let mark_sets = g.mark_glyph_sets().ok().flatten();
        let variation_store = g.variation_store().ok().flatten();
        Gdef {
            glyph_classes: g.glyph_class_def().ok().flatten(),
            glyph_class_index: None,
            mark_attach: g.mark_attach_class_def().ok().flatten(),
            mark_set_count: mark_sets.map_or(0, |m| m.len()),
            mark_sets,
            mark_set_index: None,
            variation_store,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn new(font: &Font<'a>) -> Gdef<'a> {
        Self::from_table(
            font,
            font.shaping_table(gdef::TAG),
            font.shaping_table(gsub_view::TAG),
            font.shaping_table(gpos_view::TAG),
        )
    }

    pub(crate) fn mark_sets(&self) -> Option<MarkGlyphSets<'a>> {
        self.mark_sets
    }

    pub(crate) fn mark_set_count(&self) -> usize {
        self.mark_set_count
    }

    pub(crate) fn has_eager_mark_index(&self) -> bool {
        self.mark_set_index.is_some()
    }

    #[cfg(test)]
    pub(crate) fn has_eager_indexes(&self) -> bool {
        self.mark_set_index.is_some() || self.glyph_class_index.is_some()
    }

    pub(crate) fn prepare_mark_index(&mut self) {
        self.mark_set_index = self.mark_sets.map(MarkSetPages::prepare_all);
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
            .and_then(|index| index.covers_prepared(usize::from(set), glyph))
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

/// A subtable with the digest of the glyphs it may start at and match second.
#[derive(Clone, Debug)]
pub(crate) struct Sub<S, I = ()> {
    pub(crate) table: S,
    pub(crate) digest: Digest,
    pub(crate) digest_second: Digest,
    pub(crate) index: I,
    pub(crate) context: Option<context_index::ContextSubtableId>,
}

/// A lookup slot in a `Table`: deferred until hit or explicitly prepared (ADR 0256).
#[derive(Clone, Debug)]
pub(crate) enum LookupSlot<S, I> {
    Deferred,
    Prepared(LookupAccel<S, I>),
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
    pub(crate) digest_second: Digest,
}

/// Adds the glyphs of a coverage to a digest (`collect_coverage`).
pub(crate) fn add_coverage(d: &mut Digest, c: &Coverage<'_>) {
    if d.is_full() {
        return;
    }
    match c.format() {
        1 => {
            for &[a, b] in c.records_bytes().as_chunks::<2>().0 {
                d.add(u32::from(u16::from_be_bytes([a, b])));
                if d.is_full() {
                    break;
                }
            }
        }
        2 => {
            for &[a, b, e, f, ..] in c.records_bytes().as_chunks::<6>().0 {
                let first = u16::from_be_bytes([a, b]);
                let last = u16::from_be_bytes([e, f]);
                if first <= last {
                    d.add_range(u32::from(first), u32::from(last));
                    if d.is_full() {
                        break;
                    }
                }
            }
        }
        _ => d.add_ranges(c.ranges().map(|(first, last)| (first.0, last.0))),
    }
}

fn add_class_def_nonzero(d: &mut Digest, class_def: &ClassDef<'_>, max_class: Option<u32>) {
    let keep = |class: u32| class != 0 && max_class.is_none_or(|m| class < m);
    match class_def.format() {
        1 | 3 => {
            let start = class_def.start_glyph().0;
            for i in 0..class_def.num_records() {
                if d.is_full() {
                    break;
                }
                if class_def.class_value(i).is_some_and(keep)
                    && let Ok(offset) = u32::try_from(i)
                {
                    d.add(start.wrapping_add(offset));
                }
            }
        }
        2 | 4 => {
            for i in 0..class_def.num_records() {
                if d.is_full() {
                    break;
                }
                if let Some((first, last, class)) = class_def.range(i)
                    && keep(class)
                    && first <= last
                {
                    d.add_range(first.0, last.0);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn compute_subst_digest_second(s: &SubstSubtable<'_>) -> Digest {
    match s {
        SubstSubtable::SingleDelta { .. }
        | SubstSubtable::SingleList { .. }
        | SubstSubtable::Multiple { .. }
        | SubstSubtable::Alternate { .. }
        | SubstSubtable::ReverseChainSingle { .. } => Digest::full(),
        SubstSubtable::Ligature { ligature_sets, .. } => {
            let mut d = Digest::default();
            for i in 0..ligature_sets.len() {
                let Ok(Some(set)) = ligature_sets.get(i) else {
                    return Digest::full();
                };
                for j in 0..set.len() {
                    let Ok(Some(lig)) = set.get(j) else {
                        return Digest::full();
                    };
                    let Some(second) = lig.components.get(0) else {
                        return Digest::full();
                    };
                    d.add(second);
                    if d.is_full() {
                        return d;
                    }
                }
            }
            d
        }
        SubstSubtable::Context(ctx) => compute_context_digest_second(ctx),
        SubstSubtable::ChainContext(ctx) => compute_chain_context_digest_second(ctx),
    }
}

fn compute_context_digest_second(ctx: &SequenceContext<'_>) -> Digest {
    match ctx {
        SequenceContext::Glyphs { rule_sets, .. } => {
            let mut d = Digest::default();
            for i in 0..rule_sets.len() {
                let Ok(Some(set)) = rule_sets.get(i) else {
                    continue;
                };
                for j in 0..set.len() {
                    let Ok(Some(rule)) = set.get(j) else {
                        return Digest::full();
                    };
                    let Some(second) = rule.input.get(0) else {
                        return Digest::full();
                    };
                    d.add(second);
                    if d.is_full() {
                        return d;
                    }
                }
            }
            d
        }
        SequenceContext::Classes {
            class_def,
            rule_sets,
            ..
        } => {
            let mut d = Digest::default();
            let mut has_nonzero = false;
            for i in 0..rule_sets.len() {
                let Ok(Some(set)) = rule_sets.get(i) else {
                    continue;
                };
                for j in 0..set.len() {
                    let Ok(Some(rule)) = set.get(j) else {
                        return Digest::full();
                    };
                    let Some(cls) = rule.input.get(0) else {
                        return Digest::full();
                    };
                    if cls == 0 {
                        return Digest::full();
                    }
                    has_nonzero = true;
                }
            }
            if has_nonzero {
                add_class_def_nonzero(&mut d, class_def, None);
            }
            d
        }
        SequenceContext::Coverages { coverages, .. } => {
            if coverages.len() <= 1 {
                return Digest::full();
            }
            match coverages.get(1) {
                Ok(Some(cov)) => {
                    let mut d = Digest::default();
                    add_coverage(&mut d, &cov);
                    d
                }
                _ => Digest::full(),
            }
        }
    }
}

fn compute_chain_context_digest_second(ctx: &ChainedSequenceContext<'_>) -> Digest {
    match ctx {
        ChainedSequenceContext::Glyphs { rule_sets, .. } => {
            let mut d = Digest::default();
            for i in 0..rule_sets.len() {
                let Ok(Some(set)) = rule_sets.get(i) else {
                    continue;
                };
                for j in 0..set.len() {
                    let Ok(Some(rule)) = set.get(j) else {
                        return Digest::full();
                    };
                    let sym = rule.input.get(0).or_else(|| rule.lookahead.get(0));
                    let Some(second) = sym else {
                        return Digest::full();
                    };
                    d.add(second);
                    if d.is_full() {
                        return d;
                    }
                }
            }
            d
        }
        ChainedSequenceContext::Classes {
            input_class_def,
            lookahead_class_def,
            rule_sets,
            ..
        } => {
            let mut need_in = false;
            let mut need_la = false;
            for i in 0..rule_sets.len() {
                let Ok(Some(set)) = rule_sets.get(i) else {
                    continue;
                };
                for j in 0..set.len() {
                    let Ok(Some(rule)) = set.get(j) else {
                        return Digest::full();
                    };
                    if let Some(cls) = rule.input.get(0) {
                        if cls == 0 {
                            return Digest::full();
                        }
                        need_in = true;
                    } else if let Some(cls) = rule.lookahead.get(0) {
                        if cls == 0 {
                            return Digest::full();
                        }
                        need_la = true;
                    } else {
                        return Digest::full();
                    }
                }
            }
            let mut d = Digest::default();
            if need_in {
                add_class_def_nonzero(&mut d, input_class_def, None);
            }
            if need_la {
                add_class_def_nonzero(&mut d, lookahead_class_def, None);
            }
            d
        }
        ChainedSequenceContext::Coverages {
            input, lookahead, ..
        } => {
            let cov = if input.len() >= 2 {
                input.get(1)
            } else if input.len() == 1 && !lookahead.is_empty() {
                lookahead.get(0)
            } else {
                return Digest::full();
            };
            match cov {
                Ok(Some(c)) => {
                    let mut d = Digest::default();
                    add_coverage(&mut d, &c);
                    d
                }
                _ => Digest::full(),
            }
        }
    }
}

pub(crate) fn pos_pair_class0_noop(s: &PosSubtable<'_>) -> bool {
    let PosSubtable::PairClasses {
        format2,
        class1_count,
        values,
        ..
    } = s
    else {
        return false;
    };
    if format2.0 != 0 {
        return false;
    }
    for k1 in 0..*class1_count {
        if let Some((v1, _)) = values.get(k1, 0)
            && (v1.x_placement != 0
                || v1.y_placement != 0
                || v1.x_advance != 0
                || v1.y_advance != 0
                || v1.x_placement_device.is_some()
                || v1.y_placement_device.is_some()
                || v1.x_advance_device.is_some()
                || v1.y_advance_device.is_some())
        {
            return false;
        }
    }
    true
}

pub(crate) fn compute_pos_digest_second(s: &PosSubtable<'_>) -> Digest {
    match s {
        PosSubtable::Single { .. }
        | PosSubtable::SingleArray { .. }
        | PosSubtable::Cursive { .. }
        | PosSubtable::MarkBase { .. }
        | PosSubtable::MarkLig { .. }
        | PosSubtable::MarkMark { .. } => Digest::full(),
        PosSubtable::PairGlyphs { pair_sets, .. } => {
            let mut d = Digest::default();
            for i in 0..pair_sets.len() {
                let Ok(Some(set)) = pair_sets.get(i) else {
                    return Digest::full();
                };
                for j in 0..set.len() {
                    let Some(second) = set.second_glyph(j) else {
                        return Digest::full();
                    };
                    d.add(second.0);
                    if d.is_full() {
                        return d;
                    }
                }
            }
            d
        }
        PosSubtable::PairClasses {
            class_def2,
            class2_count,
            ..
        } => {
            if !pos_pair_class0_noop(s) {
                return Digest::full();
            }
            let mut d = Digest::default();
            add_class_def_nonzero(&mut d, class_def2, Some(u32::from(*class2_count)));
            d
        }
        PosSubtable::Context(ctx) => compute_context_digest_second(ctx),
        PosSubtable::ChainContext(ctx) => compute_chain_context_digest_second(ctx),
    }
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
    pub(crate) raw_bytes: Option<&'a [u8]>,
    scripts: Option<ScriptList<'a>>,
    features: Option<FeatureList<'a>>,
    pub(crate) variations: Option<FeatureVariations<'a>>,
    pub(crate) list: Option<LookupList<'a>>,
    lookup_count: usize,
    pub(crate) lookups: Vec<LookupSlot<S, I>>,
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl<'a, S, I> Table<'a, S, I> {
    pub(crate) fn empty() -> Self {
        Table {
            has_data: false,
            raw_bytes: None,
            scripts: None,
            features: None,
            variations: None,
            list: None,
            lookup_count: 0,
            lookups: Vec::new(),
        }
    }

    pub(crate) fn raw_lookup(&self, index: usize) -> Option<sofel_font::read::layout::Lookup<'a>> {
        self.list.and_then(|l| l.lookup(index).ok().flatten())
    }

    #[allow(clippy::too_many_arguments)]
    fn build_lookup(
        list: Option<LookupList<'a>>,
        i: usize,
        extension: u16,
        subtable: &impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<(S, I)>,
        coverage: &impl Fn(&S) -> Coverage<'a>,
        digest_second_of: &impl Fn(&S) -> Digest,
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
                digest_second: Digest::default(),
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
                let digest_second = digest_second_of(&table);
                Sub {
                    table,
                    digest,
                    digest_second,
                    index,
                    context: None,
                }
            })
            .collect();
        let mut digest = Digest::default();
        let mut digest_second = Digest::default();
        for s in &subtables {
            digest.union(&s.digest);
            digest_second.union(&s.digest_second);
        }
        LookupAccel {
            props,
            reverse: reverse_type.is_some_and(|r| lookup.effective_type(extension) == r),
            subtables,
            digest,
            digest_second,
        }
    }

    pub(crate) fn for_planning(data: Option<&'a [u8]>) -> (Self, Option<LookupList<'a>>) {
        let Some(raw) = data else {
            return (Table::empty(), None);
        };
        let Ok(t) = LayoutTable::new(raw) else {
            return (Table::empty(), None);
        };
        let list: Option<LookupList<'a>> = t.lookup_list().ok().flatten();
        let lookup_count = list.map_or(0, |l| l.len());
        (
            Table {
                has_data: true,
                raw_bytes: Some(raw),
                scripts: t.script_list().ok().flatten(),
                features: t.feature_list().ok().flatten(),
                variations: t.feature_variations().ok().flatten(),
                list,
                lookup_count,
                lookups: Vec::new(),
            },
            list,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        data: Option<&'a [u8]>,
        extension: u16,
        subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<(S, I)>,
        coverage: impl Fn(&S) -> Coverage<'a>,
        digest_second_of: impl Fn(&S) -> Digest,
        reverse_type: Option<u16>,
    ) -> Self {
        let (mut table, list) = Self::for_planning(data);
        table.lookups = (0..table.lookup_count)
            .map(|i| {
                LookupSlot::Prepared(Self::build_lookup(
                    list,
                    i,
                    extension,
                    &subtable,
                    &coverage,
                    &digest_second_of,
                    reverse_type,
                ))
            })
            .collect();
        table
    }

    /// Builds `LookupAccel` and `Digest` only for lookups reachable from
    /// `initial` and their transitive `SequenceLookupRecord` closure;
    /// unreachable lookups remain `LookupSlot::Deferred` (ADR 0252, ADR 0256).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_for_lookups(
        data: Option<&'a [u8]>,
        extension: u16,
        subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<(S, I)>,
        coverage: impl Fn(&S) -> Coverage<'a>,
        digest_second_of: impl Fn(&S) -> Digest,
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
            digest_second_of,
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
        digest_second_of: impl Fn(&S) -> Digest,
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
                    lookups.resize_with(lookup_count, || LookupSlot::Deferred);
                }
                let accel = Self::build_lookup(
                    list,
                    lookup_idx,
                    extension,
                    &subtable,
                    &coverage,
                    &digest_second_of,
                    reverse_type,
                );
                if !all_visited {
                    for sub in &accel.subtables {
                        visit(&sub.table);
                    }
                }
                if let Some(slot) = lookups.get_mut(lookup_idx) {
                    *slot = LookupSlot::Prepared(accel);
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
    ) -> Vec<(Tag, u16)> {
        let Some(l) = self.lang_sys(script, language) else {
            return Vec::new();
        };
        let count = l.num_features();
        if count == 0 {
            return Vec::new();
        }
        let Some(raw_indices) = l
            .data()
            .get(6..6usize.saturating_add(count.saturating_mul(2)))
        else {
            return Vec::new();
        };
        let feat_records: &[[u8; 6]] = self
            .features
            .and_then(|f| {
                f.data()
                    .get(2..2usize.saturating_add(f.len().saturating_mul(6)))
            })
            .map_or(&[], |bytes| bytes.as_chunks::<6>().0);
        let mut map = Vec::with_capacity(count);
        let mut prev: Option<Tag> = None;
        let mut strictly_sorted = true;
        let mut weakly_sorted = true;
        for &[a, b] in raw_indices.as_chunks::<2>().0 {
            let index = u16::from_be_bytes([a, b]);
            let tag = feat_records
                .get(usize::from(index))
                .map_or(Tag([0; 4]), |&[t0, t1, t2, t3, _, _]| Tag([t0, t1, t2, t3]));
            if let Some(p) = prev
                && p >= tag
            {
                strictly_sorted = false;
                if p > tag {
                    weakly_sorted = false;
                }
            }
            prev = Some(tag);
            map.push((tag, index));
        }
        if !strictly_sorted {
            if !weakly_sorted {
                map.sort_by_key(|f| f.0);
            }
            map.dedup_by_key(|f| f.0);
        }
        map
    }

    /// `hb_ot_layout_table_find_feature`.
    pub(crate) fn find_feature(&self, tag: Tag) -> Option<u16> {
        let f = self.features?;
        let needle = tag.to_u32();
        let recs = f
            .data()
            .get(2..2usize.saturating_add(f.len().saturating_mul(6)))?
            .as_chunks::<6>()
            .0;
        recs.iter()
            .position(|r| u32::from_be_bytes([r[0], r[1], r[2], r[3]]) == needle)
            .and_then(|i| u16::try_from(i).ok())
    }

    /// Feeds the lookup indices of feature `index` to `push` (none for an
    /// index past the list or a feature that cannot be read).
    pub(crate) fn push_feature_lookups(
        &self,
        index: u16,
        variation_index: Option<u32>,
        mut push: impl FnMut(u16),
    ) {
        let replacement = self.variations.and_then(|variations| {
            variation_index
                .and_then(|selected| variations::substituted_feature(variations, selected, index))
        });
        let Some(f) = replacement.or_else(|| {
            self.features
                .and_then(|l| l.feature(usize::from(index)).ok().flatten())
        }) else {
            return;
        };
        for i in 0..f.num_lookups() {
            if let Some(lookup) = f.lookup_index(i) {
                push(lookup);
            }
        }
    }

    /// The accelerator of lookup `index` when eagerly prepared.
    pub(crate) fn lookup(&self, index: usize) -> Option<&LookupAccel<S, I>> {
        match self.lookups.get(index) {
            Some(LookupSlot::Prepared(accel)) => Some(accel),
            _ => None,
        }
    }
}

/// The lookup lists retained between planning and selective accelerator build.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlanningLists<'a> {
    gsub: Option<LookupList<'a>>,
    gpos: Option<LookupList<'a>>,
}

/// The layout tables of a font.
#[derive(Clone, Debug)]
pub(crate) struct Layout<'a> {
    pub(crate) font_serial: u64,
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
            font_serial: font.serial(),
            gdef: Gdef::from_table(font, tables.gdef(), tables.gsub(), tables.gpos()),
            gsub: Table::new(
                tables.gsub(),
                gsub_view::EXTENSION,
                |l, i| gsub_view::subtable(l, i).ok().map(|table| (table, ())),
                subst_coverage,
                compute_subst_digest_second,
                Some(gsub_view::REVERSE_CHAIN_SINGLE),
            ),
            gpos: Table::new(
                tables.gpos(),
                gpos_view::EXTENSION,
                pair_index::Index::read,
                pos_coverage,
                compute_pos_digest_second,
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
                font_serial: font.serial(),
                gdef: Gdef::from_table(font, tables.gdef(), tables.gsub(), tables.gpos()),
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

    pub(crate) fn planning_lists(&self) -> PlanningLists<'a> {
        PlanningLists {
            gsub: self.gsub.list,
            gpos: self.gpos.list,
        }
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
            compute_subst_digest_second,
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
                compute_pos_digest_second,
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
            let Some(LookupSlot::Prepared(lookup)) =
                self.gpos.lookups.get_mut(usize::from(entry.index))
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
            font_serial: font.serial(),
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
            super::compute_subst_digest_second,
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
        assert!(g.mark_set_index.as_ref().unwrap().sets.len() == 4);
        check(&g, &[0, 1, 9, 1023, 1024, 1025, u32::MAX]);
    }

    #[test]
    fn adr0122_i1_i2_total_boundary_and_missing_sets() {
        let mut items = vec![Some(ranges(&[(0, 1023)], false)); 64];
        items.push(Some(glyphs(&[1024], false)));
        items.push(None);
        let data = sets(&items);
        let g = indexed(&data);
        assert_eq!(g.mark_set_index.as_ref().unwrap().sets.len(), 66);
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
            assert!(matches!(item, super::MarkSetState::Fallback), "{set}");
        }
        assert!(matches!(index.sets[5], super::MarkSetState::Ready(_)));
        assert!(matches!(index.sets[6], super::MarkSetState::Ready(_)));
        assert!(matches!(index.sets[7], super::MarkSetState::Ready(_)));
        assert!(matches!(index.sets[8], super::MarkSetState::Ready(_)));
        assert!(matches!(index.sets[9], super::MarkSetState::Fallback));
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
        assert_eq!(
            index
                .sets
                .iter()
                .filter(|set| matches!(set, super::MarkSetState::Ready(_)))
                .count(),
            123
        );
        for set in 0..marks.len() {
            for glyph in 0..font.num_glyphs() {
                assert_eq!(
                    g.mark_set_covers(set as u32, glyph),
                    marks.covers(set as u16, GlyphId(glyph))
                );
            }
        }
    }

    #[test]
    fn adr0256_i3_mark_set_pages_matches_coverage_across_boundaries() {
        // Test 0, 511, 512, 65535 boundaries, Coverage formats 1..=4, budget exhaustion, and bad offsets.
        let fmt1 = glyphs(&[0, 511, 512, 1023, 65535], false);
        let fmt2 = ranges(&[(500, 520), (1020, 1030)], false);
        let fmt3 = glyphs(&[1, 511, 512, 65535, 70_000], true);
        let fmt4 = ranges(&[(510, 515), (65530, 65540)], true);
        // Huge range spanning many pages to exceed budget when repeated.
        let huge = ranges(&[(0, 65535)], false);
        let invalid = vec![0, 9, 0, 0];
        let mut items = vec![
            Some(fmt1),
            Some(fmt2),
            Some(fmt3),
            Some(fmt4),
            Some(invalid),
            None,
        ];
        // Fill sets until 256 KiB budget is exceeded (33 sets * 128 pages * 64B = 264 KiB > 256 KiB).
        for _ in 0..34 {
            items.push(Some(huge.clone()));
        }
        let data = sets(&items);
        let marks = MarkGlyphSets::new(&data).unwrap();
        let mut pages = super::MarkSetPages::new(marks.len());
        let probes = [
            0,
            1,
            500,
            511,
            512,
            515,
            520,
            521,
            1023,
            1024,
            65535,
            65536,
            70_000,
            u32::MAX,
        ];
        for set in 0..marks.len() {
            for &g in &probes {
                assert_eq!(
                    pages.covers(Some(marks), set as u32, g),
                    marks.covers(set as u16, GlyphId(g)),
                    "set={set} glyph={g}"
                );
            }
        }
        assert!(!pages.covers(Some(marks), u32::MAX, 0));
        assert!(pages.budget_left() <= super::MARK_SET_PAGE_BUDGET);
    }

    #[test]
    fn adr0469_i1_mark_set_pages_needs_prepare_and_ensure_prepared_boundaries() {
        let data = sets(&[Some(glyphs(&[5, 512], false)), Some(vec![0, 9, 0, 0])]);
        let marks = MarkGlyphSets::new(&data).unwrap();
        let mut pages = super::MarkSetPages::new(marks.len());

        // Set 0 transitions from Unbuilt (needs_prepare = true) to Ready (needs_prepare = false).
        assert!(pages.needs_prepare(0));
        assert!(pages.covers_prepared(0, 5).is_none());
        pages.ensure_prepared(Some(marks), 0);
        assert!(!pages.needs_prepare(0));
        assert_eq!(pages.covers_prepared(0, 5), Some(true));
        assert_eq!(pages.covers_prepared(0, 6), Some(false));
        assert_eq!(pages.covers_prepared(0, 512), Some(true));

        // Invalid coverage set transitions to Fallback (needs_prepare = false).
        assert!(pages.needs_prepare(1));
        pages.ensure_prepared(Some(marks), 1);
        assert!(!pages.needs_prepare(1));
        assert!(pages.covers_prepared(1, 5).is_none());

        // Out-of-range set and None mark_sets leave state unchanged without panicking.
        assert!(!pages.needs_prepare(u32::MAX));
        assert!(!pages.needs_prepare(2));
        pages.ensure_prepared(Some(marks), u32::MAX);
        pages.ensure_prepared(None, 2);

        // Once page budget is exhausted, needs_prepare becomes false.
        pages.budget_left = 0;
        assert!(!pages.needs_prepare(0));
        assert!(!pages.needs_prepare(2));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod adr0256_tests {
    extern crate std;
    use alloc::vec;
    use alloc::vec::Vec;
    use sofel_font::Font;
    use sofel_font::read::Tag;
    use sofel_unicode::Script;

    use crate::{
        BufferFlags, Direction, ResolvedProperties, Scale, ShapePlan, UnicodeBuffer, shape,
    };

    fn be(v: &[u16]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_be_bytes()).collect()
    }

    #[test]
    fn adr0256_i1_i2_digest_second_parity_and_unsafe_to_concat() {
        // Test 1-glyph ligature, PairClasses with non-zero class 0, normal PairGlyphs, Ligature, and ChainContext,
        // both with and without PRODUCE_UNSAFE_TO_CONCAT and eager vs deferred plans.
        // Build minimal sfnt with cmap (a->1, b->2, c->3, d->4), GSUB (1-glyph liga 1->5; 2-glyph liga 2+3->6),
        // GPOS (PairGlyphs 1+2->-40; PairClasses with class0 non-zero: class2=0 gets +15).
        let cov_1 = be(&[1, 1, 1]);
        let cov_12 = be(&[1, 2, 1, 2]);
        // 1-glyph ligature: 1 -> 5
        let mut lig1 = be(&[1, 8, 1, 12, 1, 1, 1]); // format1, cov=8, setCount=1, setOff=12, cov=[1] (6 bytes -> at 14!)
        // Recompute cleanly:
        lig1.clear();
        lig1.extend(be(&[1, 8, 1, 14, 1, 1, 1])); // 14 bytes: header(8) + cov(6) = 14
        // set at 14: count=1, ligOff=4; lig at 18: ligGlyph=5, compCount=1
        lig1.extend(be(&[1, 4, 5, 1]));
        // 2-glyph ligature: 2 + 3 -> 6
        let mut lig2 = be(&[1, 8, 1, 14, 1, 1, 2]);
        lig2.extend(be(&[1, 4, 6, 2, 3]));
        // PairGlyphs: 1 + 2 -> -40
        let mut pair1 = be(&[1, 10, 4, 0, 1, 16, 1, 1, 1]); // header(10) + cov(6) = 16
        pair1.extend(be(&[1, 2, (-40i16).cast_unsigned()]));
        // PairClasses: coverage=[4], format1=4 (X_ADVANCE), format2=0, classDef1 empty (all class 0),
        // classDef2 (glyph 2 -> class 1), class1Count=1, class2Count=2, values=[(0,0)=+15, (0,1)=-25]
        let mut pair2 = be(&[2, 20, 4, 0, 26, 30, 1, 2, 15u16, (-25i16).cast_unsigned()]);
        pair2.extend(be(&[1, 1, 4])); // cov at 20 (6 bytes)
        pair2.extend(be(&[2, 0])); // empty classDef1 at 26 (4 bytes)
        pair2.extend(be(&[2, 1, 2, 2, 1])); // classDef2 at 30: glyph 2 -> class 1

        let mut gsub = Vec::new();
        // GSUB: DFLT -> liga(lookups 0, 1)
        let lookups_gsub = [(4u16, lig1), (4u16, lig2)];
        let sl = be(&[1, 0x4446, 0x4c54, 8, 4, 0, 0, 0xFFFF, 1, 0]);
        let fl = be(&[1, 0x6c69, 0x6761, 8, 0, 2, 0, 1]);
        let mut ll = be(&[u16::try_from(lookups_gsub.len()).unwrap_or(0)]);
        let mut lbody = Vec::new();
        let lhdr = 2 + 2 * lookups_gsub.len();
        for (ty, sub) in &lookups_gsub {
            ll.extend(be(&[u16::try_from(lhdr + lbody.len()).unwrap_or(0)]));
            lbody.extend(be(&[*ty, 0, 1, 8]));
            lbody.extend(sub);
        }
        ll.extend(lbody);
        gsub.extend(be(&[
            1,
            0,
            10,
            u16::try_from(10 + sl.len()).unwrap_or(0),
            u16::try_from(10 + sl.len() + fl.len()).unwrap_or(0),
        ]));
        gsub.extend(sl);
        gsub.extend(fl);
        gsub.extend(ll);

        let mut gpos = Vec::new();
        let lookups_gpos = [(2u16, pair1), (2u16, pair2)];
        let slp = be(&[1, 0x4446, 0x4c54, 8, 4, 0, 0, 0xFFFF, 1, 0]);
        let flp = be(&[1, 0x6b65, 0x726e, 8, 0, 2, 0, 1]);
        let mut llp = be(&[u16::try_from(lookups_gpos.len()).unwrap_or(0)]);
        let mut lbodyp = Vec::new();
        let lhdrp = 2 + 2 * lookups_gpos.len();
        for (ty, sub) in &lookups_gpos {
            llp.extend(be(&[u16::try_from(lhdrp + lbodyp.len()).unwrap_or(0)]));
            lbodyp.extend(be(&[*ty, 0, 1, 8]));
            lbodyp.extend(sub);
        }
        llp.extend(lbodyp);
        gpos.extend(be(&[
            1,
            0,
            10,
            u16::try_from(10 + slp.len()).unwrap_or(0),
            u16::try_from(10 + slp.len() + flp.len()).unwrap_or(0),
        ]));
        gpos.extend(slp);
        gpos.extend(flp);
        gpos.extend(llp);

        // Minimal sfnt
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12];
        cmap.extend([0, 12, 0, 0]);
        cmap.extend(64u32.to_be_bytes());
        cmap.extend(0u32.to_be_bytes());
        cmap.extend(4u32.to_be_bytes());
        for (cp, g) in [(0x61u32, 1u32), (0x62, 2), (0x63, 3), (0x64, 4)] {
            cmap.extend([cp, cp, g].into_iter().flat_map(u32::to_be_bytes));
        }
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = vec![1, 0xF4, 0, 0];
        let maxp = vec![0, 0, 0x50, 0, 0, 10];
        let tables: [(&[u8; 4], &[u8]); 8] = [
            (b"GPOS", &gpos),
            (b"GSUB", &gsub),
            (b"cmap", &cmap),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
            (b"name", &[0, 0, 0, 0, 0, 6]),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(be(&[u16::try_from(tables.len()).unwrap_or(0), 128, 3, 0]));
        let mut body = Vec::new();
        let dir_end = 12 + 16 * tables.len();
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            sfnt.extend(
                u32::try_from(dir_end + body.len())
                    .unwrap_or(0)
                    .to_be_bytes(),
            );
            sfnt.extend(u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        sfnt.extend(body);

        let font = Font::new(&sfnt, 0).unwrap();
        let props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_iso15924(b"Latn").unwrap()),
            language: None,
        };
        let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
        let eager = lazy.clone().with_eager_lookups();
        assert_eq!(
            eager.layout.gsub.lookup(0).unwrap().digest_second,
            crate::digest::Digest::full()
        );
        assert_ne!(
            eager.layout.gsub.lookup(1).unwrap().digest_second,
            crate::digest::Digest::full()
        );
        assert_ne!(
            eager.layout.gpos.lookup(0).unwrap().digest_second,
            crate::digest::Digest::full()
        );
        // PairClasses with non-zero class 0 must saturate digest_second to Digest::full()
        assert_eq!(
            eager.layout.gpos.lookup(1).unwrap().digest_second,
            crate::digest::Digest::full()
        );

        let _ = cov_1;
        let _ = cov_12;
        let _ = Tag(*b"liga");

        for flags in [
            BufferFlags::DEFAULT,
            BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
        ] {
            for text in ["a", "ab", "ac", "bc", "bd", "da", "dabcd"] {
                let run = |plan: &ShapePlan<'_>| {
                    let mut b = UnicodeBuffer::new();
                    b.set_flags(flags);
                    b.push_utf8(text.as_bytes(), 0, None);
                    let g = shape(font.default_instance(), &Scale::unscaled(&font), plan, b);
                    (g.glyph_infos().to_vec(), g.glyph_positions().to_vec())
                };
                assert_eq!(run(&lazy), run(&eager), "text={text:?} flags={flags:?}");
            }
        }
    }

    #[test]
    fn adr0426_i2_add_coverage_matches_ranges_and_short_circuits_full() {
        use crate::digest::Digest;
        use sofel_font::read::layout::Coverage;

        let fmt1_bytes: Vec<u8> = [1u16, 3, 1, 17, 65]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        let cov1 = Coverage::new(&fmt1_bytes).unwrap();
        let mut d1 = Digest::default();
        super::add_coverage(&mut d1, &cov1);
        let mut expected1 = Digest::default();
        expected1.add_ranges(cov1.ranges().map(|(a, b)| (a.0, b.0)));
        assert_eq!(d1, expected1);

        // Format 2 with inverted range (100 > 50) followed by valid range (10..=20)
        let fmt2_bytes: Vec<u8> = [2u16, 2, 100, 50, 0, 10, 20, 1]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        let cov2 = Coverage::new(&fmt2_bytes).unwrap();
        let mut d2 = Digest::default();
        super::add_coverage(&mut d2, &cov2);
        let mut expected2 = Digest::default();
        expected2.add_ranges(cov2.ranges().map(|(a, b)| (a.0, b.0)));
        assert_eq!(d2, expected2);

        // Saturation to Digest::full()
        let sat_bytes: Vec<u8> = [2u16, 2, 0, 4096, 0, 5000, 5001, 4097]
            .into_iter()
            .flat_map(u16::to_be_bytes)
            .collect();
        let cov_sat = Coverage::new(&sat_bytes).unwrap();
        let mut d_sat = Digest::default();
        super::add_coverage(&mut d_sat, &cov_sat);
        assert!(d_sat.is_full());
        assert_eq!(d_sat, Digest::full());

        // Already-full digest short-circuits without touching d_sat
        super::add_coverage(&mut d_sat, &cov1);
        assert!(d_sat.is_full());

        // Format 3 (24-bit glyph array) and Format 4 (24-bit range array)
        let mut fmt3 = vec![0, 3, 0, 0, 2];
        for g in [1u32, 70_000] {
            fmt3.extend_from_slice(&g.to_be_bytes()[1..]);
        }
        let cov3 = Coverage::new(&fmt3).unwrap();
        let mut d3 = Digest::default();
        super::add_coverage(&mut d3, &cov3);
        let mut expected3 = Digest::default();
        expected3.add_ranges(cov3.ranges().map(|(a, b)| (a.0, b.0)));
        assert_eq!(d3, expected3);

        let mut fmt4 = vec![0, 4, 0, 0, 2];
        for (a, b, s) in [(10u32, 20u32, 0u32), (70_000, 70_005, 11)] {
            fmt4.extend_from_slice(&a.to_be_bytes()[1..]);
            fmt4.extend_from_slice(&b.to_be_bytes()[1..]);
            fmt4.extend_from_slice(&s.to_be_bytes()[1..]);
        }
        let cov4 = Coverage::new(&fmt4).unwrap();
        let mut d4 = Digest::default();
        super::add_coverage(&mut d4, &cov4);
        let mut expected4 = Digest::default();
        expected4.add_ranges(cov4.ranges().map(|(a, b)| (a.0, b.0)));
        assert_eq!(d4, expected4);
    }
}

#[cfg(test)]
mod pair_index_tests;

#[cfg(test)]
mod chain_rules_tests;

#[cfg(test)]
mod context_index_tests;
