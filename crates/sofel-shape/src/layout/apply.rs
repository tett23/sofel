//! Applying lookups (ADR 0020, GSUBとGPOSの適用): the apply context, the
//! skipping iterator, input, backtrack and lookahead matching,
//! ligation, nested lookups and the sequence context subtables shared
//! by `GSUB` and `GPOS`, plus fast skipping, `ruleset_digest`,
//! `PosClassMemo`, and `ChainRuleTrie` (ADR 0256).
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-layout-gsubgpos.hh` and
//! `src/hb-ot-layout.cc` (`apply_forward`, `apply_backward`,
//! `apply_string`, `hb_ot_map_t::apply`), and HarfRust 0.15.0
//! `src/ot/apply.rs` and `src/ot/lookup/context.rs`, MIT; see
//! THIRD_PARTY_NOTICES.md.

use alloc::boxed::Box;
use alloc::vec::Vec;

use sofel_font::read::gpos::{
    self as gpos_view, AnchorMatrix, LigatureArray, MarkArray, PairSet, PosSubtable, ValueFormat,
    ValueRecord,
};
use sofel_font::read::gsub::{self as gsub_view, SubstSubtable};
use sofel_font::read::layout::{
    ChainRule, ChainRuleSets, ChainedSequenceContext, ClassDef, Coverage, CoverageArray,
    GlyphArray, Lookup, LookupRecords, Rule, RuleSets, SequenceContext, lookup_flag,
};
use sofel_font::read::{GlyphId, be};

use super::chain_rules::{CompiledSetView, FlatChainRule};
use super::context_index::ContextSubtableId;
use super::glyph_lookups::{Candidate, CandidateKind, position};
use super::gpos::MarkTarget;
use super::pair_cache::{self, CursiveResult, Kept, MarkResult, PairResult};
use super::pair_index::{CoverageMap, PairIndex};
use super::rules::{self, Side, Subtable, UnitKind};
use super::skip_links::SkipLinks;
use super::{
    GPOS, GSUB, compute_pos_digest_second, compute_subst_digest_second, pos_coverage,
    subst_coverage,
};
use crate::buffer::{
    Buffer, BufferFlags, ClusterLevel, LAZY_DIGEST_THRESHOLD, LazyLayoutCache, LazyLookupEntry,
    LazySubtableCache, Mask, PARSED_SUB_FALLBACK, PARSED_SUB_INVALID, PARSED_SUB_UNSET, ParsedSub,
    RawClassDef, RawCov, RawSlice, SoaColumns, gprops, scratch, uprops,
};
use crate::digest::Digest;
use crate::direction::Direction;
use crate::font::ShapeFont;
use crate::glyph::GlyphFlags;
use crate::plan::ShapePlan;
use sofel_unicode::GeneralCategory;

/// `HB_MAX_NESTING_LEVEL`.
pub(crate) const MAX_NESTING_LEVEL: u32 = 64;
/// `HB_MAX_CONTEXT_LENGTH`.
pub(crate) const MAX_CONTEXT_LENGTH: usize = 64;

/// `LookupFlag::IgnoreFlags`.
const IGNORE_FLAGS: u32 = 0x000E;

/// A match function with its data (`match_func_t` and `match_data`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum MatchFn<'m> {
    /// `match_always`.
    Always,
    /// `match_glyph` against glyph ids.
    Glyph(GlyphArray<'m>),
    /// `match_class` against class values.
    Class(GlyphArray<'m>, ClassDef<'m>, Option<u16>),
    ChainedClass(GlyphArray<'m>, ClassDef<'m>, Option<u16>),
    /// `match_coverage` against the coverages from an index on.
    Coverage(CoverageArray<'m>, usize),
    /// `match_coverage` against raw `CoverageArray` offset bytes from `start`.
    RawCoverage {
        base: &'m [u8],
        offsets: &'m [u8],
        width: usize,
        start: usize,
    },
    /// Preindexed `CoverageArray` slots from [`super::context_index::ContextCoverages`].
    PreindexedCoverage {
        index: &'m super::context_index::ContextCoverages<'m>,
        slots: &'m [u32],
    },
    /// Buffer-cached `LazyLayoutCache` context coverage slots (ADR 0256).
    LazyCoverage {
        id: ContextSubtableId,
        part: u8,
        offset: usize,
    },
}

pub(crate) const LAZY_PART_SEQUENCE: u8 = 0;
pub(crate) const LAZY_PART_CHAIN_BT: u8 = 1;
pub(crate) const LAZY_PART_CHAIN_IN: u8 = 2;
pub(crate) const LAZY_PART_CHAIN_LA: u8 = 3;
pub(crate) const LAZY_PART_REV_BT: u8 = 4;
pub(crate) const LAZY_PART_REV_LA: u8 = 5;

impl<'m> MatchFn<'m> {
    fn for_chain(self) -> Self {
        match self {
            Self::Class(values, class, cd_idx) => Self::ChainedClass(values, class, cd_idx),
            _ => self,
        }
    }

    /// Whether `codepoint` matches the value at `pos`.
    #[inline(always)]
    pub(super) fn matches_codepoint(
        &self,
        codepoint: u32,
        pos: usize,
        lazy_cache: Option<&LazyLayoutCache>,
        gsub_bytes: Option<&[u8]>,
        gpos_bytes: Option<&[u8]>,
    ) -> bool {
        match self {
            MatchFn::Always => true,
            MatchFn::Glyph(a) => a.get(pos) == Some(codepoint),
            MatchFn::Class(a, c, cd_idx) | MatchFn::ChainedClass(a, c, cd_idx) => {
                let cls = if let (Some(idx), Some(lc)) = (*cd_idx, lazy_cache) {
                    lc.class_def_get(idx, c, GlyphId(codepoint))
                } else {
                    c.get(GlyphId(codepoint))
                };
                a.get(pos) == Some(cls)
            }
            MatchFn::Coverage(a, start) => {
                matches!(a.get(start.wrapping_add(pos)), Ok(Some(c)) if c.get(GlyphId(codepoint)).is_some())
            }
            MatchFn::RawCoverage {
                base,
                offsets,
                width,
                start,
            } => raw_cov_array_covers(base, offsets, *width, start.wrapping_add(pos), codepoint),
            MatchFn::PreindexedCoverage { index, slots } => slots
                .get(pos)
                .is_some_and(|&slot| index.covers(slot, GlyphId(codepoint))),
            MatchFn::LazyCoverage { id, part, offset } => {
                let Some(lc) = lazy_cache else {
                    return false;
                };
                let slots = match *part {
                    LAZY_PART_SEQUENCE => lc.context_sequence(*id),
                    LAZY_PART_CHAIN_BT => lc.context_chained(*id).map(|t| t.0),
                    LAZY_PART_CHAIN_IN => lc.context_chained(*id).map(|t| t.1),
                    LAZY_PART_CHAIN_LA => lc.context_chained(*id).map(|t| t.2),
                    LAZY_PART_REV_BT => lc.context_reverse_chain(*id).map(|t| t.0),
                    LAZY_PART_REV_LA => lc.context_reverse_chain(*id).map(|t| t.1),
                    _ => None,
                };
                slots
                    .and_then(|s| s.get(offset.wrapping_add(pos)))
                    .is_some_and(|&slot| {
                        lc.context_covers(slot, GlyphId(codepoint), gsub_bytes, gpos_bytes)
                    })
            }
        }
    }
}

/// `may_skip_t`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Skip {
    No,
    Yes,
    Maybe,
}

/// `match_t` of the iterator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(clippy::enum_variant_names)]
pub(crate) enum Match {
    Match,
    NotMatch,
    Skip,
}

/// The skipping iterator (`skipping_iterator_t` with its `matcher_t`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Iter<'m> {
    pub(crate) idx: usize,
    end: usize,
    syllable_end: usize,
    pub(crate) lookup_props: u32,
    mask: Mask,
    ignore_zwnj: bool,
    ignore_zwj: bool,
    ignore_hidden: bool,
    per_syllable: bool,
    syllable: u8,
    matcher: Option<MatchFn<'m>>,
    data_pos: usize,
}

impl<'m> Iter<'m> {
    fn empty() -> Iter<'m> {
        Iter {
            idx: 0,
            end: 0,
            syllable_end: 0,
            lookup_props: 0,
            mask: u32::MAX,
            ignore_zwnj: false,
            ignore_zwj: false,
            ignore_hidden: false,
            per_syllable: false,
            syllable: 0,
            matcher: None,
            data_pos: 0,
        }
    }
    /// `set_match_func` with `set_glyph_data`.
    pub(crate) fn set_match(&mut self, m: Option<MatchFn<'m>>) {
        self.matcher = m;
        self.data_pos = 0;
    }
    /// `set_lookup_props`.
    pub(crate) fn set_lookup_props(&mut self, props: u32) {
        self.lookup_props = props;
    }
    #[inline(always)]
    fn reset_props(&mut self, end: usize, props: u32, mask: Mask, flags: [bool; 4]) {
        self.idx = 0;
        self.end = end;
        self.syllable_end = end;
        self.lookup_props = props;
        self.mask = mask;
        self.ignore_zwnj = flags[0];
        self.ignore_zwj = flags[1];
        self.ignore_hidden = flags[2];
        self.per_syllable = flags[3];
        self.syllable = 0;
        if self.matcher.is_some() {
            self.matcher = None;
        }
        self.data_pos = 0;
    }
}

/// Which iterator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Which {
    /// `iter_input`.
    Input,
    /// `iter_context`.
    Context,
}

const CLASS_CACHE_SLOTS: usize = 128;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ClassCacheKey {
    address: usize,
    len: usize,
    glyph: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct ClassCache([Option<(ClassCacheKey, u32)>; CLASS_CACHE_SLOTS]);

impl ClassCache {
    pub(crate) fn new() -> Self {
        Self([None; CLASS_CACHE_SLOTS])
    }

    pub(crate) fn clear(&mut self) {
        self.0.fill(None);
    }

    #[inline]
    fn get(&mut self, class: ClassDef<'_>, glyph: GlyphId) -> u32 {
        if !matches!(class.format(), 2 | 4) {
            return class.get(glyph);
        }
        let data = class.data();
        let key = ClassCacheKey {
            address: data.as_ptr().addr(),
            len: data.len(),
            glyph: glyph.0,
        };
        let index = ((key.address >> 2)
            ^ usize::try_from(key.glyph).unwrap_or(0).wrapping_mul(0x9e37))
            & CLASS_CACHE_SLOTS.wrapping_sub(1);
        let Some(slot) = self.0.get_mut(index) else {
            return class.get(glyph);
        };
        if let Some((previous, value)) = *slot
            && previous == key
        {
            return value;
        }
        let value = class.get(glyph);
        *slot = Some((key, value));
        value
    }
}

#[inline(always)]
fn check_glyph_property_soa(
    plan: &ShapePlan<'_>,
    lazy_cache: Option<&mut LazyLayoutCache>,
    cp: u32,
    glyph_props: u16,
    match_props: u32,
) -> bool {
    if u32::from(glyph_props) & match_props & IGNORE_FLAGS != 0 {
        return false;
    }
    if glyph_props & gprops::MARK != 0 {
        if match_props & u32::from(lookup_flag::USE_MARK_FILTERING_SET) != 0 {
            let set = match_props >> 16;
            return match lazy_cache {
                Some(lc) if !plan.layout.gdef.has_eager_mark_index() => {
                    lc.mark_set_covers(&plan.layout.gdef, set, cp)
                }
                _ => plan.layout.gdef.mark_set_covers(set, cp),
            };
        }
        let mat = u32::from(lookup_flag::MARK_ATTACHMENT_TYPE_MASK);
        if match_props & mat != 0 {
            return match_props & mat == u32::from(glyph_props) & mat;
        }
    }
    true
}

/// `check_glyph_property_soa` that does not build mark set pages.
#[inline(always)]
fn check_glyph_property_soa_ready(
    plan: &ShapePlan<'_>,
    lc: &LazyLayoutCache,
    cp: u32,
    glyph_props: u16,
    match_props: u32,
) -> bool {
    if u32::from(glyph_props) & match_props & IGNORE_FLAGS != 0 {
        return false;
    }
    if glyph_props & gprops::MARK == 0 {
        return true;
    }
    if match_props & u32::from(lookup_flag::USE_MARK_FILTERING_SET) != 0 {
        let set = match_props >> 16;
        return lc
            .mark_pages
            .covers_prepared(set as usize, cp)
            .unwrap_or_else(|| plan.layout.gdef.mark_set_covers(set, cp));
    }
    let mat = u32::from(lookup_flag::MARK_ATTACHMENT_TYPE_MASK);
    match_props & mat == 0 || match_props & mat == u32::from(glyph_props) & mat
}

#[inline(always)]
fn is_default_ignorable_soa(uprops_val: u16, glyph_props: u16) -> bool {
    (uprops_val & uprops::IGNORABLE != 0) && (glyph_props & gprops::SUBSTITUTED == 0)
}

#[inline(always)]
fn may_skip_soa(
    plan: &ShapePlan<'_>,
    lazy_cache: Option<&mut LazyLayoutCache>,
    has_default_ignorables: bool,
    it: &Iter<'_>,
    soa: &SoaColumns,
    at: usize,
) -> Skip {
    if !kept_soa(plan, lazy_cache, it.lookup_props, soa, at) {
        return Skip::Yes;
    }
    may_skip_kept(has_default_ignorables, it, soa, at)
}

/// Whether the lookup flags keep the glyph at `at`.
#[inline(always)]
fn kept_soa(
    plan: &ShapePlan<'_>,
    lazy_cache: Option<&mut LazyLayoutCache>,
    props: u32,
    soa: &SoaColumns,
    at: usize,
) -> bool {
    let gp = soa.glyph_props.get(at).copied().unwrap_or(0);
    if u32::from(gp) & props & IGNORE_FLAGS != 0 {
        return false;
    }
    if gp & gprops::MARK != 0 {
        if props & u32::from(lookup_flag::USE_MARK_FILTERING_SET) != 0 {
            let cp = soa.codepoints.get(at).copied().unwrap_or(0);
            let set = props >> 16;
            return match lazy_cache {
                Some(lc) if !plan.layout.gdef.has_eager_mark_index() => {
                    lc.mark_set_covers(&plan.layout.gdef, set, cp)
                }
                _ => plan.layout.gdef.mark_set_covers(set, cp),
            };
        }
        let mat = u32::from(lookup_flag::MARK_ATTACHMENT_TYPE_MASK);
        if props & mat != 0 {
            return props & mat == u32::from(gp) & mat;
        }
    }
    true
}

/// `may_skip` of a glyph the lookup flags keep, from raw flags.
#[inline(always)]
fn may_skip_kept_flags(
    ignore_zwnj: bool,
    ignore_zwj: bool,
    ignore_hidden: bool,
    soa: &SoaColumns,
    at: usize,
) -> Skip {
    let up = soa.unicode_props.get(at).copied().unwrap_or(0);
    if up & uprops::IGNORABLE != 0 {
        let gp = soa.glyph_props.get(at).copied().unwrap_or(0);
        if gp & gprops::SUBSTITUTED == 0 {
            let is_format = (up & uprops::GEN_CAT) == u16::from(GeneralCategory::Format as u8);
            let zwnj_ok = ignore_zwnj || !(up & uprops::CF_ZWNJ != 0 && is_format);
            let zwj_ok = ignore_zwj || !(up & uprops::CF_ZWJ != 0 && is_format);
            let hidden_ok = ignore_hidden || (up & uprops::HIDDEN == 0);
            if zwnj_ok && zwj_ok && hidden_ok {
                return Skip::Maybe;
            }
        }
    }
    Skip::No
}

/// `may_skip` of a glyph the lookup flags keep.
#[inline(always)]
fn may_skip_kept(has_default_ignorables: bool, it: &Iter<'_>, soa: &SoaColumns, at: usize) -> Skip {
    if has_default_ignorables {
        return may_skip_kept_flags(it.ignore_zwnj, it.ignore_zwj, it.ignore_hidden, soa, at);
    }
    Skip::No
}

/// Whether a kept glyph without default-ignorable skipping matches `it`.
#[inline(always)]
fn iter_match_kept_no_di(
    plan: &ShapePlan<'_>,
    lazy_cache: Option<&mut LazyLayoutCache>,
    it: &Iter<'_>,
    soa: &SoaColumns,
    at: usize,
) -> bool {
    let mask = soa.masks.get(at).copied().unwrap_or(0);
    if mask & it.mask == 0 {
        return false;
    }
    if it.per_syllable
        && it.syllable != 0
        && it.syllable != soa.syllables.get(at).copied().unwrap_or(0)
    {
        return false;
    }
    let cp = soa.codepoints.get(at).copied().unwrap_or(0);
    match it.matcher {
        Some(MatchFn::ChainedClass(values, class, cd_idx)) => {
            let cls = chained_class_lookup(lazy_cache, cd_idx, &class, cp);
            values.get(it.data_pos) == Some(cls)
        }
        Some(f) => f.matches_codepoint(
            cp,
            it.data_pos,
            lazy_cache.as_deref(),
            plan.layout.gsub.raw_bytes,
            plan.layout.gpos.raw_bytes,
        ),
        None => true,
    }
}

/// The match of a glyph the lookup flags keep.
#[inline(always)]
fn iter_match_kept(
    plan: &ShapePlan<'_>,
    lazy_cache: Option<&mut LazyLayoutCache>,
    has_default_ignorables: bool,
    it: &Iter<'_>,
    soa: &SoaColumns,
    at: usize,
) -> Match {
    let skip = may_skip_kept(has_default_ignorables, it, soa, at);
    if skip == Skip::Maybe && it.matcher.is_none() {
        return Match::Skip;
    }
    let matched = iter_match_kept_no_di(plan, lazy_cache, it, soa, at);
    match (matched, skip) {
        (true, _) => Match::Match,
        (false, Skip::No) => Match::NotMatch,
        (false, _) => Match::Skip,
    }
}

/// The apply context (`hb_ot_apply_context_t`).
pub(crate) struct ApplyContext<'p, 'a, 'b, 'e, 'f, 'g, 'l, 's> {
    pub(crate) table: usize,
    pub(crate) plan: &'p ShapePlan<'a>,
    pub(crate) font: &'f ShapeFont<'e, 'f, 'g, 'l, 's>,
    pub(crate) buffer: &'b mut Buffer,
    pub(crate) direction: Direction,
    pub(crate) lookup_mask: Mask,
    pub(crate) lookup_index: usize,
    /// The position of the subtable being applied among the lookup's
    /// subtables; `None` outside the font's lookups (root ADR 0127).
    pub(crate) subtable_index: Option<usize>,
    pub(crate) lookup_props: u32,
    pub(crate) nesting_level_left: u32,
    pub(crate) has_glyph_classes: bool,
    pub(crate) auto_zwnj: bool,
    pub(crate) auto_zwj: bool,
    pub(crate) per_syllable: bool,
    pub(crate) random: bool,
    pub(crate) last_base: Option<usize>,
    pub(crate) last_base_until: usize,
    /// The offset of the last mark attached, before that of a cursive run.
    pub(crate) mark_offset: Option<(i32, i32)>,
    /// The horizontal cursive attachment parameters of the last cursive lookup match.
    pub(crate) cursive_attach: Option<(i32, i32, i32)>,
    /// The subtable whose rules were tried last, and how they name glyphs.
    rule_match: Option<(usize, RuleMatch<'a>)>,
    track_present: bool,
    pub(crate) iter_input: Iter<'p>,
    pub(crate) iter_context: Iter<'p>,
    iter_input_synced: bool,
    iter_context_synced: bool,
}

impl<'p, 'a, 'b, 'e, 'f, 'g, 'l, 's> ApplyContext<'p, 'a, 'b, 'e, 'f, 'g, 'l, 's> {
    pub(crate) fn new(
        table: usize,
        plan: &'p ShapePlan<'a>,
        font: &'f ShapeFont<'e, 'f, 'g, 'l, 's>,
        buffer: &'b mut Buffer,
    ) -> ApplyContext<'p, 'a, 'b, 'e, 'f, 'g, 'l, 's> {
        let direction = buffer.direction;
        ApplyContext {
            table,
            plan,
            font,
            buffer,
            direction,
            lookup_mask: 1,
            lookup_index: usize::MAX,
            subtable_index: None,
            lookup_props: 0,
            nesting_level_left: MAX_NESTING_LEVEL,
            has_glyph_classes: plan.layout.gdef.has_glyph_classes(),
            auto_zwnj: true,
            auto_zwj: true,
            per_syllable: false,
            random: false,
            last_base: None,
            last_base_until: 0,
            mark_offset: None,
            cursive_attach: None,
            rule_match: None,
            track_present: false,
            iter_input: Iter::empty(),
            iter_context: Iter::empty(),
            iter_input_synced: false,
            iter_context_synced: false,
        }
    }

    #[inline(always)]
    fn ensure_iter_input(&mut self) {
        if !self.iter_input_synced {
            let is_gpos = self.table == GPOS;
            let per_syl = self.table == GSUB && self.per_syllable;
            self.iter_input.reset_props(
                self.buffer.len,
                self.lookup_props,
                self.lookup_mask,
                [is_gpos, self.auto_zwj, is_gpos, per_syl],
            );
            self.iter_input_synced = true;
        }
    }

    #[inline(always)]
    fn ensure_iter_context(&mut self) {
        if !self.iter_context_synced {
            let is_gpos = self.table == GPOS;
            let per_syl = self.table == GSUB && self.per_syllable;
            self.iter_context.reset_props(
                self.buffer.len,
                self.lookup_props,
                u32::MAX,
                [is_gpos || self.auto_zwnj, true, is_gpos, per_syl],
            );
            self.iter_context_synced = true;
        }
    }

    /// `set_lookup_mask` without re-initializing the iterators.
    pub(crate) fn set_lookup_mask(&mut self, mask: Mask) {
        self.lookup_mask = mask;
        self.last_base = None;
        self.last_base_until = 0;
    }

    /// `set_lookup_props`.
    #[inline(always)]
    pub(crate) fn set_lookup_props(&mut self, props: u32) {
        self.lookup_props = if props == 0 {
            0
        } else {
            self.plan.layout.gdef.sanitize_lookup_props(props)
        };
        self.iter_input_synced = false;
        self.iter_context_synced = false;
    }

    #[cold]
    #[inline(never)]
    fn ensure_mark_set_prepared(&mut self) {
        if !self.plan.layout.gdef.has_eager_mark_index()
            && let Some(lc) = self.buffer.lazy_cache.as_deref_mut()
            && lc.warm
        {
            lc.mark_pages
                .ensure_prepared(self.plan.layout.gdef.mark_sets(), self.lookup_props >> 16);
        }
    }

    #[inline(always)]
    fn prepare_mark_set_if_needed(&mut self) {
        let props = self.lookup_props;
        if props & u32::from(lookup_flag::USE_MARK_FILTERING_SET) != 0
            && !self.plan.layout.gdef.has_eager_mark_index()
            && self
                .buffer
                .lazy_cache
                .as_deref()
                .is_some_and(|lc| lc.warm && lc.mark_pages.needs_prepare(props >> 16))
        {
            self.ensure_mark_set_prepared();
        }
    }

    #[inline]
    pub(crate) fn iter(&mut self, which: Which) -> &mut Iter<'p> {
        match which {
            Which::Input => {
                self.ensure_iter_input();
                &mut self.iter_input
            }
            Which::Context => {
                self.ensure_iter_context();
                &mut self.iter_context
            }
        }
    }

    /// `random_number`: HarfBuzz's `minstd_rand`.
    pub(crate) fn random_number(&mut self) -> u32 {
        let s = self
            .buffer
            .random_state
            .wrapping_mul(48271)
            .checked_rem(2_147_483_647)
            .unwrap_or(0);
        self.buffer.random_state = s;
        s
    }

    /// `check_glyph_property`.
    #[inline]
    pub(crate) fn check_glyph_property(&mut self, at: usize, match_props: u32) -> bool {
        let cp = self.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
        let gp = self.buffer.soa.glyph_props.get(at).copied().unwrap_or(0);
        check_glyph_property_soa(
            self.plan,
            self.buffer.lazy_cache.as_deref_mut(),
            cp,
            gp,
            match_props,
        )
    }

    #[inline]
    pub(crate) fn chain_class(&mut self, class: ClassDef<'_>, glyph: GlyphId) -> u32 {
        if let Some(lc) = self.buffer.lazy_cache.as_deref_mut() {
            if let Some(idx) = lc.ensure_class_def(&class) {
                return lc.class_def_get(idx, &class, glyph);
            }
            if self.buffer.len >= 16 && matches!(class.format(), 2 | 4) {
                let cc = lc
                    .class_cache
                    .get_or_insert_with(|| Box::new(ClassCache::new()));
                return cc.get(class, glyph);
            }
        }
        class.get(glyph)
    }

    #[inline(always)]
    fn chain_class_with_idx(
        &mut self,
        idx_opt: Option<u16>,
        class: ClassDef<'_>,
        glyph: GlyphId,
    ) -> u32 {
        if let Some(idx) = idx_opt
            && let Some(lc) = self.buffer.lazy_cache.as_deref()
        {
            return lc.class_def_get(idx, &class, glyph);
        }
        self.chain_class(class, glyph)
    }

    #[inline]
    pub(crate) fn ensure_chain_class_cache(&mut self) {
        if self.buffer.len >= 16
            && let Some(lc) = self.buffer.lazy_cache.as_deref_mut()
            && lc.class_cache.is_none()
        {
            lc.class_cache = Some(Box::new(ClassCache::new()));
        }
    }

    /// The match of iterator `which` at `soa[at]` (`skippy_iter.match`).
    #[inline]
    pub(crate) fn match_at(&mut self, which: Which, at: usize) -> Match {
        let has_di = self.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let it = match which {
            Which::Input => {
                self.ensure_iter_input();
                &self.iter_input
            }
            Which::Context => {
                self.ensure_iter_context();
                &self.iter_context
            }
        };
        if !kept_soa(
            self.plan,
            self.buffer.lazy_cache.as_deref_mut(),
            it.lookup_props,
            &self.buffer.soa,
            at,
        ) {
            return Match::Skip;
        }
        iter_match_kept(
            self.plan,
            self.buffer.lazy_cache.as_deref_mut(),
            has_di,
            it,
            &self.buffer.soa,
            at,
        )
    }

    /// `may_skip` of iterator `which` at `soa[at]`.
    #[inline]
    pub(crate) fn may_skip_at(&mut self, which: Which, at: usize) -> Skip {
        let has_di = self.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let it = match which {
            Which::Input => {
                self.ensure_iter_input();
                &self.iter_input
            }
            Which::Context => {
                self.ensure_iter_context();
                &self.iter_context
            }
        };
        may_skip_soa(
            self.plan,
            self.buffer.lazy_cache.as_deref_mut(),
            has_di,
            it,
            &self.buffer.soa,
            at,
        )
    }

    #[inline]
    pub(crate) fn may_skip_out_at(&mut self, which: Which, at: usize) -> Skip {
        let has_di = self.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let it = match which {
            Which::Input => {
                self.ensure_iter_input();
                &self.iter_input
            }
            Which::Context => {
                self.ensure_iter_context();
                &self.iter_context
            }
        };
        let out_soa = if self.buffer.have_separate_output {
            &self.buffer.out_soa
        } else {
            &self.buffer.soa
        };
        may_skip_soa(
            self.plan,
            self.buffer.lazy_cache.as_deref_mut(),
            has_di,
            it,
            out_soa,
            at,
        )
    }

    /// `reset`: for the forward iterator of `GSUB`.
    #[inline]
    pub(crate) fn iter_reset(&mut self, which: Which, start: usize) {
        let len = self.buffer.len;
        let syllable = self
            .buffer
            .soa
            .syllables
            .get(self.buffer.idx)
            .copied()
            .unwrap_or(0);
        let syl_end = if self.table == GSUB && self.per_syllable && syllable != 0 {
            let mut k = start.wrapping_add(1);
            let syls = self.buffer.soa.syllables.get(..len).unwrap_or_default();
            while k < len && syls.get(k).copied() == Some(syllable) {
                k = k.wrapping_add(1);
            }
            k
        } else {
            len
        };
        let it = self.iter(which);
        it.idx = start;
        it.end = len;
        it.syllable_end = syl_end;
        it.syllable = syllable;
    }

    /// `reset_back`.
    #[inline]
    pub(crate) fn iter_reset_back(&mut self, which: Which, start: usize) {
        let syllable = self
            .buffer
            .soa
            .syllables
            .get(self.buffer.idx)
            .copied()
            .unwrap_or(0);
        let it = self.iter(which);
        it.idx = start;
        it.syllable = syllable;
    }

    /// `reset_fast`.
    #[inline]
    pub(crate) fn iter_reset_fast(&mut self, which: Which, start: usize) {
        self.iter(which).idx = start;
    }

    /// In-place `next`: `Ok(())` when a glyph matched (its index is the iterator's
    /// `idx`), else `Err(unsafe_to)` (ADR 0256).
    #[inline]
    pub(crate) fn iter_next(&mut self, which: Which) -> Result<(), usize> {
        let has_di = self.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let it = match which {
            Which::Input => {
                self.ensure_iter_input();
                &mut self.iter_input
            }
            Which::Context => {
                self.ensure_iter_context();
                &mut self.iter_context
            }
        };
        if it.lookup_props == 0 && !has_di {
            return iter_next_fast_props0(
                it,
                &self.buffer.soa,
                self.buffer.lazy_cache.as_deref_mut(),
                self.plan.layout.gsub.raw_bytes,
                self.plan.layout.gpos.raw_bytes,
            );
        }
        iter_next_slow(
            it,
            self.plan,
            self.buffer.lazy_cache.as_deref_mut(),
            has_di,
            &self.buffer.soa,
            &mut self.buffer.skip_links,
        )
    }

    /// In-place `prev`: `Ok(())` when a glyph of the output matched, else
    /// `Err(unsafe_from)` (ADR 0256).
    #[inline]
    pub(crate) fn iter_prev(&mut self, which: Which) -> Result<(), usize> {
        let has_di = self.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let it = match which {
            Which::Input => {
                self.ensure_iter_input();
                &mut self.iter_input
            }
            Which::Context => {
                self.ensure_iter_context();
                &mut self.iter_context
            }
        };
        let out_soa = if self.buffer.have_separate_output {
            &self.buffer.out_soa
        } else {
            &self.buffer.soa
        };
        if it.lookup_props == 0 && !has_di {
            return iter_prev_fast_props0(
                it,
                out_soa,
                self.buffer.lazy_cache.as_deref_mut(),
                self.plan.layout.gsub.raw_bytes,
                self.plan.layout.gpos.raw_bytes,
            );
        }
        let props = it.lookup_props;
        if !has_di {
            if it.idx == 0 {
                return Err(0);
            }
            let prev = it.idx.wrapping_sub(1);
            let at = if props == 0 {
                prev
            } else if props & !IGNORE_FLAGS == 0 {
                match self.buffer.skip_links.back_ignore(
                    props,
                    prev,
                    out_soa.glyph_props.as_slice(),
                ) {
                    Some(at) => at,
                    None => {
                        it.idx = 0;
                        return Err(0);
                    }
                }
            } else {
                let (plan, lazy) = (self.plan, &mut self.buffer.lazy_cache);
                match self.buffer.skip_links.back(props, prev, |at| {
                    kept_soa(plan, lazy.as_deref_mut(), props, out_soa, at)
                }) {
                    Some(at) => at,
                    None => {
                        it.idx = 0;
                        return Err(0);
                    }
                }
            };
            it.idx = at;
            if iter_match_kept_no_di(
                self.plan,
                self.buffer.lazy_cache.as_deref_mut(),
                it,
                out_soa,
                at,
            ) {
                it.data_pos = it.data_pos.wrapping_add(1);
                return Ok(());
            }
            return Err(at.max(1).wrapping_sub(1));
        }
        while it.idx > 0 {
            it.idx = it.idx.wrapping_sub(1);
            if props != 0 {
                let target = if props & !IGNORE_FLAGS == 0 {
                    self.buffer.skip_links.back_ignore(
                        props,
                        it.idx,
                        out_soa.glyph_props.as_slice(),
                    )
                } else {
                    let (plan, lazy) = (self.plan, &mut self.buffer.lazy_cache);
                    self.buffer.skip_links.back(props, it.idx, |at| {
                        kept_soa(plan, lazy.as_deref_mut(), props, out_soa, at)
                    })
                };
                match target {
                    Some(at) => it.idx = at,
                    None => {
                        it.idx = 0;
                        break;
                    }
                }
            }
            match iter_match_kept(
                self.plan,
                self.buffer.lazy_cache.as_deref_mut(),
                true,
                it,
                out_soa,
                it.idx,
            ) {
                Match::Match => {
                    it.data_pos = it.data_pos.wrapping_add(1);
                    return Ok(());
                }
                Match::NotMatch => {
                    return Err(it.idx.max(1).wrapping_sub(1));
                }
                Match::Skip => {}
            }
        }
        Err(0)
    }

    /// `_set_glyph_class`.
    fn set_glyph_class(&mut self, glyph: u32, class_guess: u16, ligature: bool, component: bool) {
        self.buffer.digest.add(glyph);
        let has_classes = self.has_glyph_classes;
        let cur_idx = self.buffer.idx;
        let cur_len = self.buffer.len;
        let gdef_props = if let Some(lc) = self.buffer.lazy_cache.as_deref_mut() {
            let props = if has_classes {
                let gdef = &self.plan.layout.gdef;
                if !lc.tables_synced || lc.layout_serial() != self.plan.layout.font_serial {
                    lc.sync_gdef_key(self.plan.layout.font_serial, gdef.mark_set_count());
                }
                if lc.warm && (lc.gdef_glyph_classes.is_none() || lc.gdef_mark_attach.is_none()) {
                    lc.ensure_gdef_classes(gdef);
                }
                lc.gdef_glyph_props(gdef, glyph)
            } else {
                0
            };
            if self.track_present && !lc.present.is_empty() {
                if lc.present.len() == 1 {
                    if lc
                        .glyph_lookups
                        .get(self.table)
                        .is_some_and(|g| !g.knows(glyph))
                    {
                        fill_glyph_lookups(self.plan, lc, self.table, glyph);
                    }
                    let bits = lc
                        .glyph_lookups
                        .get(self.table)
                        .map_or(u64::MAX, |g| g.word(glyph, 0));
                    if let Some(p0) = lc.present.first_mut() {
                        *p0 |= bits;
                    }
                    if self.table == GSUB && lc.column_word != usize::MAX {
                        let cw = lc.column_word;
                        let in_place = !ligature
                            && !component
                            && (!self.buffer.have_output
                                || (!self.buffer.have_separate_output
                                    && self.buffer.out_len == cur_idx));
                        if in_place && cw == 0 && lc.column_len == cur_len && !lc.column_tail_only {
                            if let Some(slot) = lc.column.get_mut(cur_idx) {
                                *slot = bits;
                            }
                        } else {
                            lc.column_tail_only = true;
                        }
                    }
                } else {
                    note_glyph(self.plan, lc, self.table, glyph);
                    if self.table == GSUB && lc.column_word != usize::MAX {
                        let cw = lc.column_word;
                        let in_place = !ligature
                            && !component
                            && (!self.buffer.have_output
                                || (!self.buffer.have_separate_output
                                    && self.buffer.out_len == cur_idx));
                        if in_place && lc.column_len == cur_len && !lc.column_tail_only {
                            if let (Some(g), Some(slot)) =
                                (lc.glyph_lookups.get(self.table), lc.column.get_mut(cur_idx))
                            {
                                *slot = g.word(glyph, cw);
                            }
                        } else {
                            lc.column_tail_only = true;
                        }
                    }
                }
            }
            props
        } else if has_classes {
            self.plan.layout.gdef.glyph_props(glyph)
        } else {
            0
        };
        let mut props = self
            .buffer
            .soa
            .glyph_props
            .get(cur_idx)
            .copied()
            .unwrap_or(0)
            | gprops::SUBSTITUTED;
        if ligature {
            props |= gprops::LIGATED;
            props &= !gprops::MULTIPLIED;
        }
        if component {
            props |= gprops::MULTIPLIED;
        }
        let new_gp = if has_classes {
            (props & gprops::PRESERVE) | gdef_props
        } else if class_guess != 0 {
            (props & gprops::PRESERVE) | class_guess
        } else {
            props
        };
        if let Some(gp) = self.buffer.soa.glyph_props.get_mut(cur_idx) {
            *gp = new_gp;
        }
        if new_gp & gprops::MARK != 0 {
            self.buffer.scratch_flags |= scratch::HAS_MARKS;
        }
    }

    /// `replace_glyph`.
    pub(crate) fn replace_glyph(&mut self, glyph: u32) {
        self.set_glyph_class(glyph, 0, false, false);
        let _ = self.buffer.replace_glyph(glyph);
    }
    /// `replace_glyph_inplace`.
    pub(crate) fn replace_glyph_inplace(&mut self, glyph: u32) {
        self.set_glyph_class(glyph, 0, false, false);
        let at = self.buffer.idx;
        if let Some(cp) = self.buffer.soa.codepoints.get_mut(at) {
            *cp = glyph;
        }
        self.buffer.skip_links.forget_fore(at, at.wrapping_add(1));
    }
    /// `replace_glyph_with_ligature`.
    pub(crate) fn replace_glyph_with_ligature(&mut self, glyph: u32, class_guess: u16) {
        self.set_glyph_class(glyph, class_guess, true, false);
        let _ = self.buffer.replace_glyph(glyph);
    }
    /// Hoists GDEF sync, column invalidation, and base glyph_props calculation
    /// across a multi-glyph `apply_sequence` substitution.
    #[inline]
    pub(crate) fn prepare_sequence_component_props(&mut self, class_guess: u16) -> u16 {
        let has_classes = self.has_glyph_classes;
        if let Some(lc) = self.buffer.lazy_cache.as_deref_mut() {
            if has_classes {
                let gdef = &self.plan.layout.gdef;
                if !lc.tables_synced || lc.layout_serial() != self.plan.layout.font_serial {
                    lc.sync_gdef_key(self.plan.layout.font_serial, gdef.mark_set_count());
                }
                if lc.warm && (lc.gdef_glyph_classes.is_none() || lc.gdef_mark_attach.is_none()) {
                    lc.ensure_gdef_classes(gdef);
                }
            }
            if self.track_present
                && !lc.present.is_empty()
                && self.table == GSUB
                && lc.column_word != usize::MAX
            {
                lc.column_tail_only = true;
            }
        }
        let props = self
            .buffer
            .soa
            .glyph_props
            .get(self.buffer.idx)
            .copied()
            .unwrap_or(0)
            | gprops::SUBSTITUTED
            | gprops::MULTIPLIED;
        if has_classes {
            props & gprops::PRESERVE
        } else if class_guess != 0 {
            (props & gprops::PRESERVE) | class_guess
        } else {
            props
        }
    }

    /// `output_glyph_for_component` using pre-synced GDEF and base `glyph_props`.
    #[inline]
    pub(crate) fn output_glyph_for_component_synced(&mut self, glyph: u32, base_props: u16) {
        self.buffer.digest.add(glyph);
        let has_classes = self.has_glyph_classes;
        let cur_idx = self.buffer.idx;
        let gdef_props = if let Some(lc) = self.buffer.lazy_cache.as_deref_mut() {
            let props = if has_classes {
                lc.gdef_glyph_props(&self.plan.layout.gdef, glyph)
            } else {
                0
            };
            if self.track_present && !lc.present.is_empty() {
                if lc.present.len() == 1 {
                    if lc
                        .glyph_lookups
                        .get(self.table)
                        .is_some_and(|g| !g.knows(glyph))
                    {
                        fill_glyph_lookups(self.plan, lc, self.table, glyph);
                    }
                    let bits = lc
                        .glyph_lookups
                        .get(self.table)
                        .map_or(u64::MAX, |g| g.word(glyph, 0));
                    if let Some(p0) = lc.present.first_mut() {
                        *p0 |= bits;
                    }
                } else {
                    note_glyph(self.plan, lc, self.table, glyph);
                }
            }
            props
        } else if has_classes {
            self.plan.layout.gdef.glyph_props(glyph)
        } else {
            0
        };
        let new_gp = base_props | gdef_props;
        if let Some(gp) = self.buffer.soa.glyph_props.get_mut(cur_idx) {
            *gp = new_gp;
        }
        if new_gp & gprops::MARK != 0 {
            self.buffer.scratch_flags |= scratch::HAS_MARKS;
        }
        let _ = self.buffer.output_glyph(glyph);
    }

    /// `recurse`.
    pub(crate) fn recurse(&mut self, lookup_index: u16) -> bool {
        if self.nesting_level_left == 0 {
            self.buffer.successful = false;
            return false;
        }
        self.buffer.max_ops = self.buffer.max_ops.saturating_sub(1);
        if self.buffer.max_ops < 0 {
            self.buffer.successful = false;
            return false;
        }
        let li = usize::from(lookup_index);
        if self.table == GSUB
            && self.plan.layout.gsub.lookup(li).is_none()
            && let Some(applied) = self.try_recurse_gsub_simple(li)
        {
            return applied;
        }
        self.nesting_level_left = self.nesting_level_left.wrapping_sub(1);
        let ret = self.recurse_func(li);
        self.nesting_level_left = self.nesting_level_left.wrapping_add(1);
        ret
    }

    #[inline]
    fn try_recurse_gsub_simple(&mut self, lookup_index: usize) -> Option<bool> {
        let cur_cp = self
            .buffer
            .soa
            .codepoints
            .get(self.buffer.idx)
            .copied()
            .unwrap_or(0);
        let (simple_type, sub_start, sub_len) = {
            let lc = self.buffer.lazy_cache.as_deref()?;
            let entry = lc.gsub.get(lookup_index)?.as_ref()?;
            if !entry.accel_built || entry.props != 0 || entry.simple_type == 0 {
                return None;
            }
            if !entry.digest.may_have(cur_cp) {
                return Some(false);
            }
            (
                entry.simple_type,
                entry.sub_start as usize,
                entry.sub_len as usize,
            )
        };
        if simple_type == 1 {
            let single_glyph = {
                let lc = self.buffer.lazy_cache.as_deref_mut()?;
                let (at, left) = candidates(
                    self.plan,
                    lc,
                    GSUB,
                    lookup_index,
                    (sub_start, sub_len),
                    cur_cp,
                )?;
                if left == 0 {
                    return Some(false);
                }
                let one = lc.candidates.get(at)?;
                if one.kind != CandidateKind::Single {
                    return None;
                }
                Some(one.value)
            };
            if let Some(glyph) = single_glyph {
                self.replace_glyph(glyph);
                return Some(true);
            }
            return None;
        }
        if simple_type == 2 {
            let mult = {
                let lc = self.buffer.lazy_cache.as_deref_mut()?;
                let (at, left) = candidates(
                    self.plan,
                    lc,
                    GSUB,
                    lookup_index,
                    (sub_start, sub_len),
                    cur_cp,
                )?;
                if left == 0 {
                    return Some(false);
                }
                if left > 1 {
                    return None;
                }
                let one = lc.candidates.get(at)?;
                let sc = lc
                    .subtables
                    .get(sub_start.wrapping_add(one.subtable as usize))?;
                if sc.effective_type != gsub_view::MULTIPLE {
                    return None;
                }
                (sc.raw_off, sc.raw_len, one.value)
            };
            let slice = self
                .plan
                .layout
                .gsub
                .raw_bytes?
                .get(mult.0 as usize..(mult.0 as usize).wrapping_add(mult.1 as usize))?;
            let Ok(SubstSubtable::Multiple { sequences, .. }) =
                gsub_view::parse(gsub_view::MULTIPLE, slice)
            else {
                return None;
            };
            let seq = usize::try_from(mult.2)
                .ok()
                .and_then(|i| sequences.get(i).ok().flatten());
            return Some(super::gsub::apply_sequence(self, seq));
        }
        None
    }

    /// `dispatch_recurse_func<hb_ot_apply_context_t>`.
    fn recurse_func(&mut self, lookup_index: usize) -> bool {
        let props = self.lookup_props_for(lookup_index);
        let saved_props = self.lookup_props;
        let saved_index = self.lookup_index;
        let saved_subtable = self.subtable_index;
        self.lookup_index = lookup_index;
        self.set_lookup_props(props);
        let ret = accel_apply(self, lookup_index, false);
        self.lookup_index = saved_index;
        self.subtable_index = saved_subtable;
        self.set_lookup_props(saved_props);
        ret
    }

    fn lookup_props_for(&mut self, lookup_index: usize) -> u32 {
        let plan = self.plan;
        if self.table == GSUB {
            if let Some(accel) = plan.layout.gsub.lookup(lookup_index) {
                return accel.props;
            }
            if self.buffer.lazy_cache.is_some()
                && let Some(entry) = ensure_lazy_gsub_entry(
                    plan,
                    self.buffer.lazy_cache.as_deref_mut(),
                    lookup_index,
                )
            {
                return entry.props;
            }
            return plan
                .layout
                .gsub
                .raw_lookup(lookup_index)
                .map_or(0, raw_lookup_props);
        }
        if let Some(accel) = plan.layout.gpos.lookup(lookup_index) {
            return accel.props;
        }
        if self.buffer.lazy_cache.is_some()
            && let Some(entry) =
                ensure_lazy_gpos_entry(plan, self.buffer.lazy_cache.as_deref_mut(), lookup_index)
        {
            return entry.props;
        }
        plan.layout
            .gpos
            .raw_lookup(lookup_index)
            .map_or(0, raw_lookup_props)
    }
}

#[inline(always)]
fn chained_class_lookup(
    lazy_cache: Option<&mut LazyLayoutCache>,
    cd_idx: Option<u16>,
    class: &ClassDef<'_>,
    cp: u32,
) -> u32 {
    if let Some(lc) = lazy_cache {
        if let Some(idx) = cd_idx {
            return lc.class_def_get(idx, class, GlyphId(cp));
        }
        if let Some(cc) = lc.class_cache.as_deref_mut() {
            return cc.get(*class, GlyphId(cp));
        }
    }
    class.get(GlyphId(cp))
}

#[inline]
fn iter_next_fast_props0(
    it: &mut Iter<'_>,
    soa: &SoaColumns,
    lazy_cache: Option<&mut LazyLayoutCache>,
    gsub_bytes: Option<&[u8]>,
    gpos_bytes: Option<&[u8]>,
) -> Result<(), usize> {
    if it.end == 0 || it.idx >= it.end.wrapping_sub(1) {
        return Err(it.end);
    }
    let next = it.idx.wrapping_add(1);
    it.idx = next;
    let mask = soa.masks.get(next).copied().unwrap_or(0);
    if mask & it.mask == 0 {
        return Err(next.wrapping_add(1));
    }
    if it.per_syllable && it.syllable != 0 && next >= it.syllable_end {
        return Err(next.wrapping_add(1));
    }
    let cp = soa.codepoints.get(next).copied().unwrap_or(0);
    let matched = match it.matcher {
        None => true,
        Some(MatchFn::ChainedClass(values, class, cd_idx)) => {
            let cls = chained_class_lookup(lazy_cache, cd_idx, &class, cp);
            values.get(it.data_pos) == Some(cls)
        }
        Some(f) => f.matches_codepoint(
            cp,
            it.data_pos,
            lazy_cache.as_deref(),
            gsub_bytes,
            gpos_bytes,
        ),
    };
    if matched {
        it.data_pos = it.data_pos.wrapping_add(1);
        Ok(())
    } else {
        Err(next.wrapping_add(1))
    }
}

#[inline]
fn iter_prev_fast_props0(
    it: &mut Iter<'_>,
    out_soa: &SoaColumns,
    lazy_cache: Option<&mut LazyLayoutCache>,
    gsub_bytes: Option<&[u8]>,
    gpos_bytes: Option<&[u8]>,
) -> Result<(), usize> {
    if it.idx == 0 {
        return Err(0);
    }
    let prev = it.idx.wrapping_sub(1);
    it.idx = prev;
    let mask = out_soa.masks.get(prev).copied().unwrap_or(0);
    if mask & it.mask == 0 {
        return Err(prev.max(1).wrapping_sub(1));
    }
    let syl = out_soa.syllables.get(prev).copied().unwrap_or(0);
    if it.per_syllable && it.syllable != 0 && it.syllable != syl {
        return Err(prev.max(1).wrapping_sub(1));
    }
    let cp = out_soa.codepoints.get(prev).copied().unwrap_or(0);
    let matched = match it.matcher {
        None => true,
        Some(MatchFn::ChainedClass(values, class, cd_idx)) => {
            let cls = chained_class_lookup(lazy_cache, cd_idx, &class, cp);
            values.get(it.data_pos) == Some(cls)
        }
        Some(f) => f.matches_codepoint(
            cp,
            it.data_pos,
            lazy_cache.as_deref(),
            gsub_bytes,
            gpos_bytes,
        ),
    };
    if matched {
        it.data_pos = it.data_pos.wrapping_add(1);
        Ok(())
    } else {
        Err(prev.max(1).wrapping_sub(1))
    }
}

#[inline]
fn iter_next_slow(
    it: &mut Iter<'_>,
    plan: &ShapePlan<'_>,
    mut lazy_cache: Option<&mut LazyLayoutCache>,
    has_default_ignorables: bool,
    soa: &SoaColumns,
    links: &mut SkipLinks,
) -> Result<(), usize> {
    let end = it.end;
    let Some(last) = end.checked_sub(1) else {
        return Err(0);
    };
    let props = it.lookup_props;
    if !has_default_ignorables {
        if it.idx >= last {
            return Err(end);
        }
        let next = it.idx.wrapping_add(1);
        let at = if props == 0 {
            next
        } else if props & !IGNORE_FLAGS == 0 {
            match links.fore_ignore(props, next, end, soa.glyph_props.as_slice()) {
                Some(at) => at,
                None => {
                    it.idx = last;
                    return Err(end);
                }
            }
        } else {
            match links.fore(props, next, end, |at| {
                kept_soa(plan, lazy_cache.as_deref_mut(), props, soa, at)
            }) {
                Some(at) => at,
                None => {
                    it.idx = last;
                    return Err(end);
                }
            }
        };
        it.idx = at;
        if iter_match_kept_no_di(plan, lazy_cache, it, soa, at) {
            it.data_pos = it.data_pos.wrapping_add(1);
            return Ok(());
        }
        return Err(at.wrapping_add(1));
    }
    while it.idx < last {
        it.idx = it.idx.wrapping_add(1);
        if props != 0 {
            let target = if props & !IGNORE_FLAGS == 0 {
                links.fore_ignore(props, it.idx, end, soa.glyph_props.as_slice())
            } else {
                links.fore(props, it.idx, end, |at| {
                    kept_soa(plan, lazy_cache.as_deref_mut(), props, soa, at)
                })
            };
            match target {
                Some(at) => it.idx = at,
                None => {
                    it.idx = last;
                    break;
                }
            }
        }
        match iter_match_kept(plan, lazy_cache.as_deref_mut(), true, it, soa, it.idx) {
            Match::Match => {
                it.data_pos = it.data_pos.wrapping_add(1);
                return Ok(());
            }
            Match::NotMatch => {
                return Err(it.idx.wrapping_add(1));
            }
            Match::Skip => {}
        }
    }
    Err(end)
}

#[inline]
fn raw_lookup_props(lookup: Lookup<'_>) -> u32 {
    let flag = u32::from(lookup.flag());
    match lookup.mark_filtering_set() {
        Some(set) => flag.wrapping_add(u32::from(set) << 16),
        None => flag,
    }
}

#[inline(always)]
fn slice_off_len(base: Option<&[u8]>, slice: &[u8]) -> (u32, u32) {
    base.and_then(|b| {
        let off = slice.as_ptr().addr().checked_sub(b.as_ptr().addr())?;
        if off.saturating_add(slice.len()) <= b.len() {
            Some((u32::try_from(off).ok()?, u32::try_from(slice.len()).ok()?))
        } else {
            None
        }
    })
    .unwrap_or((0, 0))
}

/// The subtables room is made for before they are read.
const MAX_SUBTABLES_AT_ONCE: usize = 1024;

#[cold]
#[inline(never)]
fn build_lazy_gsub_entry<'a>(
    raw_bytes: Option<&'a [u8]>,
    list: Option<sofel_font::read::layout::LookupList<'a>>,
    lc: &mut LazyLayoutCache,
    index: usize,
) {
    let lookup = list
        .and_then(|l| l.lookup(index).ok().flatten())
        .filter(|l| l.extension_types_agree(gsub_view::EXTENSION));
    let Some(lookup) = lookup else {
        if let Some(slot) = lc.gsub.get_mut(index) {
            *slot = Some(LazyLookupEntry {
                props: 0,
                reverse: false,
                use_rules: false,
                accel_built: true,
                simple_type: 0,
                digest: Digest::default(),
                digest_second: Digest::default(),
                sub_start: 0,
                sub_len: 0,
            });
        }
        return;
    };
    let props = raw_lookup_props(lookup);
    let reverse = lookup.effective_type(gsub_view::EXTENSION) == gsub_view::REVERSE_CHAIN_SINGLE;
    let sub_start = u32::try_from(lc.subtables.len()).unwrap_or(0);
    let mut digest = Digest::default();
    let mut sub_count = 0u32;
    let mut use_rules = false;
    let mut simple_type = 0u8;
    if lookup.num_subtables() > 0 && lc.subtables.capacity() == 0 {
        lc.subtables
            .reserve(lookup.num_subtables().clamp(64, MAX_SUBTABLES_AT_ONCE));
    } else {
        lc.subtables
            .reserve(lookup.num_subtables().min(MAX_SUBTABLES_AT_ONCE));
    }
    for k in 0..lookup.num_subtables() {
        let Ok((eff_type, sub_slice)) = gsub_view::unwrapped_subtable(&lookup, k) else {
            continue;
        };
        let Some(cov) = gsub_view::primary_coverage(eff_type, sub_slice) else {
            continue;
        };
        let st = if eff_type == gsub_view::SINGLE {
            1u8
        } else if eff_type == gsub_view::MULTIPLE {
            2u8
        } else if eff_type == gsub_view::LIGATURE {
            3u8
        } else {
            u8::MAX
        };
        if sub_count == 0 {
            simple_type = if st == u8::MAX { 0 } else { st };
        } else if simple_type != st {
            simple_type = 0;
        }
        use_rules |= matches!(
            eff_type,
            gsub_view::LIGATURE
                | gsub_view::CONTEXT
                | gsub_view::CHAIN_CONTEXT
                | gsub_view::REVERSE_CHAIN_SINGLE
        );
        let (raw_off, raw_len) = slice_off_len(raw_bytes, sub_slice);
        let mut d1 = Digest::default();
        super::add_coverage(&mut d1, &cov);
        if !digest.is_full() {
            digest.union(&d1);
        }
        lc.subtables.push(LazySubtableCache {
            digest: d1,
            digest_second: Digest::full(),
            raw_off,
            raw_len,
            effective_type: eff_type,
            pair_index: None,
            pair_cov_map: None,
            context_id: None,
            context_records_off: 0,
            context_records_len: 0,
            rule_meta: crate::buffer::RULE_META_UNSET,
            chain_set_off: 0,
            chain_set_len: 0,
            ab1_off: 0,
            ab1_len: 0,
            parsed_sub: PARSED_SUB_UNSET,
        });
        sub_count = sub_count.saturating_add(1);
    }
    if let Some(slot) = lc.gsub.get_mut(index) {
        *slot = Some(LazyLookupEntry {
            props,
            reverse,
            use_rules,
            accel_built: false,
            simple_type,
            digest,
            digest_second: Digest::full(),
            sub_start,
            sub_len: sub_count,
        });
    }
}

#[cold]
#[inline(never)]
fn build_lazy_gpos_entry<'a>(plan: &ShapePlan<'a>, lc: &mut LazyLayoutCache, index: usize) {
    let lookup = plan
        .layout
        .gpos
        .raw_lookup(index)
        .filter(|l| l.extension_types_agree(gpos_view::EXTENSION));
    let Some(lookup) = lookup else {
        if let Some(slot) = lc.gpos.get_mut(index) {
            *slot = Some(LazyLookupEntry {
                props: 0,
                reverse: false,
                use_rules: false,
                accel_built: true,
                simple_type: 0,
                digest: Digest::default(),
                digest_second: Digest::default(),
                sub_start: 0,
                sub_len: 0,
            });
        }
        return;
    };
    let props = raw_lookup_props(lookup);
    let sub_start = u32::try_from(lc.subtables.len()).unwrap_or(0);
    let mut digest = Digest::default();
    let raw_bytes = plan.layout.gpos.raw_bytes;
    let mut sub_count = 0u32;
    let mut use_rules = false;
    if lookup.num_subtables() > 0 && lc.subtables.capacity() == 0 {
        lc.subtables
            .reserve(lookup.num_subtables().clamp(64, MAX_SUBTABLES_AT_ONCE));
    } else {
        lc.subtables
            .reserve(lookup.num_subtables().min(MAX_SUBTABLES_AT_ONCE));
    }
    for k in 0..lookup.num_subtables() {
        let Ok((eff_type, sub_slice)) = gpos_view::unwrapped_subtable(&lookup, k) else {
            continue;
        };
        let Some(cov) = gpos_view::primary_coverage(eff_type, sub_slice) else {
            continue;
        };
        use_rules |= matches!(eff_type, gpos_view::CONTEXT | gpos_view::CHAIN_CONTEXT);
        let (raw_off, raw_len) = slice_off_len(raw_bytes, sub_slice);
        let mut d1 = Digest::default();
        super::add_coverage(&mut d1, &cov);
        if !digest.is_full() {
            digest.union(&d1);
        }
        lc.subtables.push(LazySubtableCache {
            digest: d1,
            digest_second: Digest::full(),
            raw_off,
            raw_len,
            effective_type: eff_type,
            pair_index: None,
            pair_cov_map: None,
            context_id: None,
            context_records_off: 0,
            context_records_len: 0,
            rule_meta: crate::buffer::RULE_META_UNSET,
            chain_set_off: 0,
            chain_set_len: 0,
            ab1_off: 0,
            ab1_len: 0,
            parsed_sub: PARSED_SUB_UNSET,
        });
        sub_count = sub_count.saturating_add(1);
    }
    if let Some(slot) = lc.gpos.get_mut(index) {
        *slot = Some(LazyLookupEntry {
            props,
            reverse: false,
            use_rules,
            accel_built: false,
            simple_type: 0,
            digest,
            digest_second: Digest::full(),
            sub_start,
            sub_len: sub_count,
        });
    }
}

#[cold]
#[inline(never)]
fn ensure_lazy_lookup_accel<'l, 'a>(
    plan: &ShapePlan<'a>,
    lc: &'l mut LazyLayoutCache,
    table_kind: usize,
    index: usize,
) -> Option<&'l LazyLookupEntry> {
    let (accel_built, start, len) = {
        let entry = if table_kind == GSUB {
            lc.gsub.get(index).and_then(Option::as_ref)?
        } else {
            lc.gpos.get(index).and_then(Option::as_ref)?
        };
        (
            entry.accel_built,
            entry.sub_start as usize,
            entry.sub_len as usize,
        )
    };
    if accel_built || !lc.warm {
        return if table_kind == GSUB {
            lc.gsub.get(index).and_then(Option::as_ref)
        } else {
            lc.gpos.get(index).and_then(Option::as_ref)
        };
    }
    let mut digest_second = Digest::default();
    if table_kind == GSUB {
        let raw_bytes = plan.layout.gsub.raw_bytes;
        let mut lookup = None;
        for pos in 0..len {
            let sub_idx = start.wrapping_add(pos);
            let Some(meta) = lc.subtables.get(sub_idx).map(LazySubMeta::from_cache) else {
                break;
            };
            let parsed = if let Some(slice) = meta.raw_slice(raw_bytes) {
                gsub_view::parse(meta.effective_type, slice).ok()
            } else {
                lookup
                    .get_or_insert_with(|| plan.layout.gsub.raw_lookup(index))
                    .as_ref()
                    .and_then(|l| nth_valid_gsub(l, pos))
            };
            let Some(table) = parsed else {
                continue;
            };
            let d2 = compute_subst_digest_second(&table);
            let (context_id, (recs_off, recs_len), rule_meta) = match &table {
                SubstSubtable::Context(s) => {
                    let (cid, recs) = match s {
                        SequenceContext::Coverages { coverages, lookups } => (
                            lc.add_sequence_context(0, raw_bytes, *coverages),
                            slice_off_len(raw_bytes, lookups.data()),
                        ),
                        _ => (None, (0, 0)),
                    };
                    (cid, recs, rule_meta_for_context(lc, raw_bytes, s))
                }
                SubstSubtable::ChainContext(s) => {
                    let (cid, recs) = match s {
                        ChainedSequenceContext::Coverages {
                            backtrack,
                            input,
                            lookahead,
                            lookups,
                        } => (
                            lc.add_chained_context(0, raw_bytes, *backtrack, *input, *lookahead),
                            slice_off_len(raw_bytes, lookups.data()),
                        ),
                        _ => (None, (0, 0)),
                    };
                    (cid, recs, rule_meta_for_chain(lc, raw_bytes, s))
                }
                SubstSubtable::ReverseChainSingle {
                    backtrack,
                    lookahead,
                    ..
                } => (
                    lc.add_reverse_chain_context(0, raw_bytes, *backtrack, *lookahead),
                    (0, 0),
                    crate::buffer::RULE_META_COVERAGES,
                ),
                _ => (None, (0, 0), crate::buffer::RULE_META_GLYPHS),
            };
            digest_second.union(&d2);
            if let Some(slot) = lc.subtables.get_mut(sub_idx) {
                slot.digest_second = d2;
                slot.context_id = context_id;
                slot.context_records_off = recs_off;
                slot.context_records_len = recs_len;
                slot.rule_meta = rule_meta;
            }
        }
        if let Some(Some(slot)) = lc.gsub.get_mut(index) {
            slot.digest_second = digest_second;
            slot.accel_built = true;
        }
        lc.gsub.get(index).and_then(Option::as_ref)
    } else {
        let raw_bytes = plan.layout.gpos.raw_bytes;
        let mut lookup = None;
        for pos in 0..len {
            let sub_idx = start.wrapping_add(pos);
            let Some(meta) = lc.subtables.get(sub_idx).map(LazySubMeta::from_cache) else {
                break;
            };
            let slice_opt = meta.raw_slice(raw_bytes);
            let parsed = if let Some(slice) = slice_opt {
                gpos_view::parse(meta.effective_type, slice).ok()
            } else {
                lookup
                    .get_or_insert_with(|| plan.layout.gpos.raw_lookup(index))
                    .as_ref()
                    .and_then(|l| nth_valid_gpos(l, pos))
            };
            let Some(table) = parsed else {
                continue;
            };
            let d2 = compute_pos_digest_second(&table);
            let mut pair_index = None;
            let mut pair_cov_map = None;
            let (context_id, (recs_off, recs_len), rule_meta) = match &table {
                PosSubtable::PairClasses { .. } => {
                    let is_fmt2 = slice_opt.and_then(|s| s.get(0..2)).map_or_else(
                        || {
                            lookup
                                .get_or_insert_with(|| plan.layout.gpos.raw_lookup(index))
                                .as_ref()
                                .is_some_and(|l| super::pair_index::is_pair_format2(l, pos))
                        },
                        |hdr| hdr == [0, 2],
                    );
                    if is_fmt2 && let Some(pi) = PairIndex::new_lazy(&table, &mut lc.pair_budget) {
                        let idx = u32::try_from(lc.pair_indexes.len()).ok();
                        if idx.is_some() {
                            lc.pair_indexes.push(pi);
                        }
                        pair_index = idx;
                    }
                    (None, (0, 0), crate::buffer::RULE_META_GLYPHS)
                }
                PosSubtable::PairGlyphs { coverage, .. } => {
                    if let Some(cm) = CoverageMap::new(coverage, &mut lc.pair_budget) {
                        let idx = u32::try_from(lc.pair_cov_maps.len()).ok();
                        if idx.is_some() {
                            lc.pair_cov_maps.push(cm);
                        }
                        pair_cov_map = idx;
                    }
                    (None, (0, 0), crate::buffer::RULE_META_GLYPHS)
                }
                PosSubtable::Context(s) => {
                    let (cid, recs) = match s {
                        SequenceContext::Coverages { coverages, lookups } => (
                            lc.add_sequence_context(1, raw_bytes, *coverages),
                            slice_off_len(raw_bytes, lookups.data()),
                        ),
                        _ => (None, (0, 0)),
                    };
                    (cid, recs, rule_meta_for_context(lc, raw_bytes, s))
                }
                PosSubtable::ChainContext(s) => {
                    let (cid, recs) = match s {
                        ChainedSequenceContext::Coverages {
                            backtrack,
                            input,
                            lookahead,
                            lookups,
                        } => (
                            lc.add_chained_context(1, raw_bytes, *backtrack, *input, *lookahead),
                            slice_off_len(raw_bytes, lookups.data()),
                        ),
                        _ => (None, (0, 0)),
                    };
                    (cid, recs, rule_meta_for_chain(lc, raw_bytes, s))
                }
                _ => (None, (0, 0), crate::buffer::RULE_META_GLYPHS),
            };
            digest_second.union(&d2);
            if let Some(slot) = lc.subtables.get_mut(sub_idx) {
                slot.digest_second = d2;
                slot.pair_index = pair_index;
                slot.pair_cov_map = pair_cov_map;
                slot.context_id = context_id;
                slot.context_records_off = recs_off;
                slot.context_records_len = recs_len;
                slot.rule_meta = rule_meta;
            }
        }
        if let Some(Some(slot)) = lc.gpos.get_mut(index) {
            slot.digest_second = digest_second;
            slot.accel_built = true;
        }
        lc.gpos.get(index).and_then(Option::as_ref)
    }
}

#[inline(always)]
pub(super) fn ensure_lazy_gsub_entry_from_table<'l, 'a, I>(
    gsub: &super::Table<'a, SubstSubtable<'a>, I>,
    lc: &'l mut LazyLayoutCache,
    index: usize,
) -> Option<&'l LazyLookupEntry> {
    if lc.gsub.get(index).is_some_and(Option::is_some) {
        return lc.gsub.get(index).and_then(Option::as_ref);
    }
    build_lazy_gsub_entry(gsub.raw_bytes, gsub.list, lc, index);
    lc.gsub.get(index).and_then(Option::as_ref)
}

#[inline(always)]
fn ensure_lazy_gsub_entry<'l, 'a>(
    plan: &ShapePlan<'a>,
    lc: Option<&'l mut LazyLayoutCache>,
    index: usize,
) -> Option<&'l LazyLookupEntry> {
    let lc = lc?;
    ensure_lazy_gsub_entry_from_table(&plan.layout.gsub, lc, index)
}

#[inline(always)]
fn ensure_lazy_gpos_entry<'l, 'a>(
    plan: &ShapePlan<'a>,
    lc: Option<&'l mut LazyLayoutCache>,
    index: usize,
) -> Option<&'l LazyLookupEntry> {
    let lc = lc?;
    if lc.gpos.get(index).is_some_and(Option::is_some) {
        return lc.gpos.get(index).and_then(Option::as_ref);
    }
    build_lazy_gpos_entry(plan, lc, index);
    lc.gpos.get(index).and_then(Option::as_ref)
}

/// Fixed-capacity stack buffer for matched input glyph indices
/// (`MAX_CONTEXT_LENGTH = 64`), avoiding heap allocations across recursive
/// contextual lookups (ADR 0243).
pub(crate) struct MatchPositions([usize; MAX_CONTEXT_LENGTH]);

impl MatchPositions {
    #[inline]
    pub(crate) fn new() -> Self {
        Self([0; MAX_CONTEXT_LENGTH])
    }

    #[inline]
    fn get(&self, i: usize) -> usize {
        self.0.get(i).copied().unwrap_or(0)
    }

    #[inline]
    fn set(&mut self, i: usize, v: usize) {
        if let Some(p) = self.0.get_mut(i) {
            *p = v;
        }
    }
}

/// The subtables of a lookup that cover `glyph`, from the cache or added to
/// it: the start and length of the list. `None` without room for it or when
/// a subtable's bytes cannot be told from the table's.
#[inline(always)]
fn candidates<'a>(
    plan: &ShapePlan<'a>,
    lc: &mut LazyLayoutCache,
    table: usize,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
) -> Option<(usize, usize)> {
    if let Some(found) = lc.candidates.find(table, index, glyph) {
        return Some(found);
    }
    add_candidates(plan, lc, table, index, subs, glyph)
}

#[cold]
#[inline(never)]
fn add_candidates<'a>(
    plan: &ShapePlan<'a>,
    lc: &mut LazyLayoutCache,
    table: usize,
    index: usize,
    (start, len): (usize, usize),
    glyph: u32,
) -> Option<(usize, usize)> {
    let raw_bytes = if table == GSUB {
        plan.layout.gsub.raw_bytes
    } else {
        plan.layout.gpos.raw_bytes
    };
    let subs = lc.subtables.get(start..start.wrapping_add(len))?;
    if subs.iter().any(|s| s.raw_len == 0) {
        return None;
    }
    let list = subs.iter().enumerate().filter_map(|(pos, sub)| {
        let (kind, value) = candidate(raw_bytes, table, sub, glyph)?;
        Some(Candidate {
            subtable: u32::try_from(pos).ok()?,
            kind,
            value,
        })
    });
    lc.candidates.add(table, index, glyph, list)
}

/// How a subtable starts at `glyph`; `None` when it does not cover it.
fn candidate(
    raw_bytes: Option<&[u8]>,
    table: usize,
    sub: &LazySubtableCache,
    glyph: u32,
) -> Option<(CandidateKind, u32)> {
    if !sub.digest.may_have(glyph) {
        return None;
    }
    let slice = LazySubMeta::from_cache(sub).raw_slice(raw_bytes)?;
    if table == GPOS {
        let parsed = gpos_view::parse(sub.effective_type, slice).ok()?;
        let value = pos_coverage(&parsed).get(GlyphId(glyph))?;
        return Some((CandidateKind::Other, value));
    }
    let parsed = gsub_view::parse(sub.effective_type, slice).ok()?;
    let value = subst_coverage(&parsed).get(GlyphId(glyph))?;
    match parsed {
        SubstSubtable::SingleDelta { delta, mask, .. } => {
            Some((CandidateKind::Single, glyph.wrapping_add(delta) & mask))
        }
        SubstSubtable::SingleList { substitutes, .. } => {
            let new = substitutes.get(usize::try_from(value).ok()?)?;
            Some((CandidateKind::Single, new))
        }
        _ => Some((CandidateKind::Other, value)),
    }
}

/// The glyph at `i` if the lookup keeps it; `Some(None)` for a default
/// ignorable, which says nothing.
#[inline(always)]
fn kept_glyph(
    plan: &ShapePlan<'_>,
    lc: &LazyLayoutCache,
    props: u32,
    has_di: bool,
    soa: &SoaColumns,
    i: usize,
) -> Option<Option<GlyphId>> {
    let cp = soa.codepoint_at(i);
    if props == 0 && !has_di {
        return Some(Some(GlyphId(cp)));
    }
    let gp = soa.glyph_props.get(i).copied().unwrap_or(0);
    if props != 0 && !check_glyph_property_soa_ready(plan, lc, cp, gp, props) {
        return None;
    }
    let up = soa.unicode_props.get(i).copied().unwrap_or(0);
    Some((!has_di || !is_default_ignorable_soa(up, gp)).then_some(GlyphId(cp)))
}

/// A small scan up to `FAR` glyphs to find one kept neighbor on either side.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn scan_next_step(
    plan: &ShapePlan<'_>,
    lc: &LazyLayoutCache,
    props: u32,
    has_di: bool,
    soa: &SoaColumns,
    from: usize,
    limit: usize,
    all: bool,
    depth: u8,
) -> (Option<Side>, Option<usize>) {
    for i in from..limit {
        match kept_glyph(plan, lc, props, has_di, soa, i) {
            None => continue,
            Some(None) => return (None, None),
            Some(Some(g)) => return (Some(Side::Next(depth, Some(g))), Some(i.wrapping_add(1))),
        }
    }
    if all {
        (Some(Side::Next(depth, None)), Some(limit))
    } else {
        (None, None)
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn scan_prev_step(
    plan: &ShapePlan<'_>,
    lc: &LazyLayoutCache,
    props: u32,
    has_di: bool,
    soa: &SoaColumns,
    start: usize,
    end: usize,
    all: bool,
    depth: u8,
) -> (Option<Side>, Option<usize>) {
    for i in (start..end).rev() {
        match kept_glyph(plan, lc, props, has_di, soa, i) {
            None => continue,
            Some(None) => return (None, None),
            Some(Some(g)) => return (Some(Side::Prev(depth, Some(g))), Some(i)),
        }
    }
    if all {
        (Some(Side::Prev(depth, None)), Some(start))
    } else {
        (None, None)
    }
}

#[inline(always)]
fn lookup_side_mask(
    plan: &ShapePlan<'_>,
    lc: &mut LazyLayoutCache,
    table: usize,
    lookup_index: usize,
    list: rules::List,
    side: Side,
) -> rules::Mask {
    match lc.rules.mask(list, side) {
        Some(m) => m,
        None => {
            add_rules_mask(plan, lc, table, lookup_index, list, side).unwrap_or(rules::Mask::ALL)
        }
    }
}

fn push_rule_class_meta(
    lc: &mut LazyLayoutCache,
    raw_bytes: Option<&[u8]>,
    bt: &ClassDef<'_>,
    inp: &ClassDef<'_>,
    la: &ClassDef<'_>,
) -> u32 {
    if raw_bytes.is_none() {
        return crate::buffer::RULE_META_UNSET;
    }
    let (bt_off, bt_len) = slice_off_len(raw_bytes, bt.data());
    let (in_off, in_len) = slice_off_len(raw_bytes, inp.data());
    let (la_off, la_len) = slice_off_len(raw_bytes, la.data());
    let bt_cd_idx = lc.ensure_class_def(bt);
    let in_cd_idx = lc.ensure_class_def(inp);
    let la_cd_idx = lc.ensure_class_def(la);
    let idx = lc.rule_class_metas.len();
    let Some(tag) = idx
        .checked_add(crate::buffer::RULE_META_CLASSES_BASE as usize)
        .and_then(|v| u32::try_from(v).ok())
    else {
        return crate::buffer::RULE_META_UNSET;
    };
    lc.rule_class_metas.push(crate::buffer::RuleClassMeta {
        bt_off,
        bt_len,
        in_off,
        in_len,
        la_off,
        la_len,
        bt_cd_idx,
        in_cd_idx,
        la_cd_idx,
    });
    tag
}

fn rule_meta_for_context(
    lc: &mut LazyLayoutCache,
    raw_bytes: Option<&[u8]>,
    s: &SequenceContext<'_>,
) -> u32 {
    match s {
        SequenceContext::Glyphs { .. } => crate::buffer::RULE_META_GLYPHS,
        SequenceContext::Classes { class_def, .. } => {
            push_rule_class_meta(lc, raw_bytes, class_def, class_def, class_def)
        }
        SequenceContext::Coverages { .. } => crate::buffer::RULE_META_COVERAGES,
    }
}

fn rule_meta_for_chain(
    lc: &mut LazyLayoutCache,
    raw_bytes: Option<&[u8]>,
    s: &ChainedSequenceContext<'_>,
) -> u32 {
    match s {
        ChainedSequenceContext::Glyphs { .. } => crate::buffer::RULE_META_GLYPHS,
        ChainedSequenceContext::Classes {
            backtrack_class_def,
            input_class_def,
            lookahead_class_def,
            ..
        } => push_rule_class_meta(
            lc,
            raw_bytes,
            backtrack_class_def,
            input_class_def,
            lookahead_class_def,
        ),
        ChainedSequenceContext::Coverages { .. } => crate::buffer::RULE_META_COVERAGES,
    }
}

/// Subtable `pos` of a lookup as [`rules`] reads it.
fn rules_subtable_from_slice<'a>(
    plan: &ShapePlan<'a>,
    subtables: &[LazySubtableCache],
    table: usize,
    sub_start: usize,
    pos: u32,
) -> Option<Subtable<'a>> {
    let sub = subtables.get(sub_start.wrapping_add(pos as usize))?;
    let meta = LazySubMeta::from_cache(sub);
    if table == GSUB {
        let slice = meta.raw_slice(plan.layout.gsub.raw_bytes)?;
        Some(match gsub_view::parse(sub.effective_type, slice).ok()? {
            SubstSubtable::Context(s) => Subtable::Context(s),
            SubstSubtable::ChainContext(s) => Subtable::Chain(s),
            s @ SubstSubtable::Ligature { .. } => Subtable::Ligature(s),
            SubstSubtable::ReverseChainSingle {
                backtrack,
                lookahead,
                ..
            } => Subtable::Reverse(backtrack, lookahead),
            _ => Subtable::Other,
        })
    } else {
        let slice = meta.raw_slice(plan.layout.gpos.raw_bytes)?;
        Some(match gpos_view::parse(sub.effective_type, slice).ok()? {
            gpos_view::PosSubtable::Context(s) => Subtable::Context(s),
            gpos_view::PosSubtable::ChainContext(s) => Subtable::Chain(s),
            _ => Subtable::Other,
        })
    }
}

/// Subtable `pos` of a lookup as [`rules`] reads it.
fn rules_subtable<'a>(
    plan: &ShapePlan<'a>,
    lc: &LazyLayoutCache,
    table: usize,
    sub_start: usize,
    pos: u32,
) -> Option<Subtable<'a>> {
    rules_subtable_from_slice(plan, &lc.subtables, table, sub_start, pos)
}

#[inline]
fn class_def_from_slice<'a>(raw_bytes: Option<&'a [u8]>, off: u32, len: u32) -> ClassDef<'a> {
    if len == 0 {
        return ClassDef::empty();
    }
    match raw_bytes
        .and_then(|b| b.get(off as usize..(off as usize).wrapping_add(len as usize)))
        .and_then(|s| ClassDef::new(s).ok())
    {
        Some(cd) => cd,
        None => ClassDef::empty(),
    }
}

#[inline]
fn class_of_meta(
    raw_bytes: Option<&[u8]>,
    class_defs: &[((usize, usize), Option<super::pair_index::ClassValues>)],
    cd_idx: Option<u16>,
    off: u32,
    len: u32,
    glyph: GlyphId,
) -> u32 {
    if let Some(idx) = cd_idx
        && let Some(cv) = class_defs.get(idx as usize).and_then(|(_, v)| v.as_ref())
    {
        return cv.get(glyph);
    }
    class_def_from_slice(raw_bytes, off, len).get(glyph)
}

fn whole_covers_by_context_id(
    subtables: &[super::context_index::ContextSubtable],
    slots: &[u32],
    entries: &[crate::buffer::LazyCoverageEntry],
    gsub_bytes: Option<&[u8]>,
    gpos_bytes: Option<&[u8]>,
    id: super::context_index::ContextSubtableId,
    side: Side,
) -> Option<bool> {
    let check_slot = |arr: &[u32], at: usize, glyph: Option<GlyphId>| -> Option<bool> {
        if at >= arr.len() {
            return Some(true);
        }
        let Some(g) = glyph else {
            return Some(false);
        };
        let slot = *arr.get(at)?;
        Some(crate::buffer::context_covers_in(
            entries, slot, g, gsub_bytes, gpos_bytes,
        ))
    };
    if let Some(seq) = crate::buffer::context_sequence_in(subtables, slots, id) {
        return match side {
            Side::Next(depth, g) => check_slot(seq, usize::from(depth).wrapping_add(1), g),
            Side::Prev(..) => None,
        };
    }
    if let Some((bt, inp, la)) = crate::buffer::context_chained_in(subtables, slots, id) {
        return match side {
            Side::Prev(depth, g) => check_slot(bt, usize::from(depth), g),
            Side::Next(depth, g) => {
                let at = usize::from(depth).wrapping_add(1);
                match at.checked_sub(inp.len()) {
                    Some(past) => check_slot(la, past, g),
                    None => check_slot(inp, at, g),
                }
            }
        };
    }
    if let Some((bt, la)) = crate::buffer::context_reverse_chain_in(subtables, slots, id) {
        return match side {
            Side::Prev(depth, g) => check_slot(bt, usize::from(depth), g),
            Side::Next(depth, g) => check_slot(la, usize::from(depth), g),
        };
    }
    None
}

/// Lists the rules of a lookup at `glyph`.
#[cold]
#[inline(never)]
fn add_rules(
    plan: &ShapePlan<'_>,
    lc: &mut LazyLayoutCache,
    table: usize,
    index: usize,
    (sub_start, sub_len): (usize, usize),
    glyph: u32,
    key: u64,
) -> Option<rules::List> {
    let bytes = if table == GSUB {
        plan.layout.gsub.raw_bytes
    } else {
        plan.layout.gpos.raw_bytes
    }?;
    let (at, len) = candidates(plan, lc, table, index, (sub_start, sub_len), glyph)?;
    let candidates = &lc.candidates;
    let subtables_cache = &lc.subtables;
    let subtables = (at..at.wrapping_add(len)).filter_map(|i| {
        let one = candidates.get(i)?;
        let s = match one.kind {
            CandidateKind::Single => Subtable::Single(one.value),
            CandidateKind::Other => {
                rules_subtable_from_slice(plan, subtables_cache, table, sub_start, one.subtable)
                    .unwrap_or(Subtable::Other)
            }
        };
        Some((one.subtable, one.value, s))
    });
    lc.rules.add(key, GlyphId(glyph), bytes, subtables)
}

/// Finds which rules of `list` a neighbour leaves.
#[cold]
#[inline(never)]
fn add_rules_mask(
    plan: &ShapePlan<'_>,
    lc: &mut LazyLayoutCache,
    table: usize,
    sub_start: usize,
    list: rules::List,
    side: Side,
) -> Option<rules::Mask> {
    let gsub_bytes = plan.layout.gsub.raw_bytes;
    let gpos_bytes = plan.layout.gpos.raw_bytes;
    let bytes = if table == GSUB {
        gsub_bytes
    } else {
        gpos_bytes
    }?;
    let rules = &mut lc.rules;
    let subtables = &lc.subtables;
    let rule_class_metas = &lc.rule_class_metas;
    let class_defs = &lc.class_defs;
    let context_subtables = &lc.context_subtables;
    let context_slots = &lc.context_slots;
    let context_entries = &lc.context_entries;
    let neighbour = |pos: u16, side: Side| -> Option<(Option<u32>, Option<u32>)> {
        let sub = subtables.get(sub_start.wrapping_add(usize::from(pos)))?;
        let rm = sub.rule_meta;
        if rm == crate::buffer::RULE_META_GLYPHS {
            let (Side::Prev(_, glyph) | Side::Next(_, glyph)) = side;
            let id = glyph.map(|g| g.0);
            return Some((id, id));
        }
        if let Some(meta_idx) = rm.checked_sub(crate::buffer::RULE_META_CLASSES_BASE)
            && let Some(meta) = rule_class_metas.get(meta_idx as usize)
        {
            let (Side::Prev(_, glyph) | Side::Next(_, glyph)) = side;
            let Some(g) = glyph else {
                return Some((None, None));
            };
            return match side {
                Side::Prev(..) => {
                    let cls = class_of_meta(
                        Some(bytes),
                        class_defs,
                        meta.bt_cd_idx,
                        meta.bt_off,
                        meta.bt_len,
                        g,
                    );
                    Some((Some(cls), None))
                }
                Side::Next(..) => {
                    let in_cls = class_of_meta(
                        Some(bytes),
                        class_defs,
                        meta.in_cd_idx,
                        meta.in_off,
                        meta.in_len,
                        g,
                    );
                    let la_cls = if meta.la_cd_idx.is_some() && meta.la_cd_idx == meta.in_cd_idx {
                        in_cls
                    } else {
                        class_of_meta(
                            Some(bytes),
                            class_defs,
                            meta.la_cd_idx,
                            meta.la_off,
                            meta.la_len,
                            g,
                        )
                    };
                    Some((Some(in_cls), Some(la_cls)))
                }
            };
        }
        rules_subtable_from_slice(plan, subtables, table, sub_start, u32::from(pos))
            .map(|s| rules::Asks::ids_from_subtable(&s, side))
    };
    let whole = |pos: u16, side: Side| -> Option<bool> {
        let sub = subtables.get(sub_start.wrapping_add(usize::from(pos)))?;
        if let Some(id) = sub.context_id {
            return whole_covers_by_context_id(
                context_subtables,
                context_slots,
                context_entries,
                gsub_bytes,
                gpos_bytes,
                id,
                side,
            );
        }
        rules_subtable_from_slice(plan, subtables, table, sub_start, u32::from(pos))
            .and_then(|s| rules::whole_covers(&s, side))
    };
    rules.add_mask_with(list, side, bytes, neighbour, whole)
}

#[inline(never)]
fn ab1_maybe_compile<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    sub_start: usize,
    subtable: u16,
    set_index: u16,
) -> Option<u32> {
    let sc_idx = sub_start.wrapping_add(usize::from(subtable));
    let set_idx = usize::from(set_index);
    let sub = {
        let lc = c.buffer.lazy_cache.as_deref()?;
        rules_subtable(c.plan, lc, c.table, sub_start, u32::from(subtable))?
    };
    let rules::Subtable::Chain(ChainedSequenceContext::Classes {
        backtrack_class_def,
        input_class_def,
        lookahead_class_def,
        rule_sets,
        ..
    }) = sub
    else {
        return None;
    };
    let set_count = rule_sets.len();
    if set_idx >= set_count {
        return None;
    }
    if set_count > super::context_trie::MAX_AB1_SETS_PER_SUBTABLE {
        if let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
            && let Some(sc) = lc.subtables.get_mut(sc_idx)
        {
            sc.ab1_len = super::context_trie::AB1_DISABLED;
        }
        return None;
    }
    let shape_count = c.buffer.shape_count;
    let slot_idx = {
        let lc = c.buffer.lazy_cache.as_deref_mut()?;
        let sc = lc.subtables.get_mut(sc_idx)?;
        if sc.ab1_len == super::context_trie::AB1_DISABLED {
            return None;
        }
        if sc.ab1_len == 0 {
            let off = lc.ab1.slots.len();
            if off
                .checked_add(set_count)
                .is_none_or(|n| n > super::context_trie::MAX_AB1_SLOTS)
            {
                sc.ab1_len = super::context_trie::AB1_DISABLED;
                return None;
            }
            let (Ok(off_u32), Ok(len_u32)) = (u32::try_from(off), u32::try_from(set_count)) else {
                sc.ab1_len = super::context_trie::AB1_DISABLED;
                return None;
            };
            lc.ab1.slots.resize(off.saturating_add(set_count), 0);
            sc.ab1_off = off_u32;
            sc.ab1_len = len_u32;
        }
        if set_idx >= sc.ab1_len as usize {
            return None;
        }
        let slot_idx = (sc.ab1_off as usize).wrapping_add(set_idx);
        let cur = lc.ab1.slots.get_mut(slot_idx)?;
        if shape_count == 0 {
            let next = cur.saturating_add(1);
            *cur = next;
            if next < super::context_trie::AB1_COLD_COMPILE_HITS {
                return None;
            }
        }
        slot_idx
    };

    let Ok(Some(set)) = rule_sets.get(set_idx) else {
        if let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
            && let Some(slot) = lc.ab1.slots.get_mut(slot_idx)
        {
            *slot = super::context_trie::AB1_UNSUPPORTED;
        }
        return None;
    };
    let (bt_cd_idx, in_cd_idx, la_cd_idx) = {
        let lc = c.buffer.lazy_cache.as_deref_mut()?;
        let meta = lc
            .subtables
            .get(sc_idx)
            .and_then(|sc| {
                sc.rule_meta
                    .checked_sub(crate::buffer::RULE_META_CLASSES_BASE)
            })
            .and_then(|idx| lc.rule_class_metas.get(idx as usize))
            .copied();
        match meta {
            Some(m) => (m.bt_cd_idx, m.in_cd_idx, m.la_cd_idx),
            None => (
                lc.ensure_class_def(&backtrack_class_def),
                lc.ensure_class_def(&input_class_def),
                lc.ensure_class_def(&lookahead_class_def),
            ),
        }
    };
    let raw_bytes = if c.table == GSUB {
        c.plan.layout.gsub.raw_bytes
    } else {
        c.plan.layout.gpos.raw_bytes
    };
    let lc = c.buffer.lazy_cache.as_deref_mut()?;
    let compiled = lc
        .ab1
        .try_compile_chain_lut2d(
            raw_bytes,
            &set,
            bt_cd_idx,
            backtrack_class_def.data().is_empty(),
            la_cd_idx,
            lookahead_class_def.data().is_empty(),
        )
        .or_else(|| {
            lc.ab1.try_compile_chain_fore_trie(
                raw_bytes,
                &set,
                in_cd_idx,
                input_class_def.data().is_empty(),
                la_cd_idx,
                lookahead_class_def.data().is_empty(),
                super::context_trie::MIN_FORE_TRIE_RULES,
            )
        });

    let tag = compiled.unwrap_or(super::context_trie::AB1_UNSUPPORTED);
    if let Some(slot) = lc.ab1.slots.get_mut(slot_idx) {
        *slot = tag;
    }
    compiled
}

#[inline(never)]
fn apply_ab1_lut2d<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    lut_idx: u32,
    subtable: u16,
) -> Option<bool> {
    let lut = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.ab1.luts.get(lut_idx as usize))
        .copied()?;
    let has_di = (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) != 0;
    let lprops = c.lookup_props;
    if lprops != 0 {
        c.prepare_mark_set_if_needed();
    }
    let idx = c.buffer.idx;
    let len = c.buffer.len;
    let bl = c.buffer.backtrack_len();
    let per_syl = c.table == GSUB && c.per_syllable;
    if has_di {
        c.ensure_iter_context();
    }
    let ctx_ignore_zwnj = c.iter_context.ignore_zwnj;
    let ctx_ignore_zwj = c.iter_context.ignore_zwj;
    let ctx_ignore_hidden = c.iter_context.ignore_hidden;
    let simple_fast = lprops == 0 && !per_syl && !has_di;
    let gdef = &c.plan.layout.gdef;

    let b = &mut *c.buffer;
    let links = &mut b.skip_links;
    let soa = &b.soa;
    let out_soa = if b.have_separate_output {
        &b.out_soa
    } else {
        &b.soa
    };
    let lc = b.lazy_cache.as_deref()?;
    let mark_pages = Some(&lc.mark_pages);

    let syl = if per_syl {
        soa.syllables.get(idx).copied().unwrap_or(0)
    } else {
        0
    };
    let syl_limit = if per_syl && syl != 0 && !has_di {
        let mut k = idx.wrapping_add(1);
        let syls = soa.syllables.get(..len).unwrap_or_default();
        while k < len && syls.get(k).copied() == Some(syl) {
            k = k.wrapping_add(1);
        }
        k
    } else {
        len
    };

    let (cp_a, cp_b, start_index, end_index) = match lut.kind {
        super::context_trie::Lut2dKind::La2 => {
            let (p1, p2) = if simple_fast {
                let p1 = idx.wrapping_add(1);
                let p2 = idx.wrapping_add(2);
                if p2 >= len {
                    return Some(false);
                }
                if soa.masks.get(p1).copied().unwrap_or(0) == 0
                    || soa.masks.get(p2).copied().unwrap_or(0) == 0
                {
                    return Some(false);
                }
                (p1, p2)
            } else {
                let n1 = idx.wrapping_add(1);
                if n1 >= syl_limit {
                    return Some(false);
                }
                let Some(p1) = step_fore_kept(gdef, mark_pages, lprops, n1, syl_limit, soa, links)
                else {
                    return Some(false);
                };
                if has_di
                    && may_skip_kept_flags(
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        soa,
                        p1,
                    ) == Skip::Maybe
                {
                    return None;
                }
                let syl_ok1 = !has_di
                    || !per_syl
                    || syl == 0
                    || soa.syllables.get(p1).copied().unwrap_or(0) == syl;
                if !syl_ok1 || soa.masks.get(p1).copied().unwrap_or(0) == 0 {
                    return Some(false);
                }
                let n2 = p1.wrapping_add(1);
                if n2 >= syl_limit {
                    return Some(false);
                }
                let Some(p2) = step_fore_kept(gdef, mark_pages, lprops, n2, syl_limit, soa, links)
                else {
                    return Some(false);
                };
                if has_di
                    && may_skip_kept_flags(
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        soa,
                        p2,
                    ) == Skip::Maybe
                {
                    return None;
                }
                let syl_ok2 = !has_di
                    || !per_syl
                    || syl == 0
                    || soa.syllables.get(p2).copied().unwrap_or(0) == syl;
                if !syl_ok2 || soa.masks.get(p2).copied().unwrap_or(0) == 0 {
                    return Some(false);
                }
                (p1, p2)
            };
            (
                soa.codepoints.get(p1).copied().unwrap_or(0),
                soa.codepoints.get(p2).copied().unwrap_or(0),
                bl,
                p2.wrapping_add(1),
            )
        }
        super::context_trie::Lut2dKind::Bt1La1 => {
            let (p0, n0) = if simple_fast {
                if bl == 0 || idx.wrapping_add(1) >= len {
                    return Some(false);
                }
                let p0 = bl.wrapping_sub(1);
                let n0 = idx.wrapping_add(1);
                if out_soa.masks.get(p0).copied().unwrap_or(0) == 0
                    || soa.masks.get(n0).copied().unwrap_or(0) == 0
                {
                    return Some(false);
                }
                (p0, n0)
            } else {
                if bl == 0 || idx.wrapping_add(1) >= syl_limit {
                    return Some(false);
                }
                let Some(p0) =
                    step_back_kept(gdef, mark_pages, lprops, bl.wrapping_sub(1), out_soa, links)
                else {
                    return Some(false);
                };
                if has_di
                    && may_skip_kept_flags(
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        out_soa,
                        p0,
                    ) == Skip::Maybe
                {
                    return None;
                }
                let syl_ok =
                    !per_syl || syl == 0 || out_soa.syllables.get(p0).copied().unwrap_or(0) == syl;
                if !syl_ok || out_soa.masks.get(p0).copied().unwrap_or(0) == 0 {
                    return Some(false);
                }
                let Some(n0) = step_fore_kept(
                    gdef,
                    mark_pages,
                    lprops,
                    idx.wrapping_add(1),
                    syl_limit,
                    soa,
                    links,
                ) else {
                    return Some(false);
                };
                if has_di
                    && may_skip_kept_flags(
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        soa,
                        n0,
                    ) == Skip::Maybe
                {
                    return None;
                }
                let syl_ok_n = !has_di
                    || !per_syl
                    || syl == 0
                    || soa.syllables.get(n0).copied().unwrap_or(0) == syl;
                if !syl_ok_n || soa.masks.get(n0).copied().unwrap_or(0) == 0 {
                    return Some(false);
                }
                (p0, n0)
            };
            (
                out_soa.codepoints.get(p0).copied().unwrap_or(0),
                soa.codepoints.get(n0).copied().unwrap_or(0),
                p0,
                n0.wrapping_add(1),
            )
        }
        super::context_trie::Lut2dKind::Bt2 => {
            let (p0, p1) = if simple_fast {
                if bl < 2 {
                    return Some(false);
                }
                let p0 = bl.wrapping_sub(1);
                let p1 = bl.wrapping_sub(2);
                if out_soa.masks.get(p0).copied().unwrap_or(0) == 0
                    || out_soa.masks.get(p1).copied().unwrap_or(0) == 0
                {
                    return Some(false);
                }
                (p0, p1)
            } else {
                if bl < 2 {
                    return Some(false);
                }
                let Some(p0) =
                    step_back_kept(gdef, mark_pages, lprops, bl.wrapping_sub(1), out_soa, links)
                else {
                    return Some(false);
                };
                if has_di
                    && may_skip_kept_flags(
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        out_soa,
                        p0,
                    ) == Skip::Maybe
                {
                    return None;
                }
                let syl_ok0 =
                    !per_syl || syl == 0 || out_soa.syllables.get(p0).copied().unwrap_or(0) == syl;
                if !syl_ok0 || out_soa.masks.get(p0).copied().unwrap_or(0) == 0 {
                    return Some(false);
                }
                if p0 == 0 {
                    return Some(false);
                }
                let Some(p1) =
                    step_back_kept(gdef, mark_pages, lprops, p0.wrapping_sub(1), out_soa, links)
                else {
                    return Some(false);
                };
                if has_di
                    && may_skip_kept_flags(
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        out_soa,
                        p1,
                    ) == Skip::Maybe
                {
                    return None;
                }
                let syl_ok1 =
                    !per_syl || syl == 0 || out_soa.syllables.get(p1).copied().unwrap_or(0) == syl;
                if !syl_ok1 || out_soa.masks.get(p1).copied().unwrap_or(0) == 0 {
                    return Some(false);
                }
                (p0, p1)
            };
            (
                out_soa.codepoints.get(p0).copied().unwrap_or(0),
                out_soa.codepoints.get(p1).copied().unwrap_or(0),
                p1,
                idx.wrapping_add(1),
            )
        }
    };

    let cls_a = super::context_trie::ab1_class_of(&lc.class_defs, lut.a_cd_idx, cp_a);
    let cls_b = super::context_trie::ab1_class_of(&lc.class_defs, lut.b_cd_idx, cp_b);
    if cls_a >= usize::from(lut.a_len) || cls_b >= usize::from(lut.b_len) {
        return Some(false);
    }
    let cell_idx = (lut.cells_start as usize)
        .wrapping_add(cls_a.wrapping_mul(usize::from(lut.b_len)))
        .wrapping_add(cls_b);
    let rule_rel = lc.ab1.lut_cells.get(cell_idx).copied()?;
    if rule_rel == u16::MAX {
        return Some(false);
    }
    let rule = lc
        .ab1
        .rules
        .get((lut.rules_start as usize).wrapping_add(usize::from(rule_rel)))
        .copied()?;

    let raw_bytes = if c.table == GSUB {
        c.plan.layout.gsub.raw_bytes
    } else {
        c.plan.layout.gpos.raw_bytes
    };
    let records = if rule.rec_bytes == 0 {
        LookupRecords::from_bytes(&[])
    } else {
        lookup_records_slice(raw_bytes, rule.rec_off, u32::from(rule.rec_bytes))?
    };
    c.subtable_index = Some(usize::from(subtable));
    c.buffer
        .unsafe_to_break_from_outbuffer(start_index, end_index);
    let mut positions = [idx];
    apply_lookup_from_slice(
        c,
        1,
        LookupSource::Slice(records),
        idx.wrapping_add(1),
        &mut positions,
    );
    Some(true)
}

struct Ab1TrieSearch<'a> {
    gdef: &'a super::Gdef<'a>,
    mark_pages: Option<&'a super::MarkSetPages>,
    soa: &'a SoaColumns,
    links: &'a mut SkipLinks,
    lc: &'a LazyLayoutCache,
    trie: super::context_trie::Ab1Trie,
    lprops: u32,
    syl_limit: usize,
    in_mask: u32,
    syl: u8,
    per_syl: bool,
    has_di: bool,
    ctx_ignore_zwnj: bool,
    ctx_ignore_zwj: bool,
    ctx_ignore_hidden: bool,
    in_ignore_zwnj: bool,
    in_ignore_zwj: bool,
    in_ignore_hidden: bool,
    in_pos: [u32; super::context_trie::AB1_CAP + 1],
    in_sym: [u16; super::context_trie::AB1_CAP],
    in_ready: u16,
    in_fail: u16,
    la_pos: [u32; super::context_trie::AB1_CAP],
    la_sym: [u16; super::context_trie::AB1_CAP],
    la_ready: u16,
    la_fail: u16,
    la_in_done: u8,
    saw_skip_maybe: bool,
    best_rule: u16,
    best_in_len: u8,
    best_in_end: usize,
    best_end: usize,
}

impl<'a> Ab1TrieSearch<'a> {
    #[inline(always)]
    fn find_edge(
        edges: &[super::context_trie::Ab1Edge],
        sym: u16,
    ) -> Option<super::context_trie::Ab1Edge> {
        if edges.len() <= 8 {
            for &e in edges {
                if e.sym == sym {
                    return Some(e);
                }
                if e.sym > sym {
                    break;
                }
            }
            None
        } else {
            let idx = edges.binary_search_by_key(&sym, |e| e.sym).ok()?;
            edges.get(idx).copied()
        }
    }

    fn ensure_in(&mut self, step: u8) -> Option<(usize, u16)> {
        let s = usize::from(step);
        if s >= super::context_trie::AB1_CAP {
            return None;
        }
        let bit = 1u16 << s;
        if (self.in_ready & bit) != 0 {
            let p = self.in_pos.get(s.wrapping_add(1)).copied()? as usize;
            let sym = self.in_sym.get(s).copied()?;
            return Some((p, sym));
        }
        if (self.in_fail & bit) != 0 {
            return None;
        }
        let prev = self.in_pos.get(s).copied()? as usize;
        let next = prev.wrapping_add(1);
        if next >= self.syl_limit {
            self.in_fail |= bit;
            return None;
        }
        let Some(p) = step_fore_kept(
            self.gdef,
            self.mark_pages,
            self.lprops,
            next,
            self.syl_limit,
            self.soa,
            self.links,
        ) else {
            self.in_fail |= bit;
            return None;
        };
        if self.has_di
            && may_skip_kept_flags(
                self.in_ignore_zwnj,
                self.in_ignore_zwj,
                self.in_ignore_hidden,
                self.soa,
                p,
            ) == Skip::Maybe
        {
            self.saw_skip_maybe = true;
            return None;
        }
        if self.has_di
            && self.per_syl
            && self.syl != 0
            && self.soa.syllables.get(p).copied().unwrap_or(0) != self.syl
        {
            self.in_fail |= bit;
            return None;
        }
        if (self.soa.masks.get(p).copied().unwrap_or(0) & self.in_mask) == 0 {
            self.in_fail |= bit;
            return None;
        }
        let lp = self.soa.lig_props_at(p);
        if (lp >> 5) != 0 && (lp & crate::buffer::IS_LIG_BASE) == 0 && (lp & 0x0F) != 0 {
            self.in_fail |= bit;
            return None;
        }
        let cp = self.soa.codepoints.get(p).copied().unwrap_or(0);
        let sym_usize =
            super::context_trie::ab1_class_of(&self.lc.class_defs, self.trie.in_cd_idx, cp);
        let Ok(sym) = u16::try_from(sym_usize) else {
            self.in_fail |= bit;
            return None;
        };
        let Ok(p_u32) = u32::try_from(p) else {
            self.in_fail |= bit;
            return None;
        };
        if let Some(slot) = self.in_pos.get_mut(s.wrapping_add(1)) {
            *slot = p_u32;
        }
        if let Some(slot) = self.in_sym.get_mut(s) {
            *slot = sym;
        }
        self.in_ready |= bit;
        Some((p, sym))
    }

    fn ensure_la(&mut self, in_done: u8, step: u8) -> Option<(usize, u16)> {
        let s = usize::from(step);
        if s >= super::context_trie::AB1_CAP {
            return None;
        }
        if self.la_in_done != in_done {
            self.la_in_done = in_done;
            self.la_ready = 0;
            self.la_fail = 0;
        }
        let bit = 1u16 << s;
        if (self.la_ready & bit) != 0 {
            let p = self.la_pos.get(s).copied()? as usize;
            let sym = self.la_sym.get(s).copied()?;
            return Some((p, sym));
        }
        if (self.la_fail & bit) != 0 {
            return None;
        }
        for k in 0..=s {
            let kbit = 1u16 << k;
            if (self.la_ready & kbit) != 0 {
                continue;
            }
            if (self.la_fail & kbit) != 0 {
                self.la_fail |= bit;
                return None;
            }
            let prev = if k == 0 {
                self.in_pos.get(usize::from(in_done)).copied()? as usize
            } else {
                self.la_pos.get(k.wrapping_sub(1)).copied()? as usize
            };
            let next = prev.wrapping_add(1);
            if next >= self.syl_limit {
                self.la_fail |= bit | kbit;
                return None;
            }
            let Some(p) = step_fore_kept(
                self.gdef,
                self.mark_pages,
                self.lprops,
                next,
                self.syl_limit,
                self.soa,
                self.links,
            ) else {
                self.la_fail |= bit | kbit;
                return None;
            };
            if self.has_di
                && may_skip_kept_flags(
                    self.ctx_ignore_zwnj,
                    self.ctx_ignore_zwj,
                    self.ctx_ignore_hidden,
                    self.soa,
                    p,
                ) == Skip::Maybe
            {
                self.saw_skip_maybe = true;
                return None;
            }
            if self.has_di
                && self.per_syl
                && self.syl != 0
                && self.soa.syllables.get(p).copied().unwrap_or(0) != self.syl
            {
                self.la_fail |= bit | kbit;
                return None;
            }
            if self.soa.masks.get(p).copied().unwrap_or(0) == 0 {
                self.la_fail |= bit | kbit;
                return None;
            }
            let cp = self.soa.codepoints.get(p).copied().unwrap_or(0);
            let sym_usize =
                super::context_trie::ab1_class_of(&self.lc.class_defs, self.trie.la_cd_idx, cp);
            let Ok(sym) = u16::try_from(sym_usize) else {
                self.la_fail |= bit | kbit;
                return None;
            };
            let Ok(p_u32) = u32::try_from(p) else {
                self.la_fail |= bit | kbit;
                return None;
            };
            if let Some(slot) = self.la_pos.get_mut(k) {
                *slot = p_u32;
            }
            if let Some(slot) = self.la_sym.get_mut(k) {
                *slot = sym;
            }
            self.la_ready |= kbit;
        }
        let p = self.la_pos.get(s).copied()? as usize;
        let sym = self.la_sym.get(s).copied()?;
        Some((p, sym))
    }

    #[inline(always)]
    fn record_match(
        &mut self,
        rule_idx: u16,
        in_done: u8,
        la_done: u8,
        last_in_end: usize,
        last_la_pos: usize,
    ) {
        if rule_idx >= self.best_rule {
            return;
        }
        self.best_rule = rule_idx;
        self.best_in_len = in_done;
        self.best_in_end = last_in_end;
        self.best_end = if la_done == 0 {
            last_in_end
        } else {
            last_la_pos.wrapping_add(1)
        };
    }

    #[inline(always)]
    fn subtree_min_rule(&self, node_or_leaf: u32) -> u16 {
        if node_or_leaf == u32::MAX {
            u16::MAX
        } else if (node_or_leaf & super::context_trie::TRIE_LEAF_BIT) != 0 {
            u16::try_from(node_or_leaf & !super::context_trie::TRIE_LEAF_BIT).unwrap_or(u16::MAX)
        } else {
            self.lc
                .ab1
                .nodes
                .get(node_or_leaf as usize)
                .map_or(u16::MAX, |n| n.min_rule)
        }
    }

    fn search(
        &mut self,
        node_or_leaf: u32,
        in_done: u8,
        la_done: u8,
        last_in_end: usize,
        last_la_pos: usize,
    ) {
        if self.saw_skip_maybe || node_or_leaf == u32::MAX {
            return;
        }
        if (node_or_leaf & super::context_trie::TRIE_LEAF_BIT) != 0 {
            let rule_idx = u16::try_from(node_or_leaf & !super::context_trie::TRIE_LEAF_BIT)
                .unwrap_or(u16::MAX);
            self.record_match(rule_idx, in_done, la_done, last_in_end, last_la_pos);
            return;
        }
        let Some(&node) = self.lc.ab1.nodes.get(node_or_leaf as usize) else {
            return;
        };
        if node.min_rule >= self.best_rule {
            return;
        }
        if node.min_term < self.best_rule {
            self.record_match(node.min_term, in_done, la_done, last_in_end, last_la_pos);
            if node.min_rule >= self.best_rule {
                return;
            }
        }
        let step_res = match node.axis {
            super::context_trie::AXIS_IN => self.ensure_in(node.step),
            super::context_trie::AXIS_LA => self.ensure_la(in_done, node.step),
            _ => None,
        };
        if self.saw_skip_maybe {
            return;
        }
        let edge_opt = step_res.and_then(|(pos, sym)| {
            let e_start = node.edge_start as usize;
            let e_end = e_start.wrapping_add(usize::from(node.edge_len));
            let edges = self.lc.ab1.edges.get(e_start..e_end)?;
            Self::find_edge(edges, sym).map(|e| (pos, e))
        });

        let fb_min = self.subtree_min_rule(node.fallback_node);
        let edge_min = edge_opt.map_or(u16::MAX, |(_, e)| e.min_rule);
        let run_edge = |this: &mut Self, pos: usize, edge: super::context_trie::Ab1Edge| {
            if edge.min_rule >= this.best_rule {
                return;
            }
            match node.axis {
                super::context_trie::AXIS_IN => {
                    this.search(
                        edge.child,
                        in_done.wrapping_add(1),
                        la_done,
                        pos.wrapping_add(1),
                        last_la_pos,
                    );
                }
                super::context_trie::AXIS_LA => {
                    this.search(
                        edge.child,
                        in_done,
                        la_done.wrapping_add(1),
                        last_in_end,
                        pos,
                    );
                }
                _ => {}
            }
        };
        let run_fb = |this: &mut Self, fb_node: u32, fb_min_rule: u16| {
            if fb_min_rule < this.best_rule {
                this.search(fb_node, in_done, la_done, last_in_end, last_la_pos);
            }
        };

        if let Some((pos, edge)) = edge_opt {
            if edge_min <= fb_min {
                run_edge(self, pos, edge);
                run_fb(self, node.fallback_node, fb_min);
            } else {
                run_fb(self, node.fallback_node, fb_min);
                run_edge(self, pos, edge);
            }
        } else {
            run_fb(self, node.fallback_node, fb_min);
        }
    }
}

#[inline(never)]
fn apply_ab1_trie<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    trie_idx: u32,
    subtable: u16,
) -> Option<bool> {
    let trie = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.ab1.tries.get(trie_idx as usize))
        .copied()?;
    let idx = c.buffer.idx;
    if trie.has_in && c.buffer.soa.lig_id_at(idx) != 0 {
        return None;
    }
    let has_di = (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) != 0;
    let lprops = c.lookup_props;
    if lprops != 0 {
        c.prepare_mark_set_if_needed();
    }
    let len = c.buffer.len;
    let Ok(idx_u32) = u32::try_from(idx) else {
        return None;
    };
    if u32::try_from(len).is_err() {
        return None;
    }
    let bl = c.buffer.backtrack_len();
    let per_syl = c.table == GSUB && c.per_syllable;
    if has_di {
        c.ensure_iter_context();
    }
    let ctx_ignore_zwnj = c.iter_context.ignore_zwnj;
    let ctx_ignore_zwj = c.iter_context.ignore_zwj;
    let ctx_ignore_hidden = c.iter_context.ignore_hidden;
    let in_ignore_zwnj = c.table == GPOS;
    let in_ignore_zwj = c.auto_zwj;
    let in_ignore_hidden = c.table == GPOS;
    let in_mask = c.lookup_mask;
    let gdef = &c.plan.layout.gdef;

    let (best_rule, best_in_len, best_in_end, best_end, in_pos_u32, saw_skip_maybe) = {
        let b = &mut *c.buffer;
        let links = &mut b.skip_links;
        let soa = &b.soa;
        let lc = b.lazy_cache.as_deref()?;
        let mark_pages = Some(&lc.mark_pages);
        let syl = if per_syl {
            soa.syllables.get(idx).copied().unwrap_or(0)
        } else {
            0
        };
        let syl_limit = if per_syl && syl != 0 && !has_di {
            let mut k = idx.wrapping_add(1);
            let syls = soa.syllables.get(..len).unwrap_or_default();
            while k < len && syls.get(k).copied() == Some(syl) {
                k = k.wrapping_add(1);
            }
            k
        } else {
            len
        };
        let mut in_pos = [0u32; super::context_trie::AB1_CAP + 1];
        if let Some(first) = in_pos.first_mut() {
            *first = idx_u32;
        }
        let mut search = Ab1TrieSearch {
            gdef,
            mark_pages,
            soa,
            links,
            lc,
            trie,
            lprops,
            syl_limit,
            in_mask,
            syl,
            per_syl,
            has_di,
            ctx_ignore_zwnj,
            ctx_ignore_zwj,
            ctx_ignore_hidden,
            in_ignore_zwnj,
            in_ignore_zwj,
            in_ignore_hidden,
            in_pos,
            in_sym: [0; super::context_trie::AB1_CAP],
            in_ready: 0,
            in_fail: 0,
            la_pos: [0; super::context_trie::AB1_CAP],
            la_sym: [0; super::context_trie::AB1_CAP],
            la_ready: 0,
            la_fail: 0,
            la_in_done: 0,
            saw_skip_maybe: false,
            best_rule: u16::MAX,
            best_in_len: 0,
            best_in_end: idx.wrapping_add(1),
            best_end: idx.wrapping_add(1),
        };
        search.search(trie.root, 0, 0, idx.wrapping_add(1), 0);
        (
            search.best_rule,
            search.best_in_len,
            search.best_in_end,
            search.best_end,
            search.in_pos,
            search.saw_skip_maybe,
        )
    };
    if saw_skip_maybe {
        return None;
    }
    if best_rule == u16::MAX {
        return Some(false);
    }
    let rule = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| {
            lc.ab1
                .rules
                .get((trie.rules_start as usize).wrapping_add(usize::from(best_rule)))
        })
        .copied()?;
    let raw_bytes = if c.table == GSUB {
        c.plan.layout.gsub.raw_bytes
    } else {
        c.plan.layout.gpos.raw_bytes
    };
    let records = if rule.rec_bytes == 0 {
        LookupRecords::from_bytes(&[])
    } else {
        lookup_records_slice(raw_bytes, rule.rec_off, u32::from(rule.rec_bytes))?
    };
    c.subtable_index = Some(usize::from(subtable));
    c.buffer.unsafe_to_break_from_outbuffer(bl, best_end);
    let count = usize::from(best_in_len).wrapping_add(1);
    let mut positions = [0usize; super::context_trie::AB1_CAP + 1];
    let pos_slice = positions.get_mut(..count)?;
    for (dst, &src) in pos_slice.iter_mut().zip(in_pos_u32.iter()) {
        *dst = src as usize;
    }
    apply_lookup_from_slice(
        c,
        count,
        LookupSource::Slice(records),
        best_in_end,
        pos_slice,
    );
    Some(true)
}

#[inline(never)]
fn try_ab1_dispatch<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    sub_start: usize,
    list: rules::List,
) -> Option<bool> {
    let slot_val = {
        let lc = c.buffer.lazy_cache.as_deref()?;
        let sc = lc
            .subtables
            .get(sub_start.wrapping_add(usize::from(list.subtable)))?;
        if sc.ab1_len == super::context_trie::AB1_DISABLED {
            return None;
        } else if sc.ab1_len == 0 {
            0
        } else if usize::from(list.set_index) >= sc.ab1_len as usize {
            return None;
        } else {
            lc.ab1
                .slots
                .get((sc.ab1_off as usize).wrapping_add(usize::from(list.set_index)))
                .copied()?
        }
    };
    let tag = match super::context_trie::Ab1Cache::decode_slot(slot_val) {
        super::context_trie::Ab1SlotState::Lut(idx) => {
            return apply_ab1_lut2d(c, idx, list.subtable);
        }
        super::context_trie::Ab1SlotState::Trie(idx) => {
            return apply_ab1_trie(c, idx, list.subtable);
        }
        super::context_trie::Ab1SlotState::Unsupported => return None,
        super::context_trie::Ab1SlotState::Pending => {
            ab1_maybe_compile(c, sub_start, list.subtable, list.set_index)?
        }
    };
    match super::context_trie::Ab1Cache::decode_slot(tag) {
        super::context_trie::Ab1SlotState::Lut(idx) => apply_ab1_lut2d(c, idx, list.subtable),
        super::context_trie::Ab1SlotState::Trie(idx) => apply_ab1_trie(c, idx, list.subtable),
        _ => None,
    }
}

/// Applies a lookup by the list of its rules that can start at the current
/// glyph; `None` when there is no list.
#[inline]
fn apply_by_rules<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
) -> Option<bool> {
    let plan = c.plan;
    let table = c.table;
    let key = rules::list_key(table, index, glyph)?;
    let lc = c.buffer.lazy_cache.as_deref_mut()?;
    let list = match lc.rules.list(key) {
        Some(list) => list,
        None => add_rules(plan, lc, table, index, subs, glyph, key)?,
    };
    if list.len == 0 {
        return Some(false);
    }
    if list.is_single_class_chain()
        && list.len >= super::context_trie::MIN_DISPATCH_RULES
        && let Some(applied) = try_ab1_dispatch(c, subs.0, list)
    {
        return Some(applied);
    }
    let mut masks = [rules::Mask::ALL; 4];
    if list.side_mask != 0 {
        const FAR: usize = 8;
        c.prepare_mark_set_if_needed();
        let props = c.lookup_props;
        let b = &mut *c.buffer;
        let has_di = b.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let deep = list.len > 16;
        let need_next = (list.side_mask & (rules::SIDE_NEXT0 | rules::SIDE_NEXT1)) != 0;
        let need_prev = (list.side_mask & (rules::SIDE_PREV0 | rules::SIDE_PREV1)) != 0;
        let from = b.idx.wrapping_add(1);
        let len = b.len;
        let (prev_soa, prev_end) = if !b.have_output {
            (&b.soa, b.idx)
        } else if b.have_separate_output {
            (&b.out_soa, b.out_len)
        } else {
            (&b.soa, b.out_len)
        };
        let lc = b.lazy_cache.as_deref_mut()?;
        let mut left = u64::MAX;

        if props == 0 && !has_di {
            if need_next {
                let s = if from < len {
                    Side::Next(
                        0,
                        Some(GlyphId(b.soa.codepoints.get(from).copied().unwrap_or(0))),
                    )
                } else {
                    Side::Next(0, None)
                };
                let m = lookup_side_mask(plan, lc, table, subs.0, list, s);
                left &= m.bits;
                if left == 0 {
                    return Some(false);
                }
                masks[0] = m;
            }
            if need_prev {
                let p0 = prev_end
                    .checked_sub(1)
                    .map(|i| GlyphId(prev_soa.codepoints.get(i).copied().unwrap_or(0)));
                let m = lookup_side_mask(plan, lc, table, subs.0, list, Side::Prev(0, p0));
                left &= m.bits;
                if left == 0 {
                    return Some(false);
                }
                masks[1] = m;
            }
            if deep {
                if (list.side_mask & rules::SIDE_NEXT1) != 0 {
                    let next1 = from.wrapping_add(1);
                    let n1 = if next1 < len {
                        Some(GlyphId(b.soa.codepoints.get(next1).copied().unwrap_or(0)))
                    } else {
                        None
                    };
                    let m = lookup_side_mask(plan, lc, table, subs.0, list, Side::Next(1, n1));
                    left &= m.bits;
                    if left == 0 {
                        return Some(false);
                    }
                    masks[2] = m;
                }
                if (list.side_mask & rules::SIDE_PREV1) != 0 {
                    let p1 = prev_end
                        .checked_sub(2)
                        .map(|i| GlyphId(prev_soa.codepoints.get(i).copied().unwrap_or(0)));
                    let m = lookup_side_mask(plan, lc, table, subs.0, list, Side::Prev(1, p1));
                    if (left & m.bits) == 0 {
                        return Some(false);
                    }
                    masks[3] = m;
                }
            }
        } else {
            let next_limit = len.min(from.saturating_add(FAR));
            let next_all = len.saturating_sub(from) <= FAR;
            let n0_next = if need_next {
                let (side, next_from) = scan_next_step(
                    plan, lc, props, has_di, &b.soa, from, next_limit, next_all, 0,
                );
                if let Some(s) = side {
                    let m = lookup_side_mask(plan, lc, table, subs.0, list, s);
                    left &= m.bits;
                    if left == 0 {
                        return Some(false);
                    }
                    masks[0] = m;
                }
                next_from
            } else {
                None
            };

            let prev_start = prev_end.saturating_sub(FAR);
            let prev_all = prev_end <= FAR;
            let p0_prev = if need_prev {
                let (side, next_end) = scan_prev_step(
                    plan, lc, props, has_di, prev_soa, prev_start, prev_end, prev_all, 0,
                );
                if let Some(s) = side {
                    let m = lookup_side_mask(plan, lc, table, subs.0, list, s);
                    left &= m.bits;
                    if left == 0 {
                        return Some(false);
                    }
                    masks[1] = m;
                }
                next_end
            } else {
                None
            };

            if deep {
                if (list.side_mask & rules::SIDE_NEXT1) != 0
                    && let Some(nf) = n0_next
                {
                    let (side, _) = scan_next_step(
                        plan, lc, props, has_di, &b.soa, nf, next_limit, next_all, 1,
                    );
                    if let Some(s) = side {
                        let m = lookup_side_mask(plan, lc, table, subs.0, list, s);
                        left &= m.bits;
                        if left == 0 {
                            return Some(false);
                        }
                        masks[2] = m;
                    }
                }
                if (list.side_mask & rules::SIDE_PREV1) != 0
                    && let Some(pe) = p0_prev
                {
                    let (side, _) = scan_prev_step(
                        plan, lc, props, has_di, prev_soa, prev_start, pe, prev_all, 1,
                    );
                    if let Some(s) = side {
                        let m = lookup_side_mask(plan, lc, table, subs.0, list, s);
                        if (left & m.bits) == 0 {
                            return Some(false);
                        }
                        masks[3] = m;
                    }
                }
            }
        }
    }
    if list.has_packed_classes() {
        if list.trie_fore_candidate()
            && (masks[0].bits & masks[1].bits & masks[2].bits & masks[3].bits).count_ones() >= 2
            && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0
            && let Some(applied) = try_packed_chain_trie(c, subs.0, glyph, list)
        {
            return Some(applied);
        }
        return Some(apply_packed_chain_units(
            c, index, subs, glyph, list, &masks,
        ));
    }
    if list.has_rule_classes() {
        return Some(apply_rule_classes_units(
            c, index, subs, glyph, list, &masks,
        ));
    }
    Some(apply_units(c, index, subs, glyph, list, &masks))
}

/// Tries the units of `list` with a bit in every mask, in order.
fn apply_units<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
    list: rules::List,
    masks: &[rules::Mask; 4],
) -> bool {
    let plan = c.plan;
    let table = c.table;
    let Some(bytes) = (if table == GSUB {
        plan.layout.gsub.raw_bytes
    } else {
        plan.layout.gpos.raw_bytes
    }) else {
        return false;
    };
    // Of a long list, the words left; else the units left are in one.
    let masks_and = masks[0].bits & masks[1].bits & masks[2].bits & masks[3].bits;
    let (mut words, mut bits) = if list.long() {
        (masks_and, 0)
    } else {
        (0, masks_and)
    };
    let mut win_slot: Option<NeighborWindow> = None;
    let may_share = list.contextual() && list.len > 1;
    let mut first = 0u32;
    loop {
        while bits == 0 {
            if words == 0 {
                return false;
            }
            let word = words.trailing_zeros();
            words &= words.wrapping_sub(1);
            first = word.wrapping_mul(64);
            bits = c
                .buffer
                .lazy_cache
                .as_deref()
                .map_or(0, |lc| lc.rules.word_and4(masks, word));
        }
        let i = first.wrapping_add(bits.trailing_zeros());
        bits &= bits.wrapping_sub(1);
        if i >= list.len {
            return false;
        }
        let Some(unit) = c
            .buffer
            .lazy_cache
            .as_deref()
            .and_then(|lc| lc.rules.unit(list, i))
        else {
            return false;
        };
        let win = if may_share
            && (win_slot.is_some() || bits != 0 || words != 0)
            && matches!(
                unit.kind,
                UnitKind::WholeContext
                    | UnitKind::WholeForwardContext
                    | UnitKind::ChainCoverages { .. }
                    | UnitKind::Rule(_)
                    | UnitKind::ChainRule(_)
                    | UnitKind::ChainRulePacked { .. }
            ) {
            Some(win_slot.get_or_insert_with(NeighborWindow::new))
        } else {
            None
        };
        if apply_one_unit(c, index, subs, glyph, bytes, unit, win) {
            return true;
        }
    }
}

const PACKED_BT_CAP: usize = 16;
const PACKED_FORE_CAP: usize = 16;
const NW_IN_LIG_ERR: u8 = 1 << 4;

#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_units_tail<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
    bytes: &'a [u8],
    list: rules::List,
    masks: &[rules::Mask; 4],
    mut words: u64,
    mut bits: u64,
    mut first: u32,
    mut unit: rules::Unit,
) -> bool {
    let mut win_slot: Option<NeighborWindow> = None;
    let may_share = list.contextual() && list.len > 1;
    loop {
        let win = if may_share
            && (win_slot.is_some() || bits != 0 || words != 0)
            && matches!(
                unit.kind,
                UnitKind::WholeContext
                    | UnitKind::WholeForwardContext
                    | UnitKind::ChainCoverages { .. }
                    | UnitKind::Rule(_)
                    | UnitKind::ChainRule(_)
                    | UnitKind::ChainRulePacked { .. }
            ) {
            Some(win_slot.get_or_insert_with(NeighborWindow::new))
        } else {
            None
        };
        if apply_one_unit(c, index, subs, glyph, bytes, unit, win) {
            return true;
        }
        while bits == 0 {
            if words == 0 {
                return false;
            }
            let word = words.trailing_zeros();
            words &= words.wrapping_sub(1);
            first = word.wrapping_mul(64);
            bits = c
                .buffer
                .lazy_cache
                .as_deref()
                .map_or(0, |lc| lc.rules.word_and4(masks, word));
        }
        let i = first.wrapping_add(bits.trailing_zeros());
        bits &= bits.wrapping_sub(1);
        if i >= list.len {
            return false;
        }
        let Some(next_unit) = c
            .buffer
            .lazy_cache
            .as_deref()
            .and_then(|lc| lc.rules.unit(list, i))
        else {
            return false;
        };
        unit = next_unit;
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PackedClassSource {
    Empty,
    Cached(u16),
    Raw(usize, usize),
}

struct PackedClassDef<'a> {
    src: PackedClassSource,
    raw: ClassDef<'a>,
}

impl<'a> PackedClassDef<'a> {
    #[inline(always)]
    fn empty() -> Self {
        Self {
            src: PackedClassSource::Empty,
            raw: ClassDef::empty(),
        }
    }

    #[inline(always)]
    fn same_source(&self, other: &Self) -> bool {
        self.src == other.src
    }

    #[inline(always)]
    fn class_of(
        &self,
        class_defs: &[((usize, usize), Option<super::pair_index::ClassValues>)],
        cp: u32,
    ) -> Option<u16> {
        match self.src {
            PackedClassSource::Empty => Some(0),
            PackedClassSource::Cached(idx) => {
                let cv = class_defs.get(idx as usize).and_then(|(_, v)| v.as_ref())?;
                u16::try_from(cv.get(GlyphId(cp))).ok()
            }
            PackedClassSource::Raw(..) => u16::try_from(self.raw.get(GlyphId(cp))).ok(),
        }
    }
}

fn resolve_packed_subtable<'a>(
    lc: &LazyLayoutCache,
    bytes: &'a [u8],
    sub_start: usize,
    subtable: u16,
) -> Option<(PackedClassDef<'a>, PackedClassDef<'a>, PackedClassDef<'a>)> {
    let sub = lc
        .subtables
        .get(sub_start.wrapping_add(usize::from(subtable)))?;
    let idx = sub
        .rule_meta
        .checked_sub(crate::buffer::RULE_META_CLASSES_BASE)?;
    let meta = lc.rule_class_metas.get(idx as usize)?;
    let resolve = |cd_idx: Option<u16>, off: u32, len: u32| -> PackedClassDef<'a> {
        if let Some(i) = cd_idx
            && lc
                .class_defs
                .get(i as usize)
                .is_some_and(|(_, v)| v.is_some())
        {
            return PackedClassDef {
                src: PackedClassSource::Cached(i),
                raw: ClassDef::empty(),
            };
        }
        if len == 0 {
            return PackedClassDef::empty();
        }
        PackedClassDef {
            src: PackedClassSource::Raw(off as usize, len as usize),
            raw: class_def_from_slice(Some(bytes), off, len),
        }
    };
    Some((
        resolve(meta.bt_cd_idx, meta.bt_off, meta.bt_len),
        resolve(meta.in_cd_idx, meta.in_off, meta.in_len),
        resolve(meta.la_cd_idx, meta.la_off, meta.la_len),
    ))
}

struct PackedChainCache {
    back_pos: [u32; PACKED_BT_CAP],
    back_cp: [u32; PACKED_BT_CAP],
    back_flags: [u8; PACKED_BT_CAP],
    back_cls: [u16; PACKED_BT_CAP],
    back_cls_ready: u16,
    back_len: usize,
    back_next_pos: usize,
    back_exhausted: bool,
    back_has_skip: bool,

    fore_pos: [u32; PACKED_FORE_CAP],
    fore_cp: [u32; PACKED_FORE_CAP],
    fore_flags: [u8; PACKED_FORE_CAP],
    fore_in_cls: [u16; PACKED_FORE_CAP],
    fore_la_cls: [u16; PACKED_FORE_CAP],
    fore_in_cls_ready: u16,
    fore_la_cls_ready: u16,
    fore_len: usize,
    fore_next_pos: usize,
    fore_syl_limit: usize,
    fore_syl: u8,
    fore_per_syl: bool,
    fore_exhausted: bool,
    fore_ctx_has_skip: bool,
    fore_in_has_skip: bool,
}

impl PackedChainCache {
    #[inline]
    fn new(idx: usize, len: usize, bl: usize, per_syl: bool, soa: &SoaColumns) -> Self {
        let fore_syl = soa.syllables.get(idx).copied().unwrap_or(0);
        let fore_syl_limit = if per_syl && fore_syl != 0 {
            let mut k = idx.wrapping_add(1);
            let syls = soa.syllables.get(..len).unwrap_or_default();
            while k < len && syls.get(k).copied() == Some(fore_syl) {
                k = k.wrapping_add(1);
            }
            k
        } else {
            len
        };
        let fore_next_pos = idx.wrapping_add(1);
        Self {
            back_pos: [0; PACKED_BT_CAP],
            back_cp: [0; PACKED_BT_CAP],
            back_flags: [0; PACKED_BT_CAP],
            back_cls: [0; PACKED_BT_CAP],
            back_cls_ready: 0,
            back_len: 0,
            back_next_pos: bl,
            back_exhausted: bl == 0,
            back_has_skip: false,

            fore_pos: [0; PACKED_FORE_CAP],
            fore_cp: [0; PACKED_FORE_CAP],
            fore_flags: [0; PACKED_FORE_CAP],
            fore_in_cls: [0; PACKED_FORE_CAP],
            fore_la_cls: [0; PACKED_FORE_CAP],
            fore_in_cls_ready: 0,
            fore_la_cls_ready: 0,
            fore_len: 0,
            fore_next_pos,
            fore_syl_limit,
            fore_syl,
            fore_per_syl: per_syl,
            fore_exhausted: fore_next_pos >= len,
            fore_ctx_has_skip: false,
            fore_in_has_skip: false,
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn ensure_back(
        &mut self,
        need: usize,
        simple_fast: bool,
        has_di: bool,
        props: u32,
        per_syl: bool,
        syl: u8,
        ignore_zwnj: bool,
        ignore_zwj: bool,
        ignore_hidden: bool,
        gdef: &super::Gdef<'_>,
        mark_pages: Option<&super::MarkSetPages>,
        out_soa: &SoaColumns,
        links: &mut SkipLinks,
    ) -> bool {
        let target = need.min(PACKED_BT_CAP);
        if self.back_len >= target {
            return true;
        }
        if self.back_exhausted {
            return false;
        }
        if simple_fast {
            while self.back_len < target {
                if self.back_next_pos == 0 {
                    self.back_exhausted = true;
                    return false;
                }
                let at = self.back_next_pos.wrapping_sub(1);
                let mask = out_soa.masks.get(at).copied().unwrap_or(0);
                let cp = out_soa.codepoints.get(at).copied().unwrap_or(0);
                let flags = if mask != 0 { NW_CTX_OK } else { 0 };
                let w = self.back_len;
                if let Some(slot) = self.back_pos.get_mut(w) {
                    *slot = u32::try_from(at).unwrap_or(u32::MAX);
                }
                if let Some(slot) = self.back_cp.get_mut(w) {
                    *slot = cp;
                }
                if let Some(slot) = self.back_flags.get_mut(w) {
                    *slot = flags;
                }
                self.back_len = w.wrapping_add(1);
                self.back_next_pos = at;
            }
            return true;
        }
        while self.back_len < target {
            let next_prev = self.back_next_pos;
            if next_prev == 0 {
                self.back_exhausted = true;
                return false;
            }
            let Some(entry) = step_back_win_entry(
                has_di,
                props,
                per_syl,
                syl,
                ignore_zwnj,
                ignore_zwj,
                ignore_hidden,
                gdef,
                mark_pages,
                out_soa,
                links,
                next_prev.wrapping_sub(1),
            ) else {
                self.back_exhausted = true;
                return false;
            };
            let w = self.back_len;
            if let Some(slot) = self.back_pos.get_mut(w) {
                *slot = u32::try_from(entry.pos).unwrap_or(u32::MAX);
            }
            if let Some(slot) = self.back_cp.get_mut(w) {
                *slot = entry.cp;
            }
            if let Some(slot) = self.back_flags.get_mut(w) {
                *slot = entry.flags;
            }
            self.back_len = w.wrapping_add(1);
            self.back_next_pos = entry.pos;
            self.back_has_skip |= (entry.flags & NW_CTX_SKIP) != 0;
        }
        true
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn ensure_fore(
        &mut self,
        need: usize,
        simple_fast: bool,
        has_di: bool,
        props: u32,
        in_mask: Mask,
        in_ignore_zwnj: bool,
        in_ignore_zwj: bool,
        in_ignore_hidden: bool,
        ctx_ignore_zwnj: bool,
        ctx_ignore_zwj: bool,
        ctx_ignore_hidden: bool,
        gdef: &super::Gdef<'_>,
        mark_pages: Option<&super::MarkSetPages>,
        soa: &SoaColumns,
        links: &mut SkipLinks,
        len: usize,
    ) -> bool {
        let target = need.min(PACKED_FORE_CAP);
        if self.fore_len >= target {
            return true;
        }
        if self.fore_exhausted {
            return false;
        }
        if simple_fast {
            while self.fore_len < target {
                let at = self.fore_next_pos;
                if at >= len {
                    self.fore_exhausted = true;
                    return false;
                }
                let mask = soa.masks.get(at).copied().unwrap_or(0);
                let cp = soa.codepoints.get(at).copied().unwrap_or(0);
                let mut flags = 0u8;
                if mask != 0 {
                    flags |= NW_CTX_OK;
                }
                if mask & in_mask != 0 {
                    flags |= NW_IN_OK;
                }
                let lp = soa.lig_props_at(at);
                if lp != 0
                    && (lp >> 5) != 0
                    && (lp & crate::buffer::IS_LIG_BASE) == 0
                    && (lp & 0x0F) != 0
                {
                    flags |= NW_IN_LIG_ERR;
                }
                let w = self.fore_len;
                if let Some(slot) = self.fore_pos.get_mut(w) {
                    *slot = u32::try_from(at).unwrap_or(u32::MAX);
                }
                if let Some(slot) = self.fore_cp.get_mut(w) {
                    *slot = cp;
                }
                if let Some(slot) = self.fore_flags.get_mut(w) {
                    *slot = flags;
                }
                self.fore_len = w.wrapping_add(1);
                self.fore_next_pos = at.wrapping_add(1);
            }
            return true;
        }
        while self.fore_len < target {
            let next_from = self.fore_next_pos;
            if next_from >= len {
                self.fore_exhausted = true;
                return false;
            }
            let Some(entry) = step_fore_win_entry(
                has_di,
                props,
                in_mask,
                self.fore_per_syl,
                self.fore_syl,
                self.fore_syl_limit,
                in_ignore_zwnj,
                in_ignore_zwj,
                in_ignore_hidden,
                ctx_ignore_zwnj,
                ctx_ignore_zwj,
                ctx_ignore_hidden,
                gdef,
                mark_pages,
                soa,
                links,
                next_from,
                len,
            ) else {
                self.fore_exhausted = true;
                return false;
            };
            let lp = soa.lig_props_at(entry.pos);
            let mut flags = entry.flags;
            if lp != 0
                && (lp >> 5) != 0
                && (lp & crate::buffer::IS_LIG_BASE) == 0
                && (lp & 0x0F) != 0
            {
                flags |= NW_IN_LIG_ERR;
            }
            let w = self.fore_len;
            if let Some(slot) = self.fore_pos.get_mut(w) {
                *slot = u32::try_from(entry.pos).unwrap_or(u32::MAX);
            }
            if let Some(slot) = self.fore_cp.get_mut(w) {
                *slot = entry.cp;
            }
            if let Some(slot) = self.fore_flags.get_mut(w) {
                *slot = flags;
            }
            self.fore_len = w.wrapping_add(1);
            self.fore_next_pos = entry.pos.wrapping_add(1);
            self.fore_ctx_has_skip |= (flags & NW_CTX_SKIP) != 0;
            self.fore_in_has_skip |= (flags & NW_IN_SKIP) != 0;
        }
        true
    }

    #[inline(always)]
    fn back_cls_at(
        &mut self,
        slot: usize,
        bt_cd: &PackedClassDef<'_>,
        class_defs: &[((usize, usize), Option<super::pair_index::ClassValues>)],
    ) -> Option<u16> {
        let bit = 1u16.wrapping_shl(u32::try_from(slot).ok()?);
        if (self.back_cls_ready & bit) != 0 {
            return self.back_cls.get(slot).copied();
        }
        let cp = self.back_cp.get(slot).copied()?;
        let cls = bt_cd.class_of(class_defs, cp)?;
        if let Some(dst) = self.back_cls.get_mut(slot) {
            *dst = cls;
        }
        self.back_cls_ready |= bit;
        Some(cls)
    }

    #[inline(always)]
    fn fore_in_cls_at(
        &mut self,
        slot: usize,
        in_cd: &PackedClassDef<'_>,
        class_defs: &[((usize, usize), Option<super::pair_index::ClassValues>)],
    ) -> Option<u16> {
        let bit = 1u16.wrapping_shl(u32::try_from(slot).ok()?);
        if (self.fore_in_cls_ready & bit) != 0 {
            return self.fore_in_cls.get(slot).copied();
        }
        let cp = self.fore_cp.get(slot).copied()?;
        let cls = in_cd.class_of(class_defs, cp)?;
        if let Some(dst) = self.fore_in_cls.get_mut(slot) {
            *dst = cls;
        }
        self.fore_in_cls_ready |= bit;
        Some(cls)
    }

    #[inline(always)]
    fn fore_la_cls_at(
        &mut self,
        slot: usize,
        la_cd: &PackedClassDef<'_>,
        class_defs: &[((usize, usize), Option<super::pair_index::ClassValues>)],
    ) -> Option<u16> {
        let bit = 1u16.wrapping_shl(u32::try_from(slot).ok()?);
        if (self.fore_la_cls_ready & bit) != 0 {
            return self.fore_la_cls.get(slot).copied();
        }
        let cp = self.fore_cp.get(slot).copied()?;
        let cls = la_cd.class_of(class_defs, cp)?;
        if let Some(dst) = self.fore_la_cls.get_mut(slot) {
            *dst = cls;
        }
        self.fore_la_cls_ready |= bit;
        Some(cls)
    }
}

struct PackedRuleWinner<'a> {
    subtable: u16,
    in_n: usize,
    in_used_skip: bool,
    start_index: usize,
    match_end: usize,
    end_index: usize,
    rec_bytes: &'a [u8],
}

#[inline(never)]
fn try_packed_chain_trie<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    sub_start: usize,
    glyph: u32,
    list: rules::List,
) -> Option<bool> {
    let first_unit = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.rules.unit(list, 0))?;
    let subtable = usize::from(first_unit.subtable);
    let (bt_cd_idx, in_cd_idx, la_cd_idx, sub) = {
        let lc = c.buffer.lazy_cache.as_deref()?;
        let sub = rules_subtable(
            c.plan,
            lc,
            c.table,
            sub_start,
            u32::from(first_unit.subtable),
        )?;
        let meta = lc
            .subtables
            .get(sub_start.wrapping_add(subtable))
            .and_then(|sc| {
                sc.rule_meta
                    .checked_sub(crate::buffer::RULE_META_CLASSES_BASE)
            })
            .and_then(|idx| lc.rule_class_metas.get(idx as usize))
            .copied();
        let (bt_cd, in_cd, la_cd) = match meta {
            Some(m) => (m.bt_cd_idx, m.in_cd_idx, m.la_cd_idx),
            None => (None, None, None),
        };
        (bt_cd, in_cd, la_cd, sub)
    };
    let rules::Subtable::Chain(ChainedSequenceContext::Classes {
        backtrack_class_def,
        input_class_def,
        lookahead_class_def,
        rule_sets,
        ..
    }) = sub
    else {
        return None;
    };
    let (bt_cd_idx, in_cd_idx, la_cd_idx) =
        if bt_cd_idx.is_some() || in_cd_idx.is_some() || la_cd_idx.is_some() {
            (bt_cd_idx, in_cd_idx, la_cd_idx)
        } else {
            c.buffer
                .lazy_cache
                .as_deref_mut()
                .map_or((None, None, None), |lc| {
                    (
                        lc.ensure_class_def(&backtrack_class_def),
                        lc.ensure_class_def(&input_class_def),
                        lc.ensure_class_def(&lookahead_class_def),
                    )
                })
        };
    let class = c.chain_class_with_idx(in_cd_idx, input_class_def, GlyphId(glyph));
    let m = RuleMatch::Classes {
        backtrack: backtrack_class_def,
        input: input_class_def,
        lookahead: lookahead_class_def,
        bt_cd_idx,
        in_cd_idx,
        la_cd_idx,
    };
    c.subtable_index = Some(subtable);
    try_chain_lazy_set::<false, true>(
        c,
        &rule_sets,
        usize::try_from(class).unwrap_or(usize::MAX),
        subtable,
        m,
        false,
    )
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_packed_chain_units<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
    list: rules::List,
    masks: &[rules::Mask; 4],
) -> bool {
    debug_assert!(
        !c.buffer
            .flags
            .contains(crate::BufferFlags::PRODUCE_UNSAFE_TO_CONCAT)
    );
    let plan = c.plan;
    let table = c.table;
    let Some(bytes) = (if table == GSUB {
        plan.layout.gsub.raw_bytes
    } else {
        plan.layout.gpos.raw_bytes
    }) else {
        return false;
    };
    let masks_and = masks[0].bits & masks[1].bits & masks[2].bits & masks[3].bits;
    let (mut words, mut bits) = if list.long() {
        (masks_and, 0)
    } else {
        (0, masks_and)
    };
    let mut first = 0u32;
    while bits == 0 {
        if words == 0 {
            return false;
        }
        let word = words.trailing_zeros();
        words &= words.wrapping_sub(1);
        first = word.wrapping_mul(64);
        bits = c
            .buffer
            .lazy_cache
            .as_deref()
            .map_or(0, |lc| lc.rules.word_and4(masks, word));
    }
    let i = first.wrapping_add(bits.trailing_zeros());
    bits &= bits.wrapping_sub(1);
    if i >= list.len {
        return false;
    }
    let Some(first_unit) = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.rules.unit(list, i))
    else {
        return false;
    };
    if !matches!(first_unit.kind, UnitKind::ChainRulePacked { width: 2, .. }) {
        return apply_units_tail(
            c, index, subs, glyph, bytes, list, masks, words, bits, first, first_unit,
        );
    }

    let idx = c.buffer.idx;
    let len = c.buffer.len;
    let bl = c.buffer.backtrack_len();
    if u32::try_from(len).is_err() || u32::try_from(bl).is_err() {
        return apply_units_tail(
            c, index, subs, glyph, bytes, list, masks, words, bits, first, first_unit,
        );
    }
    let lprops = c.lookup_props;
    if lprops != 0 {
        c.prepare_mark_set_if_needed();
    }
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let per_syl = c.table == GSUB && c.per_syllable;
    let simple_fast = lprops == 0 && !has_di && !per_syl;
    if !simple_fast {
        c.ensure_iter_context();
    }
    let in_mask = c.lookup_mask;
    let first_lig_id = c.buffer.soa.lig_props_at(idx) >> 5;
    let in_ignore_zwnj = c.table == GPOS;
    let in_ignore_zwj = c.auto_zwj;
    let in_ignore_hidden = c.table == GPOS;
    let ctx_ignore_zwnj = c.iter_context.ignore_zwnj;
    let ctx_ignore_zwj = c.iter_context.ignore_zwj;
    let ctx_ignore_hidden = c.iter_context.ignore_hidden;
    let gdef = &c.plan.layout.gdef;
    let soa = &c.buffer.soa;
    let out_soa = if c.buffer.have_separate_output {
        &c.buffer.out_soa
    } else {
        &c.buffer.soa
    };

    let mut cache = PackedChainCache::new(idx, len, bl, per_syl, soa);
    let mut win_in_slots = [0u8; PACKED_FORE_CAP];
    let mut unit = first_unit;
    let mut cur_subtable = u16::MAX;
    let mut cur_bt_cd = PackedClassDef::empty();
    let mut cur_in_cd = PackedClassDef::empty();
    let mut cur_la_cd = PackedClassDef::empty();
    let mut fallback: Option<rules::Unit> = None;

    let winner: Option<PackedRuleWinner<'a>> = 'rules: {
        let links = &mut c.buffer.skip_links;
        let Some(lc) = c.buffer.lazy_cache.as_deref() else {
            fallback = Some(first_unit);
            break 'rules None;
        };
        let mark_pages = Some(&lc.mark_pages);
        let class_defs = lc.class_defs.as_slice();

        loop {
            let UnitKind::ChainRulePacked {
                width: 2,
                bt,
                inp,
                la,
                rec,
            } = unit.kind
            else {
                fallback = Some(unit);
                break 'rules None;
            };
            let bt_n = usize::from(bt);
            let in_n = usize::from(inp);
            let la_n = usize::from(la);
            let rec_n = usize::from(rec);
            if bt_n > PACKED_BT_CAP
                || in_n.wrapping_add(la_n) > PACKED_FORE_CAP
                || (first_lig_id != 0 && in_n > 0)
                || in_n.wrapping_add(1) > MAX_CONTEXT_LENGTH
            {
                fallback = Some(unit);
                break 'rules None;
            }

            'try_rule: {
                if bt_n > bl
                    || idx.wrapping_add(1).wrapping_add(in_n).wrapping_add(la_n) > len
                    || (cache.back_exhausted && bt_n > cache.back_len)
                    || (cache.fore_exhausted && in_n.wrapping_add(la_n) > cache.fore_len)
                {
                    break 'try_rule;
                }
                if unit.subtable != cur_subtable {
                    let Some((next_bt, next_in, next_la)) =
                        resolve_packed_subtable(lc, bytes, subs.0, unit.subtable)
                    else {
                        fallback = Some(unit);
                        break 'rules None;
                    };
                    if cur_subtable != u16::MAX {
                        if !cur_bt_cd.same_source(&next_bt) {
                            cache.back_cls_ready = 0;
                        }
                        if !cur_in_cd.same_source(&next_in) {
                            cache.fore_in_cls_ready = 0;
                        }
                        if !cur_la_cd.same_source(&next_la) {
                            cache.fore_la_cls_ready = 0;
                        }
                    }
                    cur_subtable = unit.subtable;
                    cur_bt_cd = next_bt;
                    cur_in_cd = next_in;
                    cur_la_cd = next_la;
                }
                let bt_off = 2usize;
                let bt_end = bt_off.wrapping_add(bt_n.wrapping_mul(2));
                let in_off = bt_end.wrapping_add(2);
                let in_end = in_off.wrapping_add(in_n.wrapping_mul(2));
                let la_off = in_end.wrapping_add(2);
                let la_end = la_off.wrapping_add(la_n.wrapping_mul(2));
                let rec_off = la_end.wrapping_add(2);
                let rec_end = rec_off.wrapping_add(rec_n.wrapping_mul(4));
                let Some(rule_slice) = bytes
                    .get(unit.value as usize..)
                    .and_then(|s| s.get(..rec_end))
                else {
                    break 'try_rule;
                };
                let bt_chunks = rule_slice
                    .get(bt_off..bt_end)
                    .unwrap_or(&[])
                    .as_chunks::<2>()
                    .0;
                let in_chunks = rule_slice
                    .get(in_off..in_end)
                    .unwrap_or(&[])
                    .as_chunks::<2>()
                    .0;
                let la_chunks = rule_slice
                    .get(la_off..la_end)
                    .unwrap_or(&[])
                    .as_chunks::<2>()
                    .0;
                let rec_bytes = rule_slice.get(rec_off..rec_end).unwrap_or(&[]);

                let (fore_cursor, match_end, in_used_skip) = if in_n == 0 {
                    (0usize, idx.wrapping_add(1), false)
                } else {
                    if !cache.ensure_fore(
                        in_n,
                        simple_fast,
                        has_di,
                        lprops,
                        in_mask,
                        in_ignore_zwnj,
                        in_ignore_zwj,
                        in_ignore_hidden,
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        gdef,
                        mark_pages,
                        soa,
                        links,
                        len,
                    ) {
                        break 'try_rule;
                    }
                    if !cache.fore_in_has_skip {
                        let last = in_n.wrapping_sub(1);
                        let last_flags = cache.fore_flags.get(last).copied().unwrap_or(0);
                        let Some(&last_want) = in_chunks.get(last) else {
                            break 'try_rule;
                        };
                        if (last_flags & NW_IN_OK) == 0
                            || cache.fore_in_cls_at(last, &cur_in_cd, class_defs)
                                != Some(u16::from_be_bytes(last_want))
                            || (last_flags & NW_IN_LIG_ERR) != 0
                        {
                            break 'try_rule;
                        }
                        for d in (0..last).rev() {
                            let fl = cache.fore_flags.get(d).copied().unwrap_or(0);
                            let Some(&want) = in_chunks.get(d) else {
                                break 'try_rule;
                            };
                            if (fl & NW_IN_OK) == 0
                                || cache.fore_in_cls_at(d, &cur_in_cd, class_defs)
                                    != Some(u16::from_be_bytes(want))
                                || (fl & NW_IN_LIG_ERR) != 0
                            {
                                break 'try_rule;
                            }
                        }
                        (
                            in_n,
                            cache
                                .fore_pos
                                .get(last)
                                .copied()
                                .map_or(idx, |p| usize::try_from(p).unwrap_or(0))
                                .wrapping_add(1),
                            false,
                        )
                    } else {
                        let mut w_idx = 0usize;
                        let mut last_matched = idx;
                        for (rel, &want) in in_chunks.iter().enumerate() {
                            let want_u16 = u16::from_be_bytes(want);
                            loop {
                                if w_idx >= PACKED_FORE_CAP {
                                    fallback = Some(unit);
                                    break 'rules None;
                                }
                                if !cache.ensure_fore(
                                    w_idx.wrapping_add(1),
                                    simple_fast,
                                    has_di,
                                    lprops,
                                    in_mask,
                                    in_ignore_zwnj,
                                    in_ignore_zwj,
                                    in_ignore_hidden,
                                    ctx_ignore_zwnj,
                                    ctx_ignore_zwj,
                                    ctx_ignore_hidden,
                                    gdef,
                                    mark_pages,
                                    soa,
                                    links,
                                    len,
                                ) {
                                    break 'try_rule;
                                }
                                let fl = cache.fore_flags.get(w_idx).copied().unwrap_or(0);
                                if (fl & NW_IN_OK) != 0
                                    && cache.fore_in_cls_at(w_idx, &cur_in_cd, class_defs)
                                        == Some(want_u16)
                                {
                                    if (fl & NW_IN_LIG_ERR) != 0 {
                                        break 'try_rule;
                                    }
                                    last_matched = cache
                                        .fore_pos
                                        .get(w_idx)
                                        .copied()
                                        .map_or(idx, |p| usize::try_from(p).unwrap_or(0));
                                    if let Some(dst) = win_in_slots.get_mut(rel) {
                                        *dst = u8::try_from(w_idx).unwrap_or(0);
                                    }
                                    w_idx = w_idx.wrapping_add(1);
                                    break;
                                }
                                if (fl & NW_IN_SKIP) == 0 {
                                    break 'try_rule;
                                }
                                w_idx = w_idx.wrapping_add(1);
                            }
                        }
                        (w_idx, last_matched.wrapping_add(1), true)
                    }
                };

                let end_index = if la_n == 0 {
                    match_end
                } else {
                    let mut fast_end = None;
                    if !cache.fore_ctx_has_skip && !cache.fore_in_has_skip {
                        let need = in_n.wrapping_add(la_n);
                        if !cache.ensure_fore(
                            need,
                            simple_fast,
                            has_di,
                            lprops,
                            in_mask,
                            in_ignore_zwnj,
                            in_ignore_zwj,
                            in_ignore_hidden,
                            ctx_ignore_zwnj,
                            ctx_ignore_zwj,
                            ctx_ignore_hidden,
                            gdef,
                            mark_pages,
                            soa,
                            links,
                            len,
                        ) {
                            break 'try_rule;
                        }
                        if !cache.fore_ctx_has_skip {
                            let last_k = la_n.wrapping_sub(1);
                            let last_slot = in_n.wrapping_add(last_k);
                            let last_flags = cache.fore_flags.get(last_slot).copied().unwrap_or(0);
                            let Some(&last_want) = la_chunks.get(last_k) else {
                                break 'try_rule;
                            };
                            if (last_flags & NW_CTX_OK) == 0
                                || cache.fore_la_cls_at(last_slot, &cur_la_cd, class_defs)
                                    != Some(u16::from_be_bytes(last_want))
                            {
                                break 'try_rule;
                            }
                            for k in (0..last_k).rev() {
                                let slot = in_n.wrapping_add(k);
                                let fl = cache.fore_flags.get(slot).copied().unwrap_or(0);
                                let Some(&want) = la_chunks.get(k) else {
                                    break 'try_rule;
                                };
                                if (fl & NW_CTX_OK) == 0
                                    || cache.fore_la_cls_at(slot, &cur_la_cd, class_defs)
                                        != Some(u16::from_be_bytes(want))
                                {
                                    break 'try_rule;
                                }
                            }
                            fast_end = Some(
                                cache
                                    .fore_pos
                                    .get(last_slot)
                                    .copied()
                                    .map_or(idx, |p| p as usize)
                                    .wrapping_add(1),
                            );
                        }
                    }
                    if let Some(end) = fast_end {
                        end
                    } else {
                        let mut w_idx = fore_cursor;
                        let mut last_matched = idx;
                        for &want in la_chunks {
                            let want_u16 = u16::from_be_bytes(want);
                            loop {
                                if w_idx >= PACKED_FORE_CAP {
                                    fallback = Some(unit);
                                    break 'rules None;
                                }
                                if !cache.ensure_fore(
                                    w_idx.wrapping_add(1),
                                    simple_fast,
                                    has_di,
                                    lprops,
                                    in_mask,
                                    in_ignore_zwnj,
                                    in_ignore_zwj,
                                    in_ignore_hidden,
                                    ctx_ignore_zwnj,
                                    ctx_ignore_zwj,
                                    ctx_ignore_hidden,
                                    gdef,
                                    mark_pages,
                                    soa,
                                    links,
                                    len,
                                ) {
                                    break 'try_rule;
                                }
                                let fl = cache.fore_flags.get(w_idx).copied().unwrap_or(0);
                                if (fl & NW_CTX_OK) != 0
                                    && cache.fore_la_cls_at(w_idx, &cur_la_cd, class_defs)
                                        == Some(want_u16)
                                {
                                    last_matched = cache
                                        .fore_pos
                                        .get(w_idx)
                                        .copied()
                                        .map_or(idx, |p| usize::try_from(p).unwrap_or(0));
                                    w_idx = w_idx.wrapping_add(1);
                                    break;
                                }
                                if (fl & NW_CTX_SKIP) == 0 {
                                    break 'try_rule;
                                }
                                w_idx = w_idx.wrapping_add(1);
                            }
                        }
                        last_matched.wrapping_add(1)
                    }
                };

                let start_index = if bt_n == 0 {
                    bl
                } else {
                    if !cache.ensure_back(
                        bt_n,
                        simple_fast,
                        has_di,
                        lprops,
                        per_syl,
                        cache.fore_syl,
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        gdef,
                        mark_pages,
                        out_soa,
                        links,
                    ) {
                        break 'try_rule;
                    }
                    if !cache.back_has_skip {
                        let last = bt_n.wrapping_sub(1);
                        let last_flags = cache.back_flags.get(last).copied().unwrap_or(0);
                        let Some(&last_want) = bt_chunks.get(last) else {
                            break 'try_rule;
                        };
                        if (last_flags & NW_CTX_OK) == 0
                            || cache.back_cls_at(last, &cur_bt_cd, class_defs)
                                != Some(u16::from_be_bytes(last_want))
                        {
                            break 'try_rule;
                        }
                        for d in (0..last).rev() {
                            let fl = cache.back_flags.get(d).copied().unwrap_or(0);
                            let Some(&want) = bt_chunks.get(d) else {
                                break 'try_rule;
                            };
                            if (fl & NW_CTX_OK) == 0
                                || cache.back_cls_at(d, &cur_bt_cd, class_defs)
                                    != Some(u16::from_be_bytes(want))
                            {
                                break 'try_rule;
                            }
                        }
                        cache
                            .back_pos
                            .get(last)
                            .copied()
                            .map_or(0, |p| usize::try_from(p).unwrap_or(0))
                    } else {
                        let mut w_idx = 0usize;
                        let mut last_matched = bl;
                        for &want in bt_chunks {
                            let want_u16 = u16::from_be_bytes(want);
                            loop {
                                if w_idx >= PACKED_BT_CAP {
                                    fallback = Some(unit);
                                    break 'rules None;
                                }
                                if !cache.ensure_back(
                                    w_idx.wrapping_add(1),
                                    simple_fast,
                                    has_di,
                                    lprops,
                                    per_syl,
                                    cache.fore_syl,
                                    ctx_ignore_zwnj,
                                    ctx_ignore_zwj,
                                    ctx_ignore_hidden,
                                    gdef,
                                    mark_pages,
                                    out_soa,
                                    links,
                                ) {
                                    break 'try_rule;
                                }
                                let fl = cache.back_flags.get(w_idx).copied().unwrap_or(0);
                                if (fl & NW_CTX_OK) != 0
                                    && cache.back_cls_at(w_idx, &cur_bt_cd, class_defs)
                                        == Some(want_u16)
                                {
                                    last_matched = cache
                                        .back_pos
                                        .get(w_idx)
                                        .copied()
                                        .map_or(0, |p| usize::try_from(p).unwrap_or(0));
                                    w_idx = w_idx.wrapping_add(1);
                                    break;
                                }
                                if (fl & NW_CTX_SKIP) == 0 {
                                    break 'try_rule;
                                }
                                w_idx = w_idx.wrapping_add(1);
                            }
                        }
                        last_matched
                    }
                };

                break 'rules Some(PackedRuleWinner {
                    subtable: unit.subtable,
                    in_n,
                    in_used_skip,
                    start_index,
                    match_end,
                    end_index,
                    rec_bytes,
                });
            }

            while bits == 0 {
                if words == 0 {
                    break 'rules None;
                }
                let word = words.trailing_zeros();
                words &= words.wrapping_sub(1);
                first = word.wrapping_mul(64);
                bits = lc.rules.word_and4(masks, word);
            }
            let i = first.wrapping_add(bits.trailing_zeros());
            bits &= bits.wrapping_sub(1);
            if i >= list.len {
                break 'rules None;
            }
            let Some(next_unit) = lc.rules.unit(list, i) else {
                break 'rules None;
            };
            unit = next_unit;
        }
    };

    if let Some(other_unit) = fallback {
        return apply_units_tail(
            c, index, subs, glyph, bytes, list, masks, words, bits, first, other_unit,
        );
    }
    let Some(PackedRuleWinner {
        subtable,
        in_n,
        in_used_skip,
        start_index,
        match_end,
        end_index,
        rec_bytes,
    }) = winner
    else {
        return false;
    };
    let mut matched_positions = [0usize; PACKED_FORE_CAP + 1];
    if let Some(first_pos) = matched_positions.first_mut() {
        *first_pos = idx;
    }
    if in_used_skip {
        for d in 0..in_n {
            let slot = usize::from(win_in_slots.get(d).copied().unwrap_or(0));
            if let (Some(dst), Some(&src)) = (
                matched_positions.get_mut(d.wrapping_add(1)),
                cache.fore_pos.get(slot),
            ) {
                *dst = usize::try_from(src).unwrap_or(0);
            }
        }
    } else {
        for d in 0..in_n {
            if let (Some(dst), Some(&src)) = (
                matched_positions.get_mut(d.wrapping_add(1)),
                cache.fore_pos.get(d),
            ) {
                *dst = usize::try_from(src).unwrap_or(0);
            }
        }
    }
    c.subtable_index = Some(usize::from(subtable));
    c.buffer
        .unsafe_to_break_from_outbuffer(start_index, end_index);
    let in_count = in_n.wrapping_add(1);
    apply_lookup_from_slice(
        c,
        in_count,
        LookupSource::Slice(LookupRecords::from_bytes(rec_bytes)),
        match_end,
        matched_positions.get_mut(..in_count).unwrap_or(&mut []),
    );
    true
}

fn resolve_rule_in_subtable<'a>(
    lc: &LazyLayoutCache,
    bytes: &'a [u8],
    sub_start: usize,
    subtable: u16,
) -> Option<PackedClassDef<'a>> {
    let sub = lc
        .subtables
        .get(sub_start.wrapping_add(usize::from(subtable)))?;
    let idx = sub
        .rule_meta
        .checked_sub(crate::buffer::RULE_META_CLASSES_BASE)?;
    let meta = lc.rule_class_metas.get(idx as usize)?;
    if let Some(i) = meta.in_cd_idx
        && lc
            .class_defs
            .get(i as usize)
            .is_some_and(|(_, v)| v.is_some())
    {
        return Some(PackedClassDef {
            src: PackedClassSource::Cached(i),
            raw: ClassDef::empty(),
        });
    }
    if meta.in_len == 0 {
        return Some(PackedClassDef::empty());
    }
    Some(PackedClassDef {
        src: PackedClassSource::Raw(meta.in_off as usize, meta.in_len as usize),
        raw: class_def_from_slice(Some(bytes), meta.in_off, meta.in_len),
    })
}

struct RuleForeCache {
    fore_pos: [u32; PACKED_FORE_CAP],
    fore_cp: [u32; PACKED_FORE_CAP],
    fore_flags: [u8; PACKED_FORE_CAP],
    fore_in_cls: [u16; PACKED_FORE_CAP],
    fore_in_cls_ready: u16,
    fore_len: usize,
    fore_next_pos: usize,
    fore_syl_limit: usize,
    fore_syl: u8,
    fore_per_syl: bool,
    fore_exhausted: bool,
    fore_in_has_skip: bool,
}

impl RuleForeCache {
    #[inline]
    fn new(idx: usize, len: usize, per_syl: bool, soa: &SoaColumns) -> Self {
        let fore_syl = soa.syllables.get(idx).copied().unwrap_or(0);
        let fore_syl_limit = if per_syl && fore_syl != 0 {
            let mut k = idx.wrapping_add(1);
            let syls = soa.syllables.get(..len).unwrap_or_default();
            while k < len && syls.get(k).copied() == Some(fore_syl) {
                k = k.wrapping_add(1);
            }
            k
        } else {
            len
        };
        let fore_next_pos = idx.wrapping_add(1);
        Self {
            fore_pos: [0; PACKED_FORE_CAP],
            fore_cp: [0; PACKED_FORE_CAP],
            fore_flags: [0; PACKED_FORE_CAP],
            fore_in_cls: [0; PACKED_FORE_CAP],
            fore_in_cls_ready: 0,
            fore_len: 0,
            fore_next_pos,
            fore_syl_limit,
            fore_syl,
            fore_per_syl: per_syl,
            fore_exhausted: fore_next_pos >= len,
            fore_in_has_skip: false,
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn ensure_fore(
        &mut self,
        need: usize,
        simple_fast: bool,
        has_di: bool,
        props: u32,
        in_mask: Mask,
        in_ignore_zwnj: bool,
        in_ignore_zwj: bool,
        in_ignore_hidden: bool,
        ctx_ignore_zwnj: bool,
        ctx_ignore_zwj: bool,
        ctx_ignore_hidden: bool,
        gdef: &super::Gdef<'_>,
        mark_pages: Option<&super::MarkSetPages>,
        soa: &SoaColumns,
        links: &mut SkipLinks,
        len: usize,
    ) -> bool {
        let target = need.min(PACKED_FORE_CAP);
        if self.fore_len >= target {
            return true;
        }
        if self.fore_exhausted {
            return false;
        }
        if simple_fast {
            while self.fore_len < target {
                let at = self.fore_next_pos;
                if at >= len {
                    self.fore_exhausted = true;
                    return false;
                }
                let mask = soa.masks.get(at).copied().unwrap_or(0);
                let cp = soa.codepoints.get(at).copied().unwrap_or(0);
                let mut flags = if mask & in_mask != 0 { NW_IN_OK } else { 0 };
                let lp = soa.lig_props_at(at);
                if lp != 0
                    && (lp >> 5) != 0
                    && (lp & crate::buffer::IS_LIG_BASE) == 0
                    && (lp & 0x0F) != 0
                {
                    flags |= NW_IN_LIG_ERR;
                }
                let w = self.fore_len;
                if let Some(slot) = self.fore_pos.get_mut(w) {
                    *slot = u32::try_from(at).unwrap_or(u32::MAX);
                }
                if let Some(slot) = self.fore_cp.get_mut(w) {
                    *slot = cp;
                }
                if let Some(slot) = self.fore_flags.get_mut(w) {
                    *slot = flags;
                }
                self.fore_len = w.wrapping_add(1);
                self.fore_next_pos = at.wrapping_add(1);
            }
            return true;
        }
        while self.fore_len < target {
            let next_from = self.fore_next_pos;
            if next_from >= len {
                self.fore_exhausted = true;
                return false;
            }
            let Some(entry) = step_fore_win_entry(
                has_di,
                props,
                in_mask,
                self.fore_per_syl,
                self.fore_syl,
                self.fore_syl_limit,
                in_ignore_zwnj,
                in_ignore_zwj,
                in_ignore_hidden,
                ctx_ignore_zwnj,
                ctx_ignore_zwj,
                ctx_ignore_hidden,
                gdef,
                mark_pages,
                soa,
                links,
                next_from,
                len,
            ) else {
                self.fore_exhausted = true;
                return false;
            };
            let lp = soa.lig_props_at(entry.pos);
            let mut flags = entry.flags;
            if lp != 0
                && (lp >> 5) != 0
                && (lp & crate::buffer::IS_LIG_BASE) == 0
                && (lp & 0x0F) != 0
            {
                flags |= NW_IN_LIG_ERR;
            }
            let w = self.fore_len;
            if let Some(slot) = self.fore_pos.get_mut(w) {
                *slot = u32::try_from(entry.pos).unwrap_or(u32::MAX);
            }
            if let Some(slot) = self.fore_cp.get_mut(w) {
                *slot = entry.cp;
            }
            if let Some(slot) = self.fore_flags.get_mut(w) {
                *slot = flags;
            }
            self.fore_len = w.wrapping_add(1);
            self.fore_next_pos = entry.pos.wrapping_add(1);
            self.fore_in_has_skip |= (flags & NW_IN_SKIP) != 0;
        }
        true
    }

    #[inline(always)]
    fn fore_in_cls_at(
        &mut self,
        slot: usize,
        in_cd: &PackedClassDef<'_>,
        class_defs: &[((usize, usize), Option<super::pair_index::ClassValues>)],
    ) -> Option<u16> {
        let bit = 1u16.wrapping_shl(u32::try_from(slot).ok()?);
        if (self.fore_in_cls_ready & bit) != 0 {
            return self.fore_in_cls.get(slot).copied();
        }
        let cp = self.fore_cp.get(slot).copied()?;
        let cls = in_cd.class_of(class_defs, cp)?;
        if let Some(dst) = self.fore_in_cls.get_mut(slot) {
            *dst = cls;
        }
        self.fore_in_cls_ready |= bit;
        Some(cls)
    }
}

struct RuleClassWinner<'a> {
    subtable: u16,
    in_n: usize,
    in_used_skip: bool,
    match_end: usize,
    rec_bytes: &'a [u8],
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_rule_classes_units<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
    list: rules::List,
    masks: &[rules::Mask; 4],
) -> bool {
    let plan = c.plan;
    let table = c.table;
    let Some(bytes) = (if table == GSUB {
        plan.layout.gsub.raw_bytes
    } else {
        plan.layout.gpos.raw_bytes
    }) else {
        return false;
    };
    let masks_and = masks[0].bits & masks[1].bits & masks[2].bits & masks[3].bits;
    let (mut words, mut bits) = if list.long() {
        (masks_and, 0)
    } else {
        (0, masks_and)
    };
    let mut first = 0u32;
    while bits == 0 {
        if words == 0 {
            return false;
        }
        let word = words.trailing_zeros();
        words &= words.wrapping_sub(1);
        first = word.wrapping_mul(64);
        bits = c
            .buffer
            .lazy_cache
            .as_deref()
            .map_or(0, |lc| lc.rules.word_and4(masks, word));
    }
    let i = first.wrapping_add(bits.trailing_zeros());
    bits &= bits.wrapping_sub(1);
    if i >= list.len {
        return false;
    }
    let Some(first_unit) = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.rules.unit(list, i))
    else {
        return false;
    };
    if !matches!(first_unit.kind, UnitKind::Rule(2)) {
        return apply_units_tail(
            c, index, subs, glyph, bytes, list, masks, words, bits, first, first_unit,
        );
    }
    let idx = c.buffer.idx;
    let len = c.buffer.len;
    if u32::try_from(len).is_err() {
        return apply_units_tail(
            c, index, subs, glyph, bytes, list, masks, words, bits, first, first_unit,
        );
    }
    let lprops = c.lookup_props;
    if lprops != 0 {
        c.prepare_mark_set_if_needed();
    }
    let flags = c.buffer.scratch_flags;
    let has_di = flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let has_in_di =
        has_di && (table == GPOS || c.auto_zwj || (flags & scratch::HAS_GSUB_SKIP_DI) != 0);
    let per_syl = c.table == GSUB && c.per_syllable;
    let simple_fast = lprops == 0 && !has_in_di && !per_syl;
    if !simple_fast {
        c.ensure_iter_context();
    }
    let in_mask = c.lookup_mask;
    let first_lig_id = c.buffer.soa.lig_props_at(idx) >> 5;
    let in_ignore_zwnj = c.table == GPOS;
    let in_ignore_zwj = c.auto_zwj;
    let in_ignore_hidden = c.table == GPOS;
    let ctx_ignore_zwnj = c.iter_context.ignore_zwnj;
    let ctx_ignore_zwj = c.iter_context.ignore_zwj;
    let ctx_ignore_hidden = c.iter_context.ignore_hidden;
    let gdef = &c.plan.layout.gdef;
    let soa = &c.buffer.soa;

    let mut cache = RuleForeCache::new(idx, len, per_syl, soa);
    let mut win_in_slots = [0u8; PACKED_FORE_CAP];
    let mut unit = first_unit;
    let mut cur_subtable = u16::MAX;
    let mut cur_in_cd = PackedClassDef::empty();
    let mut fallback: Option<rules::Unit> = None;

    let winner: Option<RuleClassWinner<'a>> = 'rules: {
        let links = &mut c.buffer.skip_links;
        let Some(lc) = c.buffer.lazy_cache.as_deref() else {
            fallback = Some(first_unit);
            break 'rules None;
        };
        let mark_pages = Some(&lc.mark_pages);
        let class_defs = lc.class_defs.as_slice();

        loop {
            let UnitKind::Rule(2) = unit.kind else {
                fallback = Some(unit);
                break 'rules None;
            };
            let Some(hdr) = bytes
                .get(unit.value as usize..)
                .and_then(|s| s.get(..4))
                .and_then(|s| <[u8; 4]>::try_from(s).ok())
            else {
                fallback = Some(unit);
                break 'rules None;
            };
            let input_count = u16::from_be_bytes([hdr[0], hdr[1]]);
            let rec_n = usize::from(u16::from_be_bytes([hdr[2], hdr[3]]));
            let in_n = usize::from(input_count.saturating_sub(1));
            if in_n > PACKED_FORE_CAP
                || (first_lig_id != 0 && in_n > 0)
                || in_n.wrapping_add(1) > MAX_CONTEXT_LENGTH
            {
                fallback = Some(unit);
                break 'rules None;
            }
            if unit.subtable != cur_subtable {
                let Some(next_in) = resolve_rule_in_subtable(lc, bytes, subs.0, unit.subtable)
                else {
                    fallback = Some(unit);
                    break 'rules None;
                };
                if cur_subtable != u16::MAX && !cur_in_cd.same_source(&next_in) {
                    cache.fore_in_cls_ready = 0;
                }
                cur_subtable = unit.subtable;
                cur_in_cd = next_in;
            }

            'try_rule: {
                if idx.wrapping_add(1).wrapping_add(in_n) > len
                    || (cache.fore_exhausted && in_n > cache.fore_len)
                {
                    break 'try_rule;
                }
                let in_off = 4usize;
                let in_end = in_off.wrapping_add(in_n.wrapping_mul(2));
                let rec_end = in_end.wrapping_add(rec_n.wrapping_mul(4));
                let Some(rule_slice) = bytes
                    .get(unit.value as usize..)
                    .and_then(|s| s.get(..rec_end))
                else {
                    break 'try_rule;
                };
                let in_chunks = rule_slice
                    .get(in_off..in_end)
                    .unwrap_or(&[])
                    .as_chunks::<2>()
                    .0;
                let rec_bytes = rule_slice.get(in_end..rec_end).unwrap_or(&[]);

                let (match_end, in_used_skip) = if in_n == 0 {
                    (idx.wrapping_add(1), false)
                } else {
                    if !cache.ensure_fore(
                        in_n,
                        simple_fast,
                        has_in_di,
                        lprops,
                        in_mask,
                        in_ignore_zwnj,
                        in_ignore_zwj,
                        in_ignore_hidden,
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        gdef,
                        mark_pages,
                        soa,
                        links,
                        len,
                    ) {
                        break 'try_rule;
                    }
                    if !cache.fore_in_has_skip {
                        let last = in_n.wrapping_sub(1);
                        let last_flags = cache.fore_flags.get(last).copied().unwrap_or(0);
                        let Some(&last_want) = in_chunks.get(last) else {
                            break 'try_rule;
                        };
                        if (last_flags & NW_IN_OK) == 0
                            || cache.fore_in_cls_at(last, &cur_in_cd, class_defs)
                                != Some(u16::from_be_bytes(last_want))
                            || (last_flags & NW_IN_LIG_ERR) != 0
                        {
                            break 'try_rule;
                        }
                        for d in (0..last).rev() {
                            let fl = cache.fore_flags.get(d).copied().unwrap_or(0);
                            let Some(&want) = in_chunks.get(d) else {
                                break 'try_rule;
                            };
                            if (fl & NW_IN_OK) == 0
                                || cache.fore_in_cls_at(d, &cur_in_cd, class_defs)
                                    != Some(u16::from_be_bytes(want))
                                || (fl & NW_IN_LIG_ERR) != 0
                            {
                                break 'try_rule;
                            }
                        }
                        (
                            cache
                                .fore_pos
                                .get(last)
                                .copied()
                                .map_or(idx, |p| usize::try_from(p).unwrap_or(0))
                                .wrapping_add(1),
                            false,
                        )
                    } else {
                        let mut w_idx = 0usize;
                        let mut last_matched = idx;
                        for (rel, &want) in in_chunks.iter().enumerate() {
                            let want_u16 = u16::from_be_bytes(want);
                            loop {
                                if w_idx >= PACKED_FORE_CAP {
                                    fallback = Some(unit);
                                    break 'rules None;
                                }
                                if !cache.ensure_fore(
                                    w_idx.wrapping_add(1),
                                    simple_fast,
                                    has_in_di,
                                    lprops,
                                    in_mask,
                                    in_ignore_zwnj,
                                    in_ignore_zwj,
                                    in_ignore_hidden,
                                    ctx_ignore_zwnj,
                                    ctx_ignore_zwj,
                                    ctx_ignore_hidden,
                                    gdef,
                                    mark_pages,
                                    soa,
                                    links,
                                    len,
                                ) {
                                    break 'try_rule;
                                }
                                let fl = cache.fore_flags.get(w_idx).copied().unwrap_or(0);
                                if (fl & NW_IN_OK) != 0
                                    && cache.fore_in_cls_at(w_idx, &cur_in_cd, class_defs)
                                        == Some(want_u16)
                                {
                                    if (fl & NW_IN_LIG_ERR) != 0 {
                                        break 'try_rule;
                                    }
                                    last_matched = cache
                                        .fore_pos
                                        .get(w_idx)
                                        .copied()
                                        .map_or(idx, |p| usize::try_from(p).unwrap_or(0));
                                    if let Some(dst) = win_in_slots.get_mut(rel) {
                                        *dst = u8::try_from(w_idx).unwrap_or(0);
                                    }
                                    w_idx = w_idx.wrapping_add(1);
                                    break;
                                }
                                if (fl & NW_IN_SKIP) == 0 {
                                    break 'try_rule;
                                }
                                w_idx = w_idx.wrapping_add(1);
                            }
                        }
                        (last_matched.wrapping_add(1), true)
                    }
                };

                break 'rules Some(RuleClassWinner {
                    subtable: unit.subtable,
                    in_n,
                    in_used_skip,
                    match_end,
                    rec_bytes,
                });
            }

            while bits == 0 {
                if words == 0 {
                    break 'rules None;
                }
                let word = words.trailing_zeros();
                words &= words.wrapping_sub(1);
                first = word.wrapping_mul(64);
                bits = lc.rules.word_and4(masks, word);
            }
            let i = first.wrapping_add(bits.trailing_zeros());
            bits &= bits.wrapping_sub(1);
            if i >= list.len {
                break 'rules None;
            }
            let Some(next_unit) = lc.rules.unit(list, i) else {
                break 'rules None;
            };
            unit = next_unit;
        }
    };

    if let Some(other_unit) = fallback {
        return apply_units_tail(
            c, index, subs, glyph, bytes, list, masks, words, bits, first, other_unit,
        );
    }
    let Some(RuleClassWinner {
        subtable,
        in_n,
        in_used_skip,
        match_end,
        rec_bytes,
    }) = winner
    else {
        return false;
    };
    let mut matched_positions = [0usize; PACKED_FORE_CAP + 1];
    if let Some(first_pos) = matched_positions.first_mut() {
        *first_pos = idx;
    }
    if in_used_skip {
        for d in 0..in_n {
            let slot = usize::from(win_in_slots.get(d).copied().unwrap_or(0));
            if let (Some(dst), Some(&src)) = (
                matched_positions.get_mut(d.wrapping_add(1)),
                cache.fore_pos.get(slot),
            ) {
                *dst = usize::try_from(src).unwrap_or(0);
            }
        }
    } else {
        for d in 0..in_n {
            if let (Some(dst), Some(&src)) = (
                matched_positions.get_mut(d.wrapping_add(1)),
                cache.fore_pos.get(d),
            ) {
                *dst = usize::try_from(src).unwrap_or(0);
            }
        }
    }
    c.subtable_index = Some(usize::from(subtable));
    c.buffer.unsafe_to_break(idx, match_end);
    let in_count = in_n.wrapping_add(1);
    apply_lookup_from_slice(
        c,
        in_count,
        LookupSource::Slice(LookupRecords::from_bytes(rec_bytes)),
        match_end,
        matched_positions.get_mut(..in_count).unwrap_or(&mut []),
    );
    true
}

#[inline(always)]
fn apply_one_unit<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
    bytes: &'a [u8],
    unit: rules::Unit,
    win: Option<&mut NeighborWindow>,
) -> bool {
    c.subtable_index = Some(usize::from(unit.subtable));
    match unit.kind {
        UnitKind::Single => {
            c.replace_glyph(unit.value);
            true
        }
        UnitKind::Whole | UnitKind::WholeContext | UnitKind::WholeForwardContext => {
            apply_lazy_subtables_with_win::<false>(
                c,
                index,
                subs.0,
                subs.1,
                glyph,
                Some(usize::from(unit.subtable)),
                win,
            )
        }
        UnitKind::ChainCoverages {
            bt_len,
            in_len,
            la_len,
            anchor_kind,
            anchor_depth,
        } => apply_chain_coverages_unit(
            c,
            index,
            subs,
            glyph,
            usize::from(unit.subtable),
            usize::from(bt_len),
            usize::from(in_len),
            usize::from(la_len),
            anchor_kind,
            usize::from(anchor_depth),
            unit.value,
            bytes,
            win,
        ),
        UnitKind::Ligature(width) => {
            let rule = rules::rule_bytes(bytes, unit).unwrap_or_default();
            gsub_view::Ligature::new(rule, width.into())
                .is_ok_and(|l| super::gsub::apply_ligature::<false>(c, &l))
        }
        UnitKind::Rule(width) => {
            let rule = rules::rule_bytes(bytes, unit).unwrap_or_default();
            let m = rule_match(c, subs.0, u32::from(unit.subtable));
            Rule::new(rule, width.into()).is_ok_and(|r| rule_apply_win::<false>(c, &r, m, win))
        }
        UnitKind::ChainRule(width) => {
            let rule = rules::rule_bytes(bytes, unit).unwrap_or_default();
            let m = rule_match(c, subs.0, u32::from(unit.subtable));
            ChainRule::new(rule, width.into())
                .is_ok_and(|r| chain_rule_apply_win::<false>(c, &r, m, win))
        }
        UnitKind::ChainRulePacked {
            width,
            bt,
            inp,
            la,
            rec,
        } => {
            let rule = rules::rule_bytes(bytes, unit).unwrap_or_default();
            let m = rule_match(c, subs.0, u32::from(unit.subtable));
            ChainRule::from_raw_counts(
                rule,
                usize::from(width),
                usize::from(bt),
                usize::from(inp),
                usize::from(la),
                usize::from(rec),
            )
            .is_some_and(|r| chain_rule_apply_win::<false>(c, &r, m, win))
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn apply_chain_coverages_unit<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    subs: (usize, usize),
    glyph: u32,
    subtable: usize,
    bt_len: usize,
    in_len: usize,
    la_len: usize,
    anchor_kind: u8,
    anchor_depth: usize,
    anchor_glyph: u32,
    bytes: &'a [u8],
    mut win: Option<&mut NeighborWindow>,
) -> bool {
    if bt_len > c.buffer.backtrack_len()
        || c.buffer.idx.saturating_add(in_len).saturating_add(la_len) > c.buffer.len
    {
        return false;
    }
    if let Some(w) = win.as_deref_mut()
        && !w.check_chain_prefilter(
            c,
            bt_len,
            in_len,
            la_len,
            anchor_kind,
            anchor_depth,
            anchor_glyph,
        )
    {
        return false;
    }
    let Some((id, recs_off, recs_len, digest_second, ctx_anchor_part, ctx_anchor_idx)) =
        c.buffer.lazy_cache.as_deref().and_then(|lc| {
            let sc = lc.subtables.get(subs.0.wrapping_add(subtable))?;
            let id = sc.context_id?;
            if sc.context_records_len == 0 && sc.context_records_off == 0 {
                return None;
            }
            let (_, _, _, part, idx) = lc.context_chained_with_anchor(id)?;
            Some((
                id,
                sc.context_records_off,
                sc.context_records_len,
                sc.digest_second,
                part,
                idx,
            ))
        })
    else {
        return apply_lazy_subtables_with_win::<false>(
            c,
            index,
            subs.0,
            subs.1,
            glyph,
            Some(subtable),
            win,
        );
    };
    if !digest_second.is_full()
        && (in_len >= 2 || (in_len == 1 && la_len >= 1))
        && !digest_second.may_intersect(&c.buffer.digest)
    {
        return false;
    }
    if anchor_kind == super::context_index::ANCHOR_NONE
        && ctx_anchor_part != super::context_index::ANCHOR_NONE
        && let Some(w) = win.as_deref_mut()
        && !w.check_chain_id_anchor(
            c,
            id,
            bt_len,
            in_len,
            la_len,
            ctx_anchor_part,
            usize::from(ctx_anchor_idx),
        )
    {
        return false;
    }
    let Some(lookups) = lookup_records_slice(Some(bytes), recs_off, recs_len) else {
        return false;
    };
    chain_context_apply_lookup_win::<false>(
        c,
        (
            bt_len,
            MatchFn::LazyCoverage {
                id,
                part: LAZY_PART_CHAIN_BT,
                offset: 0,
            },
        ),
        (
            in_len,
            MatchFn::LazyCoverage {
                id,
                part: LAZY_PART_CHAIN_IN,
                offset: 1,
            },
        ),
        (
            la_len,
            MatchFn::LazyCoverage {
                id,
                part: LAZY_PART_CHAIN_LA,
                offset: 0,
            },
        ),
        lookups,
        win,
    )
}

/// How the rules of a subtable name glyphs. The last answer is kept: a run
/// tries the rules of one subtable again and again.
#[inline]
fn rule_match<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    sub_start: usize,
    pos: u32,
) -> RuleMatch<'a> {
    let at = sub_start.wrapping_add(pos as usize);
    match c.rule_match {
        Some((kept, m)) if kept == at => m,
        _ => {
            let m = read_rule_match(c, sub_start, pos);
            c.rule_match = Some((at, m));
            m
        }
    }
}

fn read_rule_match<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    sub_start: usize,
    pos: u32,
) -> RuleMatch<'a> {
    let plan = c.plan;
    let table = c.table;
    let raw_bytes = if table == GSUB {
        plan.layout.gsub.raw_bytes
    } else {
        plan.layout.gpos.raw_bytes
    };
    let Some(lc) = c.buffer.lazy_cache.as_deref_mut() else {
        return RuleMatch::Glyphs;
    };
    if let Some(sub) = lc.subtables.get(sub_start.wrapping_add(pos as usize)) {
        let rm = sub.rule_meta;
        if rm == crate::buffer::RULE_META_GLYPHS || rm == crate::buffer::RULE_META_COVERAGES {
            return RuleMatch::Glyphs;
        }
        if let Some(idx) = rm.checked_sub(crate::buffer::RULE_META_CLASSES_BASE)
            && let Some(&meta) = lc.rule_class_metas.get(idx as usize)
        {
            let resolve_cd = |cd_idx: Option<u16>, off: u32, len: u32| {
                if cd_idx.is_some_and(|i| {
                    lc.class_defs
                        .get(i as usize)
                        .is_some_and(|(_, v)| v.is_some())
                }) {
                    ClassDef::empty()
                } else {
                    class_def_from_slice(raw_bytes, off, len)
                }
            };
            return RuleMatch::Classes {
                backtrack: resolve_cd(meta.bt_cd_idx, meta.bt_off, meta.bt_len),
                input: resolve_cd(meta.in_cd_idx, meta.in_off, meta.in_len),
                lookahead: resolve_cd(meta.la_cd_idx, meta.la_off, meta.la_len),
                bt_cd_idx: meta.bt_cd_idx,
                in_cd_idx: meta.in_cd_idx,
                la_cd_idx: meta.la_cd_idx,
            };
        }
    }
    match rules_subtable(plan, lc, table, sub_start, pos) {
        Some(Subtable::Context(SequenceContext::Classes { class_def, .. })) => {
            let cd_idx = lc.ensure_class_def(&class_def);
            RuleMatch::Classes {
                backtrack: class_def,
                input: class_def,
                lookahead: class_def,
                bt_cd_idx: cd_idx,
                in_cd_idx: cd_idx,
                la_cd_idx: cd_idx,
            }
        }
        Some(Subtable::Chain(ChainedSequenceContext::Classes {
            backtrack_class_def,
            input_class_def,
            lookahead_class_def,
            ..
        })) => RuleMatch::Classes {
            backtrack: backtrack_class_def,
            input: input_class_def,
            lookahead: lookahead_class_def,
            bt_cd_idx: lc.ensure_class_def(&backtrack_class_def),
            in_cd_idx: lc.ensure_class_def(&input_class_def),
            la_cd_idx: lc.ensure_class_def(&lookahead_class_def),
        },
        _ => RuleMatch::Glyphs,
    }
}

/// Fills the bits of the lookups that can start at `glyph`.
#[cold]
#[inline(never)]
fn fill_glyph_lookups(plan: &ShapePlan<'_>, lc: &mut LazyLayoutCache, table: usize, glyph: u32) {
    let Some(words) = lc.glyph_lookups.get(table).map(|g| g.active().len()) else {
        return;
    };
    let mut bits = core::mem::take(&mut lc.row);
    bits.clear();
    bits.resize(words, 0);
    for (w, out) in bits.iter_mut().enumerate() {
        let active = lc
            .glyph_lookups
            .get(table)
            .and_then(|g| g.active().get(w))
            .copied()
            .unwrap_or(0);
        *out = !active;
        let mut left = active;
        while left != 0 {
            let bit = left.isolate_lowest_one();
            left ^= bit;
            let index = w
                .wrapping_mul(64)
                .wrapping_add(bit.trailing_zeros() as usize);
            if lookup_covers(plan, lc, table, index, glyph) {
                *out |= bit;
            }
        }
    }
    if let Some(g) = lc.glyph_lookups.get_mut(table) {
        g.store(glyph, &bits);
    }
    lc.row = bits;
}

/// Whether some subtable of the lookup covers `glyph`; true when unknown.
fn lookup_covers(
    plan: &ShapePlan<'_>,
    lc: &mut LazyLayoutCache,
    table: usize,
    index: usize,
    glyph: u32,
) -> bool {
    let (entry, raw_bytes) = if table == GSUB {
        (
            ensure_lazy_gsub_entry(plan, Some(lc), index),
            plan.layout.gsub.raw_bytes,
        )
    } else {
        (
            ensure_lazy_gpos_entry(plan, Some(lc), index),
            plan.layout.gpos.raw_bytes,
        )
    };
    let Some(entry) = entry else { return true };
    if !entry.digest.may_have(glyph) {
        return false;
    }
    let start = entry.sub_start as usize;
    let end = start.wrapping_add(entry.sub_len as usize);
    lc.subtables
        .get(start..end)
        .unwrap_or_default()
        .iter()
        .any(|s| s.raw_len == 0 || candidate(raw_bytes, table, s, glyph).is_some())
}

/// Collects into `present` the lookups that can start at a glyph of the
/// buffer. False when the plan's lookups have no bits.
fn collect_present(plan: &ShapePlan<'_>, table: usize, buffer: &mut Buffer) -> bool {
    let len = buffer.len;
    let Some(lc) = buffer.lazy_cache.as_deref_mut() else {
        return false;
    };
    let count = if table == GSUB {
        plan.layout.gsub.lookup_count()
    } else {
        plan.layout.gpos.lookup_count()
    };
    let words = count.div_ceil(64);
    let Some(all) = plan
        .map
        .lookup_bits
        .get(table)
        .and_then(|b| b.get(..words))
        .filter(|b| !b.is_empty())
    else {
        lc.present.clear();
        return false;
    };
    let Some(g) = lc.glyph_lookups.get_mut(table) else {
        lc.present.clear();
        return false;
    };
    g.activate(all);
    if lc.present.len() != words {
        lc.present.resize(words, 0);
    }
    if words > 1 {
        lc.present.fill(0);
    }
    let cps = buffer.soa.codepoints.get(..len).unwrap_or_default();
    // One word of lookups: its column is read on the way.
    lc.column_word = if words == 1 { 0 } else { usize::MAX };
    lc.column_tail_only = false;
    if words == 1 {
        let len = cps.len();
        let mut all = 0u64;
        if lc.column.len() < len {
            lc.column.resize(len, 0);
        }
        lc.column_len = len;
        let mut from = 0usize;
        while from < len {
            let (Some(tail), Some(dst)) = (cps.get(from..), lc.column.get_mut(from..len)) else {
                break;
            };
            let Some(g) = lc.glyph_lookups.get(table) else {
                break;
            };
            let Some((rel, cp)) = g.collect_word0_into(tail, dst, &mut all) else {
                break;
            };
            fill_glyph_lookups(plan, lc, table, cp);
            // Without room it stays unknown, and may start any lookup.
            let bits = lc
                .glyph_lookups
                .get(table)
                .map_or(u64::MAX, |g| g.word(cp, 0));
            all |= bits;
            let at = from.wrapping_add(rel);
            if let Some(slot) = lc.column.get_mut(at) {
                *slot = bits;
            }
            from = at.wrapping_add(1);
        }
        if let Some(p) = lc.present.first_mut() {
            *p = all;
        }
        return true;
    }
    let total = cps.len();
    if lc.column.len() < total {
        lc.column.resize(total, 0);
    }
    lc.column_word = 0;
    lc.column_tail_only = false;
    lc.column_len = total;
    let mut from = 0usize;
    while from < total {
        let (Some(tail), Some(dst)) = (cps.get(from..), lc.column.get_mut(from..total)) else {
            break;
        };
        let Some(g) = lc.glyph_lookups.get(table) else {
            break;
        };
        let Some((rel, cp)) = g.collect_words_into(tail, dst, &mut lc.present) else {
            break;
        };
        fill_glyph_lookups(plan, lc, table, cp);
        let bits0 = if let Some(g) = lc.glyph_lookups.get(table) {
            g.add_to(cp, &mut lc.present);
            g.word(cp, 0)
        } else {
            lc.present.fill(u64::MAX);
            u64::MAX
        };
        let at = from.wrapping_add(rel);
        if let Some(slot) = lc.column.get_mut(at) {
            *slot = bits0;
        }
        from = at.wrapping_add(1);
    }
    true
}

/// Reads the bits of the lookups `64 * word..` for every glyph of the
/// buffer, and makes `present` exact for them.
fn load_column(table: usize, word: usize, buffer: &mut Buffer) -> u64 {
    let len = buffer.len;
    let Some(lc) = buffer.lazy_cache.as_deref_mut() else {
        return 0;
    };
    if lc.column.len() < len {
        lc.column.resize(len, 0);
    }
    lc.column_len = len;
    let (Some(g), Some(cps), Some(dst)) = (
        lc.glyph_lookups.get(table),
        buffer.soa.codepoints.get(..len),
        lc.column.get_mut(..len),
    ) else {
        return 0;
    };
    let all = g.load_word_into(word, cps, dst);
    lc.column_word = word;
    lc.column_tail_only = false;
    if let Some(p) = lc.present.get_mut(word) {
        *p = all;
        all
    } else {
        0
    }
}

/// Adds the lookups that can start at `glyph` to `present`.
#[inline(always)]
fn note_glyph(plan: &ShapePlan<'_>, lc: &mut LazyLayoutCache, table: usize, glyph: u32) {
    if !lc
        .glyph_lookups
        .get(table)
        .is_some_and(|g| g.add_known_to(glyph, &mut lc.present))
    {
        fill_glyph_lookups(plan, lc, table, glyph);
        if let Some(g) = lc.glyph_lookups.get(table) {
            g.add_to(glyph, &mut lc.present);
        }
    }
}

/// `hb_ot_layout_lookup_accelerator_t::apply`: the subtables of lookup
/// `index` in order, the first that applies winning; each is tried only
/// when its digest may have the current glyph, except the only one.
pub(crate) fn accel_apply(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    use_cache: bool,
) -> bool {
    let track_unsafe = c
        .buffer
        .flags
        .contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    if track_unsafe {
        accel_apply_mode::<true>(c, index, use_cache)
    } else {
        accel_apply_mode::<false>(c, index, use_cache)
    }
}

#[derive(Clone, Copy)]
struct LazySubMeta {
    digest_second: Digest,
    raw_off: u32,
    raw_len: u32,
    effective_type: u16,
    pair_index: Option<u32>,
    pair_cov_map: Option<u32>,
    context_id: Option<ContextSubtableId>,
}

impl LazySubMeta {
    #[inline(always)]
    fn from_cache(sc: &LazySubtableCache) -> Self {
        Self {
            digest_second: sc.digest_second,
            raw_off: sc.raw_off,
            raw_len: sc.raw_len,
            effective_type: sc.effective_type,
            pair_index: sc.pair_index,
            pair_cov_map: sc.pair_cov_map,
            context_id: sc.context_id,
        }
    }

    #[inline(always)]
    fn raw_slice<'a>(&self, raw_bytes: Option<&'a [u8]>) -> Option<&'a [u8]> {
        if self.raw_len == 0 {
            return None;
        }
        let off = self.raw_off as usize;
        raw_bytes?.get(off..off.wrapping_add(self.raw_len as usize))
    }
}

#[inline(always)]
fn raw_cov_array_covers(base: &[u8], offsets: &[u8], width: usize, idx: usize, cp: u32) -> bool {
    let off = if width == 2 {
        be::u16_at(offsets, idx.saturating_mul(2)).map(u32::from)
    } else if width == 3 {
        be::u24_at(offsets, idx.saturating_mul(3))
    } else {
        None
    };
    let Some(o) = off.filter(|&o| o != 0) else {
        return false;
    };
    let Some(slice) = base.get(usize::try_from(o).unwrap_or(usize::MAX)..) else {
        return false;
    };
    cov_raw_contains(slice, cp)
}

#[inline(always)]
fn read_uint_at(data: &[u8], at: usize, width: usize) -> Option<u32> {
    match width {
        2 => be::u16_at(data, at).map(u32::from),
        3 => be::u24_at(data, at),
        4 => be::u32_at(data, at),
        _ => None,
    }
}

fn parse_context_sub(raw: &[u8], base: RawSlice, ctx: &SequenceContext<'_>) -> Option<ParsedSub> {
    match ctx {
        SequenceContext::Glyphs { coverage, .. } | SequenceContext::Classes { coverage, .. } => {
            Some(ParsedSub::ContextRulePrimary {
                cov: RawCov::from_coverage(raw, coverage),
                sub: base,
            })
        }
        SequenceContext::Coverages { coverages, lookups } => Some(ParsedSub::ContextCoverages {
            base,
            offsets: RawSlice::from_slice(raw, coverages.offsets())?,
            lookups: RawSlice::from_slice(raw, lookups.data())?,
            width: u8::try_from(coverages.width()).ok()?,
        }),
    }
}

fn parse_chain_sub(
    raw: &[u8],
    base: RawSlice,
    ctx: &ChainedSequenceContext<'_>,
) -> Option<ParsedSub> {
    match ctx {
        ChainedSequenceContext::Glyphs { coverage, .. }
        | ChainedSequenceContext::Classes { coverage, .. } => Some(ParsedSub::ChainRulePrimary {
            cov: RawCov::from_coverage(raw, coverage),
            sub: base,
        }),
        ChainedSequenceContext::Coverages {
            backtrack,
            input,
            lookahead,
            lookups,
        } => Some(ParsedSub::ChainCoverages {
            base,
            bt: RawSlice::from_slice(raw, backtrack.offsets())?,
            inp: RawSlice::from_slice(raw, input.offsets())?,
            la: RawSlice::from_slice(raw, lookahead.offsets())?,
            lookups: RawSlice::from_slice(raw, lookups.data())?,
        }),
    }
}

#[cold]
#[inline(never)]
fn parse_parsed_sub_gsub(raw: &[u8], base: RawSlice, eff_type: u16, slice: &[u8]) -> ParsedSub {
    let Ok(parsed) = gsub_view::parse(eff_type, slice) else {
        return ParsedSub::Invalid;
    };
    let res = match &parsed {
        SubstSubtable::SingleDelta {
            coverage,
            delta,
            mask,
        } => Some(ParsedSub::GsubSingleDelta {
            cov: RawCov::from_coverage(raw, coverage),
            delta: *delta,
            mask: *mask,
        }),
        SubstSubtable::SingleList {
            coverage,
            substitutes,
        } => Some(ParsedSub::GsubSingleList {
            cov: RawCov::from_coverage(raw, coverage),
            subs: RawSlice::from_slice(raw, substitutes.data()).unwrap_or_else(RawSlice::empty),
            width: u8::try_from(substitutes.width()).unwrap_or(2),
        }),
        SubstSubtable::Multiple {
            coverage,
            sequences,
        } => {
            let format = be::u16_at(slice, 0).unwrap_or(0);
            let (cw, gw) = if format == 1 {
                (2usize, 2usize)
            } else {
                (4, 3)
            };
            let off_start = cw.saturating_add(2).saturating_add(gw);
            let off_len = sequences.len().saturating_mul(gw);
            Some(ParsedSub::GsubMultiple {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                offsets: RawSlice {
                    off: base
                        .off
                        .saturating_add(u32::try_from(off_start).unwrap_or(0)),
                    len: u32::try_from(off_len).unwrap_or(0),
                },
                width: u8::try_from(gw).unwrap_or(2),
            })
        }
        SubstSubtable::Alternate {
            coverage,
            alternate_sets,
        } => {
            let format = be::u16_at(slice, 0).unwrap_or(0);
            let (cw, gw) = if format == 1 {
                (2usize, 2usize)
            } else {
                (4, 3)
            };
            let off_start = cw.saturating_add(2).saturating_add(gw);
            let off_len = alternate_sets.len().saturating_mul(gw);
            Some(ParsedSub::GsubAlternate {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                offsets: RawSlice {
                    off: base
                        .off
                        .saturating_add(u32::try_from(off_start).unwrap_or(0)),
                    len: u32::try_from(off_len).unwrap_or(0),
                },
                width: u8::try_from(gw).unwrap_or(2),
            })
        }
        SubstSubtable::Ligature {
            coverage,
            ligature_sets,
        } => {
            let format = be::u16_at(slice, 0).unwrap_or(0);
            let (cw, gw) = if format == 1 {
                (2usize, 2usize)
            } else {
                (4, 3)
            };
            let off_start = cw.saturating_add(2).saturating_add(gw);
            let off_len = ligature_sets.len().saturating_mul(gw);
            Some(ParsedSub::GsubLigature {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                offsets: RawSlice {
                    off: base
                        .off
                        .saturating_add(u32::try_from(off_start).unwrap_or(0)),
                    len: u32::try_from(off_len).unwrap_or(0),
                },
                width: u8::try_from(gw).unwrap_or(2),
            })
        }
        SubstSubtable::ReverseChainSingle {
            coverage,
            backtrack,
            lookahead,
            substitutes,
        } => (|| -> Option<ParsedSub> {
            Some(ParsedSub::GsubReverseChain {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                bt: RawSlice::from_slice(raw, backtrack.offsets())?,
                la: RawSlice::from_slice(raw, lookahead.offsets())?,
                subs: RawSlice::from_slice(raw, substitutes.data())?,
                width: u8::try_from(substitutes.width()).ok()?,
            })
        })(),
        SubstSubtable::Context(ctx) => parse_context_sub(raw, base, ctx),
        SubstSubtable::ChainContext(ctx) => parse_chain_sub(raw, base, ctx),
    };
    res.unwrap_or(ParsedSub::Invalid)
}

#[cold]
#[inline(never)]
fn parse_parsed_sub_gpos(raw: &[u8], base: RawSlice, eff_type: u16, slice: &[u8]) -> ParsedSub {
    let Ok(parsed) = gpos_view::parse(eff_type, slice) else {
        return ParsedSub::Invalid;
    };
    let format = be::u16_at(slice, 0).unwrap_or(0);
    let res = match &parsed {
        PosSubtable::Single { coverage, value } => {
            let cw = if format == 1 { 2usize } else { 4 };
            let val_at = cw.saturating_add(4);
            Some(ParsedSub::GposSingle {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                val_off: base.off.saturating_add(u32::try_from(val_at).unwrap_or(0)),
                val_format: value.format.0,
            })
        }
        PosSubtable::SingleArray { coverage, values } => {
            let (cw, nw) = if format == 2 {
                (2usize, 2usize)
            } else {
                (4, 3)
            };
            let val_format = be::u16_at(slice, cw.saturating_add(2)).unwrap_or(0);
            let val_at = cw.saturating_add(4).saturating_add(nw);
            let count = u32::try_from(values.len()).unwrap_or(0);
            let val_len = values.len().saturating_mul(ValueFormat(val_format).size());
            Some(ParsedSub::GposSingleArray {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                values: RawSlice {
                    off: base.off.saturating_add(u32::try_from(val_at).unwrap_or(0)),
                    len: u32::try_from(val_len).unwrap_or(0),
                },
                count,
                val_format,
            })
        }
        PosSubtable::PairGlyphs {
            coverage,
            format1,
            format2,
            pair_sets,
        } => {
            let (cw, w) = if format == 1 {
                (2usize, 2usize)
            } else {
                (4, 3)
            };
            let off_at = cw.saturating_add(6).saturating_add(w);
            let off_len = pair_sets.len().saturating_mul(w);
            Some(ParsedSub::GposPairGlyphs {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                offsets: RawSlice {
                    off: base.off.saturating_add(u32::try_from(off_at).unwrap_or(0)),
                    len: u32::try_from(off_len).unwrap_or(0),
                },
                width: u8::try_from(w).unwrap_or(2),
                format1: format1.0,
                format2: format2.0,
            })
        }
        PosSubtable::PairClasses {
            coverage,
            format1,
            format2,
            class_def1,
            class_def2,
            class1_count,
            class2_count,
            ..
        } => {
            let cw = if format == 2 { 2usize } else { 4 };
            let at = cw.saturating_mul(3).saturating_add(10);
            let len = usize::from(*class1_count)
                .saturating_mul(usize::from(*class2_count))
                .saturating_mul(format1.size().saturating_add(format2.size()));
            Some(ParsedSub::GposPairClasses {
                cov: RawCov::from_coverage(raw, coverage),
                cd1: RawClassDef::from_class_def(raw, class_def1),
                cd2: RawClassDef::from_class_def(raw, class_def2),
                base,
                values: RawSlice {
                    off: base.off.saturating_add(u32::try_from(at).unwrap_or(0)),
                    len: u32::try_from(len).unwrap_or(0),
                },
                c1: *class1_count,
                c2: *class2_count,
                format1: format1.0,
                format2: format2.0,
            })
        }
        PosSubtable::Cursive {
            coverage,
            entry_exits,
        } => {
            let (cw, w) = if format == 1 {
                (2usize, 2usize)
            } else {
                (4, 3)
            };
            let rec_at = cw.saturating_add(2).saturating_add(w);
            let rec_len = entry_exits.len().saturating_mul(w.saturating_mul(2));
            Some(ParsedSub::GposCursive {
                cov: RawCov::from_coverage(raw, coverage),
                base,
                records: RawSlice {
                    off: base.off.saturating_add(u32::try_from(rec_at).unwrap_or(0)),
                    len: u32::try_from(rec_len).unwrap_or(0),
                },
                width: u8::try_from(w).unwrap_or(2),
            })
        }
        PosSubtable::MarkBase {
            mark_coverage,
            base_coverage,
            class_count,
            ..
        }
        | PosSubtable::MarkLig {
            mark_coverage,
            ligature_coverage: base_coverage,
            class_count,
            ..
        }
        | PosSubtable::MarkMark {
            mark1_coverage: mark_coverage,
            mark2_coverage: base_coverage,
            class_count,
            ..
        } => {
            let (cw, w) = if format == 1 {
                (2usize, 2usize)
            } else {
                (4, 3)
            };
            let marks_at = cw.saturating_mul(2).saturating_add(4);
            let second_at = marks_at.saturating_add(cw);
            let marks_rel = read_uint_at(slice, marks_at, cw)
                .filter(|&o| o != 0)
                .and_then(|o| usize::try_from(o).ok())
                .filter(|&o| slice.get(o..).is_some_and(|d| MarkArray::new(d, w).is_ok()));
            let marks = marks_rel.map_or_else(RawSlice::empty, |o| RawSlice {
                off: base.off.saturating_add(u32::try_from(o).unwrap_or(0)),
                len: base.len.saturating_sub(u32::try_from(o).unwrap_or(0)),
            });
            let second_rel = read_uint_at(slice, second_at, cw)
                .filter(|&o| o != 0)
                .and_then(|o| usize::try_from(o).ok())
                .filter(|&o| {
                    slice.get(o..).is_some_and(|d| match eff_type {
                        gpos_view::MARK_BASE => AnchorMatrix::new(d, *class_count, w, w).is_ok(),
                        gpos_view::MARK_LIG => LigatureArray::new(d, *class_count, w).is_ok(),
                        _ => AnchorMatrix::new(d, *class_count, 2, w).is_ok(),
                    })
                });
            let second = second_rel.map_or_else(RawSlice::empty, |o| RawSlice {
                off: base.off.saturating_add(u32::try_from(o).unwrap_or(0)),
                len: base.len.saturating_sub(u32::try_from(o).unwrap_or(0)),
            });
            Some(ParsedSub::GposMark {
                cov1: RawCov::from_coverage(raw, mark_coverage),
                cov2: RawCov::from_coverage(raw, base_coverage),
                marks,
                second,
                class_count: *class_count,
                width: u8::try_from(w).unwrap_or(2),
                kind: u8::try_from(eff_type).unwrap_or(0),
            })
        }
        PosSubtable::Context(ctx) => parse_context_sub(raw, base, ctx),
        PosSubtable::ChainContext(ctx) => parse_chain_sub(raw, base, ctx),
    };
    res.unwrap_or(ParsedSub::Invalid)
}

#[inline]
fn ensure_parsed_sub(
    lc: &mut LazyLayoutCache,
    table: usize,
    sub_idx: usize,
    meta: &LazySubMeta,
    raw_bytes: Option<&[u8]>,
) -> Option<ParsedSub> {
    let sc = lc.subtables.get(sub_idx)?;
    let id = sc.parsed_sub;
    if id < PARSED_SUB_INVALID {
        return lc.parsed_subs.get(id);
    }
    if id != PARSED_SUB_UNSET {
        return None;
    }
    let raw = raw_bytes?;
    let slice = meta.raw_slice(Some(raw))?;
    let base = RawSlice {
        off: meta.raw_off,
        len: meta.raw_len,
    };
    let parsed = if table == GSUB {
        parse_parsed_sub_gsub(raw, base, meta.effective_type, slice)
    } else {
        parse_parsed_sub_gpos(raw, base, meta.effective_type, slice)
    };
    if matches!(parsed, ParsedSub::Invalid) {
        if let Some(sc) = lc.subtables.get_mut(sub_idx) {
            sc.parsed_sub = PARSED_SUB_INVALID;
        }
        return None;
    }
    let stored = match lc.parsed_subs.push(parsed) {
        Some(new_id) => new_id,
        None => PARSED_SUB_FALLBACK,
    };
    if let Some(sc) = lc.subtables.get_mut(sub_idx) {
        sc.parsed_sub = stored;
    }
    if stored < PARSED_SUB_INVALID {
        Some(parsed)
    } else {
        None
    }
}

enum LazySubHit {
    Chain {
        pos: usize,
        id: ContextSubtableId,
        bt_len: usize,
        in_len: usize,
        la_len: usize,
        anchor_part: u8,
        anchor_idx: u8,
        records_off: u32,
        records_len: u32,
    },
    Context {
        pos: usize,
        id: ContextSubtableId,
        count: usize,
        records_off: u32,
        records_len: u32,
    },
    Other {
        pos: usize,
        meta: LazySubMeta,
    },
}

#[inline(always)]
fn lookup_records_slice<'a>(
    raw_bytes: Option<&'a [u8]>,
    off: u32,
    len: u32,
) -> Option<LookupRecords<'a>> {
    if len == 0 {
        return (off != 0).then_some(LookupRecords::from_bytes(&[]));
    }
    let off = off as usize;
    raw_bytes?
        .get(off..off.wrapping_add(len as usize))
        .map(LookupRecords::from_bytes)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn lazy_sub_hit_at<const TRACK_UNSAFE: bool>(
    lc: &LazyLayoutCache,
    sc: &LazySubtableCache,
    table_kind: usize,
    gsub_bytes: Option<&[u8]>,
    gpos_bytes: Option<&[u8]>,
    buffer_digest: &Digest,
    pos: usize,
    cur_cp: u32,
    covered: bool,
    check_sub_digest: bool,
) -> Option<LazySubHit> {
    let (chain_type, ctx_type) = if table_kind == GSUB {
        (gsub_view::CHAIN_CONTEXT, gsub_view::CONTEXT)
    } else {
        (gpos_view::CHAIN_CONTEXT, gpos_view::CONTEXT)
    };
    if check_sub_digest && !sc.digest.may_have(cur_cp) {
        return None;
    }
    if let Some(id) = sc.context_id {
        if sc.effective_type == chain_type
            && (sc.context_records_len != 0 || sc.context_records_off != 0)
            && let Some((bt_slots, in_slots, la_slots, anchor_part, anchor_idx)) =
                lc.context_chained_with_anchor(id)
        {
            let first = *in_slots.first()?;
            if !covered && !lc.context_covers(first, GlyphId(cur_cp), gsub_bytes, gpos_bytes) {
                return None;
            }
            let in_len = in_slots.len();
            let la_len = la_slots.len();
            if !TRACK_UNSAFE
                && !sc.digest_second.is_full()
                && (in_len >= 2 || (in_len == 1 && la_len >= 1))
                && !sc.digest_second.may_intersect(buffer_digest)
            {
                return None;
            }
            return Some(LazySubHit::Chain {
                pos,
                id,
                bt_len: bt_slots.len(),
                in_len,
                la_len,
                anchor_part,
                anchor_idx,
                records_off: sc.context_records_off,
                records_len: sc.context_records_len,
            });
        }
        if sc.effective_type == ctx_type
            && (sc.context_records_len != 0 || sc.context_records_off != 0)
            && let Some(slots) = lc.context_sequence(id)
        {
            let first = *slots.first()?;
            if !covered && !lc.context_covers(first, GlyphId(cur_cp), gsub_bytes, gpos_bytes) {
                return None;
            }
            let count = slots.len();
            if !TRACK_UNSAFE
                && count >= 2
                && !sc.digest_second.is_full()
                && !sc.digest_second.may_intersect(buffer_digest)
            {
                return None;
            }
            return Some(LazySubHit::Context {
                pos,
                id,
                count,
                records_off: sc.context_records_off,
                records_len: sc.context_records_len,
            });
        }
    }
    Some(LazySubHit::Other {
        pos,
        meta: LazySubMeta::from_cache(sc),
    })
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn next_lazy_sub_hit<const TRACK_UNSAFE: bool>(
    lc: &LazyLayoutCache,
    table_kind: usize,
    gsub_bytes: Option<&[u8]>,
    gpos_bytes: Option<&[u8]>,
    buffer_digest: &Digest,
    sub_start: usize,
    sub_len: usize,
    from_pos: usize,
    cur_cp: u32,
) -> Option<LazySubHit> {
    let subs = lc
        .subtables
        .get(sub_start..sub_start.wrapping_add(sub_len))?;
    let check_sub_digest = sub_len > 1;
    for (rel, sc) in subs.get(from_pos..)?.iter().enumerate() {
        let pos = from_pos.wrapping_add(rel);
        if let Some(hit) = lazy_sub_hit_at::<TRACK_UNSAFE>(
            lc,
            sc,
            table_kind,
            gsub_bytes,
            gpos_bytes,
            buffer_digest,
            pos,
            cur_cp,
            false,
            check_sub_digest,
        ) {
            return Some(hit);
        }
    }
    None
}

#[inline(always)]
fn ensure_lazy_subs_for_apply<'a>(
    plan: &ShapePlan<'a>,
    lc: Option<&mut LazyLayoutCache>,
    table_kind: usize,
    index: usize,
) -> Option<(usize, usize, bool)> {
    let lc = lc?;
    let (accel_built, sub_start, sub_len, use_rules) = if table_kind == GSUB {
        let e = ensure_lazy_gsub_entry_from_table(&plan.layout.gsub, lc, index)?;
        (
            e.accel_built,
            e.sub_start as usize,
            e.sub_len as usize,
            e.use_rules,
        )
    } else {
        let e = ensure_lazy_gpos_entry(plan, Some(lc), index)?;
        (
            e.accel_built,
            e.sub_start as usize,
            e.sub_len as usize,
            e.use_rules,
        )
    };
    if accel_built {
        return Some((sub_start, sub_len, use_rules));
    }
    let e = ensure_lazy_lookup_accel(plan, lc, table_kind, index)?;
    Some((e.sub_start as usize, e.sub_len as usize, e.use_rules))
}

#[inline]
fn apply_eager_lookup_at<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    cur_cp: u32,
) -> Option<bool> {
    if c.table == GSUB {
        let accel = c.plan.layout.gsub.lookup(index)?;
        if let [only] = accel.subtables.as_slice() {
            c.subtable_index = Some(0);
            return Some(super::gsub::apply::<TRACK_UNSAFE>(
                c,
                &only.table,
                only.digest_second,
                only.context,
            ));
        }
        return Some(accel.subtables.iter().enumerate().any(|(i, s)| {
            s.digest.may_have(cur_cp) && {
                c.subtable_index = Some(i);
                super::gsub::apply::<TRACK_UNSAFE>(c, &s.table, s.digest_second, s.context)
            }
        }));
    }
    let accel = c.plan.layout.gpos.lookup(index)?;
    if let [only] = accel.subtables.as_slice() {
        c.subtable_index = Some(0);
        return Some(super::gpos::apply::<TRACK_UNSAFE>(
            c,
            &only.table,
            only.index.as_deref(),
            None,
            None,
            only.digest_second,
            only.context,
        ));
    }
    Some(accel.subtables.iter().enumerate().any(|(i, s)| {
        s.digest.may_have(cur_cp) && {
            c.subtable_index = Some(i);
            super::gpos::apply::<TRACK_UNSAFE>(
                c,
                &s.table,
                s.index.as_deref(),
                None,
                None,
                s.digest_second,
                s.context,
            )
        }
    }))
}

/// A lookup at the current glyph.
#[inline]
fn apply_lazy_lookup_at<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    sub_start: usize,
    sub_len: usize,
    use_rules: bool,
    cur_cp: u32,
) -> bool {
    if !TRACK_UNSAFE
        && use_rules
        && c.buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm)
        && let Some(applied) = apply_by_rules(c, index, (sub_start, sub_len), cur_cp)
    {
        return applied;
    }
    apply_lazy_subtables::<TRACK_UNSAFE>(c, index, sub_start, sub_len, cur_cp, None)
}

/// The subtables of a lookup at the current glyph, or `only` one that
/// covers it.
#[cfg_attr(debug_assertions, inline(never))]
fn apply_lazy_subtables<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    sub_start: usize,
    sub_len: usize,
    cur_cp: u32,
    only: Option<usize>,
) -> bool {
    apply_lazy_subtables_with_win::<TRACK_UNSAFE>(c, index, sub_start, sub_len, cur_cp, only, None)
}

#[cfg_attr(debug_assertions, inline(never))]
fn apply_lazy_subtables_with_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    sub_start: usize,
    sub_len: usize,
    cur_cp: u32,
    only: Option<usize>,
    mut caller_win: Option<&mut NeighborWindow>,
) -> bool {
    let is_gsub = c.table == GSUB;
    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
    let raw_bytes = if is_gsub { gsub_bytes } else { gpos_bytes };
    let mut raw_lookup_cache: Option<Lookup<'a>> = None;
    let mut from_pos = only.unwrap_or(0);
    let sub_len = only.map_or(sub_len, |pos| pos.wrapping_add(1));
    let table = c.table;
    let mut list = if only.is_some() {
        None
    } else {
        c.buffer
            .lazy_cache
            .as_deref_mut()
            .and_then(|lc| candidates(c.plan, lc, table, index, (sub_start, sub_len), cur_cp))
    };
    let mut local_win: Option<NeighborWindow> = None;
    let multi_sub =
        only.is_none() && list.map_or(sub_len.saturating_sub(from_pos), |(_, left)| left) > 1;
    while from_pos < sub_len {
        let mut cov_index: Option<u32> = None;
        let hit = {
            let Some(lc) = c.buffer.lazy_cache.as_deref() else {
                break;
            };
            if let Some((at, left)) = &mut list {
                if *left == 0 {
                    break;
                }
                let Some(one) = lc.candidates.get(*at) else {
                    break;
                };
                *at = at.wrapping_add(1);
                *left = left.wrapping_sub(1);
                from_pos = one.subtable as usize;
                if one.kind == CandidateKind::Single {
                    c.subtable_index = Some(from_pos);
                    c.replace_glyph(one.value);
                    return true;
                }
                cov_index = Some(one.value);
                lc.subtables
                    .get(sub_start.wrapping_add(from_pos))
                    .and_then(|sc| {
                        lazy_sub_hit_at::<TRACK_UNSAFE>(
                            lc,
                            sc,
                            c.table,
                            gsub_bytes,
                            gpos_bytes,
                            &c.buffer.digest,
                            from_pos,
                            cur_cp,
                            true,
                            false,
                        )
                    })
            } else if only.is_some() {
                lc.subtables
                    .get(sub_start.wrapping_add(from_pos))
                    .and_then(|sc| {
                        lazy_sub_hit_at::<TRACK_UNSAFE>(
                            lc,
                            sc,
                            c.table,
                            gsub_bytes,
                            gpos_bytes,
                            &c.buffer.digest,
                            from_pos,
                            cur_cp,
                            true,
                            false,
                        )
                    })
            } else {
                next_lazy_sub_hit::<TRACK_UNSAFE>(
                    lc,
                    c.table,
                    gsub_bytes,
                    gpos_bytes,
                    &c.buffer.digest,
                    sub_start,
                    sub_len,
                    from_pos,
                    cur_cp,
                )
            }
        };
        let Some(hit) = hit else {
            if list.is_some() {
                continue;
            }
            break;
        };
        match hit {
            LazySubHit::Chain {
                pos,
                id,
                bt_len,
                in_len,
                la_len,
                anchor_part,
                anchor_idx,
                records_off,
                records_len,
            } => {
                from_pos = pos.wrapping_add(1);
                c.subtable_index = Some(pos);
                let has_more = list.map_or(from_pos < sub_len, |(_, left)| left > 0);
                let mut win = if let Some(w) = caller_win.as_deref_mut() {
                    Some(w)
                } else if multi_sub && (local_win.is_some() || has_more) {
                    Some(local_win.get_or_insert_with(NeighborWindow::new))
                } else {
                    None
                };
                if !TRACK_UNSAFE
                    && let Some(w) = win.as_deref_mut()
                    && !w.check_chain_id_anchor(
                        c,
                        id,
                        bt_len,
                        in_len,
                        la_len,
                        anchor_part,
                        usize::from(anchor_idx),
                    )
                {
                    continue;
                }
                let Some(lookups) = lookup_records_slice(raw_bytes, records_off, records_len)
                else {
                    continue;
                };
                if chain_context_apply_lookup_win::<TRACK_UNSAFE>(
                    c,
                    (
                        bt_len,
                        MatchFn::LazyCoverage {
                            id,
                            part: LAZY_PART_CHAIN_BT,
                            offset: 0,
                        },
                    ),
                    (
                        in_len,
                        MatchFn::LazyCoverage {
                            id,
                            part: LAZY_PART_CHAIN_IN,
                            offset: 1,
                        },
                    ),
                    (
                        la_len,
                        MatchFn::LazyCoverage {
                            id,
                            part: LAZY_PART_CHAIN_LA,
                            offset: 0,
                        },
                    ),
                    lookups,
                    win,
                ) {
                    return true;
                }
            }
            LazySubHit::Context {
                pos,
                id,
                count,
                records_off,
                records_len,
            } => {
                from_pos = pos.wrapping_add(1);
                c.subtable_index = Some(pos);
                let Some(lookups) = lookup_records_slice(raw_bytes, records_off, records_len)
                else {
                    continue;
                };
                let has_more = list.map_or(from_pos < sub_len, |(_, left)| left > 0);
                let win = if let Some(w) = caller_win.as_deref_mut() {
                    Some(w)
                } else if multi_sub && (local_win.is_some() || has_more) {
                    Some(local_win.get_or_insert_with(NeighborWindow::new))
                } else {
                    None
                };
                if context_apply_lookup_win::<TRACK_UNSAFE>(
                    c,
                    count,
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_SEQUENCE,
                        offset: 1,
                    },
                    lookups,
                    win,
                ) {
                    return true;
                }
            }
            LazySubHit::Other { pos, meta } => {
                from_pos = pos.wrapping_add(1);
                c.subtable_index = Some(pos);
                if !is_gsub
                    && meta.effective_type == gpos_view::PAIR
                    && let Some(slice) = meta.raw_slice(raw_bytes)
                    && let Some(applied) = super::gpos::apply_lazy_pair_fast::<TRACK_UNSAFE>(
                        c,
                        slice,
                        meta.pair_index,
                        meta.pair_cov_map,
                        meta.digest_second,
                        cov_index,
                    )
                {
                    if applied {
                        return true;
                    }
                    continue;
                }
                let is_ctx_other = if is_gsub {
                    matches!(
                        meta.effective_type,
                        gsub_view::CONTEXT
                            | gsub_view::CHAIN_CONTEXT
                            | gsub_view::REVERSE_CHAIN_SINGLE
                    )
                } else {
                    matches!(
                        meta.effective_type,
                        gpos_view::CONTEXT | gpos_view::CHAIN_CONTEXT
                    )
                };
                let has_more = list.map_or(from_pos < sub_len, |(_, left)| left > 0);
                let win = if !is_ctx_other {
                    None
                } else if let Some(w) = caller_win.as_deref_mut() {
                    Some(w)
                } else if multi_sub && (local_win.is_some() || has_more) {
                    Some(local_win.get_or_insert_with(NeighborWindow::new))
                } else {
                    None
                };
                let applied = if is_gsub {
                    apply_lazy_other_gsub::<TRACK_UNSAFE>(
                        c,
                        index,
                        sub_start,
                        pos,
                        &meta,
                        raw_bytes,
                        &mut raw_lookup_cache,
                        cov_index,
                        win,
                    )
                } else {
                    apply_lazy_other_gpos::<TRACK_UNSAFE>(
                        c,
                        index,
                        sub_start,
                        pos,
                        &meta,
                        raw_bytes,
                        &mut raw_lookup_cache,
                        cov_index,
                        win,
                    )
                };
                if applied {
                    return true;
                }
            }
        }
    }
    false
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn apply_parsed_context_coverages<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    raw: &'p [u8],
    base: RawSlice,
    offsets: RawSlice,
    lookups: RawSlice,
    width: usize,
    meta: &LazySubMeta,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let Some(base_slice) = base.get(raw) else {
        return false;
    };
    let Some(offs_slice) = offsets.get(raw) else {
        return false;
    };
    let Some(rec_slice) = lookups.get(raw) else {
        return false;
    };
    let cc = &c.plan.layout.context_coverages;
    let glyph = GlyphId(c.buffer.soa.codepoint_at(c.buffer.idx));
    let (count, input) = if let Some(slots) = meta.context_id.and_then(|id| cc.sequence(id)) {
        let Some(&first) = slots.first() else {
            return false;
        };
        if !cc.covers(first, glyph) {
            return false;
        }
        (
            slots.len(),
            MatchFn::PreindexedCoverage {
                index: cc,
                slots: slots.get(1..).unwrap_or(&[]),
            },
        )
    } else if let (Some(id), Some(lc)) = (meta.context_id, c.buffer.lazy_cache.as_deref())
        && let Some(slots) = lc.context_sequence(id)
    {
        let Some(&first) = slots.first() else {
            return false;
        };
        if !lc.context_covers(
            first,
            glyph,
            c.plan.layout.gsub.raw_bytes,
            c.plan.layout.gpos.raw_bytes,
        ) {
            return false;
        }
        (
            slots.len(),
            MatchFn::LazyCoverage {
                id,
                part: LAZY_PART_SEQUENCE,
                offset: 1,
            },
        )
    } else {
        if cov_index.is_none() && !raw_cov_array_covers(base_slice, offs_slice, width, 0, glyph.0) {
            return false;
        }
        let count = offs_slice.len().checked_div(width).unwrap_or(0);
        (
            count,
            MatchFn::RawCoverage {
                base: base_slice,
                offsets: offs_slice,
                width,
                start: 1,
            },
        )
    };
    if !TRACK_UNSAFE
        && count >= 2
        && !meta.digest_second.is_full()
        && !meta.digest_second.may_intersect(&c.buffer.digest)
    {
        return false;
    }
    context_apply_lookup_win::<TRACK_UNSAFE>(
        c,
        count,
        input,
        LookupRecords::from_bytes(rec_slice),
        win,
    )
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn apply_parsed_chain_coverages<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    raw: &'p [u8],
    base: RawSlice,
    bt: RawSlice,
    inp: RawSlice,
    la: RawSlice,
    lookups: RawSlice,
    meta: &LazySubMeta,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let (Some(base_slice), Some(bt_slice), Some(inp_slice), Some(la_slice), Some(rec_slice)) = (
        base.get(raw),
        bt.get(raw),
        inp.get(raw),
        la.get(raw),
        lookups.get(raw),
    ) else {
        return false;
    };
    let cc = &c.plan.layout.context_coverages;
    let glyph = GlyphId(c.buffer.soa.codepoint_at(c.buffer.idx));
    let (bt_match, in_match, la_match) = if let Some((bt_slots, in_slots, la_slots)) =
        meta.context_id.and_then(|id| cc.chained(id))
    {
        let Some(&first) = in_slots.first() else {
            return false;
        };
        if !cc.covers(first, glyph) {
            return false;
        }
        (
            (
                bt_slots.len(),
                MatchFn::PreindexedCoverage {
                    index: cc,
                    slots: bt_slots,
                },
            ),
            (
                in_slots.len(),
                MatchFn::PreindexedCoverage {
                    index: cc,
                    slots: in_slots.get(1..).unwrap_or(&[]),
                },
            ),
            (
                la_slots.len(),
                MatchFn::PreindexedCoverage {
                    index: cc,
                    slots: la_slots,
                },
            ),
        )
    } else if let (Some(id), Some(lc)) = (meta.context_id, c.buffer.lazy_cache.as_deref())
        && let Some((bt_slots, in_slots, la_slots)) = lc.context_chained(id)
    {
        let Some(&first) = in_slots.first() else {
            return false;
        };
        if !lc.context_covers(
            first,
            glyph,
            c.plan.layout.gsub.raw_bytes,
            c.plan.layout.gpos.raw_bytes,
        ) {
            return false;
        }
        (
            (
                bt_slots.len(),
                MatchFn::LazyCoverage {
                    id,
                    part: LAZY_PART_CHAIN_BT,
                    offset: 0,
                },
            ),
            (
                in_slots.len(),
                MatchFn::LazyCoverage {
                    id,
                    part: LAZY_PART_CHAIN_IN,
                    offset: 1,
                },
            ),
            (
                la_slots.len(),
                MatchFn::LazyCoverage {
                    id,
                    part: LAZY_PART_CHAIN_LA,
                    offset: 0,
                },
            ),
        )
    } else {
        if cov_index.is_none() && !raw_cov_array_covers(base_slice, inp_slice, 2, 0, glyph.0) {
            return false;
        }
        (
            (
                bt_slice.len() / 2,
                MatchFn::RawCoverage {
                    base: base_slice,
                    offsets: bt_slice,
                    width: 2,
                    start: 0,
                },
            ),
            (
                inp_slice.len() / 2,
                MatchFn::RawCoverage {
                    base: base_slice,
                    offsets: inp_slice,
                    width: 2,
                    start: 1,
                },
            ),
            (
                la_slice.len() / 2,
                MatchFn::RawCoverage {
                    base: base_slice,
                    offsets: la_slice,
                    width: 2,
                    start: 0,
                },
            ),
        )
    };
    if !TRACK_UNSAFE
        && !meta.digest_second.is_full()
        && (in_match.0 >= 2 || (in_match.0 == 1 && la_match.0 >= 1))
        && !meta.digest_second.may_intersect(&c.buffer.digest)
    {
        return false;
    }
    chain_context_apply_lookup_win::<TRACK_UNSAFE>(
        c,
        bt_match,
        in_match,
        la_match,
        LookupRecords::from_bytes(rec_slice),
        win,
    )
}

#[cfg_attr(debug_assertions, inline(never))]
#[allow(clippy::too_many_arguments)]
fn apply_parsed_gsub<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    parsed: ParsedSub,
    raw: &'a [u8],
    meta: &LazySubMeta,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let glyph = c.buffer.soa.codepoint_at(c.buffer.idx);
    match parsed {
        ParsedSub::Invalid => false,
        ParsedSub::GsubSingleDelta { cov, delta, mask } => {
            if cov_index.is_none() && cov.get(raw, glyph).is_none() {
                return false;
            }
            c.replace_glyph(glyph.wrapping_add(delta) & mask);
            true
        }
        ParsedSub::GsubSingleList { cov, subs, width } => {
            let Some(index) = cov_index.or_else(|| cov.get(raw, glyph)) else {
                return false;
            };
            let w = usize::from(width);
            let Some(sub) = usize::try_from(index).ok().and_then(|i| {
                subs.get(raw)
                    .and_then(|s| read_uint_at(s, i.checked_mul(w)?, w))
            }) else {
                return false;
            };
            c.replace_glyph(sub);
            true
        }
        ParsedSub::GsubMultiple {
            cov,
            base,
            offsets,
            width,
        } => {
            let Some(index) = cov_index.or_else(|| cov.get(raw, glyph)) else {
                return false;
            };
            let w = usize::from(width);
            let seq = (|| {
                let i = usize::try_from(index).ok()?;
                let offs = offsets.get(raw)?;
                let o = read_uint_at(offs, i.checked_mul(w)?, w).filter(|&o| o != 0)?;
                let base_slice = base.get(raw)?;
                let d = base_slice.get(usize::try_from(o).ok()?..)?;
                let count = usize::from(be::u16_at(d, 0)?);
                let byte_len = count.checked_mul(w)?;
                d.get(2..2usize.checked_add(byte_len)?)
            })();
            match seq {
                Some(data) => super::gsub::apply_sequence_data(c, data, w),
                None => {
                    c.buffer.delete_glyph();
                    true
                }
            }
        }
        ParsedSub::GsubAlternate {
            cov,
            base,
            offsets,
            width,
        } => {
            let Some(index) = cov_index.or_else(|| cov.get(raw, glyph)) else {
                return false;
            };
            let w = usize::from(width);
            let alt = (|| {
                let i = usize::try_from(index).ok()?;
                let offs = offsets.get(raw)?;
                let o = read_uint_at(offs, i.checked_mul(w)?, w).filter(|&o| o != 0)?;
                let base_slice = base.get(raw)?;
                let d = base_slice.get(usize::try_from(o).ok()?..)?;
                let count = usize::from(be::u16_at(d, 0)?);
                let byte_len = count.checked_mul(w)?;
                d.get(2..2usize.checked_add(byte_len)?)
            })();
            match alt {
                Some(data) => super::gsub::apply_alternates_data(c, data, w),
                None => false,
            }
        }
        ParsedSub::GsubLigature {
            cov,
            base,
            offsets,
            width,
        } => {
            let Some(index) = cov_index.or_else(|| cov.get(raw, glyph)) else {
                return false;
            };
            let w = usize::from(width);
            let Some(set) = (|| {
                let i = usize::try_from(index).ok()?;
                let offs = offsets.get(raw)?;
                let o = read_uint_at(offs, i.checked_mul(w)?, w).filter(|&o| o != 0)?;
                let base_slice = base.get(raw)?;
                let d = base_slice.get(usize::try_from(o).ok()?..)?;
                gsub_view::LigatureSet::new(d, w).ok()
            })() else {
                return false;
            };
            let ligs = (0..set.len()).filter_map(|i| set.get(i).ok().flatten());
            super::gsub::apply_ligature_set::<TRACK_UNSAFE>(c, ligs, meta.digest_second)
        }
        ParsedSub::GsubReverseChain {
            cov,
            base,
            bt,
            la,
            subs,
            width,
        } => {
            let Some(index) = cov_index.or_else(|| cov.get(raw, glyph)) else {
                return false;
            };
            if c.nesting_level_left != MAX_NESTING_LEVEL {
                return false;
            }
            let w = usize::from(width);
            let Some(sub) = usize::try_from(index).ok().and_then(|i| {
                subs.get(raw)
                    .and_then(|s| read_uint_at(s, i.checked_mul(w)?, w))
            }) else {
                return false;
            };
            let cc = &c.plan.layout.context_coverages;
            let (Some(base_slice), Some(bt_slice), Some(la_slice)) =
                (base.get(raw), bt.get(raw), la.get(raw))
            else {
                return false;
            };
            let (bt_len, bt_match, la_len, la_match) = if let Some((bt_slots, la_slots)) =
                meta.context_id.and_then(|id| cc.reverse_chain(id))
            {
                (
                    bt_slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: bt_slots,
                    },
                    la_slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: la_slots,
                    },
                )
            } else if let (Some(id), Some(lc)) = (meta.context_id, c.buffer.lazy_cache.as_deref())
                && let Some((bt_slots, la_slots)) = lc.context_reverse_chain(id)
            {
                (
                    bt_slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_REV_BT,
                        offset: 0,
                    },
                    la_slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_REV_LA,
                        offset: 0,
                    },
                )
            } else {
                (
                    bt_slice.len().checked_div(w).unwrap_or(0),
                    MatchFn::RawCoverage {
                        base: base_slice,
                        offsets: bt_slice,
                        width: w,
                        start: 0,
                    },
                    la_slice.len().checked_div(w).unwrap_or(0),
                    MatchFn::RawCoverage {
                        base: base_slice,
                        offsets: la_slice,
                        width: w,
                        start: 0,
                    },
                )
            };
            let idx = c.buffer.idx;
            super::gsub::apply_reverse_chain_with::<TRACK_UNSAFE>(
                c, sub, bt_len, bt_match, la_len, la_match, idx, win,
            )
        }
        ParsedSub::ContextCoverages {
            base,
            offsets,
            lookups,
            width,
        } => apply_parsed_context_coverages::<TRACK_UNSAFE>(
            c,
            raw,
            base,
            offsets,
            lookups,
            usize::from(width),
            meta,
            cov_index,
            win,
        ),
        ParsedSub::ChainCoverages {
            base,
            bt,
            inp,
            la,
            lookups,
        } => apply_parsed_chain_coverages::<TRACK_UNSAFE>(
            c, raw, base, bt, inp, la, lookups, meta, cov_index, win,
        ),
        ParsedSub::ContextRulePrimary { cov, sub } => {
            if cov_index.is_none() && cov.get(raw, glyph).is_none() {
                return false;
            }
            let Some(slice) = sub.get(raw) else {
                return false;
            };
            let Ok(ctx) = SequenceContext::new(slice) else {
                return false;
            };
            if cov_index.is_some() {
                apply_context_cold_win::<TRACK_UNSAFE>(c, &ctx, win)
            } else {
                apply_context_win::<TRACK_UNSAFE>(c, &ctx, meta.digest_second, meta.context_id, win)
            }
        }
        ParsedSub::ChainRulePrimary { cov, sub } => {
            if cov_index.is_none() && cov.get(raw, glyph).is_none() {
                return false;
            }
            let Some(slice) = sub.get(raw) else {
                return false;
            };
            let Ok(ctx) = ChainedSequenceContext::new(slice) else {
                return false;
            };
            if cov_index.is_some() {
                apply_chain_context_cold_win::<TRACK_UNSAFE>(c, &ctx, win)
            } else {
                apply_chain_context_win::<TRACK_UNSAFE>(
                    c,
                    &ctx,
                    meta.digest_second,
                    meta.context_id,
                    win,
                )
            }
        }
        _ => false,
    }
}

#[cfg_attr(debug_assertions, inline(never))]
#[allow(clippy::too_many_arguments)]
fn apply_parsed_gpos<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    parsed: ParsedSub,
    raw: &'a [u8],
    meta: &LazySubMeta,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let glyph = c.buffer.soa.codepoint_at(c.buffer.idx);
    match parsed {
        ParsedSub::Invalid => false,
        ParsedSub::GposSingle {
            cov,
            base,
            val_off,
            val_format,
        } => {
            if cov_index.is_none() && cov.get(raw, glyph).is_none() {
                return false;
            }
            let Some(base_slice) = base.get(raw) else {
                return false;
            };
            let val_bytes = usize::try_from(val_off)
                .ok()
                .and_then(|o| raw.get(o..))
                .unwrap_or(&[]);
            let v = ValueRecord::read(val_bytes, base_slice, ValueFormat(val_format));
            super::gpos::apply_single_value(c, &v)
        }
        ParsedSub::GposSingleArray {
            cov,
            base,
            values,
            count,
            val_format,
        } => {
            let Some(index) = cov_index.or_else(|| cov.get(raw, glyph)) else {
                return false;
            };
            let Some(i) = usize::try_from(index)
                .ok()
                .filter(|&i| i < usize::try_from(count).unwrap_or(usize::MAX))
            else {
                return false;
            };
            let vf = ValueFormat(val_format);
            let Some(val_bytes) = values
                .get(raw)
                .and_then(|vs| i.checked_mul(vf.size()).and_then(|at| vs.get(at..)))
            else {
                return false;
            };
            let Some(base_slice) = base.get(raw) else {
                return false;
            };
            let v = ValueRecord::read(val_bytes, base_slice, vf);
            super::gpos::apply_single_value(c, &v)
        }
        ParsedSub::GposPairGlyphs {
            cov,
            base,
            offsets,
            width,
            format1,
            format2,
        } => {
            let cov_idx = if cov_index.is_some() {
                cov_index
            } else if let Some(mi) = meta.pair_cov_map
                && let Some(m) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.pair_cov_maps.get(mi as usize))
            {
                m.get(GlyphId(glyph))
            } else {
                cov.get(raw, glyph)
            };
            let Some(index) = cov_idx else {
                return false;
            };
            let idx = c.buffer.idx;
            let Some(pos) = super::gpos::next_pair_pos::<TRACK_UNSAFE>(c, idx) else {
                return false;
            };
            let second = GlyphId(c.buffer.soa.codepoint_at(pos));
            if !meta.digest_second.is_full() && !meta.digest_second.may_have(second.0) {
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                return false;
            }
            let w = usize::from(width);
            let (f1, f2) = (ValueFormat(format1), ValueFormat(format2));
            let set = (|| {
                let i = usize::try_from(index).ok()?;
                let offs = offsets.get(raw)?;
                let o = read_uint_at(offs, i.checked_mul(w)?, w).filter(|&o| o != 0)?;
                let base_slice = base.get(raw)?;
                let d = base_slice.get(usize::try_from(o).ok()?..)?;
                PairSet::new(d, w, f1, f2).ok()
            })();
            super::gpos::apply_pair_glyph_set::<TRACK_UNSAFE>(c, set, idx, pos, second, f1, f2)
        }
        ParsedSub::GposPairClasses {
            cov,
            cd1,
            cd2,
            base,
            values,
            c1,
            c2,
            format1,
            format2,
        } => {
            let covers = if cov_index.is_some() {
                true
            } else if let Some(pi) = meta.pair_index
                && let Some(p) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.pair_indexes.get(pi as usize))
            {
                if p.has_all() {
                    p.covers_indexed(GlyphId(glyph))
                } else {
                    cov.get(raw, glyph).is_some()
                }
            } else {
                cov.get(raw, glyph).is_some()
            };
            if !covers {
                return false;
            }
            let idx = c.buffer.idx;
            let Some(pos) = super::gpos::next_pair_pos::<TRACK_UNSAFE>(c, idx) else {
                return false;
            };
            let second = GlyphId(c.buffer.soa.codepoint_at(pos));
            if !meta.digest_second.is_full() && !meta.digest_second.may_have(second.0) {
                let k1 = if let Some(pi) = meta.pair_index
                    && let Some(p) = c
                        .buffer
                        .lazy_cache
                        .as_deref()
                        .and_then(|lc| lc.pair_indexes.get(pi as usize))
                    && p.has_all()
                {
                    p.class1_indexed(GlyphId(glyph))
                } else {
                    cd1.get(raw, glyph)
                };
                if k1 >= u32::from(c1) || c2 == 0 {
                    if TRACK_UNSAFE {
                        c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                    }
                    return false;
                }
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                c.buffer.idx = pos;
                return true;
            }
            let (k1, k2) = if let Some(pi) = meta.pair_index
                && let Some(p) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.pair_indexes.get(pi as usize))
                && p.has_all()
            {
                (p.class1_indexed(GlyphId(glyph)), p.class2_indexed(second))
            } else {
                (cd1.get(raw, glyph), cd2.get(raw, second.0))
            };
            let (Some(base_slice), Some(val_slice)) = (base.get(raw), values.get(raw)) else {
                return false;
            };
            super::gpos::apply_pair_class_values::<TRACK_UNSAFE>(
                c,
                idx,
                pos,
                k1,
                k2,
                c1,
                c2,
                ValueFormat(format1),
                ValueFormat(format2),
                base_slice,
                val_slice,
            )
        }
        ParsedSub::GposCursive {
            cov,
            base,
            records,
            width,
        } => {
            let Some(entry_idx) = cov_index.or_else(|| cov.get(raw, glyph)) else {
                return false;
            };
            let (Some(base_slice), Some(rec_slice)) = (base.get(raw), records.get(raw)) else {
                return false;
            };
            super::gpos::apply_cursive_raw::<TRACK_UNSAFE>(
                c,
                entry_idx,
                base_slice,
                rec_slice,
                usize::from(width),
                |g| cov.get(raw, g),
            )
        }
        ParsedSub::GposMark {
            cov1,
            cov2,
            marks,
            second,
            class_count,
            width,
            kind,
        } => {
            let Some(mark_index) = cov_index.or_else(|| cov1.get(raw, glyph)) else {
                return false;
            };
            let w = usize::from(width);
            let marks_arr = marks
                .get(raw)
                .and_then(|s| MarkArray::new(s, w).ok())
                .unwrap_or(MarkArray::empty());
            match u16::from(kind) {
                gpos_view::MARK_BASE => {
                    let bases = second
                        .get(raw)
                        .and_then(|s| AnchorMatrix::new(s, class_count, w, w).ok())
                        .unwrap_or(AnchorMatrix::empty());
                    super::gpos::apply_mark_base_with::<TRACK_UNSAFE>(
                        c,
                        mark_index,
                        class_count,
                        &marks_arr,
                        &bases,
                        |g| cov2.get(raw, g),
                    )
                }
                gpos_view::MARK_LIG => {
                    let ligs = second
                        .get(raw)
                        .and_then(|s| LigatureArray::new(s, class_count, w).ok())
                        .unwrap_or(LigatureArray::empty());
                    super::gpos::apply_mark_lig_with::<TRACK_UNSAFE>(
                        c,
                        mark_index,
                        class_count,
                        &marks_arr,
                        &ligs,
                        |g| cov2.get(raw, g),
                    )
                }
                _ => {
                    let mark2s = second
                        .get(raw)
                        .and_then(|s| AnchorMatrix::new(s, class_count, 2, w).ok())
                        .unwrap_or(AnchorMatrix::empty());
                    super::gpos::apply_mark_mark_with::<TRACK_UNSAFE>(
                        c,
                        mark_index,
                        class_count,
                        &marks_arr,
                        &mark2s,
                        |g| cov2.get(raw, g),
                    )
                }
            }
        }
        ParsedSub::ContextCoverages {
            base,
            offsets,
            lookups,
            width,
        } => apply_parsed_context_coverages::<TRACK_UNSAFE>(
            c,
            raw,
            base,
            offsets,
            lookups,
            usize::from(width),
            meta,
            cov_index,
            win,
        ),
        ParsedSub::ChainCoverages {
            base,
            bt,
            inp,
            la,
            lookups,
        } => apply_parsed_chain_coverages::<TRACK_UNSAFE>(
            c, raw, base, bt, inp, la, lookups, meta, cov_index, win,
        ),
        ParsedSub::ContextRulePrimary { cov, sub } => {
            if cov_index.is_none() && cov.get(raw, glyph).is_none() {
                return false;
            }
            let Some(slice) = sub.get(raw) else {
                return false;
            };
            let Ok(ctx) = SequenceContext::new(slice) else {
                return false;
            };
            if cov_index.is_some() {
                apply_context_cold_win::<TRACK_UNSAFE>(c, &ctx, win)
            } else {
                apply_context_win::<TRACK_UNSAFE>(c, &ctx, meta.digest_second, meta.context_id, win)
            }
        }
        ParsedSub::ChainRulePrimary { cov, sub } => {
            if cov_index.is_none() && cov.get(raw, glyph).is_none() {
                return false;
            }
            let Some(slice) = sub.get(raw) else {
                return false;
            };
            let Ok(ctx) = ChainedSequenceContext::new(slice) else {
                return false;
            };
            if cov_index.is_some() {
                apply_chain_context_cold_win::<TRACK_UNSAFE>(c, &ctx, win)
            } else {
                apply_chain_context_win::<TRACK_UNSAFE>(
                    c,
                    &ctx,
                    meta.digest_second,
                    meta.context_id,
                    win,
                )
            }
        }
        _ => false,
    }
}

#[cfg_attr(debug_assertions, inline(never))]
#[allow(clippy::too_many_arguments)]
fn apply_lazy_other_gsub<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    sub_start: usize,
    pos: usize,
    meta: &LazySubMeta,
    raw_bytes: Option<&'a [u8]>,
    raw_lookup_cache: &mut Option<Lookup<'a>>,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let sub_idx = sub_start.wrapping_add(pos);
    if let (Some(raw), Some(lc)) = (raw_bytes, c.buffer.lazy_cache.as_deref_mut())
        && let Some(parsed) = ensure_parsed_sub(lc, GSUB, sub_idx, meta, Some(raw))
    {
        return apply_parsed_gsub::<TRACK_UNSAFE>(c, parsed, raw, meta, cov_index, win);
    }
    let parse_sub = |raw_cache: &mut Option<Lookup<'a>>| -> Option<SubstSubtable<'a>> {
        if let Some(slice) = meta.raw_slice(raw_bytes) {
            return gsub_view::parse(meta.effective_type, slice).ok();
        }
        if raw_cache.is_none() {
            *raw_cache = c
                .plan
                .layout
                .gsub
                .raw_lookup(index)
                .filter(|l| l.extension_types_agree(gsub_view::EXTENSION));
        }
        raw_cache.as_ref().and_then(|l| nth_valid_gsub(l, pos))
    };
    if let Some(table) = parse_sub(raw_lookup_cache) {
        super::gsub::apply_covered_win::<TRACK_UNSAFE>(
            c,
            &table,
            meta.digest_second,
            meta.context_id,
            cov_index,
            win,
        )
    } else {
        false
    }
}

#[cfg_attr(debug_assertions, inline(never))]
#[allow(clippy::too_many_arguments)]
fn apply_lazy_other_gpos<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    sub_start: usize,
    pos: usize,
    meta: &LazySubMeta,
    raw_bytes: Option<&'a [u8]>,
    raw_lookup_cache: &mut Option<Lookup<'a>>,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let sub_idx = sub_start.wrapping_add(pos);
    if let (Some(raw), Some(lc)) = (raw_bytes, c.buffer.lazy_cache.as_deref_mut())
        && let Some(parsed) = ensure_parsed_sub(lc, GPOS, sub_idx, meta, Some(raw))
    {
        return apply_parsed_gpos::<TRACK_UNSAFE>(c, parsed, raw, meta, cov_index, win);
    }
    let parse_sub = |raw_cache: &mut Option<Lookup<'a>>| -> Option<PosSubtable<'a>> {
        if let Some(slice) = meta.raw_slice(raw_bytes) {
            return gpos_view::parse(meta.effective_type, slice).ok();
        }
        if raw_cache.is_none() {
            *raw_cache = c
                .plan
                .layout
                .gpos
                .raw_lookup(index)
                .filter(|l| l.extension_types_agree(gpos_view::EXTENSION));
        }
        raw_cache.as_ref().and_then(|l| nth_valid_gpos(l, pos))
    };
    if let Some(table) = parse_sub(raw_lookup_cache) {
        super::gpos::apply_covered_win::<TRACK_UNSAFE>(
            c,
            &table,
            None,
            meta.pair_index,
            meta.pair_cov_map,
            meta.digest_second,
            meta.context_id,
            cov_index,
            win,
        )
    } else {
        false
    }
}

fn apply_raw_lookup_at<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
) -> bool {
    if c.table == GSUB {
        let Some(lookup) = c
            .plan
            .layout
            .gsub
            .raw_lookup(index)
            .filter(|l| l.extension_types_agree(gsub_view::EXTENSION))
        else {
            return false;
        };
        let mut pos = 0usize;
        for k in 0..lookup.num_subtables() {
            let Ok(table) = gsub_view::subtable(&lookup, k) else {
                continue;
            };
            c.subtable_index = Some(pos);
            if super::gsub::apply::<TRACK_UNSAFE>(c, &table, Digest::full(), None) {
                return true;
            }
            pos = pos.wrapping_add(1);
        }
        return false;
    }
    let Some(lookup) = c
        .plan
        .layout
        .gpos
        .raw_lookup(index)
        .filter(|l| l.extension_types_agree(gpos_view::EXTENSION))
    else {
        return false;
    };
    let mut pos = 0usize;
    for k in 0..lookup.num_subtables() {
        let Ok(table) = gpos_view::subtable(&lookup, k) else {
            continue;
        };
        c.subtable_index = Some(pos);
        if super::gpos::apply::<TRACK_UNSAFE>(c, &table, None, None, None, Digest::full(), None) {
            return true;
        }
        pos = pos.wrapping_add(1);
    }
    false
}

fn accel_apply_mode<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    _use_cache: bool,
) -> bool {
    let cur_cp = c
        .buffer
        .soa
        .codepoints
        .get(c.buffer.idx)
        .copied()
        .unwrap_or(0);
    if let Some(applied) = apply_eager_lookup_at::<TRACK_UNSAFE>(c, index, cur_cp) {
        return applied;
    }
    if let Some((sub_start, sub_len, use_rules)) =
        ensure_lazy_subs_for_apply(c.plan, c.buffer.lazy_cache.as_deref_mut(), c.table, index)
    {
        return apply_lazy_lookup_at::<TRACK_UNSAFE>(
            c, index, sub_start, sub_len, use_rules, cur_cp,
        );
    }
    apply_raw_lookup_at::<TRACK_UNSAFE>(c, index)
}

pub(super) fn nth_valid_gsub<'a>(lookup: &Lookup<'a>, target: usize) -> Option<SubstSubtable<'a>> {
    let mut pos = 0usize;
    for k in 0..lookup.num_subtables() {
        if let Ok(t) = gsub_view::subtable(lookup, k) {
            if pos == target {
                return Some(t);
            }
            pos = pos.wrapping_add(1);
        }
    }
    None
}

fn nth_valid_gpos<'a>(lookup: &Lookup<'a>, target: usize) -> Option<PosSubtable<'a>> {
    let mut pos = 0usize;
    for k in 0..lookup.num_subtables() {
        if let Ok(t) = gpos_view::subtable(lookup, k) {
            if pos == target {
                return Some(t);
            }
            pos = pos.wrapping_add(1);
        }
    }
    None
}

#[derive(PartialEq)]
enum LigBase {
    NotChecked,
    MayNotSkip,
    MaySkip,
}

#[inline(always)]
fn match_input_check_at(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    i: usize,
    first_lig_id: u8,
    first_lig_comp: u8,
    ligbase: &mut LigBase,
    positions: &mut MatchPositions,
    total: &mut u32,
) -> Result<(), usize> {
    let at = c.iter_input.idx;
    positions.set(i, at);
    let lp = c.buffer.soa.lig_props_at(at);
    if lp == 0 && (first_lig_id == 0 || first_lig_comp == 0) {
        *total = total.wrapping_add(1);
        return Ok(());
    }
    let this_lig_id = lp >> 5;
    let this_lig_comp = if lp & crate::buffer::IS_LIG_BASE != 0 {
        0
    } else {
        lp & 0x0F
    };
    if first_lig_id != 0 && first_lig_comp != 0 {
        if first_lig_id != this_lig_id || first_lig_comp != this_lig_comp {
            if *ligbase == LigBase::NotChecked {
                let mut found = false;
                let mut j = c.buffer.backtrack_len();
                while j > 0 && c.buffer.out_soa().lig_id_at(j.wrapping_sub(1)) == first_lig_id {
                    if c.buffer.out_soa().lig_comp_at(j.wrapping_sub(1)) == 0 {
                        j = j.wrapping_sub(1);
                        found = true;
                        break;
                    }
                    j = j.wrapping_sub(1);
                }
                *ligbase = if found && c.may_skip_out_at(Which::Input, j) == Skip::Yes {
                    LigBase::MaySkip
                } else {
                    LigBase::MayNotSkip
                };
            }
            if *ligbase == LigBase::MayNotSkip {
                return Err(c.buffer.idx);
            }
        }
    } else if this_lig_id != 0 && this_lig_comp != 0 && this_lig_id != first_lig_id {
        return Err(c.buffer.idx);
    }
    *total = total.wrapping_add(u32::from(c.buffer.soa.lig_num_comps_in_ligation_at(at)));
    Ok(())
}

#[inline(always)]
fn match_input_props0_zero_lig<F>(
    idx: usize,
    count: usize,
    syl_limit: usize,
    soa: &SoaColumns,
    positions: &mut MatchPositions,
    iter_input: &mut Iter<'_>,
    mut matches: F,
) -> Result<(usize, u32), usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let lmask = iter_input.mask;
    let end = iter_input.end;
    let start = idx.wrapping_add(1);
    let need = count.wrapping_sub(1);
    let (Some(cps), Some(masks), Some(gps), Some(colds)) = (
        soa.codepoints.get(start..end),
        soa.masks.get(start..end),
        soa.glyph_props.get(start..end),
        soa.cold.get(start..end),
    ) else {
        return Err(end);
    };
    let avail = cps.len().min(masks.len()).min(gps.len()).min(colds.len());
    if count == 2 {
        if avail == 0 {
            return Err(end);
        }
        let cp = cps.first().copied().unwrap_or(0);
        let mask = masks.first().copied().unwrap_or(0);
        if mask & lmask == 0 || start >= syl_limit || !matches(0, cp) {
            return Err(start.wrapping_add(1));
        }
        let gp = gps.first().copied().unwrap_or(0);
        let lp = colds.first().map_or(0, |c| c.lig_props);
        let comp = if lp == 0 {
            1
        } else {
            let this_lig_id = lp >> 5;
            let this_lig_comp = if lp & crate::buffer::IS_LIG_BASE != 0 {
                0
            } else {
                lp & 0x0F
            };
            if this_lig_id != 0 && this_lig_comp != 0 {
                return Err(idx);
            }
            if (gp & gprops::MULTIPLIED != 0) && this_lig_comp != 0 {
                0
            } else if (gp & gprops::LIGATURE != 0) && (lp & crate::buffer::IS_LIG_BASE != 0) {
                lp & 0x0F
            } else {
                1
            }
        };
        positions.set(0, idx);
        positions.set(1, start);
        iter_input.idx = start;
        iter_input.data_pos = 1;
        let first_comps = u32::from(soa.lig_num_comps_at(idx));
        return Ok((
            start.wrapping_add(1),
            u32::from(comp).wrapping_add(first_comps),
        ));
    }
    let max_rel = syl_limit.saturating_sub(start);
    let avail_need = need.min(avail);
    let steps = avail_need.min(max_rel);
    let mut total: u32 = 0;
    let (Some(cps), Some(masks), Some(gps), Some(colds)) = (
        cps.get(..steps),
        masks.get(..steps),
        gps.get(..steps),
        colds.get(..steps),
    ) else {
        return Err(end);
    };
    for rel in 0..steps {
        let cp = cps.get(rel).copied().unwrap_or(0);
        let mask = masks.get(rel).copied().unwrap_or(0);
        let next = start.wrapping_add(rel);
        if mask & lmask == 0 || !matches(rel, cp) {
            return Err(next.wrapping_add(1));
        }
        positions.set(rel.wrapping_add(1), next);
        let lp = colds.get(rel).map_or(0, |c| c.lig_props);
        if lp == 0 {
            total = total.wrapping_add(1);
        } else {
            let this_lig_id = lp >> 5;
            let this_lig_comp = if lp & crate::buffer::IS_LIG_BASE != 0 {
                0
            } else {
                lp & 0x0F
            };
            if this_lig_id != 0 && this_lig_comp != 0 {
                return Err(idx);
            }
            let gp = gps.get(rel).copied().unwrap_or(0);
            let comps = if (gp & gprops::MULTIPLIED != 0) && this_lig_comp != 0 {
                0
            } else if (gp & gprops::LIGATURE != 0) && (lp & crate::buffer::IS_LIG_BASE != 0) {
                lp & 0x0F
            } else {
                1
            };
            total = total.wrapping_add(u32::from(comps));
        }
    }
    if steps < need {
        if max_rel < avail_need {
            return Err(start.wrapping_add(max_rel).wrapping_add(1));
        }
        return Err(end);
    }
    iter_input.idx = start.wrapping_add(steps.wrapping_sub(1));
    iter_input.data_pos = steps;
    let first_comps = u32::from(soa.lig_num_comps_at(idx));
    positions.set(0, idx);
    Ok((start.wrapping_add(steps), total.wrapping_add(first_comps)))
}

#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn match_input_props0_lig(
    idx: usize,
    count: usize,
    first_lig_id: u8,
    first_lig_comp: u8,
    lmask: Mask,
    syl_limit: usize,
    soa: &SoaColumns,
    positions: &mut MatchPositions,
    iter_input: &mut Iter<'_>,
    matches: &mut dyn FnMut(usize, u32) -> bool,
) -> Result<(usize, u32), usize> {
    let end = iter_input.end;
    let start = idx.wrapping_add(1);
    let need = count.wrapping_sub(1);
    let (Some(cps), Some(masks), Some(gps), Some(colds)) = (
        soa.codepoints.get(start..end),
        soa.masks.get(start..end),
        soa.glyph_props.get(start..end),
        soa.cold.get(start..end),
    ) else {
        return Err(end);
    };
    let avail = cps.len().min(masks.len()).min(gps.len()).min(colds.len());
    let max_rel = syl_limit.saturating_sub(start);
    let avail_need = need.min(avail);
    let steps = avail_need.min(max_rel);
    let mut total: u32 = 0;
    for (rel, (((&cp, &mask), &gp), cold)) in cps
        .iter()
        .zip(masks.iter())
        .zip(gps.iter())
        .zip(colds.iter())
        .take(steps)
        .enumerate()
    {
        let next = start.wrapping_add(rel);
        if mask & lmask == 0 || !matches(rel, cp) {
            return Err(next.wrapping_add(1));
        }
        positions.set(rel.wrapping_add(1), next);
        let lp = cold.lig_props;
        if lp == 0 && first_lig_comp == 0 {
            total = total.wrapping_add(1);
        } else {
            let this_lig_id = lp >> 5;
            let this_lig_comp = if lp & crate::buffer::IS_LIG_BASE != 0 {
                0
            } else {
                lp & 0x0F
            };
            if first_lig_comp != 0 {
                if first_lig_id != this_lig_id || first_lig_comp != this_lig_comp {
                    return Err(idx);
                }
            } else if this_lig_id != 0 && this_lig_comp != 0 && this_lig_id != first_lig_id {
                return Err(idx);
            }
            let comps = if (gp & gprops::MULTIPLIED != 0) && this_lig_comp != 0 {
                0
            } else if (gp & gprops::LIGATURE != 0) && (lp & crate::buffer::IS_LIG_BASE != 0) {
                lp & 0x0F
            } else {
                1
            };
            total = total.wrapping_add(u32::from(comps));
        }
    }
    if steps < need {
        if max_rel < avail_need {
            return Err(start.wrapping_add(max_rel).wrapping_add(1));
        }
        return Err(end);
    }
    iter_input.idx = start.wrapping_add(steps.wrapping_sub(1));
    iter_input.data_pos = steps;
    let first_comps = u32::from(soa.lig_num_comps_at(idx));
    positions.set(0, idx);
    Ok((start.wrapping_add(steps), total.wrapping_add(first_comps)))
}

#[inline(always)]
fn match_lookahead_props0_with<F>(
    start: usize,
    count: usize,
    lmask: Mask,
    syl_limit: usize,
    soa: &SoaColumns,
    iter_context: &mut Iter<'_>,
    mut matches: F,
) -> Result<usize, usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let end = iter_context.end;
    if start == 0 {
        return Err(end);
    }
    let (Some(cps), Some(masks)) = (soa.codepoints.get(start..end), soa.masks.get(start..end))
    else {
        return Err(end);
    };
    let avail = cps.len().min(masks.len());
    let max_rel = syl_limit.saturating_sub(start);
    let avail_need = count.min(avail);
    let steps = avail_need.min(max_rel);
    for (rel, (&cp, &mask)) in cps.iter().zip(masks.iter()).take(steps).enumerate() {
        let next = start.wrapping_add(rel);
        if mask & lmask == 0 || !matches(rel, cp) {
            return Err(next.wrapping_add(1));
        }
    }
    if steps < count {
        if max_rel < avail_need {
            return Err(start.wrapping_add(max_rel).wrapping_add(1));
        }
        return Err(end);
    }
    iter_context.idx = start.wrapping_add(count.wrapping_sub(1));
    iter_context.data_pos = count;
    Ok(start.wrapping_add(count))
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn match_backtrack_props0_with<F>(
    bl: usize,
    count: usize,
    lmask: Mask,
    per_syllable: bool,
    syllable: u8,
    out_soa: &SoaColumns,
    iter_context: &mut Iter<'_>,
    mut matches: F,
) -> Result<usize, usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let (Some(cps), Some(masks), Some(syls)) = (
        out_soa.codepoints.get(..bl),
        out_soa.masks.get(..bl),
        out_soa.syllables.get(..bl),
    ) else {
        return Err(0);
    };
    let steps = count.min(bl);
    let check_syl = per_syllable && syllable != 0;
    for (rel, ((&cp, &mask), &syl)) in cps
        .iter()
        .rev()
        .zip(masks.iter().rev())
        .zip(syls.iter().rev())
        .take(steps)
        .enumerate()
    {
        let prev = bl.wrapping_sub(rel.wrapping_add(1));
        if mask & lmask == 0 || (check_syl && syllable != syl) || !matches(rel, cp) {
            return Err(prev.max(1).wrapping_sub(1));
        }
    }
    if steps < count {
        return Err(0);
    }
    let start = bl.wrapping_sub(count);
    iter_context.idx = start;
    iter_context.data_pos = count;
    Ok(start)
}

struct LazyMatchParts<'a> {
    class_defs: &'a [((usize, usize), Option<super::pair_index::ClassValues>)],
    class_cache: Option<&'a mut ClassCache>,
    context_entries: &'a [crate::buffer::LazyCoverageEntry],
    context_slots: &'a [u32],
    context_subtables: &'a [super::context_index::ContextSubtable],
}

#[inline(always)]
fn split_lazy_for_match<'a>(
    lc: Option<&'a mut LazyLayoutCache>,
    gdef: &super::Gdef<'_>,
    props: u32,
) -> (Option<&'a super::MarkSetPages>, Option<LazyMatchParts<'a>>) {
    let Some(lc) = lc else {
        return (None, None);
    };
    if props & u32::from(lookup_flag::USE_MARK_FILTERING_SET) != 0 && !gdef.has_eager_mark_index() {
        lc.mark_pages.ensure_prepared(gdef.mark_sets(), props >> 16);
    }
    let mark_pages = &lc.mark_pages;
    let parts = LazyMatchParts {
        class_defs: lc.class_defs.as_slice(),
        class_cache: lc.class_cache.as_deref_mut(),
        context_entries: lc.context_entries.as_slice(),
        context_slots: lc.context_slots.as_slice(),
        context_subtables: lc.context_subtables.as_slice(),
    };
    (Some(mark_pages), Some(parts))
}

#[inline(always)]
fn kept_with_mark_pages(
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    props: u32,
    soa: &SoaColumns,
    at: usize,
) -> bool {
    let gp = soa.glyph_props.get(at).copied().unwrap_or(0);
    if u32::from(gp) & props & IGNORE_FLAGS != 0 {
        return false;
    }
    if gp & gprops::MARK != 0 {
        if props & u32::from(lookup_flag::USE_MARK_FILTERING_SET) != 0 {
            let cp = soa.codepoints.get(at).copied().unwrap_or(0);
            let set = props >> 16;
            if let Some(mp) = mark_pages
                && let Some(hit) = mp.covers_prepared(set as usize, cp)
            {
                return hit;
            }
            return gdef.mark_set_covers(set, cp);
        }
        let mat = u32::from(lookup_flag::MARK_ATTACHMENT_TYPE_MASK);
        if props & mat != 0 {
            return props & mat == u32::from(gp) & mat;
        }
    }
    true
}

macro_rules! with_props0_matcher {
    ($matcher:expr, $lc:expr, $gsub_bytes:expr, $gpos_bytes:expr, |$pred:ident| $body:expr) => {{
        let lc_opt: Option<LazyMatchParts<'_>> = $lc;
        let gsub_bytes: Option<&[u8]> = $gsub_bytes;
        let gpos_bytes: Option<&[u8]> = $gpos_bytes;
        match $matcher {
            MatchFn::Glyph(a) => {
                if a.width() == 2 {
                    let (chunks, _) = a.data().as_chunks::<2>();
                    #[allow(unused_mut)]
                    let mut $pred = |rel: usize, cp: u32| {
                        chunks
                            .get(rel)
                            .is_some_and(|b| u32::from(u16::from_be_bytes(*b)) == cp)
                    };
                    $body
                } else {
                    #[allow(unused_mut)]
                    let mut $pred = |rel: usize, cp: u32| a.get(rel) == Some(cp);
                    $body
                }
            }
            MatchFn::Class(values, class, cd_idx)
            | MatchFn::ChainedClass(values, class, cd_idx) => {
                let is_chained = matches!($matcher, MatchFn::ChainedClass(..));
                let cached_cv = cd_idx.and_then(|idx| {
                    lc_opt
                        .as_ref()
                        .and_then(|l| l.class_defs.get(idx as usize).and_then(|(_, v)| v.as_ref()))
                });
                if let Some(cv) = cached_cv {
                    if values.width() == 2 {
                        let (chunks, _) = values.data().as_chunks::<2>();
                        #[allow(unused_mut)]
                        let mut $pred = |rel: usize, cp: u32| {
                            let cls = cv.get(GlyphId(cp));
                            chunks
                                .get(rel)
                                .is_some_and(|b| u32::from(u16::from_be_bytes(*b)) == cls)
                        };
                        $body
                    } else {
                        #[allow(unused_mut)]
                        let mut $pred =
                            |rel: usize, cp: u32| values.get(rel) == Some(cv.get(GlyphId(cp)));
                        $body
                    }
                } else if is_chained {
                    let mut cc = lc_opt.and_then(|l| l.class_cache);
                    #[allow(unused_mut)]
                    let mut $pred = |rel: usize, cp: u32| {
                        let cls = if let Some(cc) = cc.as_deref_mut() {
                            cc.get(class, GlyphId(cp))
                        } else {
                            class.get(GlyphId(cp))
                        };
                        values.get(rel) == Some(cls)
                    };
                    $body
                } else {
                    #[allow(unused_mut)]
                    let mut $pred =
                        |rel: usize, cp: u32| values.get(rel) == Some(class.get(GlyphId(cp)));
                    $body
                }
            }
            MatchFn::LazyCoverage { id, part, offset } => {
                if let Some(lc) = lc_opt.as_ref() {
                    let slots = match part {
                        LAZY_PART_SEQUENCE => crate::buffer::context_sequence_in(
                            lc.context_subtables,
                            lc.context_slots,
                            id,
                        ),
                        LAZY_PART_CHAIN_BT => crate::buffer::context_chained_in(
                            lc.context_subtables,
                            lc.context_slots,
                            id,
                        )
                        .map(|t| t.0),
                        LAZY_PART_CHAIN_IN => crate::buffer::context_chained_in(
                            lc.context_subtables,
                            lc.context_slots,
                            id,
                        )
                        .map(|t| t.1),
                        LAZY_PART_CHAIN_LA => crate::buffer::context_chained_in(
                            lc.context_subtables,
                            lc.context_slots,
                            id,
                        )
                        .map(|t| t.2),
                        LAZY_PART_REV_BT => crate::buffer::context_reverse_chain_in(
                            lc.context_subtables,
                            lc.context_slots,
                            id,
                        )
                        .map(|t| t.0),
                        LAZY_PART_REV_LA => crate::buffer::context_reverse_chain_in(
                            lc.context_subtables,
                            lc.context_slots,
                            id,
                        )
                        .map(|t| t.1),
                        _ => None,
                    };
                    let slots = slots.and_then(|s| s.get(offset..)).unwrap_or(&[]);
                    let entries = lc.context_entries;
                    #[allow(unused_mut)]
                    let mut $pred = |rel: usize, cp: u32| {
                        slots.get(rel).is_some_and(|&slot| {
                            crate::buffer::context_covers_in(
                                entries,
                                slot,
                                GlyphId(cp),
                                gsub_bytes,
                                gpos_bytes,
                            )
                        })
                    };
                    $body
                } else {
                    #[allow(unused_mut)]
                    let mut $pred = |_rel: usize, _cp: u32| false;
                    $body
                }
            }
            MatchFn::PreindexedCoverage { index, slots } => {
                #[allow(unused_mut)]
                let mut $pred = |rel: usize, cp: u32| {
                    slots
                        .get(rel)
                        .is_some_and(|&slot| index.covers(slot, GlyphId(cp)))
                };
                $body
            }
            MatchFn::Coverage(coverages, offset) => {
                #[allow(unused_mut)]
                let mut $pred = |rel: usize, cp: u32| {
                    coverages
                        .get(offset.wrapping_add(rel))
                        .ok()
                        .flatten()
                        .is_some_and(|cov| cov.get(GlyphId(cp)).is_some())
                };
                $body
            }
            MatchFn::RawCoverage {
                base,
                offsets,
                width,
                start,
            } => {
                #[allow(unused_mut)]
                let mut $pred = |rel: usize, cp: u32| {
                    raw_cov_array_covers(base, offsets, width, start.wrapping_add(rel), cp)
                };
                $body
            }
            MatchFn::Always => {
                #[allow(unused_mut)]
                let mut $pred = |_rel: usize, _cp: u32| true;
                $body
            }
        }
    }};
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn match_input_ignore_zero_lig_with<F>(
    idx: usize,
    count: usize,
    props: u32,
    syl_limit: usize,
    soa: &SoaColumns,
    links: &mut SkipLinks,
    positions: &mut MatchPositions,
    iter_input: &mut Iter<'_>,
    mut matches: F,
) -> Result<(usize, u32), usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let end = iter_input.end;
    let Some(last) = end.checked_sub(1) else {
        return Err(0);
    };
    let lmask = iter_input.mask;
    let gps = soa.glyph_props.as_slice();
    let mut pos = idx;
    let mut total: u32 = 0;
    for rel in 0..count.wrapping_sub(1) {
        if pos >= last {
            return Err(end);
        }
        let Some(at) = links.fore_ignore(props, pos.wrapping_add(1), end, gps) else {
            iter_input.idx = last;
            return Err(end);
        };
        pos = at;
        let cp = soa.codepoints.get(at).copied().unwrap_or(0);
        let mask = soa.masks.get(at).copied().unwrap_or(0);
        if mask & lmask == 0 || at >= syl_limit || !matches(rel, cp) {
            iter_input.idx = at;
            return Err(at.wrapping_add(1));
        }
        positions.set(rel.wrapping_add(1), at);
        let lp = soa.lig_props_at(at);
        if lp == 0 {
            total = total.wrapping_add(1);
        } else {
            let this_lig_id = lp >> 5;
            let this_lig_comp = if lp & crate::buffer::IS_LIG_BASE != 0 {
                0
            } else {
                lp & 0x0F
            };
            if this_lig_id != 0 && this_lig_comp != 0 {
                return Err(idx);
            }
            let gp = gps.get(at).copied().unwrap_or(0);
            let comps = if (gp & gprops::MULTIPLIED != 0) && this_lig_comp != 0 {
                0
            } else if (gp & gprops::LIGATURE != 0) && (lp & crate::buffer::IS_LIG_BASE != 0) {
                lp & 0x0F
            } else {
                1
            };
            total = total.wrapping_add(u32::from(comps));
        }
    }
    iter_input.idx = pos;
    iter_input.data_pos = count.wrapping_sub(1);
    let first_comps = u32::from(soa.lig_num_comps_at(idx));
    positions.set(0, idx);
    Ok((pos.wrapping_add(1), total.wrapping_add(first_comps)))
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn match_backtrack_ignore_with<F>(
    bl: usize,
    count: usize,
    props: u32,
    lmask: Mask,
    per_syllable: bool,
    syllable: u8,
    out_soa: &SoaColumns,
    links: &mut SkipLinks,
    iter_context: &mut Iter<'_>,
    mut matches: F,
) -> Result<usize, usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let check_syl = per_syllable && syllable != 0;
    let gps = out_soa.glyph_props.as_slice();
    let mut pos = bl;
    for rel in 0..count {
        if pos == 0 {
            return Err(0);
        }
        let Some(at) = links.back_ignore(props, pos.wrapping_sub(1), gps) else {
            iter_context.idx = 0;
            return Err(0);
        };
        pos = at;
        let mask = out_soa.masks.get(at).copied().unwrap_or(0);
        if mask & lmask == 0
            || (check_syl && out_soa.syllables.get(at).copied().unwrap_or(0) != syllable)
        {
            iter_context.idx = at;
            return Err(at.max(1).wrapping_sub(1));
        }
        let cp = out_soa.codepoints.get(at).copied().unwrap_or(0);
        if !matches(rel, cp) {
            iter_context.idx = at;
            return Err(at.max(1).wrapping_sub(1));
        }
    }
    iter_context.idx = pos;
    iter_context.data_pos = count;
    Ok(pos)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn match_lookahead_ignore_with<F>(
    start: usize,
    count: usize,
    props: u32,
    lmask: Mask,
    syl_limit: usize,
    soa: &SoaColumns,
    links: &mut SkipLinks,
    iter_context: &mut Iter<'_>,
    mut matches: F,
) -> Result<usize, usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let end = iter_context.end;
    let Some(last) = end.checked_sub(1) else {
        return Err(0);
    };
    if start == 0 {
        return Err(end);
    }
    let gps = soa.glyph_props.as_slice();
    let mut pos = start.wrapping_sub(1);
    for rel in 0..count {
        if pos >= last {
            return Err(end);
        }
        let Some(at) = links.fore_ignore(props, pos.wrapping_add(1), end, gps) else {
            iter_context.idx = last;
            return Err(end);
        };
        pos = at;
        let mask = soa.masks.get(at).copied().unwrap_or(0);
        if mask & lmask == 0 || at >= syl_limit {
            iter_context.idx = at;
            return Err(at.wrapping_add(1));
        }
        let cp = soa.codepoints.get(at).copied().unwrap_or(0);
        if !matches(rel, cp) {
            iter_context.idx = at;
            return Err(at.wrapping_add(1));
        }
    }
    iter_context.idx = pos;
    iter_context.data_pos = count;
    Ok(pos.wrapping_add(1))
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn step_fore_kept(
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    props: u32,
    next: usize,
    end: usize,
    soa: &SoaColumns,
    links: &mut SkipLinks,
) -> Option<usize> {
    if props == 0 {
        Some(next)
    } else if props & !IGNORE_FLAGS == 0 {
        links.fore_ignore(props, next, end, soa.glyph_props.as_slice())
    } else {
        links.fore(props, next, end, |at| {
            kept_with_mark_pages(gdef, mark_pages, props, soa, at)
        })
    }
}

#[inline(always)]
fn step_back_kept(
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    props: u32,
    prev: usize,
    out_soa: &SoaColumns,
    links: &mut SkipLinks,
) -> Option<usize> {
    if props == 0 {
        Some(prev)
    } else if props & !IGNORE_FLAGS == 0 {
        links.back_ignore(props, prev, out_soa.glyph_props.as_slice())
    } else {
        links.back(props, prev, |at| {
            kept_with_mark_pages(gdef, mark_pages, props, out_soa, at)
        })
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn match_input_general_with<F>(
    has_di: bool,
    idx: usize,
    count: usize,
    props: u32,
    syl_limit: usize,
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    soa: &SoaColumns,
    links: &mut SkipLinks,
    positions: &mut MatchPositions,
    iter_input: &mut Iter<'_>,
    mut matches: F,
) -> Result<(usize, u32), usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let end = iter_input.end;
    let Some(last) = end.checked_sub(1) else {
        return Err(0);
    };
    let lmask = iter_input.mask;
    let per_syl = iter_input.per_syllable && iter_input.syllable != 0;
    let syl = iter_input.syllable;
    let mut pos = idx;
    let mut total: u32 = 0;
    for rel in 0..count.wrapping_sub(1) {
        let matched_at = loop {
            if pos >= last {
                iter_input.idx = last;
                return Err(end);
            }
            let Some(at) = step_fore_kept(
                gdef,
                mark_pages,
                props,
                pos.wrapping_add(1),
                end,
                soa,
                links,
            ) else {
                iter_input.idx = last;
                return Err(end);
            };
            let mask = soa.masks.get(at).copied().unwrap_or(0);
            let syl_ok = if has_di {
                !per_syl || soa.syllables.get(at).copied().unwrap_or(0) == syl
            } else {
                at < syl_limit
            };
            let cp = soa.codepoints.get(at).copied().unwrap_or(0);
            if mask & lmask != 0 && syl_ok && matches(rel, cp) {
                break at;
            }
            if !has_di || may_skip_kept(true, iter_input, soa, at) == Skip::No {
                iter_input.idx = at;
                return Err(at.wrapping_add(1));
            }
            pos = at;
        };
        pos = matched_at;
        positions.set(rel.wrapping_add(1), matched_at);
        let lp = soa.lig_props_at(matched_at);
        if lp == 0 {
            total = total.wrapping_add(1);
        } else {
            let this_lig_id = lp >> 5;
            let this_lig_comp = if lp & crate::buffer::IS_LIG_BASE != 0 {
                0
            } else {
                lp & 0x0F
            };
            if this_lig_id != 0 && this_lig_comp != 0 {
                return Err(idx);
            }
            let gp = soa.glyph_props.get(matched_at).copied().unwrap_or(0);
            let comps = if (gp & gprops::MULTIPLIED != 0) && this_lig_comp != 0 {
                0
            } else if (gp & gprops::LIGATURE != 0) && (lp & crate::buffer::IS_LIG_BASE != 0) {
                lp & 0x0F
            } else {
                1
            };
            total = total.wrapping_add(u32::from(comps));
        }
    }
    iter_input.idx = pos;
    iter_input.data_pos = count.wrapping_sub(1);
    let first_comps = u32::from(soa.lig_num_comps_at(idx));
    positions.set(0, idx);
    Ok((pos.wrapping_add(1), total.wrapping_add(first_comps)))
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn match_backtrack_general_with<F>(
    has_di: bool,
    bl: usize,
    count: usize,
    props: u32,
    lmask: Mask,
    per_syllable: bool,
    syllable: u8,
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    out_soa: &SoaColumns,
    links: &mut SkipLinks,
    iter_context: &mut Iter<'_>,
    mut matches: F,
) -> Result<usize, usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let check_syl = per_syllable && syllable != 0;
    let mut pos = bl;
    for rel in 0..count {
        let matched_at = loop {
            if pos == 0 {
                iter_context.idx = 0;
                return Err(0);
            }
            let Some(at) =
                step_back_kept(gdef, mark_pages, props, pos.wrapping_sub(1), out_soa, links)
            else {
                iter_context.idx = 0;
                return Err(0);
            };
            let mask = out_soa.masks.get(at).copied().unwrap_or(0);
            let syl_ok = !check_syl || out_soa.syllables.get(at).copied().unwrap_or(0) == syllable;
            let cp = out_soa.codepoints.get(at).copied().unwrap_or(0);
            if mask & lmask != 0 && syl_ok && matches(rel, cp) {
                break at;
            }
            if !has_di || may_skip_kept(true, iter_context, out_soa, at) == Skip::No {
                iter_context.idx = at;
                return Err(at.max(1).wrapping_sub(1));
            }
            pos = at;
        };
        pos = matched_at;
    }
    iter_context.idx = pos;
    iter_context.data_pos = count;
    Ok(pos)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn match_lookahead_general_with<F>(
    has_di: bool,
    start: usize,
    count: usize,
    props: u32,
    lmask: Mask,
    syl_limit: usize,
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    soa: &SoaColumns,
    links: &mut SkipLinks,
    iter_context: &mut Iter<'_>,
    mut matches: F,
) -> Result<usize, usize>
where
    F: FnMut(usize, u32) -> bool,
{
    let end = iter_context.end;
    let Some(last) = end.checked_sub(1) else {
        return Err(0);
    };
    if start == 0 {
        return Err(end);
    }
    let per_syl = iter_context.per_syllable && iter_context.syllable != 0;
    let syl = iter_context.syllable;
    let mut pos = start.wrapping_sub(1);
    for rel in 0..count {
        let matched_at = loop {
            if pos >= last {
                iter_context.idx = last;
                return Err(end);
            }
            let Some(at) = step_fore_kept(
                gdef,
                mark_pages,
                props,
                pos.wrapping_add(1),
                end,
                soa,
                links,
            ) else {
                iter_context.idx = last;
                return Err(end);
            };
            let mask = soa.masks.get(at).copied().unwrap_or(0);
            let syl_ok = if has_di {
                !per_syl || soa.syllables.get(at).copied().unwrap_or(0) == syl
            } else {
                at < syl_limit
            };
            let cp = soa.codepoints.get(at).copied().unwrap_or(0);
            if mask & lmask != 0 && syl_ok && matches(rel, cp) {
                break at;
            }
            if !has_di || may_skip_kept(true, iter_context, soa, at) == Skip::No {
                iter_context.idx = at;
                return Err(at.wrapping_add(1));
            }
            pos = at;
        };
        pos = matched_at;
    }
    iter_context.idx = pos;
    iter_context.data_pos = count;
    Ok(pos.wrapping_add(1))
}

/// `match_input`: matches the glyphs after the current one against
/// `count - 1` values. `Ok((end, total_component_count))` on a match;
/// `Err(unsafe_to)` otherwise.
pub(crate) fn match_input<'p>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    matcher: MatchFn<'p>,
    positions: &mut MatchPositions,
) -> Result<(usize, u32), usize> {
    let idx = c.buffer.idx;
    if count <= 1 {
        positions.set(0, idx);
        let comps = u32::from(c.buffer.soa.lig_num_comps_at(idx));
        return Ok((idx.wrapping_add(1), comps));
    }
    if count > MAX_CONTEXT_LENGTH {
        return Err(idx);
    }
    c.iter_reset(Which::Input, idx);

    let first_lp = c.buffer.soa.lig_props_at(idx);
    let first_lig_id = first_lp >> 5;
    let first_lig_comp = if first_lig_id == 0 || (first_lp & crate::buffer::IS_LIG_BASE != 0) {
        0
    } else {
        first_lp & 0x0F
    };
    c.ensure_iter_input();
    let flags = c.buffer.scratch_flags;
    let has_di = flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let has_in_di =
        has_di && (c.table == GPOS || c.auto_zwj || (flags & scratch::HAS_GSUB_SKIP_DI) != 0);
    let lprops = c.iter_input.lookup_props;
    if !has_in_di && lprops == 0 {
        let syl_limit = if c.iter_input.per_syllable && c.iter_input.syllable != 0 {
            c.iter_input.syllable_end.min(c.iter_input.end)
        } else {
            c.iter_input.end
        };
        let lmask = c.iter_input.mask;
        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
        let gdef = &c.plan.layout.gdef;
        let soa = &c.buffer.soa;
        let (_, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, 0);
        let iter_input = &mut c.iter_input;
        return with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
            if first_lig_id == 0 {
                match_input_props0_zero_lig(idx, count, syl_limit, soa, positions, iter_input, pred)
            } else {
                match_input_props0_lig(
                    idx,
                    count,
                    first_lig_id,
                    first_lig_comp,
                    lmask,
                    syl_limit,
                    soa,
                    positions,
                    iter_input,
                    &mut pred,
                )
            }
        });
    }
    if !has_in_di && first_lig_id == 0 && lprops & !IGNORE_FLAGS == 0 {
        let syl_limit = if c.iter_input.per_syllable && c.iter_input.syllable != 0 {
            c.iter_input.syllable_end.min(c.iter_input.end)
        } else {
            c.iter_input.end
        };
        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
        let gdef = &c.plan.layout.gdef;
        let soa = &c.buffer.soa;
        let links = &mut c.buffer.skip_links;
        let (_, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, 0);
        let iter_input = &mut c.iter_input;
        return with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
            match_input_ignore_zero_lig_with(
                idx, count, lprops, syl_limit, soa, links, positions, iter_input, pred,
            )
        });
    }
    if first_lig_id == 0 {
        let syl_limit = if c.iter_input.per_syllable && c.iter_input.syllable != 0 {
            c.iter_input.syllable_end.min(c.iter_input.end)
        } else {
            c.iter_input.end
        };
        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
        let gdef = &c.plan.layout.gdef;
        let soa = &c.buffer.soa;
        let links = &mut c.buffer.skip_links;
        let (mark_pages, lc) =
            split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
        let iter_input = &mut c.iter_input;
        return with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
            match_input_general_with(
                has_in_di, idx, count, lprops, syl_limit, gdef, mark_pages, soa, links, positions,
                iter_input, pred,
            )
        });
    }
    c.iter_input.set_match(Some(matcher));
    let mut ligbase = LigBase::NotChecked;
    let mut total: u32 = 0;
    for i in 1..count {
        c.iter_next(Which::Input)?;
        match_input_check_at(
            c,
            i,
            first_lig_id,
            first_lig_comp,
            &mut ligbase,
            positions,
            &mut total,
        )?;
    }
    let end = c.iter_input.idx.wrapping_add(1);
    total = total.wrapping_add(u32::from(c.buffer.soa.lig_num_comps_at(idx)));
    positions.set(0, idx);
    Ok((end, total))
}

/// `ligate_input`.
pub(crate) fn ligate_input(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    match_end: usize,
    lig_glyph: u32,
    total_component_count: u32,
    positions: &MatchPositions,
) {
    let idx = c.buffer.idx;
    c.buffer.merge_clusters(idx, match_end);

    let p0 = positions.get(0);
    let mut is_base_ligature = c.buffer.soa.is_base_glyph_at(p0);
    let mut is_mark_ligature = c.buffer.soa.is_mark_at(p0);
    for i in 1..count {
        let p = positions.get(i);
        if !c.buffer.soa.is_mark_at(p) {
            is_base_ligature = false;
            is_mark_ligature = false;
            break;
        }
    }
    let is_ligature = !is_base_ligature && !is_mark_ligature;
    let klass = if is_ligature { gprops::LIGATURE } else { 0 };
    let lig_id = if is_ligature {
        c.buffer.allocate_lig_id()
    } else {
        0
    };
    let mut last_lig_id = c.buffer.soa.lig_id_at(idx);
    let mut last_num_components = c.buffer.soa.lig_num_comps_at(idx);
    let mut components_so_far = last_num_components;

    if is_ligature {
        let total = u8::try_from(total_component_count & 0xFF).unwrap_or(0);
        let cur_idx = c.buffer.idx;
        c.buffer
            .soa
            .set_lig_props_for_ligature_at(cur_idx, lig_id, total);
        c.buffer.scratch_flags |= scratch::HAS_LIG_PROPS;
        if c.buffer.soa.general_category_at(cur_idx) == GeneralCategory::NonspacingMark {
            c.buffer
                .soa
                .set_general_category_at(cur_idx, GeneralCategory::OtherLetter);
        }
    }
    c.replace_glyph_with_ligature(lig_glyph, klass);

    for i in 1..count {
        let target = positions.get(i);
        while c.buffer.idx < target && c.buffer.successful {
            if is_ligature {
                let cur_idx = c.buffer.idx;
                let mut this_comp = c.buffer.soa.lig_comp_at(cur_idx);
                if this_comp == 0 {
                    this_comp = last_num_components;
                }
                let new_comp = components_so_far
                    .wrapping_sub(last_num_components)
                    .wrapping_add(this_comp.min(last_num_components));
                c.buffer
                    .soa
                    .set_lig_props_for_mark_at(cur_idx, lig_id, new_comp);
                c.buffer.scratch_flags |= scratch::HAS_LIG_PROPS;
            }
            let _ = c.buffer.next_glyph();
        }
        let cur_idx = c.buffer.idx;
        last_lig_id = c.buffer.soa.lig_id_at(cur_idx);
        last_num_components = c.buffer.soa.lig_num_comps_in_ligation_at(cur_idx);
        components_so_far = components_so_far.wrapping_add(last_num_components);
        // Skip the base glyph.
        c.buffer.idx = c.buffer.idx.wrapping_add(1);
    }

    if !is_mark_ligature && last_lig_id != 0 {
        let mut i = c.buffer.idx;
        while i < c.buffer.len {
            if last_lig_id != c.buffer.soa.lig_id_at(i) {
                break;
            }
            let this_comp = c.buffer.soa.lig_comp_at(i);
            if this_comp == 0 {
                break;
            }
            let new_comp = components_so_far
                .wrapping_sub(last_num_components)
                .wrapping_add(this_comp.min(last_num_components));
            c.buffer.soa.set_lig_props_for_mark_at(i, lig_id, new_comp);
            c.buffer.scratch_flags |= scratch::HAS_LIG_PROPS;
            i = i.wrapping_add(1);
        }
    }
}

/// `match_backtrack`: `Ok(start)` or `Err(unsafe_from)`.
pub(crate) fn match_backtrack<'p>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    matcher: MatchFn<'p>,
) -> Result<usize, usize> {
    let bl = c.buffer.backtrack_len();
    if count == 0 {
        return Ok(bl);
    }
    c.iter_reset_back(Which::Context, bl);
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let lprops = c.iter_context.lookup_props;
    if !has_di && lprops == 0 {
        let lmask = c.iter_context.mask;
        let per_syllable = c.iter_context.per_syllable;
        let syllable = c.iter_context.syllable;
        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
        let gdef = &c.plan.layout.gdef;
        let out_soa = if c.buffer.have_separate_output {
            &c.buffer.out_soa
        } else {
            &c.buffer.soa
        };
        let (_, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, 0);
        let iter_context = &mut c.iter_context;
        return with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
            match_backtrack_props0_with(
                bl,
                count,
                lmask,
                per_syllable,
                syllable,
                out_soa,
                iter_context,
                pred,
            )
        });
    }
    if !has_di && lprops & !IGNORE_FLAGS == 0 {
        let lmask = c.iter_context.mask;
        let per_syllable = c.iter_context.per_syllable;
        let syllable = c.iter_context.syllable;
        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
        let gdef = &c.plan.layout.gdef;
        let out_soa = if c.buffer.have_separate_output {
            &c.buffer.out_soa
        } else {
            &c.buffer.soa
        };
        let links = &mut c.buffer.skip_links;
        let (_, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, 0);
        let iter_context = &mut c.iter_context;
        return with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
            match_backtrack_ignore_with(
                bl,
                count,
                lprops,
                lmask,
                per_syllable,
                syllable,
                out_soa,
                links,
                iter_context,
                pred,
            )
        });
    }
    let lmask = c.iter_context.mask;
    let per_syllable = c.iter_context.per_syllable;
    let syllable = c.iter_context.syllable;
    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
    let gdef = &c.plan.layout.gdef;
    let out_soa = if c.buffer.have_separate_output {
        &c.buffer.out_soa
    } else {
        &c.buffer.soa
    };
    let links = &mut c.buffer.skip_links;
    let (mark_pages, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
    let iter_context = &mut c.iter_context;
    with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
        match_backtrack_general_with(
            has_di,
            bl,
            count,
            lprops,
            lmask,
            per_syllable,
            syllable,
            gdef,
            mark_pages,
            out_soa,
            links,
            iter_context,
            pred,
        )
    })
}

/// `match_lookahead`: `Ok(end)` or `Err(unsafe_to)`.
pub(crate) fn match_lookahead<'p>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    matcher: MatchFn<'p>,
    start: usize,
) -> Result<usize, usize> {
    if count == 0 {
        return Ok(start);
    }
    if start >= c.buffer.len {
        return Err(c.buffer.len);
    }
    c.iter_reset(Which::Context, start.wrapping_sub(1));
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let lprops = c.iter_context.lookup_props;
    if !has_di && lprops == 0 {
        let lmask = c.iter_context.mask;
        let syl_limit = if c.iter_context.per_syllable && c.iter_context.syllable != 0 {
            c.iter_context.syllable_end.min(c.iter_context.end)
        } else {
            c.iter_context.end
        };
        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
        let gdef = &c.plan.layout.gdef;
        let soa = &c.buffer.soa;
        let (_, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, 0);
        let iter_context = &mut c.iter_context;
        return with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
            match_lookahead_props0_with(start, count, lmask, syl_limit, soa, iter_context, pred)
        });
    }
    if !has_di && lprops & !IGNORE_FLAGS == 0 {
        let lmask = c.iter_context.mask;
        let syl_limit = if c.iter_context.per_syllable && c.iter_context.syllable != 0 {
            c.iter_context.syllable_end.min(c.iter_context.end)
        } else {
            c.iter_context.end
        };
        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
        let gdef = &c.plan.layout.gdef;
        let soa = &c.buffer.soa;
        let links = &mut c.buffer.skip_links;
        let (_, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, 0);
        let iter_context = &mut c.iter_context;
        return with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
            match_lookahead_ignore_with(
                start,
                count,
                lprops,
                lmask,
                syl_limit,
                soa,
                links,
                iter_context,
                pred,
            )
        });
    }
    let lmask = c.iter_context.mask;
    let syl_limit = if c.iter_context.per_syllable && c.iter_context.syllable != 0 {
        c.iter_context.syllable_end.min(c.iter_context.end)
    } else {
        c.iter_context.end
    };
    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
    let gdef = &c.plan.layout.gdef;
    let soa = &c.buffer.soa;
    let links = &mut c.buffer.skip_links;
    let (mark_pages, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
    let iter_context = &mut c.iter_context;
    with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
        match_lookahead_general_with(
            has_di,
            start,
            count,
            lprops,
            lmask,
            syl_limit,
            gdef,
            mark_pages,
            soa,
            links,
            iter_context,
            pred,
        )
    })
}

const NEIGHBOR_CAP: usize = 12;

const NW_CTX_OK: u8 = 1 << 0;
const NW_CTX_SKIP: u8 = 1 << 1;
const NW_IN_OK: u8 = 1 << 2;
const NW_IN_SKIP: u8 = 1 << 3;

#[derive(Clone, Copy)]
struct NeighborEntry {
    pos: usize,
    cp: u32,
    flags: u8,
}

impl NeighborEntry {
    const EMPTY: Self = Self {
        pos: 0,
        cp: 0,
        flags: 0,
    };
}

pub(crate) struct NeighborWindow {
    back: [NeighborEntry; NEIGHBOR_CAP],
    back_len: usize,
    back_next_pos: usize,
    back_exhausted: bool,
    back_has_skip: bool,
    back_init: bool,

    fore: [NeighborEntry; NEIGHBOR_CAP],
    fore_len: usize,
    fore_next_pos: usize,
    fore_syl_limit: usize,
    fore_syl: u8,
    fore_per_syl: bool,
    fore_exhausted: bool,
    fore_ctx_has_skip: bool,
    fore_in_has_skip: bool,
    fore_init: bool,
}

impl NeighborWindow {
    #[inline]
    fn new() -> Self {
        Self {
            back: [NeighborEntry::EMPTY; NEIGHBOR_CAP],
            back_len: 0,
            back_next_pos: 0,
            back_exhausted: false,
            back_has_skip: false,
            back_init: false,

            fore: [NeighborEntry::EMPTY; NEIGHBOR_CAP],
            fore_len: 0,
            fore_next_pos: 0,
            fore_syl_limit: 0,
            fore_syl: 0,
            fore_per_syl: false,
            fore_exhausted: false,
            fore_ctx_has_skip: false,
            fore_in_has_skip: false,
            fore_init: false,
        }
    }

    #[inline(always)]
    fn init_back(&mut self, bl: usize) {
        self.back_len = 0;
        self.back_next_pos = bl;
        self.back_exhausted = bl == 0;
        self.back_has_skip = false;
        self.back_init = true;
    }

    #[inline(always)]
    fn init_fore(&mut self, idx: usize, len: usize, per_syl: bool, soa: &SoaColumns) {
        let syl = soa.syllables.get(idx).copied().unwrap_or(0);
        let syl_limit = if per_syl && syl != 0 {
            let mut k = idx.wrapping_add(1);
            let syls = soa.syllables.get(..len).unwrap_or_default();
            while k < len && syls.get(k).copied() == Some(syl) {
                k = k.wrapping_add(1);
            }
            k
        } else {
            len
        };
        self.fore_len = 0;
        self.fore_next_pos = idx.wrapping_add(1);
        self.fore_syl_limit = syl_limit;
        self.fore_syl = syl;
        self.fore_per_syl = per_syl;
        self.fore_exhausted = self.fore_next_pos >= len;
        self.fore_ctx_has_skip = false;
        self.fore_in_has_skip = false;
        self.fore_init = true;
    }

    #[inline]
    fn ensure_back(&mut self, c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>, need: usize) {
        let bl = c.buffer.backtrack_len();
        if !self.back_init {
            self.init_back(bl);
        }
        let target = need.min(NEIGHBOR_CAP);
        if self.back_exhausted || self.back_len >= target {
            return;
        }
        c.ensure_iter_context();
        let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let lprops = c.iter_context.lookup_props;
        let per_syl = c.iter_context.per_syllable;
        let syl = c
            .buffer
            .soa
            .syllables
            .get(c.buffer.idx)
            .copied()
            .unwrap_or(0);
        let ignore_zwnj = c.iter_context.ignore_zwnj;
        let ignore_zwj = c.iter_context.ignore_zwj;
        let ignore_hidden = c.iter_context.ignore_hidden;
        let gdef = &c.plan.layout.gdef;
        let out_soa = if c.buffer.have_separate_output {
            &c.buffer.out_soa
        } else {
            &c.buffer.soa
        };
        let links = &mut c.buffer.skip_links;
        let (mark_pages, _) =
            split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
        while self.back_len < target {
            let next_prev = self.back_next_pos;
            if next_prev == 0 {
                self.back_exhausted = true;
                break;
            }
            let Some(entry) = step_back_win_entry(
                has_di,
                lprops,
                per_syl,
                syl,
                ignore_zwnj,
                ignore_zwj,
                ignore_hidden,
                gdef,
                mark_pages,
                out_soa,
                links,
                next_prev.wrapping_sub(1),
            ) else {
                self.back_exhausted = true;
                break;
            };
            let idx_w = self.back_len;
            if let Some(slot) = self.back.get_mut(idx_w) {
                *slot = entry;
            }
            self.back_len = idx_w.wrapping_add(1);
            self.back_next_pos = entry.pos;
            self.back_has_skip |= (entry.flags & NW_CTX_SKIP) != 0;
        }
    }

    #[inline]
    fn ensure_fore(&mut self, c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>, need: usize) {
        let len = c.buffer.len;
        let per_syl = c.table == GSUB && c.per_syllable;
        if !self.fore_init {
            self.init_fore(c.buffer.idx, len, per_syl, &c.buffer.soa);
        }
        let target = need.min(NEIGHBOR_CAP);
        if self.fore_exhausted || self.fore_len >= target {
            return;
        }
        c.ensure_iter_context();
        let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
        let lprops = c.lookup_props;
        let in_mask = c.lookup_mask;
        let in_ignore_zwnj = c.table == GPOS;
        let in_ignore_zwj = c.auto_zwj;
        let in_ignore_hidden = c.table == GPOS;
        let ctx_ignore_zwnj = c.iter_context.ignore_zwnj;
        let ctx_ignore_zwj = c.iter_context.ignore_zwj;
        let ctx_ignore_hidden = c.iter_context.ignore_hidden;
        let gdef = &c.plan.layout.gdef;
        let soa = &c.buffer.soa;
        let links = &mut c.buffer.skip_links;
        let (mark_pages, _) =
            split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
        while self.fore_len < target {
            let next_from = self.fore_next_pos;
            if next_from >= len {
                self.fore_exhausted = true;
                break;
            }
            let Some(entry) = step_fore_win_entry(
                has_di,
                lprops,
                in_mask,
                self.fore_per_syl,
                self.fore_syl,
                self.fore_syl_limit,
                in_ignore_zwnj,
                in_ignore_zwj,
                in_ignore_hidden,
                ctx_ignore_zwnj,
                ctx_ignore_zwj,
                ctx_ignore_hidden,
                gdef,
                mark_pages,
                soa,
                links,
                next_from,
                len,
            ) else {
                self.fore_exhausted = true;
                break;
            };
            let idx_w = self.fore_len;
            if let Some(slot) = self.fore.get_mut(idx_w) {
                *slot = entry;
            }
            self.fore_len = idx_w.wrapping_add(1);
            self.fore_next_pos = entry.pos.wrapping_add(1);
            self.fore_ctx_has_skip |= (entry.flags & NW_CTX_SKIP) != 0;
            self.fore_in_has_skip |= (entry.flags & NW_IN_SKIP) != 0;
        }
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn check_chain_prefilter(
        &mut self,
        c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
        bt_len: usize,
        in_len: usize,
        la_len: usize,
        anchor_kind: u8,
        anchor_depth: usize,
        anchor_glyph: u32,
    ) -> bool {
        if bt_len > 0 {
            if !self.back_init {
                self.init_back(c.buffer.backtrack_len());
            }
            if self.back_exhausted && bt_len > self.back_len {
                return false;
            }
            if anchor_kind == super::context_index::ANCHOR_BT && anchor_depth < NEIGHBOR_CAP {
                self.ensure_back(c, anchor_depth.wrapping_add(1));
                if self.back_exhausted && bt_len > self.back_len {
                    return false;
                }
                if !self.back_has_skip
                    && let Some(&entry) = self.back.get(anchor_depth)
                {
                    return (entry.flags & NW_CTX_OK) != 0 && entry.cp == anchor_glyph;
                }
            }
        }
        let fore_need = in_len.saturating_sub(1).saturating_add(la_len);
        if fore_need > 0 {
            if !self.fore_init {
                let per_syl = c.table == GSUB && c.per_syllable;
                self.init_fore(c.buffer.idx, c.buffer.len, per_syl, &c.buffer.soa);
            }
            if self.fore_exhausted && fore_need > self.fore_len {
                return false;
            }
            let first_lig_id = c.buffer.soa.lig_props_at(c.buffer.idx) >> 5;
            if anchor_kind == super::context_index::ANCHOR_IN
                && first_lig_id == 0
                && anchor_depth < NEIGHBOR_CAP
            {
                self.ensure_fore(c, anchor_depth.wrapping_add(1));
                if self.fore_exhausted && fore_need > self.fore_len {
                    return false;
                }
                if !self.fore_in_has_skip
                    && let Some(&entry) = self.fore.get(anchor_depth)
                {
                    return (entry.flags & NW_IN_OK) != 0 && entry.cp == anchor_glyph;
                }
            } else if anchor_kind == super::context_index::ANCHOR_LA
                && (in_len == 1 || first_lig_id == 0)
            {
                let fore_at = in_len.saturating_sub(1).wrapping_add(anchor_depth);
                if fore_at < NEIGHBOR_CAP {
                    self.ensure_fore(c, fore_at.wrapping_add(1));
                    if self.fore_exhausted && fore_need > self.fore_len {
                        return false;
                    }
                    if !self.fore_ctx_has_skip
                        && (in_len == 1 || !self.fore_in_has_skip)
                        && let Some(&entry) = self.fore.get(fore_at)
                    {
                        return (entry.flags & NW_CTX_OK) != 0 && entry.cp == anchor_glyph;
                    }
                }
            }
        }
        true
    }

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn check_chain_id_anchor(
        &mut self,
        c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
        id: ContextSubtableId,
        bt_len: usize,
        in_len: usize,
        la_len: usize,
        anchor_part: u8,
        anchor_idx: usize,
    ) -> bool {
        if bt_len > 0 {
            if !self.back_init {
                self.init_back(c.buffer.backtrack_len());
            }
            if self.back_exhausted && bt_len > self.back_len {
                return false;
            }
            if anchor_part == super::context_index::ANCHOR_BT && anchor_idx < NEIGHBOR_CAP {
                self.ensure_back(c, anchor_idx.wrapping_add(1));
                if self.back_exhausted && bt_len > self.back_len {
                    return false;
                }
                if !self.back_has_skip
                    && let Some(&entry) = self.back.get(anchor_idx)
                {
                    if (entry.flags & NW_CTX_OK) == 0 {
                        return false;
                    }
                    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
                    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
                    if let Some(lc) = c.buffer.lazy_cache.as_deref()
                        && let Some((bt_slots, _, _)) = lc.context_chained(id)
                        && let Some(&slot) = bt_slots.get(anchor_idx)
                    {
                        return lc.context_covers(slot, GlyphId(entry.cp), gsub_bytes, gpos_bytes);
                    }
                }
            }
        }
        let fore_need = in_len.saturating_sub(1).saturating_add(la_len);
        if fore_need > 0 {
            if !self.fore_init {
                let per_syl = c.table == GSUB && c.per_syllable;
                self.init_fore(c.buffer.idx, c.buffer.len, per_syl, &c.buffer.soa);
            }
            if self.fore_exhausted && fore_need > self.fore_len {
                return false;
            }
            let first_lig_id = c.buffer.soa.lig_props_at(c.buffer.idx) >> 5;
            if anchor_part == super::context_index::ANCHOR_IN
                && first_lig_id == 0
                && anchor_idx < NEIGHBOR_CAP
            {
                self.ensure_fore(c, anchor_idx.wrapping_add(1));
                if self.fore_exhausted && fore_need > self.fore_len {
                    return false;
                }
                if !self.fore_in_has_skip
                    && let Some(&entry) = self.fore.get(anchor_idx)
                {
                    if (entry.flags & NW_IN_OK) == 0 {
                        return false;
                    }
                    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
                    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
                    if let Some(lc) = c.buffer.lazy_cache.as_deref()
                        && let Some((_, in_slots, _)) = lc.context_chained(id)
                        && let Some(&slot) = in_slots.get(anchor_idx.wrapping_add(1))
                    {
                        return lc.context_covers(slot, GlyphId(entry.cp), gsub_bytes, gpos_bytes);
                    }
                }
            } else if anchor_part == super::context_index::ANCHOR_LA
                && (in_len == 1 || first_lig_id == 0)
            {
                let fore_at = in_len.saturating_sub(1).wrapping_add(anchor_idx);
                if fore_at < NEIGHBOR_CAP {
                    self.ensure_fore(c, fore_at.wrapping_add(1));
                    if self.fore_exhausted && fore_need > self.fore_len {
                        return false;
                    }
                    if !self.fore_ctx_has_skip
                        && (in_len == 1 || !self.fore_in_has_skip)
                        && let Some(&entry) = self.fore.get(fore_at)
                    {
                        if (entry.flags & NW_CTX_OK) == 0 {
                            return false;
                        }
                        let gsub_bytes = c.plan.layout.gsub.raw_bytes;
                        let gpos_bytes = c.plan.layout.gpos.raw_bytes;
                        if let Some(lc) = c.buffer.lazy_cache.as_deref()
                            && let Some((_, _, la_slots)) = lc.context_chained(id)
                            && let Some(&slot) = la_slots.get(anchor_idx)
                        {
                            return lc.context_covers(
                                slot,
                                GlyphId(entry.cp),
                                gsub_bytes,
                                gpos_bytes,
                            );
                        }
                    }
                }
            }
        }
        true
    }
}

#[inline(always)]
fn input_lig_comps_zero_lig(idx: usize, soa: &SoaColumns, at: usize) -> Result<u32, usize> {
    let lp = soa.lig_props_at(at);
    if lp == 0 {
        return Ok(1);
    }
    let this_lig_id = lp >> 5;
    let this_lig_comp = if lp & crate::buffer::IS_LIG_BASE != 0 {
        0
    } else {
        lp & 0x0F
    };
    if this_lig_id != 0 && this_lig_comp != 0 {
        return Err(idx);
    }
    let gp = soa.glyph_props.get(at).copied().unwrap_or(0);
    let comps = if (gp & gprops::MULTIPLIED != 0) && this_lig_comp != 0 {
        0
    } else if (gp & gprops::LIGATURE != 0) && (lp & crate::buffer::IS_LIG_BASE != 0) {
        lp & 0x0F
    } else {
        1
    };
    Ok(u32::from(comps))
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn step_back_win_entry(
    has_di: bool,
    props: u32,
    per_syl: bool,
    syl: u8,
    ignore_zwnj: bool,
    ignore_zwj: bool,
    ignore_hidden: bool,
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    out_soa: &SoaColumns,
    links: &mut SkipLinks,
    prev: usize,
) -> Option<NeighborEntry> {
    let at = step_back_kept(gdef, mark_pages, props, prev, out_soa, links)?;
    let mask = out_soa.masks.get(at).copied().unwrap_or(0);
    let syl_ok = !per_syl || syl == 0 || out_soa.syllables.get(at).copied().unwrap_or(0) == syl;
    let ctx_ok = mask != 0 && syl_ok;
    let ctx_skip = has_di
        && may_skip_kept_flags(ignore_zwnj, ignore_zwj, ignore_hidden, out_soa, at) == Skip::Maybe;
    let cp = out_soa.codepoints.get(at).copied().unwrap_or(0);
    let mut flags = 0u8;
    if ctx_ok {
        flags |= NW_CTX_OK;
    }
    if ctx_skip {
        flags |= NW_CTX_SKIP;
    }
    Some(NeighborEntry { pos: at, cp, flags })
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn step_fore_win_entry(
    has_di: bool,
    props: u32,
    in_mask: Mask,
    per_syl: bool,
    syl: u8,
    syl_limit: usize,
    in_ignore_zwnj: bool,
    in_ignore_zwj: bool,
    in_ignore_hidden: bool,
    ctx_ignore_zwnj: bool,
    ctx_ignore_zwj: bool,
    ctx_ignore_hidden: bool,
    gdef: &super::Gdef<'_>,
    mark_pages: Option<&super::MarkSetPages>,
    soa: &SoaColumns,
    links: &mut SkipLinks,
    next: usize,
    end: usize,
) -> Option<NeighborEntry> {
    let at = step_fore_kept(gdef, mark_pages, props, next, end, soa, links)?;
    let mask = soa.masks.get(at).copied().unwrap_or(0);
    let syl_ok = if has_di {
        !per_syl || syl == 0 || soa.syllables.get(at).copied().unwrap_or(0) == syl
    } else {
        at < syl_limit
    };
    let ctx_ok = mask != 0 && syl_ok;
    let in_ok = (mask & in_mask != 0) && syl_ok;
    let (ctx_skip, in_skip) = if has_di {
        (
            may_skip_kept_flags(ctx_ignore_zwnj, ctx_ignore_zwj, ctx_ignore_hidden, soa, at)
                == Skip::Maybe,
            may_skip_kept_flags(in_ignore_zwnj, in_ignore_zwj, in_ignore_hidden, soa, at)
                == Skip::Maybe,
        )
    } else {
        (false, false)
    };
    let cp = soa.codepoints.get(at).copied().unwrap_or(0);
    let mut flags = 0u8;
    if ctx_ok {
        flags |= NW_CTX_OK;
    }
    if ctx_skip {
        flags |= NW_CTX_SKIP;
    }
    if in_ok {
        flags |= NW_IN_OK;
    }
    if in_skip {
        flags |= NW_IN_SKIP;
    }
    Some(NeighborEntry { pos: at, cp, flags })
}

pub(crate) fn match_backtrack_win<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    matcher: MatchFn<'p>,
    win: Option<&mut NeighborWindow>,
) -> Result<usize, usize> {
    let Some(win) = win else {
        return match_backtrack(c, count, matcher);
    };
    let bl = c.buffer.backtrack_len();
    if count == 0 {
        return Ok(bl);
    }
    if bl == 0 {
        return Err(0);
    }
    c.ensure_iter_context();
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let lprops = c.iter_context.lookup_props;
    let per_syl = c.iter_context.per_syllable;
    let syl = c
        .buffer
        .soa
        .syllables
        .get(c.buffer.idx)
        .copied()
        .unwrap_or(0);
    let ignore_zwnj = c.iter_context.ignore_zwnj;
    let ignore_zwj = c.iter_context.ignore_zwj;
    let ignore_hidden = c.iter_context.ignore_hidden;
    if !win.back_init {
        win.init_back(bl);
    }
    if !TRACK_UNSAFE && win.back_exhausted && count > win.back_len {
        return Err(0);
    }
    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
    let gdef = &c.plan.layout.gdef;
    let out_soa = if c.buffer.have_separate_output {
        &c.buffer.out_soa
    } else {
        &c.buffer.soa
    };
    let links = &mut c.buffer.skip_links;
    let (mark_pages, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
    with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
        if !TRACK_UNSAFE && !win.back_has_skip && count <= win.back_len {
            let last = count.wrapping_sub(1);
            let Some(last_entry) = win.back.get(last).copied() else {
                return Err(0);
            };
            if (last_entry.flags & NW_CTX_OK) == 0 || !pred(last, last_entry.cp) {
                return Err(0);
            }
            for (rel, &entry) in win.back.get(..last).unwrap_or(&[]).iter().enumerate() {
                if (entry.flags & NW_CTX_OK) == 0 || !pred(rel, entry.cp) {
                    return Err(0);
                }
            }
            return Ok(last_entry.pos);
        }
        let mut w_idx = 0usize;
        let mut pos = bl;
        for rel in 0..count {
            let matched_at = loop {
                if w_idx < win.back_len {
                    let Some(entry) = win.back.get(w_idx).copied() else {
                        return Err(0);
                    };
                    w_idx = w_idx.wrapping_add(1);
                    if (entry.flags & NW_CTX_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_CTX_SKIP) == 0 {
                        return Err(entry.pos.max(1).wrapping_sub(1));
                    }
                    pos = entry.pos;
                } else if win.back_exhausted {
                    return Err(0);
                } else if win.back_len < NEIGHBOR_CAP {
                    let next_prev = win.back_next_pos;
                    if next_prev == 0 {
                        win.back_exhausted = true;
                        return Err(0);
                    }
                    let Some(entry) = step_back_win_entry(
                        has_di,
                        lprops,
                        per_syl,
                        syl,
                        ignore_zwnj,
                        ignore_zwj,
                        ignore_hidden,
                        gdef,
                        mark_pages,
                        out_soa,
                        links,
                        next_prev.wrapping_sub(1),
                    ) else {
                        win.back_exhausted = true;
                        return Err(0);
                    };
                    let idx_w = win.back_len;
                    if let Some(slot) = win.back.get_mut(idx_w) {
                        *slot = entry;
                    }
                    win.back_len = idx_w.wrapping_add(1);
                    win.back_next_pos = entry.pos;
                    win.back_has_skip |= (entry.flags & NW_CTX_SKIP) != 0;
                    w_idx = idx_w.wrapping_add(1);
                    if (entry.flags & NW_CTX_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_CTX_SKIP) == 0 {
                        return Err(entry.pos.max(1).wrapping_sub(1));
                    }
                    pos = entry.pos;
                } else {
                    if pos == 0 {
                        return Err(0);
                    }
                    let Some(entry) = step_back_win_entry(
                        has_di,
                        lprops,
                        per_syl,
                        syl,
                        ignore_zwnj,
                        ignore_zwj,
                        ignore_hidden,
                        gdef,
                        mark_pages,
                        out_soa,
                        links,
                        pos.wrapping_sub(1),
                    ) else {
                        return Err(0);
                    };
                    if (entry.flags & NW_CTX_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_CTX_SKIP) == 0 {
                        return Err(entry.pos.max(1).wrapping_sub(1));
                    }
                    pos = entry.pos;
                }
            };
            pos = matched_at;
        }
        Ok(pos)
    })
}

fn match_input_win<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    matcher: MatchFn<'p>,
    positions: &mut MatchPositions,
    win: Option<&mut NeighborWindow>,
) -> Result<(usize, u32, Option<usize>), usize> {
    let idx = c.buffer.idx;
    if count <= 1 {
        positions.set(0, idx);
        let comps = u32::from(c.buffer.soa.lig_num_comps_at(idx));
        return Ok((idx.wrapping_add(1), comps, Some(0)));
    }
    if count > MAX_CONTEXT_LENGTH {
        return Err(idx);
    }
    let first_lp = c.buffer.soa.lig_props_at(idx);
    let first_lig_id = first_lp >> 5;
    let Some(win) = win.filter(|_| first_lig_id == 0) else {
        return match_input(c, count, matcher, positions).map(|(end, comps)| (end, comps, None));
    };
    c.ensure_iter_context();
    let len = c.buffer.len;
    let per_syl = c.table == GSUB && c.per_syllable;
    if !win.fore_init {
        win.init_fore(idx, len, per_syl, &c.buffer.soa);
    }
    let need = count.wrapping_sub(1);
    if !TRACK_UNSAFE && win.fore_exhausted && need > win.fore_len {
        return Err(len);
    }
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let lprops = c.lookup_props;
    let in_mask = c.lookup_mask;
    let in_ignore_zwnj = c.table == GPOS;
    let in_ignore_zwj = c.auto_zwj;
    let in_ignore_hidden = c.table == GPOS;
    let ctx_ignore_zwnj = c.iter_context.ignore_zwnj;
    let ctx_ignore_zwj = c.iter_context.ignore_zwj;
    let ctx_ignore_hidden = c.iter_context.ignore_hidden;
    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
    let gdef = &c.plan.layout.gdef;
    let soa = &c.buffer.soa;
    let links = &mut c.buffer.skip_links;
    let (mark_pages, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
    with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
        if !TRACK_UNSAFE && !win.fore_in_has_skip && need <= win.fore_len {
            let last = need.wrapping_sub(1);
            let Some(last_entry) = win.fore.get(last).copied() else {
                return Err(len);
            };
            if (last_entry.flags & NW_IN_OK) == 0 || !pred(last, last_entry.cp) {
                return Err(len);
            }
            for (rel, &entry) in win.fore.get(..last).unwrap_or(&[]).iter().enumerate() {
                if (entry.flags & NW_IN_OK) == 0 || !pred(rel, entry.cp) {
                    return Err(len);
                }
            }
            let mut total = u32::from(soa.lig_num_comps_at(idx));
            positions.set(0, idx);
            for (rel, &entry) in win.fore.get(..need).unwrap_or(&[]).iter().enumerate() {
                positions.set(rel.wrapping_add(1), entry.pos);
                total = total.wrapping_add(input_lig_comps_zero_lig(idx, soa, entry.pos)?);
            }
            return Ok((last_entry.pos.wrapping_add(1), total, Some(need)));
        }
        let mut w_idx = 0usize;
        let mut pos = idx;
        let mut total: u32 = 0;
        let mut in_window = true;
        for rel in 0..need {
            let matched_at = loop {
                if in_window && w_idx < win.fore_len {
                    let Some(entry) = win.fore.get(w_idx).copied() else {
                        return Err(len);
                    };
                    w_idx = w_idx.wrapping_add(1);
                    if (entry.flags & NW_IN_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_IN_SKIP) == 0 {
                        return Err(entry.pos.wrapping_add(1));
                    }
                    pos = entry.pos;
                } else if in_window && win.fore_exhausted {
                    return Err(len);
                } else if in_window && win.fore_len < NEIGHBOR_CAP {
                    let next_from = win.fore_next_pos;
                    if next_from >= len {
                        win.fore_exhausted = true;
                        return Err(len);
                    }
                    let Some(entry) = step_fore_win_entry(
                        has_di,
                        lprops,
                        in_mask,
                        win.fore_per_syl,
                        win.fore_syl,
                        win.fore_syl_limit,
                        in_ignore_zwnj,
                        in_ignore_zwj,
                        in_ignore_hidden,
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        gdef,
                        mark_pages,
                        soa,
                        links,
                        next_from,
                        len,
                    ) else {
                        win.fore_exhausted = true;
                        return Err(len);
                    };
                    let idx_w = win.fore_len;
                    if let Some(slot) = win.fore.get_mut(idx_w) {
                        *slot = entry;
                    }
                    win.fore_len = idx_w.wrapping_add(1);
                    win.fore_next_pos = entry.pos.wrapping_add(1);
                    win.fore_ctx_has_skip |= (entry.flags & NW_CTX_SKIP) != 0;
                    win.fore_in_has_skip |= (entry.flags & NW_IN_SKIP) != 0;
                    w_idx = idx_w.wrapping_add(1);
                    if (entry.flags & NW_IN_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_IN_SKIP) == 0 {
                        return Err(entry.pos.wrapping_add(1));
                    }
                    pos = entry.pos;
                } else {
                    in_window = false;
                    let next_from = pos.wrapping_add(1);
                    if next_from >= len {
                        return Err(len);
                    }
                    let Some(entry) = step_fore_win_entry(
                        has_di,
                        lprops,
                        in_mask,
                        win.fore_per_syl,
                        win.fore_syl,
                        win.fore_syl_limit,
                        in_ignore_zwnj,
                        in_ignore_zwj,
                        in_ignore_hidden,
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        gdef,
                        mark_pages,
                        soa,
                        links,
                        next_from,
                        len,
                    ) else {
                        return Err(len);
                    };
                    if (entry.flags & NW_IN_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_IN_SKIP) == 0 {
                        return Err(entry.pos.wrapping_add(1));
                    }
                    pos = entry.pos;
                }
            };
            pos = matched_at;
            positions.set(rel.wrapping_add(1), matched_at);
            total = total.wrapping_add(input_lig_comps_zero_lig(idx, soa, matched_at)?);
        }
        positions.set(0, idx);
        let first_comps = u32::from(soa.lig_num_comps_at(idx));
        Ok((
            pos.wrapping_add(1),
            total.wrapping_add(first_comps),
            in_window.then_some(w_idx),
        ))
    })
}

pub(crate) fn match_lookahead_win<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    matcher: MatchFn<'p>,
    start: usize,
    win: Option<&mut NeighborWindow>,
    fore_cursor: Option<usize>,
) -> Result<usize, usize> {
    if count == 0 {
        return Ok(start);
    }
    let (Some(win), Some(cursor)) = (win, fore_cursor) else {
        return match_lookahead(c, count, matcher, start);
    };
    let len = c.buffer.len;
    if start == 0 {
        return Err(len);
    }
    c.ensure_iter_context();
    let per_syl = c.table == GSUB && c.per_syllable;
    if !win.fore_init {
        win.init_fore(c.buffer.idx, len, per_syl, &c.buffer.soa);
    }
    if !TRACK_UNSAFE && win.fore_exhausted && cursor.wrapping_add(count) > win.fore_len {
        return Err(len);
    }
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    let lprops = c.lookup_props;
    let in_mask = c.lookup_mask;
    let in_ignore_zwnj = c.table == GPOS;
    let in_ignore_zwj = c.auto_zwj;
    let in_ignore_hidden = c.table == GPOS;
    let ctx_ignore_zwnj = c.iter_context.ignore_zwnj;
    let ctx_ignore_zwj = c.iter_context.ignore_zwj;
    let ctx_ignore_hidden = c.iter_context.ignore_hidden;
    let gsub_bytes = c.plan.layout.gsub.raw_bytes;
    let gpos_bytes = c.plan.layout.gpos.raw_bytes;
    let gdef = &c.plan.layout.gdef;
    let soa = &c.buffer.soa;
    let links = &mut c.buffer.skip_links;
    let (mark_pages, lc) = split_lazy_for_match(c.buffer.lazy_cache.as_deref_mut(), gdef, lprops);
    with_props0_matcher!(matcher, lc, gsub_bytes, gpos_bytes, |pred| {
        if !TRACK_UNSAFE && !win.fore_ctx_has_skip && cursor.wrapping_add(count) <= win.fore_len {
            let last = count.wrapping_sub(1);
            let last_slot = cursor.wrapping_add(last);
            let Some(last_entry) = win.fore.get(last_slot).copied() else {
                return Err(len);
            };
            if (last_entry.flags & NW_CTX_OK) == 0 || !pred(last, last_entry.cp) {
                return Err(len);
            }
            for (rel, &entry) in win
                .fore
                .get(cursor..last_slot)
                .unwrap_or(&[])
                .iter()
                .enumerate()
            {
                if (entry.flags & NW_CTX_OK) == 0 || !pred(rel, entry.cp) {
                    return Err(len);
                }
            }
            return Ok(last_entry.pos.wrapping_add(1));
        }
        let mut w_idx = cursor;
        let mut pos = start.wrapping_sub(1);
        let mut in_window = true;
        for rel in 0..count {
            let matched_at = loop {
                if in_window && w_idx < win.fore_len {
                    let Some(entry) = win.fore.get(w_idx).copied() else {
                        return Err(len);
                    };
                    w_idx = w_idx.wrapping_add(1);
                    if (entry.flags & NW_CTX_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_CTX_SKIP) == 0 {
                        return Err(entry.pos.wrapping_add(1));
                    }
                    pos = entry.pos;
                } else if in_window && win.fore_exhausted {
                    return Err(len);
                } else if in_window && win.fore_len < NEIGHBOR_CAP {
                    let next_from = win.fore_next_pos;
                    if next_from >= len {
                        win.fore_exhausted = true;
                        return Err(len);
                    }
                    let Some(entry) = step_fore_win_entry(
                        has_di,
                        lprops,
                        in_mask,
                        win.fore_per_syl,
                        win.fore_syl,
                        win.fore_syl_limit,
                        in_ignore_zwnj,
                        in_ignore_zwj,
                        in_ignore_hidden,
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        gdef,
                        mark_pages,
                        soa,
                        links,
                        next_from,
                        len,
                    ) else {
                        win.fore_exhausted = true;
                        return Err(len);
                    };
                    let idx_w = win.fore_len;
                    if let Some(slot) = win.fore.get_mut(idx_w) {
                        *slot = entry;
                    }
                    win.fore_len = idx_w.wrapping_add(1);
                    win.fore_next_pos = entry.pos.wrapping_add(1);
                    win.fore_ctx_has_skip |= (entry.flags & NW_CTX_SKIP) != 0;
                    win.fore_in_has_skip |= (entry.flags & NW_IN_SKIP) != 0;
                    w_idx = idx_w.wrapping_add(1);
                    if (entry.flags & NW_CTX_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_CTX_SKIP) == 0 {
                        return Err(entry.pos.wrapping_add(1));
                    }
                    pos = entry.pos;
                } else {
                    in_window = false;
                    let next_from = pos.wrapping_add(1);
                    if next_from >= len {
                        return Err(len);
                    }
                    let Some(entry) = step_fore_win_entry(
                        has_di,
                        lprops,
                        in_mask,
                        win.fore_per_syl,
                        win.fore_syl,
                        win.fore_syl_limit,
                        in_ignore_zwnj,
                        in_ignore_zwj,
                        in_ignore_hidden,
                        ctx_ignore_zwnj,
                        ctx_ignore_zwj,
                        ctx_ignore_hidden,
                        gdef,
                        mark_pages,
                        soa,
                        links,
                        next_from,
                        len,
                    ) else {
                        return Err(len);
                    };
                    if (entry.flags & NW_CTX_OK) != 0 && pred(rel, entry.cp) {
                        break entry.pos;
                    }
                    if (entry.flags & NW_CTX_SKIP) == 0 {
                        return Err(entry.pos.wrapping_add(1));
                    }
                    pos = entry.pos;
                }
            };
            pos = matched_at;
        }
        Ok(pos.wrapping_add(1))
    })
}

#[derive(Clone, Copy)]
enum LookupSource<'a> {
    Slice(LookupRecords<'a>),
    CompiledPlan(&'a [u32]),
    CompiledLazy {
        set_idx: usize,
        rule_idx: usize,
        len: usize,
    },
}

/// `apply_lookup`: applies the nested lookups of a matched rule.
pub(crate) fn apply_lookup(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    records: LookupRecords<'_>,
    match_end: usize,
    positions: &mut MatchPositions,
) {
    apply_lookup_from_slice(
        c,
        count,
        LookupSource::Slice(records),
        match_end,
        &mut positions.0,
    );
}

fn apply_lookup_from(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    source: LookupSource<'_>,
    match_end: usize,
    positions: &mut MatchPositions,
) {
    apply_lookup_from_slice(c, count, source, match_end, &mut positions.0);
}

fn copy_within_slice(s: &mut [usize], from: usize, to: usize, n: usize) {
    let Some(src_end) = from.checked_add(n) else {
        return;
    };
    let Some(dst_end) = to.checked_add(n) else {
        return;
    };
    if src_end <= s.len() && dst_end <= s.len() {
        s.copy_within(from..src_end, to);
    }
}

#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_lookup_from_spill(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    mut count: usize,
    source: LookupSource<'_>,
    mut end: i64,
    positions: &[usize],
    cur_rec_i: usize,
    record_count: usize,
    idx: usize,
    delta: i64,
) {
    let to_i = |v: usize| i64::try_from(v).unwrap_or(i64::MAX);
    let to_u = |v: i64| usize::try_from(v).unwrap_or(0);
    let mut spill = [0usize; MAX_CONTEXT_LENGTH];
    let n_copy = positions.len().min(MAX_CONTEXT_LENGTH);
    if let (Some(dst), Some(src)) = (spill.get_mut(..n_copy), positions.get(..n_copy)) {
        dst.copy_from_slice(src);
    }
    let mut next = to_i(idx).wrapping_add(1);
    let count_i = to_i(count);
    let from = to_u(next);
    let to = to_u(next.wrapping_add(delta));
    let n = to_u(count_i.wrapping_sub(next));
    copy_within_slice(&mut spill, from, to, n);
    next = next.wrapping_add(delta);
    count = to_u(count_i.wrapping_add(delta));
    let mut j = idx.wrapping_add(1);
    while to_i(j) < next {
        let prev = spill.get(j.wrapping_sub(1)).copied().unwrap_or(0);
        if let Some(slot) = spill.get_mut(j) {
            *slot = prev.wrapping_add(1);
        }
        j = j.wrapping_add(1);
    }
    let mut k = to_u(next);
    while k < count {
        let p = spill.get(k).copied().unwrap_or(0);
        if let Some(slot) = spill.get_mut(k) {
            *slot = to_u(to_i(p).wrapping_add(delta));
        }
        k = k.wrapping_add(1);
    }

    for rec_i in cur_rec_i.wrapping_add(1)..record_count {
        if !c.buffer.successful {
            break;
        }
        let (seq_index, lookup_index) = match source {
            LookupSource::Slice(r) => {
                let Some(rec) = r.iter().nth(rec_i) else {
                    break;
                };
                (rec.sequence_index, rec.lookup_index)
            }
            LookupSource::CompiledPlan(r) => {
                let Some(&w) = r.get(rec_i) else {
                    break;
                };
                (
                    u16::try_from(w >> 16).unwrap_or(0),
                    u16::try_from(w & 0xFFFF).unwrap_or(0),
                )
            }
            LookupSource::CompiledLazy {
                set_idx, rule_idx, ..
            } => {
                let Some(pair) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.chain_rules.view_at(set_idx))
                    .and_then(|v| {
                        v.rules
                            .get(rule_idx)
                            .and_then(|r| v.rule_lookup_at(r, rec_i))
                    })
                else {
                    break;
                };
                pair
            }
        };
        let idx = usize::from(seq_index);
        if idx >= count {
            continue;
        }
        let orig_len = c
            .buffer
            .backtrack_len()
            .wrapping_add(c.buffer.lookahead_len());
        let pos = spill.get(idx).copied().unwrap_or(0);
        if pos >= orig_len {
            continue;
        }
        if !c.buffer.move_to(pos) {
            break;
        }
        if c.buffer.max_ops <= 0 {
            break;
        }
        if !c.recurse(lookup_index) {
            continue;
        }
        let new_len = c
            .buffer
            .backtrack_len()
            .wrapping_add(c.buffer.lookahead_len());
        let mut delta = to_i(new_len).wrapping_sub(to_i(orig_len));
        if delta == 0 {
            continue;
        }
        end = end.wrapping_add(delta);
        let pos = to_i(spill.get(idx).copied().unwrap_or(0));
        if end < pos {
            delta = delta.wrapping_add(pos.wrapping_sub(end));
            end = pos;
        }
        let mut next = to_i(idx).wrapping_add(1);
        let count_i = to_i(count);
        if delta > 0 {
            if to_u(delta).saturating_add(count) > MAX_CONTEXT_LENGTH {
                break;
            }
        } else {
            delta = delta.max(next.wrapping_sub(count_i));
            next = next.wrapping_sub(delta);
        }
        let from = to_u(next);
        let to = to_u(next.wrapping_add(delta));
        let n = to_u(count_i.wrapping_sub(next));
        copy_within_slice(&mut spill, from, to, n);
        next = next.wrapping_add(delta);
        count = to_u(count_i.wrapping_add(delta));
        let mut j = idx.wrapping_add(1);
        while to_i(j) < next {
            let prev = spill.get(j.wrapping_sub(1)).copied().unwrap_or(0);
            if let Some(slot) = spill.get_mut(j) {
                *slot = prev.wrapping_add(1);
            }
            j = j.wrapping_add(1);
        }
        let mut k = to_u(next);
        while k < count {
            let p = spill.get(k).copied().unwrap_or(0);
            if let Some(slot) = spill.get_mut(k) {
                *slot = to_u(to_i(p).wrapping_add(delta));
            }
            k = k.wrapping_add(1);
        }
    }
    let _ = c.buffer.move_to(to_u(end.max(0)));
}

fn apply_lookup_from_slice(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    mut count: usize,
    source: LookupSource<'_>,
    match_end: usize,
    positions: &mut [usize],
) {
    let to_i = |v: usize| i64::try_from(v).unwrap_or(i64::MAX);
    let to_u = |v: i64| usize::try_from(v).unwrap_or(0);
    let record_count = match source {
        LookupSource::Slice(r) => r.len(),
        LookupSource::CompiledPlan(r) => r.len(),
        LookupSource::CompiledLazy { len, .. } => len,
    };
    if record_count == 1
        && count > 0
        && let Some((seq_index, lookup_index)) = match source {
            LookupSource::Slice(r) => r
                .iter()
                .next()
                .map(|rec| (rec.sequence_index, rec.lookup_index)),
            LookupSource::CompiledPlan(r) => r.first().map(|&w| {
                (
                    u16::try_from(w >> 16).unwrap_or(0),
                    u16::try_from(w & 0xFFFF).unwrap_or(0),
                )
            }),
            LookupSource::CompiledLazy {
                set_idx, rule_idx, ..
            } => c
                .buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.chain_rules.view_at(set_idx))
                .and_then(|v| v.rules.get(rule_idx).and_then(|r| v.rule_lookup_at(r, 0))),
        }
        && usize::from(seq_index) < count
        && usize::from(seq_index) < positions.len()
    {
        if !c.buffer.successful {
            return;
        }
        let seq = usize::from(seq_index);
        let orig_idx = c.buffer.idx;
        let bl = c.buffer.backtrack_len();
        let orig_len = bl.wrapping_add(c.buffer.lookahead_len());
        let mut end = to_i(bl)
            .wrapping_add(to_i(match_end))
            .wrapping_sub(to_i(orig_idx));
        let raw_pos = positions.get(seq).copied().unwrap_or(0);
        let pos = if raw_pos == orig_idx {
            bl
        } else {
            to_u(
                to_i(raw_pos)
                    .wrapping_add(to_i(bl))
                    .wrapping_sub(to_i(orig_idx)),
            )
        };
        if pos < orig_len {
            if pos != bl && !c.buffer.move_to(pos) {
                return;
            }
            if c.buffer.max_ops > 0 && c.recurse(lookup_index) {
                let new_len = c
                    .buffer
                    .backtrack_len()
                    .wrapping_add(c.buffer.lookahead_len());
                let delta = to_i(new_len).wrapping_sub(to_i(orig_len));
                if delta != 0 {
                    end = end.wrapping_add(delta);
                    let pos_i = to_i(pos);
                    if end < pos_i {
                        end = pos_i;
                    }
                }
            }
        }
        let target_end = to_u(end.max(0));
        if !c.buffer.have_output {
            if c.buffer.successful {
                c.buffer.idx = target_end;
            }
        } else if c.buffer.out_len != target_end {
            let _ = c.buffer.move_to(target_end);
        }
        return;
    }

    let bl = c.buffer.backtrack_len();
    let mut end = to_i(bl)
        .wrapping_add(to_i(match_end))
        .wrapping_sub(to_i(c.buffer.idx));
    let delta0 = to_i(bl).wrapping_sub(to_i(c.buffer.idx));
    for p in positions.iter_mut().take(count) {
        *p = to_u(to_i(*p).wrapping_add(delta0));
    }

    for rec_i in 0..record_count {
        if !c.buffer.successful {
            break;
        }
        let (seq_index, lookup_index) = match source {
            LookupSource::Slice(r) => {
                let Some(rec) = r.iter().nth(rec_i) else {
                    break;
                };
                (rec.sequence_index, rec.lookup_index)
            }
            LookupSource::CompiledPlan(r) => {
                let Some(&w) = r.get(rec_i) else {
                    break;
                };
                (
                    u16::try_from(w >> 16).unwrap_or(0),
                    u16::try_from(w & 0xFFFF).unwrap_or(0),
                )
            }
            LookupSource::CompiledLazy {
                set_idx, rule_idx, ..
            } => {
                let Some(pair) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.chain_rules.view_at(set_idx))
                    .and_then(|v| {
                        v.rules
                            .get(rule_idx)
                            .and_then(|r| v.rule_lookup_at(r, rec_i))
                    })
                else {
                    break;
                };
                pair
            }
        };
        let idx = usize::from(seq_index);
        if idx >= count {
            continue;
        }
        let orig_len = c
            .buffer
            .backtrack_len()
            .wrapping_add(c.buffer.lookahead_len());
        let pos = positions.get(idx).copied().unwrap_or(0);
        if pos >= orig_len {
            continue;
        }
        if !c.buffer.move_to(pos) {
            break;
        }
        if c.buffer.max_ops <= 0 {
            break;
        }
        if !c.recurse(lookup_index) {
            continue;
        }
        let new_len = c
            .buffer
            .backtrack_len()
            .wrapping_add(c.buffer.lookahead_len());
        let mut delta = to_i(new_len).wrapping_sub(to_i(orig_len));
        if delta == 0 {
            continue;
        }
        end = end.wrapping_add(delta);
        let pos = to_i(positions.get(idx).copied().unwrap_or(0));
        if end < pos {
            delta = delta.wrapping_add(pos.wrapping_sub(end));
            end = pos;
        }
        if rec_i.wrapping_add(1) >= record_count {
            break;
        }
        let mut next = to_i(idx).wrapping_add(1);
        let count_i = to_i(count);
        if delta > 0 {
            let new_count = to_u(delta).saturating_add(count);
            if new_count > MAX_CONTEXT_LENGTH {
                break;
            }
            if new_count > positions.len() {
                apply_lookup_from_spill(
                    c,
                    count,
                    source,
                    end,
                    positions,
                    rec_i,
                    record_count,
                    idx,
                    delta,
                );
                return;
            }
        } else {
            delta = delta.max(next.wrapping_sub(count_i));
            next = next.wrapping_sub(delta);
        }
        let from = to_u(next);
        let to = to_u(next.wrapping_add(delta));
        let n = to_u(count_i.wrapping_sub(next));
        copy_within_slice(positions, from, to, n);
        next = next.wrapping_add(delta);
        count = to_u(count_i.wrapping_add(delta));
        let mut j = idx.wrapping_add(1);
        while to_i(j) < next {
            let prev = positions.get(j.wrapping_sub(1)).copied().unwrap_or(0);
            if let Some(slot) = positions.get_mut(j) {
                *slot = prev.wrapping_add(1);
            }
            j = j.wrapping_add(1);
        }
        let mut k = to_u(next);
        while k < count {
            let p = positions.get(k).copied().unwrap_or(0);
            if let Some(slot) = positions.get_mut(k) {
                *slot = to_u(to_i(p).wrapping_add(delta));
            }
            k = k.wrapping_add(1);
        }
    }
    let _ = c.buffer.move_to(to_u(end.max(0)));
}

/// The match functions of a context: glyphs or classes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum RuleMatch<'a> {
    Glyphs,
    Classes {
        backtrack: ClassDef<'a>,
        input: ClassDef<'a>,
        lookahead: ClassDef<'a>,
        bt_cd_idx: Option<u16>,
        in_cd_idx: Option<u16>,
        la_cd_idx: Option<u16>,
    },
}

impl<'a> RuleMatch<'a> {
    fn backtrack(&self, values: GlyphArray<'a>) -> MatchFn<'a> {
        match *self {
            RuleMatch::Glyphs => MatchFn::Glyph(values),
            RuleMatch::Classes {
                backtrack,
                bt_cd_idx,
                ..
            } => MatchFn::Class(values, backtrack, bt_cd_idx),
        }
    }
    pub(super) fn input(&self, values: GlyphArray<'a>) -> MatchFn<'a> {
        match *self {
            RuleMatch::Glyphs => MatchFn::Glyph(values),
            RuleMatch::Classes {
                input, in_cd_idx, ..
            } => MatchFn::Class(values, input, in_cd_idx),
        }
    }
    fn lookahead(&self, values: GlyphArray<'a>) -> MatchFn<'a> {
        match *self {
            RuleMatch::Glyphs => MatchFn::Glyph(values),
            RuleMatch::Classes {
                lookahead,
                la_cd_idx,
                ..
            } => MatchFn::Class(values, lookahead, la_cd_idx),
        }
    }
    #[inline]
    fn input_val(&self, c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>, cp: u32) -> u32 {
        match *self {
            RuleMatch::Glyphs => cp,
            RuleMatch::Classes {
                input, in_cd_idx, ..
            } => c.chain_class_with_idx(in_cd_idx, input, GlyphId(cp)),
        }
    }
    #[inline]
    fn chain_classes(
        &self,
        c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
        cp: u32,
    ) -> (u32, u32) {
        match *self {
            RuleMatch::Glyphs => (cp, cp),
            RuleMatch::Classes {
                input,
                lookahead,
                in_cd_idx,
                la_cd_idx,
                ..
            } => {
                let in_cls = c.chain_class_with_idx(in_cd_idx, input, GlyphId(cp));
                let la_cls = if la_cd_idx.is_some() && la_cd_idx == in_cd_idx {
                    in_cls
                } else {
                    c.chain_class_with_idx(la_cd_idx, lookahead, GlyphId(cp))
                };
                (in_cls, la_cls)
            }
        }
    }
}

/// `context_apply_lookup_win`.
fn context_apply_lookup_win<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    count: usize,
    input: MatchFn<'p>,
    records: LookupRecords<'_>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    if count > MAX_CONTEXT_LENGTH {
        return false;
    }
    if count <= 1 {
        let idx = c.buffer.idx;
        let end = idx.wrapping_add(1);
        c.buffer.unsafe_to_break(idx, end);
        let mut positions = [idx];
        apply_lookup_from_slice(c, count, LookupSource::Slice(records), end, &mut positions);
        return true;
    }
    let mut positions = MatchPositions::new();
    match match_input_win::<TRACK_UNSAFE>(c, count, input, &mut positions, win) {
        Ok((end, _, _)) => {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_break(idx, end);
            apply_lookup(c, count, records, end, &mut positions);
            true
        }
        Err(end) => {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, end);
            false
        }
    }
}

/// `Rule::apply`.
fn rule_apply<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    r: &Rule<'a>,
    m: RuleMatch<'a>,
) -> bool {
    rule_apply_win::<true>(c, r, m, None)
}

fn rule_apply_win<'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    r: &Rule<'a>,
    m: RuleMatch<'a>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    context_apply_lookup_win::<TRACK_UNSAFE>(
        c,
        r.input.len().wrapping_add(1),
        m.input(r.input),
        r.lookups,
        win,
    )
}

/// The skippy iterator's first two glyphs for the rule set fast path:
/// `None` to take the slow path, else `(first_cp, unsafe_to1, second_cp, unsafe_to2)`.
fn fast_path_glyphs(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
) -> Option<(Option<u32>, usize, Option<u32>, usize)> {
    let idx = c.buffer.idx;
    c.iter_reset(Which::Context, idx);
    c.iter_context.set_match(Some(MatchFn::Always));
    let first = match c.iter_next(Which::Context) {
        Ok(()) => {
            let at = c.iter_context.idx;
            if c.may_skip_at(Which::Context, at) != Skip::No {
                return None;
            }
            let cp = c.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
            (Some(cp), at.wrapping_add(1))
        }
        Err(unsafe_to) => (None, unsafe_to),
    };
    if first.0.is_none() {
        return Some((None, first.1, None, 0));
    }
    let second = match c.iter_next(Which::Context) {
        Ok(()) => {
            let at = c.iter_context.idx;
            if c.may_skip_at(Which::Context, at) != Skip::No {
                return None;
            }
            let cp = c.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
            (Some(cp), at.wrapping_add(1))
        }
        Err(_) => (None, 0),
    };
    Some((first.0, first.1, second.0, second.1))
}

/// `RuleSet::apply`, with HarfBuzz's fast path for more than four rules.
fn rule_set_apply<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    sets: &RuleSets<'a>,
    index: usize,
    m: RuleMatch<'a>,
) -> bool {
    let Ok(Some(set)) = sets.get(index) else {
        return false;
    };
    let mut rules = (0..set.len()).filter_map(|i| set.get(i).ok().flatten());
    if set.len() <= 4 {
        return rules.any(|r| rule_apply(c, &r, m));
    }
    let Some((first, unsafe_to1, second, unsafe_to2)) = fast_path_glyphs(c) else {
        return rules.any(|r| rule_apply(c, &r, m));
    };
    let Some(first_cp) = first else {
        let mut unsafe_to_concat = false;
        let mut ret = false;
        for r in rules {
            if r.input.len().wrapping_add(1) <= 1 {
                if rule_apply(c, &r, m) {
                    ret = true;
                    break;
                }
            } else {
                unsafe_to_concat = true;
            }
        }
        if unsafe_to_concat {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, unsafe_to1);
        }
        return ret;
    };
    let first_val = m.input_val(c, first_cp);
    let second_val = second.map(|s_cp| m.input_val(c, s_cp));
    let mut unsafe_to: Option<usize> = None;
    let mut next = rules.next();
    while let Some(r) = next {
        let first_ok = r.input.is_empty() || r.input.get(0) == Some(first_val);
        if first_ok {
            let second_ok = match second_val {
                None => true,
                Some(s_val) => r.input.len() < 2 || r.input.get(1) == Some(s_val),
            };
            if second_ok {
                if rule_apply(c, &r, m) {
                    if let Some(u) = unsafe_to {
                        let idx = c.buffer.idx;
                        c.buffer.unsafe_to_concat(idx, u);
                    }
                    return true;
                }
            } else {
                unsafe_to = Some(unsafe_to2);
            }
            next = rules.next();
        } else {
            if unsafe_to.is_none() {
                unsafe_to = Some(unsafe_to1);
            }
            let v0 = r.input.get(0);
            next = loop {
                match rules.next() {
                    Some(r2) if !r2.input.is_empty() && r2.input.get(0) == v0 => {}
                    other => break other,
                }
            };
        }
    }
    if let Some(u) = unsafe_to {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, u);
    }
    false
}

/// `ContextFormat1`..`ContextFormat5` and the coverage formats 3 and 6.
pub(crate) fn apply_context_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &SequenceContext<'a>,
    digest_second: Digest,
    context_id: Option<ContextSubtableId>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_context_with::<TRACK_UNSAFE, false>(c, s, digest_second, context_id, win)
}

/// Applies `SequenceContext` on the cold path when the current glyph is
/// already known to be covered by the subtable's primary coverage.
pub(crate) fn apply_context_cold_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &SequenceContext<'a>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_context_with::<TRACK_UNSAFE, true>(c, s, Digest::full(), None, win)
}

#[inline(always)]
fn apply_context_with<'p, 'a, const TRACK_UNSAFE: bool, const FIRST_COVERED: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &SequenceContext<'a>,
    digest_second: Digest,
    context_id: Option<ContextSubtableId>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let glyph = GlyphId(
        c.buffer
            .soa
            .codepoints
            .get(c.buffer.idx)
            .copied()
            .unwrap_or(0),
    );
    match s {
        SequenceContext::Glyphs {
            coverage,
            rule_sets,
        } => {
            let Some(index) = coverage.get(glyph) else {
                return false;
            };
            let _ = digest_second;
            rule_set_apply(
                c,
                rule_sets,
                usize::try_from(index).unwrap_or(usize::MAX),
                RuleMatch::Glyphs,
            )
        }
        SequenceContext::Classes {
            coverage,
            class_def,
            rule_sets,
        } => {
            if !FIRST_COVERED && coverage.get(glyph).is_none() {
                return false;
            }
            let _ = digest_second;
            let cd_idx = c
                .buffer
                .lazy_cache
                .as_deref_mut()
                .and_then(|lc| lc.ensure_class_def(class_def));
            let class = c.chain_class_with_idx(cd_idx, *class_def, glyph);
            let m = RuleMatch::Classes {
                backtrack: *class_def,
                input: *class_def,
                lookahead: *class_def,
                bt_cd_idx: cd_idx,
                in_cd_idx: cd_idx,
                la_cd_idx: cd_idx,
            };
            rule_set_apply(
                c,
                rule_sets,
                usize::try_from(class).unwrap_or(usize::MAX),
                m,
            )
        }
        SequenceContext::Coverages { coverages, lookups } => {
            let cc = &c.plan.layout.context_coverages;
            let (count, input) = if let Some(slots) = context_id.and_then(|id| cc.sequence(id)) {
                let Some(&first) = slots.first() else {
                    return false;
                };
                if !cc.covers(first, glyph) {
                    return false;
                }
                (
                    slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: slots.get(1..).unwrap_or(&[]),
                    },
                )
            } else if let (Some(id), Some(lc)) = (context_id, c.buffer.lazy_cache.as_deref())
                && let Some(slots) = lc.context_sequence(id)
            {
                let Some(&first) = slots.first() else {
                    return false;
                };
                if !lc.context_covers(
                    first,
                    glyph,
                    c.plan.layout.gsub.raw_bytes,
                    c.plan.layout.gpos.raw_bytes,
                ) {
                    return false;
                }
                (
                    slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_SEQUENCE,
                        offset: 1,
                    },
                )
            } else {
                if !FIRST_COVERED {
                    let first = coverages.get(0).ok().flatten();
                    if first.and_then(|f| f.get(glyph)).is_none() {
                        return false;
                    }
                }
                (coverages.len(), MatchFn::Coverage(*coverages, 1))
            };
            if !TRACK_UNSAFE
                && count >= 2
                && !digest_second.is_full()
                && !digest_second.may_intersect(&c.buffer.digest)
            {
                return false;
            }
            context_apply_lookup_win::<TRACK_UNSAFE>(c, count, input, *lookups, win)
        }
    }
}

/// `chain_context_apply_lookup_win`.
fn chain_context_apply_lookup_win<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    backtrack: (usize, MatchFn<'p>),
    input: (usize, MatchFn<'p>),
    lookahead: (usize, MatchFn<'p>),
    records: LookupRecords<'_>,
    mut win: Option<&mut NeighborWindow>,
) -> bool {
    if input.0 > MAX_CONTEXT_LENGTH {
        return false;
    }
    let idx = c.buffer.idx;
    if !TRACK_UNSAFE
        && (backtrack.0 > c.buffer.backtrack_len()
            || idx
                .saturating_add(input.0.max(1))
                .saturating_add(lookahead.0)
                > c.buffer.len)
    {
        return false;
    }
    if !TRACK_UNSAFE && input.0 <= 1 && lookahead.0 == 0 {
        let Ok(start_index) = match_backtrack_win::<false>(c, backtrack.0, backtrack.1, win) else {
            return false;
        };
        let match_end = idx.wrapping_add(1);
        c.buffer
            .unsafe_to_break_from_outbuffer(start_index, match_end);
        let mut positions = [idx];
        apply_lookup_from_slice(
            c,
            input.0,
            LookupSource::Slice(records),
            match_end,
            &mut positions,
        );
        return true;
    }
    let mut end_index = idx;
    if input.0 <= 1 {
        let match_end = idx.wrapping_add(1);
        if !TRACK_UNSAFE && lookahead.0 > 0 && match_end.saturating_add(lookahead.0) > c.buffer.len
        {
            return false;
        }
        let matched = match match_lookahead_win::<TRACK_UNSAFE>(
            c,
            lookahead.0,
            lookahead.1,
            match_end,
            win.as_deref_mut(),
            Some(0),
        ) {
            Ok(e) => {
                end_index = e;
                true
            }
            Err(e) => {
                end_index = e;
                false
            }
        };
        if !matched {
            c.buffer.unsafe_to_concat(idx, end_index);
            return false;
        }
        let start_index =
            match match_backtrack_win::<TRACK_UNSAFE>(c, backtrack.0, backtrack.1, win) {
                Ok(s) => s,
                Err(s) => {
                    c.buffer.unsafe_to_concat_from_outbuffer(s, end_index);
                    return false;
                }
            };
        c.buffer
            .unsafe_to_break_from_outbuffer(start_index, end_index);
        let mut positions = [idx];
        apply_lookup_from_slice(
            c,
            input.0,
            LookupSource::Slice(records),
            match_end,
            &mut positions,
        );
        return true;
    }
    let mut positions = MatchPositions::new();
    let matched = match match_input_win::<TRACK_UNSAFE>(
        c,
        input.0,
        input.1,
        &mut positions,
        win.as_deref_mut(),
    ) {
        Ok((match_end, _, fore_cursor)) => {
            if !TRACK_UNSAFE
                && lookahead.0 > 0
                && match_end.saturating_add(lookahead.0) > c.buffer.len
            {
                None
            } else {
                match match_lookahead_win::<TRACK_UNSAFE>(
                    c,
                    lookahead.0,
                    lookahead.1,
                    match_end,
                    win.as_deref_mut(),
                    fore_cursor,
                ) {
                    Ok(e) => {
                        end_index = e;
                        Some(match_end)
                    }
                    Err(e) => {
                        end_index = e;
                        None
                    }
                }
            }
        }
        Err(_) => None,
    };
    let Some(match_end) = matched else {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, end_index);
        return false;
    };
    let start_index = match match_backtrack_win::<TRACK_UNSAFE>(c, backtrack.0, backtrack.1, win) {
        Ok(s) => s,
        Err(s) => {
            c.buffer.unsafe_to_concat_from_outbuffer(s, end_index);
            return false;
        }
    };
    c.buffer
        .unsafe_to_break_from_outbuffer(start_index, end_index);
    apply_lookup(c, input.0, records, match_end, &mut positions);
    true
}

/// `ChainRule::apply`.
fn chain_rule_apply<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    r: &ChainRule<'a>,
    m: RuleMatch<'a>,
) -> bool {
    chain_rule_apply_win::<true>(c, r, m, None)
}

fn chain_rule_apply_win<'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    r: &ChainRule<'a>,
    m: RuleMatch<'a>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    chain_context_apply_lookup_win::<TRACK_UNSAFE>(
        c,
        (r.backtrack.len(), m.backtrack(r.backtrack).for_chain()),
        (r.input.len().wrapping_add(1), m.input(r.input).for_chain()),
        (r.lookahead.len(), m.lookahead(r.lookahead).for_chain()),
        r.lookups,
        win,
    )
}

const TRIE_INLINE_CAP: usize = 8;

struct TrieSearchMemo<'a, const CAP: usize> {
    m: RuleMatch<'a>,
    bt_cd_idx: Option<u16>,
    in_cd_idx: Option<u16>,
    la_cd_idx: Option<u16>,
    in_pos: [usize; CAP],
    in_pos_len: usize,
    in_sym: [u16; CAP],
    in_sym_ready: u64,
    ligbase_checked: bool,
    ligbase_may_skip: bool,
    first_lig_id: u8,
    first_lig_comp: u8,
    la_memo_pos: [usize; CAP],
    la_memo_sym: [u16; CAP],
    la_memo_len: usize,
    bt_pos: [usize; CAP],
    bt_sym: [u16; CAP],
    bt_pos_len: usize,
    bt_exhausted: bool,
    overflow: bool,
    matched_rule: u32,
    matched_in_count: usize,
    matched_end: usize,
    matched_bt_start: usize,
}

impl<'a, const CAP: usize> TrieSearchMemo<'a, CAP> {
    fn new(c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>, m: RuleMatch<'a>) -> Self {
        let idx = c.buffer.idx;
        let (bt_cd_idx, in_cd_idx, la_cd_idx) = match m {
            RuleMatch::Glyphs => (None, None, None),
            RuleMatch::Classes {
                backtrack,
                input,
                lookahead,
                bt_cd_idx,
                in_cd_idx,
                la_cd_idx,
            } => {
                if bt_cd_idx.is_some() || in_cd_idx.is_some() || la_cd_idx.is_some() {
                    (bt_cd_idx, in_cd_idx, la_cd_idx)
                } else {
                    c.buffer
                        .lazy_cache
                        .as_deref_mut()
                        .map_or((None, None, None), |lc| {
                            (
                                lc.ensure_class_def(&backtrack),
                                lc.ensure_class_def(&input),
                                lc.ensure_class_def(&lookahead),
                            )
                        })
                }
            }
        };
        let mut in_pos = [0usize; CAP];
        if let Some(first) = in_pos.first_mut() {
            *first = idx;
        }
        Self {
            m,
            bt_cd_idx,
            in_cd_idx,
            la_cd_idx,
            in_pos,
            in_pos_len: 1,
            in_sym: [0; CAP],
            in_sym_ready: 0,
            ligbase_checked: false,
            ligbase_may_skip: false,
            first_lig_id: c.buffer.soa.lig_id_at(idx),
            first_lig_comp: c.buffer.soa.lig_comp_at(idx),
            la_memo_pos: [0; CAP],
            la_memo_sym: [0; CAP],
            la_memo_len: 0,
            bt_pos: [0; CAP],
            bt_sym: [0; CAP],
            bt_pos_len: 0,
            bt_exhausted: false,
            overflow: false,
            matched_rule: u32::MAX,
            matched_in_count: 1,
            matched_end: idx.wrapping_add(1),
            matched_bt_start: c.buffer.backtrack_len(),
        }
    }

    fn ensure_input_sym(
        &mut self,
        c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
        step: usize, // 0 => 2nd input glyph (in_pos[1])
    ) -> Option<u16> {
        let target_idx = step.wrapping_add(1);
        if target_idx >= CAP {
            if CAP < MAX_CONTEXT_LENGTH {
                self.overflow = true;
            }
            return None;
        }
        let bit = 1u64 << step;
        if self.in_sym_ready & bit != 0 {
            let pos = self.in_pos.get(target_idx).copied().unwrap_or(usize::MAX);
            return (pos != usize::MAX).then(|| self.in_sym.get(step).copied().unwrap_or(0));
        }
        self.in_sym_ready |= bit;
        let set_invalid = |memo: &mut Self| {
            if let Some(slot) = memo.in_pos.get_mut(target_idx) {
                *slot = usize::MAX;
            }
        };
        if self.in_pos_len <= step {
            set_invalid(self);
            return None;
        }
        let prev = self.in_pos.get(step).copied().unwrap_or(usize::MAX);
        if prev == usize::MAX {
            set_invalid(self);
            return None;
        }
        c.iter_reset(Which::Input, prev);
        c.iter(Which::Input).set_match(Some(MatchFn::Always));
        if c.iter_next(Which::Input).is_err() {
            set_invalid(self);
            return None;
        }
        let at = c.iter_input.idx;
        let this_lig_id = c.buffer.soa.lig_id_at(at);
        let this_lig_comp = c.buffer.soa.lig_comp_at(at);
        if self.first_lig_id != 0 && self.first_lig_comp != 0 {
            if self.first_lig_id != this_lig_id || self.first_lig_comp != this_lig_comp {
                if !self.ligbase_checked {
                    self.ligbase_checked = true;
                    let mut found = false;
                    let mut j = c.buffer.backtrack_len();
                    while j > 0
                        && c.buffer.out_soa().lig_id_at(j.wrapping_sub(1)) == self.first_lig_id
                    {
                        if c.buffer.out_soa().lig_comp_at(j.wrapping_sub(1)) == 0 {
                            j = j.wrapping_sub(1);
                            found = true;
                            break;
                        }
                        j = j.wrapping_sub(1);
                    }
                    self.ligbase_may_skip =
                        found && c.may_skip_out_at(Which::Input, j) == Skip::Yes;
                }
                if !self.ligbase_may_skip {
                    set_invalid(self);
                    return None;
                }
            }
        } else if this_lig_id != 0 && this_lig_comp != 0 && this_lig_id != self.first_lig_id {
            set_invalid(self);
            return None;
        }
        if let Some(slot) = self.in_pos.get_mut(target_idx) {
            *slot = at;
        }
        if self.in_pos_len <= target_idx {
            self.in_pos_len = target_idx.wrapping_add(1);
        }
        let cp = c.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
        let val = match self.m {
            RuleMatch::Glyphs => cp,
            RuleMatch::Classes { input, .. } => {
                c.chain_class_with_idx(self.in_cd_idx, input, GlyphId(cp))
            }
        };
        let Ok(sym) = u16::try_from(val) else {
            set_invalid(self);
            return None;
        };
        if let Some(slot) = self.in_sym.get_mut(step) {
            *slot = sym;
        }
        Some(sym)
    }

    fn next_lookahead_sym(
        &mut self,
        c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
        after_pos: usize,
    ) -> Option<(u16, usize)> {
        c.iter_reset(Which::Context, after_pos);
        c.iter_context.set_match(Some(MatchFn::Always));
        if c.iter_next(Which::Context).is_err() {
            return None;
        }
        let at = c.iter_context.idx;
        let cp = c.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
        let val = match self.m {
            RuleMatch::Glyphs => cp,
            RuleMatch::Classes { lookahead, .. } => {
                if let Some(pos) = self
                    .la_memo_pos
                    .get(..self.la_memo_len)
                    .and_then(|s| s.iter().position(|&p| p == at))
                {
                    u32::from(self.la_memo_sym.get(pos).copied().unwrap_or(0))
                } else {
                    let cls = c.chain_class_with_idx(self.la_cd_idx, lookahead, GlyphId(cp));
                    if self.la_memo_len >= CAP {
                        if CAP < MAX_CONTEXT_LENGTH {
                            self.overflow = true;
                            return None;
                        }
                    } else if let Ok(cls16) = u16::try_from(cls) {
                        if let Some(slot) = self.la_memo_pos.get_mut(self.la_memo_len) {
                            *slot = at;
                        }
                        if let Some(slot) = self.la_memo_sym.get_mut(self.la_memo_len) {
                            *slot = cls16;
                        }
                        self.la_memo_len = self.la_memo_len.wrapping_add(1);
                    }
                    cls
                }
            }
        };
        u16::try_from(val).ok().map(|sym| (sym, at))
    }

    fn check_backtrack(
        &mut self,
        c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
        expected: &[u16],
    ) -> Option<usize> {
        let count = expected.len();
        if count == 0 {
            return Some(c.buffer.backtrack_len());
        }
        if count > CAP {
            if CAP < MAX_CONTEXT_LENGTH {
                self.overflow = true;
            }
            return None;
        }
        while self.bt_pos_len < count && !self.bt_exhausted {
            let start = if self.bt_pos_len == 0 {
                c.buffer.backtrack_len()
            } else {
                self.bt_pos
                    .get(self.bt_pos_len.wrapping_sub(1))
                    .copied()
                    .unwrap_or(0)
            };
            c.iter_reset_back(Which::Context, start);
            c.iter_context.set_match(Some(MatchFn::Always));
            if c.iter_prev(Which::Context).is_err() {
                self.bt_exhausted = true;
                return None;
            }
            let at = c.iter_context.idx;
            let cp = {
                let out_soa = if c.buffer.have_separate_output {
                    &c.buffer.out_soa
                } else {
                    &c.buffer.soa
                };
                out_soa.codepoints.get(at).copied().unwrap_or(0)
            };
            let val = match self.m {
                RuleMatch::Glyphs => cp,
                RuleMatch::Classes { backtrack, .. } => {
                    c.chain_class_with_idx(self.bt_cd_idx, backtrack, GlyphId(cp))
                }
            };
            let sym = u16::try_from(val).unwrap_or(u16::MAX);
            if let Some(slot) = self.bt_pos.get_mut(self.bt_pos_len) {
                *slot = at;
            }
            if let Some(slot) = self.bt_sym.get_mut(self.bt_pos_len) {
                *slot = sym;
            }
            self.bt_pos_len = self.bt_pos_len.wrapping_add(1);
        }
        if self.bt_pos_len < count {
            return None;
        }
        for (i, &want) in expected.iter().enumerate() {
            if self.bt_sym.get(i).copied() != Some(want) {
                return None;
            }
        }
        self.bt_pos.get(count.wrapping_sub(1)).copied()
    }
}

fn trie_search_with_plan<'a, const CAP: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    view: CompiledSetView<'_>,
    memo: &mut TrieSearchMemo<'a, CAP>,
    node_idx: u32,
    in_step: usize,
    la_step: usize,
    la_cursor: usize,
) -> bool {
    let Some(node) = view.node(node_idx) else {
        return false;
    };
    let terms = view.node_terminals(node);
    let edge_words = view.node_edge_words(node);
    let edges = edge_words.as_chunks::<3>().0;
    let has_in = la_step == 0 && edges.iter().any(|e| (e[0] >> 16) == 0);
    let has_la = edges.iter().any(|e| (e[0] >> 16) != 0);

    let mut in_edge = if has_in {
        let sym = memo.ensure_input_sym(c, in_step);
        if memo.overflow {
            return false;
        }
        sym.and_then(|sym| CompiledSetView::find_trie_edge(edge_words, false, sym))
    } else {
        None
    };
    let (mut la_edge, next_la_pos) = if has_la {
        let after = if la_step == 0 {
            memo.in_pos.get(in_step).copied().unwrap_or(0)
        } else {
            la_cursor
        };
        let next = memo.next_lookahead_sym(c, after);
        if memo.overflow {
            return false;
        }
        match next {
            Some((sym, pos)) => (CompiledSetView::find_trie_edge(edge_words, true, sym), pos),
            None => (None, 0),
        }
    } else {
        (None, 0)
    };

    let mut t_idx = 0usize;
    loop {
        let t_rule = terms.get(t_idx).copied().unwrap_or(u32::MAX);
        let in_min = in_edge.map_or(u32::MAX, |e| e.1);
        let la_min = la_edge.map_or(u32::MAX, |e| e.1);
        let best = t_rule.min(in_min).min(la_min);
        if best == u32::MAX {
            return false;
        }
        if best == t_rule {
            t_idx = t_idx.wrapping_add(1);
            if let Some(rule) = view.rules.get(t_rule as usize) {
                let bt = view.slice_u16(rule.backtrack_start, rule.backtrack_len);
                let bt_res = memo.check_backtrack(c, bt);
                if memo.overflow {
                    return false;
                }
                if let Some(bt_start) = bt_res {
                    memo.matched_rule = t_rule;
                    memo.matched_in_count = in_step.wrapping_add(1);
                    memo.matched_end = if la_step == 0 {
                        memo.in_pos
                            .get(in_step)
                            .copied()
                            .unwrap_or(0)
                            .wrapping_add(1)
                    } else {
                        la_cursor.wrapping_add(1)
                    };
                    memo.matched_bt_start = bt_start;
                    return true;
                }
            }
        } else if best == in_min {
            let Some((child, _)) = in_edge.take() else {
                continue;
            };
            if trie_search_with_plan(c, view, memo, child, in_step.wrapping_add(1), 0, 0) {
                return true;
            }
            if memo.overflow {
                return false;
            }
        } else {
            let Some((child, _)) = la_edge.take() else {
                continue;
            };
            if trie_search_with_plan(
                c,
                view,
                memo,
                child,
                in_step,
                la_step.wrapping_add(1),
                next_la_pos,
            ) {
                return true;
            }
            if memo.overflow {
                return false;
            }
        }
    }
}

fn trie_search_with_lazy<'a, const CAP: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    set_idx: usize,
    memo: &mut TrieSearchMemo<'a, CAP>,
    node_idx: u32,
    in_step: usize,
    la_step: usize,
    la_cursor: usize,
) -> bool {
    let (node, term_len, has_in, has_la) = {
        let Some(lc) = c.buffer.lazy_cache.as_deref() else {
            return false;
        };
        let Some(view) = lc.chain_rules.view_at(set_idx) else {
            return false;
        };
        let Some(node) = view.node(node_idx) else {
            return false;
        };
        let edges = view.node_edge_words(node).as_chunks::<3>().0;
        (
            node,
            node.term_len as usize,
            la_step == 0 && edges.iter().any(|e| (e[0] >> 16) == 0),
            edges.iter().any(|e| (e[0] >> 16) != 0),
        )
    };

    let mut in_edge = if has_in {
        let sym = memo.ensure_input_sym(c, in_step);
        if memo.overflow {
            return false;
        }
        sym.and_then(|sym| {
            let lc = c.buffer.lazy_cache.as_deref()?;
            let view = lc.chain_rules.view_at(set_idx)?;
            CompiledSetView::find_trie_edge(view.node_edge_words(node), false, sym)
        })
    } else {
        None
    };

    let (mut la_edge, next_la_pos) = if has_la {
        let after = if la_step == 0 {
            memo.in_pos.get(in_step).copied().unwrap_or(0)
        } else {
            la_cursor
        };
        let next = memo.next_lookahead_sym(c, after);
        if memo.overflow {
            return false;
        }
        match next {
            Some((sym, pos)) => {
                let edge = c.buffer.lazy_cache.as_deref().and_then(|lc| {
                    let view = lc.chain_rules.view_at(set_idx)?;
                    CompiledSetView::find_trie_edge(view.node_edge_words(node), true, sym)
                });
                (edge, pos)
            }
            None => (None, 0),
        }
    } else {
        (None, 0)
    };

    let mut t_idx = 0usize;
    loop {
        let t_rule = if t_idx < term_len {
            c.buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.chain_rules.view_at(set_idx))
                .and_then(|v| v.node_terminals(node).get(t_idx).copied())
                .unwrap_or(u32::MAX)
        } else {
            u32::MAX
        };
        let in_min = in_edge.map_or(u32::MAX, |e| e.1);
        let la_min = la_edge.map_or(u32::MAX, |e| e.1);
        let best = t_rule.min(in_min).min(la_min);
        if best == u32::MAX {
            return false;
        }
        if best == t_rule {
            t_idx = t_idx.wrapping_add(1);
            let bt_len_only = c
                .buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.chain_rules.view_at(set_idx))
                .and_then(|v| v.rules.get(t_rule as usize))
                .map(|r| usize::from(r.backtrack_len));
            let Some(raw_bt_len) = bt_len_only else {
                continue;
            };
            let bt_start_opt = if raw_bt_len == 0 {
                Some(c.buffer.backtrack_len())
            } else if raw_bt_len <= 8 {
                let mut bt_buf = [0u16; 8];
                let ok = {
                    let Some(lc) = c.buffer.lazy_cache.as_deref() else {
                        continue;
                    };
                    let Some(view) = lc.chain_rules.view_at(set_idx) else {
                        continue;
                    };
                    let Some(rule) = view.rules.get(t_rule as usize) else {
                        continue;
                    };
                    let bt = view.slice_u16(rule.backtrack_start, rule.backtrack_len);
                    bt.len() == raw_bt_len
                        && bt_buf.get_mut(..bt.len()).is_some_and(|dst| {
                            dst.copy_from_slice(bt);
                            true
                        })
                };
                if !ok {
                    continue;
                }
                memo.check_backtrack(c, bt_buf.get(..raw_bt_len).unwrap_or_default())
            } else if CAP < MAX_CONTEXT_LENGTH {
                memo.overflow = true;
                return false;
            } else if raw_bt_len <= MAX_CONTEXT_LENGTH {
                check_trie_lazy_long_bt(c, memo, set_idx, t_rule as usize, raw_bt_len)
            } else {
                None
            };
            if memo.overflow {
                return false;
            }
            if let Some(bt_start) = bt_start_opt {
                memo.matched_rule = t_rule;
                memo.matched_in_count = in_step.wrapping_add(1);
                memo.matched_end = if la_step == 0 {
                    memo.in_pos
                        .get(in_step)
                        .copied()
                        .unwrap_or(0)
                        .wrapping_add(1)
                } else {
                    la_cursor.wrapping_add(1)
                };
                memo.matched_bt_start = bt_start;
                return true;
            }
        } else if best == in_min {
            let Some((child, _)) = in_edge.take() else {
                continue;
            };
            if trie_search_with_lazy(c, set_idx, memo, child, in_step.wrapping_add(1), 0, 0) {
                return true;
            }
            if memo.overflow {
                return false;
            }
        } else {
            let Some((child, _)) = la_edge.take() else {
                continue;
            };
            if trie_search_with_lazy(
                c,
                set_idx,
                memo,
                child,
                in_step,
                la_step.wrapping_add(1),
                next_la_pos,
            ) {
                return true;
            }
            if memo.overflow {
                return false;
            }
        }
    }
}

#[inline]
fn ruleset_digest_matches(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    m: RuleMatch<'_>,
    first_cp: u32,
    digest_in: u64,
    digest_la: u64,
) -> bool {
    match m {
        RuleMatch::Glyphs => {
            let bit = 1u64 << (first_cp & 63);
            ((digest_in | digest_la) & bit) != 0
        }
        RuleMatch::Classes {
            input,
            lookahead,
            in_cd_idx,
            la_cd_idx,
            ..
        } => {
            if digest_in != 0 {
                let cls = c.chain_class_with_idx(in_cd_idx, input, GlyphId(first_cp));
                if (digest_in & (1u64 << (cls & 63))) != 0 {
                    return true;
                }
            }
            if digest_la != 0 {
                let cls = c.chain_class_with_idx(la_cd_idx, lookahead, GlyphId(first_cp));
                if (digest_la & (1u64 << (cls & 63))) != 0 {
                    return true;
                }
            }
            false
        }
    }
}

#[cold]
#[inline(never)]
fn try_chain_trie_plan_large<'p, 'a>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    view: CompiledSetView<'p>,
    m: RuleMatch<'a>,
    root: u32,
) -> bool {
    let mut memo = TrieSearchMemo::<MAX_CONTEXT_LENGTH>::new(c, m);
    if !trie_search_with_plan(c, view, &mut memo, root, 0, 0, 0) {
        return false;
    }
    let in_end = memo
        .in_pos
        .get(memo.matched_in_count.wrapping_sub(1))
        .copied()
        .unwrap_or(0)
        .wrapping_add(1);
    c.buffer
        .unsafe_to_break_from_outbuffer(memo.matched_bt_start, memo.matched_end);
    let recs = view
        .rules
        .get(memo.matched_rule as usize)
        .map_or(&[][..], |r| view.rule_lookups_words(r));
    apply_lookup_from_slice(
        c,
        memo.matched_in_count,
        LookupSource::CompiledPlan(recs),
        in_end,
        &mut memo.in_pos,
    );
    true
}

#[inline(never)]
fn try_chain_trie_plan_apply<'p, 'a>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    view: CompiledSetView<'p>,
    m: RuleMatch<'a>,
    first_cp: u32,
    root: u32,
) -> bool {
    if !ruleset_digest_matches(
        c,
        m,
        first_cp,
        view.set.ruleset_digest_in,
        view.set.ruleset_digest_la,
    ) {
        return false;
    }
    let mut memo = TrieSearchMemo::<TRIE_INLINE_CAP>::new(c, m);
    if !trie_search_with_plan(c, view, &mut memo, root, 0, 0, 0) {
        if memo.overflow {
            return try_chain_trie_plan_large(c, view, m, root);
        }
        return false;
    }
    let in_end = memo
        .in_pos
        .get(memo.matched_in_count.wrapping_sub(1))
        .copied()
        .unwrap_or(0)
        .wrapping_add(1);
    c.buffer
        .unsafe_to_break_from_outbuffer(memo.matched_bt_start, memo.matched_end);
    let recs = view
        .rules
        .get(memo.matched_rule as usize)
        .map_or(&[][..], |r| view.rule_lookups_words(r));
    apply_lookup_from_slice(
        c,
        memo.matched_in_count,
        LookupSource::CompiledPlan(recs),
        in_end,
        &mut memo.in_pos,
    );
    true
}

#[cold]
#[inline(never)]
fn try_chain_trie_lazy_large<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    set_idx: usize,
    m: RuleMatch<'a>,
    root: u32,
) -> bool {
    let mut memo = TrieSearchMemo::<MAX_CONTEXT_LENGTH>::new(c, m);
    if !trie_search_with_lazy(c, set_idx, &mut memo, root, 0, 0, 0) {
        return false;
    }
    let in_end = memo
        .in_pos
        .get(memo.matched_in_count.wrapping_sub(1))
        .copied()
        .unwrap_or(0)
        .wrapping_add(1);
    let rec_len = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.chain_rules.view_at(set_idx))
        .and_then(|v| v.rules.get(memo.matched_rule as usize))
        .map_or(0, |r| usize::from(r.lookups_len));
    c.buffer
        .unsafe_to_break_from_outbuffer(memo.matched_bt_start, memo.matched_end);
    apply_lookup_from_slice(
        c,
        memo.matched_in_count,
        LookupSource::CompiledLazy {
            set_idx,
            rule_idx: memo.matched_rule as usize,
            len: rec_len,
        },
        in_end,
        &mut memo.in_pos,
    );
    true
}

#[inline(never)]
fn try_chain_trie_lazy_apply<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    set_idx: usize,
    m: RuleMatch<'a>,
    first_cp: u32,
    root: u32,
    digest_in: u64,
    digest_la: u64,
) -> bool {
    if !ruleset_digest_matches(c, m, first_cp, digest_in, digest_la) {
        return false;
    }
    let mut memo = TrieSearchMemo::<TRIE_INLINE_CAP>::new(c, m);
    if !trie_search_with_lazy(c, set_idx, &mut memo, root, 0, 0, 0) {
        if memo.overflow {
            return try_chain_trie_lazy_large(c, set_idx, m, root);
        }
        return false;
    }
    let in_end = memo
        .in_pos
        .get(memo.matched_in_count.wrapping_sub(1))
        .copied()
        .unwrap_or(0)
        .wrapping_add(1);
    let rec_len = c
        .buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.chain_rules.view_at(set_idx))
        .and_then(|v| v.rules.get(memo.matched_rule as usize))
        .map_or(0, |r| usize::from(r.lookups_len));
    c.buffer
        .unsafe_to_break_from_outbuffer(memo.matched_bt_start, memo.matched_end);
    apply_lookup_from_slice(
        c,
        memo.matched_in_count,
        LookupSource::CompiledLazy {
            set_idx,
            rule_idx: memo.matched_rule as usize,
            len: rec_len,
        },
        in_end,
        &mut memo.in_pos,
    );
    true
}

/// `ChainRuleSet::apply`, using `ChainRuleTrie`, `ruleset_digest`, and `PosClassMemo` (ADR 0256).
#[cfg_attr(debug_assertions, inline(never))]
fn chain_rule_set_apply<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    sets: &ChainRuleSets<'a>,
    index: usize,
    m: RuleMatch<'a>,
) -> bool {
    let plan = c.plan;
    let subtable = c.subtable_index;
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;

    // 1. Plan-prepared chain rules (eager `with_prepared_chain_rules()`).
    if let (Some(subtable), Some(prepared)) = (subtable, plan.chain_rules.as_ref())
        && let Some(view) = prepared.get_compiled(c.table, c.lookup_index, subtable, index)
    {
        if !TRACK_UNSAFE
            && !has_di
            && let Some(root) = view.set.root_node
            && let Some((first, _, _, _)) = fast_path_glyphs(c)
        {
            if let Some(first_cp) = first {
                return try_chain_trie_plan_apply(c, view, m, first_cp, root);
            }
            return apply_compiled_chain_rules_plan::<TRACK_UNSAFE>(c, view, m);
        }
        return apply_compiled_chain_rules_plan::<TRACK_UNSAFE>(c, view, m);
    }

    // 2. Buffer-owned LazyLayoutCache `ChainRuleTrie` compilation for sets > 4 rules.
    if let Some(subtable) = subtable
        && c.buffer
            .lazy_cache
            .as_deref()
            .is_some_and(|lc| lc.warm || c.buffer.len >= WARM_RUN)
        && let Some(res) =
            try_chain_lazy_set::<TRACK_UNSAFE, false>(c, sets, index, subtable, m, has_di)
    {
        return res;
    }

    // 3. Direct iterator path (budget overflow or rule slices exceeding `MAX_CONTEXT_LENGTH`).
    let Ok(Some(set)) = sets.get(index) else {
        return false;
    };
    let rules = (0..set.len()).filter_map(|i| set.get(i).ok().flatten());
    apply_chain_rules(c, rules, set.len(), m)
}

#[cfg_attr(debug_assertions, inline(never))]
fn try_chain_lazy_set<'a, const TRACK_UNSAFE: bool, const TRIE_ONLY: bool>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    sets: &ChainRuleSets<'a>,
    index: usize,
    subtable: usize,
    m: RuleMatch<'a>,
    has_di: bool,
) -> Option<bool> {
    let sub_cache_idx = c.buffer.lazy_cache.as_deref().and_then(|lc| {
        let e = if c.table == GSUB {
            lc.gsub.get(c.lookup_index)?.as_ref()?
        } else {
            lc.gpos.get(c.lookup_index)?.as_ref()?
        };
        usize::try_from(e.sub_start)
            .ok()
            .map(|s| s.wrapping_add(subtable))
    });
    let mut direct_slot: Option<usize> = None;
    let mut direct_hit: Option<u32> = None;
    if let Some(sc_idx) = sub_cache_idx
        && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
        && let Some(sc) = lc.subtables.get_mut(sc_idx)
    {
        if sc.chain_set_len == 0 {
            let n = sets.len();
            if n > 0 && n <= 8192 && lc.chain_set_indices.len().saturating_add(n) <= 65_536 {
                let off = lc.chain_set_indices.len();
                if let (Ok(off_u32), Ok(len_u32)) = (u32::try_from(off), u32::try_from(n)) {
                    lc.chain_set_indices.resize(off.saturating_add(n), 0);
                    sc.chain_set_off = off_u32;
                    sc.chain_set_len = len_u32;
                }
            }
        }
        if index < sc.chain_set_len as usize {
            let slot = (sc.chain_set_off as usize).wrapping_add(index);
            direct_slot = Some(slot);
            direct_hit = lc.chain_set_indices.get(slot).copied();
        }
    }

    const CHAIN_SET_EMPTY: u32 = u32::MAX.wrapping_sub(1);
    const CHAIN_SET_FALLBACK: u32 = u32::MAX;
    let set_idx_opt = match direct_hit {
        Some(CHAIN_SET_EMPTY) => return Some(false),
        Some(CHAIN_SET_FALLBACK) => return None,
        Some(v) if v > 0 => Some(usize::try_from(v.wrapping_sub(1)).ok()?),
        Some(_) => {
            if let Ok(Some(set)) = sets.get(index) {
                if set.is_empty() {
                    if let (Some(slot), Some(lc)) =
                        (direct_slot, c.buffer.lazy_cache.as_deref_mut())
                        && let Some(cell) = lc.chain_set_indices.get_mut(slot)
                    {
                        *cell = CHAIN_SET_EMPTY;
                    }
                    return Some(false);
                }
                let compiled = c.buffer.lazy_cache.as_deref_mut().and_then(|lc| {
                    let (rules, scratch) = (&mut lc.chain_rules, &mut lc.chain_scratch);
                    rules.compile_one_lazy(c.table, c.lookup_index, subtable, index, set, scratch)
                });
                if let (Some(slot), Some(lc)) = (direct_slot, c.buffer.lazy_cache.as_deref_mut())
                    && let Some(cell) = lc.chain_set_indices.get_mut(slot)
                {
                    *cell = compiled
                        .and_then(|si| u32::try_from(si.wrapping_add(1)).ok())
                        .unwrap_or(CHAIN_SET_FALLBACK);
                }
                compiled
            } else {
                if let (Some(slot), Some(lc)) = (direct_slot, c.buffer.lazy_cache.as_deref_mut())
                    && let Some(cell) = lc.chain_set_indices.get_mut(slot)
                {
                    *cell = CHAIN_SET_EMPTY;
                }
                return Some(false);
            }
        }
        None => {
            let key_tuple = (
                u8::try_from(c.table).unwrap_or(u8::MAX),
                u16::try_from(c.lookup_index).unwrap_or(u16::MAX),
                u32::try_from(subtable).unwrap_or(u32::MAX),
                u32::try_from(index).unwrap_or(u32::MAX),
            );
            let already_cached = c.buffer.lazy_cache.as_deref().and_then(|lc| {
                lc.chain_rules
                    .find_set_index_linear(c.table, c.lookup_index, subtable, index)
            });
            if let Some(si) = already_cached {
                Some(si)
            } else if !c
                .buffer
                .lazy_cache
                .as_deref()
                .is_some_and(|lc| lc.chain_failed.binary_search(&key_tuple).is_ok())
            {
                if let Ok(Some(set)) = sets.get(index) {
                    if !set.is_empty() {
                        let compiled = c.buffer.lazy_cache.as_deref_mut().and_then(|lc| {
                            let (rules, scratch) = (&mut lc.chain_rules, &mut lc.chain_scratch);
                            rules.compile_one_lazy(
                                c.table,
                                c.lookup_index,
                                subtable,
                                index,
                                set,
                                scratch,
                            )
                        });
                        if compiled.is_none()
                            && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
                            && let Err(pos) = lc.chain_failed.binary_search(&key_tuple)
                        {
                            lc.chain_failed.insert(pos, key_tuple);
                        }
                        compiled
                    } else {
                        None
                    }
                } else {
                    return Some(false);
                }
            } else {
                None
            }
        }
    };

    let si = set_idx_opt?;
    let (root_opt, d_in, d_la) = {
        let lc = c.buffer.lazy_cache.as_deref()?;
        let v = lc.chain_rules.view_at(si)?;
        (
            v.set.root_node,
            v.set.ruleset_digest_in,
            v.set.ruleset_digest_la,
        )
    };
    if !TRACK_UNSAFE
        && !has_di
        && let Some(root) = root_opt
        && let Some((first, _, _, _)) = fast_path_glyphs(c)
        && let Some(first_cp) = first
    {
        return Some(try_chain_trie_lazy_apply(
            c, si, m, first_cp, root, d_in, d_la,
        ));
    }
    if TRIE_ONLY {
        return None;
    }
    apply_compiled_chain_rules_lazy::<TRACK_UNSAFE>(c, si, m)
}

#[cold]
#[inline(never)]
fn check_trie_lazy_long_bt<'a, const CAP: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    memo: &mut TrieSearchMemo<'a, CAP>,
    set_idx: usize,
    rule_idx: usize,
    raw_bt_len: usize,
) -> Option<usize> {
    let mut bt_buf = [0u16; MAX_CONTEXT_LENGTH];
    {
        let lc = c.buffer.lazy_cache.as_deref()?;
        let view = lc.chain_rules.view_at(set_idx)?;
        let rule = view.rules.get(rule_idx)?;
        let bt = view.slice_u16(rule.backtrack_start, rule.backtrack_len);
        if bt.len() != raw_bt_len {
            return None;
        }
        bt_buf.get_mut(..bt.len())?.copy_from_slice(bt);
    }
    memo.check_backtrack(c, bt_buf.get(..raw_bt_len).unwrap_or_default())
}

fn apply_flat_rule_slices<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    bt: &[u16],
    inp: &[u16],
    la: &[u16],
    records: LookupSource<'_>,
    m: RuleMatch<'a>,
) -> bool {
    let count = inp.len().wrapping_add(1);
    if count > MAX_CONTEXT_LENGTH {
        return false;
    }
    let idx = c.buffer.idx;
    let mut end_index = idx;
    if count <= 1 {
        let match_end = idx.wrapping_add(1);
        let matched = match match_lookahead_u16(c, la, m, match_end) {
            Ok(e) => {
                end_index = e;
                true
            }
            Err(e) => {
                end_index = e;
                false
            }
        };
        if !matched {
            c.buffer.unsafe_to_concat(idx, end_index);
            return false;
        }
        let start_index = match match_backtrack_u16(c, bt, m) {
            Ok(s) => s,
            Err(s) => {
                c.buffer.unsafe_to_concat_from_outbuffer(s, end_index);
                return false;
            }
        };
        c.buffer
            .unsafe_to_break_from_outbuffer(start_index, end_index);
        let mut positions = [idx];
        apply_lookup_from_slice(c, count, records, match_end, &mut positions);
        return true;
    }
    let mut positions = MatchPositions::new();
    let matched = match match_input_u16(c, count, inp, m, &mut positions) {
        Ok((match_end, _)) => match match_lookahead_u16(c, la, m, match_end) {
            Ok(e) => {
                end_index = e;
                Some(match_end)
            }
            Err(e) => {
                end_index = e;
                None
            }
        },
        Err(_) => None,
    };
    let Some(match_end) = matched else {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, end_index);
        return false;
    };
    let start_index = match match_backtrack_u16(c, bt, m) {
        Ok(s) => s,
        Err(s) => {
            c.buffer.unsafe_to_concat_from_outbuffer(s, end_index);
            return false;
        }
    };
    c.buffer
        .unsafe_to_break_from_outbuffer(start_index, end_index);
    apply_lookup_from(c, count, records, match_end, &mut positions);
    true
}

fn apply_compiled_chain_rules_plan<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    view: CompiledSetView<'p>,
    m: RuleMatch<'a>,
) -> bool {
    let apply_flat =
        |c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>, r: &FlatChainRule| -> bool {
            let bt = view.slice_u16(r.backtrack_start, r.backtrack_len);
            let inp = view.slice_u16(r.input_start, r.input_len);
            let la = view.slice_u16(r.lookahead_start, r.lookahead_len);
            let recs = view.rule_lookups_words(r);
            apply_flat_rule_slices(c, bt, inp, la, LookupSource::CompiledPlan(recs), m)
        };

    if view.set.records <= 4 {
        return view.rules.iter().any(|r| apply_flat(c, r));
    }
    let Some((first, unsafe_to1, second, unsafe_to2)) = fast_path_glyphs(c) else {
        return view.rules.iter().any(|r| apply_flat(c, r));
    };
    let Some(first_cp) = first else {
        let mut unsafe_to_concat = false;
        let mut ret = false;
        for r in view.rules {
            if r.input_len == 0 && r.lookahead_len == 0 {
                if apply_flat(c, r) {
                    ret = true;
                    break;
                }
            } else {
                unsafe_to_concat = true;
            }
        }
        if unsafe_to_concat {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, unsafe_to1);
        }
        return ret;
    };
    let (first_in, first_la) = m.chain_classes(c, first_cp);
    if !((view.set.ruleset_digest_in != 0
        && (view.set.ruleset_digest_in & (1u64 << (first_in & 63))) != 0)
        || (view.set.ruleset_digest_la != 0
            && (view.set.ruleset_digest_la & (1u64 << (first_la & 63))) != 0))
    {
        if TRACK_UNSAFE {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, unsafe_to1);
        }
        return false;
    }
    let second_classes = second.map(|s_cp| m.chain_classes(c, s_cp));
    let mut unsafe_to: Option<usize> = None;
    let mut idx_r = 0usize;
    while let Some(r) = view.rules.get(idx_r) {
        let inp = view.slice_u16(r.input_start, r.input_len);
        let la = view.slice_u16(r.lookahead_start, r.lookahead_len);
        let len_p1 = inp.len().wrapping_add(1);
        let first_ok = if len_p1 > 1 {
            inp.first().is_some_and(|&v| first_in == u32::from(v))
        } else {
            la.first().is_none_or(|&v| first_la == u32::from(v))
        };
        if first_ok {
            let second_ok = match second_classes {
                None => true,
                Some((sec_in, sec_la)) => {
                    if len_p1 > 2 {
                        inp.get(1).is_some_and(|&v| sec_in == u32::from(v))
                    } else {
                        let k = 2usize.wrapping_sub(len_p1);
                        la.get(k).is_none_or(|&v| sec_la == u32::from(v))
                    }
                }
            };
            if second_ok {
                if apply_flat(c, r) {
                    if let Some(u) = unsafe_to {
                        let idx = c.buffer.idx;
                        c.buffer.unsafe_to_concat(idx, u);
                    }
                    return true;
                }
            } else {
                unsafe_to = Some(unsafe_to2);
            }
            idx_r = idx_r.wrapping_add(1);
        } else {
            if unsafe_to.is_none() {
                unsafe_to = Some(unsafe_to1);
            }
            if len_p1 > 1 {
                let v0 = inp.first().copied();
                idx_r = idx_r.wrapping_add(1);
                while let Some(r2) = view.rules.get(idx_r) {
                    let inp2 = view.slice_u16(r2.input_start, r2.input_len);
                    if !inp2.is_empty() && inp2.first().copied() == v0 {
                        idx_r = idx_r.wrapping_add(1);
                    } else {
                        break;
                    }
                }
            } else {
                idx_r = idx_r.wrapping_add(1);
            }
        }
    }
    if let Some(u) = unsafe_to {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, u);
    }
    false
}

#[cold]
#[inline(never)]
fn copy_and_apply_long<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    set_idx: usize,
    rule_idx: usize,
    m: RuleMatch<'a>,
) -> Option<bool> {
    let mut bt_buf = [0u16; MAX_CONTEXT_LENGTH];
    let mut inp_buf = [0u16; MAX_CONTEXT_LENGTH];
    let mut la_buf = [0u16; MAX_CONTEXT_LENGTH];
    let (bt_len, inp_len, la_len, lookups_len) = {
        let lc = c.buffer.lazy_cache.as_deref()?;
        let view = lc.chain_rules.view_at(set_idx)?;
        let r = view.rules.get(rule_idx)?;
        let bt = view.slice_u16(r.backtrack_start, r.backtrack_len);
        let inp = view.slice_u16(r.input_start, r.input_len);
        let la = view.slice_u16(r.lookahead_start, r.lookahead_len);
        if bt.len() > MAX_CONTEXT_LENGTH
            || inp.len() > MAX_CONTEXT_LENGTH
            || la.len() > MAX_CONTEXT_LENGTH
        {
            return None;
        }
        bt_buf.get_mut(..bt.len())?.copy_from_slice(bt);
        inp_buf.get_mut(..inp.len())?.copy_from_slice(inp);
        la_buf.get_mut(..la.len())?.copy_from_slice(la);
        (bt.len(), inp.len(), la.len(), usize::from(r.lookups_len))
    };
    let src = LookupSource::CompiledLazy {
        set_idx,
        rule_idx,
        len: lookups_len,
    };
    Some(apply_flat_rule_slices(
        c,
        bt_buf.get(..bt_len).unwrap_or_default(),
        inp_buf.get(..inp_len).unwrap_or_default(),
        la_buf.get(..la_len).unwrap_or_default(),
        src,
        m,
    ))
}

/// Executes a compiled rule set stored in `LazyLayoutCache`. Returns `None` only
/// if a rule exceeds stack slice limits and must fall back to the raw iterator.
fn apply_compiled_chain_rules_lazy<'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    set_idx: usize,
    m: RuleMatch<'a>,
) -> Option<bool> {
    let (records, rules_len, d_in, d_la) = {
        let lc = c.buffer.lazy_cache.as_deref()?;
        let v = lc.chain_rules.view_at(set_idx)?;
        (
            v.set.records,
            v.rules.len(),
            v.set.ruleset_digest_in,
            v.set.ruleset_digest_la,
        )
    };
    let copy_and_apply =
        |c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>, rule_idx: usize| -> Option<bool> {
            let mut bt_buf = [0u16; 8];
            let mut inp_buf = [0u16; 8];
            let mut la_buf = [0u16; 8];
            let (long, bt_len, inp_len, la_len, lookups_len) = {
                let lc = c.buffer.lazy_cache.as_deref()?;
                let view = lc.chain_rules.view_at(set_idx)?;
                let r = view.rules.get(rule_idx)?;
                let bt = view.slice_u16(r.backtrack_start, r.backtrack_len);
                let inp = view.slice_u16(r.input_start, r.input_len);
                let la = view.slice_u16(r.lookahead_start, r.lookahead_len);
                if bt.len() > 8 || inp.len() > 8 || la.len() > 8 {
                    (true, 0, 0, 0, 0)
                } else {
                    bt_buf.get_mut(..bt.len())?.copy_from_slice(bt);
                    inp_buf.get_mut(..inp.len())?.copy_from_slice(inp);
                    la_buf.get_mut(..la.len())?.copy_from_slice(la);
                    (
                        false,
                        bt.len(),
                        inp.len(),
                        la.len(),
                        usize::from(r.lookups_len),
                    )
                }
            };
            if long {
                return copy_and_apply_long(c, set_idx, rule_idx, m);
            }
            let src = LookupSource::CompiledLazy {
                set_idx,
                rule_idx,
                len: lookups_len,
            };
            Some(apply_flat_rule_slices(
                c,
                bt_buf.get(..bt_len).unwrap_or_default(),
                inp_buf.get(..inp_len).unwrap_or_default(),
                la_buf.get(..la_len).unwrap_or_default(),
                src,
                m,
            ))
        };

    if records <= 4 {
        for rule_idx in 0..rules_len {
            if copy_and_apply(c, rule_idx)? {
                return Some(true);
            }
        }
        return Some(false);
    }
    let Some((first, unsafe_to1, second, unsafe_to2)) = fast_path_glyphs(c) else {
        for rule_idx in 0..rules_len {
            if copy_and_apply(c, rule_idx)? {
                return Some(true);
            }
        }
        return Some(false);
    };
    let Some(first_cp) = first else {
        let mut unsafe_to_concat = false;
        let mut ret = false;
        for rule_idx in 0..rules_len {
            let empty_ctx = c
                .buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.chain_rules.view_at(set_idx))
                .and_then(|v| v.rules.get(rule_idx))
                .is_some_and(|r| r.input_len == 0 && r.lookahead_len == 0);
            if empty_ctx {
                if copy_and_apply(c, rule_idx)? {
                    ret = true;
                    break;
                }
            } else {
                unsafe_to_concat = true;
            }
        }
        if unsafe_to_concat {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, unsafe_to1);
        }
        return Some(ret);
    };
    let (first_in, first_la) = m.chain_classes(c, first_cp);
    if !((d_in != 0 && (d_in & (1u64 << (first_in & 63))) != 0)
        || (d_la != 0 && (d_la & (1u64 << (first_la & 63))) != 0))
    {
        if TRACK_UNSAFE {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, unsafe_to1);
        }
        return Some(false);
    }
    let second_classes = second.map(|s_cp| m.chain_classes(c, s_cp));
    let mut unsafe_to: Option<usize> = None;
    let mut idx_r = 0usize;
    while idx_r < rules_len {
        let candidate = {
            let lc = c.buffer.lazy_cache.as_deref()?;
            let view = lc.chain_rules.view_at(set_idx)?;
            let mut found = None;
            while let Some(r) = view.rules.get(idx_r) {
                let inp = view.slice_u16(r.input_start, r.input_len);
                let la = view.slice_u16(r.lookahead_start, r.lookahead_len);
                let len_p1 = inp.len().wrapping_add(1);
                let first_ok = if len_p1 > 1 {
                    inp.first().is_some_and(|&v| first_in == u32::from(v))
                } else {
                    la.first().is_none_or(|&v| first_la == u32::from(v))
                };
                if first_ok {
                    let second_ok = match second_classes {
                        None => true,
                        Some((sec_in, sec_la)) => {
                            if len_p1 > 2 {
                                inp.get(1).is_some_and(|&v| sec_in == u32::from(v))
                            } else {
                                let k = 2usize.wrapping_sub(len_p1);
                                la.get(k).is_none_or(|&v| sec_la == u32::from(v))
                            }
                        }
                    };
                    if second_ok {
                        found = Some(idx_r);
                        break;
                    } else {
                        unsafe_to = Some(unsafe_to2);
                    }
                    idx_r = idx_r.wrapping_add(1);
                } else {
                    if unsafe_to.is_none() {
                        unsafe_to = Some(unsafe_to1);
                    }
                    if len_p1 > 1 {
                        let v0_in = inp.first().copied();
                        idx_r = idx_r.wrapping_add(1);
                        while let Some(r2) = view.rules.get(idx_r) {
                            let inp2 = view.slice_u16(r2.input_start, r2.input_len);
                            if !inp2.is_empty() && inp2.first().copied() == v0_in {
                                idx_r = idx_r.wrapping_add(1);
                            } else {
                                break;
                            }
                        }
                    } else {
                        idx_r = idx_r.wrapping_add(1);
                    }
                }
            }
            found
        };
        let Some(cand) = candidate else {
            break;
        };
        if copy_and_apply(c, cand)? {
            if let Some(u) = unsafe_to {
                let idx = c.buffer.idx;
                c.buffer.unsafe_to_concat(idx, u);
            }
            return Some(true);
        }
        idx_r = cand.wrapping_add(1);
    }
    if let Some(u) = unsafe_to {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, u);
    }
    Some(false)
}

fn match_u16_item(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    cp: u32,
    want: u16,
    m: RuleMatch<'_>,
    kind: u8, // 0=bt, 1=in, 2=la
) -> bool {
    let want = u32::from(want);
    match m {
        RuleMatch::Glyphs => cp == want,
        RuleMatch::Classes {
            backtrack,
            input,
            lookahead,
            bt_cd_idx,
            in_cd_idx,
            la_cd_idx,
        } => {
            let (class, cd_idx) = match kind {
                0 => (backtrack, bt_cd_idx),
                1 => (input, in_cd_idx),
                _ => (lookahead, la_cd_idx),
            };
            c.chain_class_with_idx(cd_idx, class, GlyphId(cp)) == want
        }
    }
}

fn match_input_u16<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    count: usize,
    expected: &[u16],
    m: RuleMatch<'a>,
    positions: &mut MatchPositions,
) -> Result<(usize, u32), usize> {
    let idx = c.buffer.idx;
    if count <= 1 {
        positions.set(0, idx);
        return Ok((
            idx.wrapping_add(1),
            u32::from(c.buffer.soa.lig_num_comps_at(idx)),
        ));
    }
    if count > MAX_CONTEXT_LENGTH {
        return Err(idx);
    }
    c.iter_reset(Which::Input, idx);
    c.iter(Which::Input).set_match(Some(MatchFn::Always));
    let first_lig_id = c.buffer.soa.lig_id_at(idx);
    let first_lig_comp = c.buffer.soa.lig_comp_at(idx);
    let mut ligbase_checked = false;
    let mut ligbase_may_skip = false;
    let mut total: u32 = 0;
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    for i in 1..count {
        let want = *expected.get(i.wrapping_sub(1)).ok_or(idx)?;
        loop {
            c.iter_next(Which::Input)?;
            let at = c.iter_input.idx;
            let cp = c.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
            if match_u16_item(c, cp, want, m, 1) {
                break;
            }
            if !has_di || c.may_skip_at(Which::Input, at) != Skip::Maybe {
                return Err(at.wrapping_add(1));
            }
        }
        let at = c.iter_input.idx;
        positions.set(i, at);
        let this_lig_id = c.buffer.soa.lig_id_at(at);
        let this_lig_comp = c.buffer.soa.lig_comp_at(at);
        if first_lig_id != 0 && first_lig_comp != 0 {
            if first_lig_id != this_lig_id || first_lig_comp != this_lig_comp {
                if !ligbase_checked {
                    ligbase_checked = true;
                    let mut found = false;
                    let mut j = c.buffer.backtrack_len();
                    while j > 0 && c.buffer.out_soa().lig_id_at(j.wrapping_sub(1)) == first_lig_id {
                        if c.buffer.out_soa().lig_comp_at(j.wrapping_sub(1)) == 0 {
                            j = j.wrapping_sub(1);
                            found = true;
                            break;
                        }
                        j = j.wrapping_sub(1);
                    }
                    ligbase_may_skip = found && c.may_skip_out_at(Which::Input, j) == Skip::Yes;
                }
                if !ligbase_may_skip {
                    return Err(c.buffer.idx);
                }
            }
        } else if this_lig_id != 0 && this_lig_comp != 0 && this_lig_id != first_lig_id {
            return Err(c.buffer.idx);
        }
        total = total.wrapping_add(u32::from(c.buffer.soa.lig_num_comps_in_ligation_at(at)));
    }
    let end = c.iter_input.idx.wrapping_add(1);
    total = total.wrapping_add(u32::from(c.buffer.soa.lig_num_comps_at(idx)));
    positions.set(0, idx);
    Ok((end, total))
}

fn match_lookahead_u16<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    expected: &[u16],
    m: RuleMatch<'a>,
    start: usize,
) -> Result<usize, usize> {
    if expected.is_empty() {
        return Ok(start);
    }
    c.iter_reset(Which::Context, start.wrapping_sub(1));
    c.iter_context.set_match(Some(MatchFn::Always));
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    for &want in expected {
        loop {
            c.iter_next(Which::Context)?;
            let at = c.iter_context.idx;
            let cp = c.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
            if match_u16_item(c, cp, want, m, 2) {
                break;
            }
            if !has_di || c.may_skip_at(Which::Context, at) != Skip::Maybe {
                return Err(at.wrapping_add(1));
            }
        }
    }
    Ok(c.iter_context.idx.wrapping_add(1))
}

fn match_backtrack_u16<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    expected: &[u16],
    m: RuleMatch<'a>,
) -> Result<usize, usize> {
    let bl = c.buffer.backtrack_len();
    if expected.is_empty() {
        return Ok(bl);
    }
    c.iter_reset_back(Which::Context, bl);
    c.iter_context.set_match(Some(MatchFn::Always));
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    for &want in expected {
        loop {
            c.iter_prev(Which::Context)?;
            let at = c.iter_context.idx;
            let cp = {
                let out_soa = if c.buffer.have_separate_output {
                    &c.buffer.out_soa
                } else {
                    &c.buffer.soa
                };
                out_soa.codepoints.get(at).copied().unwrap_or(0)
            };
            if match_u16_item(c, cp, want, m, 0) {
                break;
            }
            if !has_di || c.may_skip_out_at(Which::Context, at) != Skip::Maybe {
                return Err(at.max(1).wrapping_sub(1));
            }
        }
    }
    Ok(c.iter_context.idx)
}

fn apply_chain_rules<'a, R: core::borrow::Borrow<ChainRule<'a>>>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    mut rules: impl Iterator<Item = R>,
    records: usize,
    m: RuleMatch<'a>,
) -> bool {
    if records <= 4 {
        return rules.any(|item| chain_rule_apply(c, item.borrow(), m));
    }
    let Some((first, unsafe_to1, second, unsafe_to2)) = fast_path_glyphs(c) else {
        return rules.any(|item| chain_rule_apply(c, item.borrow(), m));
    };
    let Some(first_cp) = first else {
        let mut unsafe_to_concat = false;
        let mut ret = false;
        for item in rules {
            let r = item.borrow();
            if r.input.is_empty() && r.lookahead.is_empty() {
                if chain_rule_apply(c, r, m) {
                    ret = true;
                    break;
                }
            } else {
                unsafe_to_concat = true;
            }
        }
        if unsafe_to_concat {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, unsafe_to1);
        }
        return ret;
    };
    let mut first_in_val: Option<u32> = None;
    let mut first_la_val: Option<u32> = None;
    let mut second_in_val: Option<u32> = None;
    let mut second_la_val: Option<u32> = None;
    let mut unsafe_to: Option<usize> = None;
    let mut next = rules.next();
    while let Some(item) = next {
        let r = item.borrow();
        let len_p1 = r.input.len().wrapping_add(1);
        let first_ok = if len_p1 > 1 {
            let want = *first_in_val.get_or_insert_with(|| match m {
                RuleMatch::Glyphs => first_cp,
                RuleMatch::Classes {
                    input, in_cd_idx, ..
                } => c.chain_class_with_idx(in_cd_idx, input, GlyphId(first_cp)),
            });
            r.input.get(0) == Some(want)
        } else if r.lookahead.is_empty() {
            true
        } else {
            let want = *first_la_val.get_or_insert_with(|| match m {
                RuleMatch::Glyphs => first_cp,
                RuleMatch::Classes {
                    lookahead,
                    la_cd_idx,
                    ..
                } => c.chain_class_with_idx(la_cd_idx, lookahead, GlyphId(first_cp)),
            });
            r.lookahead.get(0) == Some(want)
        };
        if first_ok {
            let second_ok = match second {
                None => true,
                Some(s_cp) => {
                    if len_p1 > 2 {
                        let want = *second_in_val.get_or_insert_with(|| match m {
                            RuleMatch::Glyphs => s_cp,
                            RuleMatch::Classes {
                                input, in_cd_idx, ..
                            } => c.chain_class_with_idx(in_cd_idx, input, GlyphId(s_cp)),
                        });
                        r.input.get(1) == Some(want)
                    } else {
                        let k = 2usize.wrapping_sub(len_p1);
                        if r.lookahead.len() <= k {
                            true
                        } else {
                            let want = *second_la_val.get_or_insert_with(|| match m {
                                RuleMatch::Glyphs => s_cp,
                                RuleMatch::Classes {
                                    lookahead,
                                    la_cd_idx,
                                    ..
                                } => c.chain_class_with_idx(la_cd_idx, lookahead, GlyphId(s_cp)),
                            });
                            r.lookahead.get(k) == Some(want)
                        }
                    }
                }
            };
            if second_ok {
                if chain_rule_apply(c, r, m) {
                    if let Some(u) = unsafe_to {
                        let idx = c.buffer.idx;
                        c.buffer.unsafe_to_concat(idx, u);
                    }
                    return true;
                }
            } else {
                unsafe_to = Some(unsafe_to2);
            }
            next = rules.next();
        } else {
            if unsafe_to.is_none() {
                unsafe_to = Some(unsafe_to1);
            }
            if len_p1 > 1 {
                let v0 = r.input.get(0);
                next = loop {
                    match rules.next() {
                        Some(item2) => {
                            let r2 = item2.borrow();
                            if !r2.input.is_empty() && r2.input.get(0) == v0 {
                                continue;
                            }
                            break Some(item2);
                        }
                        None => break None,
                    }
                };
            } else {
                next = rules.next();
            }
        }
    }
    if let Some(u) = unsafe_to {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, u);
    }
    false
}

/// `ChainContextFormat1`..`ChainContextFormat5`.
pub(crate) fn apply_chain_context_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &ChainedSequenceContext<'a>,
    digest_second: Digest,
    context_id: Option<ContextSubtableId>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_chain_context_with::<TRACK_UNSAFE, false>(c, s, digest_second, context_id, win)
}

/// Applies `ChainedSequenceContext` on the cold path when the current glyph
/// is already known to be covered by the subtable's primary coverage.
pub(crate) fn apply_chain_context_cold_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &ChainedSequenceContext<'a>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_chain_context_with::<TRACK_UNSAFE, true>(c, s, Digest::full(), None, win)
}

#[inline(always)]
fn apply_chain_context_with<'p, 'a, const TRACK_UNSAFE: bool, const FIRST_COVERED: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &ChainedSequenceContext<'a>,
    digest_second: Digest,
    context_id: Option<ContextSubtableId>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let glyph = GlyphId(
        c.buffer
            .soa
            .codepoints
            .get(c.buffer.idx)
            .copied()
            .unwrap_or(0),
    );
    match s {
        ChainedSequenceContext::Glyphs {
            coverage,
            rule_sets,
        } => {
            let Some(index) = coverage.get(glyph) else {
                return false;
            };
            let _ = digest_second;
            chain_rule_set_apply::<TRACK_UNSAFE>(
                c,
                rule_sets,
                usize::try_from(index).unwrap_or(usize::MAX),
                RuleMatch::Glyphs,
            )
        }
        ChainedSequenceContext::Classes {
            coverage,
            backtrack_class_def,
            input_class_def,
            lookahead_class_def,
            rule_sets,
        } => {
            if !FIRST_COVERED && coverage.get(glyph).is_none() {
                return false;
            }
            let _ = digest_second;
            c.ensure_chain_class_cache();
            let (bt_cd_idx, in_cd_idx, la_cd_idx) =
                c.buffer
                    .lazy_cache
                    .as_deref_mut()
                    .map_or((None, None, None), |lc| {
                        (
                            lc.ensure_class_def(backtrack_class_def),
                            lc.ensure_class_def(input_class_def),
                            lc.ensure_class_def(lookahead_class_def),
                        )
                    });
            let class = c.chain_class_with_idx(in_cd_idx, *input_class_def, glyph);
            let m = RuleMatch::Classes {
                backtrack: *backtrack_class_def,
                input: *input_class_def,
                lookahead: *lookahead_class_def,
                bt_cd_idx,
                in_cd_idx,
                la_cd_idx,
            };
            chain_rule_set_apply::<TRACK_UNSAFE>(
                c,
                rule_sets,
                usize::try_from(class).unwrap_or(usize::MAX),
                m,
            )
        }
        ChainedSequenceContext::Coverages {
            backtrack,
            input,
            lookahead,
            lookups,
        } => apply_chain_coverages::<TRACK_UNSAFE, FIRST_COVERED>(
            c,
            glyph,
            *backtrack,
            *input,
            *lookahead,
            *lookups,
            digest_second,
            context_id,
            win,
        ),
    }
}

#[cfg_attr(debug_assertions, inline(never))]
#[allow(clippy::too_many_arguments)]
fn apply_chain_coverages<'p, 'a, const TRACK_UNSAFE: bool, const FIRST_COVERED: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    glyph: GlyphId,
    backtrack: CoverageArray<'a>,
    input: CoverageArray<'a>,
    lookahead: CoverageArray<'a>,
    lookups: LookupRecords<'a>,
    digest_second: Digest,
    context_id: Option<ContextSubtableId>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let cc = &c.plan.layout.context_coverages;
    let (bt, input_match, la) =
        if let Some((bt_slots, in_slots, la_slots)) = context_id.and_then(|id| cc.chained(id)) {
            let Some(&first) = in_slots.first() else {
                return false;
            };
            if !cc.covers(first, glyph) {
                return false;
            }
            (
                (
                    bt_slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: bt_slots,
                    },
                ),
                (
                    in_slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: in_slots.get(1..).unwrap_or(&[]),
                    },
                ),
                (
                    la_slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: la_slots,
                    },
                ),
            )
        } else if let (Some(id), Some(lc)) = (context_id, c.buffer.lazy_cache.as_deref())
            && let Some((bt_slots, in_slots, la_slots)) = lc.context_chained(id)
        {
            let Some(&first) = in_slots.first() else {
                return false;
            };
            if !lc.context_covers(
                first,
                glyph,
                c.plan.layout.gsub.raw_bytes,
                c.plan.layout.gpos.raw_bytes,
            ) {
                return false;
            }
            (
                (
                    bt_slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_CHAIN_BT,
                        offset: 0,
                    },
                ),
                (
                    in_slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_CHAIN_IN,
                        offset: 1,
                    },
                ),
                (
                    la_slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_CHAIN_LA,
                        offset: 0,
                    },
                ),
            )
        } else {
            if !FIRST_COVERED {
                let first = input.get(0).ok().flatten();
                if first.and_then(|f| f.get(glyph)).is_none() {
                    return false;
                }
            }
            (
                (backtrack.len(), MatchFn::Coverage(backtrack, 0)),
                (input.len(), MatchFn::Coverage(input, 1)),
                (lookahead.len(), MatchFn::Coverage(lookahead, 0)),
            )
        };
    if !TRACK_UNSAFE
        && !digest_second.is_full()
        && (input_match.0 >= 2 || (input_match.0 == 1 && la.0 >= 1))
        && !digest_second.may_intersect(&c.buffer.digest)
    {
        return false;
    }
    chain_context_apply_lookup_win::<TRACK_UNSAFE>(c, bt, input_match, la, lookups, win)
}

#[inline(always)]
fn advance_to_next_match<const USE_PRESENT: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    digest: Digest,
) -> bool {
    let (len, idx) = (c.buffer.len, c.buffer.idx);
    if idx >= len {
        return false;
    }
    if USE_PRESENT
        && let Some(lc) = c.buffer.lazy_cache.as_deref()
        && !lc.present.is_empty()
    {
        let (word, bit) = (index >> 6, 1u64 << (index & 63));
        let (lmask, lprops) = (c.lookup_mask, c.lookup_props);
        // The column holds the glyphs as they were, aligned at the end.
        let col_len = lc.column_len.min(lc.column.len());
        let clean = if lc.column_word == word {
            c.buffer.clean_tail.min(col_len).min(len)
        } else {
            0
        };
        // If `column_tail_only` is set, only `clean_tail..len` remains valid in `column`;
        // `!lc.column_tail_only` keeps `clean == len` restricted to intact columns.
        if clean == len
            && !lc.column_tail_only
            && let (Some(col), Some(masks)) = (
                lc.column.get(col_len.wrapping_sub(len)..col_len),
                c.buffer.soa.masks.get(..len),
            )
        {
            let mut j = idx;
            if lprops == 0 {
                while let Some(tail) = col.get(j..) {
                    let Some(k) = position(tail, bit) else {
                        j = len;
                        break;
                    };
                    j = j.wrapping_add(k);
                    if masks.get(j).copied().unwrap_or(0) & lmask != 0 {
                        break;
                    }
                    j = j.wrapping_add(1);
                }
            } else {
                let cps = c.buffer.soa.codepoints.get(..len).unwrap_or(&[]);
                let gps = c.buffer.soa.glyph_props.get(..len).unwrap_or(&[]);
                while let Some(tail) = col.get(j..) {
                    let Some(k) = position(tail, bit) else {
                        j = len;
                        break;
                    };
                    j = j.wrapping_add(k);
                    if masks.get(j).copied().unwrap_or(0) & lmask != 0 {
                        let gp = gps.get(j).copied().unwrap_or(0);
                        if u32::from(gp) & lprops & IGNORE_FLAGS == 0
                            && (gp & gprops::MARK == 0
                                || check_glyph_property_soa_ready(
                                    c.plan,
                                    lc,
                                    cps.get(j).copied().unwrap_or(0),
                                    gp,
                                    lprops,
                                ))
                        {
                            break;
                        }
                    }
                    j = j.wrapping_add(1);
                }
            }
            if !c.buffer.have_output {
                c.buffer.idx = j;
                return j < len;
            }
            if j > idx && !c.buffer.next_glyphs(j.wrapping_sub(idx)) {
                return false;
            }
            return c.buffer.idx < c.buffer.len;
        }
        if let Some(g) = lc.glyph_lookups.get(c.table) {
            let clean_start = len.wrapping_sub(clean);
            let clean_col = lc
                .column
                .get(col_len.wrapping_sub(clean)..col_len)
                .unwrap_or(&[]);
            let mut j = idx;
            while j < len {
                if j >= clean_start {
                    let Some(k) = clean_col
                        .get(j.wrapping_sub(clean_start)..)
                        .and_then(|s| position(s, bit))
                    else {
                        j = len;
                        break;
                    };
                    j = j.wrapping_add(k);
                } else if g.word(c.buffer.soa.codepoint_at(j), word) & bit == 0 {
                    j = j.wrapping_add(1);
                    continue;
                }
                if c.buffer.soa.mask_at(j) & lmask != 0
                    && (lprops == 0 || {
                        let gp = c.buffer.soa.glyph_props.get(j).copied().unwrap_or(0);
                        let cp = c.buffer.soa.codepoint_at(j);
                        check_glyph_property_soa_ready(c.plan, lc, cp, gp, lprops)
                    })
                {
                    break;
                }
                j = j.wrapping_add(1);
            }
            if !c.buffer.have_output {
                c.buffer.idx = j;
                return j < len;
            }
            if j > idx && !c.buffer.next_glyphs(j.wrapping_sub(idx)) {
                return false;
            }
            return c.buffer.idx < c.buffer.len;
        }
    }
    let mut j = idx;
    if c.lookup_props == 0 {
        if let (Some(cps), Some(masks)) = (
            c.buffer.soa.codepoints.get(j..len),
            c.buffer.soa.masks.get(j..len),
        ) {
            let lmask = c.lookup_mask;
            for (&cp, &m) in cps.iter().zip(masks.iter()) {
                if (m & lmask != 0) && digest.may_have(cp) {
                    break;
                }
                j = j.wrapping_add(1);
            }
        }
    } else {
        let lmask = c.lookup_mask;
        let lprops = c.lookup_props;
        while j < len {
            if (c.buffer.soa.mask_at(j) & lmask != 0)
                && digest.may_have(c.buffer.soa.codepoint_at(j))
                && c.check_glyph_property(j, lprops)
            {
                break;
            }
            j = j.wrapping_add(1);
        }
    }
    if !c.buffer.have_output {
        c.buffer.idx = j;
        return j < len;
    }
    if j > c.buffer.idx && !c.buffer.next_glyphs(j.wrapping_sub(c.buffer.idx)) {
        return false;
    }
    c.buffer.idx < c.buffer.len
}

/// What of the lookup the pair cache keeps. A lookup of pairs is kept when
/// every subtable adds to the advance or the horizontal offset of the first
/// glyph and does nothing else, and no sum comes near the limits of an `i32`.
fn kept(c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>, index: usize) -> Kept {
    let plan = c.plan;
    let Some(lc) = c.buffer.lazy_cache.as_deref_mut() else {
        return Kept::Nothing;
    };
    let mut kept = lc.pairs.kept(index);
    if kept == Kept::Unknown {
        let Some((start, len, _)) = ensure_lazy_subs_for_apply(plan, Some(lc), GPOS, index) else {
            return Kept::Nothing;
        };
        let subs = lc
            .subtables
            .get(start..start.wrapping_add(len))
            .unwrap_or_default();
        let ty = subs.first().map_or(0, |s| s.effective_type);
        kept = match ty {
            gpos_view::PAIR => Kept::Pairs,
            gpos_view::CURSIVE => Kept::Cursive,
            gpos_view::MARK_BASE => Kept::MarkBase,
            gpos_view::MARK_LIG => Kept::MarkLig,
            gpos_view::MARK_MARK => Kept::MarkMark,
            _ => Kept::Nothing,
        };
        let same = subs.iter().all(|s| {
            s.effective_type == ty
                && (ty != gpos_view::PAIR
                    || LazySubMeta::from_cache(s)
                        .raw_slice(plan.layout.gpos.raw_bytes)
                        .is_some_and(super::gpos::is_simple_pair))
        });
        if !same {
            kept = Kept::Nothing;
        }
        lc.pairs.set_kept(index, kept);
    }
    if kept == Kept::Pairs {
        let limit = u32::from(c.font.font.hb_units_per_em()).saturating_mul(4096);
        if !c.direction.is_horizontal() || c.font.x_scale().unsigned_abs() > limit {
            return Kept::Nothing;
        }
    } else if kept == Kept::Cursive && !c.direction.is_horizontal() {
        return Kept::Nothing;
    }
    kept
}

#[inline(never)]
fn apply_known_cursives_spec<const IGNORE: u16>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
) -> (bool, usize) {
    apply_known_cursives_inner(c, index, IGNORE)
}

#[inline(never)]
fn apply_known_cursives_dyn(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    ignore: u16,
) -> (bool, usize) {
    apply_known_cursives_inner(c, index, ignore)
}

fn apply_known_cursives(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
) -> (bool, usize) {
    const IGNORE_MARKS_LIGS: u16 = lookup_flag::IGNORE_MARKS | lookup_flag::IGNORE_LIGATURES;
    let props_no_rtl = c.lookup_props & !u32::from(lookup_flag::RIGHT_TO_LEFT);
    if props_no_rtl == u32::from(IGNORE_MARKS_LIGS) {
        apply_known_cursives_spec::<IGNORE_MARKS_LIGS>(c, index)
    } else if props_no_rtl == u32::from(lookup_flag::IGNORE_MARKS) {
        apply_known_cursives_spec::<{ lookup_flag::IGNORE_MARKS }>(c, index)
    } else if (props_no_rtl & !IGNORE_FLAGS) == 0 {
        apply_known_cursives_dyn(c, index, u16::try_from(props_no_rtl).unwrap_or(0))
    } else {
        (false, KNOWN_FALLBACK)
    }
}

#[inline(always)]
fn apply_known_cursives_inner(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    ignore: u16,
) -> (bool, usize) {
    let direction = c.direction;
    if !direction.is_horizontal() {
        return (false, KNOWN_FALLBACK);
    }
    let (word, bit) = (index >> 6, 1u64 << (index & 63));
    let lmask = c.lookup_mask;
    let lprops = c.lookup_props;
    let rtl_flag = (lprops & u32::from(lookup_flag::RIGHT_TO_LEFT)) != 0;
    let props_no_rtl = lprops & !u32::from(lookup_flag::RIGHT_TO_LEFT);
    if (props_no_rtl & !IGNORE_FLAGS) != 0 {
        return (false, KNOWN_FALLBACK);
    }
    let b = &mut *c.buffer;
    let len = b.len;
    let mut ret = false;
    if !b.successful
        || c.per_syllable
        || b.have_output
        || (b.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) != 0
    {
        return (ret, KNOWN_FALLBACK);
    }
    let Ok(lookup_u16) = u16::try_from(index) else {
        return (ret, KNOWN_FALLBACK);
    };
    if lookup_u16 >> 15 != 0 {
        return (ret, KNOWN_FALLBACK);
    }
    let lookup_prefix = (1u64 << 63) | (u64::from(lookup_u16) << 48);
    let cluster_level = b.cluster_level;
    let (Some(lc), Some(cps), Some(gps), Some(clusters), Some(masks), Some(pos)) = (
        b.lazy_cache.as_deref(),
        b.soa.codepoints.get(..len),
        b.soa.glyph_props.get(..len),
        b.soa.clusters.get(..len),
        b.soa.masks.get_mut(..len),
        b.pos.v.get_mut(..len),
    ) else {
        return (ret, KNOWN_FALLBACK);
    };
    if lc.column_word != word
        || lc.column_tail_only
        || b.clean_tail < len
        || lc.present.is_empty()
        || lc.glyph_lookups.get(GPOS).is_none()
    {
        return (ret, KNOWN_FALLBACK);
    }
    let col_len = lc.column_len.min(lc.column.len());
    let Some(ahead) = col_len.checked_sub(len) else {
        return (ret, KNOWN_FALLBACK);
    };
    let Some(column) = lc.column.get(ahead..col_len) else {
        return (ret, KNOWN_FALLBACK);
    };
    let avail = len
        .min(column.len())
        .min(cps.len())
        .min(gps.len())
        .min(clusters.len())
        .min(masks.len())
        .min(pos.len());
    let (Some(column), Some(cps), Some(gps), Some(clusters), Some(masks), Some(pos)) = (
        column.get(..avail),
        cps.get(..avail),
        gps.get(..avail),
        clusters.get(..avail),
        masks.get_mut(..avail),
        pos.get_mut(..avail),
    ) else {
        return (ret, KNOWN_FALLBACK);
    };
    let Some(cursive_slots) = lc.pairs.raw_cursive_slots() else {
        return (ret, KNOWN_FALLBACK);
    };
    const UNSAFE_CURSIVE_FLAGS: Mask =
        GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0;
    let mut j = b.idx;
    let mut prev_kept: Option<usize> = None;
    if j > 0 {
        let mut k = j.min(avail);
        while k > 0 {
            k = k.wrapping_sub(1);
            if (gps.get(k).copied().unwrap_or(0) & ignore) == 0 {
                if (masks.get(k).copied().unwrap_or(0) & lmask) != 0 {
                    prev_kept = Some(k);
                }
                break;
            }
        }
    }
    while let Some(&starts) = column.get(j) {
        if starts & bit == 0 {
            match column
                .get(j.wrapping_add(1)..)
                .and_then(|s| position(s, bit))
            {
                Some(k) => {
                    let next_j = j.wrapping_add(1).wrapping_add(k);
                    let mut t = next_j;
                    while t > j {
                        t = t.wrapping_sub(1);
                        if (gps.get(t).copied().unwrap_or(0) & ignore) == 0 {
                            prev_kept = if (masks.get(t).copied().unwrap_or(0) & lmask) != 0 {
                                Some(t)
                            } else {
                                None
                            };
                            break;
                        }
                    }
                    j = next_j;
                }
                None => {
                    j = avail;
                    break;
                }
            }
        }
        let (Some(&gp), Some(&m1)) = (gps.get(j), masks.get(j)) else {
            j = avail;
            break;
        };
        if (gp & ignore) != 0 {
            j = j.wrapping_add(1);
            continue;
        }
        if (m1 & lmask) == 0 {
            prev_kept = None;
            j = j.wrapping_add(1);
            continue;
        }
        let Some(i) = prev_kept else {
            prev_kept = Some(j);
            j = j.wrapping_add(1);
            continue;
        };
        let (Some(&prev_cp), Some(&cur_cp)) = (cps.get(i), cps.get(j)) else {
            b.idx = j;
            return (ret, KNOWN_FALLBACK);
        };
        if (prev_cp | cur_cp) >> 24 != 0 {
            b.idx = j;
            return (ret, KNOWN_FALLBACK);
        }
        let key = lookup_prefix | (u64::from(prev_cp) << 24) | u64::from(cur_cp);
        let Some(r) = pair_cache::PairCache::probe_cursive_slice(cursive_slots, key) else {
            b.idx = j;
            return (ret, KNOWN_FALLBACK);
        };
        let Some((exit_x, entry_x, mut y_offset)) = r.attach() else {
            prev_kept = Some(j);
            j = j.wrapping_add(1);
            continue;
        };
        b.broke = true;
        let span = j.wrapping_add(1).wrapping_sub(i);
        if span <= 255 {
            if span == 2 {
                b.max_ops = b.max_ops.saturating_sub(2);
                if b.max_ops < 0 {
                    b.successful = false;
                }
                if let Some(&[c0, c1]) = clusters.get(i..=j) {
                    if c0 < c1 {
                        if let Some(m) = masks.get_mut(j) {
                            *m |= UNSAFE_CURSIVE_FLAGS;
                        }
                    } else if c1 < c0
                        && let Some(m) = masks.get_mut(i)
                    {
                        *m |= UNSAFE_CURSIVE_FLAGS;
                    }
                }
            } else {
                b.max_ops = b
                    .max_ops
                    .saturating_sub(i32::try_from(span).unwrap_or(i32::MAX));
                if b.max_ops < 0 {
                    b.successful = false;
                }
                if let (Some(c_slice), Some(m_slice)) = (clusters.get(i..=j), masks.get_mut(i..=j))
                    && let (Some(&first_c), Some(&last_c)) = (c_slice.first(), c_slice.last())
                {
                    let min_c = if cluster_level == ClusterLevel::Characters {
                        c_slice.iter().fold(u32::MAX, |acc, &c| acc.min(c))
                    } else {
                        first_c.min(last_c)
                    };
                    if cluster_level == ClusterLevel::Characters
                        || (min_c != first_c && min_c != last_c)
                    {
                        for (m, &c) in m_slice.iter_mut().zip(c_slice.iter()) {
                            if c != min_c {
                                *m |= UNSAFE_CURSIVE_FLAGS;
                            }
                        }
                    } else if min_c == first_c {
                        let mut k = c_slice.len();
                        while k > 0 {
                            k = k.wrapping_sub(1);
                            if c_slice.get(k).copied() == Some(first_c) {
                                break;
                            }
                            if let Some(m) = m_slice.get_mut(k) {
                                *m |= UNSAFE_CURSIVE_FLAGS;
                            }
                        }
                    } else {
                        for (m, &c) in m_slice.iter_mut().zip(c_slice.iter()) {
                            if c == last_c {
                                break;
                            }
                            *m |= UNSAFE_CURSIVE_FLAGS;
                        }
                    }
                }
            }
        }
        let (mut pi, mut pj) = (
            pos.get(i).copied().unwrap_or_default(),
            pos.get(j).copied().unwrap_or_default(),
        );
        match direction {
            Direction::Ltr => {
                pi.x_advance = exit_x.saturating_add(pi.x_offset);
                let d = entry_x.saturating_add(pj.x_offset);
                pj.x_advance = pj.x_advance.saturating_sub(d);
                pj.x_offset = pj.x_offset.saturating_sub(d);
            }
            Direction::Rtl => {
                let d = exit_x.saturating_add(pi.x_offset);
                pi.x_advance = pi.x_advance.saturating_sub(d);
                pi.x_offset = pi.x_offset.saturating_sub(d);
                pj.x_advance = entry_x.saturating_add(pj.x_offset);
            }
            Direction::Ttb | Direction::Btt => {
                b.idx = j;
                return (ret, KNOWN_FALLBACK);
            }
        }
        if let Some(p) = pos.get_mut(i) {
            *p = pi;
        }
        if let Some(p) = pos.get_mut(j) {
            *p = pj;
        }

        let (mut child, mut parent) = (i, j);
        if !rtl_flag {
            core::mem::swap(&mut child, &mut parent);
            y_offset = y_offset.checked_neg().unwrap_or(i32::MAX);
        }
        if pos.get(child).is_some_and(|p| p.attach_chain != 0) {
            super::gpos::reverse_cursive_minor_offset(pos, child, direction, parent, 0);
        }
        let chain = i64::try_from(parent)
            .unwrap_or(0)
            .wrapping_sub(i64::try_from(child).unwrap_or(0));
        if let Ok(ch) = i16::try_from(chain) {
            if let Some(p) = pos.get_mut(child) {
                p.attach_chain = ch;
                p.attach_type = super::gpos::ATTACH_TYPE_CURSIVE;
                p.y_offset = y_offset;
            }
            let parent_chain = pos.get(parent).map_or(0, |p| p.attach_chain);
            if i32::from(parent_chain) == i32::from(ch).wrapping_neg()
                && let Some(p) = pos.get_mut(parent)
            {
                p.attach_chain = 0;
                p.y_offset = 0;
            }
            b.scratch_flags |= scratch::HAS_GPOS_ATTACHMENT;
        } else if let Some(p) = pos.get_mut(child) {
            p.attach_chain = 0;
        }
        ret = true;
        prev_kept = Some(j);
        j = j.wrapping_add(1);
        if !b.successful {
            break;
        }
    }
    b.idx = j;
    (ret, KNOWN_DONE)
}

/// `apply_forward` of a cursive lookup whose anchor deltas the pair cache keeps.
#[inline(never)]
fn apply_cursives(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    digest: Digest,
) -> bool {
    c.prepare_mark_set_if_needed();
    let plan = c.plan;
    let mut ret = false;
    if !c.buffer.successful {
        return false;
    }
    let can_known_cursives = c.direction.is_horizontal()
        && !c.per_syllable
        && !c.buffer.have_output
        && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0
        && u16::try_from(index).is_ok_and(|u| u >> 15 == 0)
        && ((c.lookup_props & !u32::from(lookup_flag::RIGHT_TO_LEFT)) & !IGNORE_FLAGS) == 0
        && c.buffer.clean_tail >= c.buffer.len
        && c.buffer.lazy_cache.as_deref().is_some_and(|lc| {
            lc.column_word == (index >> 6)
                && !lc.column_tail_only
                && !lc.present.is_empty()
                && lc.glyph_lookups.get(GPOS).is_some()
                && lc.column_len.min(lc.column.len()) >= c.buffer.len
        });
    loop {
        if can_known_cursives
            && c.buffer.successful
            && c.buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.pairs.raw_cursive_slots())
                .is_some()
        {
            let (applied_known, stop) = apply_known_cursives(c, index);
            ret |= applied_known;
            if stop == KNOWN_DONE {
                break;
            }
        }
        if !c.buffer.successful
            || c.buffer.idx >= c.buffer.len
            || !advance_to_next_match::<true>(c, index, digest)
        {
            break;
        }
        let idx = c.buffer.idx;
        let Some(prev_pos) = super::gpos::prev_cursive_pos::<false>(c, idx) else {
            c.buffer.idx = idx.wrapping_add(1);
            continue;
        };
        let prev_glyph = c.buffer.soa.codepoint_at(prev_pos);
        let cur_glyph = c.buffer.soa.codepoint_at(idx);
        let key = pair_cache::key(index, prev_glyph, cur_glyph);
        if let Some(k) = key
            && let Some(r) = c
                .buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.pairs.cursive(k))
        {
            match r.attach() {
                Some((exit_x, entry_x, y_offset)) => {
                    super::gpos::finish_cursive_horiz(c, prev_pos, exit_x, entry_x, y_offset);
                    ret = true;
                }
                None => c.buffer.idx = idx.wrapping_add(1),
            }
            continue;
        }
        let Some((sub_start, sub_len, use_rules)) =
            ensure_lazy_subs_for_apply(plan, c.buffer.lazy_cache.as_deref_mut(), GPOS, index)
        else {
            break;
        };
        c.cursive_attach = None;
        let applied =
            apply_lazy_lookup_at::<false>(c, index, sub_start, sub_len, use_rules, cur_glyph);
        if !applied {
            c.buffer.idx = idx.wrapping_add(1);
        }
        ret |= applied;
        if let Some(k) = key
            && applied == c.cursive_attach.is_some()
            && let Some(res) = CursiveResult::new(c.cursive_attach)
            && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
        {
            lc.pairs.put_cursive(k, res);
        }
    }
    ret
}

#[inline(always)]
fn cold_lig_id(cold: &[crate::buffer::ColdInfo], i: usize) -> u8 {
    cold.get(i).map_or(0, |c| c.lig_props >> 5)
}

#[inline(always)]
fn cold_lig_comp(cold: &[crate::buffer::ColdInfo], i: usize) -> u8 {
    let lp = cold.get(i).map_or(0, |c| c.lig_props);
    if lp & crate::buffer::IS_LIG_BASE != 0 {
        0
    } else {
        lp & 0x0F
    }
}

#[inline(always)]
fn marks_go_together_cold(cold: &[crate::buffer::ColdInfo], mark: usize, on: usize) -> bool {
    let lp1 = cold.get(mark).map_or(0, |c| c.lig_props);
    let lp2 = cold.get(on).map_or(0, |c| c.lig_props);
    if (lp1 | lp2) == 0 {
        return true;
    }
    let (id1, id2) = (lp1 >> 5, lp2 >> 5);
    let comp1 = if lp1 & crate::buffer::IS_LIG_BASE != 0 {
        0
    } else {
        lp1 & 0x0F
    };
    let comp2 = if lp2 & crate::buffer::IS_LIG_BASE != 0 {
        0
    } else {
        lp2 & 0x0F
    };
    if id1 == id2 {
        id1 == 0 || comp1 == comp2
    } else {
        (id1 > 0 && comp1 == 0) || (id2 > 0 && comp2 == 0)
    }
}

const KNOWN_KIND_MARK_BASE: u8 = 0;
const KNOWN_KIND_MARK_LIG: u8 = 1;
const KNOWN_KIND_MARK_MARK: u8 = 2;

fn apply_known_marks(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    kind: Kept,
) -> (bool, usize) {
    match (kind, c.lookup_props == 0) {
        (Kept::MarkBase, true) => apply_known_marks_impl::<KNOWN_KIND_MARK_BASE, true>(c, index),
        (Kept::MarkBase, false) => apply_known_marks_impl::<KNOWN_KIND_MARK_BASE, false>(c, index),
        (Kept::MarkLig, true) => apply_known_marks_impl::<KNOWN_KIND_MARK_LIG, true>(c, index),
        (Kept::MarkLig, false) => apply_known_marks_impl::<KNOWN_KIND_MARK_LIG, false>(c, index),
        (Kept::MarkMark, true) => apply_known_marks_impl::<KNOWN_KIND_MARK_MARK, true>(c, index),
        (Kept::MarkMark, false) => apply_known_marks_impl::<KNOWN_KIND_MARK_MARK, false>(c, index),
        _ => (false, KNOWN_FALLBACK),
    }
}

fn apply_known_marks_impl<const KIND: u8, const PROPS_ZERO: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
) -> (bool, usize) {
    let bit = 1u64 << (index & 63);
    let lmask = c.lookup_mask;
    let lprops = if PROPS_ZERO { 0 } else { c.lookup_props };
    let plan = c.plan;
    let mut last_base = c.last_base;
    let mut last_base_until = c.last_base_until;
    let b = &mut *c.buffer;
    let len = b.len;
    let mut ret = false;
    let lookup_prefix = (1u64 << 63) | ((u64::try_from(index & 0x7FFF).unwrap_or(0)) << 48);
    let direction = b.direction;
    let horizontal = direction.is_horizontal();
    let cluster_level = b.cluster_level;
    let (Some(lc), Some(cps), Some(gps), Some(clusters), Some(masks), Some(pos)) = (
        b.lazy_cache.as_deref(),
        b.soa.codepoints.get(..len),
        b.soa.glyph_props.get(..len),
        b.soa.clusters.get(..len),
        b.soa.masks.get_mut(..len),
        b.pos.v.get_mut(..len),
    ) else {
        return (ret, KNOWN_FALLBACK);
    };
    let cold_slice = if KIND != KNOWN_KIND_MARK_BASE {
        let Some(cold) = b.soa.cold.get(..len) else {
            return (ret, KNOWN_FALLBACK);
        };
        cold
    } else {
        &[]
    };
    let col_len = lc.column_len.min(lc.column.len());
    let Some(ahead) = col_len.checked_sub(len) else {
        return (ret, KNOWN_FALLBACK);
    };
    let Some(column) = lc.column.get(ahead..col_len) else {
        return (ret, KNOWN_FALLBACK);
    };
    const UNSAFE_MARK_FLAGS: Mask = GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0;
    const IGNORE_FLAGS_LOCAL: u32 = 0x000E;
    let mark_slots = lc.pairs.raw_mark_slots();
    let mut j = b.idx;
    while let Some(&starts) = column.get(j) {
        if starts & bit == 0 {
            match column
                .get(j.wrapping_add(1)..)
                .and_then(|s| position(s, bit))
            {
                Some(k) => j = j.wrapping_add(1).wrapping_add(k),
                None => {
                    j = len;
                    break;
                }
            }
        }
        let Some(&m1) = masks.get(j) else {
            j = len;
            break;
        };
        if m1 & lmask == 0 {
            j = j.wrapping_add(1);
            continue;
        }
        let mark_cp = cps.get(j).copied().unwrap_or(0);
        if !PROPS_ZERO {
            let gp = gps.get(j).copied().unwrap_or(0);
            if u32::from(gp) & lprops & IGNORE_FLAGS_LOCAL != 0
                || ((lprops & !IGNORE_FLAGS_LOCAL) != 0
                    && gp & gprops::MARK != 0
                    && !check_glyph_property_soa_ready(plan, lc, mark_cp, gp, lprops))
            {
                j = j.wrapping_add(1);
                continue;
            }
        }
        let (on, component) = if KIND == KNOWN_KIND_MARK_MARK {
            let props = if PROPS_ZERO {
                0
            } else {
                lprops & !IGNORE_FLAGS_LOCAL
            };
            let found_on = if PROPS_ZERO || props == 0 {
                if j == 0 {
                    None
                } else {
                    let at = j.wrapping_sub(1);
                    if (masks.get(at).copied().unwrap_or(0) & lmask) != 0
                        && (gps.get(at).copied().unwrap_or(0) & gprops::MARK) != 0
                        && marks_go_together_cold(cold_slice, j, at)
                    {
                        Some(at)
                    } else {
                        None
                    }
                }
            } else {
                let mut at = j;
                let mut picked = None;
                let use_mark_set = props & u32::from(lookup_flag::USE_MARK_FILTERING_SET) != 0;
                let mark_set = props >> 16;
                let mat = u32::from(lookup_flag::MARK_ATTACHMENT_TYPE_MASK);
                while at > 0 {
                    at = at.wrapping_sub(1);
                    let gp_at = gps.get(at).copied().unwrap_or(0);
                    if (gp_at & gprops::MARK) == 0 {
                        break;
                    }
                    let kept = if use_mark_set {
                        let cp_at = cps.get(at).copied().unwrap_or(0);
                        lc.mark_pages
                            .covers_prepared(mark_set as usize, cp_at)
                            .unwrap_or_else(|| plan.layout.gdef.mark_set_covers(mark_set, cp_at))
                    } else {
                        props & mat == 0 || props & mat == u32::from(gp_at) & mat
                    };
                    if kept {
                        if (masks.get(at).copied().unwrap_or(0) & lmask) != 0
                            && marks_go_together_cold(cold_slice, j, at)
                        {
                            picked = Some(at);
                        }
                        break;
                    }
                }
                picked
            };
            let Some(on) = found_on else {
                j = j.wrapping_add(1);
                continue;
            };
            (on, 0u8)
        } else {
            let found_on = if j > 0 {
                let at = j.wrapping_sub(1);
                let gp_at = gps.get(at).copied().unwrap_or(0);
                if (gp_at & gprops::MARK) == 0
                    && (masks.get(at).copied().unwrap_or(0) & lmask) != 0
                    && (gp_at & gprops::MULTIPLIED) == 0
                {
                    last_base = Some(at);
                    last_base_until = j;
                    Some(at)
                } else {
                    if last_base_until > j {
                        last_base_until = 0;
                        last_base = None;
                    }
                    let before = (last_base, last_base_until);
                    let mut k = j;
                    while k > last_base_until {
                        let at = k.wrapping_sub(1);
                        let gp_at = gps.get(at).copied().unwrap_or(0);
                        if (gp_at & gprops::MARK) == 0
                            && (masks.get(at).copied().unwrap_or(0) & lmask) != 0
                        {
                            if (gp_at & gprops::MULTIPLIED) != 0 {
                                let is_nonzero_comp = if KIND == KNOWN_KIND_MARK_BASE {
                                    b.soa
                                        .cold
                                        .get(..len)
                                        .is_none_or(|cold| cold_lig_comp(cold, at) != 0)
                                } else {
                                    cold_lig_comp(cold_slice, at) != 0
                                };
                                if is_nonzero_comp {
                                    (last_base, last_base_until) = before;
                                    b.idx = j;
                                    c.last_base = last_base;
                                    c.last_base_until = last_base_until;
                                    return (ret, KNOWN_FALLBACK);
                                }
                            }
                            last_base = Some(at);
                            break;
                        }
                        k = at;
                    }
                    last_base_until = j;
                    last_base
                }
            } else {
                if last_base_until > 0 {
                    last_base = None;
                }
                last_base_until = 0;
                None
            };
            let Some(on) = found_on else {
                j = j.wrapping_add(1);
                continue;
            };
            let component = if KIND == KNOWN_KIND_MARK_LIG {
                let id = cold_lig_id(cold_slice, on);
                if id != 0 && id == cold_lig_id(cold_slice, j) {
                    cold_lig_comp(cold_slice, j)
                } else {
                    0
                }
            } else {
                0
            };
            (on, component)
        };
        let base_cp = cps.get(on).copied().unwrap_or(0);
        let key = if (mark_cp | base_cp) >> 16 == 0 {
            Some(if KIND == KNOWN_KIND_MARK_LIG {
                lookup_prefix
                    | (u64::from(component) << 32)
                    | (u64::from(mark_cp) << 16)
                    | u64::from(base_cp)
            } else {
                lookup_prefix | (u64::from(mark_cp) << 16) | u64::from(base_cp)
            })
        } else {
            None
        };
        let Some(r) = key.and_then(|k| pair_cache::PairCache::probe_mark_slice(mark_slots, k))
        else {
            b.idx = j;
            c.last_base = last_base;
            c.last_base_until = last_base_until;
            return (ret, KNOWN_FALLBACK);
        };
        if let Some((x, y)) = r.offset {
            b.broke = true;
            let span = j.wrapping_add(1).wrapping_sub(on);
            if span <= 255 {
                if span == 2 {
                    b.max_ops = b.max_ops.saturating_sub(2);
                    if b.max_ops < 0 {
                        b.successful = false;
                    }
                    if let Some(&[c0, c1]) = clusters.get(on..=j) {
                        if c0 < c1 {
                            if let Some(m) = masks.get_mut(j) {
                                *m |= UNSAFE_MARK_FLAGS;
                            }
                        } else if c1 < c0
                            && let Some(m) = masks.get_mut(on)
                        {
                            *m |= UNSAFE_MARK_FLAGS;
                        }
                    }
                } else {
                    b.max_ops = b
                        .max_ops
                        .saturating_sub(i32::try_from(span).unwrap_or(i32::MAX));
                    if b.max_ops < 0 {
                        b.successful = false;
                    }
                    if let (Some(c_slice), Some(m_slice)) =
                        (clusters.get(on..=j), masks.get_mut(on..=j))
                        && let (Some(&first_c), Some(&last_c)) = (c_slice.first(), c_slice.last())
                    {
                        if cluster_level == ClusterLevel::Characters {
                            let min_c = c_slice.iter().fold(u32::MAX, |acc, &c| acc.min(c));
                            for (m, &c) in m_slice.iter_mut().zip(c_slice.iter()) {
                                if c != min_c {
                                    *m |= UNSAFE_MARK_FLAGS;
                                }
                            }
                        } else if first_c != last_c {
                            let min_c = first_c.min(last_c);
                            if min_c == first_c {
                                let mut k = c_slice.len();
                                while k > 0 {
                                    k = k.wrapping_sub(1);
                                    if c_slice.get(k).copied() == Some(first_c) {
                                        break;
                                    }
                                    if let Some(m) = m_slice.get_mut(k) {
                                        *m |= UNSAFE_MARK_FLAGS;
                                    }
                                }
                            } else {
                                for (m, &c) in m_slice.iter_mut().zip(c_slice.iter()) {
                                    if c == last_c {
                                        break;
                                    }
                                    *m |= UNSAFE_MARK_FLAGS;
                                }
                            }
                        }
                    }
                }
            }
            let base_offset = match pos.get(on) {
                Some(p)
                    if p.attach_chain == 0
                        || (p.attach_type & super::gpos::ATTACH_TYPE_CURSIVE) == 0 =>
                {
                    if horizontal { p.y_offset } else { p.x_offset }
                }
                Some(_) => super::gpos::resolve_cross_offset(pos, on, direction, false),
                None => 0,
            };
            let chain = i64::try_from(on)
                .unwrap_or(0)
                .wrapping_sub(i64::try_from(j).unwrap_or(0));
            if let Some(mark_pos) = pos.get_mut(j) {
                match i16::try_from(chain) {
                    Ok(ch) => {
                        mark_pos.attach_chain = ch;
                        mark_pos.attach_type = super::gpos::ATTACH_TYPE_MARK;
                        mark_pos.x_offset = x;
                        mark_pos.y_offset = y;
                        if horizontal {
                            mark_pos.y_offset = mark_pos.y_offset.saturating_add(base_offset);
                        } else {
                            mark_pos.x_offset = mark_pos.x_offset.saturating_add(base_offset);
                        }
                        b.scratch_flags |= scratch::HAS_GPOS_ATTACHMENT;
                    }
                    Err(_) => mark_pos.attach_chain = 0,
                }
            }
            ret = true;
            j = j.wrapping_add(1);
            if !b.successful {
                break;
            }
        } else {
            j = j.wrapping_add(1);
        }
    }
    b.idx = j;
    c.last_base = last_base;
    c.last_base_until = last_base_until;
    (ret, KNOWN_DONE)
}

/// `apply_forward` of a lookup of marks whose offsets the pair cache keeps.
fn apply_marks(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    digest: Digest,
    kind: Kept,
) -> bool {
    c.prepare_mark_set_if_needed();
    let plan = c.plan;
    let mut ret = false;
    if !c.buffer.successful {
        return false;
    }
    let can_known_marks = !c.per_syllable
        && !c.buffer.have_output
        && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0
        && u16::try_from(index).is_ok_and(|u| u >> 15 == 0)
        && c.buffer.clean_tail >= c.buffer.len
        && c.buffer.lazy_cache.as_deref().is_some_and(|lc| {
            lc.column_word == (index >> 6)
                && !lc.present.is_empty()
                && lc.glyph_lookups.get(GPOS).is_some()
                && lc.column_len.min(lc.column.len()) >= c.buffer.len
        });
    loop {
        if can_known_marks && c.buffer.successful {
            let (applied_known, stop) = apply_known_marks(c, index, kind);
            ret |= applied_known;
            if stop == KNOWN_DONE {
                break;
            }
        }
        if !c.buffer.successful
            || c.buffer.idx >= c.buffer.len
            || !advance_to_next_match::<true>(c, index, digest)
        {
            break;
        }
        let idx = c.buffer.idx;
        let mark = c.buffer.soa.codepoint_at(idx);
        let key = match super::gpos::mark_target(c, kind) {
            MarkTarget::None => {
                c.buffer.idx = idx.wrapping_add(1);
                continue;
            }
            MarkTarget::Unclear => None,
            MarkTarget::At { on, component } => {
                let glyph = c.buffer.soa.codepoint_at(on);
                pair_cache::mark_key(index, mark, glyph, component).map(|k| (k, on))
            }
        };
        if let Some((k, on)) = key
            && let Some(r) = c
                .buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.pairs.mark(k))
        {
            match r.offset {
                Some(offset) => {
                    super::gpos::attach_mark(c, on, offset);
                    ret = true;
                }
                None => c.buffer.idx = idx.wrapping_add(1),
            }
            continue;
        }
        let Some((sub_start, sub_len, use_rules)) =
            ensure_lazy_subs_for_apply(plan, c.buffer.lazy_cache.as_deref_mut(), GPOS, index)
        else {
            break;
        };
        c.mark_offset = None;
        let applied = apply_lazy_lookup_at::<false>(c, index, sub_start, sub_len, use_rules, mark);
        if !applied {
            c.buffer.idx = idx.wrapping_add(1);
        }
        ret |= applied;
        if let Some((k, _)) = key
            && applied == c.mark_offset.is_some()
            && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
        {
            let offset = c.mark_offset;
            lc.pairs.put_mark(k, MarkResult { offset });
        }
    }
    ret
}

const KNOWN_DONE: usize = usize::MAX;
const KNOWN_FALLBACK: usize = usize::MAX.wrapping_sub(1);

/// Applies a lookup of kept pairs to glyphs that stand side by side (or separated
/// only by marks when `IGNORE_MARKS` is true), from the current glyph to one that
/// needs more than the cache. Returns whether any pair applied and either
/// `KNOWN_DONE`, `KNOWN_FALLBACK`, or the paired second glyph position `next`
/// where the cache missed.
fn apply_known_pairs<const IGNORE_MARKS: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    limit: u32,
) -> (bool, usize) {
    let (word, bit) = (index >> 6, 1u64 << (index & 63));
    let lmask = c.lookup_mask;
    let expected_props = if IGNORE_MARKS {
        u32::from(lookup_flag::IGNORE_MARKS)
    } else {
        0
    };
    let b = &mut *c.buffer;
    let len = b.len;
    let mut ret = false;
    if !b.successful
        || c.lookup_props != expected_props
        || c.per_syllable
        || b.have_output
        || b.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0
    {
        return (ret, KNOWN_FALLBACK);
    }
    let Ok(lookup_u16) = u16::try_from(index) else {
        return (ret, KNOWN_FALLBACK);
    };
    if lookup_u16 >> 15 != 0 {
        return (ret, KNOWN_FALLBACK);
    }
    let lookup_prefix = (1u64 << 63) | (u64::from(lookup_u16) << 48);
    let cluster_level = b.cluster_level;
    let (Some(lc), Some(cps), Some(gps), Some(clusters), Some(masks), Some(pos)) = (
        b.lazy_cache.as_deref(),
        b.soa.codepoints.get(..len),
        b.soa.glyph_props.get(..len),
        b.soa.clusters.get(..len),
        b.soa.masks.get_mut(..len),
        b.pos.v.get_mut(..len),
    ) else {
        return (ret, KNOWN_FALLBACK);
    };
    // The column holds the glyphs as they were, aligned at the end.
    let left = len.wrapping_sub(b.idx);
    if lc.column_word != word || b.clean_tail < left {
        return (ret, KNOWN_FALLBACK);
    }
    let col_len = lc.column_len.min(lc.column.len());
    let Some(ahead) = col_len.checked_sub(len) else {
        return (ret, KNOWN_FALLBACK);
    };
    let Some(column) = lc.column.get(ahead..col_len) else {
        return (ret, KNOWN_FALLBACK);
    };
    let avail = len
        .min(column.len())
        .min(cps.len())
        .min(gps.len())
        .min(clusters.len())
        .min(masks.len())
        .min(pos.len());
    let (Some(column), Some(cps), Some(gps), Some(clusters), Some(masks), Some(pos)) = (
        column.get(..avail),
        cps.get(..avail),
        gps.get(..avail),
        clusters.get(..avail),
        masks.get_mut(..avail),
        pos.get_mut(..avail),
    ) else {
        return (ret, KNOWN_FALLBACK);
    };
    const UNSAFE_PAIR_FLAGS: Mask = GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0;
    let pair_slots = lc.pairs.raw_slots();
    let mut j = b.idx;
    while let Some(&starts) = column.get(j) {
        if starts & bit == 0 {
            match column
                .get(j.wrapping_add(1)..)
                .and_then(|s| position(s, bit))
            {
                Some(k) => j = j.wrapping_add(1).wrapping_add(k),
                None => {
                    j = len;
                    break;
                }
            }
        }
        let Some(&m1) = masks.get(j) else {
            j = len;
            break;
        };
        if m1 & lmask == 0 {
            j = j.wrapping_add(1);
            continue;
        }
        if IGNORE_MARKS && gps.get(j).copied().unwrap_or(0) & gprops::MARK != 0 {
            j = j.wrapping_add(1);
            continue;
        }
        let next = if !IGNORE_MARKS {
            let next = j.wrapping_add(1);
            let Some(&m2) = masks.get(next) else {
                j = len;
                break;
            };
            if m2 & lmask == 0 {
                j = next.wrapping_add(1);
                continue;
            }
            next
        } else {
            let Some(tail_gps) = gps.get(j.wrapping_add(1)..) else {
                j = len;
                break;
            };
            let Some(rel) = tail_gps.iter().position(|&gp| gp & gprops::MARK == 0) else {
                j = len;
                break;
            };
            let next = j.wrapping_add(1).wrapping_add(rel);
            let Some(&m2) = masks.get(next) else {
                j = len;
                break;
            };
            if m2 & lmask == 0 {
                j = next.wrapping_add(1);
                continue;
            }
            next
        };
        let (Some(&first), Some(&second), Some(p)) = (cps.get(j), cps.get(next), pos.get_mut(j))
        else {
            break;
        };
        let key = if (first | second) >> 24 == 0 {
            Some(lookup_prefix | (u64::from(first) << 24) | u64::from(second))
        } else {
            None
        };
        let kept = key
            .filter(|_| p.x_advance.unsigned_abs() < limit && p.x_offset.unsigned_abs() < limit)
            .and_then(|k| pair_cache::PairCache::probe_slice(pair_slots, k));
        let Some(r) = kept else {
            b.idx = j;
            return (ret, next);
        };
        ret |= r.applied();
        if r.broke() {
            p.x_advance = p.x_advance.wrapping_add(r.delta);
            p.x_offset = p.x_offset.wrapping_add(r.shift());
            b.broke = true;
            if !IGNORE_MARKS || next == j.wrapping_add(1) {
                b.max_ops = b.max_ops.saturating_sub(2);
                if b.max_ops < 0 {
                    b.successful = false;
                }
                if let Some(&[c0, c1]) = clusters.get(j..=next) {
                    if c0 < c1 {
                        if let Some(m) = masks.get_mut(next) {
                            *m |= UNSAFE_PAIR_FLAGS;
                        }
                    } else if c1 < c0
                        && let Some(m) = masks.get_mut(j)
                    {
                        *m |= UNSAFE_PAIR_FLAGS;
                    }
                }
            } else {
                let span = next.wrapping_add(1).wrapping_sub(j);
                b.max_ops = b
                    .max_ops
                    .saturating_sub(i32::try_from(span).unwrap_or(i32::MAX));
                if b.max_ops < 0 {
                    b.successful = false;
                }
                if let (Some(c_slice), Some(m_slice)) =
                    (clusters.get(j..=next), masks.get_mut(j..=next))
                    && let (Some(&first_c), Some(&last_c)) = (c_slice.first(), c_slice.last())
                {
                    let min_c = if cluster_level == ClusterLevel::Characters {
                        c_slice.iter().fold(u32::MAX, |acc, &c| acc.min(c))
                    } else {
                        first_c.min(last_c)
                    };
                    if cluster_level == ClusterLevel::Characters
                        || (min_c != first_c && min_c != last_c)
                    {
                        for (m, &c) in m_slice.iter_mut().zip(c_slice.iter()) {
                            if c != min_c {
                                *m |= UNSAFE_PAIR_FLAGS;
                            }
                        }
                    } else if min_c == first_c {
                        let mut k = c_slice.len();
                        while k > 0 {
                            k = k.wrapping_sub(1);
                            if c_slice.get(k).copied() == Some(first_c) {
                                break;
                            }
                            if let Some(m) = m_slice.get_mut(k) {
                                *m |= UNSAFE_PAIR_FLAGS;
                            }
                        }
                    } else {
                        for (m, &c) in m_slice.iter_mut().zip(c_slice.iter()) {
                            if c == last_c {
                                break;
                            }
                            *m |= UNSAFE_PAIR_FLAGS;
                        }
                    }
                }
            }
            j = next;
            if !b.successful {
                break;
            }
        } else {
            j = next;
        }
    }
    b.idx = j;
    (ret, KNOWN_DONE)
}

/// `apply_forward` of a lookup whose results the pair cache keeps.
fn apply_pairs(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    digest: Digest,
) -> bool {
    /// No sum of a value below this and a kept change saturates.
    const LIMIT: u32 = pair_cache::PAIR_LIMIT;
    let plan = c.plan;
    let mut ret = false;
    let word = index >> 6;
    let ignore_marks = c.lookup_props == u32::from(lookup_flag::IGNORE_MARKS);
    let can_known_pairs = (c.lookup_props == 0 || ignore_marks)
        && !c.per_syllable
        && !c.buffer.have_output
        && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0
        && u16::try_from(index).is_ok_and(|u| u >> 15 == 0)
        && c.buffer
            .lazy_cache
            .as_deref()
            .is_some_and(|lc| lc.column_word == word);
    loop {
        let stop = if can_known_pairs {
            let (applied_known, stop) = if ignore_marks {
                apply_known_pairs::<true>(c, index, LIMIT)
            } else {
                apply_known_pairs::<false>(c, index, LIMIT)
            };
            ret |= applied_known;
            if stop == KNOWN_DONE {
                break;
            }
            stop
        } else {
            KNOWN_FALLBACK
        };
        let (idx, pos) = if stop == KNOWN_FALLBACK {
            if !c.buffer.successful
                || c.buffer.idx >= c.buffer.len
                || !advance_to_next_match::<true>(c, index, digest)
            {
                break;
            }
            let idx = c.buffer.idx;
            let Some(pos) = super::gpos::next_pair_pos::<false>(c, idx) else {
                c.buffer.idx = idx.wrapping_add(1);
                continue;
            };
            (idx, pos)
        } else {
            (c.buffer.idx, stop)
        };
        let first = c.buffer.soa.codepoint_at(idx);
        let second = c.buffer.soa.codepoint_at(pos);
        let (before, x) = c
            .buffer
            .pos
            .v
            .get(idx)
            .map_or((0, 0), |p| (p.x_advance, p.x_offset));
        let key = pair_cache::key(index, first, second)
            .filter(|_| before.unsigned_abs() < LIMIT && x.unsigned_abs() < LIMIT);
        if stop == KNOWN_FALLBACK
            && let Some(r) = key.and_then(|k| c.buffer.lazy_cache.as_deref()?.pairs.get(k))
        {
            if r.broke() {
                if let Some(p) = c.buffer.pos.v.get_mut(idx) {
                    p.x_advance = before.wrapping_add(r.delta);
                    p.x_offset = x.wrapping_add(r.shift());
                }
                c.buffer.unsafe_to_break(idx, pos.wrapping_add(1));
            }
            ret |= r.applied();
            c.buffer.idx = if r.applied() {
                pos
            } else {
                idx.wrapping_add(1)
            };
            continue;
        }
        let Some((sub_start, sub_len, use_rules)) =
            ensure_lazy_subs_for_apply(plan, c.buffer.lazy_cache.as_deref_mut(), GPOS, index)
        else {
            break;
        };
        c.buffer.broke = false;
        let applied = apply_lazy_lookup_at::<false>(c, index, sub_start, sub_len, use_rules, first);
        if !applied {
            c.buffer.idx = idx.wrapping_add(1);
        }
        ret |= applied;
        let after = c
            .buffer
            .pos
            .v
            .get(idx)
            .map_or((0, 0), |p| (p.x_advance, p.x_offset));
        let (delta, shift) = (after.0.saturating_sub(before), after.1.saturating_sub(x));
        let broke = c.buffer.broke;
        if let Some(key) = key
            && let Some(result) = PairResult::new(delta, shift, applied, broke)
            && (broke || (delta, shift) == (0, 0))
            && (!applied || c.buffer.idx == pos)
            && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
        {
            lc.pairs.put(key, result);
        }
    }
    ret
}

/// `apply_forward`.
fn apply_forward<const TRACK_UNSAFE: bool, const USE_PRESENT: bool, const IS_GPOS: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    digest: Digest,
    mut lazy_subs: Option<(usize, usize, bool)>,
) -> bool {
    if !USE_PRESENT && lazy_subs.is_none() {
        let has_eager = if !IS_GPOS {
            c.plan.layout.gsub.lookup(index).is_some()
        } else {
            c.plan.layout.gpos.lookup(index).is_some()
        };
        if has_eager {
            let mut ret = false;
            while c.buffer.successful && advance_to_next_match::<USE_PRESENT>(c, index, digest) {
                let cur_cp = c.buffer.soa.codepoint_at(c.buffer.idx);
                if apply_eager_lookup_at::<TRACK_UNSAFE>(c, index, cur_cp).unwrap_or(false) {
                    ret = true;
                } else {
                    let _ = c.buffer.next_glyph();
                }
            }
            return ret;
        }
    }
    let has_lazy = lazy_subs.is_some() || c.buffer.lazy_cache.is_some();
    if IS_GPOS && !TRACK_UNSAFE && c.buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm) {
        match kept(c, index) {
            Kept::Unknown | Kept::Nothing => {}
            Kept::Pairs => return apply_pairs(c, index, digest),
            Kept::Cursive => return apply_cursives(c, index, digest),
            marks => return apply_marks(c, index, digest, marks),
        }
    }
    let mut ret = false;
    while c.buffer.successful && advance_to_next_match::<USE_PRESENT>(c, index, digest) {
        let applied = if has_lazy {
            let (sub_start, sub_len, use_rules) = match lazy_subs {
                Some(pair) => pair,
                None => {
                    let Some(pair) = ensure_lazy_subs_for_apply(
                        c.plan,
                        c.buffer.lazy_cache.as_deref_mut(),
                        if IS_GPOS { GPOS } else { GSUB },
                        index,
                    ) else {
                        break;
                    };
                    lazy_subs = Some(pair);
                    pair
                }
            };
            let cur_cp = c.buffer.soa.codepoint_at(c.buffer.idx);
            apply_lazy_lookup_at::<TRACK_UNSAFE>(c, index, sub_start, sub_len, use_rules, cur_cp)
        } else {
            apply_raw_lookup_at::<TRACK_UNSAFE>(c, index)
        };
        if applied {
            ret = true;
        } else {
            let _ = c.buffer.next_glyph();
        }
    }
    ret
}

/// `apply_backward`.
fn apply_backward<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    digest: Digest,
    mut lazy_subs: Option<(usize, usize, bool)>,
) -> bool {
    let has_eager = lazy_subs.is_none()
        && if c.table == GSUB {
            c.plan.layout.gsub.lookup(index).is_some()
        } else {
            c.plan.layout.gpos.lookup(index).is_some()
        };
    let has_lazy = lazy_subs.is_some() || c.buffer.lazy_cache.is_some();
    let mut ret = false;
    loop {
        let at = c.buffer.idx;
        let cp = c.buffer.soa.codepoints.get(at).copied().unwrap_or(0);
        let mask = c.buffer.soa.masks.get(at).copied().unwrap_or(0);
        if digest.may_have(cp)
            && mask & c.lookup_mask != 0
            && c.check_glyph_property(at, c.lookup_props)
        {
            ret |= if has_eager {
                apply_eager_lookup_at::<TRACK_UNSAFE>(c, index, cp).unwrap_or(false)
            } else if has_lazy {
                let (sub_start, sub_len, use_rules) = match lazy_subs {
                    Some(pair) => pair,
                    None => {
                        let Some(pair) = ensure_lazy_subs_for_apply(
                            c.plan,
                            c.buffer.lazy_cache.as_deref_mut(),
                            c.table,
                            index,
                        ) else {
                            break;
                        };
                        lazy_subs = Some(pair);
                        pair
                    }
                };
                apply_lazy_lookup_at::<TRACK_UNSAFE>(c, index, sub_start, sub_len, use_rules, cp)
            } else {
                apply_raw_lookup_at::<TRACK_UNSAFE>(c, index)
            };
        }
        if c.buffer.idx == 0 {
            break;
        }
        c.buffer.idx = c.buffer.idx.wrapping_sub(1);
    }
    ret
}

/// `apply_string`.
#[inline]
fn apply_string<const TRACK_UNSAFE: bool, const USE_PRESENT: bool, const IS_GPOS: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    index: usize,
    props: u32,
    reverse: bool,
    digest: Digest,
    lazy_subs: Option<(usize, usize, bool)>,
) -> bool {
    if c.buffer.len == 0 || c.lookup_mask == 0 {
        return false;
    }
    c.set_lookup_props(props);
    if !reverse {
        if !IS_GPOS {
            c.buffer.prepare_deferred_output();
            let ret =
                apply_forward::<TRACK_UNSAFE, USE_PRESENT, false>(c, index, digest, lazy_subs);
            c.buffer.sync_with_links(ret);
            ret
        } else {
            c.buffer.idx = 0;
            apply_forward::<TRACK_UNSAFE, USE_PRESENT, true>(c, index, digest, lazy_subs)
        }
    } else {
        c.buffer.skip_links.reset();
        c.buffer.idx = c.buffer.len.wrapping_sub(1);
        let ret = apply_backward::<TRACK_UNSAFE>(c, index, digest, lazy_subs);
        c.buffer.idx = 0;
        if let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
            && lc.column_tail_only
        {
            lc.column_word = usize::MAX;
            lc.column_tail_only = false;
        }
        ret
    }
}

/// `hb_ot_layout_substitute_lookup` for a lookup a shaper built, not in
/// the font (the Arabic fallback lookups of ADR 0024).
pub(crate) fn apply_synthesized_gsub<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    props: u32,
    subtables: &[(
        sofel_font::read::gsub::SubstSubtable<'a>,
        crate::digest::Digest,
    )],
    digest: &crate::digest::Digest,
) -> bool {
    if c.buffer.len == 0 || c.lookup_mask == 0 {
        return false;
    }
    let track_unsafe = c
        .buffer
        .flags
        .contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    c.set_lookup_props(props);
    c.subtable_index = None;
    c.buffer.clear_output();
    c.buffer.idx = 0;
    let mut ret = false;
    while c.buffer.successful {
        let mut j = c.buffer.idx;
        let len = c.buffer.len;
        while j < len {
            let cp = c.buffer.soa.codepoint_at(j);
            let mask = c.buffer.soa.mask_at(j);
            if digest.may_have(cp)
                && mask & c.lookup_mask != 0
                && c.check_glyph_property(j, c.lookup_props)
            {
                break;
            }
            j = j.wrapping_add(1);
        }
        if j > c.buffer.idx && !c.buffer.next_glyphs(j.wrapping_sub(c.buffer.idx)) {
            break;
        }
        if c.buffer.idx >= c.buffer.len {
            break;
        }
        let cur_cp = c.buffer.soa.codepoint_at(c.buffer.idx);
        let applied = match subtables {
            [(only, _)] => {
                if track_unsafe {
                    super::gsub::apply::<true>(c, only, Digest::full(), None)
                } else {
                    super::gsub::apply::<false>(c, only, Digest::full(), None)
                }
            }
            _ => subtables.iter().any(|(s, d)| {
                d.may_have(cur_cp)
                    && if track_unsafe {
                        super::gsub::apply::<true>(c, s, Digest::full(), None)
                    } else {
                        super::gsub::apply::<false>(c, s, Digest::full(), None)
                    }
            }),
        };
        if applied {
            ret = true;
        } else {
            let _ = c.buffer.next_glyph();
        }
    }
    c.buffer.sync();
    ret
}

#[inline]
pub(crate) fn ensure_buffer_lazy_cache<'a>(plan: &ShapePlan<'a>, buffer: &mut Buffer) -> bool {
    if !plan.layout.gsub.lookups.is_empty() || !plan.layout.gpos.lookups.is_empty() {
        return false;
    }
    if buffer.lazy_cache.is_none() && buffer.len <= LAZY_DIGEST_THRESHOLD && buffer.shape_count == 0
    {
        return false;
    }
    let lc = buffer
        .lazy_cache
        .get_or_insert_with(|| Box::new(LazyLayoutCache::new()));
    if !lc.tables_synced || lc.layout_serial() != plan.layout.font_serial {
        lc.sync_tables(
            plan.layout.font_serial,
            plan.layout.gsub.lookup_count(),
            plan.layout.gpos.lookup_count(),
            plan.layout.gdef.mark_set_count(),
        );
    }
    true
}

/// `hb_ot_map_t::apply` over the lookups that can start at a glyph of the
/// buffer, which `present` holds.
#[inline(always)]
fn apply_present<const TRACK_UNSAFE: bool>(
    table: usize,
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    let (Some(stages), Some(lookups), Some(all)) = (
        plan.map.stages.get(table),
        plan.map.lookups.get(table),
        plan.map.lookup_bits.get(table),
    ) else {
        return;
    };
    let Some(lc) = buffer.lazy_cache.as_deref() else {
        return;
    };
    let words = lc.present.len();
    if words == 0 {
        return;
    }
    let has_pause = plan.map.has_pause.get(table).copied().unwrap_or(false);
    if !has_pause {
        if words == 1 {
            if (all.first().copied().unwrap_or(0) & lc.present.first().copied().unwrap_or(0)) == 0 {
                return;
            }
        } else if !all
            .get(..words)
            .unwrap_or_default()
            .iter()
            .zip(lc.present.iter())
            .any(|(&a, &p)| (a & p) != 0)
        {
            return;
        }
    }
    if stages.len() <= 1 && !has_pause {
        if table == GSUB {
            apply_present_inner::<GSUB, TRACK_UNSAFE>(
                plan, font, buffer, stages, lookups, all, words,
            );
        } else {
            if let Some(lc) = buffer.lazy_cache.as_deref_mut() {
                lc.pairs.bind(
                    font.font.serial(),
                    [font.x_scale(), font.y_scale()],
                    [font.scale.x_ppem, font.scale.y_ppem],
                    font.instance.location().coords_normalized(),
                );
            }
            apply_present_inner::<GPOS, TRACK_UNSAFE>(
                plan, font, buffer, stages, lookups, all, words,
            );
        }
        return;
    }
    if !lc.warm {
        return;
    }
    let key = super::map::OpsKey {
        layout_serial: plan.layout.font_serial,
        table: u8::try_from(table).unwrap_or(u8::MAX),
        shaper: plan.shaper as u8,
        ops_sig: plan.map.ops_sig.get(table).copied().unwrap_or(0),
        stages_len: stages.len(),
        lookups_len: lookups.len(),
    };
    let slot_idx = usize::from(table != GSUB);
    let mut present_ops = {
        let Some(lc) = buffer.lazy_cache.as_deref_mut() else {
            return;
        };
        if table == GPOS {
            lc.pairs.bind(
                font.font.serial(),
                [font.x_scale(), font.y_scale()],
                [font.scale.x_ppem, font.scale.y_ppem],
                font.instance.location().coords_normalized(),
            );
        }
        if lc.present_ops_key.get(slot_idx).copied().flatten() != Some(key) {
            let count = if table == GSUB {
                plan.layout.gsub.lookup_count()
            } else {
                plan.layout.gpos.lookup_count()
            };
            if let Some(ops) = lc.present_ops.get_mut(slot_idx) {
                super::map::compile_present_ops_into(stages, lookups, count, ops);
            }
            if let Some(k) = lc.present_ops_key.get_mut(slot_idx) {
                *k = Some(key);
            }
        }
        lc.present_ops
            .get_mut(slot_idx)
            .map(core::mem::take)
            .unwrap_or_default()
    };
    if table == GSUB {
        apply_present_ops_inner::<GSUB, TRACK_UNSAFE>(
            plan,
            font,
            buffer,
            &present_ops,
            lookups,
            words,
        );
    } else {
        apply_present_ops_inner::<GPOS, TRACK_UNSAFE>(
            plan,
            font,
            buffer,
            &present_ops,
            lookups,
            words,
        );
    }
    if let Some(lc) = buffer.lazy_cache.as_deref_mut()
        && let Some(ops) = lc.present_ops.get_mut(slot_idx)
    {
        *ops = core::mem::take(&mut present_ops);
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn apply_present_word<const TABLE: usize, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    plan: &ShapePlan<'_>,
    list: &[super::map::LookupMap],
    words: usize,
    gpos_no_marks: bool,
    w: usize,
    stage_bits: u64,
    first: usize,
) -> bool {
    let (mut present, col_word) = c
        .buffer
        .lazy_cache
        .as_deref()
        .map_or((0, usize::MAX), |lc| {
            (lc.present.get(w).copied().unwrap_or(0), lc.column_word)
        });
    if stage_bits & present == 0 {
        return true;
    }
    if (TABLE == GSUB || words > 1) && col_word != w {
        present = load_column(TABLE, w, c.buffer);
        if stage_bits & present == 0 {
            return true;
        }
    }
    let mut col_dirty = false;
    let mut after = u64::MAX;
    loop {
        let left = stage_bits & after & present;
        if left == 0 {
            break;
        }
        if TABLE == GSUB && col_dirty {
            present = load_column(TABLE, w, c.buffer);
            col_dirty = false;
            continue;
        }
        let bit = left.trailing_zeros();
        after = (u64::MAX << bit) << 1;
        let index = w.wrapping_mul(64).wrapping_add(bit as usize);
        let lower = stage_bits & (1u64 << bit).wrapping_sub(1);
        let Some(lookup) = list.get(first.wrapping_add(lower.count_ones() as usize)) else {
            continue;
        };
        if lookup.mask == 0 || c.buffer.len == 0 {
            continue;
        }
        let Some(lc) = c.buffer.lazy_cache.as_deref_mut() else {
            return false;
        };
        let entry = if TABLE == GSUB {
            ensure_lazy_gsub_entry(plan, Some(lc), index)
        } else {
            ensure_lazy_gpos_entry(plan, Some(lc), index)
        };
        let Some(mut entry) = entry else { continue };
        if !entry.accel_built {
            let Some(built) = ensure_lazy_lookup_accel(plan, lc, TABLE, index) else {
                continue;
            };
            entry = built;
        }
        if !TRACK_UNSAFE && !entry.digest_second.may_intersect(&c.buffer.digest) {
            continue;
        }
        let props = if gpos_no_marks {
            entry.props
                & (u32::from(lookup_flag::IGNORE_BASE_GLYPHS)
                    | u32::from(lookup_flag::IGNORE_LIGATURES)
                    | u32::from(lookup_flag::RIGHT_TO_LEFT))
        } else {
            entry.props
        };
        let (reverse, digest) = (entry.reverse, entry.digest);
        let subs = (
            entry.sub_start as usize,
            entry.sub_len as usize,
            entry.use_rules,
        );
        c.lookup_index = index;
        c.set_lookup_mask(lookup.mask);
        c.auto_zwj = lookup.auto_zwj;
        c.auto_zwnj = lookup.auto_zwnj;
        c.random = lookup.random;
        c.per_syllable = lookup.per_syllable;
        c.buffer.clean_tail = c.buffer.len;
        let applied = if TABLE == GSUB {
            apply_string::<TRACK_UNSAFE, true, false>(c, index, props, reverse, digest, Some(subs))
        } else {
            apply_string::<TRACK_UNSAFE, true, true>(c, index, props, reverse, digest, Some(subs))
        };
        if applied
            && TABLE == GSUB
            && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
        {
            if lc.column_tail_only || lc.column_word != w || lc.column_len != c.buffer.len {
                lc.column_word = usize::MAX;
                lc.column_tail_only = false;
                col_dirty = true;
            }
            present = lc.present.get(w).copied().unwrap_or(0);
        }
    }
    true
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_present_inner<'a, const TABLE: usize, const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'a>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    stages: &[super::map::StageMap],
    lookups: &[super::map::LookupMap],
    all: &[u64],
    words: usize,
) {
    let mut start = 0usize;
    let gpos_no_marks = TABLE == GPOS && (buffer.scratch_flags & scratch::HAS_MARKS == 0);
    let mut c = ApplyContext::new(TABLE, plan, font, buffer);
    c.track_present = true;
    for (stage, bits) in stages.iter().zip(all.chunks_exact(words).skip(1)) {
        let list = lookups.get(start..stage.last_lookup).unwrap_or_default();
        start = stage.last_lookup;
        if !list.is_empty() {
            let mut before = 0usize;
            for (w, &stage_bits) in bits.iter().enumerate() {
                if stage_bits == 0 {
                    continue;
                }
                let first = before;
                before = before.wrapping_add(stage_bits.count_ones() as usize);
                if !apply_present_word::<TABLE, TRACK_UNSAFE>(
                    &mut c,
                    plan,
                    list,
                    words,
                    gpos_no_marks,
                    w,
                    stage_bits,
                    first,
                ) {
                    return;
                }
            }
        }
        if let Some(pause) = stage.pause {
            c.buffer.soa.reordered = false;
            let changed = pause(plan, font, c.buffer);
            let reordered = c.buffer.soa.reordered;
            c.buffer.soa.reordered = false;
            if changed {
                c.buffer.update_digest();
                collect_present(plan, TABLE, c.buffer);
            } else if reordered && let Some(lc) = c.buffer.lazy_cache.as_deref_mut() {
                // The same glyphs, perhaps in another order.
                lc.column_word = usize::MAX;
                lc.column_tail_only = false;
            }
        }
    }
}

#[inline(never)]
fn apply_present_ops_inner<'a, const TABLE: usize, const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'a>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    present_ops: &[super::map::PresentOp],
    lookups: &[super::map::LookupMap],
    words: usize,
) {
    let gpos_no_marks = TABLE == GPOS && (buffer.scratch_flags & scratch::HAS_MARKS == 0);
    let mut c = ApplyContext::new(TABLE, plan, font, buffer);
    c.track_present = true;
    for op in present_ops {
        match *op {
            super::map::PresentOp::WordMask {
                word,
                bits: stage_bits,
                first_lookup,
            } => {
                if !apply_present_word::<TABLE, TRACK_UNSAFE>(
                    &mut c,
                    plan,
                    lookups,
                    words,
                    gpos_no_marks,
                    usize::from(word),
                    stage_bits,
                    first_lookup as usize,
                ) {
                    return;
                }
            }
            super::map::PresentOp::Pause { func, .. } => {
                c.buffer.soa.reordered = false;
                let changed = func(plan, font, c.buffer);
                let reordered = c.buffer.soa.reordered;
                c.buffer.soa.reordered = false;
                if changed {
                    c.buffer.update_digest();
                    collect_present(plan, TABLE, c.buffer);
                } else if reordered && let Some(lc) = c.buffer.lazy_cache.as_deref_mut() {
                    // The same glyphs, perhaps in another order.
                    lc.column_word = usize::MAX;
                    lc.column_tail_only = false;
                }
            }
        }
    }
}

const SHORT_WARM_LIMIT: usize = 12;

#[inline(always)]
fn buffer_mask_union(buffer: &Buffer) -> u32 {
    buffer
        .soa
        .masks
        .get(..buffer.len)
        .unwrap_or_default()
        .iter()
        .fold(0u32, |acc, &m| acc | m)
}

struct ShortWarmHit {
    pos: usize,
    index: usize,
    props: u32,
    reverse: bool,
    digest: Digest,
    sub_start: usize,
    sub_len: usize,
    use_rules: bool,
}

enum ShortLigTable<'a> {
    Raw1 {
        slice: &'a [u8],
        cov_data: &'a [u8],
        offsets: &'a [u8],
    },
    Parsed {
        coverage: Coverage<'a>,
        sets: gsub_view::LigatureSets<'a>,
    },
}

impl<'a> ShortLigTable<'a> {
    #[inline]
    fn parse(slice: &'a [u8]) -> Option<Self> {
        // When Format 1 header bounds hold (`cov_off != 0 && cov_off <= slice.len()` and full
        // offset table), `Some(Raw1)` avoids `gsub_view::parse`. If `cov_data` itself is
        // malformed, `cov_raw_index` returns `None`, so `apply_short_ligature_soa` yields
        // `Some(false)` (a no-op equivalent to `gsub_view::parse` failing -> `apply_forward`
        // finding no matching coverage).
        if let Some(&[0, 1, c0, c1, n0, n1]) = slice.first_chunk::<6>() {
            let cov_off = usize::from(u16::from_be_bytes([c0, c1]));
            let count = usize::from(u16::from_be_bytes([n0, n1]));
            if cov_off != 0
                && let Some(cov_data) = slice.get(cov_off..)
                && let Some(end) = count.checked_mul(2).and_then(|n| 6usize.checked_add(n))
                && let Some(offsets) = slice.get(6..end)
            {
                return Some(Self::Raw1 {
                    slice,
                    cov_data,
                    offsets,
                });
            }
        }
        let Ok(SubstSubtable::Ligature {
            coverage,
            ligature_sets,
        }) = gsub_view::parse(gsub_view::LIGATURE, slice)
        else {
            return None;
        };
        Some(Self::Parsed {
            coverage,
            sets: ligature_sets,
        })
    }

    #[inline]
    fn get_set(&self, cp: u32) -> Option<gsub_view::LigatureSet<'a>> {
        match *self {
            Self::Raw1 {
                slice,
                cov_data,
                offsets,
            } => {
                let k = cov_raw_index(cov_data, cp)?;
                let off_at = k.checked_mul(2)?;
                let bytes = offsets.get(off_at..off_at.wrapping_add(2))?;
                let [o0, o1] = bytes.try_into().ok()?;
                let set_off = usize::from(u16::from_be_bytes([o0, o1]));
                if set_off == 0 {
                    return None;
                }
                gsub_view::LigatureSet::new(slice.get(set_off..)?, 2).ok()
            }
            Self::Parsed { coverage, sets } => {
                let cov_idx = coverage.get(GlyphId(cp))?;
                usize::try_from(cov_idx)
                    .ok()
                    .and_then(|k| sets.get(k).ok().flatten())
            }
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn match_short_ligature_at(
    cps: &[u32],
    masks: &[u32],
    i: usize,
    len: usize,
    lmask: Mask,
    digest: Digest,
    digest_second: Digest,
    table: &ShortLigTable<'_>,
    have_output: bool,
) -> Result<Option<(usize, u32)>, ()> {
    let cp = cps.get(i).copied().unwrap_or(0);
    let mask = masks.get(i).copied().unwrap_or(0);
    if (mask & lmask) == 0 || !digest.may_have(cp) {
        return Ok(None);
    }
    let Some(set) = table.get_set(cp) else {
        return Ok(None);
    };
    let set_len = set.len();
    let has_second = set_len > 1 && i.wrapping_add(1) < len;
    let second_cp = if has_second {
        cps.get(i.wrapping_add(1)).copied().unwrap_or(0)
    } else {
        0
    };
    if has_second && !digest_second.is_full() && !digest_second.may_have(second_cp) {
        return Ok(None);
    }
    for k in 0..set_len {
        let Some(lig) = set.get(k).ok().flatten() else {
            continue;
        };
        let comp_len = lig.components.len();
        if has_second && comp_len > 0 && lig.components.get(0) != Some(second_cp) {
            continue;
        }
        let count = comp_len.wrapping_add(1);
        if count == 1 && !have_output {
            return Err(());
        }
        if count > MAX_CONTEXT_LENGTH {
            continue;
        }
        let match_end = i.wrapping_add(count);
        if match_end > len {
            continue;
        }
        let mut ok = true;
        if count > 1 {
            let start = i.wrapping_add(1);
            let (Some(c_slice), Some(m_slice)) =
                (cps.get(start..match_end), masks.get(start..match_end))
            else {
                continue;
            };
            if lig.components.width() == 2 {
                let chunks = lig.components.data().as_chunks::<2>().0;
                for ((&bytes, &gc), &gm) in chunks.iter().zip(c_slice.iter()).zip(m_slice.iter()) {
                    if (gm & lmask) == 0 || gc != u32::from(u16::from_be_bytes(bytes)) {
                        ok = false;
                        break;
                    }
                }
            } else {
                for (idx_c, (&gc, &gm)) in c_slice.iter().zip(m_slice.iter()).enumerate() {
                    if (gm & lmask) == 0 || lig.components.get(idx_c) != Some(gc) {
                        ok = false;
                        break;
                    }
                }
            }
        }
        if ok {
            return Ok(Some((count, lig.glyph.0)));
        }
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn apply_short_ligature_soa(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    sub_start: usize,
    lmask: Mask,
    digest: Digest,
    digest_second: Digest,
) -> Option<bool> {
    let len = buffer.len;
    if len == 0 || lmask == 0 || !buffer.successful {
        return Some(false);
    }
    if (buffer.scratch_flags & scratch::HAS_LIG_PROPS) != 0 {
        return None;
    }
    let slice = buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.subtables.get(sub_start))
        .map(LazySubMeta::from_cache)
        .and_then(|m| m.raw_slice(plan.layout.gsub.raw_bytes))?;
    let table = ShortLigTable::parse(slice)?;
    let mut i = 0usize;
    let mut pending_match: Option<(usize, u32)> = None;
    if !buffer.have_output {
        let (Some(cps), Some(masks)) = (
            buffer.soa.codepoints.get(..len),
            buffer.soa.masks.get(..len),
        ) else {
            return None;
        };
        while i < len && buffer.successful {
            match match_short_ligature_at(
                cps,
                masks,
                i,
                len,
                lmask,
                digest,
                digest_second,
                &table,
                false,
            ) {
                Ok(Some(m)) => {
                    pending_match = Some(m);
                    break;
                }
                Ok(None) => {
                    i = i.wrapping_add(1);
                }
                Err(()) => return None,
            }
        }
        if pending_match.is_none() {
            return Some(false);
        }
    }
    while i < len && buffer.successful {
        let matched = if let Some(m) = pending_match.take() {
            Some(m)
        } else {
            let (Some(cps), Some(masks)) = (
                buffer.soa.codepoints.get(..len),
                buffer.soa.masks.get(..len),
            ) else {
                return None;
            };
            match match_short_ligature_at(
                cps,
                masks,
                i,
                len,
                lmask,
                digest,
                digest_second,
                &table,
                buffer.have_output,
            ) {
                Ok(m) => m,
                Err(()) => return None,
            }
        };
        if let Some((count, lig_glyph)) = matched {
            if !buffer.have_output {
                buffer.have_output = true;
                buffer.have_separate_output = false;
                buffer.out_len = i;
                buffer.idx = i;
            }
            let match_end = i.wrapping_add(count);
            let mut klass = 0u16;
            if count > 1 {
                buffer.merge_clusters(i, match_end);
                let mut is_base_ligature = buffer.soa.is_base_glyph_at(i);
                let mut is_mark_ligature = buffer.soa.is_mark_at(i);
                for p in i.wrapping_add(1)..match_end {
                    if !buffer.soa.is_mark_at(p) {
                        is_base_ligature = false;
                        is_mark_ligature = false;
                        break;
                    }
                }
                let is_ligature = !is_base_ligature && !is_mark_ligature;
                if is_ligature {
                    klass = gprops::LIGATURE;
                    let lig_id = buffer.allocate_lig_id();
                    let total = u8::try_from(count & 0xFF).unwrap_or(0);
                    buffer.soa.set_lig_props_for_ligature_at(i, lig_id, total);
                    buffer.scratch_flags |= scratch::HAS_LIG_PROPS;
                    if buffer.soa.general_category_at(i) == GeneralCategory::NonspacingMark {
                        buffer
                            .soa
                            .set_general_category_at(i, GeneralCategory::OtherLetter);
                    }
                }
            }
            buffer.digest.add(lig_glyph);
            let gdef = &plan.layout.gdef;
            let has_classes = gdef.has_glyph_classes();
            let gdef_props = if has_classes {
                if let Some(lc) = buffer.lazy_cache.as_deref_mut() {
                    if !lc.tables_synced || lc.layout_serial() != plan.layout.font_serial {
                        lc.sync_gdef_key(plan.layout.font_serial, gdef.mark_set_count());
                    }
                    if lc.warm && (lc.gdef_glyph_classes.is_none() || lc.gdef_mark_attach.is_none())
                    {
                        lc.ensure_gdef_classes(gdef);
                    }
                    lc.gdef_glyph_props(gdef, lig_glyph)
                } else {
                    gdef.glyph_props(lig_glyph)
                }
            } else {
                0
            };
            let mut gp = buffer.soa.glyph_props.get(i).copied().unwrap_or(0) | gprops::SUBSTITUTED;
            if count > 1 {
                gp = (gp | gprops::LIGATED) & !gprops::MULTIPLIED;
            }
            let new_gp = if has_classes {
                (gp & gprops::PRESERVE) | gdef_props
            } else if klass != 0 {
                (gp & gprops::PRESERVE) | klass
            } else {
                gp
            };
            if let Some(slot) = buffer.soa.glyph_props.get_mut(i) {
                *slot = new_gp;
            }
            if new_gp & gprops::MARK != 0 {
                buffer.scratch_flags |= scratch::HAS_MARKS;
            }
            let out = buffer.out_len;
            if out != i {
                buffer.soa.copy_item(out, i);
            }
            if let Some(slot) = buffer.soa.codepoints.get_mut(out) {
                *slot = lig_glyph;
            }
            buffer.out_len = out.wrapping_add(1);
            buffer.idx = match_end;
            i = match_end;
        } else {
            if buffer.have_output {
                let out = buffer.out_len;
                if out != i {
                    buffer.soa.copy_item(out, i);
                }
                buffer.out_len = out.wrapping_add(1);
                i = i.wrapping_add(1);
                buffer.idx = i;
            } else {
                i = i.wrapping_add(1);
            }
        }
    }
    let changed = buffer.have_output;
    if changed {
        if buffer.successful {
            buffer.len = buffer.out_len;
        }
        buffer.skip_links.reset();
    }
    buffer.have_output = false;
    buffer.have_separate_output = false;
    buffer.out_len = 0;
    buffer.idx = 0;
    buffer.clean_tail = buffer.len;
    Some(changed)
}

#[cold]
#[inline(never)]
fn short_single_lookup_raw(
    raw_bytes: Option<&[u8]>,
    subtables: &[LazySubtableCache],
    sub_start: usize,
    sub_len: usize,
    cp: u32,
) -> Option<u32> {
    let subs = subtables.get(sub_start..sub_start.wrapping_add(sub_len))?;
    let g = GlyphId(cp);
    for sub in subs {
        if !sub.digest.may_have(cp) {
            continue;
        }
        let Some(slice) = LazySubMeta::from_cache(sub).raw_slice(raw_bytes) else {
            continue;
        };
        let Ok(parsed) = gsub_view::parse(sub.effective_type, slice) else {
            continue;
        };
        match parsed {
            SubstSubtable::SingleDelta {
                coverage,
                delta,
                mask,
            } => {
                if coverage.get(g).is_some() {
                    return Some(cp.wrapping_add(delta) & mask);
                }
            }
            SubstSubtable::SingleList {
                coverage,
                substitutes,
            } => {
                if let Some(cov_idx) = coverage.get(g)
                    && let Some(sub_g) = usize::try_from(cov_idx)
                        .ok()
                        .and_then(|k| substitutes.get(k))
                {
                    return Some(sub_g);
                }
            }
            _ => {}
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn apply_short_single_soa(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    lookup_index: usize,
    sub_start: usize,
    sub_len: usize,
    lmask: Mask,
    digest: Digest,
) -> Option<bool> {
    let len = buffer.len;
    if len == 0 || lmask == 0 || !buffer.successful || sub_len == 0 {
        return Some(false);
    }
    let raw_bytes = plan.layout.gsub.raw_bytes?;
    if len > buffer.max_len {
        return None;
    }
    if !buffer.ensure(len) {
        return Some(false);
    }
    let gdef = &plan.layout.gdef;
    let has_classes = gdef.has_glyph_classes();
    let (soa, digest_buf, scratch_flags, lazy_cache) = (
        &mut buffer.soa,
        &mut buffer.digest,
        &mut buffer.scratch_flags,
        &mut buffer.lazy_cache,
    );
    let lc = lazy_cache.as_deref_mut()?;
    if lc
        .subtables
        .get(sub_start..sub_start.wrapping_add(sub_len))
        .is_none_or(|subs| subs.iter().any(|s| s.raw_len == 0))
    {
        return None;
    }
    if has_classes {
        if !lc.tables_synced || lc.layout_serial() != plan.layout.font_serial {
            lc.sync_gdef_key(plan.layout.font_serial, gdef.mark_set_count());
        }
        if lc.warm && (lc.gdef_glyph_classes.is_none() || lc.gdef_mark_attach.is_none()) {
            lc.ensure_gdef_classes(gdef);
        }
    }
    let mut changed = false;
    for i in 0..len {
        let cp = soa.codepoints.get(i).copied().unwrap_or(0);
        let mask = soa.masks.get(i).copied().unwrap_or(0);
        if (mask & lmask) == 0 || !digest.may_have(cp) {
            continue;
        }
        let new_glyph = if let Some((at, left)) =
            candidates(plan, lc, GSUB, lookup_index, (sub_start, sub_len), cp)
        {
            if left == 0 {
                None
            } else if let Some(one) = lc.candidates.get(at)
                && one.kind == CandidateKind::Single
            {
                Some(one.value)
            } else {
                short_single_lookup_raw(Some(raw_bytes), &lc.subtables, sub_start, sub_len, cp)
            }
        } else {
            short_single_lookup_raw(Some(raw_bytes), &lc.subtables, sub_start, sub_len, cp)
        };
        let Some(new_glyph) = new_glyph else {
            continue;
        };
        digest_buf.add(new_glyph);
        let gdef_props = if has_classes {
            lc.gdef_glyph_props(gdef, new_glyph)
        } else {
            0
        };
        let gp = soa.glyph_props.get(i).copied().unwrap_or(0) | gprops::SUBSTITUTED;
        let new_gp = if has_classes {
            (gp & gprops::PRESERVE) | gdef_props
        } else {
            gp
        };
        if let Some(slot) = soa.glyph_props.get_mut(i) {
            *slot = new_gp;
        }
        if new_gp & gprops::MARK != 0 {
            *scratch_flags |= scratch::HAS_MARKS;
        }
        if let Some(slot) = soa.codepoints.get_mut(i) {
            *slot = new_glyph;
        }
        changed = true;
    }
    if changed {
        buffer.skip_links.reset();
    }
    buffer.clean_tail = buffer.len;
    Some(changed)
}

#[allow(clippy::too_many_arguments)]
fn apply_short_multiple_soa(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    sub_start: usize,
    sub_len: usize,
    lmask: Mask,
    digest: Digest,
) -> Option<bool> {
    let len = buffer.len;
    if len == 0 || lmask == 0 || !buffer.successful {
        return Some(false);
    }
    if sub_len != 1 {
        return None;
    }
    let slice = buffer
        .lazy_cache
        .as_deref()
        .and_then(|lc| lc.subtables.get(sub_start))
        .map(LazySubMeta::from_cache)
        .and_then(|m| m.raw_slice(plan.layout.gsub.raw_bytes))?;
    let Ok(SubstSubtable::Multiple {
        coverage,
        sequences,
    }) = gsub_view::parse(gsub_view::MULTIPLE, slice)
    else {
        return None;
    };
    let gdef = &plan.layout.gdef;
    let has_classes = gdef.has_glyph_classes();
    if has_classes && let Some(lc) = buffer.lazy_cache.as_deref_mut() {
        if !lc.tables_synced || lc.layout_serial() != plan.layout.font_serial {
            lc.sync_gdef_key(plan.layout.font_serial, gdef.mark_set_count());
        }
        if lc.warm && (lc.gdef_glyph_classes.is_none() || lc.gdef_mark_attach.is_none()) {
            lc.ensure_gdef_classes(gdef);
        }
    }
    let mut changed = false;
    let mut i = 0usize;
    while i < len && buffer.successful {
        let cp = buffer.soa.codepoints.get(i).copied().unwrap_or(0);
        let mask = buffer.soa.masks.get(i).copied().unwrap_or(0);
        let cov_idx = if (mask & lmask) != 0 && digest.may_have(cp) {
            coverage.get(GlyphId(cp))
        } else {
            None
        };
        let Some(cov_idx) = cov_idx else {
            if buffer.have_output {
                buffer.idx = i;
                if !buffer.next_glyph() {
                    break;
                }
                i = buffer.idx;
            } else {
                i = i.wrapping_add(1);
            }
            continue;
        };
        let seq = usize::try_from(cov_idx)
            .ok()
            .and_then(|k| sequences.get(k).ok().flatten());
        let count = seq.as_ref().map_or(0, GlyphArray::len);
        if count == 1 {
            let new_glyph = seq.as_ref().and_then(|s| s.get(0)).unwrap_or(0);
            if !buffer.have_output {
                if !buffer.ensure(i.wrapping_add(1)) {
                    break;
                }
            } else if !buffer.ensure(buffer.out_len.wrapping_add(1)) {
                break;
            }
            buffer.digest.add(new_glyph);
            let gdef_props = if has_classes {
                if let Some(lc) = buffer.lazy_cache.as_deref() {
                    lc.gdef_glyph_props(gdef, new_glyph)
                } else {
                    gdef.glyph_props(new_glyph)
                }
            } else {
                0
            };
            let gp = buffer.soa.glyph_props.get(i).copied().unwrap_or(0) | gprops::SUBSTITUTED;
            let new_gp = if has_classes {
                (gp & gprops::PRESERVE) | gdef_props
            } else {
                gp
            };
            if !buffer.have_output {
                if let Some(slot) = buffer.soa.glyph_props.get_mut(i) {
                    *slot = new_gp;
                }
                if let Some(slot) = buffer.soa.codepoints.get_mut(i) {
                    *slot = new_glyph;
                }
            } else {
                let mut item = buffer.soa.get_info(i);
                item.codepoint = new_glyph;
                item.glyph_props = new_gp;
                let out_at = buffer.out_len;
                buffer.out_soa_mut().set_info(out_at, item);
                buffer.out_len = out_at.wrapping_add(1);
                buffer.idx = i.wrapping_add(1);
            }
            if new_gp & gprops::MARK != 0 {
                buffer.scratch_flags |= scratch::HAS_MARKS;
            }
            changed = true;
            i = i.wrapping_add(1);
        } else if count == 0 {
            if !changed && !buffer.have_output {
                return None;
            }
            if !buffer.have_output {
                buffer.have_output = true;
                buffer.have_separate_output = false;
                buffer.out_len = i;
            }
            buffer.idx = i;
            buffer.delete_glyph();
            changed = true;
            i = buffer.idx;
        } else {
            if count > 4 && !changed && !buffer.have_output {
                return None;
            }
            buffer.idx = i;
            if !buffer.have_output {
                buffer.have_output = true;
                buffer.have_separate_output = false;
                buffer.out_len = i;
            }
            if !buffer.make_room_for(1, count) {
                break;
            }
            let klass = if buffer.soa.is_ligature_at(i) {
                gprops::BASE_GLYPH
            } else {
                0
            };
            let lig_id = buffer.soa.lig_id_at(i);
            let orig_gp = buffer.soa.glyph_props.get(i).copied().unwrap_or(0)
                | gprops::SUBSTITUTED
                | gprops::MULTIPLIED;
            let base_props = if has_classes {
                orig_gp & gprops::PRESERVE
            } else if klass != 0 {
                (orig_gp & gprops::PRESERVE) | klass
            } else {
                orig_gp
            };
            let src_info = buffer.soa.get_info(i);
            let mut out_glyphs = [0u32; 4];
            if count <= 4
                && let Some(seq_ref) = seq.as_ref()
            {
                if seq_ref.width() == 2 {
                    let (chunks, _) = seq_ref.data().as_chunks::<2>();
                    for (dst, &bytes) in out_glyphs.iter_mut().zip(chunks.iter()) {
                        *dst = u32::from(u16::from_be_bytes(bytes));
                    }
                } else {
                    for (k, dst) in out_glyphs.iter_mut().take(count).enumerate() {
                        *dst = seq_ref.get(k).unwrap_or(0);
                    }
                }
            }
            let out_base = buffer.out_len;
            for k in 0..count {
                let g = if count <= 4 {
                    out_glyphs.get(k).copied().unwrap_or(0)
                } else {
                    seq.as_ref().and_then(|s| s.get(k)).unwrap_or(0)
                };
                buffer.digest.add(g);
                let gdef_props = if has_classes {
                    if let Some(lc) = buffer.lazy_cache.as_deref() {
                        lc.gdef_glyph_props(gdef, g)
                    } else {
                        gdef.glyph_props(g)
                    }
                } else {
                    0
                };
                let new_gp = base_props | gdef_props;
                if new_gp & gprops::MARK != 0 {
                    buffer.scratch_flags |= scratch::HAS_MARKS;
                }
                let mut item = src_info;
                item.codepoint = g;
                item.glyph_props = new_gp;
                if lig_id == 0 {
                    let comp = u8::try_from(k & 0x0F).unwrap_or(0);
                    item.lig_props = comp;
                    if comp != 0 {
                        buffer.scratch_flags |= scratch::HAS_LIG_PROPS;
                    }
                    if buffer.have_separate_output {
                        buffer.soa.set_lig_props_for_component_at(i, comp);
                    }
                }
                if buffer.have_separate_output
                    && let Some(slot) = buffer.soa.glyph_props.get_mut(i)
                {
                    *slot = new_gp;
                }
                buffer
                    .out_soa_mut()
                    .set_info(out_base.wrapping_add(k), item);
            }
            buffer.out_len = out_base.wrapping_add(count);
            changed = true;
            i = i.wrapping_add(1);
            buffer.idx = i;
        }
    }
    if buffer.have_output {
        let ok = buffer.successful && buffer.next_glyphs(len.wrapping_sub(buffer.idx));
        if ok {
            if buffer.have_separate_output {
                core::mem::swap(&mut buffer.soa, &mut buffer.out_soa);
            }
            buffer.len = buffer.out_len;
        }
        buffer.skip_links.reset();
        buffer.have_output = false;
        buffer.have_separate_output = false;
        buffer.out_len = 0;
        buffer.idx = 0;
        buffer.clean_tail = buffer.len;
    } else {
        if changed || !buffer.successful {
            buffer.skip_links.reset();
        }
        buffer.clean_tail = buffer.len;
    }
    Some(changed)
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn try_short_warm_soa<const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    lookup: &super::map::LookupMap,
    index: usize,
    simple_type: u8,
    props: u32,
    reverse: bool,
    digest: Digest,
    digest_second: Digest,
    sub_start: usize,
    sub_len: usize,
    require_global_mask_for_lig: bool,
) -> bool {
    if TRACK_UNSAFE
        || simple_type == 0
        || reverse
        || props != 0
        || lookup.per_syllable
        || sub_len == 0
    {
        return false;
    }
    match simple_type {
        1 => apply_short_single_soa(plan, buffer, index, sub_start, sub_len, lookup.mask, digest)
            .is_some(),
        2 if sub_len == 1 => {
            apply_short_multiple_soa(plan, buffer, sub_start, sub_len, lookup.mask, digest)
                .is_some()
        }
        3 if sub_len == 1
            && (!require_global_mask_for_lig || lookup.mask == plan.map.global_mask)
            && (buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0 =>
        {
            apply_short_ligature_soa(plan, buffer, sub_start, lookup.mask, digest, digest_second)
                .is_some()
        }
        _ => false,
    }
}

#[cfg(test)]
#[inline(never)]
fn apply_short_warm_gsub<const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    stages: &[super::map::StageMap],
    lookups: &[super::map::LookupMap],
) {
    apply_short_warm_gsub_inner::<TRACK_UNSAFE>(plan, font, buffer, stages, lookups, None);
}

#[inline(never)]
fn apply_short_warm_gsub_inner<const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    stages: &[super::map::StageMap],
    lookups: &[super::map::LookupMap],
    plan_has_pause: Option<bool>,
) {
    if let Some(lc) = buffer.lazy_cache.as_deref_mut() {
        lc.column_word = usize::MAX;
    }
    let no_pause = match plan_has_pause {
        Some(hp) => !hp,
        None => stages.iter().all(|s| s.pause.is_none()),
    };
    if lookups.is_empty() && no_pause {
        return;
    }
    if no_pause {
        let buf_masks = buffer_mask_union(buffer);
        let mut first_hit = true;
        let mut pending: Option<ShortWarmHit> = None;
        for (pos, lookup) in lookups.iter().enumerate() {
            if (buf_masks & lookup.mask) == 0 {
                continue;
            }
            let index = usize::from(lookup.index);
            let (simple_type, props, reverse, digest, digest_second, sub_start, sub_len, use_rules) = {
                let buf_digest = buffer.digest;
                let Some(lc) = buffer.lazy_cache.as_deref_mut() else {
                    return;
                };
                let Some(mut entry) = ensure_lazy_gsub_entry(plan, Some(lc), index) else {
                    continue;
                };
                if !entry.digest.may_intersect(&buf_digest) {
                    continue;
                }
                if !entry.accel_built {
                    let Some(built) = ensure_lazy_lookup_accel(plan, lc, GSUB, index) else {
                        continue;
                    };
                    entry = built;
                }
                if !TRACK_UNSAFE && !entry.digest_second.may_intersect(&buf_digest) {
                    continue;
                }
                (
                    entry.simple_type,
                    entry.props,
                    entry.reverse,
                    entry.digest,
                    entry.digest_second,
                    entry.sub_start as usize,
                    entry.sub_len as usize,
                    entry.use_rules,
                )
            };
            let was_first = first_hit;
            first_hit = false;
            if try_short_warm_soa::<TRACK_UNSAFE>(
                plan,
                buffer,
                lookup,
                index,
                simple_type,
                props,
                reverse,
                digest,
                digest_second,
                sub_start,
                sub_len,
                was_first,
            ) {
                continue;
            }
            pending = Some(ShortWarmHit {
                pos,
                index,
                props,
                reverse,
                digest,
                sub_start,
                sub_len,
                use_rules,
            });
            break;
        }
        let Some(hit) = pending else {
            return;
        };
        let Some(first_lookup) = lookups.get(hit.pos) else {
            return;
        };
        let mut c = ApplyContext::new(GSUB, plan, font, buffer);
        c.buffer.prepare_deferred_output();
        c.buffer.clean_tail = c.buffer.len;
        let run_short_gsub = |c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
                              index: usize,
                              props: u32,
                              reverse: bool,
                              digest: Digest,
                              subs: (usize, usize, bool)| {
            if c.buffer.len == 0 || c.lookup_mask == 0 {
                return;
            }
            c.set_lookup_props(props);
            if !reverse {
                let ret = apply_forward::<TRACK_UNSAFE, false, false>(c, index, digest, Some(subs));
                if ret || c.buffer.have_output || !c.buffer.successful {
                    c.buffer.sync_with_links(ret);
                    c.buffer.clean_tail = c.buffer.len;
                } else {
                    c.buffer.idx = 0;
                }
            } else {
                c.buffer.skip_links.reset();
                c.buffer.idx = c.buffer.len.wrapping_sub(1);
                let _ = apply_backward::<TRACK_UNSAFE>(c, index, digest, Some(subs));
                c.buffer.idx = 0;
                c.buffer.clean_tail = c.buffer.len;
            }
        };
        c.lookup_index = hit.index;
        c.set_lookup_mask(first_lookup.mask);
        c.auto_zwj = first_lookup.auto_zwj;
        c.auto_zwnj = first_lookup.auto_zwnj;
        c.random = first_lookup.random;
        c.per_syllable = first_lookup.per_syllable;
        run_short_gsub(
            &mut c,
            hit.index,
            hit.props,
            hit.reverse,
            hit.digest,
            (hit.sub_start, hit.sub_len, hit.use_rules),
        );
        for lookup in lookups.get(hit.pos.wrapping_add(1)..).unwrap_or_default() {
            if (buf_masks & lookup.mask) == 0 {
                continue;
            }
            let index = usize::from(lookup.index);
            let Some(lc) = c.buffer.lazy_cache.as_deref_mut() else {
                return;
            };
            let Some(mut entry) = ensure_lazy_gsub_entry(plan, Some(lc), index) else {
                continue;
            };
            if !entry.digest.may_intersect(&c.buffer.digest) {
                continue;
            }
            if !entry.accel_built {
                let Some(built) = ensure_lazy_lookup_accel(plan, lc, GSUB, index) else {
                    continue;
                };
                entry = built;
            }
            if !TRACK_UNSAFE && !entry.digest_second.may_intersect(&c.buffer.digest) {
                continue;
            }
            let (simple_type, props, reverse, digest, digest_second, sub_start, sub_len, use_rules) = (
                entry.simple_type,
                entry.props,
                entry.reverse,
                entry.digest,
                entry.digest_second,
                entry.sub_start as usize,
                entry.sub_len as usize,
                entry.use_rules,
            );
            if try_short_warm_soa::<TRACK_UNSAFE>(
                plan,
                c.buffer,
                lookup,
                index,
                simple_type,
                props,
                reverse,
                digest,
                digest_second,
                sub_start,
                sub_len,
                false,
            ) {
                continue;
            }
            let subs = (sub_start, sub_len, use_rules);
            c.lookup_index = index;
            c.set_lookup_mask(lookup.mask);
            c.auto_zwj = lookup.auto_zwj;
            c.auto_zwnj = lookup.auto_zwnj;
            c.random = lookup.random;
            c.per_syllable = lookup.per_syllable;
            run_short_gsub(&mut c, index, props, reverse, digest, subs);
        }
        return;
    }
    let mut start = 0usize;
    let mut c = ApplyContext::new(GSUB, plan, font, buffer);
    let mut buf_masks = buffer_mask_union(c.buffer);
    c.buffer.prepare_deferred_output();
    c.buffer.clean_tail = c.buffer.len;
    for stage in stages {
        let list = lookups.get(start..stage.last_lookup).unwrap_or_default();
        start = stage.last_lookup;
        for lookup in list {
            if (buf_masks & lookup.mask) == 0 {
                continue;
            }
            let index = usize::from(lookup.index);
            let Some(lc) = c.buffer.lazy_cache.as_deref_mut() else {
                return;
            };
            let Some(mut entry) = ensure_lazy_gsub_entry(plan, Some(lc), index) else {
                continue;
            };
            if !entry.digest.may_intersect(&c.buffer.digest) {
                continue;
            }
            if !entry.accel_built {
                let Some(built) = ensure_lazy_lookup_accel(plan, lc, GSUB, index) else {
                    continue;
                };
                entry = built;
            }
            if !TRACK_UNSAFE && !entry.digest_second.may_intersect(&c.buffer.digest) {
                continue;
            }
            let (simple_type, props, reverse, digest, digest_second, sub_start, sub_len, use_rules) = (
                entry.simple_type,
                entry.props,
                entry.reverse,
                entry.digest,
                entry.digest_second,
                entry.sub_start as usize,
                entry.sub_len as usize,
                entry.use_rules,
            );
            if !TRACK_UNSAFE
                && simple_type == 3
                && props == 0
                && !reverse
                && sub_len == 1
                && !lookup.per_syllable
                && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0
                && apply_short_ligature_soa(
                    plan,
                    c.buffer,
                    sub_start,
                    lookup.mask,
                    digest,
                    digest_second,
                )
                .is_some()
            {
                continue;
            }
            if c.buffer.len == 0 || lookup.mask == 0 {
                continue;
            }
            let subs = (sub_start, sub_len, use_rules);
            c.lookup_index = index;
            c.set_lookup_mask(lookup.mask);
            c.auto_zwj = lookup.auto_zwj;
            c.auto_zwnj = lookup.auto_zwnj;
            c.random = lookup.random;
            c.per_syllable = lookup.per_syllable;
            c.set_lookup_props(props);
            if !reverse {
                let ret =
                    apply_forward::<TRACK_UNSAFE, false, false>(&mut c, index, digest, Some(subs));
                if ret || c.buffer.have_output || !c.buffer.successful {
                    c.buffer.sync_with_links(ret);
                    c.buffer.clean_tail = c.buffer.len;
                } else {
                    c.buffer.idx = 0;
                }
            } else {
                c.buffer.skip_links.reset();
                c.buffer.idx = c.buffer.len.wrapping_sub(1);
                let _ = apply_backward::<TRACK_UNSAFE>(&mut c, index, digest, Some(subs));
                c.buffer.idx = 0;
                c.buffer.clean_tail = c.buffer.len;
            }
        }
        if let Some(pause) = stage.pause {
            c.buffer.soa.reordered = false;
            let changed = pause(plan, font, c.buffer);
            c.buffer.soa.reordered = false;
            if changed {
                c.buffer.update_digest();
            }
            c.buffer.prepare_deferred_output();
            c.buffer.clean_tail = c.buffer.len;
            if stage.pause_changes_masks || changed {
                buf_masks = buffer_mask_union(c.buffer);
            }
        }
    }
}

const COLD_SMALL_LIMIT: usize = 32;

trait ColdMask: Copy + Eq {
    const ZERO: Self;
    fn bit(j: usize) -> Self;
    fn is_zero(self) -> bool;
    fn and(self, rhs: Self) -> Self;
    fn or_assign(&mut self, rhs: Self);
    fn and_assign(&mut self, rhs: Self);
    fn count_ones(self) -> u32;
    fn trailing_zeros(self) -> usize;
    fn leading_zeros(self) -> usize;
    fn clear_lsb(self) -> Self;
    fn clear_bit(self, j: usize) -> Self;
    fn range_mask(lo: usize, hi_excl: usize) -> Self;
}

impl ColdMask for u32 {
    const ZERO: Self = 0;
    #[inline(always)]
    fn bit(j: usize) -> Self {
        1u32 << j
    }
    #[inline(always)]
    fn is_zero(self) -> bool {
        self == 0
    }
    #[inline(always)]
    fn and(self, rhs: Self) -> Self {
        self & rhs
    }
    #[inline(always)]
    fn or_assign(&mut self, rhs: Self) {
        *self |= rhs;
    }
    #[inline(always)]
    fn and_assign(&mut self, rhs: Self) {
        *self &= rhs;
    }
    #[inline(always)]
    fn count_ones(self) -> u32 {
        self.count_ones()
    }
    #[inline(always)]
    fn trailing_zeros(self) -> usize {
        self.trailing_zeros() as usize
    }
    #[inline(always)]
    fn leading_zeros(self) -> usize {
        self.leading_zeros() as usize
    }
    #[inline(always)]
    fn clear_lsb(self) -> Self {
        self & self.wrapping_sub(1)
    }
    #[inline(always)]
    fn clear_bit(self, j: usize) -> Self {
        self & !(1u32 << j)
    }
    #[inline(always)]
    fn range_mask(lo: usize, hi_excl: usize) -> Self {
        let hi = hi_excl.min(32);
        if lo >= hi {
            return 0;
        }
        let len = hi.wrapping_sub(lo);
        let mask = if len >= 32 {
            u32::MAX
        } else {
            (1u32 << len).wrapping_sub(1)
        };
        mask << lo
    }
}

impl ColdMask for u128 {
    const ZERO: Self = 0;
    #[inline(always)]
    fn bit(j: usize) -> Self {
        1u128 << j
    }
    #[inline(always)]
    fn is_zero(self) -> bool {
        self == 0
    }
    #[inline(always)]
    fn and(self, rhs: Self) -> Self {
        self & rhs
    }
    #[inline(always)]
    fn or_assign(&mut self, rhs: Self) {
        *self |= rhs;
    }
    #[inline(always)]
    fn and_assign(&mut self, rhs: Self) {
        *self &= rhs;
    }
    #[inline(always)]
    fn count_ones(self) -> u32 {
        self.count_ones()
    }
    #[inline(always)]
    fn trailing_zeros(self) -> usize {
        self.trailing_zeros() as usize
    }
    #[inline(always)]
    fn leading_zeros(self) -> usize {
        self.leading_zeros() as usize
    }
    #[inline(always)]
    fn clear_lsb(self) -> Self {
        self & self.wrapping_sub(1)
    }
    #[inline(always)]
    fn clear_bit(self, j: usize) -> Self {
        self & !(1u128 << j)
    }
    #[inline(always)]
    fn range_mask(lo: usize, hi_excl: usize) -> Self {
        let hi = hi_excl.min(128);
        if lo >= hi {
            return 0;
        }
        let len = hi.wrapping_sub(lo);
        let mask = if len >= 128 {
            u128::MAX
        } else {
            (1u128 << len).wrapping_sub(1)
        };
        mask << lo
    }
}

struct ColdEntry<T, M> {
    pos: usize,
    table: T,
    hit_mask: M,
}

struct ColdBufferUnique<M, const N: usize> {
    valid: bool,
    buf_len: usize,
    min_cp: u32,
    max_cp: u32,
    cps: [u32; N],
    masks: [M; N],
    len: usize,
    cov_keys: [u32; 64],
    cov_hits: [M; 64],
}

impl<M: ColdMask, const N: usize> ColdBufferUnique<M, N> {
    #[inline]
    fn new() -> Self {
        Self {
            valid: false,
            buf_len: 0,
            min_cp: u32::MAX,
            max_cp: 0,
            cps: [0; N],
            masks: [M::ZERO; N],
            len: 0,
            cov_keys: [0; 64],
            cov_hits: [M::ZERO; 64],
        }
    }

    #[inline]
    fn invalidate(&mut self) {
        self.valid = false;
    }

    #[inline]
    fn ensure(&mut self, codepoints: &[u32]) {
        if self.valid && self.buf_len == codepoints.len() {
            return;
        }
        self.len = 0;
        self.buf_len = codepoints.len();
        self.min_cp = u32::MAX;
        self.max_cp = 0;
        self.cov_keys.fill(0);
        if N > 32 && codepoints.len() > 32 {
            self.ensure_hashed(codepoints);
            return;
        }
        for (j, &cp) in codepoints.iter().take(N).enumerate() {
            let bit = M::bit(j);
            let mut found = false;
            for (u_cp, u_mask) in self
                .cps
                .get(..self.len)
                .unwrap_or(&[])
                .iter()
                .zip(self.masks.get_mut(..self.len).unwrap_or(&mut []))
            {
                if *u_cp == cp {
                    u_mask.or_assign(bit);
                    found = true;
                    break;
                }
            }
            if !found
                && let (Some(c_slot), Some(m_slot)) =
                    (self.cps.get_mut(self.len), self.masks.get_mut(self.len))
            {
                *c_slot = cp;
                *m_slot = bit;
                self.len = self.len.wrapping_add(1);
                self.min_cp = self.min_cp.min(cp);
                self.max_cp = self.max_cp.max(cp);
            }
        }
        self.valid = true;
    }

    #[inline(never)]
    fn ensure_hashed(&mut self, codepoints: &[u32]) {
        let mut table = [0xFFu8; 256];
        for (j, &cp) in codepoints.iter().take(N).enumerate() {
            let bit = M::bit(j);
            let mut slot =
                (usize::try_from(cp).unwrap_or(0).wrapping_mul(0x9E37_79B9) >> 24) & 0xFF;
            for _ in 0..256 {
                let entry = table.get(slot).copied().unwrap_or(0xFF);
                if entry == 0xFF {
                    if let (Some(c_slot), Some(m_slot)) =
                        (self.cps.get_mut(self.len), self.masks.get_mut(self.len))
                    {
                        *c_slot = cp;
                        *m_slot = bit;
                        if let Some(t_slot) = table.get_mut(slot) {
                            *t_slot = u8::try_from(self.len).unwrap_or(0xFE);
                        }
                        self.len = self.len.wrapping_add(1);
                        self.min_cp = self.min_cp.min(cp);
                        self.max_cp = self.max_cp.max(cp);
                    }
                    break;
                }
                let u_idx = usize::from(entry);
                if self.cps.get(u_idx).copied() == Some(cp) {
                    if let Some(u_mask) = self.masks.get_mut(u_idx) {
                        u_mask.or_assign(bit);
                    }
                    break;
                }
                slot = slot.wrapping_add(1) & 0xFF;
            }
        }
        self.valid = true;
    }

    #[inline]
    fn hit_mask_memo_raw(&mut self, cov_data: &[u8], base_addr: usize, active_props: M) -> M {
        if cov_data.is_empty() || self.len == 0 {
            return M::ZERO;
        }
        if base_addr != 0
            && let Some(rel) = cov_data
                .as_ptr()
                .addr()
                .checked_sub(base_addr)
                .and_then(|o| o.checked_add(1))
                .and_then(|v| u32::try_from(v).ok())
        {
            let slot = ((rel as usize >> 1) ^ (rel as usize >> 7)) & 63;
            if self.cov_keys.get(slot).copied() == Some(rel) {
                return self
                    .cov_hits
                    .get(slot)
                    .copied()
                    .unwrap_or(M::ZERO)
                    .and(active_props);
            }
            let full = self.hit_mask_raw(cov_data, M::range_mask(0, self.buf_len));
            if let (Some(k), Some(v)) = (self.cov_keys.get_mut(slot), self.cov_hits.get_mut(slot)) {
                *k = rel;
                *v = full;
            }
            return full.and(active_props);
        }
        self.hit_mask_raw(cov_data, active_props)
    }

    #[inline]
    fn hit_mask_fmt1(&self, records: &[[u8; 2]], active_props: M) -> M {
        if self.min_cp > u32::from(u16::MAX) {
            return M::ZERO;
        }
        let pairs = self
            .cps
            .get(..self.len)
            .unwrap_or(&[])
            .iter()
            .zip(self.masks.get(..self.len).unwrap_or(&[]));
        let mut hit_mask = M::ZERO;
        if let [only] = records {
            let target = u32::from(u16::from_be_bytes(*only));
            if target < self.min_cp || target > self.max_cp {
                return M::ZERO;
            }
            for (&cp, &mask) in pairs {
                let m = mask.and(active_props);
                if !m.is_zero() && cp == target {
                    hit_mask.or_assign(m);
                }
            }
        } else {
            let (Some(&first_b), Some(&last_b)) = (records.first(), records.last()) else {
                return M::ZERO;
            };
            let first = u32::from(u16::from_be_bytes(first_b));
            let last = u32::from(u16::from_be_bytes(last_b));
            let mid_v = records
                .get(records.len() >> 1)
                .map_or(first, |&b| u32::from(u16::from_be_bytes(b)));
            let bounded = first <= mid_v && mid_v <= last;
            if bounded && (self.max_cp < first || self.min_cp > last) {
                return M::ZERO;
            }
            let all_u16 = self.max_cp <= u32::from(u16::MAX);
            for (&cp, &mask) in pairs {
                let m = mask.and(active_props);
                if m.is_zero()
                    || (if bounded {
                        cp < first || cp > last
                    } else {
                        !all_u16 && cp > u32::from(u16::MAX)
                    })
                {
                    continue;
                }
                let (mut lo, mut hi) = (0usize, records.len());
                while lo < hi {
                    let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                    let Some(&[a, b]) = records.get(mid) else {
                        break;
                    };
                    match cp.cmp(&u32::from(u16::from_be_bytes([a, b]))) {
                        core::cmp::Ordering::Less => hi = mid,
                        core::cmp::Ordering::Greater => lo = mid.wrapping_add(1),
                        core::cmp::Ordering::Equal => {
                            hit_mask.or_assign(m);
                            break;
                        }
                    }
                }
            }
        }
        hit_mask
    }

    #[inline]
    fn hit_mask_fmt2(&self, records: &[[u8; 6]], active_props: M) -> M {
        if self.min_cp > u32::from(u16::MAX) {
            return M::ZERO;
        }
        let pairs = self
            .cps
            .get(..self.len)
            .unwrap_or(&[])
            .iter()
            .zip(self.masks.get(..self.len).unwrap_or(&[]));
        let mut hit_mask = M::ZERO;
        if let [[a, b, c, d, ..]] = records {
            let first = u16::from_be_bytes([*a, *b]);
            let last = u16::from_be_bytes([*c, *d]);
            if first <= last {
                let (lo_g, hi_g) = (u32::from(first), u32::from(last));
                if self.max_cp < lo_g || self.min_cp > hi_g {
                    return M::ZERO;
                }
                for (&cp, &mask) in pairs {
                    let m = mask.and(active_props);
                    if !m.is_zero() && cp >= lo_g && cp <= hi_g {
                        hit_mask.or_assign(m);
                    }
                }
            }
        } else {
            let (Some(&first_b), Some(&last_b)) = (records.first(), records.last()) else {
                return M::ZERO;
            };
            let first_cov = u32::from(u16::from_be_bytes([first_b[0], first_b[1]]));
            let last_cov = u32::from(u16::from_be_bytes([last_b[2], last_b[3]]));
            let mid_cov = records
                .get(records.len() >> 1)
                .map_or(first_cov, |b| u32::from(u16::from_be_bytes([b[0], b[1]])));
            let bounded = first_cov <= mid_cov && mid_cov <= last_cov;
            if bounded && (self.max_cp < first_cov || self.min_cp > last_cov) {
                return M::ZERO;
            }
            let all_u16 = self.max_cp <= u32::from(u16::MAX);
            for (&cp, &mask) in pairs {
                let m = mask.and(active_props);
                if m.is_zero()
                    || (if bounded {
                        cp < first_cov || cp > last_cov
                    } else {
                        !all_u16 && cp > u32::from(u16::MAX)
                    })
                {
                    continue;
                }
                let (mut lo, mut hi) = (0usize, records.len());
                while lo < hi {
                    let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                    let Some(&[a, b, c, d, ..]) = records.get(mid) else {
                        break;
                    };
                    let first = u32::from(u16::from_be_bytes([a, b]));
                    let last = u32::from(u16::from_be_bytes([c, d]));
                    if cp < first {
                        hi = mid;
                    } else if cp > last {
                        lo = mid.wrapping_add(1);
                    } else {
                        if first <= last {
                            hit_mask.or_assign(m);
                        }
                        break;
                    }
                }
            }
        }
        hit_mask
    }

    #[inline]
    fn hit_mask_raw(&self, cov_data: &[u8], active_props: M) -> M {
        if self.len == 0 {
            return M::ZERO;
        }
        let Some(&[f0, f1]) = cov_data.first_chunk::<2>() else {
            return M::ZERO;
        };
        match u16::from_be_bytes([f0, f1]) {
            1 => {
                let Some(&[_, _, c0, c1]) = cov_data.first_chunk::<4>() else {
                    return M::ZERO;
                };
                let count = usize::from(u16::from_be_bytes([c0, c1]));
                if count == 0 {
                    return M::ZERO;
                }
                let Some(rec) = cov_data
                    .get(4..)
                    .and_then(|s| s.get(..count.saturating_mul(2)))
                else {
                    return M::ZERO;
                };
                self.hit_mask_fmt1(rec.as_chunks::<2>().0, active_props)
            }
            2 => {
                let Some(&[_, _, c0, c1]) = cov_data.first_chunk::<4>() else {
                    return M::ZERO;
                };
                let count = usize::from(u16::from_be_bytes([c0, c1]));
                if count == 0 {
                    return M::ZERO;
                }
                let Some(rec) = cov_data
                    .get(4..)
                    .and_then(|s| s.get(..count.saturating_mul(6)))
                else {
                    return M::ZERO;
                };
                self.hit_mask_fmt2(rec.as_chunks::<6>().0, active_props)
            }
            3 | 4 => {
                let Ok(cov) = Coverage::new(cov_data) else {
                    return M::ZERO;
                };
                if cov.num_records() == 0 {
                    return M::ZERO;
                }
                let pairs = self
                    .cps
                    .get(..self.len)
                    .unwrap_or(&[])
                    .iter()
                    .zip(self.masks.get(..self.len).unwrap_or(&[]));
                let mut hit_mask = M::ZERO;
                for (&cp, &mask) in pairs {
                    let m = mask.and(active_props);
                    if !m.is_zero() && cov.get(GlyphId(cp)).is_some() {
                        hit_mask.or_assign(m);
                    }
                }
                hit_mask
            }
            _ => M::ZERO,
        }
    }

    #[inline]
    fn hit_mask_memo(&mut self, cov: &Coverage<'_>, base_addr: usize, active_props: M) -> M {
        if cov.data().is_empty() || self.len == 0 {
            return M::ZERO;
        }
        if base_addr != 0
            && let Some(rel) = cov
                .data()
                .as_ptr()
                .addr()
                .checked_sub(base_addr)
                .and_then(|o| o.checked_add(1))
                .and_then(|v| u32::try_from(v).ok())
        {
            let slot = ((rel as usize >> 1) ^ (rel as usize >> 7)) & 63;
            if self.cov_keys.get(slot).copied() == Some(rel) {
                return self
                    .cov_hits
                    .get(slot)
                    .copied()
                    .unwrap_or(M::ZERO)
                    .and(active_props);
            }
            let full = self.hit_mask(cov, M::range_mask(0, self.buf_len));
            if let (Some(k), Some(v)) = (self.cov_keys.get_mut(slot), self.cov_hits.get_mut(slot)) {
                *k = rel;
                *v = full;
            }
            return full.and(active_props);
        }
        self.hit_mask(cov, active_props)
    }

    #[inline]
    fn hit_mask(&self, cov: &Coverage<'_>, active_props: M) -> M {
        let count = cov.num_records();
        if count == 0 || self.len == 0 {
            return M::ZERO;
        }
        match cov.format() {
            0 => M::ZERO,
            1 => self.hit_mask_fmt1(cov.records_bytes().as_chunks::<2>().0, active_props),
            2 => self.hit_mask_fmt2(cov.records_bytes().as_chunks::<6>().0, active_props),
            _ => {
                let pairs = self
                    .cps
                    .get(..self.len)
                    .unwrap_or(&[])
                    .iter()
                    .zip(self.masks.get(..self.len).unwrap_or(&[]));
                let mut hit_mask = M::ZERO;
                for (&cp, &mask) in pairs {
                    let m = mask.and(active_props);
                    if !m.is_zero() && cov.get(GlyphId(cp)).is_some() {
                        hit_mask.or_assign(m);
                    }
                }
                hit_mask
            }
        }
    }
}

#[inline]
fn cov_raw_index(cov_data: &[u8], cp: u32) -> Option<usize> {
    let &[f0, f1] = cov_data.first_chunk::<2>()?;
    match u16::from_be_bytes([f0, f1]) {
        1 => {
            let &[_, _, c0, c1] = cov_data.first_chunk::<4>()?;
            let count = usize::from(u16::from_be_bytes([c0, c1]));
            if count == 0 {
                return None;
            }
            let g16 = u16::try_from(cp).ok()?;
            let rec = cov_data.get(4..)?.get(..count.saturating_mul(2))?;
            let chunks = rec.as_chunks::<2>().0;
            if let [only] = chunks {
                return (u16::from_be_bytes(*only) == g16).then_some(0);
            }
            let (mut lo, mut hi) = (0usize, chunks.len());
            while lo < hi {
                let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                let &b = chunks.get(mid)?;
                match g16.cmp(&u16::from_be_bytes(b)) {
                    core::cmp::Ordering::Less => hi = mid,
                    core::cmp::Ordering::Greater => lo = mid.wrapping_add(1),
                    core::cmp::Ordering::Equal => return Some(mid),
                }
            }
            None
        }
        2 => {
            let &[_, _, c0, c1] = cov_data.first_chunk::<4>()?;
            let count = usize::from(u16::from_be_bytes([c0, c1]));
            if count == 0 {
                return None;
            }
            let g16 = u16::try_from(cp).ok()?;
            let rec = cov_data.get(4..)?.get(..count.saturating_mul(6))?;
            let chunks = rec.as_chunks::<6>().0;
            if let [[a, b, c, d, e, f]] = chunks {
                let first = u16::from_be_bytes([*a, *b]);
                let last = u16::from_be_bytes([*c, *d]);
                if first <= g16 && g16 <= last {
                    let start = usize::from(u16::from_be_bytes([*e, *f]));
                    return Some(start.wrapping_add(usize::from(g16.wrapping_sub(first))));
                }
                return None;
            }
            let (mut lo, mut hi) = (0usize, chunks.len());
            while lo < hi {
                let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                let &[a, b, c, d, e, f] = chunks.get(mid)?;
                let first = u16::from_be_bytes([a, b]);
                let last = u16::from_be_bytes([c, d]);
                if g16 < first {
                    hi = mid;
                } else if g16 > last {
                    lo = mid.wrapping_add(1);
                } else if first <= last {
                    let start = usize::from(u16::from_be_bytes([e, f]));
                    return Some(start.wrapping_add(usize::from(g16.wrapping_sub(first))));
                } else {
                    return None;
                }
            }
            None
        }
        3 | 4 => Coverage::new(cov_data)
            .ok()
            .and_then(|c| c.get(GlyphId(cp)))
            .and_then(|k| usize::try_from(k).ok()),
        _ => None,
    }
}

fn cov_raw_contains(cov_data: &[u8], cp: u32) -> bool {
    let Some(&[f0, f1]) = cov_data.first_chunk::<2>() else {
        return false;
    };
    match u16::from_be_bytes([f0, f1]) {
        1 => {
            let Some(&[_, _, c0, c1]) = cov_data.first_chunk::<4>() else {
                return false;
            };
            let count = usize::from(u16::from_be_bytes([c0, c1]));
            if count == 0 {
                return false;
            }
            let Ok(g16) = u16::try_from(cp) else {
                return false;
            };
            let Some(rec) = cov_data
                .get(4..)
                .and_then(|s| s.get(..count.saturating_mul(2)))
            else {
                return false;
            };
            let chunks = rec.as_chunks::<2>().0;
            if let [only] = chunks {
                return u16::from_be_bytes(*only) == g16;
            }
            let (mut lo, mut hi) = (0usize, chunks.len());
            while lo < hi {
                let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                let Some(&b) = chunks.get(mid) else {
                    break;
                };
                match g16.cmp(&u16::from_be_bytes(b)) {
                    core::cmp::Ordering::Less => hi = mid,
                    core::cmp::Ordering::Greater => lo = mid.wrapping_add(1),
                    core::cmp::Ordering::Equal => return true,
                }
            }
            false
        }
        2 => {
            let Some(&[_, _, c0, c1]) = cov_data.first_chunk::<4>() else {
                return false;
            };
            let count = usize::from(u16::from_be_bytes([c0, c1]));
            if count == 0 {
                return false;
            }
            let Ok(g16) = u16::try_from(cp) else {
                return false;
            };
            let Some(rec) = cov_data
                .get(4..)
                .and_then(|s| s.get(..count.saturating_mul(6)))
            else {
                return false;
            };
            let chunks = rec.as_chunks::<6>().0;
            if let [[a, b, c, d, ..]] = chunks {
                let first = u16::from_be_bytes([*a, *b]);
                let last = u16::from_be_bytes([*c, *d]);
                return first <= g16 && g16 <= last;
            }
            let (mut lo, mut hi) = (0usize, chunks.len());
            while lo < hi {
                let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                let Some(&[a, b, c, d, ..]) = chunks.get(mid) else {
                    break;
                };
                let first = u16::from_be_bytes([a, b]);
                let last = u16::from_be_bytes([c, d]);
                if g16 < first {
                    hi = mid;
                } else if g16 > last {
                    lo = mid.wrapping_add(1);
                } else {
                    return first <= last;
                }
            }
            false
        }
        3 | 4 => Coverage::new(cov_data)
            .ok()
            .is_some_and(|c| c.get(GlyphId(cp)).is_some()),
        _ => false,
    }
}

enum ColdGlyphs<M> {
    Single { cp: u32, bit: M },
    Unique { active_props: M },
}

impl<M: ColdMask> ColdGlyphs<M> {
    #[inline]
    fn from_active<const N: usize>(
        cps: &[u32],
        active_props: M,
        unique_opt: &mut Option<ColdBufferUnique<M, N>>,
    ) -> Self {
        if active_props.count_ones() == 1 {
            let j = active_props.trailing_zeros();
            return Self::Single {
                cp: cps.get(j).copied().unwrap_or(0),
                bit: M::bit(j),
            };
        }
        let unique = unique_opt.get_or_insert_with(ColdBufferUnique::new);
        unique.ensure(cps);
        Self::Unique { active_props }
    }

    #[inline]
    fn hit_mask<const N: usize>(
        &self,
        cov: &Coverage<'_>,
        base_addr: usize,
        unique_opt: &mut Option<ColdBufferUnique<M, N>>,
    ) -> M {
        match self {
            Self::Single { cp, bit } => {
                if cov.get(GlyphId(*cp)).is_some() {
                    *bit
                } else {
                    M::ZERO
                }
            }
            Self::Unique { active_props } => unique_opt.as_mut().map_or(M::ZERO, |unique| {
                unique.hit_mask_memo(cov, base_addr, *active_props)
            }),
        }
    }

    #[inline]
    fn hit_mask_raw<const N: usize>(
        &self,
        cov_data: &[u8],
        base_addr: usize,
        unique_opt: &mut Option<ColdBufferUnique<M, N>>,
    ) -> M {
        if cov_data.is_empty() {
            return M::ZERO;
        }
        match self {
            Self::Single { cp, bit } => {
                if cov_raw_contains(cov_data, *cp) {
                    *bit
                } else {
                    M::ZERO
                }
            }
            Self::Unique { active_props } => unique_opt.as_mut().map_or(M::ZERO, |unique| {
                unique.hit_mask_memo_raw(cov_data, base_addr, *active_props)
            }),
        }
    }
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn prefilter_cold_forward_array<M: ColdMask, const N: usize>(
    unique: &mut ColdBufferUnique<M, N>,
    base_addr: usize,
    len: usize,
    mut hit_mask: M,
    arr: CoverageArray<'_>,
    start: usize,
    arr_len: usize,
    base_offset: usize,
) -> M {
    for i in start..arr_len {
        let Ok(Some(cov)) = arr.get(i) else {
            return M::ZERO;
        };
        let min_at = hit_mask.trailing_zeros();
        let offset = base_offset.wrapping_add(i);
        let m = unique.hit_mask_memo(
            &cov,
            base_addr,
            M::range_mask(min_at.wrapping_add(offset), len),
        );
        if m.is_zero() {
            return M::ZERO;
        }
        let last_j = N.wrapping_sub(1).wrapping_sub(m.leading_zeros());
        let hi_excl = last_j.saturating_add(1).saturating_sub(offset);
        hit_mask.and_assign(M::range_mask(min_at, hi_excl));
        if hit_mask.is_zero() {
            return M::ZERO;
        }
    }
    hit_mask
}

#[inline]
fn prefilter_cold_chain_parts<M: ColdMask, const N: usize>(
    cps: &[u32],
    base_addr: usize,
    unique_opt: &mut Option<ColdBufferUnique<M, N>>,
    mut hit_mask: M,
    backtrack: Option<CoverageArray<'_>>,
    input: Option<(CoverageArray<'_>, usize)>,
    lookahead: Option<CoverageArray<'_>>,
) -> M {
    let len = cps.len();
    let bt_len = backtrack.map_or(0, |a| a.len());
    let (in_arr, in_start, in_len) = match input {
        Some((arr, start)) => (Some(arr), start, arr.len()),
        None => (None, 1, 1),
    };
    let la_len = lookahead.map_or(0, |a| a.len());
    let hi_excl = len
        .saturating_add(1)
        .saturating_sub(in_len.saturating_add(la_len));
    hit_mask.and_assign(M::range_mask(bt_len, hi_excl));
    if hit_mask.is_zero() {
        return M::ZERO;
    }
    let has_in_rest = in_len > in_start;
    if bt_len == 0 && !has_in_rest && la_len == 0 {
        return hit_mask;
    }
    let unique = unique_opt.get_or_insert_with(ColdBufferUnique::new);
    unique.ensure(cps);
    if let Some(bt) = backtrack
        && bt_len > 0
    {
        for i in 0..bt_len {
            let Ok(Some(cov)) = bt.get(i) else {
                return M::ZERO;
            };
            let max_at = N.wrapping_sub(1).wrapping_sub(hit_mask.leading_zeros());
            let m =
                unique.hit_mask_memo(&cov, base_addr, M::range_mask(0, max_at.saturating_sub(i)));
            if m.is_zero() {
                return M::ZERO;
            }
            let first_j = m.trailing_zeros();
            let lo_next = first_j.wrapping_add(i).wrapping_add(1);
            hit_mask.and_assign(M::range_mask(lo_next, max_at.wrapping_add(1)));
            if hit_mask.is_zero() {
                return M::ZERO;
            }
        }
    }
    if let Some(in_a) = in_arr
        && has_in_rest
    {
        hit_mask = prefilter_cold_forward_array(
            unique, base_addr, len, hit_mask, in_a, in_start, in_len, 0,
        );
        if hit_mask.is_zero() {
            return M::ZERO;
        }
    }
    if let Some(la) = lookahead
        && la_len > 0
    {
        hit_mask =
            prefilter_cold_forward_array(unique, base_addr, len, hit_mask, la, 0, la_len, in_len);
    }
    hit_mask
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn prefilter_cold_forward_u16_raw<M: ColdMask, const N: usize>(
    unique: &mut ColdBufferUnique<M, N>,
    sub_slice: &[u8],
    base_addr: usize,
    len: usize,
    mut hit_mask: M,
    offsets: &[[u8; 2]],
    base_offset: usize,
) -> M {
    for (k, &b) in offsets.iter().enumerate() {
        let off = usize::from(u16::from_be_bytes(b));
        let Some(cov_data) = (off != 0).then(|| sub_slice.get(off..)).flatten() else {
            return M::ZERO;
        };
        let min_at = hit_mask.trailing_zeros();
        let offset = base_offset.wrapping_add(k);
        let m = unique.hit_mask_memo_raw(
            cov_data,
            base_addr,
            M::range_mask(min_at.wrapping_add(offset), len),
        );
        if m.is_zero() {
            return M::ZERO;
        }
        let last_j = N.wrapping_sub(1).wrapping_sub(m.leading_zeros());
        let hi_excl = last_j.saturating_add(1).saturating_sub(offset);
        hit_mask.and_assign(M::range_mask(min_at, hi_excl));
        if hit_mask.is_zero() {
            return M::ZERO;
        }
    }
    hit_mask
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn prefilter_cold_chain_fmt3_raw<M: ColdMask, const N: usize>(
    cps: &[u32],
    sub_slice: &[u8],
    base_addr: usize,
    unique_opt: &mut Option<ColdBufferUnique<M, N>>,
    mut hit_mask: M,
    bt_chunks: &[[u8; 2]],
    in_chunks: &[[u8; 2]],
    la_chunks: &[[u8; 2]],
) -> M {
    let len = cps.len();
    let bt_len = bt_chunks.len();
    let in_len = in_chunks.len();
    let la_len = la_chunks.len();
    let hi_excl = len
        .saturating_add(1)
        .saturating_sub(in_len.saturating_add(la_len));
    hit_mask.and_assign(M::range_mask(bt_len, hi_excl));
    if hit_mask.is_zero() {
        return M::ZERO;
    }
    let in_rest = in_chunks.get(1..).unwrap_or(&[]);
    if bt_chunks.is_empty() && in_rest.is_empty() && la_chunks.is_empty() {
        return hit_mask;
    }
    let unique = unique_opt.get_or_insert_with(ColdBufferUnique::new);
    unique.ensure(cps);
    for (i, &b) in bt_chunks.iter().enumerate() {
        let off = usize::from(u16::from_be_bytes(b));
        let Some(cov_data) = (off != 0).then(|| sub_slice.get(off..)).flatten() else {
            return M::ZERO;
        };
        let max_at = N.wrapping_sub(1).wrapping_sub(hit_mask.leading_zeros());
        let m = unique.hit_mask_memo_raw(
            cov_data,
            base_addr,
            M::range_mask(0, max_at.saturating_sub(i)),
        );
        if m.is_zero() {
            return M::ZERO;
        }
        let first_j = m.trailing_zeros();
        let lo_next = first_j.wrapping_add(i).wrapping_add(1);
        hit_mask.and_assign(M::range_mask(lo_next, max_at.wrapping_add(1)));
        if hit_mask.is_zero() {
            return M::ZERO;
        }
    }
    if !in_rest.is_empty() {
        hit_mask =
            prefilter_cold_forward_u16_raw(unique, sub_slice, base_addr, len, hit_mask, in_rest, 1);
        if hit_mask.is_zero() {
            return M::ZERO;
        }
    }
    if !la_chunks.is_empty() {
        hit_mask = prefilter_cold_forward_u16_raw(
            unique, sub_slice, base_addr, len, hit_mask, la_chunks, in_len,
        );
    }
    hit_mask
}

struct ColdScratch<T, M> {
    inline_len: usize,
    inline: [Option<ColdEntry<T, M>>; 8],
    overflow: Vec<ColdEntry<T, M>>,
}

impl<T, M> ColdScratch<T, M> {
    #[inline]
    fn new() -> Self {
        Self {
            inline_len: 0,
            inline: [const { None }; 8],
            overflow: Vec::new(),
        }
    }

    #[inline]
    fn clear(&mut self) {
        for slot in self.inline.iter_mut().take(self.inline_len) {
            *slot = None;
        }
        self.inline_len = 0;
        self.overflow.clear();
    }

    #[inline]
    fn push(&mut self, entry: ColdEntry<T, M>) {
        if self.inline_len < self.inline.len() {
            if let Some(slot) = self.inline.get_mut(self.inline_len) {
                *slot = Some(entry);
                self.inline_len = self.inline_len.wrapping_add(1);
            }
            return;
        }
        if self.overflow.capacity() == 0 {
            self.overflow.reserve(24);
        }
        self.overflow.push(entry);
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.inline_len == 0 && self.overflow.is_empty()
    }

    #[inline]
    fn iter(&self) -> impl Iterator<Item = &ColdEntry<T, M>> {
        self.inline
            .get(..self.inline_len)
            .unwrap_or(&[])
            .iter()
            .flatten()
            .chain(self.overflow.iter())
    }
}

enum ColdTableScratch<'a, M> {
    Uninit,
    Gsub(ColdScratch<SubstSubtable<'a>, M>),
    Gpos(ColdScratch<PosSubtable<'a>, M>),
}

impl<'a, M> ColdTableScratch<'a, M> {
    #[inline]
    fn gsub_mut(&mut self) -> &mut ColdScratch<SubstSubtable<'a>, M> {
        match self {
            Self::Gsub(s) => {
                s.clear();
                s
            }
            _ => {
                *self = Self::Gsub(ColdScratch::new());
                match self {
                    Self::Gsub(s) => s,
                    _ => unreachable!(),
                }
            }
        }
    }

    #[inline]
    fn gpos_mut(&mut self) -> &mut ColdScratch<PosSubtable<'a>, M> {
        match self {
            Self::Gpos(s) => {
                s.clear();
                s
            }
            _ => {
                *self = Self::Gpos(ColdScratch::new());
                match self {
                    Self::Gpos(s) => s,
                    _ => unreachable!(),
                }
            }
        }
    }
}

#[inline]
fn active_mask_cold<M: ColdMask, const N: usize>(buffer: &Buffer, mask: Mask) -> M {
    let mut active = M::ZERO;
    for (j, &m) in buffer
        .soa
        .masks
        .get(..buffer.len.min(N))
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        if m & mask != 0 {
            active.or_assign(M::bit(j));
        }
    }
    active
}

#[inline]
fn filter_props_mask<M: ColdMask>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    active_mask: M,
    props: u32,
) -> M {
    if props == 0
        || (c.buffer.scratch_flags & scratch::HAS_MARKS == 0
            && props
                & (u32::from(lookup_flag::IGNORE_BASE_GLYPHS)
                    | u32::from(lookup_flag::IGNORE_LIGATURES))
                == 0)
    {
        return active_mask;
    }
    let mut filtered = M::ZERO;
    let mut rem = active_mask;
    while !rem.is_zero() {
        let j = rem.trailing_zeros();
        rem = rem.clear_lsb();
        if c.check_glyph_property(j, props) {
            filtered.or_assign(M::bit(j));
        }
    }
    filtered
}

#[cold]
#[inline(never)]
fn refresh_cold_gsub_scratch<'a, const TRACK_UNSAFE: bool, M: ColdMask, const N: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    raw: Lookup<'a>,
    props: u32,
    scratch: &mut ColdScratch<SubstSubtable<'a>, M>,
    unique_opt: &mut Option<ColdBufferUnique<M, N>>,
) -> (M, bool, bool) {
    let len = c.buffer.len;
    let check_props = props != 0
        && (c.buffer.scratch_flags & scratch::HAS_MARKS != 0
            || props
                & (u32::from(lookup_flag::IGNORE_BASE_GLYPHS)
                    | u32::from(lookup_flag::IGNORE_LIGATURES))
                != 0);
    let mut rem_active = M::ZERO;
    for j in c.buffer.idx..len {
        let m = c.buffer.soa.masks.get(j).copied().unwrap_or(0);
        if m & c.lookup_mask != 0 && (!check_props || c.check_glyph_property(j, props)) {
            rem_active.or_assign(M::bit(j));
        }
    }
    if rem_active.is_zero() {
        return (M::ZERO, false, false);
    }
    if let Some(u) = unique_opt.as_mut() {
        u.invalidate();
    }
    let can_prefilter = !c.buffer.have_separate_output && c.buffer.out_len == c.buffer.idx;
    let cps = c.buffer.soa.codepoints.get(..len).unwrap_or_default();
    let base_addr = c
        .plan
        .layout
        .gsub
        .raw_bytes
        .map_or(0, |b| b.as_ptr().addr());
    collect_cold_gsub_subtables::<TRACK_UNSAFE, M, N>(
        raw,
        base_addr,
        cps,
        rem_active,
        can_prefilter,
        scratch,
        unique_opt,
    )
}

#[allow(clippy::too_many_arguments)]
fn apply_forward_cold_gsub<'a, const TRACK_UNSAFE: bool, M: ColdMask, const N: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    raw: Lookup<'a>,
    index: usize,
    props: u32,
    scratch: &mut ColdScratch<SubstSubtable<'a>, M>,
    unique_opt: &mut Option<ColdBufferUnique<M, N>>,
    mut union_hit_mask: M,
    mut skipped_any: bool,
    mut has_context: bool,
) -> bool {
    c.buffer.prepare_deferred_output();
    let mut ret = false;
    let mut hit_mask_valid = true;
    let mut raw_fallback = false;
    let mut rem = union_hit_mask;
    loop {
        if hit_mask_valid {
            if rem.is_zero() || !c.buffer.successful {
                break;
            }
            let at = rem.trailing_zeros();
            rem = rem.clear_lsb();
            if at >= c.buffer.len {
                break;
            }
            if at < c.buffer.idx {
                continue;
            }
            if !c.buffer.have_output {
                c.buffer.idx = at;
            } else if at > c.buffer.idx && !c.buffer.next_glyphs(at.wrapping_sub(c.buffer.idx)) {
                break;
            }
        } else if !c.buffer.successful || !advance_to_next_match::<false>(c, index, Digest::full())
        {
            break;
        }
        let applied = if raw_fallback {
            apply_raw_lookup_at::<TRACK_UNSAFE>(c, index)
        } else {
            let at = c.buffer.idx;
            let mut ok = false;
            let mut matched_kind = 0u8;
            let mut local_win: Option<NeighborWindow> = None;
            let may_share = has_context && scratch.inline_len > 1;
            for entry in scratch.iter() {
                if hit_mask_valid && (at >= N || entry.hit_mask.and(M::bit(at)).is_zero()) {
                    continue;
                }
                c.subtable_index = Some(entry.pos);
                let win = if may_share
                    && matches!(
                        entry.table,
                        SubstSubtable::Context(_)
                            | SubstSubtable::ChainContext(_)
                            | SubstSubtable::ReverseChainSingle { .. }
                    ) {
                    Some(local_win.get_or_insert_with(NeighborWindow::new))
                } else {
                    None
                };
                let matched = if hit_mask_valid {
                    super::gsub::apply_cold_win::<TRACK_UNSAFE>(c, &entry.table, win)
                } else {
                    super::gsub::apply_covered_win::<TRACK_UNSAFE>(
                        c,
                        &entry.table,
                        Digest::full(),
                        None,
                        None,
                        win,
                    )
                };
                if matched {
                    ok = true;
                    matched_kind = match entry.table {
                        SubstSubtable::Context(_) | SubstSubtable::ChainContext(_) => 2,
                        SubstSubtable::ReverseChainSingle { .. } => 1,
                        _ => 0,
                    };
                    break;
                }
            }
            if matched_kind == 1 {
                hit_mask_valid = false;
            } else if matched_kind == 2 {
                if skipped_any && has_context {
                    if c.buffer.len <= N {
                        let (new_union, new_skipped, new_has_ctx) =
                            refresh_cold_gsub_scratch::<TRACK_UNSAFE, M, N>(
                                c, raw, props, scratch, unique_opt,
                            );
                        union_hit_mask = new_union;
                        rem = union_hit_mask;
                        skipped_any = new_skipped;
                        has_context = new_has_ctx;
                        hit_mask_valid = true;
                    } else {
                        hit_mask_valid = false;
                        raw_fallback = true;
                    }
                } else {
                    hit_mask_valid = false;
                }
            }
            ok
        };
        if applied {
            ret = true;
        } else if !hit_mask_valid {
            let _ = c.buffer.next_glyph();
        }
    }
    c.buffer.sync_with_links(ret);
    ret
}

fn apply_backward_cold_gsub<'a, const TRACK_UNSAFE: bool, M: ColdMask, const N: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    index: usize,
    scratch: &ColdScratch<SubstSubtable<'a>, M>,
    union_hit_mask: M,
    skipped_any: bool,
    has_context: bool,
) -> bool {
    c.buffer.skip_links.reset();
    c.buffer.idx = c.buffer.len.wrapping_sub(1);
    let mut ret = false;
    let mut hit_mask_valid = true;
    let mut raw_fallback = false;
    let mut rem = union_hit_mask;
    loop {
        let should_try = if hit_mask_valid {
            let mut picked = None;
            while !rem.is_zero() {
                let at = N.wrapping_sub(1).wrapping_sub(rem.leading_zeros());
                rem = rem.clear_bit(at);
                if at < c.buffer.len {
                    c.buffer.idx = at;
                    picked = Some(at);
                    break;
                }
            }
            if picked.is_none() {
                break;
            }
            true
        } else {
            let at = c.buffer.idx;
            let mask = c.buffer.soa.masks.get(at).copied().unwrap_or(0);
            mask & c.lookup_mask != 0 && c.check_glyph_property(at, c.lookup_props)
        };
        if should_try {
            let at = c.buffer.idx;
            let applied = if raw_fallback {
                apply_raw_lookup_at::<TRACK_UNSAFE>(c, index)
            } else {
                let mut ok = false;
                let mut local_win: Option<NeighborWindow> = None;
                let may_share = scratch.inline_len > 1;
                for entry in scratch.iter() {
                    if hit_mask_valid && (at >= N || entry.hit_mask.and(M::bit(at)).is_zero()) {
                        continue;
                    }
                    c.subtable_index = Some(entry.pos);
                    let win = if may_share
                        && matches!(
                            entry.table,
                            SubstSubtable::Context(_)
                                | SubstSubtable::ChainContext(_)
                                | SubstSubtable::ReverseChainSingle { .. }
                        ) {
                        Some(local_win.get_or_insert_with(NeighborWindow::new))
                    } else {
                        None
                    };
                    let matched = if hit_mask_valid {
                        super::gsub::apply_cold_win::<TRACK_UNSAFE>(c, &entry.table, win)
                    } else {
                        super::gsub::apply_covered_win::<TRACK_UNSAFE>(
                            c,
                            &entry.table,
                            Digest::full(),
                            None,
                            None,
                            win,
                        )
                    };
                    if matched {
                        ok = true;
                        if matches!(
                            entry.table,
                            SubstSubtable::Context(_) | SubstSubtable::ChainContext(_)
                        ) {
                            hit_mask_valid = false;
                            if skipped_any && has_context {
                                raw_fallback = true;
                            }
                        }
                        break;
                    }
                }
                ok
            };
            ret |= applied;
        }
        if !hit_mask_valid {
            if c.buffer.idx == 0 {
                break;
            }
            c.buffer.idx = c.buffer.idx.wrapping_sub(1);
        }
    }
    c.buffer.idx = 0;
    ret
}

fn apply_forward_cold_gpos<'a, const TRACK_UNSAFE: bool, M: ColdMask>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    scratch: &ColdScratch<PosSubtable<'a>, M>,
    union_hit_mask: M,
) -> bool {
    c.buffer.idx = 0;
    let mut ret = false;
    let mut rem = union_hit_mask;
    while !rem.is_zero() && c.buffer.successful {
        let at = rem.trailing_zeros();
        rem = rem.clear_lsb();
        if at >= c.buffer.len {
            break;
        }
        if at < c.buffer.idx {
            continue;
        }
        c.buffer.idx = at;
        let bit = M::bit(at);
        let mut applied = false;
        let mut local_win: Option<NeighborWindow> = None;
        let may_share = scratch.inline_len > 1;
        for entry in scratch.iter() {
            if entry.hit_mask.and(bit).is_zero() {
                continue;
            }
            c.subtable_index = Some(entry.pos);
            let win = if may_share
                && matches!(
                    entry.table,
                    PosSubtable::Context(_) | PosSubtable::ChainContext(_)
                ) {
                Some(local_win.get_or_insert_with(NeighborWindow::new))
            } else {
                None
            };
            if super::gpos::apply_cold_win::<TRACK_UNSAFE>(c, &entry.table, win) {
                applied = true;
                break;
            }
        }
        if applied {
            ret = true;
        }
    }
    if c.buffer.successful {
        c.buffer.idx = c.buffer.len;
    }
    ret
}

#[cfg(test)]
enum ChainFmt3Primary<'a> {
    Cov(Coverage<'a>),
    ExceedsLen,
    None,
}

#[cfg(test)]
fn chain_fmt3_primary_coverage_within<'a>(data: &'a [u8], max_len: usize) -> ChainFmt3Primary<'a> {
    match chain_fmt3_raw(data, max_len) {
        ChainFmt3Raw::Fmt3 { inp, .. } => {
            let &[a, b] = inp.first_chunk::<2>().unwrap_or(&[0, 0]);
            let cov_off = usize::from(u16::from_be_bytes([a, b]));
            let cov = if cov_off != 0 {
                data.get(cov_off..)
                    .and_then(|d| Coverage::new(d).ok())
                    .unwrap_or(Coverage::empty())
            } else {
                Coverage::empty()
            };
            ChainFmt3Primary::Cov(cov)
        }
        ChainFmt3Raw::Other(cov) => ChainFmt3Primary::Cov(cov),
        ChainFmt3Raw::ExceedsLen => ChainFmt3Primary::ExceedsLen,
        ChainFmt3Raw::None => ChainFmt3Primary::None,
    }
}

enum ChainFmt3Raw<'a> {
    Fmt3 {
        bt: &'a [u8],
        inp: &'a [u8],
        la: &'a [u8],
    },
    Other(Coverage<'a>),
    ExceedsLen,
    None,
}

#[inline]
fn chain_fmt3_raw<'a>(data: &'a [u8], max_len: usize) -> ChainFmt3Raw<'a> {
    let Some((&[f0, f1, b0, b1], rest)) = data.split_first_chunk::<4>() else {
        return match ChainedSequenceContext::primary_coverage(data) {
            Some(cov) => ChainFmt3Raw::Other(cov),
            None => ChainFmt3Raw::None,
        };
    };
    if u16::from_be_bytes([f0, f1]) != 3 {
        return match ChainedSequenceContext::primary_coverage(data) {
            Some(cov) => ChainFmt3Raw::Other(cov),
            None => ChainFmt3Raw::None,
        };
    }
    let bt_count = usize::from(u16::from_be_bytes([b0, b1]));
    let bt_bytes = bt_count.saturating_mul(2);
    let Some((bt, rest)) = rest.split_at_checked(bt_bytes) else {
        return ChainFmt3Raw::None;
    };
    let Some((&[i0, i1], rest)) = rest.split_first_chunk::<2>() else {
        return ChainFmt3Raw::None;
    };
    let in_count = usize::from(u16::from_be_bytes([i0, i1]));
    if in_count == 0 {
        return ChainFmt3Raw::None;
    }
    let in_bytes = in_count.saturating_mul(2);
    let Some((inp, rest)) = rest.split_at_checked(in_bytes) else {
        return ChainFmt3Raw::None;
    };
    let Some((&[l0, l1], rest)) = rest.split_first_chunk::<2>() else {
        return ChainFmt3Raw::None;
    };
    let la_count = usize::from(u16::from_be_bytes([l0, l1]));
    let la_bytes = la_count.saturating_mul(2);
    let Some((la, rest)) = rest.split_at_checked(la_bytes) else {
        return ChainFmt3Raw::None;
    };
    let Some((&[r0, r1], rest)) = rest.split_first_chunk::<2>() else {
        return ChainFmt3Raw::None;
    };
    let rec_bytes = usize::from(u16::from_be_bytes([r0, r1])).saturating_mul(4);
    if rest.len() < rec_bytes {
        return ChainFmt3Raw::None;
    }
    if bt_count >= max_len
        || bt_count.saturating_add(in_count) > max_len
        || bt_count.saturating_add(in_count).saturating_add(la_count) > max_len
    {
        return ChainFmt3Raw::ExceedsLen;
    }
    ChainFmt3Raw::Fmt3 { bt, inp, la }
}

fn collect_cold_gsub_subtables<'a, const TRACK_UNSAFE: bool, M: ColdMask, const N: usize>(
    raw: Lookup<'a>,
    base_addr: usize,
    cps: &[u32],
    active_props: M,
    can_prefilter: bool,
    scratch: &mut ColdScratch<SubstSubtable<'a>, M>,
    unique_opt: &mut Option<ColdBufferUnique<M, N>>,
) -> (M, bool, bool) {
    scratch.clear();
    let num_subtables = raw.num_subtables();
    let raw_ty = raw.lookup_type();
    let is_ext = raw_ty == gsub_view::EXTENSION;
    let glyphs = ColdGlyphs::from_active(cps, active_props, unique_opt);
    let mut skipped_any = false;
    let mut has_context = false;
    let mut union_hit_mask = M::ZERO;
    let mut pos = 0usize;
    for k in 0..num_subtables {
        let (eff_type, sub_slice) = if !is_ext {
            let Some(s) = raw.subtable_data(k) else {
                continue;
            };
            (raw_ty, s)
        } else {
            let Ok(pair) = gsub_view::unwrapped_subtable(&raw, k) else {
                continue;
            };
            pair
        };
        if !TRACK_UNSAFE && can_prefilter && eff_type == gsub_view::CHAIN_CONTEXT {
            match chain_fmt3_raw(sub_slice, cps.len()) {
                ChainFmt3Raw::Fmt3 { bt, inp, la } => {
                    let in_chunks = inp.as_chunks::<2>().0;
                    let first_off = in_chunks
                        .first()
                        .map_or(0, |&b| usize::from(u16::from_be_bytes(b)));
                    let primary_hit = if first_off != 0
                        && let Some(cov_data) = sub_slice.get(first_off..)
                    {
                        glyphs.hit_mask_raw(cov_data, base_addr, unique_opt)
                    } else {
                        M::ZERO
                    };
                    let hit_mask = if primary_hit.is_zero() {
                        M::ZERO
                    } else {
                        prefilter_cold_chain_fmt3_raw(
                            cps,
                            sub_slice,
                            base_addr,
                            unique_opt,
                            primary_hit,
                            bt.as_chunks::<2>().0,
                            in_chunks,
                            la.as_chunks::<2>().0,
                        )
                    };
                    if hit_mask.is_zero() {
                        skipped_any = true;
                    } else {
                        let Ok(table) = gsub_view::parse(eff_type, sub_slice) else {
                            continue;
                        };
                        has_context = true;
                        union_hit_mask.or_assign(hit_mask);
                        scratch.push(ColdEntry {
                            pos,
                            table,
                            hit_mask,
                        });
                    }
                    pos = pos.wrapping_add(1);
                    continue;
                }
                ChainFmt3Raw::Other(cov) => {
                    let hit_mask = glyphs.hit_mask(&cov, base_addr, unique_opt);
                    if !hit_mask.is_zero() {
                        let Ok(table) = gsub_view::parse(eff_type, sub_slice) else {
                            continue;
                        };
                        has_context = true;
                        union_hit_mask.or_assign(hit_mask);
                        scratch.push(ColdEntry {
                            pos,
                            table,
                            hit_mask,
                        });
                    } else {
                        skipped_any = true;
                    }
                    pos = pos.wrapping_add(1);
                    continue;
                }
                ChainFmt3Raw::ExceedsLen => {
                    skipped_any = true;
                    pos = pos.wrapping_add(1);
                    continue;
                }
                ChainFmt3Raw::None => continue,
            }
        }
        let Some(cov) = gsub_view::primary_coverage(eff_type, sub_slice) else {
            continue;
        };
        let hit_mask = glyphs.hit_mask(&cov, base_addr, unique_opt);
        if !hit_mask.is_zero() {
            let Ok(table) = gsub_view::parse(eff_type, sub_slice) else {
                continue;
            };
            let hit_mask = if !TRACK_UNSAFE && can_prefilter {
                match &table {
                    SubstSubtable::Context(SequenceContext::Coverages { coverages, .. }) => {
                        prefilter_cold_chain_parts(
                            cps,
                            base_addr,
                            unique_opt,
                            hit_mask,
                            None,
                            Some((*coverages, 1)),
                            None,
                        )
                    }
                    SubstSubtable::ChainContext(ChainedSequenceContext::Coverages {
                        backtrack,
                        input,
                        lookahead,
                        ..
                    }) => prefilter_cold_chain_parts(
                        cps,
                        base_addr,
                        unique_opt,
                        hit_mask,
                        Some(*backtrack),
                        Some((*input, 1)),
                        Some(*lookahead),
                    ),
                    _ => hit_mask,
                }
            } else {
                hit_mask
            };
            if hit_mask.is_zero() {
                skipped_any = true;
                pos = pos.wrapping_add(1);
                continue;
            }
            has_context |= matches!(
                table,
                SubstSubtable::Context(_) | SubstSubtable::ChainContext(_)
            );
            union_hit_mask.or_assign(hit_mask);
            scratch.push(ColdEntry {
                pos,
                table,
                hit_mask,
            });
        } else {
            skipped_any = true;
        }
        pos = pos.wrapping_add(1);
    }
    (union_hit_mask, skipped_any, has_context)
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_cold_gsub_lookup<'a, const TRACK_UNSAFE: bool, M: ColdMask, const N: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    raw: Lookup<'a>,
    index: usize,
    lookup_mask: Mask,
    auto_zwj: bool,
    auto_zwnj: bool,
    random: bool,
    per_syllable: bool,
    active_mask: M,
    scratch: &mut ColdScratch<SubstSubtable<'a>, M>,
    unique_opt: &mut Option<ColdBufferUnique<M, N>>,
) -> bool {
    let num_subtables = raw.num_subtables();
    if num_subtables == 0 {
        return false;
    }
    let props = raw_lookup_props(raw);
    let active_props = filter_props_mask(c, active_mask, props);
    if active_props.is_zero() {
        return false;
    }
    let len = c.buffer.len.min(N);
    let cps = c.buffer.soa.codepoints.get(..len).unwrap_or_default();
    let base_addr = c
        .plan
        .layout
        .gsub
        .raw_bytes
        .map_or(0, |b| b.as_ptr().addr());
    let (union_hit_mask, skipped_any, has_context) =
        collect_cold_gsub_subtables::<TRACK_UNSAFE, M, N>(
            raw,
            base_addr,
            cps,
            active_props,
            true,
            scratch,
            unique_opt,
        );
    if scratch.is_empty() {
        return false;
    }
    let reverse = raw.effective_type(gsub_view::EXTENSION) == gsub_view::REVERSE_CHAIN_SINGLE;
    c.lookup_index = index;
    c.set_lookup_mask(lookup_mask);
    c.auto_zwj = auto_zwj;
    c.auto_zwnj = auto_zwnj;
    c.random = random;
    c.per_syllable = per_syllable;
    c.set_lookup_props(props);
    if c.buffer.len == 0 || c.lookup_mask == 0 {
        return false;
    }
    if !reverse {
        apply_forward_cold_gsub::<TRACK_UNSAFE, M, N>(
            c,
            raw,
            index,
            props,
            scratch,
            unique_opt,
            union_hit_mask,
            skipped_any,
            has_context,
        )
    } else {
        apply_backward_cold_gsub::<TRACK_UNSAFE, M, N>(
            c,
            index,
            scratch,
            union_hit_mask,
            skipped_any,
            has_context,
        )
    }
}

#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_cold_gpos_lookup<'a, const TRACK_UNSAFE: bool, M: ColdMask, const N: usize>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    raw: Lookup<'a>,
    index: usize,
    lookup_mask: Mask,
    auto_zwj: bool,
    auto_zwnj: bool,
    random: bool,
    per_syllable: bool,
    active_mask: M,
    scratch: &mut ColdScratch<PosSubtable<'a>, M>,
    unique_opt: &mut Option<ColdBufferUnique<M, N>>,
) {
    let num_subtables = raw.num_subtables();
    if num_subtables == 0 {
        return;
    }
    let props = raw_lookup_props(raw);
    let active_props = filter_props_mask(c, active_mask, props);
    if active_props.is_zero() {
        return;
    }
    scratch.clear();
    let raw_ty = raw.lookup_type();
    let is_ext = raw_ty == gpos_view::EXTENSION;
    let len = c.buffer.len.min(N);
    let cps = c.buffer.soa.codepoints.get(..len).unwrap_or_default();
    let base_addr = c
        .plan
        .layout
        .gpos
        .raw_bytes
        .map_or(0, |b| b.as_ptr().addr());
    let glyphs = ColdGlyphs::from_active(cps, active_props, unique_opt);
    let mut union_hit_mask = M::ZERO;
    let mut pos = 0usize;
    for k in 0..num_subtables {
        let (eff_type, sub_slice) = if !is_ext {
            let Some(s) = raw.subtable_data(k) else {
                continue;
            };
            (raw_ty, s)
        } else {
            let Ok(pair) = gpos_view::unwrapped_subtable(&raw, k) else {
                continue;
            };
            pair
        };
        if !TRACK_UNSAFE && eff_type == gpos_view::CHAIN_CONTEXT {
            match chain_fmt3_raw(sub_slice, cps.len()) {
                ChainFmt3Raw::Fmt3 { bt, inp, la } => {
                    let in_chunks = inp.as_chunks::<2>().0;
                    let first_off = in_chunks
                        .first()
                        .map_or(0, |&b| usize::from(u16::from_be_bytes(b)));
                    let primary_hit = if first_off != 0
                        && let Some(cov_data) = sub_slice.get(first_off..)
                    {
                        glyphs.hit_mask_raw(cov_data, base_addr, unique_opt)
                    } else {
                        M::ZERO
                    };
                    let hit_mask = if primary_hit.is_zero() {
                        M::ZERO
                    } else {
                        prefilter_cold_chain_fmt3_raw(
                            cps,
                            sub_slice,
                            base_addr,
                            unique_opt,
                            primary_hit,
                            bt.as_chunks::<2>().0,
                            in_chunks,
                            la.as_chunks::<2>().0,
                        )
                    };
                    if !hit_mask.is_zero() {
                        let Ok(table) = gpos_view::parse(eff_type, sub_slice) else {
                            continue;
                        };
                        union_hit_mask.or_assign(hit_mask);
                        scratch.push(ColdEntry {
                            pos,
                            table,
                            hit_mask,
                        });
                    }
                    pos = pos.wrapping_add(1);
                    continue;
                }
                ChainFmt3Raw::Other(cov) => {
                    let hit_mask = glyphs.hit_mask(&cov, base_addr, unique_opt);
                    if !hit_mask.is_zero() {
                        let Ok(table) = gpos_view::parse(eff_type, sub_slice) else {
                            continue;
                        };
                        union_hit_mask.or_assign(hit_mask);
                        scratch.push(ColdEntry {
                            pos,
                            table,
                            hit_mask,
                        });
                    }
                    pos = pos.wrapping_add(1);
                    continue;
                }
                ChainFmt3Raw::ExceedsLen => {
                    pos = pos.wrapping_add(1);
                    continue;
                }
                ChainFmt3Raw::None => continue,
            }
        }
        let Some(cov) = gpos_view::primary_coverage(eff_type, sub_slice) else {
            continue;
        };
        let hit_mask = glyphs.hit_mask(&cov, base_addr, unique_opt);
        if !hit_mask.is_zero() {
            let Ok(table) = gpos_view::parse(eff_type, sub_slice) else {
                continue;
            };
            let hit_mask = if !TRACK_UNSAFE {
                match &table {
                    PosSubtable::Context(SequenceContext::Coverages { coverages, .. }) => {
                        prefilter_cold_chain_parts(
                            cps,
                            base_addr,
                            unique_opt,
                            hit_mask,
                            None,
                            Some((*coverages, 1)),
                            None,
                        )
                    }
                    PosSubtable::ChainContext(ChainedSequenceContext::Coverages {
                        backtrack,
                        input,
                        lookahead,
                        ..
                    }) => prefilter_cold_chain_parts(
                        cps,
                        base_addr,
                        unique_opt,
                        hit_mask,
                        Some(*backtrack),
                        Some((*input, 1)),
                        Some(*lookahead),
                    ),
                    _ => hit_mask,
                }
            } else {
                hit_mask
            };
            if hit_mask.is_zero() {
                pos = pos.wrapping_add(1);
                continue;
            }
            union_hit_mask.or_assign(hit_mask);
            scratch.push(ColdEntry {
                pos,
                table,
                hit_mask,
            });
        }
        pos = pos.wrapping_add(1);
    }
    if scratch.is_empty() {
        return;
    }
    c.lookup_index = index;
    c.set_lookup_mask(lookup_mask);
    c.auto_zwj = auto_zwj;
    c.auto_zwnj = auto_zwnj;
    c.random = random;
    c.per_syllable = per_syllable;
    c.set_lookup_props(props);
    if c.buffer.len == 0 || c.lookup_mask == 0 {
        return;
    }
    apply_forward_cold_gpos::<TRACK_UNSAFE, M>(c, scratch, union_hit_mask);
}

/// A buffer's first run shorter than this is applied without the tables
/// that later runs repay: which lookups start at a glyph, the rules by
/// neighbour, and the sets of contexts and pairs.
const WARM_RUN: usize = 128;

#[inline(never)]
fn skip_gpos_short<const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    lc: &mut LazyLayoutCache,
    soa: &crate::buffer::SoaColumns,
    stages: &[super::map::StageMap],
    lookups: &[super::map::LookupMap],
    len: usize,
) -> bool {
    if !stages.iter().all(|s| s.pause.is_none()) {
        return false;
    }
    if len == 0 {
        return true;
    }
    if TRACK_UNSAFE {
        return false;
    }
    let mask0 = soa.masks.first().copied().unwrap_or(0);
    for lookup in lookups {
        if (mask0 & lookup.mask) == 0 {
            continue;
        }
        let idx = usize::from(lookup.index);
        if idx >= 64 {
            return false;
        }
        let bit = 1u64 << idx;
        if (lc.gpos_len1_known & bit) == 0 {
            lc.gpos_len1_known |= bit;
            if matches!(
                plan.layout
                    .gpos
                    .raw_lookup(idx)
                    .map(|l| l.effective_type(gpos_view::EXTENSION)),
                Some(gpos_view::SINGLE | gpos_view::CONTEXT | gpos_view::CHAIN_CONTEXT)
            ) {
                lc.gpos_len1_possible |= bit;
            }
        }
        if (lc.gpos_len1_possible & bit) != 0 {
            return false;
        }
    }
    true
}

#[inline]
fn hebrew_gsub_non_intersecting(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    lookups: &[super::map::LookupMap],
) -> bool {
    let warm = buffer.shape_count > 0 || buffer.len >= WARM_RUN;
    let Some(lc) = buffer.lazy_cache.as_deref_mut() else {
        return false;
    };
    lc.warm |= warm;
    if lookups.is_empty() {
        return true;
    }
    let mut key = [u16::MAX; 4];
    for (dst, lookup) in key.iter_mut().zip(lookups.iter()) {
        *dst = lookup.index;
    }
    let key_len = u8::try_from(lookups.len()).unwrap_or(0);
    let union_digest = match lc.hebrew_gsub_union {
        Some((cached_key, cached_len, digest)) if cached_key == key && cached_len == key_len => {
            digest
        }
        _ => {
            let mut d = crate::digest::Digest::default();
            for lookup in lookups {
                if let Some(entry) =
                    ensure_lazy_gsub_entry(plan, Some(lc), usize::from(lookup.index))
                {
                    d.union(&entry.digest);
                }
            }
            lc.hebrew_gsub_union = Some((key, key_len, d));
            d
        }
    };
    !union_digest.may_intersect(&buffer.digest)
}

/// `hb_ot_map_t::apply`: the lookups of every stage of `table`, with the
/// pauses between stages.
pub(crate) fn apply_map<const TRACK_UNSAFE: bool>(
    table: usize,
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    let (Some(stages), Some(lookups)) = (plan.map.stages.get(table), plan.map.lookups.get(table))
    else {
        return;
    };
    let use_lazy = ensure_buffer_lazy_cache(plan, buffer);
    if use_lazy
        && table == GSUB
        && plan.shaper == crate::plan::Shaper::Hebrew
        && lookups.len() <= 4
        && !plan.fast_caps.has_range_user_features
        && !plan.map.has_pause.get(GSUB).copied().unwrap_or(false)
        && hebrew_gsub_non_intersecting(plan, buffer, lookups)
    {
        return;
    }
    buffer.skip_links.reset();
    if use_lazy {
        let warm = buffer.shape_count > 0 || buffer.len >= WARM_RUN;
        let len = buffer.len;
        let soa = &buffer.soa;
        if let Some(lc) = buffer.lazy_cache.as_deref_mut() {
            lc.warm |= warm;
            if lc.warm {
                if (!lc.candidates.is_ready() || !lc.rules.is_ready())
                    && (lc.make_room_seq != buffer.shape_count || buffer.shape_count == u32::MAX)
                {
                    lc.make_room_seq = buffer.shape_count;
                    lc.candidates.make_room();
                    lc.rules.make_room();
                }
                if len >= 64 {
                    let has_pause = plan.map.has_pause.get(table).copied().unwrap_or(false);
                    let slot_idx = usize::from(table != GSUB);
                    if (stages.len() > 1 || has_pause)
                        && lc
                            .present_ops_key
                            .get(slot_idx)
                            .copied()
                            .flatten()
                            .is_none()
                    {
                        let count = if table == GSUB {
                            plan.layout.gsub.lookup_count()
                        } else {
                            plan.layout.gpos.lookup_count()
                        };
                        let key = super::map::OpsKey {
                            layout_serial: plan.layout.font_serial,
                            table: u8::try_from(table).unwrap_or(u8::MAX),
                            shaper: plan.shaper as u8,
                            ops_sig: plan.map.ops_sig.get(table).copied().unwrap_or(0),
                            stages_len: stages.len(),
                            lookups_len: lookups.len(),
                        };
                        if let Some(ops) = lc.present_ops.get_mut(slot_idx) {
                            super::map::compile_present_ops_into(stages, lookups, count, ops);
                        }
                        if let Some(k) = lc.present_ops_key.get_mut(slot_idx) {
                            *k = Some(key);
                        }
                    }
                }
            } else if len >= 64 {
                // Warmup lines >= 64 establish capacity so subsequent short runs allocate zero.
                let words = plan.map.lookup_bits.get(table).map_or(0, |bits| bits.len());
                let words = words.checked_div(stages.len().wrapping_add(1)).unwrap_or(0);
                lc.candidates.reserve();
                lc.rules.reserve();
                if let Some(g) = lc.glyph_lookups.get_mut(table) {
                    g.reserve(words);
                }
                lc.present.reserve(words);
                lc.row.reserve(words);
                lc.column.reserve(len);
                if lc.subtables.capacity() == 0 && (!lc.gsub.is_empty() || !lc.gpos.is_empty()) {
                    lc.subtables.reserve(64);
                }
                let has_pause = plan.map.has_pause.get(table).copied().unwrap_or(false);
                if stages.len() > 1 || has_pause {
                    let slot_idx = usize::from(table != GSUB);
                    if let Some(ops) = lc.present_ops.get_mut(slot_idx) {
                        let max_ops = lookups
                            .len()
                            .saturating_add(stages.iter().filter(|s| s.pause.is_some()).count());
                        if ops.capacity() < max_ops {
                            ops.reserve(max_ops.saturating_sub(ops.len()));
                        }
                    }
                }
            }
            if table == GPOS
                && lc.warm
                && len <= 1
                && skip_gpos_short::<TRACK_UNSAFE>(plan, lc, soa, stages, lookups, len)
            {
                return;
            }
        }
        if buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm) {
            if table == GSUB && len <= SHORT_WARM_LIMIT && plan.fast_caps.short_warm_gsub {
                apply_short_warm_gsub_inner::<TRACK_UNSAFE>(
                    plan,
                    font,
                    buffer,
                    stages,
                    lookups,
                    Some(plan.map.has_pause.get(GSUB).copied().unwrap_or(false)),
                );
                return;
            }
            if collect_present(plan, table, buffer) {
                apply_present::<TRACK_UNSAFE>(table, plan, font, buffer);
                return;
            }
        }
    }
    if use_lazy
        && table == GPOS
        && let Some(lc) = buffer.lazy_cache.as_deref_mut()
    {
        lc.pairs.bind(
            font.font.serial(),
            [font.x_scale(), font.y_scale()],
            [font.scale.x_ppem, font.scale.y_ppem],
            font.instance.location().coords_normalized(),
        );
    }
    apply_map_fallback::<TRACK_UNSAFE>(table, plan, font, buffer, use_lazy);
}

#[cold]
#[inline(never)]
fn apply_map_fallback<const TRACK_UNSAFE: bool>(
    table: usize,
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    use_lazy: bool,
) {
    let is_warm = buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm);
    if !is_warm && buffer.len > COLD_SMALL_LIMIT && buffer.len < WARM_RUN {
        apply_map_fallback_cold::<TRACK_UNSAFE, u128, 128>(
            table, plan, font, buffer, use_lazy, 0, 0,
        );
    } else {
        apply_map_fallback_cold::<TRACK_UNSAFE, u32, 32>(table, plan, font, buffer, use_lazy, 0, 0);
    }
}

#[inline(always)]
fn buffer_mask_pair(buffer: &Buffer) -> (u32, u32) {
    let Some(masks) = buffer.soa.masks.get(..buffer.len) else {
        return (0, 0);
    };
    let Some((&first, rest)) = masks.split_first() else {
        return (0, 0);
    };
    let mut or = first;
    let mut and = first;
    for &m in rest {
        or |= m;
        and &= m;
    }
    (or, and)
}

#[cold]
#[inline(never)]
#[allow(clippy::too_many_arguments)]
fn apply_map_fallback_cold<const TRACK_UNSAFE: bool, M: ColdMask, const N: usize>(
    table: usize,
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    use_lazy: bool,
    start_stage: usize,
    start_lookup: usize,
) {
    let (Some(stages), Some(lookups)) = (plan.map.stages.get(table), plan.map.lookups.get(table))
    else {
        return;
    };
    let mut cold_scratch: ColdTableScratch<'_, M> = ColdTableScratch::Uninit;
    let mut cold_unique: Option<ColdBufferUnique<M, N>> = None;
    let mut is_warm = buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm);
    let mut i = start_lookup;
    let mut handoff: Option<(usize, usize)> = None;
    let (mut buf_or, mut buf_and) = buffer_mask_pair(buffer);
    'stages: for (stage_idx, stage) in stages.iter().enumerate().skip(start_stage) {
        {
            let mut c = ApplyContext::new(table, plan, font, buffer);
            while i < stage.last_lookup {
                let lookup_pos = i;
                let Some(lookup) = lookups.get(i) else { break };
                i = i.wrapping_add(1);
                if (buf_or & lookup.mask) == 0 {
                    continue;
                }
                let index = usize::from(lookup.index);
                let (props, reverse, digest, mut digest_second, mut accel_built) = if table == GSUB
                {
                    if let Some(accel) = plan.layout.gsub.lookup(index) {
                        (
                            accel.props,
                            accel.reverse,
                            accel.digest,
                            accel.digest_second,
                            true,
                        )
                    } else if use_lazy {
                        let cached = c
                            .buffer
                            .lazy_cache
                            .as_deref()
                            .and_then(|lc| lc.gsub.get(index).and_then(Option::as_ref))
                            .map(|entry| {
                                (
                                    entry.props,
                                    entry.reverse,
                                    entry.digest,
                                    entry.digest_second,
                                    entry.accel_built,
                                )
                            });
                        if let Some(tuple) = cached {
                            tuple
                        } else {
                            if !is_warm {
                                let len = c.buffer.len;
                                if len <= N {
                                    let active_mask = if (buf_and & lookup.mask) != 0 {
                                        M::range_mask(0, len)
                                    } else {
                                        active_mask_cold::<M, N>(c.buffer, lookup.mask)
                                    };
                                    if active_mask.is_zero() {
                                        continue;
                                    }
                                    let Some(raw) = plan.layout.gsub.raw_lookup(index) else {
                                        continue;
                                    };
                                    if apply_cold_gsub_lookup::<TRACK_UNSAFE, M, N>(
                                        &mut c,
                                        raw,
                                        index,
                                        lookup.mask,
                                        lookup.auto_zwj,
                                        lookup.auto_zwnj,
                                        lookup.random,
                                        lookup.per_syllable,
                                        active_mask,
                                        cold_scratch.gsub_mut(),
                                        &mut cold_unique,
                                    ) {
                                        if let Some(u) = cold_unique.as_mut() {
                                            u.invalidate();
                                        }
                                        (buf_or, buf_and) = buffer_mask_pair(c.buffer);
                                    }
                                    continue;
                                }
                                if N == 32 && len <= 128 {
                                    handoff = Some((stage_idx, lookup_pos));
                                    break 'stages;
                                }
                                if len >= WARM_RUN
                                    && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
                                {
                                    lc.warm = true;
                                    lc.make_room_seq = c.buffer.shape_count;
                                    is_warm = true;
                                }
                            }
                            let Some(entry) = ensure_lazy_gsub_entry(
                                plan,
                                c.buffer.lazy_cache.as_deref_mut(),
                                index,
                            ) else {
                                continue;
                            };
                            (
                                entry.props,
                                entry.reverse,
                                entry.digest,
                                entry.digest_second,
                                entry.accel_built,
                            )
                        }
                    } else if c.buffer.len <= N {
                        let active_mask = if (buf_and & lookup.mask) != 0 {
                            M::range_mask(0, c.buffer.len)
                        } else {
                            active_mask_cold::<M, N>(c.buffer, lookup.mask)
                        };
                        if active_mask.is_zero() {
                            continue;
                        }
                        let Some(raw) = plan.layout.gsub.raw_lookup(index) else {
                            continue;
                        };
                        if apply_cold_gsub_lookup::<TRACK_UNSAFE, M, N>(
                            &mut c,
                            raw,
                            index,
                            lookup.mask,
                            lookup.auto_zwj,
                            lookup.auto_zwnj,
                            lookup.random,
                            lookup.per_syllable,
                            active_mask,
                            cold_scratch.gsub_mut(),
                            &mut cold_unique,
                        ) {
                            if let Some(u) = cold_unique.as_mut() {
                                u.invalidate();
                            }
                            (buf_or, buf_and) = buffer_mask_pair(c.buffer);
                        }
                        continue;
                    } else {
                        let len = c.buffer.len;
                        if N == 32 && !is_warm && len <= 128 {
                            handoff = Some((stage_idx, lookup_pos));
                            break 'stages;
                        }
                        let Some(raw) = plan.layout.gsub.raw_lookup(index) else {
                            continue;
                        };
                        let props = raw_lookup_props(raw);
                        let rev = raw.effective_type(gsub_view::EXTENSION)
                            == gsub_view::REVERSE_CHAIN_SINGLE;
                        (props, rev, Digest::full(), Digest::full(), true)
                    }
                } else if let Some(accel) = plan.layout.gpos.lookup(index) {
                    (accel.props, false, accel.digest, accel.digest_second, true)
                } else if use_lazy {
                    let cached = c
                        .buffer
                        .lazy_cache
                        .as_deref()
                        .and_then(|lc| lc.gpos.get(index).and_then(Option::as_ref))
                        .map(|entry| {
                            (
                                entry.props,
                                false,
                                entry.digest,
                                entry.digest_second,
                                entry.accel_built,
                            )
                        });
                    if let Some(tuple) = cached {
                        tuple
                    } else {
                        if !is_warm {
                            let len = c.buffer.len;
                            if len <= N {
                                let active_mask = if (buf_and & lookup.mask) != 0 {
                                    M::range_mask(0, len)
                                } else {
                                    active_mask_cold::<M, N>(c.buffer, lookup.mask)
                                };
                                if active_mask.is_zero() {
                                    continue;
                                }
                                let Some(raw) = plan.layout.gpos.raw_lookup(index) else {
                                    continue;
                                };
                                apply_cold_gpos_lookup::<TRACK_UNSAFE, M, N>(
                                    &mut c,
                                    raw,
                                    index,
                                    lookup.mask,
                                    lookup.auto_zwj,
                                    lookup.auto_zwnj,
                                    lookup.random,
                                    lookup.per_syllable,
                                    active_mask,
                                    cold_scratch.gpos_mut(),
                                    &mut cold_unique,
                                );
                                continue;
                            }
                        }
                        let Some(entry) =
                            ensure_lazy_gpos_entry(plan, c.buffer.lazy_cache.as_deref_mut(), index)
                        else {
                            continue;
                        };
                        (
                            entry.props,
                            false,
                            entry.digest,
                            entry.digest_second,
                            entry.accel_built,
                        )
                    }
                } else if c.buffer.len <= N {
                    let active_mask = if (buf_and & lookup.mask) != 0 {
                        M::range_mask(0, c.buffer.len)
                    } else {
                        active_mask_cold::<M, N>(c.buffer, lookup.mask)
                    };
                    if active_mask.is_zero() {
                        continue;
                    }
                    let Some(raw) = plan.layout.gpos.raw_lookup(index) else {
                        continue;
                    };
                    apply_cold_gpos_lookup::<TRACK_UNSAFE, M, N>(
                        &mut c,
                        raw,
                        index,
                        lookup.mask,
                        lookup.auto_zwj,
                        lookup.auto_zwnj,
                        lookup.random,
                        lookup.per_syllable,
                        active_mask,
                        cold_scratch.gpos_mut(),
                        &mut cold_unique,
                    );
                    continue;
                } else {
                    let Some(raw) = plan.layout.gpos.raw_lookup(index) else {
                        continue;
                    };
                    (
                        raw_lookup_props(raw),
                        false,
                        Digest::full(),
                        Digest::full(),
                        true,
                    )
                };
                if !digest.may_intersect(&c.buffer.digest) {
                    continue;
                }
                if use_lazy
                    && !accel_built
                    && let Some(lc) = c.buffer.lazy_cache.as_deref_mut()
                    && let Some(built) = ensure_lazy_lookup_accel(plan, lc, table, index)
                {
                    digest_second = built.digest_second;
                    accel_built = built.accel_built;
                }
                let _ = accel_built;
                if !TRACK_UNSAFE && !digest_second.may_intersect(&c.buffer.digest) {
                    continue;
                }
                c.lookup_index = index;
                c.set_lookup_mask(lookup.mask);
                c.auto_zwj = lookup.auto_zwj;
                c.auto_zwnj = lookup.auto_zwnj;
                c.random = lookup.random;
                c.per_syllable = lookup.per_syllable;
                let applied_str = if table == GSUB {
                    apply_string::<TRACK_UNSAFE, false, false>(
                        &mut c, index, props, reverse, digest, None,
                    )
                } else {
                    apply_string::<TRACK_UNSAFE, false, true>(
                        &mut c, index, props, reverse, digest, None,
                    )
                };
                if applied_str && table == GSUB {
                    if let Some(u) = cold_unique.as_mut() {
                        u.invalidate();
                    }
                    (buf_or, buf_and) = buffer_mask_pair(c.buffer);
                }
            }
        }
        if let Some(pause) = stage.pause {
            if pause(plan, font, buffer) {
                buffer.update_digest();
            }
            if let Some(u) = cold_unique.as_mut() {
                u.invalidate();
            }
            (buf_or, buf_and) = buffer_mask_pair(buffer);
        }
    }
    if let Some((next_stage, next_lookup)) = handoff {
        apply_map_fallback_cold::<TRACK_UNSAFE, u128, 128>(
            table,
            plan,
            font,
            buffer,
            use_lazy,
            next_stage,
            next_lookup,
        );
    }
}

#[cfg(test)]
mod class_cache_tests {
    use super::*;

    #[test]
    fn adr0120_i1_class_cache_matches_ranges_and_isolates_colliding_keys()
    -> Result<(), &'static str> {
        let first = [0, 2, 0, 1, 0, 4, 0, 7, 0, 3, 0];
        let second = [0, 4, 0, 0, 1, 0, 0, 4, 0, 0, 7, 0, 6];
        let short = ClassDef::new(&first[..10]).map_err(|_| "short format 2 fixture")?;
        let full = ClassDef::new(&first).map_err(|_| "full format 2 fixture")?;
        let wide = ClassDef::new(&second).map_err(|_| "format 4 fixture")?;
        let mut cache = ClassCache::new();
        for class in [short, full, wide] {
            for glyph in (3..=8).map(GlyphId) {
                assert_eq!(cache.get(class, glyph), class.get(glyph));
                assert_eq!(cache.get(class, glyph), class.get(glyph));
            }
        }
        assert_eq!(cache.get(full, GlyphId(4)), 3);
        let (idx, key) = cache
            .0
            .iter()
            .enumerate()
            .find_map(|(i, slot)| {
                let (key, _) = (*slot)?;
                (key.address == first.as_ptr().addr() && key.glyph == 4).then_some((i, key))
            })
            .ok_or("the entry for glyph 4 is missing")?;
        if let Some(slot) = cache.0.get_mut(idx) {
            *slot = Some((key, 42));
        }
        assert_eq!(cache.get(full, GlyphId(4)), 42);
        assert_eq!(cache.get(short, GlyphId(4)), 3);
        assert_eq!(ClassCache::new().get(full, GlyphId(4)), 3);
        Ok(())
    }

    fn minimal_test_sfnt() -> Result<Vec<u8>, &'static str> {
        let mut head = [0u8; 54];
        if let Some(s) = head.get_mut(0..4) {
            s.copy_from_slice(&0x0001_0000u32.to_be_bytes());
        }
        if let Some(s) = head.get_mut(12..16) {
            s.copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        }
        if let Some(s) = head.get_mut(18..20) {
            s.copy_from_slice(&1000u16.to_be_bytes());
        }
        let mut hhea = [0u8; 36];
        if let Some(s) = hhea.get_mut(0..4) {
            s.copy_from_slice(&0x0001_0000u32.to_be_bytes());
        }
        if let Some(s) = hhea.get_mut(34..36) {
            s.copy_from_slice(&1u16.to_be_bytes());
        }
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];
        let tables: [(&[u8; 4], &[u8]); 4] = [
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(4u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 0]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            let off = u32::try_from(dir_end.saturating_add(body.len())).map_err(|_| "offset")?;
            let len = u32::try_from(data.len()).map_err(|_| "len")?;
            sfnt.extend(off.to_be_bytes());
            sfnt.extend(len.to_be_bytes());
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        sfnt.extend(body);
        Ok(sfnt)
    }

    #[test]
    fn adr0443_i3_apply_known_pairs_max_ops_parity() -> Result<(), &'static str> {
        let mut buf = Buffer::new();
        assert!(buf.ensure(6));
        buf.len = 6;
        if let Some(cps) = buf.soa.codepoints.get_mut(..6) {
            cps.copy_from_slice(&[10, 10, 10, 10, 10, 10]);
        }
        if let Some(cls) = buf.soa.clusters.get_mut(..6) {
            cls.copy_from_slice(&[0, 1, 2, 3, 4, 5]);
        }
        if let Some(masks) = buf.soa.masks.get_mut(..6) {
            masks.fill(0x80);
        }
        buf.clean_tail = 6;
        buf.max_ops = 3;

        let mut lc = LazyLayoutCache::new();
        lc.column = alloc::vec![1u64; 6];
        lc.column_len = 6;
        lc.column_word = 0;
        let key = pair_cache::key(0, 10, 10).ok_or("pair key")?;
        lc.pairs.put(
            key,
            PairResult::new(-10, 0, true, true).ok_or("pair result")?,
        );
        buf.lazy_cache = Some(alloc::boxed::Box::new(lc));

        let sfnt = minimal_test_sfnt()?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "minimal sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
        let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut buf);
        ctx.set_lookup_mask(0x80);
        let limit = u32::try_from(i32::MAX).map_err(|_| "limit")?;
        let (applied, _) = apply_known_pairs::<false>(&mut ctx, 0, limit);
        assert!(applied);
        assert!(buf.broke);
        assert!(!buf.successful);
        assert_eq!(buf.max_ops, -1);
        let unsafe_flags = GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0;
        assert_eq!(
            buf.soa.masks.get(1).copied().unwrap_or(0) & unsafe_flags,
            unsafe_flags
        );
        assert_eq!(
            buf.soa.masks.get(2).copied().unwrap_or(0) & unsafe_flags,
            unsafe_flags
        );
        assert_eq!(buf.soa.masks.get(3).copied().unwrap_or(0) & unsafe_flags, 0);
        Ok(())
    }

    #[test]
    fn adr0465_i1_next_pair_pos_ignore_marks_and_apply_pairs_props() -> Result<(), &'static str> {
        let sfnt = minimal_test_sfnt()?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "minimal sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
        let utc = GlyphFlags::UNSAFE_TO_CONCAT.0;
        let ignore_marks = u32::from(lookup_flag::IGNORE_MARKS);

        let check_next =
            |gps: &[u16], masks_in: &[Mask], idx: usize| -> (Option<usize>, Vec<Mask>) {
                let mut buf = Buffer::new();
                assert!(buf.ensure(gps.len()));
                buf.len = gps.len();
                buf.flags = BufferFlags::PRODUCE_UNSAFE_TO_CONCAT;
                if let Some(s) = buf.soa.glyph_props.get_mut(..gps.len()) {
                    s.copy_from_slice(gps);
                }
                if let Some(s) = buf.soa.masks.get_mut(..masks_in.len()) {
                    s.copy_from_slice(masks_in);
                }
                let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut buf);
                ctx.set_lookup_mask(0x80);
                ctx.set_lookup_props(ignore_marks);
                let res = super::super::gpos::next_pair_pos::<true>(&mut ctx, idx);
                let out_masks = buf.soa.masks.get(..gps.len()).unwrap_or(&[]).to_vec();
                (res, out_masks)
            };

        let (res, m) = check_next(
            &[
                gprops::BASE_GLYPH,
                gprops::MARK,
                gprops::MARK,
                gprops::BASE_GLYPH,
            ],
            &[0x80, 0, 0x80, 0x80],
            0,
        );
        assert_eq!(res, Some(3));
        assert!(m.iter().all(|&x| x & utc == 0));

        let (res, m) = check_next(
            &[
                gprops::BASE_GLYPH,
                gprops::MARK,
                gprops::BASE_GLYPH,
                gprops::BASE_GLYPH,
            ],
            &[0x80, 0x80, 0, 0x80],
            0,
        );
        assert_eq!(res, None);
        assert_eq!(m.first().copied().unwrap_or(0) & utc, utc);
        assert_eq!(m.get(1).copied().unwrap_or(0) & utc, utc);
        assert_eq!(m.get(2).copied().unwrap_or(0) & utc, utc);
        assert_eq!(m.get(3).copied().unwrap_or(0) & utc, 0);

        let (res, m) = check_next(
            &[gprops::BASE_GLYPH, gprops::MARK, gprops::MARK],
            &[0x80, 0x80, 0x80],
            0,
        );
        assert_eq!(res, None);
        assert!(m.iter().all(|&x| x & utc == utc));

        let (res, m) = check_next(
            &[gprops::BASE_GLYPH, gprops::MARK, gprops::BASE_GLYPH],
            &[0x80, 0x80, 0x80],
            2,
        );
        assert_eq!(res, None);
        assert_eq!(m.first().copied().unwrap_or(0) & utc, 0);
        assert_eq!(m.get(1).copied().unwrap_or(0) & utc, 0);
        assert_eq!(m.get(2).copied().unwrap_or(0) & utc, utc);

        // `apply_pairs` with `IGNORE_MARKS` enters `apply_known_pairs::<true>` and uses `lc.pairs`.
        let mut buf = Buffer::new();
        assert!(buf.ensure(3));
        buf.len = 3;
        if let Some(cps) = buf.soa.codepoints.get_mut(..3) {
            cps.copy_from_slice(&[10, 20, 10]);
        }
        if let Some(gps) = buf.soa.glyph_props.get_mut(..3) {
            gps.copy_from_slice(&[gprops::BASE_GLYPH, gprops::MARK, gprops::BASE_GLYPH]);
        }
        if let Some(cls) = buf.soa.clusters.get_mut(..3) {
            cls.copy_from_slice(&[0, 0, 1]);
        }
        if let Some(masks) = buf.soa.masks.get_mut(..3) {
            masks.fill(0x80);
        }
        buf.clean_tail = 3;
        let mut lc = LazyLayoutCache::new();
        lc.glyph_lookups[GPOS].activate(&[1]);
        lc.present = alloc::vec![1];
        lc.column = alloc::vec![1, 0, 1];
        lc.column_len = 3;
        lc.column_word = 0;
        let key = pair_cache::key(0, 10, 10).ok_or("pair key")?;
        lc.pairs.put(
            key,
            PairResult::new(-25, 0, true, true).ok_or("pair result")?,
        );
        buf.lazy_cache = Some(alloc::boxed::Box::new(lc));

        let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut buf);
        ctx.set_lookup_mask(0x80);
        ctx.set_lookup_props(ignore_marks);
        let applied = apply_pairs(&mut ctx, 0, Digest::full());
        assert!(applied);
        assert_eq!(buf.pos.v.first().map(|p| p.x_advance), Some(-25));
        Ok(())
    }

    #[test]
    fn adr0475_i2_packed_chain_boundaries_and_max_ops() -> Result<(), &'static str> {
        let sfnt = minimal_test_sfnt()?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "minimal sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);

        // Truncated rule bytes (unit.value past end) and missing class meta both return cleanly.
        let mut buf = Buffer::new();
        assert!(buf.ensure(3));
        buf.len = 3;
        if let Some(cps) = buf.soa.codepoints.get_mut(..3) {
            cps.copy_from_slice(&[10, 11, 12]);
        }
        if let Some(masks) = buf.soa.masks.get_mut(..3) {
            masks.fill(1);
        }
        buf.clean_tail = 3;
        buf.max_ops = 0;

        let lc = LazyLayoutCache::new();
        buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
        let empty_masks = [rules::Mask::ALL; 4];
        let mut ctx = ApplyContext::new(GSUB, &plan, &sf, &mut buf);
        ctx.set_lookup_mask(1);
        let empty_list = rules::List::default();
        assert!(!apply_packed_chain_units(
            &mut ctx,
            0,
            (0, 0),
            10,
            empty_list,
            &empty_masks,
        ));
        Ok(())
    }

    #[test]
    fn adr0491_i3_short_ligature_soa_max_ops_parity() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];
        let mut gsub_vec = Vec::new();
        // Header (10): ScriptList@10, FeatureList@30, LookupList@44
        gsub_vec.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 44]);
        // @10 ScriptList (20 bytes): count=1, DFLT->8 (Script@18): defLang=4 (Lang@22), langCount=0; LangSys: 0,0, 0xFFFF, count=1, feat=0
        gsub_vec.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]); // @10..18
        gsub_vec.extend([0, 4, 0, 0]); // @18..22 Script: defLangOff=4, langSysCount=0
        gsub_vec.extend([0, 0, 255, 255, 0, 1, 0, 0]); // @22..30 LangSys
        // @30 FeatureList (14 bytes): count=1, liga->8 (Feature@38): params=0, count=1, lookup=0
        gsub_vec.extend([0, 1, b'l', b'i', b'g', b'a', 0, 8]); // @30..38
        gsub_vec.extend([0, 0, 0, 1, 0, 0]); // @38..44
        // @44 LookupList: count=1, off[0]=4 (Lookup@48)
        gsub_vec.extend([0, 1, 0, 4]); // @44..48
        // @48 Lookup: type=4, flag=0, count=1, off[0]=8 (Subtable@56)
        gsub_vec.extend([0, 4, 0, 0, 0, 1, 0, 8]); // @48..56
        // @56 LigatureSubstFormat1: fmt=1, covOff=8 (Cov@64), ligSetCount=1, off[0]=14 (LigSet@70)
        gsub_vec.extend([0, 1, 0, 8, 0, 1, 0, 14]); // @56..64
        // @64 CoverageFormat1: fmt=1, count=1, glyph=10
        gsub_vec.extend([0, 1, 0, 1, 0, 10]); // @64..70
        // @70 LigatureSet: count=1, off[0]=4 (Lig@74)
        gsub_vec.extend([0, 1, 0, 4]); // @70..74
        // @74 Ligature: ligGlyph=20, compCount=2, comp[0]=11
        gsub_vec.extend([0, 20, 0, 2, 0, 11]); // @74..80

        let tables: [(&[u8; 4], &[u8]); 5] = [
            (b"GSUB", &gsub_vec),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(5u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 16]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            let off = u32::try_from(dir_end.saturating_add(body.len())).map_err(|_| "offset")?;
            let len = u32::try_from(data.len()).map_err(|_| "len")?;
            sfnt.extend(off.to_be_bytes());
            sfnt.extend(len.to_be_bytes());
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        sfnt.extend(body);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
        let stages = plan.map.stages.first().map_or(&[][..], Vec::as_slice);
        let lookups = plan.map.lookups.first().map_or(&[][..], Vec::as_slice);
        let mask = plan.map.global_mask;

        for initial_ops in -1..=6 {
            let setup = |max_ops: i32| -> Result<Buffer, &'static str> {
                let mut b = Buffer::new();
                assert!(b.ensure(6));
                b.len = 6;
                if let Some(cps) = b.soa.codepoints.get_mut(..6) {
                    cps.copy_from_slice(&[10, 11, 10, 11, 10, 11]);
                }
                if let Some(cls) = b.soa.clusters.get_mut(..6) {
                    cls.copy_from_slice(&[0, 1, 2, 3, 4, 5]);
                }
                if let Some(masks) = b.soa.masks.get_mut(..6) {
                    masks.fill(mask);
                }
                b.digest.add_range(10, 12);
                b.clean_tail = 6;
                b.max_ops = max_ops;
                let mut lc = LazyLayoutCache::new();
                lc.warm = true;
                lc.sync_tables(
                    plan.layout.font_serial,
                    plan.layout.gsub.lookup_count(),
                    plan.layout.gpos.lookup_count(),
                    plan.layout.gdef.mark_set_count(),
                );
                b.lazy_cache = Some(alloc::boxed::Box::new(lc));
                Ok(b)
            };
            let mut b_fast = setup(initial_ops)?;
            let mut b_slow = setup(initial_ops)?;
            apply_short_warm_gsub::<false>(&plan, &sf, &mut b_fast, stages, lookups);
            apply_short_warm_gsub::<true>(&plan, &sf, &mut b_slow, stages, lookups);
            assert_eq!(b_fast.successful, b_slow.successful, "ops={initial_ops}");
            assert_eq!(b_fast.max_ops, b_slow.max_ops, "ops={initial_ops}");
            assert_eq!(b_fast.len, b_slow.len, "ops={initial_ops}");
            assert_eq!(
                b_fast.soa.codepoints.get(..b_fast.len),
                b_slow.soa.codepoints.get(..b_slow.len),
                "ops={initial_ops}"
            );
            assert_eq!(
                b_fast.soa.clusters.get(..b_fast.len),
                b_slow.soa.clusters.get(..b_slow.len),
                "ops={initial_ops}"
            );
        }

        // 2. Partial buffer-side mask mismatch (`global_mask` on lookup, `0` on index 2..=3)
        // and `lig_props != 0` fallback must both match `apply_short_warm_gsub::<true>`.
        for use_lig_props in [false, true] {
            let setup_edge = || -> Result<Buffer, &'static str> {
                let mut b = Buffer::new();
                assert!(b.ensure(6));
                b.len = 6;
                if let Some(cps) = b.soa.codepoints.get_mut(..6) {
                    cps.copy_from_slice(&[10, 11, 10, 11, 10, 11]);
                }
                if let Some(cls) = b.soa.clusters.get_mut(..6) {
                    cls.copy_from_slice(&[0, 1, 2, 3, 4, 5]);
                }
                if let Some(masks) = b.soa.masks.get_mut(..6) {
                    masks.copy_from_slice(&[mask, mask, 0, 0, mask, mask]);
                }
                if use_lig_props {
                    b.soa.set_lig_props_for_ligature_at(0, 1, 2);
                    b.scratch_flags |= scratch::HAS_LIG_PROPS;
                }
                b.digest.add_range(10, 12);
                b.clean_tail = 6;
                let mut lc = LazyLayoutCache::new();
                lc.warm = true;
                lc.sync_tables(
                    plan.layout.font_serial,
                    plan.layout.gsub.lookup_count(),
                    plan.layout.gpos.lookup_count(),
                    plan.layout.gdef.mark_set_count(),
                );
                b.lazy_cache = Some(alloc::boxed::Box::new(lc));
                Ok(b)
            };
            let mut b_fast = setup_edge()?;
            let mut b_slow = setup_edge()?;
            apply_short_warm_gsub::<false>(&plan, &sf, &mut b_fast, stages, lookups);
            apply_short_warm_gsub::<true>(&plan, &sf, &mut b_slow, stages, lookups);
            assert_eq!(b_fast.len, b_slow.len, "lig_props={use_lig_props}");
            assert_eq!(
                b_fast.soa.codepoints.get(..b_fast.len),
                b_slow.soa.codepoints.get(..b_slow.len),
                "lig_props={use_lig_props}"
            );
            assert_eq!(
                b_fast.soa.glyph_props.get(..b_fast.len),
                b_slow.soa.glyph_props.get(..b_slow.len),
                "lig_props={use_lig_props}"
            );
            assert_eq!(
                b_fast
                    .soa
                    .cold
                    .get(..b_fast.len)
                    .map(|s| s.iter().map(|c| c.lig_props).collect::<Vec<_>>()),
                b_slow
                    .soa
                    .cold
                    .get(..b_slow.len)
                    .map(|s| s.iter().map(|c| c.lig_props).collect::<Vec<_>>()),
                "lig_props={use_lig_props}"
            );
        }

        // 3. `count == 1` (`compCount == 1`) ligature fallback (standalone & mixed) +
        //    `NonspacingMark -> OtherLetter` promotion without GDEF.
        {
            let mut gsub_1c = Vec::new();
            // Header (10): ScriptList@10, FeatureList@30, LookupList@44
            gsub_1c.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 44]);
            gsub_1c.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
            gsub_1c.extend([0, 4, 0, 0]);
            gsub_1c.extend([0, 0, 255, 255, 0, 1, 0, 0]);
            gsub_1c.extend([0, 1, b'l', b'i', b'g', b'a', 0, 8]);
            gsub_1c.extend([0, 0, 0, 1, 0, 0]);
            gsub_1c.extend([0, 1, 0, 4]); // @44 LookupList
            gsub_1c.extend([0, 4, 0, 0, 0, 1, 0, 8]); // @48 Lookup type 4
            // @56 LigatureSubstFormat1: cov@10, 2 sets: set0@18, set1@32
            gsub_1c.extend([0, 1, 0, 10, 0, 2, 0, 18, 0, 32]); // @56..66
            // @66 CoverageFormat1: count=2, glyphs=[10, 12]
            gsub_1c.extend([0, 1, 0, 2, 0, 10, 0, 12]); // @66..74
            // @74 LigSet 0 (glyph 10): count=1, off=4 -> Lig(ligGlyph=20, compCount=2, comp=[11])
            gsub_1c.extend([0, 1, 0, 4, 0, 20, 0, 2, 0, 11]); // @74..84
            // @84..88 pad 4 bytes so LigSet1 @88 (56+32=88)
            gsub_1c.extend([0, 0, 0, 0]);
            // @88 LigSet 1 (glyph 12): count=1, off=4 -> Lig(ligGlyph=25, compCount=1)
            gsub_1c.extend([0, 1, 0, 4, 0, 25, 0, 1]); // @88..96

            let tables_1c: [(&[u8; 4], &[u8]); 5] = [
                (b"GSUB", &gsub_1c),
                (b"head", &head),
                (b"hhea", &hhea),
                (b"hmtx", &hmtx),
                (b"maxp", &maxp),
            ];
            let mut sfnt_1c = Vec::new();
            sfnt_1c.extend(0x0001_0000u32.to_be_bytes());
            sfnt_1c.extend(5u16.to_be_bytes());
            sfnt_1c.extend([0, 64, 0, 2, 0, 16]);
            let mut body_1c = Vec::new();
            let dir_end_1c = 12usize.saturating_add(16usize.saturating_mul(tables_1c.len()));
            for (tag, data) in tables_1c {
                sfnt_1c.extend(tag);
                sfnt_1c.extend(0u32.to_be_bytes());
                let off = u32::try_from(dir_end_1c.saturating_add(body_1c.len()))
                    .map_err(|_| "offset")?;
                let len = u32::try_from(data.len()).map_err(|_| "len")?;
                sfnt_1c.extend(off.to_be_bytes());
                sfnt_1c.extend(len.to_be_bytes());
                body_1c.extend_from_slice(data);
                while !body_1c.len().is_multiple_of(4) {
                    body_1c.push(0);
                }
            }
            sfnt_1c.extend(body_1c);
            let font_1c = sofel_font::Font::new(&sfnt_1c, 0).map_err(|_| "sfnt_1c")?;
            let inst_1c = font_1c.default_instance();
            let plan_1c = ShapePlan::new(
                inst_1c,
                crate::props::ResolvedProperties {
                    direction: Direction::Ltr,
                    script: None,
                    language: None,
                },
                &[],
            );
            let sf_1c = ShapeFont::new(inst_1c, crate::Scale::unscaled(&font_1c), None, None, None);
            let st_1c = plan_1c.map.stages.first().map_or(&[][..], Vec::as_slice);
            let lk_1c = plan_1c.map.lookups.first().map_or(&[][..], Vec::as_slice);
            let mk_1c = plan_1c.map.global_mask;

            // Both standalone `count == 1` ([12, 12]), mixed `[10, 11, 12]`, and `[10(NSM), 11]`:
            let seqs: [(&[u32], bool); 3] = [
                (&[12, 12], false),
                (&[10, 11, 12], false),
                (&[10, 11], true),
            ];
            for (inp, first_nsm) in seqs {
                let mk_buf = || -> Result<Buffer, &'static str> {
                    let mut b = Buffer::new();
                    assert!(b.ensure(inp.len()));
                    b.len = inp.len();
                    if let Some(cps) = b.soa.codepoints.get_mut(..inp.len()) {
                        cps.copy_from_slice(inp);
                    }
                    if let Some(cls) = b.soa.clusters.get_mut(..inp.len()) {
                        for (idx, c) in cls.iter_mut().enumerate() {
                            *c = u32::try_from(idx).map_err(|_| "cls")?;
                        }
                    }
                    if let Some(masks) = b.soa.masks.get_mut(..inp.len()) {
                        masks.fill(mk_1c);
                    }
                    if first_nsm {
                        b.soa
                            .set_general_category_at(0, GeneralCategory::NonspacingMark);
                    }
                    b.digest.add_range(10, 13);
                    b.clean_tail = inp.len();
                    b.max_ops = 10;
                    let mut lc = LazyLayoutCache::new();
                    lc.warm = true;
                    lc.sync_tables(
                        plan_1c.layout.font_serial,
                        plan_1c.layout.gsub.lookup_count(),
                        plan_1c.layout.gpos.lookup_count(),
                        plan_1c.layout.gdef.mark_set_count(),
                    );
                    b.lazy_cache = Some(alloc::boxed::Box::new(lc));
                    Ok(b)
                };
                let mut b_fast = mk_buf()?;
                let mut b_slow = mk_buf()?;
                apply_short_warm_gsub::<false>(&plan_1c, &sf_1c, &mut b_fast, st_1c, lk_1c);
                apply_short_warm_gsub::<true>(&plan_1c, &sf_1c, &mut b_slow, st_1c, lk_1c);
                assert_eq!(b_fast.len, b_slow.len, "inp={inp:?}");
                assert_eq!(b_fast.max_ops, b_slow.max_ops, "inp={inp:?}");
                assert_eq!(
                    b_fast.soa.codepoints.get(..b_fast.len),
                    b_slow.soa.codepoints.get(..b_slow.len),
                    "inp={inp:?}"
                );
                assert_eq!(
                    b_fast.soa.glyph_props.get(..b_fast.len),
                    b_slow.soa.glyph_props.get(..b_slow.len),
                    "inp={inp:?}"
                );
                assert_eq!(
                    b_fast
                        .soa
                        .cold
                        .get(..b_fast.len)
                        .map(|s| s.iter().map(|c| c.lig_props).collect::<Vec<_>>()),
                    b_slow
                        .soa
                        .cold
                        .get(..b_slow.len)
                        .map(|s| s.iter().map(|c| c.lig_props).collect::<Vec<_>>()),
                    "inp={inp:?}"
                );
                if first_nsm {
                    assert_eq!(
                        b_fast.soa.general_category_at(0),
                        GeneralCategory::OtherLetter
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn adr0502_i2_has_lig_props_apply_short_ligature_and_clear_resets() -> Result<(), &'static str>
    {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];
        let mut gsub_vec = Vec::new();
        gsub_vec.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 44]);
        gsub_vec.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
        gsub_vec.extend([0, 4, 0, 0]);
        gsub_vec.extend([0, 0, 255, 255, 0, 1, 0, 0]);
        gsub_vec.extend([0, 1, b'l', b'i', b'g', b'a', 0, 8]);
        gsub_vec.extend([0, 0, 0, 1, 0, 0]);
        gsub_vec.extend([0, 1, 0, 4]);
        gsub_vec.extend([0, 4, 0, 0, 0, 1, 0, 8]);
        gsub_vec.extend([0, 1, 0, 8, 0, 1, 0, 14]);
        gsub_vec.extend([0, 1, 0, 1, 0, 10]);
        gsub_vec.extend([0, 1, 0, 4]);
        gsub_vec.extend([0, 20, 0, 2, 0, 11]);

        let tables: [(&[u8; 4], &[u8]); 5] = [
            (b"GSUB", &gsub_vec),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(5u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 16]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            let off = u32::try_from(dir_end.saturating_add(body.len())).map_err(|_| "offset")?;
            let len = u32::try_from(data.len()).map_err(|_| "len")?;
            sfnt.extend(off.to_be_bytes());
            sfnt.extend(len.to_be_bytes());
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        sfnt.extend(body);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
        let stages = plan.map.stages.first().map_or(&[][..], Vec::as_slice);
        let lookups = plan.map.lookups.first().map_or(&[][..], Vec::as_slice);
        let mask = plan.map.global_mask;

        let mut buf = Buffer::new();
        let mut lc = LazyLayoutCache::new();
        lc.warm = true;
        lc.sync_tables(
            plan.layout.font_serial,
            plan.layout.gsub.lookup_count(),
            plan.layout.gpos.lookup_count(),
            plan.layout.gdef.mark_set_count(),
        );
        buf.lazy_cache = Some(alloc::boxed::Box::new(lc));

        let load_glyphs = |b: &mut Buffer, cps: &[u32]| {
            b.clear();
            for (idx_c, &cp) in cps.iter().enumerate() {
                b.add(cp, u32::try_from(idx_c).unwrap_or(0));
            }
            if let Some(masks) = b.soa.masks.get_mut(..cps.len()) {
                masks.fill(mask);
            }
            b.update_digest();
            b.clean_tail = cps.len();
        };

        // 1. Warm run through `apply_short_warm_gsub` populates lazy subtable cache and sets
        // `HAS_LIG_PROPS` via `ligate_input`; `Buffer::clear()` clears `HAS_LIG_PROPS`.
        load_glyphs(&mut buf, &[10, 11]);
        apply_short_warm_gsub::<false>(&plan, &sf, &mut buf, stages, lookups);
        assert_eq!(buf.soa.codepoints.get(..buf.len), Some(&[20][..]));
        assert_ne!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        buf.clear();
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        let (sub_start, digest, digest_second) = buf
            .lazy_cache
            .as_deref()
            .and_then(|c| c.gsub.first())
            .and_then(|o| o.as_ref())
            .map(|e| (e.sub_start as usize, e.digest, e.digest_second))
            .ok_or("missing gsub cache")?;

        // 2. Prefix-miss only input returns `Some(false)` and keeps `HAS_LIG_PROPS == 0`.
        load_glyphs(&mut buf, &[9, 9, 9]);
        assert_eq!(
            apply_short_ligature_soa(&plan, &mut buf, sub_start, mask, digest, digest_second,),
            Some(false)
        );
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        // 3. Prefix miss then ligature match (`!have_output` scan -> `pending_match` -> output loop)
        // returns `Some(true)` and sets `HAS_LIG_PROPS`.
        load_glyphs(&mut buf, &[9, 10, 11]);
        assert_eq!(
            apply_short_ligature_soa(&plan, &mut buf, sub_start, mask, digest, digest_second,),
            Some(true)
        );
        assert_eq!(buf.soa.codepoints.get(..buf.len), Some(&[9, 20][..]));
        assert_ne!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        // 4. With `HAS_LIG_PROPS` already set, `apply_short_ligature_soa` bails with `None`.
        assert_eq!(buf.len, 2);
        assert_eq!(
            apply_short_ligature_soa(&plan, &mut buf, sub_start, mask, digest, digest_second,),
            None
        );

        // 5. `Buffer::clear()` resets `HAS_LIG_PROPS`, restoring the `apply_short_ligature_soa` fast path.
        load_glyphs(&mut buf, &[10, 11]);
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        assert_eq!(
            apply_short_ligature_soa(&plan, &mut buf, sub_start, mask, digest, digest_second,),
            Some(true)
        );
        assert_ne!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        Ok(())
    }

    #[test]
    fn adr0500_i2_short_ligature_raw_header_coverage_fmt2_and_zero_offset_parity()
    -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];

        // Subtable layout: Format 1 LigatureSubst with CoverageFormat2 (2 ranges) and a zero LigatureSet offset on set index 1.
        let mut sub_fmt2 = Vec::new();
        // Header@0 (12 bytes): fmt=1, covOff=12, count=3, offsets=[28, 0, 38]
        sub_fmt2.extend([0, 1, 0, 12, 0, 3, 0, 28, 0, 0, 0, 38]); // @0..12
        // @12 CoverageFormat2 (16 bytes): fmt=2, count=2, range0=(10..=11, start=0), range1=(15..=15, start=2)
        sub_fmt2.extend([0, 2, 0, 2, 0, 10, 0, 11, 0, 0, 0, 15, 0, 15, 0, 2]); // @12..28
        // @28 LigatureSet 0 (glyph 10, 10 bytes): count=1, off=4 -> Lig(20, compCount=2, comp=[11])
        sub_fmt2.extend([0, 1, 0, 4, 0, 20, 0, 2, 0, 11]); // @28..38
        // @38 LigatureSet 2 (glyph 15, 10 bytes): count=1, off=4 -> Lig(21, compCount=2, comp=[16])
        sub_fmt2.extend([0, 1, 0, 4, 0, 21, 0, 2, 0, 16]); // @38..48

        // Direct `ShortLigTable` parity vs `gsub_view::parse` for every glyph id in 0..20 and > 0xFFFF.
        let raw_table = ShortLigTable::parse(&sub_fmt2).ok_or("ShortLigTable::parse")?;
        let Ok(SubstSubtable::Ligature {
            coverage,
            ligature_sets,
        }) = gsub_view::parse(gsub_view::LIGATURE, &sub_fmt2)
        else {
            return Err("gsub_view::parse");
        };
        for gid in (0u32..20).chain([0xFFFFu32, 0x1_0000, 0x1_FFFF]) {
            let got = raw_table
                .get_set(gid)
                .map(|s| (s.len(), s.get(0).ok().flatten().map(|l| l.glyph.0)));
            let exp = coverage
                .get(GlyphId(gid))
                .and_then(|k| usize::try_from(k).ok())
                .and_then(|k| ligature_sets.get(k).ok().flatten())
                .map(|s| (s.len(), s.get(0).ok().flatten().map(|l| l.glyph.0)));
            assert_eq!(got, exp, "gid={gid}");
        }

        // Coverage boundary parity against `Coverage::get`:
        // fmt 1 (single, multi, unsorted), fmt 2 (single, inverted `first > last`), fmt 3, fmt 4, and `cp > 0xFFFF`.
        let cov_cases: [(&str, &[u8], &[u32]); 7] = [
            ("fmt1_single", &[0, 1, 0, 1, 0, 10], &[9, 10, 11, 0x1_0000]),
            (
                "fmt1_multi",
                &[0, 1, 0, 3, 0, 10, 0, 15, 0, 20],
                &[0, 10, 12, 15, 20, 21, 0x1_0000],
            ),
            (
                "fmt1_unsorted",
                &[0, 1, 0, 2, 0, 20, 0, 10],
                &[10, 15, 20, 0x1_0000],
            ),
            (
                "fmt2_single",
                &[0, 2, 0, 1, 0, 10, 0, 12, 0, 5],
                &[9, 10, 11, 12, 13, 0x1_0000],
            ),
            (
                "fmt2_inverted",
                &[0, 2, 0, 2, 0, 10, 0, 11, 0, 0, 0, 20, 0, 15, 0, 2],
                &[10, 11, 15, 17, 20, 0x1_0000],
            ),
            (
                "fmt3_delegation",
                &[0, 3, 0, 0, 2, 0, 0, 10, 1, 0, 0],
                &[9, 10, 0xFFFF, 0x1_0000, 0x1_0001],
            ),
            (
                "fmt4_delegation",
                &[0, 4, 0, 0, 1, 0, 0, 10, 1, 0, 1, 0, 0, 5],
                &[9, 10, 0x1_0000, 0x1_0001, 0x1_0002],
            ),
        ];
        for (name, bytes, probes) in cov_cases {
            let parsed = Coverage::new(bytes).map_err(|_| "Coverage::new")?;
            for &cp in probes {
                let exp = parsed
                    .get(GlyphId(cp))
                    .and_then(|k| usize::try_from(k).ok());
                assert_eq!(cov_raw_index(bytes, cp), exp, "{name} cp={cp}");
            }
        }
        assert_eq!(
            cov_raw_index(&[0, 2, 0, 1, 0, 15, 0, 10, 0, 0], 12),
            Coverage::new(&[0, 2, 0, 1, 0, 15, 0, 10, 0, 0])
                .map_err(|_| "cov inv")?
                .get(GlyphId(12))
                .and_then(|k| usize::try_from(k).ok())
        );

        // `ShortLigTable::parse` fallbacks (`cov_off == 0`, `cov_off > slice.len()`, truncated `offsets`)
        // and `get_set` on a truncated `LigatureSet` (`< 2` bytes at `set_off`).
        assert!(matches!(
            ShortLigTable::parse(&[0, 1, 0, 0, 0, 1, 0, 10]),
            Some(ShortLigTable::Parsed { .. })
        ));
        assert!(matches!(
            ShortLigTable::parse(&[0, 1, 0, 99, 0, 1, 0, 10]),
            Some(ShortLigTable::Parsed { .. })
        ));
        assert!(ShortLigTable::parse(&[0, 1, 0, 8, 0, 5, 0, 12, 0, 1, 0, 0]).is_none());
        let trunc_set_sub = [
            0u8, 1, 0, 8, 0, 1, 0, 14, // header: cov@8, count=1, set0@14 (1 byte left)
            0, 1, 0, 1, 0, 10,   // @8 CoverageFormat1: [10]
            0x00, // @14 truncated LigatureSet (< 2 bytes)
        ];
        let trunc_raw = ShortLigTable::parse(&trunc_set_sub).ok_or("trunc_raw")?;
        let Ok(SubstSubtable::Ligature {
            coverage: trunc_cov,
            ligature_sets: trunc_sets,
        }) = gsub_view::parse(gsub_view::LIGATURE, &trunc_set_sub)
        else {
            return Err("trunc gsub_view::parse");
        };
        assert!(trunc_raw.get_set(10).is_none());
        let exp_trunc = trunc_cov
            .get(GlyphId(10))
            .and_then(|k| usize::try_from(k).ok())
            .and_then(|k| trunc_sets.get(k).ok().flatten());
        assert!(exp_trunc.is_none());

        // Full `apply_short_warm_gsub::<false>` vs `<true>` parity using `sub_fmt2`.
        let mut gsub_vec = Vec::new();
        // Header@0 (10): ScriptList@10, FeatureList@30, LookupList@44
        gsub_vec.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 44]);
        gsub_vec.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
        gsub_vec.extend([0, 4, 0, 0]);
        gsub_vec.extend([0, 0, 255, 255, 0, 1, 0, 0]);
        gsub_vec.extend([0, 1, b'l', b'i', b'g', b'a', 0, 8]);
        gsub_vec.extend([0, 0, 0, 1, 0, 0]);
        gsub_vec.extend([0, 1, 0, 4]); // @44 LookupList
        gsub_vec.extend([0, 4, 0, 0, 0, 1, 0, 8]); // @48 Lookup type 4, subtable @56
        gsub_vec.extend_from_slice(&sub_fmt2);

        let tables: [(&[u8; 4], &[u8]); 5] = [
            (b"GSUB", &gsub_vec),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(5u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 16]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            let off = u32::try_from(dir_end.saturating_add(body.len())).map_err(|_| "offset")?;
            let len = u32::try_from(data.len()).map_err(|_| "len")?;
            sfnt.extend(off.to_be_bytes());
            sfnt.extend(len.to_be_bytes());
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        sfnt.extend_from_slice(&body);
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "Font::new")?;
        let props = crate::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = crate::plan::ShapePlan::new(font.default_instance(), props, &[]);
        let scale = crate::Scale::unscaled(&font);
        let sf = ShapeFont::new(font.default_instance(), scale, None, None, None);
        let st = plan.map.stages.first().map_or(&[][..], Vec::as_slice);
        let lk = plan.map.lookups.first().map_or(&[][..], Vec::as_slice);
        let mk = plan.map.global_mask;

        for inp in [&[10u32, 11][..], &[11, 10, 11][..], &[15, 16, 11][..]] {
            let mk_buf = || -> Result<Buffer, &'static str> {
                let mut b = Buffer::new();
                let _ = b.ensure(inp.len());
                b.len = inp.len();
                if let Some(cps) = b.soa.codepoints.get_mut(..inp.len()) {
                    cps.copy_from_slice(inp);
                }
                if let Some(cls) = b.soa.clusters.get_mut(..inp.len()) {
                    for (idx, c) in cls.iter_mut().enumerate() {
                        *c = u32::try_from(idx).map_err(|_| "cls")?;
                    }
                }
                if let Some(masks) = b.soa.masks.get_mut(..inp.len()) {
                    masks.fill(mk);
                }
                b.digest.add_range(10, 16);
                b.clean_tail = inp.len();
                let mut lc = LazyLayoutCache::new();
                lc.warm = true;
                lc.sync_tables(
                    plan.layout.font_serial,
                    plan.layout.gsub.lookup_count(),
                    plan.layout.gpos.lookup_count(),
                    plan.layout.gdef.mark_set_count(),
                );
                b.lazy_cache = Some(alloc::boxed::Box::new(lc));
                Ok(b)
            };
            let mut b_fast = mk_buf()?;
            let mut b_slow = mk_buf()?;
            apply_short_warm_gsub::<false>(&plan, &sf, &mut b_fast, st, lk);
            apply_short_warm_gsub::<true>(&plan, &sf, &mut b_slow, st, lk);
            assert_eq!(b_fast.len, b_slow.len, "inp={inp:?}");
            assert_eq!(
                b_fast.soa.codepoints.get(..b_fast.len),
                b_slow.soa.codepoints.get(..b_slow.len),
                "inp={inp:?}"
            );
            assert_eq!(
                b_fast.soa.clusters.get(..b_fast.len),
                b_slow.soa.clusters.get(..b_slow.len),
                "inp={inp:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn adr0492_i1_apply_known_marks_max_ops_and_cursive_parent_parity() -> Result<(), &'static str>
    {
        let sfnt = minimal_test_sfnt()?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "minimal sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);

        for cl in [
            ClusterLevel::MonotoneGraphemes,
            ClusterLevel::MonotoneCharacters,
            ClusterLevel::Characters,
            ClusterLevel::Graphemes,
        ] {
            for max_ops in -1..=6i32 {
                for cursive_parent in [false, true] {
                    let mk_buf = |known: bool| -> Result<Buffer, &'static str> {
                        let mut buf = Buffer::new();
                        assert!(buf.ensure(4));
                        buf.len = 4;
                        buf.cluster_level = cl;
                        buf.max_ops = max_ops;
                        if let Some(cps) = buf.soa.codepoints.get_mut(..4) {
                            cps.copy_from_slice(&[10, 20, 21, 10]);
                        }
                        if let Some(gps) = buf.soa.glyph_props.get_mut(..4) {
                            gps.copy_from_slice(&[
                                gprops::BASE_GLYPH,
                                gprops::MARK,
                                gprops::MARK,
                                gprops::BASE_GLYPH,
                            ]);
                        }
                        if let Some(cls) = buf.soa.clusters.get_mut(..4) {
                            cls.copy_from_slice(&[2, 0, 1, 3]);
                        }
                        if let Some(masks) = buf.soa.masks.get_mut(..4) {
                            masks.fill(0x80);
                        }
                        if let Some(p0) = buf.pos.v.get_mut(0) {
                            p0.y_offset = 15;
                            if cursive_parent {
                                p0.attach_type = super::super::gpos::ATTACH_TYPE_CURSIVE;
                                p0.attach_chain = 3;
                            }
                        }
                        if let Some(p3) = buf.pos.v.get_mut(3) {
                            p3.y_offset = 40;
                        }
                        buf.clean_tail = 4;
                        let mut lc = LazyLayoutCache::new();
                        lc.warm = true;
                        lc.glyph_lookups[GPOS].activate(&[6]);
                        lc.present = alloc::vec![6];
                        lc.column = alloc::vec![0, 1, 1, 0];
                        lc.column_len = 4;
                        lc.column_word = if known { 0 } else { usize::MAX };
                        let k1 = pair_cache::mark_key(0, 20, 10, 0).ok_or("k1")?;
                        let k2 = pair_cache::mark_key(0, 21, 10, 0).ok_or("k2")?;
                        lc.pairs.put_mark(
                            k1,
                            MarkResult {
                                offset: Some((10, 20)),
                            },
                        );
                        lc.pairs.put_mark(
                            k2,
                            MarkResult {
                                offset: Some((5, -10)),
                            },
                        );
                        buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
                        Ok(buf)
                    };

                    let mut b_known = mk_buf(true)?;
                    let mut b_slow = mk_buf(false)?;
                    let applied_known = {
                        let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_known);
                        ctx.set_lookup_mask(0x80);
                        apply_marks(&mut ctx, 0, Digest::full(), Kept::MarkBase)
                    };
                    let applied_slow = {
                        let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_slow);
                        ctx.set_lookup_mask(0x80);
                        apply_marks(&mut ctx, 0, Digest::full(), Kept::MarkBase)
                    };
                    assert_eq!(applied_known, applied_slow);
                    assert_eq!(b_known.successful, b_slow.successful);
                    assert_eq!(b_known.max_ops, b_slow.max_ops);
                    assert_eq!(b_known.broke, b_slow.broke);
                    assert_eq!(b_known.scratch_flags, b_slow.scratch_flags);
                    assert_eq!(b_known.soa.masks.get(..4), b_slow.soa.masks.get(..4));
                    assert_eq!(b_known.pos.v.get(..4), b_slow.pos.v.get(..4));
                }
            }
        }

        // Verify `have_output == true` bypasses `apply_known_marks` cleanly.
        let mk_have_out = |known_col: bool| -> Result<Buffer, &'static str> {
            let mut buf = Buffer::new();
            assert!(buf.ensure(2));
            buf.len = 2;
            buf.have_output = true;
            if let Some(cps) = buf.soa.codepoints.get_mut(..2) {
                cps.copy_from_slice(&[10, 20]);
            }
            if let Some(gps) = buf.soa.glyph_props.get_mut(..2) {
                gps.copy_from_slice(&[gprops::BASE_GLYPH, gprops::MARK]);
            }
            if let Some(cls) = buf.soa.clusters.get_mut(..2) {
                cls.copy_from_slice(&[0, 0]);
            }
            if let Some(masks) = buf.soa.masks.get_mut(..2) {
                masks.fill(0x80);
            }
            buf.clean_tail = 2;
            let mut lc = LazyLayoutCache::new();
            lc.warm = true;
            lc.glyph_lookups[GPOS].activate(&[6]);
            lc.present = alloc::vec![6];
            lc.column = alloc::vec![0, 1];
            lc.column_len = 2;
            lc.column_word = if known_col { 0 } else { usize::MAX };
            let k1 = pair_cache::mark_key(0, 20, 10, 0).ok_or("k1")?;
            lc.pairs.put_mark(
                k1,
                MarkResult {
                    offset: Some((12, 24)),
                },
            );
            buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
            Ok(buf)
        };
        let mut b_ho_known = mk_have_out(true)?;
        let mut b_ho_slow = mk_have_out(false)?;
        let a1 = {
            let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_ho_known);
            ctx.set_lookup_mask(0x80);
            apply_marks(&mut ctx, 0, Digest::full(), Kept::MarkBase)
        };
        let a2 = {
            let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_ho_slow);
            ctx.set_lookup_mask(0x80);
            apply_marks(&mut ctx, 0, Digest::full(), Kept::MarkBase)
        };
        assert_eq!(a1, a2);
        assert_eq!(b_ho_known.pos.v.get(..2), b_ho_slow.pos.v.get(..2));
        Ok(())
    }

    #[test]
    fn adr0493_i3_apply_present_col_dirty_and_zero_mask_parity() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];

        // GSUB with 66 SingleSubst lookups (words == 2):
        // Lookup 0: 10 -> 15 (run with mask = 0, must skip cleanly)
        // Lookup 1: 10 -> 11 (mutates glyph 0 in [10, 11], setting col_dirty)
        // Lookup 2: 11 -> 12 (present before lookup 1 due to glyph 1; must reload column via col_dirty for glyph 0 too)
        // Lookups 3..65: empty 0-subtable lookups (span into word 1)
        // Lookup 65 (word 1, bit 1): 12 -> 13 (exercises `words > 1` col_word load and cross-word present)
        let sub0 = [0u8, 2, 0, 8, 0, 1, 0, 15, 0, 1, 0, 1, 0, 10]; // cov=8, count=1, [15], Cov[10] (14B)
        let sub1 = [0u8, 2, 0, 8, 0, 1, 0, 11, 0, 1, 0, 1, 0, 10];
        let sub2 = [0u8, 2, 0, 8, 0, 1, 0, 12, 0, 1, 0, 1, 0, 11];
        let sub65 = [0u8, 2, 0, 8, 0, 1, 0, 13, 0, 1, 0, 1, 0, 12];
        let mut gsub_vec = Vec::new();
        // Header (10): ScriptList@10, FeatureList@30, LookupList@50
        gsub_vec.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 50]);
        // @10 ScriptList (20B): DFLT -> LangSys(feat=0)
        gsub_vec.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
        gsub_vec.extend([0, 4, 0, 0]);
        gsub_vec.extend([0, 0, 255, 255, 0, 1, 0, 0]);
        // @30 FeatureList (20B): ccmp -> 4 active lookups (0, 1, 2, 65)
        gsub_vec.extend([0, 1, b'c', b'c', b'm', b'p', 0, 8]);
        gsub_vec.extend([0, 0, 0, 4, 0, 0, 0, 1, 0, 2, 0, 65]);
        // @50 LookupList: count=66 -> header = 2 + 66*2 = 134 bytes
        let llist_hdr = 2usize.saturating_add(66usize.saturating_mul(2));
        let mut lbody = Vec::new();
        let mut loffs = Vec::with_capacity(66);
        for sub in [&sub0, &sub1, &sub2] {
            loffs.push(u16::try_from(llist_hdr.saturating_add(lbody.len())).map_err(|_| "loff")?);
            lbody.extend([0, 1, 0, 0, 0, 1, 0, 8]);
            lbody.extend(sub);
        }
        for _ in 3..65 {
            loffs.push(u16::try_from(llist_hdr.saturating_add(lbody.len())).map_err(|_| "loff")?);
            lbody.extend([0, 1, 0, 0, 0, 0]);
        }
        loffs.push(u16::try_from(llist_hdr.saturating_add(lbody.len())).map_err(|_| "loff")?);
        lbody.extend([0, 1, 0, 0, 0, 1, 0, 8]);
        lbody.extend(&sub65);
        gsub_vec.extend(66u16.to_be_bytes());
        for o in loffs {
            gsub_vec.extend(o.to_be_bytes());
        }
        gsub_vec.extend_from_slice(&lbody);

        // GPOS with 1 SinglePos fmt 1 lookup (10, 11 -> xPlacement=20, xAdvance=100).
        let gpos_sub = [
            0u8, 1, 0, 10, 0, 5, 0, 20, 0,
            100, // fmt=1, covOff=10, valFmt=0x0005, xPos=20, xAdv=100
            0, 1, 0, 2, 0, 10, 0, 11, // Coverage fmt1: 2 glyphs [10, 11]
        ];
        let mut gpos_vec = Vec::new();
        gpos_vec.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 44]);
        gpos_vec.extend([
            0, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 1, 0, 0,
        ]);
        gpos_vec.extend([0, 1, b'k', b'e', b'r', b'n', 0, 8, 0, 0, 0, 1, 0, 0]);
        gpos_vec.extend([0, 1, 0, 4]);
        gpos_vec.extend([0, 1, 0, 0, 0, 1, 0, 8]);
        gpos_vec.extend(&gpos_sub);

        let tables: [(&[u8; 4], &[u8]); 6] = [
            (b"GPOS", &gpos_vec),
            (b"GSUB", &gsub_vec),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(6u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 32]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            sfnt.extend(
                u32::try_from(dir_end.saturating_add(body.len()))
                    .map_err(|_| "off")?
                    .to_be_bytes(),
            );
            sfnt.extend(u32::try_from(data.len()).map_err(|_| "len")?.to_be_bytes());
            body.extend_from_slice(data);
            while body.len() & 3 != 0 {
                body.push(0);
            }
        }
        sfnt.extend_from_slice(&body);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);

        let mk_lookup = |index: u16, mask: Mask| super::super::map::LookupMap {
            index,
            auto_zwnj: true,
            auto_zwj: true,
            random: false,
            per_syllable: false,
            mask,
            feature_tag: sofel_font::read::Tag::new(b"ccmp"),
        };
        let stages = [super::super::map::StageMap {
            last_lookup: 4,
            pause: None,
            pause_changes_masks: true,
        }];
        let lookups = [
            mk_lookup(0, 0),
            mk_lookup(1, 0x80),
            mk_lookup(2, 0x80),
            mk_lookup(65, 0x80),
        ];
        // words = 2: all = [w0, w1], stage0 = [w0, w1]
        let all = [0b111u64, 0b10u64, 0b111u64, 0b10u64];

        let mk_buf = |table: usize, cps_in: &[u32], has_marks: bool| -> Buffer {
            let mut buf = Buffer::new();
            assert!(buf.ensure(cps_in.len()));
            buf.len = cps_in.len();
            if let Some(cps) = buf.soa.codepoints.get_mut(..cps_in.len()) {
                cps.copy_from_slice(cps_in);
            }
            if let Some(masks) = buf.soa.masks.get_mut(..cps_in.len()) {
                masks.fill(0x80);
            }
            if has_marks {
                buf.scratch_flags |= scratch::HAS_MARKS;
            }
            buf.clean_tail = cps_in.len();
            buf.update_digest();
            let mut lc = LazyLayoutCache::new();
            lc.warm = true;
            lc.sync_tables(
                plan.layout.font_serial,
                plan.layout.gsub.lookup_count(),
                plan.layout.gpos.lookup_count(),
                plan.layout.gdef.mark_set_count(),
            );
            buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
            collect_present(&plan, table, &mut buf);
            buf
        };

        // 1. words > 1 + mask==0 skip + col_dirty delayed reload + cross-word lookup 65.
        let mut b_fast = mk_buf(GSUB, &[10, 11], false);
        let mut b_unsafe = mk_buf(GSUB, &[10, 11], false);
        apply_present_inner::<GSUB, false>(&plan, &sf, &mut b_fast, &stages, &lookups, &all, 2);
        apply_present_inner::<GSUB, true>(&plan, &sf, &mut b_unsafe, &stages, &lookups, &all, 2);
        assert_eq!(b_fast.soa.codepoints.get(..2), Some(&[13, 13][..]));
        assert_eq!(
            b_fast.soa.codepoints.get(..2),
            b_unsafe.soa.codepoints.get(..2)
        );
        assert_eq!(b_fast.soa.masks.get(..2), b_unsafe.soa.masks.get(..2));

        // 2. Stage pause (`changed == true` -> re-collect present + digest; `reordered == true` fallback).
        fn pause_bump(
            _plan: &ShapePlan<'_>,
            _font: &ShapeFont<'_, '_, '_, '_, '_>,
            buf: &mut Buffer,
        ) -> bool {
            if let Some(cps) = buf.soa.codepoints.get_mut(..buf.len) {
                for cp in cps.iter_mut() {
                    if *cp == 11 {
                        *cp = 12;
                    }
                }
            }
            true
        }
        fn pause_reorder(
            _plan: &ShapePlan<'_>,
            _font: &ShapeFont<'_, '_, '_, '_, '_>,
            buf: &mut Buffer,
        ) -> bool {
            if let Some(cps) = buf.soa.codepoints.get_mut(..2) {
                cps.swap(0, 1);
            }
            buf.soa.reordered = true;
            false
        }
        let p_stages = [
            super::super::map::StageMap {
                last_lookup: 2,
                pause: Some(pause_bump),
                pause_changes_masks: true,
            },
            super::super::map::StageMap {
                last_lookup: 3,
                pause: Some(pause_reorder),
                pause_changes_masks: true,
            },
        ];
        let p_lookups = [mk_lookup(0, 0), mk_lookup(1, 0x80), mk_lookup(65, 0x80)];
        let p_ops = super::super::map::compile_present_ops(&p_stages, &p_lookups, 128);
        let mut p_fast = mk_buf(GSUB, &[10, 11], false);
        let mut p_unsafe = mk_buf(GSUB, &[10, 11], false);
        apply_present_ops_inner::<GSUB, false>(&plan, &sf, &mut p_fast, &p_ops, &p_lookups, 2);
        apply_present_ops_inner::<GSUB, true>(&plan, &sf, &mut p_unsafe, &p_ops, &p_lookups, 2);
        assert_eq!(p_fast.soa.codepoints.get(..2), Some(&[13, 13][..]));
        assert_eq!(
            p_fast.soa.codepoints.get(..2),
            p_unsafe.soa.codepoints.get(..2)
        );
        assert_eq!(
            p_fast.lazy_cache.as_deref().map(|lc| lc.column_word),
            Some(usize::MAX)
        );

        // 3. IS_GPOS = true parity (both gpos_no_marks = true and false).
        let gpos_stages = [super::super::map::StageMap {
            last_lookup: 1,
            pause: None,
            pause_changes_masks: true,
        }];
        let gpos_lookups = [super::super::map::LookupMap {
            index: 0,
            auto_zwnj: true,
            auto_zwj: true,
            random: false,
            per_syllable: false,
            mask: 0x80,
            feature_tag: sofel_font::read::Tag::new(b"kern"),
        }];
        let gpos_all = [0b1u64, 0b1u64];
        for has_marks in [false, true] {
            let mut g_fast = mk_buf(GPOS, &[10, 11], has_marks);
            let mut g_unsafe = mk_buf(GPOS, &[10, 11], has_marks);
            apply_present_inner::<GPOS, false>(
                &plan,
                &sf,
                &mut g_fast,
                &gpos_stages,
                &gpos_lookups,
                &gpos_all,
                1,
            );
            apply_present_inner::<GPOS, true>(
                &plan,
                &sf,
                &mut g_unsafe,
                &gpos_stages,
                &gpos_lookups,
                &gpos_all,
                1,
            );
            assert_eq!(g_fast.pos.v.get(..2), g_unsafe.pos.v.get(..2));
            assert_eq!(g_fast.pos.v.first().map(|p| p.x_offset), Some(20));
            assert_eq!(g_fast.pos.v.get(1).map(|p| p.x_advance), Some(100));
        }

        // 4. Empty buffer must cleanly hit `c.buffer.len == 0` guard without panic.
        let mut b_empty = mk_buf(GSUB, &[], false);
        apply_present_inner::<GSUB, false>(&plan, &sf, &mut b_empty, &stages, &lookups, &all, 2);
        assert_eq!(b_empty.len, 0);
        Ok(())
    }

    #[test]
    fn adr0493_i4_short_warm_later_ligature_max_ops_parity() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];

        // Multi-lookup GSUB: Lookup 0 SingleSubst (10 -> 15), Lookup 1 LigatureSubst ([15, 11] -> 25).
        let sub0 = [0u8, 2, 0, 8, 0, 1, 0, 15, 0, 1, 0, 1, 0, 10];
        let mut sub1 = Vec::new();
        // LigatureSubstFmt1: fmt=1, covOff=8, count=1, setOff=14; Cov(15); Set(count=1, off=4); Lig(25, 2, 11)
        sub1.extend([0, 1, 0, 8, 0, 1, 0, 14]);
        sub1.extend([0, 1, 0, 1, 0, 15]);
        sub1.extend([0, 1, 0, 4]);
        sub1.extend([0, 25, 0, 2, 0, 11]);

        let mut gsub_vec = Vec::new();
        // Header (10): ScriptList@10, FeatureList@32, LookupList@60
        gsub_vec.extend([0, 1, 0, 0, 0, 10, 0, 32, 0, 60]);
        // @10 ScriptList (22B): DFLT -> LangSys(feat=0, feat=1)
        gsub_vec.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
        gsub_vec.extend([0, 4, 0, 0]);
        gsub_vec.extend([0, 0, 255, 255, 0, 2, 0, 0, 0, 1]); // 22B (@10..32)
        // @32 FeatureList (28B): `ccmp` -> [0], `dlig` -> [1]
        gsub_vec.extend([
            0, 2, b'c', b'c', b'm', b'p', 0, 14, b'd', b'l', b'i', b'g', 0, 20,
        ]);
        gsub_vec.extend([0, 0, 0, 1, 0, 0]); // @46
        gsub_vec.extend([0, 0, 0, 1, 0, 1]); // @52
        // Wait: padded to @60 (2 zero bytes)
        gsub_vec.extend([0, 0]);
        // @60 LookupList (6B): count=2, offs=[6, 28]
        gsub_vec.extend([0, 2, 0, 6, 0, 28]);
        // Lookup 0 @66 (22B: 8 + 14)
        gsub_vec.extend([0, 1, 0, 0, 0, 1, 0, 8]);
        gsub_vec.extend(&sub0);
        // Lookup 1 @88 (28B: 8 + 20)
        gsub_vec.extend([0, 4, 0, 0, 0, 1, 0, 8]);
        gsub_vec.extend(&sub1);

        let tables: [(&[u8; 4], &[u8]); 5] = [
            (b"GSUB", &gsub_vec),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(5u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 16]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            sfnt.extend(
                u32::try_from(dir_end.saturating_add(body.len()))
                    .map_err(|_| "off")?
                    .to_be_bytes(),
            );
            sfnt.extend(u32::try_from(data.len()).map_err(|_| "len")?.to_be_bytes());
            body.extend_from_slice(data);
            while body.len() & 3 != 0 {
                body.push(0);
            }
        }
        sfnt.extend_from_slice(&body);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
        let mask = plan.map.global_mask;
        let lookups = [
            super::super::map::LookupMap {
                index: 0,
                auto_zwnj: true,
                auto_zwj: true,
                random: false,
                per_syllable: false,
                mask,
                feature_tag: sofel_font::read::Tag::new(b"ccmp"),
            },
            super::super::map::LookupMap {
                index: 1,
                auto_zwnj: true,
                auto_zwj: true,
                random: false,
                per_syllable: false,
                mask,
                feature_tag: sofel_font::read::Tag::new(b"dlig"),
            },
        ];
        let no_pause_stages = [super::super::map::StageMap {
            last_lookup: 2,
            pause: None,
            pause_changes_masks: true,
        }];
        fn noop_pause(
            _: &ShapePlan<'_>,
            _: &ShapeFont<'_, '_, '_, '_, '_>,
            _: &mut Buffer,
        ) -> bool {
            false
        }
        let paused_stages = [
            super::super::map::StageMap {
                last_lookup: 1,
                pause: Some(noop_pause),
                pause_changes_masks: true,
            },
            super::super::map::StageMap {
                last_lookup: 2,
                pause: None,
                pause_changes_masks: true,
            },
        ];

        for staged in [false, true] {
            let stages: &[super::super::map::StageMap] = if staged {
                &paused_stages
            } else {
                &no_pause_stages
            };
            for initial_ops in -1..=6i32 {
                let setup = |max_ops: i32| -> Buffer {
                    let mut b = Buffer::new();
                    assert!(b.ensure(6));
                    b.len = 6;
                    if let Some(cps) = b.soa.codepoints.get_mut(..6) {
                        cps.copy_from_slice(&[10, 11, 10, 11, 10, 11]);
                    }
                    if let Some(cls) = b.soa.clusters.get_mut(..6) {
                        cls.copy_from_slice(&[0, 1, 2, 3, 4, 5]);
                    }
                    if let Some(masks) = b.soa.masks.get_mut(..6) {
                        masks.fill(mask);
                    }
                    b.digest.add_range(10, 12);
                    b.clean_tail = 6;
                    b.max_ops = max_ops;
                    let mut lc = LazyLayoutCache::new();
                    lc.warm = true;
                    lc.sync_tables(
                        plan.layout.font_serial,
                        plan.layout.gsub.lookup_count(),
                        plan.layout.gpos.lookup_count(),
                        plan.layout.gdef.mark_set_count(),
                    );
                    b.lazy_cache = Some(alloc::boxed::Box::new(lc));
                    b
                };
                let mut b_fast = setup(initial_ops);
                let mut b_slow = setup(initial_ops);
                apply_short_warm_gsub::<false>(&plan, &sf, &mut b_fast, stages, &lookups);
                apply_short_warm_gsub::<true>(&plan, &sf, &mut b_slow, stages, &lookups);
                assert_eq!(
                    b_fast.successful, b_slow.successful,
                    "staged={staged} ops={initial_ops}"
                );
                assert_eq!(
                    b_fast.max_ops, b_slow.max_ops,
                    "staged={staged} ops={initial_ops}"
                );
                assert_eq!(b_fast.len, b_slow.len, "staged={staged} ops={initial_ops}");
                assert_eq!(
                    b_fast.soa.codepoints.get(..b_fast.len),
                    b_slow.soa.codepoints.get(..b_slow.len),
                    "staged={staged} ops={initial_ops}"
                );
                assert_eq!(
                    b_fast.soa.clusters.get(..b_fast.len),
                    b_slow.soa.clusters.get(..b_slow.len),
                    "staged={staged} ops={initial_ops}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn adr0494_i2_apply_marks_does_not_reenter_after_unsuccessful() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];

        // MarkBase fmt 1 subtable: mark=20 -> base=10, markAnchor=(0, 0), baseAnchor=(10, 20).
        // Header (12): fmt=1, mcov@12(6B), bcov@18(6B), classCount=1, marr@24(12B), barr@36(10B)
        #[rustfmt::skip]
        let mark_base_sub: [u8; 46] = [
            0, 1, 0, 12, 0, 18, 0, 1, 0, 24, 0, 36,
            0, 1, 0, 1, 0, 20,                      // mcov: [20]
            0, 1, 0, 1, 0, 10,                      // bcov: [10]
            0, 1, 0, 0, 0, 6, 0, 1, 0, 0, 0, 0,     // marr: count=1, rec=(0,6), anc=(1,0,0)
            0, 1, 0, 4, 0, 1, 0, 10, 0, 20,         // barr: count=1, off=4, anc=(1,10,20)
        ];
        let mut gpos_vec = Vec::new();
        // Header (10): ScriptList@10, FeatureList@30, LookupList@48
        gpos_vec.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 48]);
        // @10 ScriptList (20B): DFLT -> LangSys(feat=0)
        gpos_vec.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
        gpos_vec.extend([0, 4, 0, 0]);
        gpos_vec.extend([0, 0, 255, 255, 0, 1, 0, 0]);
        // @30 FeatureList (18B): `mark` -> [0]
        gpos_vec.extend([0, 1, b'm', b'a', b'r', b'k', 0, 10]);
        gpos_vec.extend([0, 0, 0, 1, 0, 0]);
        gpos_vec.extend([0, 0, 0, 0]); // pad to @48
        // @48 LookupList (4B): count=1, off=4
        gpos_vec.extend([0, 1, 0, 4]);
        // Lookup 0 @52 (8B header + 46B subtable)
        gpos_vec.extend([0, 4, 0, 0, 0, 1, 0, 8]);
        gpos_vec.extend(&mark_base_sub);

        let tables: [(&[u8; 4], &[u8]); 5] = [
            (b"GPOS", &gpos_vec),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(5u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 16]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            sfnt.extend(
                u32::try_from(dir_end.saturating_add(body.len()))
                    .map_err(|_| "off")?
                    .to_be_bytes(),
            );
            sfnt.extend(u32::try_from(data.len()).map_err(|_| "len")?.to_be_bytes());
            body.extend_from_slice(data);
            while body.len() & 3 != 0 {
                body.push(0);
            }
        }
        sfnt.extend_from_slice(&body);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);

        // Glyph 10 (base), Glyph 20 (mark, uncached -> KNOWN_FALLBACK -> apply_lazy_lookup_at exhausts max_ops=1),
        // Glyph 21 (mark, cached in lc.pairs -> must NOT be attached when loop restarts with !successful).
        let mk_buf = |known: bool| -> Result<Buffer, &'static str> {
            let mut buf = Buffer::new();
            assert!(buf.ensure(3));
            buf.len = 3;
            buf.max_ops = 1;
            if let Some(cps) = buf.soa.codepoints.get_mut(..3) {
                cps.copy_from_slice(&[10, 20, 21]);
            }
            if let Some(gps) = buf.soa.glyph_props.get_mut(..3) {
                gps.copy_from_slice(&[gprops::BASE_GLYPH, gprops::MARK, gprops::MARK]);
            }
            if let Some(cls) = buf.soa.clusters.get_mut(..3) {
                cls.copy_from_slice(&[0, 0, 0]);
            }
            if let Some(masks) = buf.soa.masks.get_mut(..3) {
                masks.fill(0x80);
            }
            buf.clean_tail = 3;
            let mut lc = LazyLayoutCache::new();
            lc.warm = true;
            lc.sync_tables(
                plan.layout.font_serial,
                plan.layout.gsub.lookup_count(),
                plan.layout.gpos.lookup_count(),
                plan.layout.gdef.mark_set_count(),
            );
            lc.glyph_lookups[GPOS].activate(&[10, 20, 21]);
            lc.present = alloc::vec![1];
            lc.column = alloc::vec![0, 1, 1];
            lc.column_len = 3;
            lc.column_word = if known { 0 } else { usize::MAX };
            // Only cache mark 21; leave mark 20 uncached so `apply_known_marks` returns KNOWN_FALLBACK.
            let k2 = pair_cache::mark_key(0, 21, 10, 0).ok_or("k2")?;
            lc.pairs.put_mark(
                k2,
                MarkResult {
                    offset: Some((5, -10)),
                },
            );
            buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
            Ok(buf)
        };

        let mut b_known = mk_buf(true)?;
        let mut b_slow = mk_buf(false)?;
        let applied_known = {
            let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_known);
            ctx.set_lookup_mask(0x80);
            apply_marks(&mut ctx, 0, Digest::full(), Kept::MarkBase)
        };
        let applied_slow = {
            let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_slow);
            ctx.set_lookup_mask(0x80);
            apply_marks(&mut ctx, 0, Digest::full(), Kept::MarkBase)
        };
        assert!(applied_known);
        assert_eq!(applied_known, applied_slow);
        assert!(!b_known.successful);
        assert_eq!(b_known.successful, b_slow.successful);
        assert_eq!(b_known.max_ops, -1);
        assert_eq!(b_known.max_ops, b_slow.max_ops);
        assert_eq!(b_known.pos.v.get(..3), b_slow.pos.v.get(..3));
        assert_eq!(b_known.pos.v.get(2).map(|p| p.attach_chain), Some(0));
        Ok(())
    }

    #[test]
    fn adr0497_i1_chain_fmt3_primary_coverage_within_and_unsafe_parity() -> Result<(), &'static str>
    {
        // Format 3 with bt=1, in=2, la=1 -> total required len = 4; primary coverage @ offset 20.
        // Header: fmt(2)=3, bt(2)=1, btCov[1](2)=26, in(2)=2, inCov[2](4)=[20,26], la(2)=1, laCov[1](2)=26, recCount(2)=0
        let mut fmt3 = Vec::new();
        fmt3.extend([0u8, 3, 0, 1, 0, 26, 0, 2, 0, 20, 0, 26, 0, 1, 0, 26, 0, 0]);
        while fmt3.len() < 20 {
            fmt3.push(0);
        }
        // @20: Coverage1([10]) (6 bytes)
        fmt3.extend([0u8, 1, 0, 1, 0, 10]);
        // @26: Coverage1([11]) (6 bytes)
        fmt3.extend([0u8, 1, 0, 1, 0, 11]);

        assert!(matches!(
            chain_fmt3_primary_coverage_within(&fmt3, 3),
            ChainFmt3Primary::ExceedsLen
        ));
        let ChainFmt3Primary::Cov(cov) = chain_fmt3_primary_coverage_within(&fmt3, 4) else {
            return Err("expected coverage at max_len=4");
        };
        assert_eq!(cov.get(GlyphId(10)), Some(0));
        assert_eq!(cov.get(GlyphId(11)), None);

        // in_count == 0 returns None.
        let fmt3_zero_in: [u8; 10] = [0, 3, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(matches!(
            chain_fmt3_primary_coverage_within(&fmt3_zero_in, 16),
            ChainFmt3Primary::None
        ));

        // Null coverage offset returns empty Cov (format 0), matching primary_coverage().
        let mut fmt3_null_cov = fmt3.clone();
        if let Some(slot) = fmt3_null_cov.get_mut(8..10) {
            slot.copy_from_slice(&[0, 0]);
        }
        let ChainFmt3Primary::Cov(null_cov) = chain_fmt3_primary_coverage_within(&fmt3_null_cov, 8)
        else {
            return Err("expected empty coverage for null cov_off");
        };
        assert_eq!(null_cov.format(), 0);

        // Format 1 falls back to ChainedSequenceContext::primary_coverage.
        let fmt1: [u8; 12] = [0, 1, 0, 6, 0, 0, 0, 1, 0, 1, 0, 42];
        let ChainFmt3Primary::Cov(cov1) = chain_fmt3_primary_coverage_within(&fmt1, 1) else {
            return Err("expected fmt1 cov");
        };
        assert_eq!(cov1.get(GlyphId(42)), Some(0));

        // Invalid fmt 3 subtable (in_count == 0) followed by a valid fmt 3 subtable must keep
        // `entry.pos` identical between TRACK_UNSAFE=false and TRACK_UNSAFE=true.
        let mut lookup_buf = Vec::new();
        // Lookup header: type=6 (CHAIN_CONTEXT), flag=0, subTableCount=2
        let sub0_off = 10u16;
        let sub1_off = sub0_off.wrapping_add(u16::try_from(fmt3_zero_in.len()).unwrap_or(0));
        lookup_buf.extend([0u8, 6, 0, 0, 0, 2]);
        lookup_buf.extend(sub0_off.to_be_bytes());
        lookup_buf.extend(sub1_off.to_be_bytes());
        lookup_buf.extend(&fmt3_zero_in);
        lookup_buf.extend(&fmt3);
        let raw_lookup =
            sofel_font::read::layout::Lookup::new(&lookup_buf).map_err(|_| "lookup")?;
        let mut sc_false = ColdScratch::<sofel_font::read::gsub::SubstSubtable<'_>, u32>::new();
        let mut sc_true = ColdScratch::<sofel_font::read::gsub::SubstSubtable<'_>, u32>::new();
        let (hm_f, skip_f, ctx_f) = collect_cold_gsub_subtables::<false, u32, 32>(
            raw_lookup,
            0,
            &[11, 10, 11, 11],
            0b1111,
            true,
            &mut sc_false,
            &mut None,
        );
        let (hm_t, skip_t, ctx_t) = collect_cold_gsub_subtables::<true, u32, 32>(
            raw_lookup,
            0,
            &[11, 10, 11, 11],
            0b1111,
            true,
            &mut sc_true,
            &mut None,
        );
        assert_eq!(hm_f, hm_t);
        assert_eq!(skip_f, skip_t);
        assert_eq!(ctx_f, ctx_t);
        assert_eq!(sc_false.inline_len, 1);
        assert_eq!(sc_true.inline_len, 1);
        assert_eq!(
            sc_false
                .inline
                .first()
                .and_then(|o| o.as_ref())
                .map(|e| e.pos),
            sc_true
                .inline
                .first()
                .and_then(|o| o.as_ref())
                .map(|e| e.pos)
        );
        assert_eq!(
            sc_false
                .inline
                .first()
                .and_then(|o| o.as_ref())
                .map(|e| e.pos),
            Some(0)
        );

        // End-to-end cold GSUB with TRACK_UNSAFE=false vs TRACK_UNSAFE=true (PRODUCE_UNSAFE_TO_CONCAT)
        // on a format-3 ChainContext lookup whose min length (3) exceeds buffer len (2).
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 32];
        let cmap = [
            0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12, 0, 4, 0, 32, 0, 0, 0, 2, 0, 2, 0, 0, 0, 0, 0,
            0x42, 0xFF, 0xFF, 0, 0, 0, 0x41, 0xFF, 0xFF, 0, 0, 0, 0xCF, 0, 1, 0, 0,
        ]; // 'A'(0x41)->10, 'B'(0x42)->11

        // Lookup 0: SingleSubst 10 -> 12. Lookup 1: ChainContext fmt3 (bt=1[10], in=1[11], la=1[10], rec=(0,0)).
        let sub_single: [u8; 14] = [0, 2, 0, 6, 0, 1, 0, 1, 0, 1, 0, 10, 0, 12];
        let mut sub_chain = Vec::new();
        sub_chain.extend([
            0u8, 3, 0, 1, 0, 20, 0, 1, 0, 26, 0, 1, 0, 20, 0, 1, 0, 0, 0, 0,
        ]);
        sub_chain.extend([0u8, 1, 0, 1, 0, 10]); // @20: [10]
        sub_chain.extend([0u8, 1, 0, 1, 0, 11]); // @26: [11]

        let mut gsub = Vec::new();
        gsub.extend([0u8, 1, 0, 0, 0, 10, 0, 30, 0, 48]);
        gsub.extend([
            0u8, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 1, 0, 0,
        ]);
        gsub.extend([
            0u8, 1, b'c', b'a', b'l', b't', 0, 10, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0,
        ]);
        let l0_off = 6u16;
        let l1_off = l0_off
            .wrapping_add(8u16)
            .wrapping_add(u16::try_from(sub_single.len()).unwrap_or(0));
        gsub.extend([0u8, 2]);
        gsub.extend(l0_off.to_be_bytes());
        gsub.extend(l1_off.to_be_bytes());
        gsub.extend([0u8, 1, 0, 0, 0, 1, 0, 8]);
        gsub.extend(&sub_single);
        gsub.extend([0u8, 6, 0, 0, 0, 1, 0, 8]);
        gsub.extend(&sub_chain);

        let tables: [(&[u8; 4], &[u8]); 6] = [
            (b"GSUB", &gsub),
            (b"cmap", &cmap),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(6u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 32]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            sfnt.extend(
                u32::try_from(dir_end.saturating_add(body.len()))
                    .map_err(|_| "off")?
                    .to_be_bytes(),
            );
            sfnt.extend(u32::try_from(data.len()).map_err(|_| "len")?.to_be_bytes());
            body.extend_from_slice(data);
            while body.len() & 3 != 0 {
                body.push(0);
            }
        }
        sfnt.extend_from_slice(&body);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let eager = plan.clone().with_eager_lookups();
        let scale = crate::Scale::unscaled(&font);

        for flags in [
            crate::BufferFlags::DEFAULT,
            crate::BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
        ] {
            let mut b1 = crate::UnicodeBuffer::new();
            b1.set_flags(flags);
            b1.push(0x41, 0);
            b1.push(0x42, 1);
            let out1 = crate::shape(instance, &scale, &plan, b1);

            let mut b2 = crate::UnicodeBuffer::new();
            b2.set_flags(flags);
            b2.push(0x41, 0);
            b2.push(0x42, 1);
            let out2 = crate::shape(instance, &scale, &eager, b2);

            let g1: Vec<_> = out1
                .glyph_infos()
                .iter()
                .map(|i| (i.glyph, i.cluster, i.flags))
                .collect();
            let g2: Vec<_> = out2
                .glyph_infos()
                .iter()
                .map(|i| (i.glyph, i.cluster, i.flags))
                .collect();
            assert_eq!(g1, g2);
        }
        Ok(())
    }

    #[test]
    fn adr0497_i2_known_marks_specialized_kind_props_and_attach_chain_parity()
    -> Result<(), &'static str> {
        let sfnt = minimal_test_sfnt()?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "minimal sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);

        for kind in [Kept::MarkBase, Kept::MarkLig, Kept::MarkMark] {
            for lprops in [0u32, u32::from(lookup_flag::IGNORE_LIGATURES), 0x0100] {
                for cl in [
                    ClusterLevel::MonotoneGraphemes,
                    ClusterLevel::MonotoneCharacters,
                    ClusterLevel::Characters,
                    ClusterLevel::Graphemes,
                ] {
                    let mk_buf = |known: bool| -> Result<Buffer, &'static str> {
                        let mut buf = Buffer::new();
                        assert!(buf.ensure(4));
                        buf.len = 4;
                        buf.cluster_level = cl;
                        buf.max_ops = 16;
                        if let Some(cps) = buf.soa.codepoints.get_mut(..4) {
                            cps.copy_from_slice(&[10, 20, 21, 10]);
                        }
                        if let Some(gps) = buf.soa.glyph_props.get_mut(..4) {
                            gps.copy_from_slice(&[
                                gprops::BASE_GLYPH,
                                gprops::MARK | (1u16 << 8),
                                gprops::MARK | (2u16 << 8),
                                gprops::BASE_GLYPH,
                            ]);
                        }
                        if let Some(cls) = buf.soa.clusters.get_mut(..4) {
                            cls.copy_from_slice(&[3, 1, 2, 4]);
                        }
                        if let Some(masks) = buf.soa.masks.get_mut(..4) {
                            masks.fill(0x80);
                        }
                        if kind == Kept::MarkLig
                            && let Some([c0, c1, c2, ..]) = buf.soa.cold.get_mut(..4)
                        {
                            c0.lig_props = (1 << 5) | crate::buffer::IS_LIG_BASE | 2;
                            c1.lig_props = (1 << 5) | 1;
                            c2.lig_props = (1 << 5) | 1;
                        }
                        if let Some(p0) = buf.pos.v.get_mut(0) {
                            p0.y_offset = 12;
                            // attach_chain == 0 skips resolve_cross_offset even when ATTACH_TYPE_CURSIVE is set.
                            p0.attach_type = super::super::gpos::ATTACH_TYPE_CURSIVE;
                            p0.attach_chain = 0;
                        }
                        buf.clean_tail = 4;
                        let mut lc = LazyLayoutCache::new();
                        lc.warm = true;
                        lc.glyph_lookups[GPOS].activate(&[6]);
                        lc.present = alloc::vec![6];
                        lc.column = alloc::vec![0, 1, 1, 0];
                        lc.column_len = 4;
                        lc.column_word = if known { 0 } else { usize::MAX };
                        let comp = if kind == Kept::MarkLig { 1 } else { 0 };
                        let base_cp = if kind == Kept::MarkMark { 20 } else { 10 };
                        if let Some(k1) = pair_cache::mark_key(0, 20, 10, comp) {
                            lc.pairs.put_mark(
                                k1,
                                MarkResult {
                                    offset: Some((4, 8)),
                                },
                            );
                        }
                        if let Some(k2) = pair_cache::mark_key(0, 21, base_cp, comp) {
                            lc.pairs.put_mark(
                                k2,
                                MarkResult {
                                    offset: Some((6, -12)),
                                },
                            );
                        }
                        buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
                        Ok(buf)
                    };

                    let mut dig = Digest::default();
                    dig.add(20);
                    dig.add(21);
                    let mut b_known = mk_buf(true)?;
                    let mut b_slow = mk_buf(false)?;
                    let (ak, lb_k, lbu_k) = {
                        let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_known);
                        ctx.set_lookup_mask(0x80);
                        ctx.set_lookup_props(lprops);
                        let a = apply_marks(&mut ctx, 0, dig, kind);
                        (a, ctx.last_base, ctx.last_base_until)
                    };
                    let (as_, lb_s, lbu_s) = {
                        let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_slow);
                        ctx.set_lookup_mask(0x80);
                        ctx.set_lookup_props(lprops);
                        let a = apply_marks(&mut ctx, 0, dig, kind);
                        (a, ctx.last_base, ctx.last_base_until)
                    };
                    assert_eq!(
                        ak, as_,
                        "applied mismatch kind={kind:?} lprops={lprops:#x} cl={cl:?}"
                    );
                    assert_eq!(lb_k, lb_s);
                    assert!(lbu_k <= lbu_s);
                    assert_eq!(b_known.pos.v.get(..4), b_slow.pos.v.get(..4));
                    assert_eq!(b_known.soa.masks.get(..4), b_slow.soa.masks.get(..4));
                }
            }
        }

        // Verify `last_base` and `last_base_until` writeback preserves the in-loop update `(Some(0), 1)`
        // (`before`) when a subsequent mark hits a `MULTIPLIED` base (`comp != 0`).
        let mut b_mult = Buffer::new();
        assert!(b_mult.ensure(4));
        b_mult.len = 4;
        b_mult.max_ops = 16;
        if let Some(cps) = b_mult.soa.codepoints.get_mut(..4) {
            cps.copy_from_slice(&[10, 20, 11, 21]);
        }
        if let Some(gps) = b_mult.soa.glyph_props.get_mut(..4) {
            gps.copy_from_slice(&[
                gprops::BASE_GLYPH,
                gprops::MARK,
                gprops::BASE_GLYPH | gprops::MULTIPLIED,
                gprops::MARK,
            ]);
        }
        if let Some(masks) = b_mult.soa.masks.get_mut(..4) {
            masks.fill(0x80);
        }
        if let Some(c2) = b_mult.soa.cold.get_mut(2) {
            c2.lig_props = 1; // comp != 0 on MULTIPLIED glyph -> KNOWN_FALLBACK
        }
        b_mult.clean_tail = 4;
        let mut lc = LazyLayoutCache::new();
        lc.warm = true;
        lc.glyph_lookups[GPOS].activate(&[6]);
        lc.present = alloc::vec![6];
        lc.column = alloc::vec![0, 1, 0, 1];
        lc.column_len = 4;
        lc.column_word = 0;
        if let Some(k1) = pair_cache::mark_key(0, 20, 10, 0) {
            lc.pairs.put_mark(
                k1,
                MarkResult {
                    offset: Some((2, 4)),
                },
            );
        }
        b_mult.lazy_cache = Some(alloc::boxed::Box::new(lc));
        let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_mult);
        ctx.set_lookup_mask(0x80);
        ctx.last_base = Some(99);
        ctx.last_base_until = 0;
        let (applied, stop) = apply_known_marks(&mut ctx, 0, Kept::MarkBase);
        assert!(applied);
        assert_eq!(stop, KNOWN_FALLBACK);
        assert_eq!(ctx.last_base, Some(0));
        assert_eq!(ctx.last_base_until, 1);
        Ok(())
    }

    #[test]
    fn adr0498_i1_chain_fmt3_raw_prefilter_truncation_coverage_and_unsafe_parity()
    -> Result<(), &'static str> {
        // Build a valid format 3 subtable: bt=1, in=2, la=1, rec=1.
        // Header: fmt=3, bt=1, btCov[0]=24, in=2, inCov=[30, 36], la=1, laCov[0]=42, rec=1, (seq=0, lid=0).
        // Offsets: 2 + 2 + 2 + 2 + 4 + 2 + 2 + 2 + 4 = 22 bytes; pad to 24.
        let mut valid = Vec::new();
        valid.extend([
            0u8, 3, 0, 1, 0, 24, 0, 2, 0, 30, 0, 36, 0, 1, 0, 42, 0, 1, 0, 0, 0, 0,
        ]);
        while valid.len() < 24 {
            valid.push(0);
        }
        // @24: Coverage1([10]) (6 bytes)
        valid.extend([0u8, 1, 0, 1, 0, 10]);
        // @30: Coverage1([11]) (6 bytes)
        valid.extend([0u8, 1, 0, 1, 0, 11]);
        // @36: Coverage1([12]) (6 bytes)
        valid.extend([0u8, 1, 0, 1, 0, 12]);
        // @42: Coverage3([13]) (fmt=3, count=1 (3B), gid=13 (3B) = 8 bytes) -> tests fmt 3 Coverage fallback!
        valid.extend([0u8, 3, 0, 0, 1, 0, 0, 13]);

        // Truncated bt, truncated in, in_count=0, truncated la, truncated rec_len all match context.rs -> None.
        assert!(matches!(
            chain_fmt3_raw(valid.get(..4).unwrap_or(&[]), 8),
            ChainFmt3Raw::None
        ));
        assert!(matches!(
            chain_fmt3_raw(valid.get(..6).unwrap_or(&[]), 8),
            ChainFmt3Raw::None
        ));
        let mut zero_in = valid.clone();
        if let Some(s) = zero_in.get_mut(6..8) {
            s.copy_from_slice(&[0, 0]);
        }
        assert!(matches!(chain_fmt3_raw(&zero_in, 8), ChainFmt3Raw::None));
        assert!(matches!(
            chain_fmt3_raw(valid.get(..14).unwrap_or(&[]), 8),
            ChainFmt3Raw::None
        ));
        assert!(matches!(
            chain_fmt3_raw(valid.get(..20).unwrap_or(&[]), 8),
            ChainFmt3Raw::None
        ));
        assert!(matches!(
            chain_fmt3_raw(&valid, 3),
            ChainFmt3Raw::ExceedsLen
        ));
        assert!(matches!(
            chain_fmt3_raw(&valid, 4),
            ChainFmt3Raw::Fmt3 { .. }
        ));

        // Verify cov_raw_contains + hit_mask_raw / hit_mask_memo_raw across fmt 1, 2, 3, 4, empty, and truncated.
        let cov1: [u8; 8] = [0, 1, 0, 2, 0, 10, 0, 12];
        let cov2: [u8; 10] = [0, 2, 0, 1, 0, 20, 0, 22, 0, 0];
        let cov2_inv: [u8; 10] = [0, 2, 0, 1, 0, 22, 0, 20, 0, 0];
        let cov3: [u8; 8] = [0, 3, 0, 0, 1, 0, 0, 13];
        let cov4: [u8; 14] = [0, 4, 0, 0, 1, 0, 0, 30, 0, 0, 32, 0, 0, 0];
        let cov2_empty: [u8; 4] = [0, 2, 0, 0];
        let cov1_trunc: [u8; 6] = [0, 1, 0, 2, 0, 10];
        let cov2_trunc: [u8; 6] = [0, 2, 0, 1, 0, 10];
        assert!(cov_raw_contains(&cov1, 10));
        assert!(!cov_raw_contains(&cov1, 11));
        assert!(cov_raw_contains(&cov2, 21));
        assert!(!cov_raw_contains(&cov2_inv, 21));
        assert!(cov_raw_contains(&cov3, 13));
        assert!(cov_raw_contains(&cov4, 31));
        assert!(!cov_raw_contains(&[], 10));
        assert!(!cov_raw_contains(&[0, 1, 0, 1], 10));
        assert!(!cov_raw_contains(&cov2_empty, 10));
        assert!(!cov_raw_contains(&cov1_trunc, 10));
        assert!(!cov_raw_contains(&cov2_trunc, 10));

        let mut uniq = ColdBufferUnique::<u32, 32>::new();
        uniq.ensure(&[10, 12, 13, 21, 31]);
        assert_eq!(uniq.hit_mask_raw(&cov1, 0b1_1111), 0b0_0011);
        assert_eq!(uniq.hit_mask_raw(&cov2, 0b1_1111), 0b0_1000);
        assert_eq!(uniq.hit_mask_raw(&cov2_inv, 0b1_1111), 0);
        assert_eq!(uniq.hit_mask_raw(&cov3, 0b1_1111), 0b0_0100);
        assert_eq!(uniq.hit_mask_raw(&cov4, 0b1_1111), 0b1_0000);
        assert_eq!(uniq.hit_mask_raw(&[0, 1, 0, 0], 0b1_1111), 0);
        assert_eq!(uniq.hit_mask_raw(&cov2_empty, 0b1_1111), 0);
        assert_eq!(uniq.hit_mask_raw(&cov1_trunc, 0b1_1111), 0);
        assert_eq!(uniq.hit_mask_raw(&cov2_trunc, 0b1_1111), 0);

        // Direct hit_mask_memo_raw miss -> cache hit -> active_props masking with base_addr != 0.
        let memo_base = cov1.as_ptr().addr();
        assert_eq!(uniq.hit_mask_memo_raw(&cov1, memo_base, 0b1_1111), 0b0_0011);
        assert_eq!(uniq.hit_mask_memo_raw(&cov1, memo_base, 0b0_0010), 0b0_0010);
        assert_eq!(uniq.hit_mask_memo_raw(&cov1, memo_base, 0b0_0001), 0b0_0001);

        // Verify collect_cold_gsub_subtables<false> vs <true> on:
        // sub0 = invalid (in_count=0), sub1 = primary hits (11) but la (13) misses -> prefilter drops before parse,
        // sub2 = valid surviving fmt 3 (10, 11, 12, 13) with fmt 3 Coverage fallback.
        let mut no_la_hit = valid.clone();
        if let Some(s) = no_la_hit.get_mut(14..16) {
            s.copy_from_slice(&[0, 24]); // la = 10, not 13
        }
        let subs: [&[u8]; 3] = [&zero_in, &no_la_hit, &valid];
        let hdr_len = 6usize.wrapping_add(subs.len().wrapping_mul(2));
        let mut lookup_buf = alloc::vec![0u8; hdr_len];
        if let Some(hdr) = lookup_buf.get_mut(0..6) {
            hdr.copy_from_slice(&[0, 6, 0, 0, 0, 3]);
        }
        let mut off = hdr_len;
        for (i, s) in subs.iter().enumerate() {
            let at = 6usize.wrapping_add(i.wrapping_mul(2));
            let off_b = u16::try_from(off).unwrap_or(0).to_be_bytes();
            if let Some(dst) = lookup_buf.get_mut(at..at + 2) {
                dst.copy_from_slice(&off_b);
            }
            lookup_buf.extend_from_slice(s);
            off = off.wrapping_add(s.len());
        }
        let raw_lookup =
            sofel_font::read::layout::Lookup::new(&lookup_buf).map_err(|_| "lookup")?;
        let base_addr = lookup_buf.as_ptr().addr();
        let mut sc_f = ColdScratch::<sofel_font::read::gsub::SubstSubtable<'_>, u32>::new();
        let mut sc_t = ColdScratch::<sofel_font::read::gsub::SubstSubtable<'_>, u32>::new();
        let mut u_f = None;
        let mut u_t = None;
        let res_f = collect_cold_gsub_subtables::<false, u32, 32>(
            raw_lookup,
            base_addr,
            &[10, 11, 12, 13],
            0b1111,
            true,
            &mut sc_f,
            &mut u_f,
        );
        let res_t = collect_cold_gsub_subtables::<true, u32, 32>(
            raw_lookup,
            base_addr,
            &[10, 11, 12, 13],
            0b1111,
            true,
            &mut sc_t,
            &mut u_t,
        );
        assert_eq!(res_f.0, res_t.0);
        assert!(res_f.1);
        assert!(!res_t.1);
        assert_eq!(res_f.2, res_t.2);
        assert_eq!(sc_f.inline_len, 1);
        assert_eq!(sc_t.inline_len, 2);
        assert_eq!(
            sc_f.inline.first().and_then(|o| o.as_ref()).map(|e| e.pos),
            Some(1)
        );
        assert_eq!(
            sc_t.inline.get(1).and_then(|o| o.as_ref()).map(|e| e.pos),
            Some(1)
        );

        // With invalid [in_count=0, truncated rec_len] before valid fmt 3, both agree on pos=0 and skipped_any=false.
        // Place trunc_rec at the end of lookup_buf2 so `subtable_data(1)` is truly 20 bytes long.
        let trunc_rec: [u8; 20] = [0, 3, 0, 0, 0, 1, 0, 14, 0, 0, 0, 3, 0, 0, 0, 1, 0, 1, 0, 10];
        let hdr_len2 = 12usize;
        let off0 = hdr_len2;
        let off2 = off0.wrapping_add(zero_in.len());
        let off1 = off2.wrapping_add(valid.len());
        let mut lookup_buf2 = alloc::vec![0u8; hdr_len2];
        if let Some(hdr) = lookup_buf2.get_mut(0..12) {
            let b0 = u16::try_from(off0).unwrap_or(0).to_be_bytes();
            let b1 = u16::try_from(off1).unwrap_or(0).to_be_bytes();
            let b2 = u16::try_from(off2).unwrap_or(0).to_be_bytes();
            hdr.copy_from_slice(&[0, 6, 0, 0, 0, 3, b0[0], b0[1], b1[0], b1[1], b2[0], b2[1]]);
        }
        lookup_buf2.extend_from_slice(&zero_in);
        lookup_buf2.extend_from_slice(&valid);
        lookup_buf2.extend_from_slice(&trunc_rec);
        let raw_lookup2 =
            sofel_font::read::layout::Lookup::new(&lookup_buf2).map_err(|_| "lookup2")?;
        let mut sc_f2 = ColdScratch::<sofel_font::read::gsub::SubstSubtable<'_>, u32>::new();
        let mut sc_t2 = ColdScratch::<sofel_font::read::gsub::SubstSubtable<'_>, u32>::new();
        let r_f2 = collect_cold_gsub_subtables::<false, u32, 32>(
            raw_lookup2,
            0,
            &[10, 11, 12, 13],
            0b1111,
            true,
            &mut sc_f2,
            &mut None,
        );
        let r_t2 = collect_cold_gsub_subtables::<true, u32, 32>(
            raw_lookup2,
            0,
            &[10, 11, 12, 13],
            0b1111,
            true,
            &mut sc_t2,
            &mut None,
        );
        assert_eq!(r_f2, r_t2);
        assert_eq!(
            sc_f2.inline.first().and_then(|o| o.as_ref()).map(|e| e.pos),
            Some(0)
        );
        assert_eq!(
            sc_t2.inline.first().and_then(|o| o.as_ref()).map(|e| e.pos),
            Some(0)
        );
        Ok(())
    }

    #[test]
    fn adr0498_i2_hit_mask_max_cp_over_u16_and_fmt2_inverted_range_parity()
    -> Result<(), &'static str> {
        let oracle = |cov: &Coverage<'_>, cps: &[u32]| -> u32 {
            cps.iter().enumerate().fold(0u32, |acc, (i, &cp)| {
                if cov.get(GlyphId(cp)).is_some() {
                    acc | (1u32 << i)
                } else {
                    acc
                }
            })
        };
        let cps_u16 = [0x1_0001u32, 5, 10, 20, 25];
        let mut uniq = ColdBufferUnique::<u32, 32>::new();
        // max_cp > 0xFFFF triggers !all_u16 path.
        uniq.ensure(&cps_u16);
        // Fmt 1 multi-record (sorted) and unsorted (bounded = false).
        let cov1_sorted =
            Coverage::new(&[0, 1, 0, 3, 0, 5, 0, 15, 0, 25]).map_err(|_| "cov1_sorted")?;
        let cov1_unsorted_bytes = [0u8, 1, 0, 3, 0, 25, 0, 5, 0, 10];
        let cov1_unsorted = Coverage::new(&cov1_unsorted_bytes).map_err(|_| "cov1_unsorted")?;
        assert_eq!(uniq.hit_mask(&cov1_sorted, 0b1_1111), 0b1_0010);
        // Unsorted fmt 1 matches Coverage::get oracle (cp=5 and cp=10 hit -> 0b0_0110).
        assert_eq!(
            uniq.hit_mask(&cov1_unsorted, 0b1_1111),
            oracle(&cov1_unsorted, &cps_u16)
        );
        assert_eq!(uniq.hit_mask(&cov1_unsorted, 0b1_1111), 0b0_0110);
        assert_eq!(
            cov_raw_contains(&cov1_unsorted_bytes, 5),
            cov1_unsorted.get(GlyphId(5)).is_some()
        );

        // Fmt 2 multi-record: [10..12], inverted [22..18] (must NOT match 20!), [24..26].
        let cov2_multi = Coverage::new(&[
            0, 2, 0, 3, 0, 10, 0, 12, 0, 0, 0, 22, 0, 18, 0, 3, 0, 24, 0, 26, 0, 10,
        ])
        .map_err(|_| "cov2_multi")?;
        // Fmt 2 with an inverted middle record [(10, 20), (22, 18), (24, 26)] and cp=19.
        let cps_inv2 = [19u32, 20, 22, 25];
        let mut uniq_inv2 = ColdBufferUnique::<u32, 32>::new();
        uniq_inv2.ensure(&cps_inv2);
        let cov2_inv_mid_bytes = [
            0u8, 2, 0, 3, 0, 10, 0, 20, 0, 0, 0, 22, 0, 18, 0, 11, 0, 24, 0, 26, 0, 11,
        ];
        let cov2_inv_mid = Coverage::new(&cov2_inv_mid_bytes).map_err(|_| "cov2_inv_mid")?;
        assert_eq!(
            uniq_inv2.hit_mask(&cov2_inv_mid, 0b1111),
            oracle(&cov2_inv_mid, &cps_inv2)
        );
        assert_eq!(
            cov_raw_contains(&cov2_inv_mid_bytes, 19),
            cov2_inv_mid.get(GlyphId(19)).is_some()
        );
        // Inverted single-record [22..18].
        let cov2_single_inv =
            Coverage::new(&[0, 2, 0, 1, 0, 22, 0, 18, 0, 0]).map_err(|_| "cov2_single_inv")?;
        // Empty coverages.
        let cov1_empty = Coverage::new(&[0, 1, 0, 0]).map_err(|_| "cov1_empty")?;
        let cov2_empty = Coverage::new(&[0, 2, 0, 0]).map_err(|_| "cov2_empty")?;
        assert_eq!(uniq.hit_mask(&cov2_multi, 0b1_1111), 0b1_0100);
        assert_eq!(uniq.hit_mask(&cov2_single_inv, 0b1_1111), 0);
        assert_eq!(uniq.hit_mask(&Coverage::empty(), 0b1_1111), 0);
        assert_eq!(uniq.hit_mask(&cov1_empty, 0b1_1111), 0);
        assert_eq!(uniq.hit_mask(&cov2_empty, 0b1_1111), 0);
        assert_eq!(uniq.hit_mask_memo(&Coverage::empty(), 1, 0b1_1111), 0);

        // min_cp > 0xFFFF returns 0 immediately.
        let mut high = ColdBufferUnique::<u32, 32>::new();
        high.ensure(&[0x1_0001, 0x1_0002]);
        assert_eq!(high.hit_mask(&cov1_sorted, 0b11), 0);
        assert_eq!(high.hit_mask(&cov2_multi, 0b11), 0);
        Ok(())
    }

    #[test]
    fn adr0499_i2_column_tail_only_in_lookup_and_clean_tail_advance() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let maxp = [0u8, 0, 0x50, 0, 0, 30];
        let mut gsub_vec = Vec::new();
        // Header (10): ScriptList@10, FeatureList@30, LookupList@44
        gsub_vec.extend([0, 1, 0, 0, 0, 10, 0, 30, 0, 44]);
        // @10 ScriptList (20): DFLT -> Script@18 -> LangSys@22 (feat 0)
        gsub_vec.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
        gsub_vec.extend([0, 4, 0, 0]);
        gsub_vec.extend([0, 0, 255, 255, 0, 1, 0, 0]);
        // @30 FeatureList (14): liga -> Feature@38 (lookup 0)
        gsub_vec.extend([0, 1, b'l', b'i', b'g', b'a', 0, 8]);
        gsub_vec.extend([0, 0, 0, 1, 0, 0]);
        // @44 LookupList: count=1, off[0]=4 -> Lookup@48
        gsub_vec.extend([0, 1, 0, 4]);
        // @48 Lookup: SingleSubst (ty=1), flag=0, count=1, off[0]=8 -> Subtable@56
        gsub_vec.extend([0, 1, 0, 0, 0, 1, 0, 8]);
        // @56 SingleSubstFormat1: fmt=1, covOff=6 (Cov@62), delta=+10 (10 -> 20)
        gsub_vec.extend([0, 1, 0, 6, 0, 10]);
        // @62 CoverageFormat1: fmt=1, count=1, glyph=10
        gsub_vec.extend([0, 1, 0, 1, 0, 10]);

        let mut sfnt = Vec::new();
        let tables: &[(&[u8; 4], &[u8])] =
            &[(b"GSUB", &gsub_vec), (b"head", &head), (b"maxp", &maxp)];
        let dir_end = 12usize + tables.len() * 16;
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(
            &u16::try_from(tables.len())
                .map_err(|_| "tables")?
                .to_be_bytes(),
        );
        sfnt.extend_from_slice(&[0u8; 6]);
        let mut off = dir_end;
        for (tag, data) in tables {
            sfnt.extend_from_slice(*tag);
            sfnt.extend_from_slice(&0u32.to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(off).map_err(|_| "off")?.to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(data.len()).map_err(|_| "len")?.to_be_bytes());
            off += (data.len() + 3) & !3;
        }
        for (_, data) in tables {
            sfnt.extend_from_slice(data);
            while sfnt.len() % 4 != 0 {
                sfnt.push(0);
            }
        }

        let font = sofel_font::Font::new(&sfnt, 0)
            .map_err(|_| "font")?
            .with_shaping_tables();
        let inst = font.default_instance();
        let props = crate::ResolvedProperties {
            direction: crate::Direction::Ltr,
            script: crate::Script::from_iso15924(b"Latn"),
            language: None,
        };
        let plan = ShapePlan::new(inst, props, &[]);
        let sf = ShapeFont::new(inst, crate::Scale::unscaled(&font), None, None, None);

        let mut buf = Buffer::new();
        assert!(buf.ensure(5));
        buf.len = 4;
        if let Some(cps) = buf.soa.codepoints.get_mut(..4) {
            cps.copy_from_slice(&[10, 12, 10, 13]);
        }
        if let Some(masks) = buf.soa.masks.get_mut(..4) {
            masks.fill(plan.map.global_mask);
        }
        buf.update_digest();
        let mut lc = LazyLayoutCache::new();
        lc.warm = true;
        lc.sync_tables(
            plan.layout.font_serial,
            plan.layout.gsub.lookup_count(),
            plan.layout.gpos.lookup_count(),
            plan.layout.gdef.mark_set_count(),
        );
        buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
        assert!(collect_present(&plan, GSUB, &mut buf));
        buf.prepare_deferred_output();
        buf.clean_tail = buf.len;

        // 1 -> 2 expansion at index 0 sets `column_tail_only` while keeping `column_word == 0`.
        assert!(buf.replace_glyphs(1, 2, &[20, 21]));
        let (cw, cto) = buf.lazy_cache.as_deref().map_or((usize::MAX, false), |lc| {
            (lc.column_word, lc.column_tail_only)
        });
        assert_eq!(cw, 0);
        assert!(cto);
        assert_eq!(buf.clean_tail, 4);
        assert_eq!(buf.idx, 1);

        // Inside the same lookup, `advance_to_next_match` skips glyph 12 using `clean_col`
        // and lands on glyph 10 at index 2 while keeping `column_tail_only == true`.
        let mut ctx = ApplyContext::new(GSUB, &plan, &sf, &mut buf);
        ctx.lookup_index = 0;
        ctx.set_lookup_mask(plan.map.global_mask);
        ctx.set_lookup_props(0);
        assert!(advance_to_next_match::<true>(&mut ctx, 0, Digest::full()));
        assert_eq!(ctx.buffer.idx, 2);
        assert_eq!(
            ctx.buffer
                .lazy_cache
                .as_deref()
                .map(|lc| (lc.column_word, lc.column_tail_only)),
            Some((0, true))
        );

        // A 2 -> 1 shrink back to the original length (4) keeps `column_tail_only` until sync.
        assert!(ctx.buffer.replace_glyphs(2, 1, &[22]));
        assert_eq!(ctx.buffer.out_len, 4);
        assert!(ctx.buffer.sync_with_links(true));
        assert_eq!(ctx.buffer.len, 4);
        assert_eq!(
            ctx.buffer.soa.codepoints.get(..4),
            Some(&[20, 21, 12, 22][..])
        );
        assert_eq!(
            ctx.buffer
                .lazy_cache
                .as_deref()
                .map(|lc| (lc.column_word, lc.column_tail_only)),
            Some((usize::MAX, false))
        );
        Ok(())
    }

    type ChainRuleSlice<'a> = (&'a [u16], &'a [u16], &'a [u16], &'a [(u16, u16)]);

    fn make_chain2_subtable(
        cov_glyphs: &[u16],
        cls_ranges: &[(u16, u16, u16)],
        sets: &[Option<&[ChainRuleSlice<'_>]>],
    ) -> Vec<u8> {
        let mut cov = Vec::new();
        cov.extend_from_slice(&1u16.to_be_bytes());
        cov.extend_from_slice(&u16::try_from(cov_glyphs.len()).unwrap_or(0).to_be_bytes());
        for &g in cov_glyphs {
            cov.extend_from_slice(&g.to_be_bytes());
        }
        let mut cls = Vec::new();
        cls.extend_from_slice(&2u16.to_be_bytes());
        cls.extend_from_slice(&u16::try_from(cls_ranges.len()).unwrap_or(0).to_be_bytes());
        for &(f, l, c) in cls_ranges {
            cls.extend_from_slice(&f.to_be_bytes());
            cls.extend_from_slice(&l.to_be_bytes());
            cls.extend_from_slice(&c.to_be_bytes());
        }
        let header = 12usize.saturating_add(2usize.saturating_mul(sets.len()));
        let mut body = Vec::new();
        let cov_off = header;
        body.extend_from_slice(&cov);
        let cls_off = header.saturating_add(body.len());
        body.extend_from_slice(&cls);
        let mut set_offs = Vec::with_capacity(sets.len());
        for &set_opt in sets {
            match set_opt {
                None => set_offs.push(0u16),
                Some(rules) => {
                    let at = header.saturating_add(body.len());
                    set_offs.push(u16::try_from(at).unwrap_or(0));
                    let mut blobs = Vec::with_capacity(rules.len());
                    for &(bt, inp, la, recs) in rules {
                        let mut r = Vec::new();
                        r.extend_from_slice(&u16::try_from(bt.len()).unwrap_or(0).to_be_bytes());
                        for &v in bt {
                            r.extend_from_slice(&v.to_be_bytes());
                        }
                        r.extend_from_slice(
                            &u16::try_from(inp.len().saturating_add(1))
                                .unwrap_or(1)
                                .to_be_bytes(),
                        );
                        for &v in inp {
                            r.extend_from_slice(&v.to_be_bytes());
                        }
                        r.extend_from_slice(&u16::try_from(la.len()).unwrap_or(0).to_be_bytes());
                        for &v in la {
                            r.extend_from_slice(&v.to_be_bytes());
                        }
                        r.extend_from_slice(&u16::try_from(recs.len()).unwrap_or(0).to_be_bytes());
                        for &(seq, lkp) in recs {
                            r.extend_from_slice(&seq.to_be_bytes());
                            r.extend_from_slice(&lkp.to_be_bytes());
                        }
                        blobs.push(r);
                    }
                    let sh = 2usize.saturating_add(2usize.saturating_mul(blobs.len()));
                    let mut sbody = Vec::new();
                    body.extend_from_slice(&u16::try_from(blobs.len()).unwrap_or(0).to_be_bytes());
                    for b in &blobs {
                        let ro = sh.saturating_add(sbody.len());
                        body.extend_from_slice(&u16::try_from(ro).unwrap_or(0).to_be_bytes());
                        sbody.extend_from_slice(b);
                    }
                    body.extend_from_slice(&sbody);
                }
            }
        }
        let mut out = Vec::with_capacity(header.saturating_add(body.len()));
        out.extend_from_slice(&2u16.to_be_bytes());
        out.extend_from_slice(&u16::try_from(cov_off).unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&u16::try_from(cls_off).unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&u16::try_from(cls_off).unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&u16::try_from(cls_off).unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&u16::try_from(sets.len()).unwrap_or(0).to_be_bytes());
        for off in set_offs {
            out.extend_from_slice(&off.to_be_bytes());
        }
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn adr0501_i3_whitebox_ab1_lut_trie_cold_hits_and_disabled_sentinel() -> Result<(), &'static str>
    {
        use alloc::vec;

        let make_lookup = |ty: u16, flag: u16, subs: &[&[u8]]| -> Vec<u8> {
            let lh = 6usize.saturating_add(2usize.saturating_mul(subs.len()));
            let mut body = Vec::new();
            let mut out = Vec::with_capacity(lh);
            out.extend_from_slice(&ty.to_be_bytes());
            out.extend_from_slice(&flag.to_be_bytes());
            out.extend_from_slice(&u16::try_from(subs.len()).unwrap_or(0).to_be_bytes());
            for s in subs {
                let off = lh.saturating_add(body.len());
                out.extend_from_slice(&u16::try_from(off).unwrap_or(0).to_be_bytes());
                body.extend_from_slice(s);
            }
            out.extend_from_slice(&body);
            out
        };

        let make_layout = |feat_tag: &[u8; 4], feat_lkps: &[u16], lkps: &[&[u8]]| -> Vec<u8> {
            let sl = [
                0u8, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 1, 0, 0,
            ];
            let mut fl = Vec::new();
            fl.extend_from_slice(&1u16.to_be_bytes());
            fl.extend_from_slice(feat_tag);
            fl.extend_from_slice(&8u16.to_be_bytes());
            fl.extend_from_slice(&0u16.to_be_bytes());
            fl.extend_from_slice(&u16::try_from(feat_lkps.len()).unwrap_or(0).to_be_bytes());
            for &li in feat_lkps {
                fl.extend_from_slice(&li.to_be_bytes());
            }
            let llh = 2usize.saturating_add(2usize.saturating_mul(lkps.len()));
            let mut ll_body = Vec::new();
            let mut ll = Vec::new();
            ll.extend_from_slice(&u16::try_from(lkps.len()).unwrap_or(0).to_be_bytes());
            for l in lkps {
                let off = llh.saturating_add(ll_body.len());
                ll.extend_from_slice(&u16::try_from(off).unwrap_or(0).to_be_bytes());
                ll_body.extend_from_slice(l);
            }
            ll.extend_from_slice(&ll_body);
            let s_off = 10usize;
            let f_off = s_off.saturating_add(sl.len());
            let l_off = f_off.saturating_add(fl.len());
            let mut out = Vec::new();
            out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
            out.extend_from_slice(&u16::try_from(s_off).unwrap_or(0).to_be_bytes());
            out.extend_from_slice(&u16::try_from(f_off).unwrap_or(0).to_be_bytes());
            out.extend_from_slice(&u16::try_from(l_off).unwrap_or(0).to_be_bytes());
            out.extend_from_slice(&sl);
            out.extend_from_slice(&fl);
            out.extend_from_slice(&ll);
            out
        };

        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 40];

        // SingleSubst lookup 0: g10->30, g11->31, g12->32, g13->33.
        let mut sub_ss = Vec::new();
        sub_ss.extend([0, 2, 0, 14, 0, 4, 0, 30, 0, 31, 0, 32, 0, 33]);
        sub_ss.extend([0, 1, 0, 4, 0, 10, 0, 11, 0, 12, 0, 13]);

        let cls = [
            (10u16, 10u16, 1u16),
            (11, 11, 2),
            (12, 12, 3),
            (13, 13, 4),
            (14, 14, 5),
        ];
        // Subtable 0: Bt1La1 (>=8 rules) on g10 (class 1).
        let bt1_rules: Vec<ChainRuleSlice<'_>> = vec![
            (&[2], &[], &[3], &[(0, 0)]),
            (&[3], &[], &[4], &[(0, 0)]),
            (&[4], &[], &[5], &[(0, 0)]),
            (&[5], &[], &[2], &[(0, 0)]),
            (&[2], &[], &[5], &[(0, 0)]),
            (&[3], &[], &[2], &[(0, 0)]),
            (&[4], &[], &[3], &[(0, 0)]),
            (&[5], &[], &[4], &[(0, 0)]),
        ];
        let sub0 = make_chain2_subtable(&[10], &cls, &[None, Some(&bt1_rules)]);

        // Subtable 1: Fore65 (>=65 rules) on g13 (class 4).
        let mut fore_rules: Vec<ChainRuleSlice<'_>> = Vec::with_capacity(65);
        fore_rules.push((&[], &[2], &[3], &[(0, 0)]));
        for _ in 1..65 {
            fore_rules.push((&[], &[5], &[5], &[(0, 0)]));
        }
        let sub1 = make_chain2_subtable(&[13], &cls, &[None, None, None, None, Some(&fore_rules)]);

        // Subtable 2: oversized set_count (> 8192) on g14 (class 5) to verify `AB1_DISABLED`.
        let small8: Vec<ChainRuleSlice<'_>> = vec![(&[1], &[], &[1], &[(0, 0)]); 8];
        let mut big_sets: Vec<Option<&[ChainRuleSlice<'_>]>> =
            vec![None; crate::layout::context_trie::MAX_AB1_SETS_PER_SUBTABLE.saturating_add(1)];
        if let Some(slot) = big_sets.get_mut(5) {
            *slot = Some(&small8);
        }
        let sub2 = make_chain2_subtable(&[14], &cls, &big_sets);

        let lkp0 = make_lookup(1, 0, &[&sub_ss]);
        let lkp1 = make_lookup(6, 0, &[&sub0, &sub1, &sub2]);
        let gsub = make_layout(b"calt", &[1], &[&lkp0, &lkp1]);

        let tables: &[(&[u8; 4], &[u8])] = &[
            (b"GSUB", &gsub),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt_bytes = Vec::new();
        let dir_end = 12usize.saturating_add(tables.len().saturating_mul(16));
        sfnt_bytes.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt_bytes.extend_from_slice(&u16::try_from(tables.len()).unwrap_or(0).to_be_bytes());
        sfnt_bytes.extend_from_slice(&[0u8; 6]);
        let mut off = dir_end;
        for (tag, data) in tables {
            sfnt_bytes.extend_from_slice(*tag);
            sfnt_bytes.extend_from_slice(&0u32.to_be_bytes());
            sfnt_bytes.extend_from_slice(&u32::try_from(off).unwrap_or(0).to_be_bytes());
            sfnt_bytes.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
            off = off.saturating_add((data.len().saturating_add(3)) & !3);
        }
        for (_, data) in tables {
            sfnt_bytes.extend_from_slice(data);
            while sfnt_bytes.len() % 4 != 0 {
                sfnt_bytes.push(0);
            }
        }

        let font = sofel_font::Font::new(&sfnt_bytes, 0)
            .map_err(|_| "font")?
            .with_shaping_tables();
        let inst = font.default_instance();
        let plan = ShapePlan::new(
            inst,
            crate::ResolvedProperties {
                script: crate::Script::from_iso15924(b"Latn"),
                direction: crate::Direction::Ltr,
                language: None,
            },
            &[],
        );
        let sf = ShapeFont::new(inst, crate::Scale::unscaled(&font), None, None, None);

        let run_buf = |prefix: &[u32], shape_count: u32, buf: &mut Buffer| {
            let mut glyphs = vec![11u32; WARM_RUN];
            if let Some(dst) = glyphs.get_mut(..prefix.len()) {
                dst.copy_from_slice(prefix);
            }
            buf.idx = 0;
            buf.len = 0;
            buf.out_len = 0;
            buf.have_output = false;
            buf.have_separate_output = false;
            buf.shape_count = shape_count;
            assert!(buf.ensure(glyphs.len()));
            buf.len = glyphs.len();
            if let Some(cps) = buf.soa.codepoints.get_mut(..glyphs.len()) {
                cps.copy_from_slice(&glyphs);
            }
            if let Some(ms) = buf.soa.masks.get_mut(..glyphs.len()) {
                ms.fill(plan.map.global_mask);
            }
            buf.digest = crate::digest::Digest::default();
            for &cp in &glyphs {
                buf.digest.add(cp);
            }
            apply_map::<false>(GSUB, &plan, &sf, buf);
        };

        // Cold run (`shape_count == 0`, `len >= WARM_RUN`) with 3 hits keeps `luts` empty (`3 < AB1_COLD_COMPILE_HITS == 4`),
        // then 4th hit in the same cold run reaches `AB1_COLD_COMPILE_HITS == 4` and compiles the LUT.
        let mut buf_cold3 = Buffer::new();
        run_buf(&[11, 10, 12, 11, 10, 12, 11, 10, 12], 0, &mut buf_cold3);
        let lc3 = buf_cold3.lazy_cache.as_deref().ok_or("lc3")?;
        assert!(lc3.ab1.luts.is_empty(), "hits < 4 must not compile on cold");
        assert!(lc3.ab1.tries.is_empty());

        let mut buf_cold4 = Buffer::new();
        run_buf(
            &[11, 10, 12, 11, 10, 12, 11, 10, 12, 11, 10, 12],
            0,
            &mut buf_cold4,
        );
        let lc4 = buf_cold4.lazy_cache.as_deref().ok_or("lc4")?;
        assert_eq!(
            lc4.ab1.luts.len(),
            1,
            "4th cold hit must compile Bt1La1 LUT"
        );

        // Warm run (`shape_count > 0`) builds both `Bt1La1` LUT and `Fore65` trie on 1st hit,
        // and permanently marks subtable 2 (`set_count > 8192`) as `AB1_DISABLED` without allocating slots.
        let mut buf_warm = Buffer::new();
        run_buf(&[11, 10, 12, 13, 11, 12, 14, 14], 1, &mut buf_warm);
        let lc_warm = buf_warm.lazy_cache.as_deref().ok_or("lc_warm")?;
        assert_eq!(lc_warm.ab1.luts.len(), 1);
        assert_eq!(lc_warm.ab1.tries.len(), 1);
        assert!(lc_warm.ab1.bytes_used > 0);
        let lkp1_sub_start = lc_warm
            .gsub
            .get(1)
            .and_then(|o| o.as_ref())
            .map(|c| c.sub_start as usize)
            .ok_or("lkp1 cache")?;
        let sc2 = lc_warm
            .subtables
            .get(lkp1_sub_start.saturating_add(2))
            .ok_or("sc2")?;
        assert_eq!(sc2.ab1_len, crate::layout::context_trie::AB1_DISABLED);
        let slots_before = lc_warm.ab1.slots.len();

        // Re-running on subtable 2 must short-circuit via `AB1_DISABLED` without allocating slots.
        run_buf(&[14, 14], 1, &mut buf_warm);
        let lc_after = buf_warm.lazy_cache.as_deref().ok_or("lc_after")?;
        assert_eq!(lc_after.ab1.slots.len(), slots_before);
        Ok(())
    }

    #[test]
    fn ae3_hebrew_gsub_union_digest_skip_and_font_serial_invalidation() -> Result<(), &'static str>
    {
        let make_single_font = |src_glyph: u16, dst_glyph: u16| -> Result<Vec<u8>, &'static str> {
            let mut head = [0u8; 54];
            head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
            head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
            head[18..20].copy_from_slice(&1000u16.to_be_bytes());
            let mut hhea = [0u8; 36];
            hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
            hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
            let hmtx = [1u8, 0xF4, 0, 0];
            let maxp = [0u8, 0, 0x50, 0, 0, 32];

            // Coverage format 1: [1, 1, src_glyph], SingleSubst format 2: [2, cov_off=6, 1, dst_glyph]
            let mut sub_ss = Vec::new();
            sub_ss.extend_from_slice(&2u16.to_be_bytes());
            sub_ss.extend_from_slice(&8u16.to_be_bytes());
            sub_ss.extend_from_slice(&1u16.to_be_bytes());
            sub_ss.extend_from_slice(&dst_glyph.to_be_bytes());
            sub_ss.extend_from_slice(&1u16.to_be_bytes());
            sub_ss.extend_from_slice(&1u16.to_be_bytes());
            sub_ss.extend_from_slice(&src_glyph.to_be_bytes());

            let mut lkp0 = Vec::new();
            lkp0.extend_from_slice(&1u16.to_be_bytes()); // SingleSubst
            lkp0.extend_from_slice(&0u16.to_be_bytes()); // flag
            lkp0.extend_from_slice(&1u16.to_be_bytes()); // subTableCount
            lkp0.extend_from_slice(&8u16.to_be_bytes());
            lkp0.extend_from_slice(&sub_ss);

            let sl = [
                0u8, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 1, 0, 0,
            ];
            let fl = [0u8, 1, b'r', b'l', b'i', b'g', 0, 8, 0, 0, 0, 1, 0, 0];
            let mut ll = Vec::new();
            ll.extend_from_slice(&1u16.to_be_bytes());
            ll.extend_from_slice(&4u16.to_be_bytes());
            ll.extend_from_slice(&lkp0);

            let s_off = 10usize;
            let f_off = s_off.saturating_add(sl.len());
            let l_off = f_off.saturating_add(fl.len());
            let mut gsub = Vec::new();
            gsub.extend_from_slice(&0x0001_0000u32.to_be_bytes());
            gsub.extend_from_slice(&u16::try_from(s_off).unwrap_or(0).to_be_bytes());
            gsub.extend_from_slice(&u16::try_from(f_off).unwrap_or(0).to_be_bytes());
            gsub.extend_from_slice(&u16::try_from(l_off).unwrap_or(0).to_be_bytes());
            gsub.extend_from_slice(&sl);
            gsub.extend_from_slice(&fl);
            gsub.extend_from_slice(&ll);

            let mut sfnt = Vec::new();
            sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
            sfnt.extend_from_slice(&5u16.to_be_bytes());
            sfnt.extend_from_slice(&64u16.to_be_bytes());
            sfnt.extend_from_slice(&2u16.to_be_bytes());
            sfnt.extend_from_slice(&16u16.to_be_bytes());
            let records = [
                (b"GSUB", gsub.as_slice()),
                (b"head", &head),
                (b"hhea", &hhea),
                (b"hmtx", &hmtx),
                (b"maxp", &maxp),
            ];
            let mut off = 12usize.saturating_add(records.len().saturating_mul(16));
            let mut offs = [0usize; 5];
            for (i, (_, data)) in records.iter().enumerate() {
                if let Some(slot) = offs.get_mut(i) {
                    *slot = off;
                }
                off = off.saturating_add((data.len().saturating_add(3)) & !3);
            }
            for ((tag, data), &table_off) in records.iter().zip(offs.iter()) {
                sfnt.extend_from_slice(*tag);
                sfnt.extend_from_slice(&0u32.to_be_bytes());
                sfnt.extend_from_slice(&u32::try_from(table_off).unwrap_or(0).to_be_bytes());
                sfnt.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
            }
            for ((_, data), &table_off) in records.iter().zip(offs.iter()) {
                while sfnt.len() < table_off {
                    sfnt.push(0);
                }
                sfnt.extend_from_slice(data);
            }
            while sfnt.len() < off {
                sfnt.push(0);
            }
            Ok(sfnt)
        };

        let bytes1 = make_single_font(10, 20)?;
        let bytes2 = make_single_font(11, 21)?;
        let font1 = sofel_font::Font::new(&bytes1, 0).map_err(|_| "font1")?;
        let font2 = sofel_font::Font::new(&bytes2, 0).map_err(|_| "font2")?;
        let props = crate::ResolvedProperties {
            direction: crate::Direction::Rtl,
            script: crate::Script::from_iso15924(b"Hebr"),
            language: None,
        };
        let inst1 = font1.default_instance();
        let inst2 = font2.default_instance();
        let plan1 = crate::ShapePlan::new(inst1, props.clone(), &[]);
        let plan2 = crate::ShapePlan::new(inst2, props, &[]);
        let sf1 = crate::font::ShapeFont::new(
            inst1,
            crate::scale::Scale::unscaled(inst1.font()),
            None,
            None,
            None,
        );
        let sf2 = crate::font::ShapeFont::new(
            inst2,
            crate::scale::Scale::unscaled(inst2.font()),
            None,
            None,
            None,
        );
        assert_eq!(plan1.shaper, crate::plan::Shaper::Hebrew);
        assert!(plan1.map.lookups.get(GSUB).is_some_and(|l| l.len() == 1));
        assert_ne!(plan1.layout.font_serial, plan2.layout.font_serial);

        let setup_buf = |buf: &mut Buffer, cps: &[u32], mask: u32| {
            buf.idx = 0;
            buf.len = 0;
            buf.out_len = 0;
            buf.have_output = false;
            buf.have_separate_output = false;
            buf.shape_count = 1;
            assert!(buf.ensure(cps.len()));
            buf.len = cps.len();
            if let Some(dst) = buf.soa.codepoints.get_mut(..cps.len()) {
                dst.copy_from_slice(cps);
            }
            if let Some(ms) = buf.soa.masks.get_mut(..cps.len()) {
                ms.fill(mask);
            }
            buf.digest = crate::digest::Digest::default();
            for &cp in cps {
                buf.digest.add(cp);
            }
        };

        let mut buf = Buffer::new();
        // 1. Non-intersecting with font1 (lookup 10): returns early without collect_present
        setup_buf(&mut buf, &[5, 6, 7], plan1.map.global_mask);
        apply_map::<false>(GSUB, &plan1, &sf1, &mut buf);
        assert_eq!(buf.soa.codepoints.get(..3), Some([5, 6, 7].as_slice()));
        let lc = buf.lazy_cache.as_deref().ok_or("lc")?;
        assert!(lc.hebrew_gsub_union.is_some());
        assert!(lc.present.is_empty());

        // 2. Intersecting with font1 (lookup 10): substitutes 10 -> 20
        setup_buf(&mut buf, &[10, 6, 7], plan1.map.global_mask);
        apply_map::<false>(GSUB, &plan1, &sf1, &mut buf);
        assert_eq!(buf.soa.codepoints.get(..3), Some([20, 6, 7].as_slice()));

        // 3. Switch to font2 (lookup 11, different font_serial): invalidates cached union digest
        setup_buf(&mut buf, &[10, 6, 7], plan2.map.global_mask);
        apply_map::<false>(GSUB, &plan2, &sf2, &mut buf);
        assert_eq!(buf.soa.codepoints.get(..3), Some([10, 6, 7].as_slice()));

        // 4. Intersecting with font2 (lookup 11): substitutes 11 -> 21
        setup_buf(&mut buf, &[11, 6, 7], plan2.map.global_mask);
        apply_map::<false>(GSUB, &plan2, &sf2, &mut buf);
        assert_eq!(buf.soa.codepoints.get(..3), Some([21, 6, 7].as_slice()));

        Ok(())
    }

    #[test]
    fn ad1_has_gsub_skip_di_flags_and_input_parity() -> Result<(), &'static str> {
        use crate::normalize::compute_unicode_props;

        // 1. Flag classification checks
        for &cp in &[
            0x200Cu32, 0x200D, 0x034F, 0x180B, 0x180C, 0x180D, 0x180F, 0xE0020,
        ] {
            let mut flags = 0u32;
            let (_, props) = compute_unicode_props(cp, &mut flags);
            assert_ne!(props & crate::buffer::uprops::IGNORABLE, 0);
            assert_ne!(flags & scratch::HAS_DEFAULT_IGNORABLES, 0);
            assert_eq!(
                flags & scratch::HAS_GSUB_SKIP_DI,
                0,
                "U+{cp:04X} must not set HAS_GSUB_SKIP_DI"
            );
        }
        for &cp in &[0x200Bu32, 0x2060, 0xFE00] {
            let mut flags = 0u32;
            let (_, props) = compute_unicode_props(cp, &mut flags);
            assert_ne!(props & crate::buffer::uprops::IGNORABLE, 0);
            assert_ne!(flags & scratch::HAS_DEFAULT_IGNORABLES, 0);
            assert_ne!(
                flags & scratch::HAS_GSUB_SKIP_DI,
                0,
                "U+{cp:04X} must set HAS_GSUB_SKIP_DI"
            );
        }

        // 2. Build a font with:
        //    - cmap: 0x0066 ('f')->10, 0x0069 ('i')->11, 0x034F->12, 0x200B->13, 0x200C->14, 0x200D->15,
        //            ligature glyph fi->20, single sub 10->21, 11->22
        //    - GSUB:
        //      lookup 0: SingleSubst 10 -> 21
        //      lookup 1: SingleSubst 11 -> 22
        //      lookup 2: LigatureSubst 10 + 11 -> 20
        //      lookup 3: ContextSubst format 2 (10, 11 -> lookup 0 at 0)
        //      lookup 4: ChainContextSubst format 2 (input [10], lookahead [11] -> lookup 0 at 0)
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 32];

        let mut cmap = Vec::new();
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&3u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&12u32.to_be_bytes());
        let cps = [0x0066u16, 0x0069, 0x034F, 0x200B, 0x200C, 0x200D, 0xFFFF];
        let gids = [10i16, 11, 12, 13, 14, 15, 0];
        let seg_count = u16::try_from(cps.len()).unwrap_or(0);
        let sub_len = u16::try_from(16usize.wrapping_add(usize::from(seg_count).wrapping_mul(8)))
            .unwrap_or(0);
        let mut sub_cmap = Vec::new();
        sub_cmap.extend_from_slice(&4u16.to_be_bytes());
        sub_cmap.extend_from_slice(&sub_len.to_be_bytes());
        sub_cmap.extend_from_slice(&0u16.to_be_bytes());
        sub_cmap.extend_from_slice(&seg_count.wrapping_mul(2).to_be_bytes());
        sub_cmap.extend_from_slice(&8u16.to_be_bytes());
        sub_cmap.extend_from_slice(&2u16.to_be_bytes());
        sub_cmap.extend_from_slice(&6u16.to_be_bytes());
        for c in cps {
            sub_cmap.extend_from_slice(&c.to_be_bytes());
        }
        sub_cmap.extend_from_slice(&0u16.to_be_bytes());
        for c in cps {
            sub_cmap.extend_from_slice(&c.to_be_bytes());
        }
        for (c, g) in cps.iter().zip(gids.iter()) {
            let d = if *c == 0xFFFF {
                1i16
            } else {
                #[allow(clippy::cast_possible_wrap)]
                {
                    g.wrapping_sub(*c as i16)
                }
            };
            sub_cmap.extend_from_slice(&d.to_be_bytes());
        }
        for _ in cps {
            sub_cmap.extend_from_slice(&0u16.to_be_bytes());
        }
        cmap.extend_from_slice(&sub_cmap);

        // lookup 0: SingleSubst 10 -> 21
        let sub0 = [0u8, 2, 0, 8, 0, 1, 0, 21, 0, 1, 0, 1, 0, 10];
        let lkp0 = [0u8, 1, 0, 0, 0, 1, 0, 8]
            .into_iter()
            .chain(sub0)
            .collect::<Vec<_>>();
        // lookup 1: SingleSubst 11 -> 22
        let sub1 = [0u8, 2, 0, 8, 0, 1, 0, 22, 0, 1, 0, 1, 0, 11];
        let lkp1 = [0u8, 1, 0, 0, 0, 1, 0, 8]
            .into_iter()
            .chain(sub1)
            .collect::<Vec<_>>();
        // lookup 2: LigatureSubst 10 + 11 -> 20
        // format=1, covOff=6, ligSetCount=1, ligSetOff=12 ->
        // cov (6..12): [1, 1, 10], ligSet (12..16): [1, 4], lig (16..22): [20, 2, 11]
        let sub2 = [
            0u8, 1, 0, 6, 0, 1, 0, 12, 0, 1, 0, 1, 0, 10, 0, 1, 0, 4, 0, 20, 0, 2, 0, 11,
        ];
        let lkp2 = [0u8, 4, 0, 0, 0, 1, 0, 8]
            .into_iter()
            .chain(sub2)
            .collect::<Vec<_>>();
        // lookup 3: ContextSubst format 2 (10 class 1, 11 class 2; rule: [2], lookup (0, 0))
        // header: format=2(2), covOff=12(2), classDefOff=18(2), subClassSetCount=2(2), off[0]=0(2), off[1]=28(2)
        // cov (12..18): [1, 1, 10]
        // classDef (18..28): format=1, startGlyph=10, glyphCount=2, [1, 2]
        // subClassSet[1] (28..32): count=1, ruleOff=4 -> rule (32..42): glyphCount=2, substCount=1, class=[2], rec=(0,0)
        let sub3 = [
            0u8, 2, 0, 12, 0, 18, 0, 2, 0, 0, 0, 28, // header (12 bytes)
            0, 1, 0, 1, 0, 10, // cov (6 bytes)
            0, 1, 0, 10, 0, 2, 0, 1, 0, 2, // classDef (10 bytes)
            0, 1, 0, 4, // subClassSet[1] (4 bytes)
            0, 2, 0, 1, 0, 2, 0, 0, 0, 0, // rule (10 bytes)
        ];
        let lkp3 = [0u8, 5, 0, 0, 0, 1, 0, 8]
            .into_iter()
            .chain(sub3)
            .collect::<Vec<_>>();
        // lookup 4: ChainContextSubst format 2 (input [10] class 1, lookahead [11] class 2 -> lookup (0, 0))
        let sub4 = make_chain2_subtable(
            &[10],
            &[(10, 10, 1), (11, 11, 2)],
            &[None, Some(&[(&[], &[], &[2], &[(0, 0)])])],
        );
        let lkp4 = [0u8, 6, 0, 0, 0, 1, 0, 8]
            .into_iter()
            .chain(sub4)
            .collect::<Vec<_>>();

        // Features: liga -> [2], calt -> [3], rlig -> [4]
        let sl = [
            0u8, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 3, 0, 0, 0, 1, 0,
            2,
        ];
        let mut fl = Vec::new();
        fl.extend_from_slice(&3u16.to_be_bytes());
        let f_records: [(&[u8; 4], u16); 3] = [(b"calt", 3), (b"liga", 2), (b"rlig", 4)];
        let f_off_base = 2usize.saturating_add(3usize.saturating_mul(6));
        for (i, (tag, _)) in f_records.iter().enumerate() {
            fl.extend_from_slice(*tag);
            fl.extend_from_slice(
                &u16::try_from(f_off_base.saturating_add(i.wrapping_mul(6)))
                    .unwrap_or(0)
                    .to_be_bytes(),
            );
        }
        for (_, lkp) in f_records {
            fl.extend_from_slice(&0u16.to_be_bytes());
            fl.extend_from_slice(&1u16.to_be_bytes());
            fl.extend_from_slice(&lkp.to_be_bytes());
        }
        let lkps: [&[u8]; 5] = [&lkp0, &lkp1, &lkp2, &lkp3, &lkp4];
        let llh = 2usize.saturating_add(2usize.saturating_mul(lkps.len()));
        let mut ll_body = Vec::new();
        let mut ll = Vec::new();
        ll.extend_from_slice(&u16::try_from(lkps.len()).unwrap_or(0).to_be_bytes());
        for l in lkps {
            let off = llh.saturating_add(ll_body.len());
            ll.extend_from_slice(&u16::try_from(off).unwrap_or(0).to_be_bytes());
            ll_body.extend_from_slice(l);
        }
        ll.extend_from_slice(&ll_body);
        let s_off = 10usize;
        let f_off = s_off.saturating_add(sl.len());
        let l_off = f_off.saturating_add(fl.len());
        let mut gsub = Vec::new();
        gsub.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        gsub.extend_from_slice(&u16::try_from(s_off).unwrap_or(0).to_be_bytes());
        gsub.extend_from_slice(&u16::try_from(f_off).unwrap_or(0).to_be_bytes());
        gsub.extend_from_slice(&u16::try_from(l_off).unwrap_or(0).to_be_bytes());
        gsub.extend_from_slice(&sl);
        gsub.extend_from_slice(&fl);
        gsub.extend_from_slice(&ll);

        let mut sfnt = Vec::new();
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&6u16.to_be_bytes());
        sfnt.extend_from_slice(&64u16.to_be_bytes());
        sfnt.extend_from_slice(&2u16.to_be_bytes());
        sfnt.extend_from_slice(&32u16.to_be_bytes());
        let records = [
            (b"GSUB", gsub.as_slice()),
            (b"cmap", cmap.as_slice()),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut off = 12usize.saturating_add(records.len().saturating_mul(16));
        let mut offs = [0usize; 6];
        for (i, (_, data)) in records.iter().enumerate() {
            if let Some(slot) = offs.get_mut(i) {
                *slot = off;
            }
            off = off.saturating_add((data.len().wrapping_add(3)) & !3);
        }
        for ((tag, data), &table_off) in records.iter().zip(offs.iter()) {
            sfnt.extend_from_slice(*tag);
            sfnt.extend_from_slice(&0u32.to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(table_off).unwrap_or(0).to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
        }
        for ((_, data), &table_off) in records.iter().zip(offs.iter()) {
            while sfnt.len() < table_off {
                sfnt.push(0);
            }
            sfnt.extend_from_slice(data);
        }
        while sfnt.len() < off {
            sfnt.push(0);
        }

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "font")?;
        let inst = font.default_instance();
        for tag in [b"Latn", b"Arab"] {
            let props = crate::ResolvedProperties {
                direction: if tag == b"Arab" {
                    crate::Direction::Rtl
                } else {
                    crate::Direction::Ltr
                },
                script: crate::Script::from_iso15924(tag),
                language: None,
            };
            let plan = crate::ShapePlan::new(inst, props.clone(), &[]);
            let plan_eager = plan.clone().with_eager_lookups();
            // Test all 3 features across ZWNJ, ZWJ, CGJ (hidden and unhidden), and 0x200B.
            let cases: [&[u32]; 5] = [
                &[0x0066, 0x200C, 0x0069],         // ZWNJ between f and i
                &[0x0066, 0x200D, 0x0069], // ZWJ between f and i (Latn !auto_zwj vs Arab auto_zwj)
                &[0x0066, 0x034F, 0x0069], // CGJ (unhidden in normalize!)
                &[0x0066, 0x200B, 0x0069], // Skippable DI
                &[0x0066, 0x200D, 0x200C, 0x0069], // ZWJ + ZWNJ
            ];
            let mut warm_ub = crate::UnicodeBuffer::new();
            for &case in &cases {
                warm_ub.clear();
                let mut eager_ub = crate::UnicodeBuffer::new();
                for (i, &cp) in case.iter().enumerate() {
                    warm_ub.push(cp, u32::try_from(i).unwrap_or(0));
                    eager_ub.push(cp, u32::try_from(i).unwrap_or(0));
                }
                let out_fast = crate::shape(inst, &crate::Scale::unscaled(&font), &plan, warm_ub);
                let out_eager =
                    crate::shape(inst, &crate::Scale::unscaled(&font), &plan_eager, eager_ub);
                assert_eq!(out_fast.glyph_infos(), out_eager.glyph_infos());
                assert_eq!(out_fast.glyph_positions(), out_eager.glyph_positions());
                warm_ub = out_fast.into_unicode();
            }
        }
        Ok(())
    }

    fn build_test_sfnt_with_tables(tables: &[(&[u8; 4], &[u8])]) -> Result<Vec<u8>, &'static str> {
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(
            u16::try_from(tables.len())
                .map_err(|_| "table count")?
                .to_be_bytes(),
        );
        sfnt.extend([0, 64, 0, 2, 0, 32]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for &(tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            sfnt.extend(
                u32::try_from(dir_end.saturating_add(body.len()))
                    .map_err(|_| "off")?
                    .to_be_bytes(),
            );
            sfnt.extend(u32::try_from(data.len()).map_err(|_| "len")?.to_be_bytes());
            body.extend_from_slice(data);
            while body.len() & 3 != 0 {
                body.push(0);
            }
        }
        sfnt.extend_from_slice(&body);
        Ok(sfnt)
    }

    #[test]
    fn ad6_chain_bounds_have_output_and_eager_parity() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 32];
        // Map U+0041..=U+0044 ('A'..'D') -> glyph 10..=13
        let cmap = [
            0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12, 0, 4, 0, 32, 0, 0, 0, 4, 0, 4, 0, 1, 0, 0, 0,
            0x44, 0xFF, 0xFF, 0, 0, 0, 0x41, 0xFF, 0xFF, 0xFF, 0xC9, 0, 1, 0, 0, 0, 0,
        ];
        // GDEF with glyph 13 = MARK (3), glyphs 10..=12 = BASE (1)
        let gdef: [u8; 28] = [
            0, 1, 0, 0, // version
            0, 12, // glyphClassDef off
            0, 0, // attachListOff
            0, 0, // ligCaretListOff
            0, 0, // markAttachClassDefOff
            // ClassDef fmt2 @12: 2 ranges: 10..=12 -> 1, 13..=13 -> 3
            0, 2, 0, 2, 0, 10, 0, 12, 0, 1, 0, 13, 0, 13, 0, 3,
        ];

        // Subtables:
        // L0: SingleSubst 11 -> 14
        let sub_single: [u8; 14] = [0, 2, 0, 8, 0, 1, 0, 14, 0, 1, 0, 1, 0, 11];
        // L1: MultipleSubst 10 -> [10, 10, 10] (expands idx=0 -> out_len=3 while idx=1)
        let sub_mult: [u8; 22] = [
            0, 1, 0, 8, 0, 1, 0, 14, // @8 cov: fmt1, count=1, [10]
            0, 1, 0, 1, 0, 10, // @14 seq: count=3, [10, 10, 10]
            0, 3, 0, 10, 0, 10, 0, 10,
        ];
        // L2: LigatureSubst 10 + 10 + 10 -> 15 (contracts 3 glyphs into out_len=1 while idx=3)
        let sub_lig: [u8; 26] = [
            0, 1, 0, 8, 0, 1, 0, 14, // @8 cov: [10]
            0, 1, 0, 1, 0, 10, // @14 ligSet: count=1, lig[0]@4 -> @18
            0, 1, 0, 4, // @18 lig: glyph=15, compCount=3, [10, 10]
            0, 15, 0, 3, 0, 10, 0, 10,
        ];

        // Build L3 & L4 explicitly with exact offsets:
        let build_chain_fmt3 = |bt: &[u16], inp: &[u16], la: &[u16], lkp: u16| -> Vec<u8> {
            let mut v = Vec::new();
            let header = 14usize
                .saturating_add(bt.len().saturating_mul(2))
                .saturating_add(inp.len().saturating_mul(2))
                .saturating_add(la.len().saturating_mul(2));
            v.extend([0u8, 3]);
            v.extend(u16::try_from(bt.len()).unwrap_or(0).to_be_bytes());
            let mut cov_off = header;
            for _ in bt {
                v.extend(u16::try_from(cov_off).unwrap_or(0).to_be_bytes());
                cov_off = cov_off.saturating_add(6);
            }
            v.extend(u16::try_from(inp.len()).unwrap_or(0).to_be_bytes());
            for _ in inp {
                v.extend(u16::try_from(cov_off).unwrap_or(0).to_be_bytes());
                cov_off = cov_off.saturating_add(6);
            }
            v.extend(u16::try_from(la.len()).unwrap_or(0).to_be_bytes());
            for _ in la {
                v.extend(u16::try_from(cov_off).unwrap_or(0).to_be_bytes());
                cov_off = cov_off.saturating_add(6);
            }
            v.extend([0u8, 1]); // substCount=1
            v.extend([0u8, 0]); // seqIndex=0
            v.extend(lkp.to_be_bytes());
            for &g in bt.iter().chain(inp.iter()).chain(la.iter()) {
                v.extend([0u8, 1, 0, 1]);
                v.extend(g.to_be_bytes());
            }
            v
        };

        let sub_chain_bt2 = build_chain_fmt3(&[10, 10], &[11], &[], 0);
        let sub_chain_la1 = build_chain_fmt3(&[], &[11, 12], &[12], 0);
        let sub_chain_bt1 = build_chain_fmt3(&[15], &[11], &[], 0);
        let sub_chain_bt2_after_lig = build_chain_fmt3(&[15, 10], &[11], &[], 0);
        // Putting sub_trigger_l1 as subtable 0 of a single ChainContext lookup forces `have_output == true`
        // with `out_len != idx` when subsequent subtables run at `idx = 1` or `idx = 3`!
        let sub_trigger_l1 = build_chain_fmt3(&[], &[10], &[], 1);

        let build_gsub = |lookups: &[(u16, u16, &[&[u8]])], calt_lookups: &[u16]| -> Vec<u8> {
            let mut gsub = Vec::new();
            // Header(10) + ScriptList(20) + FeatureList
            let script_off = 10u16;
            let feature_off = 30u16;
            let feat_len = 12usize.saturating_add(calt_lookups.len().saturating_mul(2));
            let lookup_list_off = feature_off.wrapping_add(u16::try_from(feat_len).unwrap_or(0));
            gsub.extend([0u8, 1, 0, 0]);
            gsub.extend(script_off.to_be_bytes());
            gsub.extend(feature_off.to_be_bytes());
            gsub.extend(lookup_list_off.to_be_bytes());
            // ScriptList (20 bytes)
            gsub.extend([
                0, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 1, 0, 0,
            ]);
            // FeatureList
            gsub.extend([0u8, 1]);
            gsub.extend(b"calt");
            gsub.extend([0u8, 8]);
            gsub.extend([0u8, 0]); // featureParams
            gsub.extend(u16::try_from(calt_lookups.len()).unwrap_or(0).to_be_bytes());
            for &li in calt_lookups {
                gsub.extend(li.to_be_bytes());
            }
            // LookupList
            let mut lkp_bodies = Vec::new();
            let lkp_base = 2usize.saturating_add(lookups.len().saturating_mul(2));
            gsub.extend(u16::try_from(lookups.len()).unwrap_or(0).to_be_bytes());
            for &(ltype, lflag, subs) in lookups {
                let off = lkp_base.saturating_add(lkp_bodies.len());
                gsub.extend(u16::try_from(off).unwrap_or(0).to_be_bytes());
                lkp_bodies.extend(ltype.to_be_bytes());
                lkp_bodies.extend(lflag.to_be_bytes());
                lkp_bodies.extend(u16::try_from(subs.len()).unwrap_or(0).to_be_bytes());
                let mut sub_off = 6usize.saturating_add(subs.len().saturating_mul(2));
                for &sub in subs {
                    lkp_bodies.extend(u16::try_from(sub_off).unwrap_or(0).to_be_bytes());
                    sub_off = sub_off.saturating_add(sub.len());
                }
                for &sub in subs {
                    lkp_bodies.extend_from_slice(sub);
                }
            }
            gsub.extend_from_slice(&lkp_bodies);
            gsub
        };

        // Case 1: Single ChainContext lookup (L2) with:
        // sub0: in=[10] -> L1 (MultipleSubst 10 -> [10,10,10], sets have_output=true, out_len=3, idx=1)
        // sub1: bt=[10,10], in=[11], la=[] -> L0 (SingleSubst 11 -> 14; must match at idx=1 because backtrack_len()==3!)
        // sub2 (in L3 with IGNORE_MARKS): in=[11,12], la=[12] -> L0 (skips mark 13, match_end==len so la_len=1 fails)
        let gsub1 = build_gsub(
            &[
                (1, 0, &[&sub_single]),
                (2, 0, &[&sub_mult]),
                (6, 0, &[&sub_trigger_l1, &sub_chain_bt2]),
                (6, 8, &[&sub_chain_la1]),
            ],
            &[2, 3],
        );
        // Case 2: Single ChainContext lookup (L2) with:
        // sub0: in=[10] -> L1 (Ligature 10+10+10 -> 15, sets have_output=true, out_len=1, idx=3)
        // sub1: bt=[15,10], in=[11], la=[] -> L0 (must NOT match! backtrack_len()==1 < bt_len==2 even though idx==3!)
        // sub2: bt=[15], in=[11], la=[] -> L0 (must match!)
        let gsub2 = build_gsub(
            &[
                (1, 0, &[&sub_single]),
                (4, 0, &[&sub_lig]),
                (
                    6,
                    0,
                    &[&sub_trigger_l1, &sub_chain_bt2_after_lig, &sub_chain_bt1],
                ),
            ],
            &[2],
        );

        let inputs: &[&[u32]] = &[
            &[0x41, 0x42],             // 'A', 'B'
            &[0x42, 0x44, 0x43],       // 'B', mark('D'), 'C'
            &[0x42, 0x44, 0x43, 0x43], // 'B', mark('D'), 'C', 'C'
            &[0x41, 0x41, 0x41, 0x42], // 'A','A','A','B'
        ];

        for (case_idx, gsub) in [&gsub1, &gsub2].into_iter().enumerate() {
            let sfnt = build_test_sfnt_with_tables(&[
                (b"GDEF", &gdef),
                (b"GSUB", gsub),
                (b"cmap", &cmap),
                (b"head", &head),
                (b"hhea", &hhea),
                (b"hmtx", &hmtx),
                (b"maxp", &maxp),
            ])?;
            let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
            let instance = font.default_instance();
            let props = crate::props::ResolvedProperties {
                direction: Direction::Ltr,
                script: None,
                language: None,
            };
            let plan = ShapePlan::new(instance, props, &[]);
            let eager = plan.clone().with_eager_lookups();
            let scale = crate::Scale::unscaled(&font);

            for (seq_idx, &seq) in inputs.iter().enumerate() {
                for flags in [
                    crate::BufferFlags::DEFAULT,
                    crate::BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                ] {
                    // Test both cold and warm (reused buffer) paths.
                    let mut b_cold = crate::UnicodeBuffer::new();
                    b_cold.set_flags(flags);
                    for (ci, &cp) in seq.iter().enumerate() {
                        b_cold.push(cp, u32::try_from(ci).unwrap_or(0));
                    }
                    let out1 = crate::shape(instance, &scale, &plan, b_cold);

                    let mut b_eager = crate::UnicodeBuffer::new();
                    b_eager.set_flags(flags);
                    for (ci, &cp) in seq.iter().enumerate() {
                        b_eager.push(cp, u32::try_from(ci).unwrap_or(0));
                    }
                    let out2 = crate::shape(instance, &scale, &eager, b_eager);

                    let g1: Vec<_> = out1
                        .glyph_infos()
                        .iter()
                        .map(|i| (i.glyph, i.cluster, i.flags))
                        .collect();
                    let g2: Vec<_> = out2
                        .glyph_infos()
                        .iter()
                        .map(|i| (i.glyph, i.cluster, i.flags))
                        .collect();
                    assert_eq!(g1, g2);

                    if case_idx == 0 && seq_idx == 0 {
                        let cps: Vec<u32> = out1.glyph_infos().iter().map(|i| i.glyph).collect();
                        assert_eq!(cps, [10, 10, 10, 14]);
                    }
                    if case_idx == 0 && seq_idx == 1 {
                        let cps: Vec<u32> = out1.glyph_infos().iter().map(|i| i.glyph).collect();
                        assert_eq!(cps, [11, 13, 12]);
                    }
                    if case_idx == 0 && seq_idx == 2 {
                        let cps: Vec<u32> = out1.glyph_infos().iter().map(|i| i.glyph).collect();
                        assert_eq!(cps, [14, 13, 12, 12]);
                    }
                    if case_idx == 1 && seq_idx == 3 {
                        let cps: Vec<u32> = out1.glyph_infos().iter().map(|i| i.glyph).collect();
                        assert_eq!(cps, [15, 14]);
                    }

                    // Second shape on reused buffer (warm cache path -> apply_chain_coverages_unit)
                    let mut reused1 = out1.into_unicode();
                    reused1.set_flags(flags);
                    for (ci, &cp) in seq.iter().enumerate() {
                        reused1.push(cp, u32::try_from(ci).unwrap_or(0));
                    }
                    let out1_warm = crate::shape(instance, &scale, &plan, reused1);

                    let mut reused2 = out2.into_unicode();
                    reused2.set_flags(flags);
                    for (ci, &cp) in seq.iter().enumerate() {
                        reused2.push(cp, u32::try_from(ci).unwrap_or(0));
                    }
                    let out2_warm = crate::shape(instance, &scale, &eager, reused2);

                    let gw1: Vec<_> = out1_warm
                        .glyph_infos()
                        .iter()
                        .map(|i| (i.glyph, i.cluster, i.flags))
                        .collect();
                    let gw2: Vec<_> = out2_warm
                        .glyph_infos()
                        .iter()
                        .map(|i| (i.glyph, i.cluster, i.flags))
                        .collect();
                    assert_eq!(gw1, gw2);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn ae5_apply_known_cursives_parity_and_fallbacks() -> Result<(), &'static str> {
        let sfnt = minimal_test_sfnt()?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "minimal sfnt")?;
        let instance = font.default_instance();

        for dir in [Direction::Ltr, Direction::Rtl] {
            let props = crate::props::ResolvedProperties {
                direction: dir,
                script: None,
                language: None,
            };
            let plan = ShapePlan::new(instance, props, &[]);
            let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
            let rtl_flags = [
                u32::from(lookup_flag::IGNORE_MARKS | lookup_flag::IGNORE_LIGATURES),
                u32::from(
                    lookup_flag::RIGHT_TO_LEFT
                        | lookup_flag::IGNORE_MARKS
                        | lookup_flag::IGNORE_LIGATURES,
                ),
                u32::from(lookup_flag::IGNORE_MARKS),
                0u32,
            ];
            for lprops in rtl_flags {
                for cl in [
                    ClusterLevel::MonotoneGraphemes,
                    ClusterLevel::MonotoneCharacters,
                    ClusterLevel::Characters,
                    ClusterLevel::Graphemes,
                ] {
                    for max_ops in -1..=6i32 {
                        let mk_buf = |known: bool| -> Result<Buffer, &'static str> {
                            let mut buf = Buffer::new();
                            assert!(buf.ensure(8));
                            buf.len = 8;
                            buf.direction = dir;
                            buf.cluster_level = cl;
                            buf.max_ops = max_ops;
                            // Glyphs:
                            // 0: cur1 (base)
                            // 1: mark (ignored when IGNORE_MARKS)
                            // 2: cur2 (base, span > 2 from 0 if IGNORE_MARKS)
                            // 3: lig (ignored when IGNORE_LIGATURES)
                            // 4: cur3 (base, span == 2 from 2 if lig skipped? no, span == 3)
                            // 5: cur4 (base, span == 2 from 4)
                            // 6: unmasked base (resets prev_kept to None)
                            // 7: cur5 (base, no prev_kept if 6 unmasked)
                            if let Some(cps) = buf.soa.codepoints.get_mut(..8) {
                                cps.copy_from_slice(&[10, 20, 11, 30, 12, 13, 14, 10]);
                            }
                            if let Some(gps) = buf.soa.glyph_props.get_mut(..8) {
                                gps.copy_from_slice(&[
                                    gprops::BASE_GLYPH,
                                    gprops::MARK,
                                    gprops::BASE_GLYPH,
                                    gprops::LIGATURE,
                                    gprops::BASE_GLYPH,
                                    gprops::BASE_GLYPH,
                                    gprops::BASE_GLYPH,
                                    gprops::BASE_GLYPH,
                                ]);
                            }
                            if let Some(cls) = buf.soa.clusters.get_mut(..8) {
                                cls.copy_from_slice(&[2, 0, 4, 1, 3, 5, 6, 7]);
                            }
                            if let Some(masks) = buf.soa.masks.get_mut(..8) {
                                masks.copy_from_slice(&[
                                    0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00, 0x80,
                                ]);
                            }
                            if let Some(p0) = buf.pos.v.get_mut(0) {
                                p0.x_offset = 5;
                                p0.y_offset = 10;
                                // Pre-existing reverse chain between 0 and 2 to exercise parent_chain == -ch.
                                p0.attach_chain = 2;
                                p0.attach_type = super::super::gpos::ATTACH_TYPE_CURSIVE;
                            }
                            if let Some(p2) = buf.pos.v.get_mut(2) {
                                p2.x_offset = -3;
                                p2.y_offset = 7;
                            }
                            buf.clean_tail = 8;
                            let mut lc = LazyLayoutCache::new();
                            lc.warm = true;
                            lc.glyph_lookups[GPOS].activate(&[1]);
                            lc.present = alloc::vec![1];
                            lc.column = alloc::vec![1, 0, 1, 0, 1, 1, 0, 1];
                            lc.column_len = 8;
                            lc.column_word = if known { 0 } else { usize::MAX };
                            for &(g0, g1, res) in &[
                                (10u32, 11u32, Some((100, -20, 15))),
                                (11, 12, Some((80, -10, -25))),
                                (12, 13, Some((60, -5, 12))),
                                (10, 12, None),
                                (10, 13, None),
                                (11, 13, Some((70, -15, 8))),
                                (14, 10, Some((50, -5, 4))),
                            ] {
                                let k = pair_cache::key(0, g0, g1).ok_or("key")?;
                                let cr = CursiveResult::new(res).ok_or("cursive result")?;
                                lc.pairs.put_cursive(k, cr);
                            }
                            buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
                            Ok(buf)
                        };

                        let mut b_known = mk_buf(true)?;
                        let mut b_slow = mk_buf(false)?;
                        let applied_known = {
                            let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_known);
                            ctx.set_lookup_mask(0x80);
                            ctx.set_lookup_props(lprops);
                            apply_cursives(&mut ctx, 0, Digest::full())
                        };
                        let applied_slow = {
                            let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut b_slow);
                            ctx.set_lookup_mask(0x80);
                            ctx.set_lookup_props(lprops);
                            apply_cursives(&mut ctx, 0, Digest::full())
                        };
                        assert_eq!(applied_known, applied_slow);
                        assert_eq!(b_known.successful, b_slow.successful);
                        assert_eq!(b_known.max_ops, b_slow.max_ops);
                        assert_eq!(b_known.broke, b_slow.broke);
                        assert_eq!(b_known.scratch_flags, b_slow.scratch_flags);
                        assert_eq!(b_known.soa.masks.get(..8), b_slow.soa.masks.get(..8));
                        assert_eq!(b_known.pos.v.get(..8), b_slow.pos.v.get(..8));
                    }
                }
            }
        }

        // Verify fallback flags (`HAS_DEFAULT_IGNORABLES`, `per_syllable`, `have_output`, non-horizontal).
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
        for case in 0..4u8 {
            let mut buf = Buffer::new();
            assert!(buf.ensure(2));
            buf.len = 2;
            buf.direction = if case == 3 {
                Direction::Ttb
            } else {
                Direction::Ltr
            };
            if case == 0 {
                buf.scratch_flags |= scratch::HAS_DEFAULT_IGNORABLES;
            } else if case == 2 {
                buf.have_output = true;
            }
            if let Some(cps) = buf.soa.codepoints.get_mut(..2) {
                cps.copy_from_slice(&[10, 11]);
            }
            if let Some(gps) = buf.soa.glyph_props.get_mut(..2) {
                gps.copy_from_slice(&[gprops::BASE_GLYPH, gprops::BASE_GLYPH]);
            }
            if let Some(masks) = buf.soa.masks.get_mut(..2) {
                masks.fill(0x80);
            }
            buf.clean_tail = 2;
            let mut lc = LazyLayoutCache::new();
            lc.warm = true;
            lc.glyph_lookups[GPOS].activate(&[1]);
            lc.present = alloc::vec![1];
            lc.column = alloc::vec![1, 1];
            lc.column_len = 2;
            lc.column_word = 0;
            let k = pair_cache::key(0, 10, 11).ok_or("k")?;
            lc.pairs
                .put_cursive(k, CursiveResult::new(Some((10, -5, 3))).ok_or("cr")?);
            buf.lazy_cache = Some(alloc::boxed::Box::new(lc));
            let mut ctx = ApplyContext::new(GPOS, &plan, &sf, &mut buf);
            ctx.set_lookup_mask(0x80);
            ctx.per_syllable = case == 1;
            let (_, stop) = apply_known_cursives(&mut ctx, 0);
            assert_eq!(stop, KNOWN_FALLBACK);
        }
        Ok(())
    }

    #[test]
    fn af1a_parsed_sub_cache_parity_boundaries_and_budget_fallback() -> Result<(), &'static str> {
        let build_sfnt = |tables: &[(&[u8; 4], &[u8])]| -> Result<Vec<u8>, &'static str> {
            let mut sfnt = Vec::new();
            sfnt.extend(0x0001_0000u32.to_be_bytes());
            let count = u16::try_from(tables.len()).map_err(|_| "count")?;
            sfnt.extend(count.to_be_bytes());
            sfnt.extend([0, 64, 0, 2, 0, 16]);
            let mut body = Vec::new();
            let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
            for &(tag, data) in tables {
                sfnt.extend(tag);
                sfnt.extend(0u32.to_be_bytes());
                let off = u32::try_from(dir_end.saturating_add(body.len())).map_err(|_| "off")?;
                let len = u32::try_from(data.len()).map_err(|_| "len")?;
                sfnt.extend(off.to_be_bytes());
                sfnt.extend(len.to_be_bytes());
                body.extend_from_slice(data);
                while !body.len().is_multiple_of(4) {
                    body.push(0);
                }
            }
            sfnt.extend_from_slice(&body);
            Ok(sfnt)
        };
        let build_layout =
            |feat_tag: &[u8; 4], look_bodies: &[(u16, &[u8])]| -> Result<Vec<u8>, &'static str> {
                let mut out = Vec::new();
                // Header: ver, scriptList@10, featureList@30, lookupList@44+2*n
                let feat_len = 2usize
                    .saturating_add(6)
                    .saturating_add(4)
                    .saturating_add(look_bodies.len().saturating_mul(2));
                let feat_off = 30usize;
                let llist_off = feat_off.saturating_add(feat_len);
                out.extend([0, 1, 0, 0, 0, 10]);
                out.extend(u16::try_from(feat_off).map_err(|_| "foff")?.to_be_bytes());
                out.extend(u16::try_from(llist_off).map_err(|_| "loff")?.to_be_bytes());
                // @10 ScriptList (20 bytes)
                out.extend([0, 1, b'D', b'F', b'L', b'T', 0, 8]);
                out.extend([0, 4, 0, 0]);
                out.extend([0, 0, 255, 255, 0, 1, 0, 0]);
                // @30 FeatureList
                out.extend([0, 1]);
                out.extend(feat_tag);
                out.extend([0, 8]);
                out.extend([0, 0]);
                out.extend(
                    u16::try_from(look_bodies.len())
                        .map_err(|_| "fc")?
                        .to_be_bytes(),
                );
                for idx in 0..look_bodies.len() {
                    out.extend(u16::try_from(idx).map_err(|_| "li")?.to_be_bytes());
                }
                // LookupList
                let n = look_bodies.len();
                out.extend(u16::try_from(n).map_err(|_| "lc")?.to_be_bytes());
                let mut cur_off = 2usize.saturating_add(n.saturating_mul(2));
                let mut bodies = Vec::new();
                for &(lty, sub) in look_bodies {
                    out.extend(u16::try_from(cur_off).map_err(|_| "lo")?.to_be_bytes());
                    let start = bodies.len();
                    bodies.extend(lty.to_be_bytes());
                    bodies.extend([0, 0, 0, 1, 0, 8]); // flag=0, subCount=1, sub@8
                    bodies.extend_from_slice(sub);
                    cur_off = cur_off.saturating_add(bodies.len().saturating_sub(start));
                }
                out.extend_from_slice(&bodies);
                Ok(out)
            };

        // GSUB:
        // 0: SingleDelta (type 1 fmt 1): gid 10 -> 11 (+1)
        let sub_single_delta = [0u8, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 10];
        // 1: SingleList (type 1 fmt 2): gid 12 -> 13
        let sub_single_list = [0u8, 2, 0, 8, 0, 1, 0, 13, 0, 1, 0, 1, 0, 12];
        // 2: Multiple (type 2 fmt 1): gid 14 -> [15, 16]
        let sub_multiple = [
            0u8, 1, 0, 8, 0, 1, 0, 14, // cov@8, count=1, seq0@14
            0, 1, 0, 1, 0, 14, // @8 cov [14]
            0, 2, 0, 15, 0, 16, // @14 seq [15, 16]
        ];
        // 3: Ligature (type 4 fmt 1): [15, 16] -> 17
        let sub_lig = [
            0u8, 1, 0, 8, 0, 1, 0, 14, // cov@8, count=1, set0@14
            0, 1, 0, 1, 0, 15, // @8 cov [15]
            0, 1, 0, 4, // @14 LigatureSet: count=1, lig0@4
            0, 17, 0, 2, 0, 16, // @18 Ligature: glyph=17, compCount=2, comp=[16]
        ];
        let gsub = build_layout(
            b"liga",
            &[
                (1, &sub_single_delta),
                (1, &sub_single_list),
                (2, &sub_multiple),
                (4, &sub_lig),
            ],
        )?;

        // GPOS:
        // 0: Single (type 1 fmt 1): gid 11 -> x_advance +10
        let pos_single = [0u8, 1, 0, 8, 0, 4, 0, 10, 0, 1, 0, 1, 0, 11];
        // 1: PairGlyphs (type 2 fmt 1): (13, 17) -> x_advance -5
        let pos_pair = [
            0u8, 1, 0, 10, 0, 4, 0, 0, 0, 1, 0, 16, // cov@10, f1=4, f2=0, count=1, set0@16
            0, 1, 0, 1, 0, 13, // @10 cov [13]
            0, 1, 0, 17, 0xFF, 0xFB, // @16 PairSet: count=1, second=17, x_adv=-5
        ];
        let gpos = build_layout(b"kern", &[(1, &pos_single), (2, &pos_pair)])?;

        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[34..36].copy_from_slice(&32u16.to_be_bytes());
        let hmtx = alloc::vec![0u8; 32 * 4];
        let mut maxp = [0u8; 6];
        maxp[0..6].copy_from_slice(&[0, 0, 0x50, 0, 0, 32]);
        let sfnt = build_sfnt(&[
            (b"GPOS", &gpos),
            (b"GSUB", &gsub),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ])?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "Font::new")?;
        let props = crate::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan_lazy = crate::plan::ShapePlan::new(font.default_instance(), props.clone(), &[]);
        let plan_eager =
            crate::plan::ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();
        let sf = ShapeFont::new(
            font.default_instance(),
            crate::Scale::unscaled(&font),
            None,
            None,
            None,
        );

        let pattern = [10u32, 12, 14, 18];
        let run_case = |plan: &ShapePlan<'_>, buf: &mut Buffer, len: usize, track_unsafe: bool| {
            buf.idx = 0;
            buf.len = 0;
            buf.out_len = 0;
            buf.have_output = false;
            buf.have_separate_output = false;
            buf.flags = if track_unsafe {
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT
            } else {
                BufferFlags::DEFAULT
            };
            assert!(buf.ensure(len));
            buf.len = len;
            buf.digest = crate::digest::Digest::default();
            for i in 0..len {
                let cp = pattern.get(i % pattern.len()).copied().unwrap_or(10);
                if let Some(slot) = buf.soa.codepoints.get_mut(i) {
                    *slot = cp;
                }
                if let Some(slot) = buf.soa.masks.get_mut(i) {
                    *slot = plan.map.global_mask;
                }
                if let Some(slot) = buf.soa.clusters.get_mut(i) {
                    *slot = u32::try_from(i).unwrap_or(0);
                }
                if let Some(slot) = buf.pos.v.get_mut(i) {
                    *slot = crate::buffer::Pos::default();
                }
                buf.digest.add(cp);
            }
            if track_unsafe {
                apply_map::<true>(GSUB, plan, &sf, buf);
                apply_map::<true>(GPOS, plan, &sf, buf);
            } else {
                apply_map::<false>(GSUB, plan, &sf, buf);
                apply_map::<false>(GPOS, plan, &sf, buf);
            }
        };

        // Warmup a reused lazy buffer, then test boundaries len = 1,4,8,9,12,13,15,16,17.
        let mut lazy_buf = Buffer::new();
        lazy_buf.shape_count = 1;
        run_case(&plan_lazy, &mut lazy_buf, 16, false);
        assert!(
            lazy_buf
                .lazy_cache
                .as_deref()
                .is_some_and(|lc| lc.parsed_subs.byte_usage() > 0),
            "ParsedSubCache must populate on warm run"
        );

        for track_unsafe in [false, true] {
            for len in [1usize, 4, 8, 9, 12, 13, 15, 16, 17] {
                lazy_buf.shape_count = 2;
                run_case(&plan_lazy, &mut lazy_buf, len, track_unsafe);
                let mut eager_buf = Buffer::new();
                eager_buf.shape_count = 2;
                run_case(&plan_eager, &mut eager_buf, len, track_unsafe);
                assert_eq!(
                    lazy_buf.soa.codepoints.get(..lazy_buf.len),
                    eager_buf.soa.codepoints.get(..eager_buf.len),
                    "codepoints mismatch at len={len} track_unsafe={track_unsafe}"
                );
                assert_eq!(
                    lazy_buf.pos.v.get(..lazy_buf.len),
                    eager_buf.pos.v.get(..eager_buf.len),
                    "pos mismatch at len={len} track_unsafe={track_unsafe}"
                );
                assert_eq!(
                    lazy_buf.soa.masks.get(..lazy_buf.len),
                    eager_buf.soa.masks.get(..eager_buf.len),
                    "masks mismatch at len={len} track_unsafe={track_unsafe}"
                );
            }
        }

        // Budget overflow fallback: saturate `parsed_subs` to 512 KiB, then ensure fallback to `parse_sub` matches eager.
        let mut overflow_buf = Buffer::new();
        overflow_buf.shape_count = 1;
        let _ = ensure_buffer_lazy_cache(&plan_lazy, &mut overflow_buf);
        if let Some(lc) = overflow_buf.lazy_cache.as_deref_mut() {
            while lc
                .parsed_subs
                .push(crate::buffer::ParsedSub::Invalid)
                .is_some()
            {}
            assert!(lc.parsed_subs.byte_usage() <= crate::buffer::PARSED_SUB_BUDGET_BYTES);
        }
        for len in [4usize, 16] {
            run_case(&plan_lazy, &mut overflow_buf, len, false);
            let mut eager_buf = Buffer::new();
            eager_buf.shape_count = 1;
            run_case(&plan_eager, &mut eager_buf, len, false);
            assert_eq!(
                overflow_buf.soa.codepoints.get(..overflow_buf.len),
                eager_buf.soa.codepoints.get(..eager_buf.len),
                "overflow fallback codepoints mismatch at len={len}"
            );
            assert_eq!(
                overflow_buf.pos.v.get(..overflow_buf.len),
                eager_buf.pos.v.get(..eager_buf.len),
                "overflow fallback pos mismatch at len={len}"
            );
        }

        // Major 1: GposPairClasses with `c2 == 0` & non-intersecting digest_second must return false
        // without advancing `idx`, matching `with_eager_lookups()`.
        let pos_pair_cls_c2_0: [u8; 28] = [
            0, 2, 0, 16, 0, 4, 0, 0, 0, 22, 0, 26, 0, 1, 0,
            0, // fmt=2, cov@16, cd1@22, cd2@26, c1=1, c2=0
            0, 1, 0, 1, 0, 10, // @16 cov [10]
            0, 2, 0, 0, // @22 cd1 (fmt 2, 0 ranges)
            0, 2, // @26 cd2 header part
        ];
        let mut pos_pair_cls = pos_pair_cls_c2_0.to_vec();
        pos_pair_cls.extend_from_slice(&[0, 0]); // @26 cd2 (4 bytes total)
        let gpos_c2_0 = build_layout(b"kern", &[(2, &pos_pair_cls)])?;
        let sfnt_c2_0 = build_sfnt(&[
            (b"GPOS", &gpos_c2_0),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ])?;
        let f_c2_0 = sofel_font::Font::new(&sfnt_c2_0, 0).map_err(|_| "f_c2_0")?;
        let p_c2_0_lazy = ShapePlan::new(
            f_c2_0.default_instance(),
            crate::ResolvedProperties {
                direction: Direction::Ltr,
                script: None,
                language: None,
            },
            &[],
        );
        let p_c2_0_eager = p_c2_0_lazy.clone().with_eager_lookups();
        let sf_c2_0 = ShapeFont::new(
            f_c2_0.default_instance(),
            crate::Scale::unscaled(&f_c2_0),
            None,
            None,
            None,
        );
        let mut b_c2_lazy = Buffer::new();
        b_c2_lazy.shape_count = 1;
        let mut b_c2_eager = Buffer::new();
        b_c2_eager.shape_count = 1;
        for b in [&mut b_c2_lazy, &mut b_c2_eager] {
            assert!(b.ensure(2));
            b.len = 2;
            b.flags = BufferFlags::PRODUCE_UNSAFE_TO_CONCAT;
            b.digest = crate::digest::Digest::default();
            if let Some(cps) = b.soa.codepoints.get_mut(..2) {
                cps.copy_from_slice(&[10, 20]);
            }
            if let Some(ms) = b.soa.masks.get_mut(..2) {
                ms.fill(p_c2_0_lazy.map.global_mask);
            }
            b.digest.add(10);
            b.digest.add(20);
        }
        apply_map::<true>(GPOS, &p_c2_0_lazy, &sf_c2_0, &mut b_c2_lazy);
        apply_map::<true>(GPOS, &p_c2_0_eager, &sf_c2_0, &mut b_c2_eager);
        assert_eq!(b_c2_lazy.idx, b_c2_eager.idx);
        assert_eq!(b_c2_lazy.soa.masks.get(..2), b_c2_eager.soa.masks.get(..2));

        // Minor 1: `ensure_parsed_sub` records `PARSED_SUB_INVALID` without pushing to `parsed_subs`.
        let mut inv_buf = Buffer::new();
        inv_buf.shape_count = 1;
        let _ = ensure_buffer_lazy_cache(&plan_lazy, &mut inv_buf);
        let inv_meta = LazySubMeta {
            digest_second: crate::digest::Digest::default(),
            raw_off: 0,
            raw_len: 4,
            effective_type: 99,
            pair_index: None,
            pair_cov_map: None,
            context_id: None,
        };
        if let Some(lc) = inv_buf.lazy_cache.as_deref_mut() {
            let usage_before = lc.parsed_subs.byte_usage();
            let invalid_idx = lc.subtables.len();
            lc.subtables.push(LazySubtableCache {
                digest: crate::digest::Digest::default(),
                digest_second: inv_meta.digest_second,
                raw_off: inv_meta.raw_off,
                raw_len: inv_meta.raw_len,
                effective_type: inv_meta.effective_type,
                pair_index: None,
                pair_cov_map: None,
                context_id: None,
                context_records_off: 0,
                context_records_len: 0,
                rule_meta: 0,
                chain_set_off: 0,
                chain_set_len: 0,
                ab1_off: 0,
                ab1_len: 0,
                parsed_sub: PARSED_SUB_UNSET,
            });
            let raw_dummy = [0u8; 8];
            assert!(
                ensure_parsed_sub(lc, GSUB, invalid_idx, &inv_meta, Some(&raw_dummy)).is_none()
            );
            assert_eq!(
                lc.subtables.get(invalid_idx).map(|s| s.parsed_sub),
                Some(PARSED_SUB_INVALID)
            );
            assert_eq!(lc.parsed_subs.byte_usage(), usage_before);
            // Second call returns None immediately via PARSED_SUB_INVALID.
            assert!(
                ensure_parsed_sub(lc, GSUB, invalid_idx, &inv_meta, Some(&raw_dummy)).is_none()
            );
        }
        Ok(())
    }

    #[test]
    fn af1b_present_only_single_stage_bypass_and_multi_stage_cache() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 32];
        let cmap = [
            0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12, 0, 4, 0, 32, 0, 0, 0, 4, 0, 4, 0, 1, 0, 0, 0,
            0x44, 0xFF, 0xFF, 0, 0, 0, 0x41, 0xFF, 0xFF, 0xFF, 0xC9, 0, 1, 0, 0, 0, 0,
        ];
        let sub_s0: [u8; 12] = [0, 1, 0, 6, 0, 10, 0, 1, 0, 1, 0, 10];
        let mut gsub = Vec::new();
        gsub.extend([0u8, 1, 0, 0, 0, 10, 0, 30, 0, 44]);
        gsub.extend([
            0, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 1, 0, 0,
        ]);
        gsub.extend([0, 1, b'c', b'c', b'm', b'p', 0, 8, 0, 0, 0, 1, 0, 0]);
        gsub.extend([0u8, 1, 0, 4, 0, 1, 0, 0, 0, 1, 0, 8]);
        gsub.extend_from_slice(&sub_s0);

        let sfnt = build_test_sfnt_with_tables(&[
            (b"GSUB", &gsub),
            (b"cmap", &cmap),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ])?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let mut single_plan = ShapePlan::new(instance, props.clone(), &[]);
        if let Some(st) = single_plan.map.stages.get_mut(GSUB) {
            *st = alloc::vec![super::super::map::StageMap {
                last_lookup: 1,
                pause: None,
                pause_changes_masks: false,
            }];
        }
        if let Some(bits) = single_plan.map.lookup_bits.get_mut(GSUB) {
            *bits = alloc::vec![1, 1];
        }
        if let Some(s) = single_plan.map.ops_sig.get_mut(GSUB) {
            *s = 0;
        }
        assert!(!single_plan.map.has_pause[GSUB]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);

        // 1. Single-stage no-pause warm run bypasses `present_ops`.
        let mut single_buf = Buffer::new();
        assert!(single_buf.ensure(16));
        single_buf.len = 16;
        if let Some(cps) = single_buf.soa.codepoints.get_mut(..16) {
            cps.fill(10);
        }
        if let Some(masks) = single_buf.soa.masks.get_mut(..16) {
            masks.fill(single_plan.map.global_mask);
        }
        single_buf.digest.add(10);
        single_buf.shape_count = 1;
        apply_map::<false>(GSUB, &single_plan, &sf, &mut single_buf);
        assert_eq!(single_buf.soa.codepoints.first().copied(), Some(20));
        let slc = single_buf.lazy_cache.as_deref().ok_or("slc")?;
        assert!(slc.present_ops_key[GSUB].is_none());
        assert!(slc.present_ops[GSUB].is_empty());

        // 2. Multi-stage (`stages.len() > 1`) plan lazily builds `present_ops` only when `warm == true`.
        let mut multi_plan = ShapePlan::new(instance, props, &[]);
        let lk0 = multi_plan
            .map
            .lookups
            .first()
            .and_then(|v| v.first())
            .copied()
            .ok_or("lk0")?;
        if let Some(st) = multi_plan.map.stages.get_mut(GSUB) {
            *st = alloc::vec![
                super::super::map::StageMap {
                    last_lookup: 0,
                    pause: None,
                    pause_changes_masks: false,
                },
                super::super::map::StageMap {
                    last_lookup: 1,
                    pause: None,
                    pause_changes_masks: false,
                },
            ];
        }
        if let Some(bits) = multi_plan.map.lookup_bits.get_mut(GSUB) {
            *bits = alloc::vec![1, 0, 1];
        }
        let sig = super::super::map::compute_ops_sig(
            multi_plan
                .map
                .stages
                .get(GSUB)
                .map_or(&[][..], Vec::as_slice),
            &[lk0],
            multi_plan.layout.gsub.lookup_count(),
        );
        if let Some(s) = multi_plan.map.ops_sig.get_mut(GSUB) {
            *s = sig;
        }
        let mut multi_buf = Buffer::new();
        assert!(multi_buf.ensure(16));
        multi_buf.len = 16;
        if let Some(cps) = multi_buf.soa.codepoints.get_mut(..16) {
            cps.fill(10);
        }
        if let Some(masks) = multi_buf.soa.masks.get_mut(..16) {
            masks.fill(multi_plan.map.global_mask);
        }
        multi_buf.digest.add(10);
        multi_buf.shape_count = 1;
        apply_map::<false>(GSUB, &multi_plan, &sf, &mut multi_buf);
        assert_eq!(multi_buf.soa.codepoints.first().copied(), Some(20));
        let mlc = multi_buf.lazy_cache.as_deref().ok_or("mlc")?;
        assert!(mlc.present_ops_key[GSUB].is_some());
        assert_eq!(mlc.present_ops[GSUB].len(), 1);
        Ok(())
    }

    #[test]
    fn ae4_short_single_and_multiple_soa_parity() -> Result<(), &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 32];
        let cmap = [
            0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12, 0, 4, 0, 32, 0, 0, 0, 4, 0, 4, 0, 1, 0, 0, 0,
            0x48, 0xFF, 0xFF, 0, 0, 0, 0x41, 0xFF, 0xFF, 0xFF, 0xC9, 0, 1, 0, 0, 0, 0,
        ];
        let gdef: [u8; 40] = [
            0, 1, 0, 0, 0, 12, 0, 0, 0, 0, 0, 0, 0, 2, 0, 4, 0, 10, 0, 17, 0, 1, 0, 21, 0, 21, 0,
            3, 0, 25, 0, 25, 0, 1, 0, 26, 0, 26, 0, 2,
        ];

        let sub_mult: Vec<u8> = {
            let mut v = Vec::new();
            let cov_off = 16u16;
            v.extend([0u8, 1]);
            v.extend(cov_off.to_be_bytes());
            v.extend([0u8, 5]);
            let seq_offsets = [30u16, 34, 42, 52, 54];
            for off in seq_offsets {
                v.extend(off.to_be_bytes());
            }
            v.extend([0u8, 1, 0, 5, 0, 10, 0, 11, 0, 12, 0, 13, 0, 14]);
            v.extend([0u8, 1, 0, 20]);
            v.extend([0u8, 3, 0, 20, 0, 21, 0, 22]);
            v.extend([0u8, 4, 0, 20, 0, 21, 0, 22, 0, 23]);
            v.extend([0u8, 0]);
            v.extend([0u8, 5, 0, 20, 0, 20, 0, 21, 0, 22, 0, 23]);
            v
        };
        let sub_s0: [u8; 12] = [0, 1, 0, 6, 0, 5, 0, 1, 0, 1, 0, 20];
        let sub_s1: [u8; 18] = [0, 2, 0, 10, 0, 2, 0, 26, 0, 21, 0, 1, 0, 2, 0, 22, 0, 23];

        let mut gsub = Vec::new();
        gsub.extend([0u8, 1, 0, 0, 0, 10, 0, 30, 0, 46]);
        gsub.extend([
            0, 1, b'D', b'F', b'L', b'T', 0, 8, 0, 4, 0, 0, 0, 0, 255, 255, 0, 1, 0, 0,
        ]);
        gsub.extend([0, 1, b'c', b'c', b'm', b'p', 0, 8, 0, 0, 0, 2, 0, 0, 0, 1]);
        let l0_len = 8usize.saturating_add(sub_mult.len());
        let l0_off = 6u16;
        let l1_off = l0_off.wrapping_add(u16::try_from(l0_len).unwrap_or(0));
        gsub.extend([0u8, 2]);
        gsub.extend(l0_off.to_be_bytes());
        gsub.extend(l1_off.to_be_bytes());
        gsub.extend([0u8, 2, 0, 0, 0, 1, 0, 8]);
        gsub.extend_from_slice(&sub_mult);
        gsub.extend([0u8, 1, 0, 0, 0, 2, 0, 10, 0, 22]);
        gsub.extend_from_slice(&sub_s0);
        gsub.extend_from_slice(&sub_s1);

        let sfnt = build_test_sfnt_with_tables(&[
            (b"GDEF", &gdef),
            (b"GSUB", &gsub),
            (b"cmap", &cmap),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ])?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = crate::props::ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let eager = plan.clone().with_eager_lookups();
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);
        let scale = crate::Scale::unscaled(&font);
        let stages = plan.map.stages.first().map_or(&[][..], Vec::as_slice);
        let lookups = plan.map.lookups.first().map_or(&[][..], Vec::as_slice);
        let mask = plan.map.global_mask;

        type Ae4Case<'a> = (&'a [u32], &'a [u32], Option<u8>, usize, i32);
        let cases: &[Ae4Case<'_>] = &[
            (&[10, 15, 10], &[0, 1, 2], None, 64, 64),
            (&[11, 10], &[0, 1], None, 64, 64),
            (&[12, 12, 12, 12], &[0, 1, 2, 3], None, 64, 64),
            (&[13, 10], &[0, 1], None, 64, 64),
            (&[11, 13, 10], &[0, 1, 2], None, 64, 64),
            (&[14, 10], &[0, 1], None, 64, 64),
            (&[11, 14], &[0, 1], None, 64, 64),
            (&[11, 10], &[0, 1], Some(3), 64, 64),
            (&[12, 12], &[0, 1], None, 5, 64),
            (
                &[12, 12, 12, 12, 12, 12, 12, 12, 12, 12],
                &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
                None,
                33,
                64,
            ),
            (&[11, 13, 10], &[2, 1, 0], None, 64, 0),
        ];
        for &(cps, cls, lig_id, max_len, max_ops) in cases {
            let mk_buf = || -> Result<Buffer, &'static str> {
                let mut b = Buffer::new();
                assert!(b.ensure(cps.len()));
                b.len = cps.len();
                if let Some(dst) = b.soa.codepoints.get_mut(..cps.len()) {
                    dst.copy_from_slice(cps);
                }
                if let Some(dst) = b.soa.clusters.get_mut(..cls.len()) {
                    dst.copy_from_slice(cls);
                }
                if let Some(dst) = b.soa.masks.get_mut(..cps.len()) {
                    dst.fill(mask);
                }
                if let Some(lid) = lig_id {
                    b.soa.set_lig_props_for_ligature_at(0, lid, 2);
                    b.scratch_flags |= scratch::HAS_LIG_PROPS;
                    if let Some(gp) = b.soa.glyph_props.get_mut(0) {
                        *gp = gprops::LIGATURE;
                    }
                }
                for &cp in cps {
                    b.digest.add(cp);
                }
                b.clean_tail = cps.len();
                b.max_len = max_len;
                b.max_ops = max_ops;
                let mut lc = LazyLayoutCache::new();
                lc.warm = true;
                lc.sync_tables(
                    plan.layout.font_serial,
                    plan.layout.gsub.lookup_count(),
                    plan.layout.gpos.lookup_count(),
                    plan.layout.gdef.mark_set_count(),
                );
                b.lazy_cache = Some(alloc::boxed::Box::new(lc));
                Ok(b)
            };
            let mut b_fast = mk_buf()?;
            let mut b_slow = mk_buf()?;
            apply_short_warm_gsub::<false>(&plan, &sf, &mut b_fast, stages, lookups);
            apply_short_warm_gsub::<true>(&plan, &sf, &mut b_slow, stages, lookups);
            assert_eq!(b_fast.successful, b_slow.successful);
            assert_eq!(b_fast.max_ops, b_slow.max_ops);
            assert_eq!(b_fast.len, b_slow.len);
            assert_eq!(b_fast.digest, b_slow.digest);
            assert_eq!(
                b_fast.scratch_flags & scratch::HAS_MARKS,
                b_slow.scratch_flags & scratch::HAS_MARKS
            );
            assert_eq!(
                b_fast.scratch_flags & scratch::HAS_LIG_PROPS,
                b_slow.scratch_flags & scratch::HAS_LIG_PROPS
            );
            assert_eq!(
                b_fast.soa.codepoints.get(..b_fast.len),
                b_slow.soa.codepoints.get(..b_slow.len)
            );
            assert_eq!(
                b_fast.soa.clusters.get(..b_fast.len),
                b_slow.soa.clusters.get(..b_slow.len)
            );
            assert_eq!(
                b_fast.soa.glyph_props.get(..b_fast.len),
                b_slow.soa.glyph_props.get(..b_slow.len)
            );
            let lp_fast: Option<Vec<u8>> = b_fast
                .soa
                .cold
                .get(..b_fast.len)
                .map(|s| s.iter().map(|c| c.lig_props).collect());
            let lp_slow: Option<Vec<u8>> = b_slow
                .soa
                .cold
                .get(..b_slow.len)
                .map(|s| s.iter().map(|c| c.lig_props).collect());
            assert_eq!(lp_fast, lp_slow);
        }

        let seqs: &[&[u32]] = &[
            &[0x41, 0x46, 0x41],
            &[0x43, 0x43, 0x43, 0x43],
            &[0x42, 0x44, 0x45],
        ];
        for &seq in seqs {
            let mut u1 = crate::UnicodeBuffer::new();
            let mut u2 = crate::UnicodeBuffer::new();
            for pass in 0..2 {
                for (ci, &cp) in seq.iter().enumerate() {
                    u1.push(cp, u32::try_from(ci).unwrap_or(0));
                    u2.push(cp, u32::try_from(ci).unwrap_or(0));
                }
                let o1 = crate::shape(instance, &scale, &plan, u1);
                let o2 = crate::shape(instance, &scale, &eager, u2);
                let g1: Vec<_> = o1
                    .glyph_infos()
                    .iter()
                    .map(|i| (i.glyph, i.cluster))
                    .collect();
                let g2: Vec<_> = o2
                    .glyph_infos()
                    .iter()
                    .map(|i| (i.glyph, i.cluster))
                    .collect();
                assert_eq!(g1, g2, "pass={pass}");
                u1 = o1.into_unicode();
                u2 = o2.into_unicode();
            }
        }
        Ok(())
    }
}
