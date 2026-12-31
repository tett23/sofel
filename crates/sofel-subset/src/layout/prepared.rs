//! Precompiled GSUB/GPOS layout closure structures (`PreparedLayout`) for
//! low/zero-allocation, zero-parsing closure in `Plan::with_prepared` (ADR 0257).

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::Range;

use sofel_font::read::Tag;

use super::context::{
    ClassRuleSets, ClosureScratch, GlyphRuleSets, chain_rule_view, chain3_view,
    coverage_offset_width, offset_views, rule_view,
};
use super::data::{Cls, Cov, D, SequenceSets, SingleSubst, ligatures, n16, n32};
use super::gpos::PairSets;
use super::limits::{
    CLOSURE_MAX_STAGES, MAX_FEATURE_INDICES, MAX_LANGSYS, MAX_LOOKUP_VISIT_COUNT,
    MAX_NESTING_LEVEL, MAX_SCRIPTS,
};
use super::{Gsubgpos, Kind, subtables_iter};
use crate::bits::BitSet;
use crate::input::DEFAULT_LAYOUT_FEATURES;
use crate::prepared::CsrGraph;
use crate::set::INVALID;

const CLASS_ZERO_BIT: u32 = 0x8000_0000;
const EMPTY_CLASS_TOKEN: u32 = u32::MAX;

/// 事前コンパイル済み合字ルールの節表現。
#[derive(Clone, Debug)]
pub(crate) struct LigatureClause {
    pub first_glyph: u32,
    pub ligature_glyph: u32,
    pub component_range: Range<u32>,
}

/// 事前コンパイル済み文脈ルールの節表現。
#[derive(Clone, Debug)]
pub(crate) struct ContextClause {
    pub first_val: u32,
    pub input_count: u16,
    pub backtrack_range: Range<u32>,
    pub input_range: Range<u32>,
    pub lookahead_range: Range<u32>,
    pub lookup_range: Range<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ContextClauseKind {
    Glyph,
    Class,
    Coverage,
}

#[derive(Clone, Debug)]
pub(crate) struct ContextSubtable {
    pub kind: ContextClauseKind,
    pub outer_cov_id: u32,
    pub clause_range: Range<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SingleRange {
    pub cov_id: u32,
    pub delta: u32,
    pub mask: u32,
}

#[derive(Clone, Debug)]
pub(crate) struct SingleMultiSubtable {
    pub entry_range: Range<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct ReverseChainClause {
    pub cov_id: u32,
    pub backtrack_range: Range<u32>,
    pub lookahead_range: Range<u32>,
    pub pair_range: Range<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct Pair1Subtable {
    pub cov_id: u32,
    pub set_range: Range<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct PairCovSubtable {
    pub cov1_id: u32,
    pub other_id: u32,
    pub is_class: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LookupSlices {
    pub single_ranges: Range<u32>,
    pub single_multi: Range<u32>,
    pub ligatures: Range<u32>,
    pub reverse: Range<u32>,
    pub contexts: Range<u32>,
    pub pair1s: Range<u32>,
    pub pair_covs: Range<u32>,
    pub has_unknown: bool,
}

/// Prepared に保持する事前索引済み GSUB または GPOS 閉包構造。
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparedLayout {
    pub lookup_count: u32,
    pub lookup_triggers: Vec<BitSet>,
    pub may_have_non_1to1: BitSet,
    pub has_feature_variations: bool,
    pub feature_tags: Vec<u32>,
    pub script_tags: Vec<u32>,
    pub feature_has_params: BitSet,
    pub feature_to_lookups: CsrGraph,
    pub default_features: BitSet,
    pub default_lookups: BitSet,
    pub coverages: Vec<BitSet>,
    pub class_sets: Vec<BitSet>,
    pub class_non_zero: Vec<BitSet>,
    pub single_ranges: Vec<SingleRange>,
    pub single_multi_subtables: Vec<SingleMultiSubtable>,
    pub single_multi_entries: Vec<(u32, Range<u32>)>,
    pub single_multi_pool: Vec<u32>,
    pub ligatures: Vec<LigatureClause>,
    pub ligature_components: Vec<u32>,
    pub reverse_clauses: Vec<ReverseChainClause>,
    pub reverse_covs: Vec<u32>,
    pub reverse_pairs: Vec<(u32, u32)>,
    pub context_subtables: Vec<ContextSubtable>,
    pub clauses: Vec<ContextClause>,
    pub clause_values: Vec<u32>,
    pub clause_lookups: Vec<(u16, u16)>,
    pub pair1_subtables: Vec<Pair1Subtable>,
    pub pair1_sets: Vec<(u32, Range<u32>)>,
    pub pair1_seconds: Vec<u32>,
    pub pair_covs: Vec<PairCovSubtable>,
    pub lookup_slices: Vec<LookupSlices>,
}

struct BuildCache {
    cov_map: BTreeMap<usize, u32>,
    classdefs: BTreeMap<usize, (u32, BTreeMap<u32, u32>)>,
}

impl BuildCache {
    fn new() -> Self {
        Self {
            cov_map: BTreeMap::new(),
            classdefs: BTreeMap::new(),
        }
    }

    fn add_cov(&mut self, t: Gsubgpos<'_>, cov: Cov<'_>, coverages: &mut Vec<BitSet>) -> u32 {
        if cov.0.0.is_empty() {
            return 0;
        }
        let off = t.delta(cov.0);
        if let Some(&id) = self.cov_map.get(&off) {
            return id;
        }
        let mut bs = BitSet::new();
        cov.add_to_bitset(&mut bs);
        let id = n32(coverages.len());
        coverages.push(bs);
        self.cov_map.insert(off, id);
        id
    }

    fn ensure_classdef(
        &mut self,
        t: Gsubgpos<'_>,
        cd: Cls<'_>,
        class_sets: &mut Vec<BitSet>,
        class_non_zero: &mut Vec<BitSet>,
    ) -> usize {
        let off = if cd.0.0.is_empty() {
            usize::MAX
        } else {
            t.delta(cd.0)
        };
        if self.classdefs.contains_key(&off) {
            return off;
        }
        let mut nz = BitSet::new();
        let mut per_class: BTreeMap<u32, u32> = BTreeMap::new();
        if !cd.0.0.is_empty() {
            cd.for_each_non_zero(|a, z, cls| {
                nz.add_range(a, z);
                let idx = *per_class.entry(cls).or_insert_with(|| {
                    let id = n32(class_sets.len());
                    class_sets.push(BitSet::new());
                    id
                });
                if let Some(b) = class_sets.get_mut(idx as usize) {
                    b.add_range(a, z);
                }
            });
        }
        let nz_idx = n32(class_non_zero.len());
        class_non_zero.push(nz);
        self.classdefs.insert(off, (nz_idx, per_class));
        off
    }

    fn class_token(&self, off: usize, cls: u32) -> u32 {
        let Some((nz_idx, per_class)) = self.classdefs.get(&off) else {
            return EMPTY_CLASS_TOKEN;
        };
        if cls == 0 {
            CLASS_ZERO_BIT | *nz_idx
        } else {
            per_class.get(&cls).copied().unwrap_or(EMPTY_CLASS_TOKEN)
        }
    }

    fn class_non_zero_idx(&self, off: usize) -> u32 {
        self.classdefs.get(&off).map_or(0, |&(nz_idx, _)| nz_idx)
    }
}

fn collect_default_features(t: Gsubgpos<'_>) -> BitSet {
    let mut filter = BitSet::new();
    for i in 0..t.feature_count() {
        let tag = t.feature_tag(i);
        if tag != 0
            && DEFAULT_LAYOUT_FEATURES
                .iter()
                .any(|def| Tag::new(def).to_u32() == tag)
        {
            filter.add(n32(i));
        }
    }
    let mut out = BitSet::new();
    let mut visited_script = BitSet::new();
    let mut visited_langsys = BitSet::new();
    let mut script_count = 0u32;
    let mut langsys_count = 0u32;
    for si in 0..t.script_count() {
        let s = t.script(si);
        if s.u16(0) == 0 && s.u16(2) == 0 {
            continue;
        }
        let over = script_count > MAX_SCRIPTS;
        script_count = script_count.saturating_add(1);
        if over {
            continue;
        }
        let s_delta = n32(t.delta(s));
        if visited_script.has(s_delta) {
            continue;
        }
        visited_script.add(s_delta);
        let mut visit_lang = |l: D<'_>| {
            if filter.is_empty() {
                return;
            }
            let req = if l.is_null() { 0xFFFF } else { l.u16(2) };
            if req == 0xFFFF && l.u16(4) == 0 {
                return;
            }
            let over_l = langsys_count > MAX_LANGSYS;
            langsys_count = langsys_count.saturating_add(1);
            if over_l {
                return;
            }
            let l_delta = n32(t.delta(l));
            if visited_langsys.has(l_delta) {
                return;
            }
            visited_langsys.add(l_delta);
            let n = usize::from(l.u16(4));
            for i in 0..n {
                let f = u32::from(l.u16_at(6, i));
                if filter.has(f) {
                    out.add(f);
                    filter.remove(f);
                    if filter.is_empty() {
                        break;
                    }
                }
            }
        };
        let default = s.off16(0);
        if !default.is_null() {
            visit_lang(default);
        }
        for i in 0..usize::from(s.u16(2)) {
            visit_lang(s.off16(4usize.saturating_add(i.saturating_mul(6)).saturating_add(4)));
        }
    }
    let _ = MAX_FEATURE_INDICES;
    out
}

impl PreparedLayout {
    pub fn build(t: Gsubgpos<'_>) -> Option<Self> {
        if t.d.0.is_empty() {
            return None;
        }
        let lookup_count = t.lookup_count();
        let feature_count = t.feature_count();
        let script_count = t.script_count();
        let feature_tags: Vec<u32> = (0..feature_count).map(|i| t.feature_tag(i)).collect();
        let script_tags: Vec<u32> = (0..script_count).map(|i| t.script_tag(i)).collect();
        let mut feature_has_params = BitSet::new();
        let feature_to_lookups = CsrGraph::from_degree_and_fill(
            feature_count,
            |deg| {
                for fi in 0..feature_count {
                    let f = t.feature(fi);
                    if !super::feature_params(f, feature_tags.get(fi).copied().unwrap_or(0))
                        .is_null()
                    {
                        feature_has_params.add(n32(fi));
                    }
                    if let Some(d) = deg.get_mut(fi) {
                        *d = u32::from(f.u16(2));
                    }
                }
            },
            |cursor, edges| {
                for fi in 0..feature_count {
                    let f = t.feature(fi);
                    let n = usize::from(f.u16(2));
                    for i in 0..n {
                        if let Some(pos) = cursor.get_mut(fi) {
                            if let Some(slot) = edges.get_mut(*pos as usize) {
                                *slot = u32::from(f.u16_at(4, i));
                            }
                            *pos = pos.saturating_add(1);
                        }
                    }
                }
            },
        );
        let has_feature_variations = t.feature_variations_view().is_some();
        let (default_features, default_lookups) = if has_feature_variations {
            (BitSet::new(), BitSet::new())
        } else {
            let feats = collect_default_features(t);
            let mut looks = BitSet::new();
            for f in feats.iter() {
                for &l in feature_to_lookups.neighbors(f) {
                    looks.add(l);
                }
            }
            (feats, looks)
        };

        let mut layout = PreparedLayout {
            lookup_count: n32(lookup_count),
            lookup_triggers: Vec::with_capacity(lookup_count),
            may_have_non_1to1: BitSet::new(),
            has_feature_variations,
            feature_tags,
            script_tags,
            feature_has_params,
            feature_to_lookups,
            default_features,
            default_lookups,
            coverages: alloc::vec![BitSet::new()],
            class_sets: Vec::new(),
            class_non_zero: Vec::new(),
            single_ranges: Vec::new(),
            single_multi_subtables: Vec::new(),
            single_multi_entries: Vec::new(),
            single_multi_pool: Vec::new(),
            ligatures: Vec::new(),
            ligature_components: Vec::new(),
            reverse_clauses: Vec::new(),
            reverse_covs: Vec::new(),
            reverse_pairs: Vec::new(),
            context_subtables: Vec::new(),
            clauses: Vec::new(),
            clause_values: Vec::new(),
            clause_lookups: Vec::new(),
            pair1_subtables: Vec::new(),
            pair1_sets: Vec::new(),
            pair1_seconds: Vec::new(),
            pair_covs: Vec::new(),
            lookup_slices: Vec::with_capacity(lookup_count),
        };
        let mut cache = BuildCache::new();
        for li in 0..lookup_count {
            let lookup = t.lookup(li);
            let mut trigger = BitSet::new();
            let mut slices = LookupSlices {
                single_ranges: n32(layout.single_ranges.len())..n32(layout.single_ranges.len()),
                single_multi: n32(layout.single_multi_subtables.len())
                    ..n32(layout.single_multi_subtables.len()),
                ligatures: n32(layout.ligatures.len())..n32(layout.ligatures.len()),
                reverse: n32(layout.reverse_clauses.len())..n32(layout.reverse_clauses.len()),
                contexts: n32(layout.context_subtables.len())..n32(layout.context_subtables.len()),
                pair1s: n32(layout.pair1_subtables.len())..n32(layout.pair1_subtables.len()),
                pair_covs: n32(layout.pair_covs.len())..n32(layout.pair_covs.len()),
                has_unknown: false,
            };
            for (k, st) in subtables_iter(lookup, t.gsub) {
                if !t.gsub {
                    match k {
                        Kind::SinglePos => {
                            let cov = match st.u16(0) {
                                1 | 2 => Some(Cov(st.off16(2))),
                                3 | 4 => Some(Cov(st.off32(2))),
                                _ => None,
                            };
                            if let Some(cov) = cov {
                                let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                                if let Some(c) = layout.coverages.get(cov_id as usize) {
                                    trigger.union(c);
                                }
                            }
                        }
                        Kind::CursivePos => {
                            let cov = match st.u16(0) {
                                1 => Some(Cov(st.off16(2))),
                                2 => Some(Cov(st.off32(2))),
                                _ => None,
                            };
                            if let Some(cov) = cov {
                                let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                                if let Some(c) = layout.coverages.get(cov_id as usize) {
                                    trigger.union(c);
                                }
                            }
                        }
                        Kind::MarkBasePos | Kind::MarkLigPos | Kind::MarkMarkPos => {
                            let pair = match st.u16(0) {
                                1 => Some((Cov(st.off16(2)), Cov(st.off16(4)))),
                                2 => Some((Cov(st.off32(2)), Cov(st.off32(6)))),
                                _ => None,
                            };
                            if let Some((c1, c2)) = pair {
                                let cov1_id = cache.add_cov(t, c1, &mut layout.coverages);
                                let cov2_id = cache.add_cov(t, c2, &mut layout.coverages);
                                if let Some(c) = layout.coverages.get(cov1_id as usize) {
                                    trigger.union(c);
                                }
                                layout.pair_covs.push(PairCovSubtable {
                                    cov1_id,
                                    other_id: cov2_id,
                                    is_class: false,
                                });
                            }
                        }
                        Kind::PairPos => match st.u16(0) {
                            1 | 3 => {
                                let cov = if st.u16(0) == 3 {
                                    Cov(st.off32(2))
                                } else {
                                    Cov(st.off16(2))
                                };
                                let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                                if let Some(c) = layout.coverages.get(cov_id as usize) {
                                    trigger.union(c);
                                }
                                slices.has_unknown = true;
                            }
                            2 | 4 => {
                                let (c1, cd_d) = if st.u16(0) == 2 {
                                    (Cov(st.off16(2)), st.off16(10))
                                } else {
                                    (Cov(st.off32(2)), st.off32(14))
                                };
                                let cov1_id = cache.add_cov(t, c1, &mut layout.coverages);
                                if let Some(c) = layout.coverages.get(cov1_id as usize) {
                                    trigger.union(c);
                                }
                                let cd_off = cache.ensure_classdef(
                                    t,
                                    Cls(cd_d),
                                    &mut layout.class_sets,
                                    &mut layout.class_non_zero,
                                );
                                let nz_idx = cache.class_non_zero_idx(cd_off);
                                layout.pair_covs.push(PairCovSubtable {
                                    cov1_id,
                                    other_id: nz_idx,
                                    is_class: true,
                                });
                            }
                            _ => {}
                        },
                        Kind::Context => {
                            let cov = match st.u16(0) {
                                1 | 2 => Some(Cov(st.off16(2))),
                                4 | 5 => Some(Cov(st.off32(2))),
                                3 | 6 => {
                                    let count = usize::from(st.u16(2));
                                    let cov_w = coverage_offset_width(st);
                                    let covs =
                                        super::context::UintSliceView::new(st, 6, count, cov_w);
                                    Some(Cov(st.follow(covs.first().unwrap_or(0))))
                                }
                                _ => None,
                            };
                            if let Some(cov) = cov {
                                let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                                if let Some(c) = layout.coverages.get(cov_id as usize) {
                                    trigger.union(c);
                                }
                            }
                            slices.has_unknown = true;
                        }
                        Kind::ChainContext => {
                            let cov = match st.u16(0) {
                                1 | 2 => Some(Cov(st.off16(2))),
                                4 | 5 => Some(Cov(st.off32(2))),
                                3 | 6 => {
                                    let ch = chain3_view(st);
                                    Some(Cov(st.follow(ch.input.first().unwrap_or(0))))
                                }
                                _ => None,
                            };
                            if let Some(cov) = cov {
                                let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                                if let Some(c) = layout.coverages.get(cov_id as usize) {
                                    trigger.union(c);
                                }
                            }
                            slices.has_unknown = true;
                        }
                        _ => slices.has_unknown = true,
                    }
                    continue;
                }
                if matches!(
                    k,
                    Kind::MultipleSubst | Kind::LigatureSubst | Kind::Context | Kind::ChainContext
                ) {
                    layout.may_have_non_1to1.add(n32(li));
                }
                match k {
                    Kind::SingleSubst => {
                        let sub = SingleSubst(st);
                        let cov = sub.coverage();
                        let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                        if let Some(c) = layout.coverages.get(cov_id as usize) {
                            trigger.union(c);
                        }
                        match st.u16(0) {
                            1 | 3 => {
                                layout.single_ranges.push(SingleRange {
                                    cov_id,
                                    delta: sub.operand(0),
                                    mask: sub.mask(),
                                });
                            }
                            2 | 4 => {
                                let n = sub.operand(0) as usize;
                                let e_start = n32(layout.single_multi_entries.len());
                                for (idx, g) in cov.glyphs_iter().take(n).enumerate() {
                                    let p_start = n32(layout.single_multi_pool.len());
                                    layout
                                        .single_multi_pool
                                        .push(sub.operand(idx.saturating_add(1)));
                                    layout
                                        .single_multi_entries
                                        .push((g, p_start..p_start.saturating_add(1)));
                                }
                                let e_end = n32(layout.single_multi_entries.len());
                                layout.single_multi_subtables.push(SingleMultiSubtable {
                                    entry_range: e_start..e_end,
                                });
                            }
                            _ => {}
                        }
                    }
                    Kind::MultipleSubst | Kind::AlternateSubst => {
                        if let Some(sets) = SequenceSets::new(st) {
                            let cov_id = cache.add_cov(t, sets.coverage(), &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov_id as usize) {
                                trigger.union(c);
                            }
                            let e_start = n32(layout.single_multi_entries.len());
                            for (idx, g) in
                                sets.coverage().glyphs_iter().take(sets.count()).enumerate()
                            {
                                if let Some(seq) = sets.sequence(idx) {
                                    let p_start = n32(layout.single_multi_pool.len());
                                    layout.single_multi_pool.extend(seq);
                                    let p_end = n32(layout.single_multi_pool.len());
                                    layout.single_multi_entries.push((g, p_start..p_end));
                                }
                            }
                            let e_end = n32(layout.single_multi_entries.len());
                            layout.single_multi_subtables.push(SingleMultiSubtable {
                                entry_range: e_start..e_end,
                            });
                        }
                    }
                    Kind::LigatureSubst => {
                        if let Some(sets) = SequenceSets::new(st) {
                            let cov_id = cache.add_cov(t, sets.coverage(), &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov_id as usize) {
                                trigger.union(c);
                            }
                            for (idx, g) in
                                sets.coverage().glyphs_iter().take(sets.count()).enumerate()
                            {
                                for lig in ligatures(sets.set(idx), sets.width) {
                                    let lig_glyph = lig.uint(0, sets.width);
                                    let c_start = n32(layout.ligature_components.len());
                                    layout
                                        .ligature_components
                                        .extend(super::data::components(lig, sets.width));
                                    let c_end = n32(layout.ligature_components.len());
                                    layout.ligatures.push(LigatureClause {
                                        first_glyph: g,
                                        ligature_glyph: lig_glyph,
                                        component_range: c_start..c_end,
                                    });
                                }
                            }
                        }
                    }
                    Kind::ReverseChain => {
                        if matches!(st.u16(0), 1 | 2) {
                            let (cov, width, [back, ahead], subst) =
                                super::closure::reverse_parts(st);
                            let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov_id as usize) {
                                trigger.union(c);
                            }
                            let b_start = n32(layout.reverse_covs.len());
                            for bi in 0..usize::from(back.u16(0)) {
                                let at =
                                    2usize.saturating_add(bi.saturating_mul(usize::from(width)));
                                let cid = cache.add_cov(
                                    t,
                                    Cov(st.follow(back.uint(at, width))),
                                    &mut layout.coverages,
                                );
                                layout.reverse_covs.push(cid);
                            }
                            let b_end = n32(layout.reverse_covs.len());
                            let a_start = b_end;
                            for ai in 0..usize::from(ahead.u16(0)) {
                                let at =
                                    2usize.saturating_add(ai.saturating_mul(usize::from(width)));
                                let cid = cache.add_cov(
                                    t,
                                    Cov(st.follow(ahead.uint(at, width))),
                                    &mut layout.coverages,
                                );
                                layout.reverse_covs.push(cid);
                            }
                            let a_end = n32(layout.reverse_covs.len());
                            let n = subst.uint(0, width) as usize;
                            let p_start = n32(layout.reverse_pairs.len());
                            for (si, g) in cov.glyphs_iter().take(n).enumerate() {
                                let out_g = subst.uint(
                                    si.saturating_add(1).saturating_mul(usize::from(width)),
                                    width,
                                );
                                layout.reverse_pairs.push((g, out_g));
                            }
                            let p_end = n32(layout.reverse_pairs.len());
                            layout.reverse_clauses.push(ReverseChainClause {
                                cov_id,
                                backtrack_range: b_start..b_end,
                                lookahead_range: a_start..a_end,
                                pair_range: p_start..p_end,
                            });
                        }
                    }
                    Kind::Context => {
                        compile_context(t, st, &mut cache, &mut layout, &mut trigger);
                    }
                    Kind::ChainContext => {
                        compile_chain_context(t, st, &mut cache, &mut layout, &mut trigger);
                    }
                    Kind::SinglePos => {
                        let cov = match st.u16(0) {
                            1 | 2 => Some(Cov(st.off16(2))),
                            3 | 4 => Some(Cov(st.off32(2))),
                            _ => None,
                        };
                        if let Some(cov) = cov {
                            let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov_id as usize) {
                                trigger.union(c);
                            }
                        }
                    }
                    Kind::CursivePos => {
                        let cov = match st.u16(0) {
                            1 => Some(Cov(st.off16(2))),
                            2 => Some(Cov(st.off32(2))),
                            _ => None,
                        };
                        if let Some(cov) = cov {
                            let cov_id = cache.add_cov(t, cov, &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov_id as usize) {
                                trigger.union(c);
                            }
                        }
                    }
                    Kind::MarkBasePos | Kind::MarkLigPos | Kind::MarkMarkPos => {
                        let pair = match st.u16(0) {
                            1 => Some((Cov(st.off16(2)), Cov(st.off16(4)))),
                            2 => Some((Cov(st.off32(2)), Cov(st.off32(6)))),
                            _ => None,
                        };
                        if let Some((c1, c2)) = pair {
                            let cov1_id = cache.add_cov(t, c1, &mut layout.coverages);
                            let cov2_id = cache.add_cov(t, c2, &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov1_id as usize) {
                                trigger.union(c);
                            }
                            layout.pair_covs.push(PairCovSubtable {
                                cov1_id,
                                other_id: cov2_id,
                                is_class: false,
                            });
                        }
                    }
                    Kind::PairPos => match st.u16(0) {
                        1 | 3 => {
                            let pairs = PairSets::new(st);
                            let cov_id = cache.add_cov(t, pairs.cov, &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov_id as usize) {
                                trigger.union(c);
                            }
                            let set_start = n32(layout.pair1_sets.len());
                            for (idx, g) in pairs.cov.glyphs_iter().take(pairs.count).enumerate() {
                                let sec_start = layout.pair1_seconds.len();
                                for (sg, _) in pairs.records(pairs.set(idx)) {
                                    layout.pair1_seconds.push(sg);
                                }
                                if let Some(slice) = layout.pair1_seconds.get_mut(sec_start..) {
                                    slice.sort_unstable();
                                }
                                let mut unique_len = sec_start;
                                let mut prev: Option<u32> = None;
                                for pos in sec_start..layout.pair1_seconds.len() {
                                    let val = layout.pair1_seconds.get(pos).copied().unwrap_or(0);
                                    if prev != Some(val) {
                                        if let Some(slot) = layout.pair1_seconds.get_mut(unique_len)
                                        {
                                            *slot = val;
                                        }
                                        unique_len = unique_len.saturating_add(1);
                                        prev = Some(val);
                                    }
                                }
                                layout.pair1_seconds.truncate(unique_len);
                                layout.pair1_sets.push((g, n32(sec_start)..n32(unique_len)));
                            }
                            let set_end = n32(layout.pair1_sets.len());
                            layout.pair1_subtables.push(Pair1Subtable {
                                cov_id,
                                set_range: set_start..set_end,
                            });
                        }
                        2 | 4 => {
                            let (c1, cd_d) = if st.u16(0) == 2 {
                                (Cov(st.off16(2)), st.off16(10))
                            } else {
                                (Cov(st.off32(2)), st.off32(14))
                            };
                            let cov1_id = cache.add_cov(t, c1, &mut layout.coverages);
                            if let Some(c) = layout.coverages.get(cov1_id as usize) {
                                trigger.union(c);
                            }
                            let cd_off = cache.ensure_classdef(
                                t,
                                Cls(cd_d),
                                &mut layout.class_sets,
                                &mut layout.class_non_zero,
                            );
                            let nz_idx = cache.class_non_zero_idx(cd_off);
                            layout.pair_covs.push(PairCovSubtable {
                                cov1_id,
                                other_id: nz_idx,
                                is_class: true,
                            });
                        }
                        _ => {}
                    },
                    Kind::Unknown => slices.has_unknown = true,
                }
            }
            slices.single_ranges.end = n32(layout.single_ranges.len());
            slices.single_multi.end = n32(layout.single_multi_subtables.len());
            slices.ligatures.end = n32(layout.ligatures.len());
            slices.reverse.end = n32(layout.reverse_clauses.len());
            slices.contexts.end = n32(layout.context_subtables.len());
            slices.pair1s.end = n32(layout.pair1_subtables.len());
            slices.pair_covs.end = n32(layout.pair_covs.len());
            layout.lookup_triggers.push(trigger);
            layout.lookup_slices.push(slices);
        }
        Some(layout)
    }
}

fn compile_context(
    t: Gsubgpos<'_>,
    st: D<'_>,
    cache: &mut BuildCache,
    layout: &mut PreparedLayout,
    trigger: &mut BitSet,
) {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            let outer_cov_id = cache.add_cov(t, sets.coverage, &mut layout.coverages);
            if let Some(c) = layout.coverages.get(outer_cov_id as usize) {
                trigger.union(c);
            }
            let c_start = n32(layout.clauses.len());
            for (i, g) in sets.coverage.glyphs_iter().take(sets.count).enumerate() {
                let set = sets.set(i);
                for rv in offset_views(set, 0, 2) {
                    let r = rule_view(rv, sets.width);
                    let in_start = n32(layout.clause_values.len());
                    layout.clause_values.extend(r.input.iter());
                    let in_end = n32(layout.clause_values.len());
                    let lk_start = n32(layout.clause_lookups.len());
                    layout.clause_lookups.extend(r.lookups.iter());
                    let lk_end = n32(layout.clause_lookups.len());
                    layout.clauses.push(ContextClause {
                        first_val: g,
                        input_count: r.input_count,
                        backtrack_range: 0..0,
                        input_range: in_start..in_end,
                        lookahead_range: 0..0,
                        lookup_range: lk_start..lk_end,
                    });
                }
            }
            let c_end = n32(layout.clauses.len());
            layout.context_subtables.push(ContextSubtable {
                kind: ContextClauseKind::Glyph,
                outer_cov_id,
                clause_range: c_start..c_end,
            });
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, false);
            let outer_cov_id = cache.add_cov(t, Cov(sets.coverage), &mut layout.coverages);
            if let Some(c) = layout.coverages.get(outer_cov_id as usize) {
                trigger.union(c);
            }
            let cd_off = cache.ensure_classdef(
                t,
                Cls(sets.classes),
                &mut layout.class_sets,
                &mut layout.class_non_zero,
            );
            let c_start = n32(layout.clauses.len());
            for i in 0..sets.count {
                let k = n32(i);
                let first_val = cache.class_token(cd_off, k);
                let set = sets.set(i);
                for rv in offset_views(set, 0, sets.width) {
                    let r = rule_view(rv, 2);
                    let in_start = n32(layout.clause_values.len());
                    for cls in r.input.iter() {
                        layout.clause_values.push(cache.class_token(cd_off, cls));
                    }
                    let in_end = n32(layout.clause_values.len());
                    let lk_start = n32(layout.clause_lookups.len());
                    layout.clause_lookups.extend(r.lookups.iter());
                    let lk_end = n32(layout.clause_lookups.len());
                    layout.clauses.push(ContextClause {
                        first_val,
                        input_count: r.input_count,
                        backtrack_range: 0..0,
                        input_range: in_start..in_end,
                        lookahead_range: 0..0,
                        lookup_range: lk_start..lk_end,
                    });
                }
            }
            let c_end = n32(layout.clauses.len());
            layout.context_subtables.push(ContextSubtable {
                kind: ContextClauseKind::Class,
                outer_cov_id,
                clause_range: c_start..c_end,
            });
        }
        3 | 6 => {
            let count = usize::from(st.u16(2));
            let cov_w = coverage_offset_width(st);
            let covs = super::context::UintSliceView::new(st, 6, count, cov_w);
            let first = Cov(st.follow(covs.first().unwrap_or(0)));
            let outer_cov_id = cache.add_cov(t, first, &mut layout.coverages);
            if let Some(c) = layout.coverages.get(outer_cov_id as usize) {
                trigger.union(c);
            }
            let lookups = super::context::RecordSliceView::new(
                st,
                6usize.saturating_add(count.saturating_mul(usize::from(cov_w))),
                usize::from(st.u16(4)),
            );
            let c_start = n32(layout.clauses.len());
            let in_start = n32(layout.clause_values.len());
            for off in covs.slice_from(1).iter() {
                let cid = cache.add_cov(t, Cov(st.follow(off)), &mut layout.coverages);
                layout.clause_values.push(cid);
            }
            let in_end = n32(layout.clause_values.len());
            let lk_start = n32(layout.clause_lookups.len());
            layout.clause_lookups.extend(lookups.iter());
            let lk_end = n32(layout.clause_lookups.len());
            layout.clauses.push(ContextClause {
                first_val: outer_cov_id,
                input_count: n16(count),
                backtrack_range: 0..0,
                input_range: in_start..in_end,
                lookahead_range: 0..0,
                lookup_range: lk_start..lk_end,
            });
            let c_end = n32(layout.clauses.len());
            layout.context_subtables.push(ContextSubtable {
                kind: ContextClauseKind::Coverage,
                outer_cov_id,
                clause_range: c_start..c_end,
            });
        }
        _ => {}
    }
}

fn compile_chain_context(
    t: Gsubgpos<'_>,
    st: D<'_>,
    cache: &mut BuildCache,
    layout: &mut PreparedLayout,
    trigger: &mut BitSet,
) {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            let outer_cov_id = cache.add_cov(t, sets.coverage, &mut layout.coverages);
            if let Some(c) = layout.coverages.get(outer_cov_id as usize) {
                trigger.union(c);
            }
            let c_start = n32(layout.clauses.len());
            for (i, g) in sets.coverage.glyphs_iter().take(sets.count).enumerate() {
                let set = sets.set(i);
                for rv in offset_views(set, 0, sets.width) {
                    let r = chain_rule_view(rv, sets.width);
                    let bk_start = n32(layout.clause_values.len());
                    layout.clause_values.extend(r.backtrack.iter());
                    let bk_end = n32(layout.clause_values.len());
                    let in_start = bk_end;
                    layout.clause_values.extend(r.input.iter());
                    let in_end = n32(layout.clause_values.len());
                    let lk_a_start = in_end;
                    layout.clause_values.extend(r.lookahead.iter());
                    let lk_a_end = n32(layout.clause_values.len());
                    let rec_start = n32(layout.clause_lookups.len());
                    layout.clause_lookups.extend(r.lookups.iter());
                    let rec_end = n32(layout.clause_lookups.len());
                    layout.clauses.push(ContextClause {
                        first_val: g,
                        input_count: r.input_count,
                        backtrack_range: bk_start..bk_end,
                        input_range: in_start..in_end,
                        lookahead_range: lk_a_start..lk_a_end,
                        lookup_range: rec_start..rec_end,
                    });
                }
            }
            let c_end = n32(layout.clauses.len());
            layout.context_subtables.push(ContextSubtable {
                kind: ContextClauseKind::Glyph,
                outer_cov_id,
                clause_range: c_start..c_end,
            });
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, true);
            let outer_cov_id = cache.add_cov(t, Cov(sets.coverage), &mut layout.coverages);
            if let Some(c) = layout.coverages.get(outer_cov_id as usize) {
                trigger.union(c);
            }
            let cd0 = cache.ensure_classdef(
                t,
                Cls(sets.class(0)),
                &mut layout.class_sets,
                &mut layout.class_non_zero,
            );
            let cd1 = cache.ensure_classdef(
                t,
                Cls(sets.class(1)),
                &mut layout.class_sets,
                &mut layout.class_non_zero,
            );
            let cd2 = cache.ensure_classdef(
                t,
                Cls(sets.class(2)),
                &mut layout.class_sets,
                &mut layout.class_non_zero,
            );
            let c_start = n32(layout.clauses.len());
            for i in 0..sets.count {
                let k = n32(i);
                let first_val = cache.class_token(cd1, k);
                let set = sets.set(i);
                for rv in offset_views(set, 0, sets.width) {
                    let r = chain_rule_view(rv, 2);
                    let bk_start = n32(layout.clause_values.len());
                    for cls in r.backtrack.iter() {
                        layout.clause_values.push(cache.class_token(cd0, cls));
                    }
                    let bk_end = n32(layout.clause_values.len());
                    let in_start = bk_end;
                    for cls in r.input.iter() {
                        layout.clause_values.push(cache.class_token(cd1, cls));
                    }
                    let in_end = n32(layout.clause_values.len());
                    let lk_a_start = in_end;
                    for cls in r.lookahead.iter() {
                        layout.clause_values.push(cache.class_token(cd2, cls));
                    }
                    let lk_a_end = n32(layout.clause_values.len());
                    let rec_start = n32(layout.clause_lookups.len());
                    layout.clause_lookups.extend(r.lookups.iter());
                    let rec_end = n32(layout.clause_lookups.len());
                    layout.clauses.push(ContextClause {
                        first_val,
                        input_count: r.input_count,
                        backtrack_range: bk_start..bk_end,
                        input_range: in_start..in_end,
                        lookahead_range: lk_a_start..lk_a_end,
                        lookup_range: rec_start..rec_end,
                    });
                }
            }
            let c_end = n32(layout.clauses.len());
            layout.context_subtables.push(ContextSubtable {
                kind: ContextClauseKind::Class,
                outer_cov_id,
                clause_range: c_start..c_end,
            });
        }
        3 | 6 => {
            let ch = chain3_view(st);
            let first = Cov(st.follow(ch.input.first().unwrap_or(0)));
            let outer_cov_id = cache.add_cov(t, first, &mut layout.coverages);
            if let Some(c) = layout.coverages.get(outer_cov_id as usize) {
                trigger.union(c);
            }
            let c_start = n32(layout.clauses.len());
            let bk_start = n32(layout.clause_values.len());
            for off in ch.backtrack.iter() {
                let cid = cache.add_cov(t, Cov(st.follow(off)), &mut layout.coverages);
                layout.clause_values.push(cid);
            }
            let bk_end = n32(layout.clause_values.len());
            let in_start = bk_end;
            for off in ch.input.slice_from(1).iter() {
                let cid = cache.add_cov(t, Cov(st.follow(off)), &mut layout.coverages);
                layout.clause_values.push(cid);
            }
            let in_end = n32(layout.clause_values.len());
            let lk_a_start = in_end;
            for off in ch.lookahead.iter() {
                let cid = cache.add_cov(t, Cov(st.follow(off)), &mut layout.coverages);
                layout.clause_values.push(cid);
            }
            let lk_a_end = n32(layout.clause_values.len());
            let rec_start = n32(layout.clause_lookups.len());
            layout.clause_lookups.extend(ch.lookups.iter());
            let rec_end = n32(layout.clause_lookups.len());
            layout.clauses.push(ContextClause {
                first_val: outer_cov_id,
                input_count: n16(ch.input.len()),
                backtrack_range: bk_start..bk_end,
                input_range: in_start..in_end,
                lookahead_range: lk_a_start..lk_a_end,
                lookup_range: rec_start..rec_end,
            });
            let c_end = n32(layout.clauses.len());
            layout.context_subtables.push(ContextSubtable {
                kind: ContextClauseKind::Coverage,
                outer_cov_id,
                clause_range: c_start..c_end,
            });
        }
        _ => {}
    }
}

#[inline]
fn range_slice<'a, T>(v: &'a [T], r: &Range<u32>) -> &'a [T] {
    v.get(r.start as usize..r.end as usize).unwrap_or(&[])
}

#[inline]
fn class_token_intersects(layout: &PreparedLayout, glyphs: &BitSet, tok: u32) -> bool {
    if tok == EMPTY_CLASS_TOKEN {
        return false;
    }
    if tok & CLASS_ZERO_BIT != 0 {
        let idx = (tok & !CLASS_ZERO_BIT) as usize;
        layout
            .class_non_zero
            .get(idx)
            .is_some_and(|nz| glyphs.intersects_complement(nz))
    } else {
        layout
            .class_sets
            .get(tok as usize)
            .is_some_and(|cs| glyphs.intersects(cs))
    }
}

#[inline]
fn class_token_intersect_into(
    layout: &PreparedLayout,
    glyphs: &BitSet,
    tok: u32,
    out: &mut BitSet,
) {
    if tok == EMPTY_CLASS_TOKEN {
        return;
    }
    if tok & CLASS_ZERO_BIT != 0 {
        let idx = (tok & !CLASS_ZERO_BIT) as usize;
        if let Some(nz) = layout.class_non_zero.get(idx) {
            out.copy_from(glyphs);
            out.subtract(nz);
        }
    } else if let Some(cs) = layout.class_sets.get(tok as usize) {
        out.union_intersect(glyphs, cs);
    }
}

#[inline]
fn slice_intersects(
    layout: &PreparedLayout,
    kind: ContextClauseKind,
    glyphs: &BitSet,
    vals: &[u32],
) -> bool {
    match kind {
        ContextClauseKind::Glyph => vals.iter().all(|&g| glyphs.has(g)),
        ContextClauseKind::Class => vals
            .iter()
            .all(|&tok| class_token_intersects(layout, glyphs, tok)),
        ContextClauseKind::Coverage => vals.iter().all(|&cid| {
            layout
                .coverages
                .get(cid as usize)
                .is_some_and(|c| glyphs.intersects(c))
        }),
    }
}

#[inline]
fn clause_all_intersect(
    layout: &PreparedLayout,
    kind: ContextClauseKind,
    glyphs: &BitSet,
    clause: &ContextClause,
) -> bool {
    // Same short-circuit order as `chain_all_intersect_view`: input -> lookahead -> backtrack.
    slice_intersects(
        layout,
        kind,
        glyphs,
        range_slice(&layout.clause_values, &clause.input_range),
    ) && slice_intersects(
        layout,
        kind,
        glyphs,
        range_slice(&layout.clause_values, &clause.lookahead_range),
    ) && slice_intersects(
        layout,
        kind,
        glyphs,
        range_slice(&layout.clause_values, &clause.backtrack_range),
    )
}

struct CompiledClosure<'a> {
    prep: &'a PreparedLayout,
    num_glyphs: u32,
    glyphs: BitSet,
    output: BitSet,
    stack: Vec<BitSet>,
    scratch: ClosureScratch,
    nesting_left: u32,
    lookup_count: u32,
}

impl<'a> CompiledClosure<'a> {
    fn new(prep: &'a PreparedLayout, num_glyphs: u32, glyphs: BitSet) -> Self {
        let mut scratch = ClosureScratch::default();
        scratch.prepare_done(prep.lookup_count as usize);
        Self {
            prep,
            num_glyphs,
            glyphs,
            output: BitSet::new(),
            stack: Vec::new(),
            scratch,
            nesting_left: MAX_NESTING_LEVEL,
            lookup_count: 0,
        }
    }

    #[inline]
    fn parent(&self) -> &BitSet {
        self.stack.last().unwrap_or(&self.glyphs)
    }

    #[inline]
    fn limit_exceeded(&self) -> bool {
        self.lookup_count > MAX_LOOKUP_VISIT_COUNT
    }

    fn should_visit(&mut self, index: u32) -> bool {
        const FULL_GLYPHS_BIT: u64 = 1u64 << 63;
        let over = self.lookup_count > MAX_LOOKUP_VISIT_COUNT;
        self.lookup_count = self.lookup_count.saturating_add(1);
        if over {
            return false;
        }
        let mut pop = self.glyphs.len();
        if pop == u64::from(INVALID) {
            pop = pop.wrapping_sub(1);
        }
        let top_level = self.stack.is_empty();
        let full_marker = pop | FULL_GLYPHS_BIT;
        let parent = self.stack.last().unwrap_or(&self.glyphs);
        let idx = index as usize;
        if let (Some(cnt), Some(covered)) = (
            self.scratch.done_count.get_mut(idx),
            self.scratch.done_set.get_mut(idx),
        ) {
            if *cnt == full_marker {
                return false;
            }
            if top_level {
                *cnt = full_marker;
                return true;
            }
            if *cnt != pop {
                *cnt = pop;
                covered.clear();
            }
            if parent.is_subset(covered) {
                return false;
            }
            covered.union(parent);
            true
        } else {
            let entry = self
                .scratch
                .done_extra
                .entry(index)
                .or_insert_with(|| (u64::MAX, BitSet::new()));
            if entry.0 == full_marker {
                return false;
            }
            if top_level {
                entry.0 = full_marker;
                return true;
            }
            if entry.0 != pop {
                entry.0 = pop;
                entry.1.clear();
            }
            if parent.is_subset(&entry.1) {
                return false;
            }
            entry.1.union(parent);
            true
        }
    }

    fn flush(&mut self) {
        self.output.truncate(self.num_glyphs);
        self.glyphs.union(&self.output);
        self.output.clear();
        while let Some(b) = self.stack.pop() {
            self.scratch.put_bitset(b);
        }
    }

    fn lookup_closure(&mut self, index: u32) {
        if !self.should_visit(index) {
            return;
        }
        self.dispatch(index);
        self.flush();
    }

    fn recurse(&mut self, index: u32, covered: &mut BitSet, seq: u32, end: u32) {
        if self.nesting_left == 0 {
            return;
        }
        self.nesting_left = self.nesting_left.wrapping_sub(1);
        if self.should_visit(index) {
            if self.prep.may_have_non_1to1.has(index) {
                covered.add_range(seq, end);
            }
            self.dispatch(index);
        }
        self.nesting_left = self.nesting_left.wrapping_add(1);
    }

    fn dispatch(&mut self, index: u32) {
        let Some(slices) = self.prep.lookup_slices.get(index as usize) else {
            return;
        };
        let Some(trigger) = self.prep.lookup_triggers.get(index as usize) else {
            return;
        };
        if !trigger.intersects(&self.glyphs) {
            return;
        }
        let parent_empty_for_non_ctx = !trigger.intersects(self.parent());
        if !parent_empty_for_non_ctx {
            for sr in range_slice(&self.prep.single_ranges, &slices.single_ranges) {
                if let Some(cov) = self.prep.coverages.get(sr.cov_id as usize) {
                    let mut inter = self.scratch.take_bitset();
                    inter.union_intersect(self.parent(), cov);
                    if !inter.is_empty() {
                        let min_b = inter.min();
                        let max_b = inter.max();
                        let min_a = min_b.wrapping_add(sr.delta) & sr.mask;
                        let max_a = max_b.wrapping_add(sr.delta) & sr.mask;
                        if inter.len() == u64::from(max_b.wrapping_sub(min_b).wrapping_add(1))
                            && ((min_b <= min_a && min_a <= max_b)
                                || (min_b <= max_a && max_a <= max_b))
                        {
                            self.scratch.put_bitset(inter);
                            continue;
                        }
                        for g in inter.iter() {
                            self.output.add(g.wrapping_add(sr.delta) & sr.mask);
                        }
                    }
                    self.scratch.put_bitset(inter);
                }
            }
            for sm in range_slice(&self.prep.single_multi_subtables, &slices.single_multi) {
                let entries = range_slice(&self.prep.single_multi_entries, &sm.entry_range);
                let parent = self.stack.last().unwrap_or(&self.glyphs);
                if (entries.len() as u64) > parent.len().saturating_mul(4) {
                    for g in parent.iter() {
                        if let Ok(pos) = entries.binary_search_by_key(&g, |e| e.0)
                            && let Some((_, out_r)) = entries.get(pos)
                        {
                            for &out_g in range_slice(&self.prep.single_multi_pool, out_r) {
                                self.output.add(out_g);
                            }
                        }
                    }
                } else {
                    for &(g, ref out_r) in entries {
                        if parent.has(g) {
                            for &out_g in range_slice(&self.prep.single_multi_pool, out_r) {
                                self.output.add(out_g);
                            }
                        }
                    }
                }
            }
            for lig in range_slice(&self.prep.ligatures, &slices.ligatures) {
                if self.parent().has(lig.first_glyph)
                    && range_slice(&self.prep.ligature_components, &lig.component_range)
                        .iter()
                        .all(|&c| self.glyphs.has(c))
                {
                    self.output.add(lig.ligature_glyph);
                }
            }
            for rev in range_slice(&self.prep.reverse_clauses, &slices.reverse) {
                if let Some(cov) = self.prep.coverages.get(rev.cov_id as usize)
                    && cov.intersects(&self.glyphs)
                    && slice_intersects(
                        self.prep,
                        ContextClauseKind::Coverage,
                        &self.glyphs,
                        range_slice(&self.prep.reverse_covs, &rev.backtrack_range),
                    )
                    && slice_intersects(
                        self.prep,
                        ContextClauseKind::Coverage,
                        &self.glyphs,
                        range_slice(&self.prep.reverse_covs, &rev.lookahead_range),
                    )
                {
                    let parent = self.stack.last().unwrap_or(&self.glyphs);
                    for &(in_g, out_g) in range_slice(&self.prep.reverse_pairs, &rev.pair_range) {
                        if parent.has(in_g) {
                            self.output.add(out_g);
                        }
                    }
                }
            }
        }
        for ctx in range_slice(&self.prep.context_subtables, &slices.contexts) {
            if self.limit_exceeded() {
                break;
            }
            match ctx.kind {
                ContextClauseKind::Glyph => {
                    let Some(cov) = self.prep.coverages.get(ctx.outer_cov_id as usize) else {
                        continue;
                    };
                    if !cov.intersects(self.parent()) {
                        continue;
                    }
                    for clause in range_slice(&self.prep.clauses, &ctx.clause_range) {
                        if self.limit_exceeded() {
                            break;
                        }
                        if self.parent().has(clause.first_val)
                            && clause_all_intersect(
                                self.prep,
                                ContextClauseKind::Glyph,
                                &self.glyphs,
                                clause,
                            )
                        {
                            self.recurse_clause(ContextClauseKind::Glyph, clause, None);
                        }
                    }
                }
                ContextClauseKind::Class => {
                    let Some(cov) = self.prep.coverages.get(ctx.outer_cov_id as usize) else {
                        continue;
                    };
                    if !cov.intersects(&self.glyphs) {
                        continue;
                    }
                    let mut cur = self.scratch.take_bitset();
                    cur.union_intersect(self.parent(), cov);
                    if cur.is_empty() {
                        self.scratch.put_bitset(cur);
                        continue;
                    }
                    self.stack.push(cur);
                    let mut cached_first = EMPTY_CLASS_TOKEN;
                    let mut cached_hit = false;
                    for clause in range_slice(&self.prep.clauses, &ctx.clause_range) {
                        if self.limit_exceeded() {
                            break;
                        }
                        if clause.first_val != cached_first {
                            cached_first = clause.first_val;
                            cached_hit =
                                class_token_intersects(self.prep, self.parent(), cached_first);
                        }
                        if cached_hit
                            && clause_all_intersect(
                                self.prep,
                                ContextClauseKind::Class,
                                &self.glyphs,
                                clause,
                            )
                        {
                            self.recurse_clause(ContextClauseKind::Class, clause, None);
                        }
                    }
                    if let Some(popped) = self.stack.pop() {
                        self.scratch.put_bitset(popped);
                    }
                }
                ContextClauseKind::Coverage => {
                    let Some(first_cov) = self.prep.coverages.get(ctx.outer_cov_id as usize) else {
                        continue;
                    };
                    if !first_cov.intersects(&self.glyphs) {
                        continue;
                    }
                    for clause in range_slice(&self.prep.clauses, &ctx.clause_range) {
                        if clause_all_intersect(
                            self.prep,
                            ContextClauseKind::Coverage,
                            &self.glyphs,
                            clause,
                        ) {
                            let mut cur = self.scratch.take_bitset();
                            cur.union_intersect(self.parent(), first_cov);
                            self.stack.push(cur);
                            self.recurse_clause(ContextClauseKind::Coverage, clause, None);
                            if let Some(popped) = self.stack.pop() {
                                self.scratch.put_bitset(popped);
                            }
                        }
                    }
                }
            }
        }
    }

    fn recurse_clause(
        &mut self,
        kind: ContextClauseKind,
        clause: &ContextClause,
        _unused: Option<()>,
    ) {
        let mut covered = self.scratch.take_covered();
        let mut pos = self.scratch.take_pos();
        let input_count = u32::from(clause.input_count);
        let input_vals = range_slice(&self.prep.clause_values, &clause.input_range);
        for &(seq, target_idx) in range_slice(&self.prep.clause_lookups, &clause.lookup_range) {
            let seq = u32::from(seq);
            if seq >= input_count {
                continue;
            }
            let mut has_pos = false;
            if !covered.has(seq) {
                has_pos = true;
                pos.clear();
                if seq == 0 {
                    match kind {
                        ContextClauseKind::Glyph => pos.add(clause.first_val),
                        ContextClauseKind::Class => {
                            let parent = self.stack.last().unwrap_or(&self.glyphs);
                            class_token_intersect_into(
                                self.prep,
                                parent,
                                clause.first_val,
                                &mut pos,
                            );
                        }
                        ContextClauseKind::Coverage => {
                            let parent = self.stack.last().unwrap_or(&self.glyphs);
                            pos.copy_from(parent);
                        }
                    }
                } else {
                    let v = input_vals
                        .get(seq.wrapping_sub(1) as usize)
                        .copied()
                        .unwrap_or(0);
                    match kind {
                        ContextClauseKind::Glyph => pos.add(v),
                        ContextClauseKind::Class => {
                            class_token_intersect_into(self.prep, &self.glyphs, v, &mut pos);
                        }
                        ContextClauseKind::Coverage => {
                            if let Some(cov) = self.prep.coverages.get(v as usize) {
                                pos.union_intersect(&self.glyphs, cov);
                            }
                        }
                    }
                }
            }
            covered.add(seq);
            // `pos` is not read again before it is filled anew.
            let active = if has_pos {
                core::mem::take(&mut pos)
            } else {
                let mut active = self.scratch.take_bitset();
                active.copy_from(&self.glyphs);
                active
            };
            self.stack.push(active);
            let end = if kind == ContextClauseKind::Coverage {
                input_count.wrapping_add(1)
            } else {
                input_count
            };
            self.recurse(u32::from(target_idx), &mut covered, seq, end);
            if let Some(popped) = self.stack.pop() {
                if has_pos {
                    pos = popped;
                } else {
                    self.scratch.put_bitset(popped);
                }
            }
        }
        self.scratch.put_covered(covered);
        self.scratch.put_pos(pos);
    }
}

pub(crate) fn substitute_closure_prepared(
    prep: &PreparedLayout,
    num_glyphs: u32,
    lookups: &BitSet,
    glyphs: BitSet,
) -> BitSet {
    let mut c = CompiledClosure::new(prep, num_glyphs, glyphs);
    let mut iteration = 0u32;
    loop {
        c.lookup_count = 0;
        let before = c.glyphs.len();
        for i in lookups.iter() {
            c.lookup_closure(i);
        }
        let again = iteration <= CLOSURE_MAX_STAGES && before != c.glyphs.len();
        iteration = iteration.wrapping_add(1);
        if !again {
            break;
        }
    }
    c.flush();
    c.glyphs
}

fn pair1_set_intersects(seconds: &[u32], glyphs: &BitSet) -> bool {
    if seconds.is_empty() || glyphs.is_empty() {
        return false;
    }
    if (seconds.len() as u64) > glyphs.len().saturating_mul(4) {
        glyphs.iter().any(|g| seconds.binary_search(&g).is_ok())
    } else {
        seconds.iter().any(|&s| glyphs.has(s))
    }
}

pub(crate) fn lookup_intersects_prepared(
    prep: &PreparedLayout,
    table: Gsubgpos<'_>,
    index: u32,
    glyphs: &BitSet,
) -> bool {
    let Some(trigger) = prep.lookup_triggers.get(index as usize) else {
        return false;
    };
    if !trigger.intersects(glyphs) {
        return false;
    }
    let Some(slices) = prep.lookup_slices.get(index as usize) else {
        return false;
    };
    if slices.has_unknown {
        return super::subtables_iter(table.lookup(index as usize), table.gsub)
            .any(|(k, st)| super::closure::subtable_intersects(k, st, glyphs));
    }
    if !slices.single_ranges.is_empty() || !slices.single_multi.is_empty() {
        // Trigger already verified non-empty intersection with Single/Multi/Alt coverage.
        return true;
    }
    if slices.ligatures.is_empty()
        && slices.reverse.is_empty()
        && slices.contexts.is_empty()
        && slices.pair1s.is_empty()
        && slices.pair_covs.is_empty()
    {
        // SinglePos / CursivePos: trigger coverage intersection is exact.
        return true;
    }
    for lig in range_slice(&prep.ligatures, &slices.ligatures) {
        if glyphs.has(lig.first_glyph)
            && range_slice(&prep.ligature_components, &lig.component_range)
                .iter()
                .all(|&c| glyphs.has(c))
        {
            return true;
        }
    }
    for rev in range_slice(&prep.reverse_clauses, &slices.reverse) {
        if prep
            .coverages
            .get(rev.cov_id as usize)
            .is_some_and(|c| glyphs.intersects(c))
            && slice_intersects(
                prep,
                ContextClauseKind::Coverage,
                glyphs,
                range_slice(&prep.reverse_covs, &rev.backtrack_range),
            )
            && slice_intersects(
                prep,
                ContextClauseKind::Coverage,
                glyphs,
                range_slice(&prep.reverse_covs, &rev.lookahead_range),
            )
        {
            return true;
        }
    }
    for sub in range_slice(&prep.pair1_subtables, &slices.pair1s) {
        if !prep
            .coverages
            .get(sub.cov_id as usize)
            .is_some_and(|c| glyphs.intersects(c))
        {
            continue;
        }
        let sets = range_slice(&prep.pair1_sets, &sub.set_range);
        if (sets.len() as u64) > glyphs.len().saturating_mul(4) {
            for g in glyphs.iter() {
                if let Ok(pos) = sets.binary_search_by_key(&g, |s| s.0)
                    && let Some((_, sec_r)) = sets.get(pos)
                    && pair1_set_intersects(range_slice(&prep.pair1_seconds, sec_r), glyphs)
                {
                    return true;
                }
            }
        } else {
            for &(g, ref sec_r) in sets {
                if glyphs.has(g)
                    && pair1_set_intersects(range_slice(&prep.pair1_seconds, sec_r), glyphs)
                {
                    return true;
                }
            }
        }
    }
    for pc in range_slice(&prep.pair_covs, &slices.pair_covs) {
        let cov1_hit = prep
            .coverages
            .get(pc.cov1_id as usize)
            .is_some_and(|c| glyphs.intersects(c));
        if !cov1_hit {
            continue;
        }
        let other_hit = if pc.is_class {
            prep.class_non_zero
                .get(pc.other_id as usize)
                .is_some_and(|nz| glyphs.intersects(nz))
        } else {
            prep.coverages
                .get(pc.other_id as usize)
                .is_some_and(|c| glyphs.intersects(c))
        };
        if other_hit {
            return true;
        }
    }
    for ctx in range_slice(&prep.context_subtables, &slices.contexts) {
        match ctx.kind {
            ContextClauseKind::Glyph => {
                if !prep
                    .coverages
                    .get(ctx.outer_cov_id as usize)
                    .is_some_and(|c| glyphs.intersects(c))
                {
                    continue;
                }
                if range_slice(&prep.clauses, &ctx.clause_range)
                    .iter()
                    .any(|clause| {
                        glyphs.has(clause.first_val)
                            && clause_all_intersect(prep, ContextClauseKind::Glyph, glyphs, clause)
                    })
                {
                    return true;
                }
            }
            ContextClauseKind::Class => {
                let Some(cov) = prep.coverages.get(ctx.outer_cov_id as usize) else {
                    continue;
                };
                if !cov.intersects(glyphs) {
                    continue;
                }
                let mut retained = BitSet::new();
                retained.union_intersect(glyphs, cov);
                let mut cached_first = EMPTY_CLASS_TOKEN;
                let mut cached_hit = false;
                for clause in range_slice(&prep.clauses, &ctx.clause_range) {
                    if clause.first_val != cached_first {
                        cached_first = clause.first_val;
                        cached_hit = class_token_intersects(prep, &retained, cached_first);
                    }
                    if cached_hit
                        && clause_all_intersect(prep, ContextClauseKind::Class, glyphs, clause)
                    {
                        return true;
                    }
                }
            }
            ContextClauseKind::Coverage => {
                if !prep
                    .coverages
                    .get(ctx.outer_cov_id as usize)
                    .is_some_and(|c| glyphs.intersects(c))
                {
                    continue;
                }
                if range_slice(&prep.clauses, &ctx.clause_range)
                    .iter()
                    .any(|clause| {
                        clause_all_intersect(prep, ContextClauseKind::Coverage, glyphs, clause)
                    })
                {
                    return true;
                }
            }
        }
    }
    false
}

struct CompiledLookupClosure<'a> {
    prep: &'a PreparedLayout,
    table: Gsubgpos<'a>,
    glyphs: &'a BitSet,
    visited: BitSet,
    inactive: BitSet,
    nesting_left: u32,
    lookup_count: u32,
}

impl CompiledLookupClosure<'_> {
    fn limit_exceeded(&self) -> bool {
        self.lookup_count > MAX_LOOKUP_VISIT_COUNT
    }

    fn fallback_context_lookups(&mut self, st: D<'_>) {
        let glyphs = self.glyphs;
        match st.u16(0) {
            1 | 4 => {
                let sets = GlyphRuleSets::new(st);
                let cov = sets.coverage;
                let n = sets.count;
                for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                    if !glyphs.has(g) {
                        continue;
                    }
                    let set = sets.set(i);
                    for rv in offset_views(set, 0, 2) {
                        if self.limit_exceeded() {
                            return;
                        }
                        let r = rule_view(rv, sets.width);
                        if super::context::all_intersect_view(
                            glyphs,
                            r.input,
                            super::context::Vals::Glyph,
                        ) {
                            for (_, idx) in r.lookups.iter() {
                                self.recurse(u32::from(idx));
                            }
                        }
                    }
                }
            }
            2 | 5 => {
                let sets = ClassRuleSets::new(st, false);
                if !Cov(sets.coverage).intersects(glyphs) {
                    return;
                }
                let cd = Cls(sets.classes);
                for i in 0..sets.count {
                    if !cd.intersects_class(glyphs, n32(i)) {
                        continue;
                    }
                    let set = sets.set(i);
                    for rv in offset_views(set, 0, sets.width) {
                        if self.limit_exceeded() {
                            return;
                        }
                        let r = rule_view(rv, 2);
                        if super::context::all_intersect_view(
                            glyphs,
                            r.input,
                            super::context::Vals::Class(cd),
                        ) {
                            for (_, idx) in r.lookups.iter() {
                                self.recurse(u32::from(idx));
                            }
                        }
                    }
                }
            }
            3 | 6 => {
                if !super::context::context_intersects(st, glyphs) {
                    return;
                }
                let count = usize::from(st.u16(2));
                let lookups = super::context::RecordSliceView::new(
                    st,
                    6usize.saturating_add(
                        count.saturating_mul(usize::from(coverage_offset_width(st))),
                    ),
                    usize::from(st.u16(4)),
                );
                for (_, idx) in lookups.iter() {
                    self.recurse(u32::from(idx));
                }
            }
            _ => {}
        }
    }

    fn fallback_chain_lookups(&mut self, st: D<'_>) {
        let glyphs = self.glyphs;
        match st.u16(0) {
            1 | 4 => {
                let sets = GlyphRuleSets::new(st);
                let cov = sets.coverage;
                let n = sets.count;
                for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                    if !glyphs.has(g) {
                        continue;
                    }
                    let set = sets.set(i);
                    for rv in offset_views(set, 0, sets.width) {
                        if self.limit_exceeded() {
                            return;
                        }
                        let r = chain_rule_view(rv, sets.width);
                        if super::context::chain_all_intersect_view(
                            glyphs,
                            r.backtrack,
                            r.input,
                            r.lookahead,
                            [super::context::Vals::Glyph; 3],
                        ) {
                            for (_, idx) in r.lookups.iter() {
                                self.recurse(u32::from(idx));
                            }
                        }
                    }
                }
            }
            2 | 5 => {
                let sets = ClassRuleSets::new(st, true);
                if !Cov(sets.coverage).intersects(glyphs) {
                    return;
                }
                let vals = [
                    super::context::Vals::Class(Cls(sets.class(0))),
                    super::context::Vals::Class(Cls(sets.class(1))),
                    super::context::Vals::Class(Cls(sets.class(2))),
                ];
                let input_cd = Cls(sets.class(1));
                for i in 0..sets.count {
                    if !input_cd.intersects_class(glyphs, n32(i)) {
                        continue;
                    }
                    let set = sets.set(i);
                    for rv in offset_views(set, 0, sets.width) {
                        if self.limit_exceeded() {
                            return;
                        }
                        let r = chain_rule_view(rv, 2);
                        if super::context::chain_all_intersect_view(
                            glyphs,
                            r.backtrack,
                            r.input,
                            r.lookahead,
                            vals,
                        ) {
                            for (_, idx) in r.lookups.iter() {
                                self.recurse(u32::from(idx));
                            }
                        }
                    }
                }
            }
            3 | 6 => {
                if !super::context::chain_intersects(st, glyphs) {
                    return;
                }
                let ch = chain3_view(st);
                for (_, idx) in ch.lookups.iter() {
                    self.recurse(u32::from(idx));
                }
            }
            _ => {}
        }
    }

    fn recurse(&mut self, index: u32) {
        if self.nesting_left == 0 || self.limit_exceeded() || self.visited.has(index) {
            return;
        }
        self.nesting_left = self.nesting_left.wrapping_sub(1);
        self.lookup(index);
        self.nesting_left = self.nesting_left.wrapping_add(1);
    }

    fn lookup(&mut self, index: u32) {
        let over = self.lookup_count > MAX_LOOKUP_VISIT_COUNT;
        self.lookup_count = self.lookup_count.saturating_add(1);
        if over || self.visited.has(index) {
            return;
        }
        self.visited.add(index);
        if !lookup_intersects_prepared(self.prep, self.table, index, self.glyphs) {
            self.inactive.add(index);
            return;
        }
        let Some(slices) = self.prep.lookup_slices.get(index as usize) else {
            return;
        };
        if slices.has_unknown {
            let lookup = self.table.lookup(index as usize);
            for (k, st) in subtables_iter(lookup, self.table.gsub) {
                match k {
                    Kind::Context => self.fallback_context_lookups(st),
                    Kind::ChainContext => self.fallback_chain_lookups(st),
                    _ => {}
                }
            }
            return;
        }
        for ctx in range_slice(&self.prep.context_subtables, &slices.contexts) {
            if self.limit_exceeded() {
                break;
            }
            match ctx.kind {
                ContextClauseKind::Glyph => {
                    if !self
                        .prep
                        .coverages
                        .get(ctx.outer_cov_id as usize)
                        .is_some_and(|c| self.glyphs.intersects(c))
                    {
                        continue;
                    }
                    for clause in range_slice(&self.prep.clauses, &ctx.clause_range) {
                        if self.limit_exceeded() {
                            break;
                        }
                        if self.glyphs.has(clause.first_val)
                            && clause_all_intersect(
                                self.prep,
                                ContextClauseKind::Glyph,
                                self.glyphs,
                                clause,
                            )
                        {
                            for &(_, target) in
                                range_slice(&self.prep.clause_lookups, &clause.lookup_range)
                            {
                                self.recurse(u32::from(target));
                            }
                        }
                    }
                }
                ContextClauseKind::Class => {
                    let Some(cov) = self.prep.coverages.get(ctx.outer_cov_id as usize) else {
                        continue;
                    };
                    if !cov.intersects(self.glyphs) {
                        continue;
                    }
                    let mut cached_first = EMPTY_CLASS_TOKEN;
                    let mut cached_hit = false;
                    for clause in range_slice(&self.prep.clauses, &ctx.clause_range) {
                        if self.limit_exceeded() {
                            break;
                        }
                        if clause.first_val != cached_first {
                            cached_first = clause.first_val;
                            cached_hit =
                                class_token_intersects(self.prep, self.glyphs, cached_first);
                        }
                        if cached_hit
                            && clause_all_intersect(
                                self.prep,
                                ContextClauseKind::Class,
                                self.glyphs,
                                clause,
                            )
                        {
                            for &(_, target) in
                                range_slice(&self.prep.clause_lookups, &clause.lookup_range)
                            {
                                self.recurse(u32::from(target));
                            }
                        }
                    }
                }
                ContextClauseKind::Coverage => {
                    if !self
                        .prep
                        .coverages
                        .get(ctx.outer_cov_id as usize)
                        .is_some_and(|c| self.glyphs.intersects(c))
                    {
                        continue;
                    }
                    for clause in range_slice(&self.prep.clauses, &ctx.clause_range) {
                        if clause_all_intersect(
                            self.prep,
                            ContextClauseKind::Coverage,
                            self.glyphs,
                            clause,
                        ) {
                            for &(_, target) in
                                range_slice(&self.prep.clause_lookups, &clause.lookup_range)
                            {
                                self.recurse(u32::from(target));
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn closure_lookups_prepared(
    prep: &PreparedLayout,
    table: Gsubgpos<'_>,
    glyphs: &BitSet,
    lookups: &mut BitSet,
) {
    let mut c = CompiledLookupClosure {
        prep,
        table,
        glyphs,
        visited: BitSet::new(),
        inactive: BitSet::new(),
        nesting_left: MAX_NESTING_LEVEL,
        lookup_count: 0,
    };
    let roots: Vec<u32> = lookups.iter().collect();
    for i in roots {
        c.lookup(i);
    }
    lookups.union(&c.visited);
    lookups.subtract(&c.inactive);
}
