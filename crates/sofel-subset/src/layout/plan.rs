//! The layout part of the plan (`hb-subset-plan-layout.cc`): the
//! features, scripts and lookups to keep, the GSUB glyph closure, the
//! deduplication of features, the language systems and the name ids of
//! feature parameters.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use sofel_font::read::feature_variations::{Condition, FeatureVariations};

use super::closure::{closure_lookups, substitute_closure};
use super::data::{D, bsearch, n32};
use super::limits::{MAX_FEATURE_INDICES, MAX_LANGSYS, MAX_LANGSYS_FEATURE_COUNT, MAX_SCRIPTS};
use super::prepared::{PreparedLayout, closure_lookups_prepared, substitute_closure_prepared};
use super::{Gsubgpos, LayoutPlan, feature_params};
use crate::bits::BitSet;
use crate::idmap::IdMap;
use crate::plan::FilterSet;
use crate::set::{INVALID, RangeSet};

/// `_filter_tag_list`: the tags in `filter`, without zero and duplicate
/// tags; and whether a tag was left out for not being in `filter`.
fn filter_tags(tags: &[u32], filter: &FilterSet) -> (Vec<u32>, bool) {
    let mut out = Vec::new();
    let mut removed = false;
    let mut seen: Vec<u32> = Vec::new();
    for &t in tags {
        if t == 0 {
            continue;
        }
        if seen.contains(&t) {
            continue;
        }
        if !filter.contains(t) {
            removed = true;
            continue;
        }
        seen.push(t);
        out.push(t);
    }
    (out, removed)
}

/// The required feature index of a LangSys; HarfBuzz's Null LangSys has
/// none (0xFFFF).
fn required(l: D<'_>) -> u16 {
    if l.is_null() { 0xFFFF } else { l.u16(2) }
}

/// `hb_collect_features_context_t` and `hb_ot_layout_collect_features`.
struct Collect<'a> {
    t: Gsubgpos<'a>,
    filter: Option<BitSet>,
    out: BitSet,
    visited_script: BitSet,
    visited_langsys: BitSet,
    script_count: u32,
    langsys_count: u32,
    feature_index_count: u32,
}

impl<'a> Collect<'a> {
    fn visited_script(&mut self, s: D<'a>) -> bool {
        if s.u16(0) == 0 && s.u16(2) == 0 {
            return true;
        }
        let over = self.script_count > MAX_SCRIPTS;
        self.script_count = self.script_count.saturating_add(1);
        if over {
            return true;
        }
        let delta = n32(self.t.delta(s));
        if self.visited_script.has(delta) {
            return true;
        }
        self.visited_script.add(delta);
        false
    }

    fn visited_langsys(&mut self, l: D<'a>) -> bool {
        if required(l) == 0xFFFF && l.u16(4) == 0 {
            return true;
        }
        let over = self.langsys_count > MAX_LANGSYS;
        self.langsys_count = self.langsys_count.saturating_add(1);
        if over {
            return true;
        }
        let delta = n32(self.t.delta(l));
        if self.visited_langsys.has(delta) {
            return true;
        }
        self.visited_langsys.add(delta);
        false
    }

    fn visited_feature_indices(&mut self, n: u32) -> bool {
        self.feature_index_count = self.feature_index_count.saturating_add(n);
        self.feature_index_count > MAX_FEATURE_INDICES
    }

    fn langsys(&mut self, l: D<'a>) {
        if self.visited_langsys(l) {
            return;
        }
        let n = usize::from(l.u16(4));
        match &mut self.filter {
            None => {
                let req = required(l);
                if req != 0xFFFF && !self.visited_feature_indices(1) {
                    self.out.add(u32::from(req));
                }
                if !self.visited_feature_indices(n32(n)) {
                    (0..n).for_each(|i| self.out.add(u32::from(l.u16_at(6, i))));
                }
            }
            Some(filter) => {
                if filter.is_empty() {
                    return;
                }
                for i in 0..n {
                    let f = u32::from(l.u16_at(6, i));
                    if !filter.has(f) {
                        continue;
                    }
                    self.out.add(f);
                    filter.remove(f);
                }
            }
        }
    }

    fn script(&mut self, s: D<'a>) {
        if self.visited_script(s) {
            return;
        }
        let default = s.off16(0);
        if !default.is_null() {
            self.langsys(default);
        }
        for i in 0..usize::from(s.u16(2)) {
            self.langsys(s.off16(4usize.saturating_add(i.saturating_mul(6)).saturating_add(4)));
        }
    }
}

/// `find_script_index`.
fn find_script(t: Gsubgpos<'_>, tag: u32) -> Option<usize> {
    bsearch(t.script_count(), |i| tag.cmp(&t.script_tag(i)))
}

/// The lookup indices of feature `f`.
fn feature_lookups(f: D<'_>) -> impl Iterator<Item = u32> + '_ {
    (0..usize::from(f.u16(2))).map(move |i| u32::from(f.u16_at(4, i)))
}

fn collect_condition_var_indices(
    condition: Condition<'_>,
    selected: &mut alloc::collections::BTreeSet<u32>,
    depth: u8,
) {
    if depth == 0 {
        return;
    }
    if let Some((_, index)) = condition.value()
        && index != u32::MAX
    {
        selected.insert(index);
    }
    if let Some(len) = condition.children_len() {
        for i in 0..len {
            if let Ok(Some(child)) = condition.child(i) {
                collect_condition_var_indices(child, selected, depth.saturating_sub(1));
            }
        }
    }
}

fn collect_condition_values(condition: Condition<'_>, values: &mut Vec<(u32, i16)>, depth: u8) {
    if depth == 0 {
        return;
    }
    if let Some((default, index)) = condition.value()
        && index != u32::MAX
    {
        values.push((index, default));
    }
    if let Some(len) = condition.children_len() {
        for i in 0..len {
            if let Ok(Some(child)) = condition.child(i) {
                collect_condition_values(child, values, depth.saturating_sub(1));
            }
        }
    }
}

pub(crate) fn feature_variation_condition_values(
    t: Gsubgpos<'_>,
    kept_features: &IdMap,
) -> Vec<(u32, i16)> {
    let mut values = Vec::new();
    let Some(fv) = t.feature_variations_view() else {
        return values;
    };
    // FeatureVariations::collect_variation_indices: every condition set,
    // then the lookup records.
    for i in 0..fv.len() {
        if let Some(set) = fv.record(i).and_then(|r| r.conditions().ok().flatten()) {
            for j in 0..set.len() {
                if let Ok(Some(condition)) = set.condition(j) {
                    collect_condition_values(condition, &mut values, 64);
                }
            }
        }
    }
    for i in 0..fv.lookup_record_count() {
        let Some(record) = fv.lookup_record(i) else {
            continue;
        };
        if !kept_features.contains_key(&u32::from(record.feature_index())) {
            continue;
        }
        let Ok(Some(table)) = record.feature_lookups() else {
            continue;
        };
        for j in 0..table.len() {
            if let Some(condition) = table.record(j).and_then(|r| r.condition().ok().flatten()) {
                collect_condition_values(condition, &mut values, 64);
            }
        }
    }
    values.sort_unstable();
    values.dedup();
    values
}

pub(crate) fn feature_variation_var_indices(
    t: Gsubgpos<'_>,
    kept_features: &IdMap,
) -> alloc::collections::BTreeSet<u32> {
    let mut selected = alloc::collections::BTreeSet::new();
    let Some(fv) = t.feature_variations_view() else {
        return selected;
    };
    for i in 0..fv.len() {
        if let Some(set) = fv.record(i).and_then(|r| r.conditions().ok().flatten()) {
            for j in 0..set.len() {
                if let Ok(Some(condition)) = set.condition(j) {
                    collect_condition_var_indices(condition, &mut selected, 64);
                }
            }
        }
    }
    for i in 0..fv.lookup_record_count() {
        let Some(record) = fv.lookup_record(i) else {
            continue;
        };
        if !kept_features.contains_key(&u32::from(record.feature_index())) {
            continue;
        }
        let Ok(Some(table)) = record.feature_lookups() else {
            continue;
        };
        for j in 0..table.len() {
            if let Some(condition) = table.record(j).and_then(|r| r.condition().ok().flatten()) {
                collect_condition_var_indices(condition, &mut selected, 64);
            }
        }
    }
    selected
}

/// The substitution records of FeatureVariations version 1.x:
/// `(feature index, substitute feature)`, per record.
fn substitutions(fv: Option<FeatureVariations<'_>>) -> Vec<Vec<(u32, D<'_>)>> {
    let Some(fv) = fv else {
        return Vec::new();
    };
    (0..fv.len())
        .map(|i| {
            let subs = fv.record(i).and_then(|r| r.substitutions().ok().flatten());
            let Some(subs) = subs else {
                return Vec::new();
            };
            (0..subs.len())
                .filter_map(|j| {
                    let record = subs.record(j)?;
                    Some((
                        u32::from(record.feature_index()),
                        D(record.feature().ok().flatten().unwrap_or(&[])),
                    ))
                })
                .collect()
        })
        .collect()
}

/// `Condition::evaluate` at `coords`, with `deltas` the GDEF deltas of
/// the condition values there (`ItemVarStoreInstancer::get_condition_delta`).
/// A null condition is HarfBuzz's Null condition, format 0, which is
/// true; an unknown format is false.
fn evaluate(
    condition: Option<Condition<'_>>,
    coords: &[i32],
    deltas: &BTreeMap<u32, f64>,
    depth: u32,
) -> bool {
    let Some(condition) = condition else {
        return true;
    };
    let Some(depth) = depth.checked_sub(1) else {
        return false;
    };
    let child = |i: u8| condition.child(i).ok().flatten();
    let count = condition.children_len().unwrap_or(0);
    match condition.format() {
        0 => true,
        1 => condition.axis_range().is_some_and(|(axis, min, max)| {
            let coord = coords.get(usize::from(axis)).copied().unwrap_or(0);
            i32::from(min) <= coord && coord <= i32::from(max)
        }),
        2 => condition.value().is_some_and(|(default, index)| {
            f64::from(default) + deltas.get(&index).copied().unwrap_or(0.0) > 0.0
        }),
        3 => (0..count).all(|i| evaluate(child(i), coords, deltas, depth)),
        4 => (0..count).any(|i| evaluate(child(i), coords, deltas, depth)),
        5 => !evaluate(child(0), coords, deltas, depth),
        _ => false,
    }
}

/// `Cond_with_Var_flag_t`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Keep {
    /// `KEEP_COND_WITH_VAR`: the condition still varies.
    Condition,
    /// `KEEP_RECORD_WITH_VAR`: the condition holds over the whole range.
    Record,
    /// `DROP_COND_WITH_VAR`: the condition holds at a pinned location.
    DropCondition,
    /// `DROP_RECORD_WITH_VAR`: the condition cannot hold.
    DropRecord,
}

/// What `keep_with_variations` reads
/// (`hb_collect_feature_substitutes_with_var_context_t`).
pub(crate) struct VarContext<'a> {
    pub axes: &'a crate::instance::Normalized,
    /// `normalized_coords`.
    pub coords: &'a [i32],
    /// The GDEF deltas of the condition values at `coords`.
    pub deltas: &'a BTreeMap<u32, f64>,
    /// `ItemVariationStore::has_delta_set` of GDEF's store.
    pub has_delta_set: &'a dyn Fn(u32) -> bool,
}

/// `ConditionAxisRange::keep_with_variations`; `map` collects the
/// ranges that still vary, by axis, for deduplicating condition sets.
fn keep_axis_range(
    c: &VarContext<'_>,
    condition: Condition<'_>,
    apply: &mut bool,
    map: &mut BTreeMap<u16, u32>,
) -> Keep {
    let Some((axis, min, max)) = condition.axis_range() else {
        return Keep::DropRecord;
    };
    let Some(tag) = c.axes.axis_tags.get(usize::from(axis)) else {
        return Keep::DropRecord;
    };
    let (range, by_user) = c
        .axes
        .axes_location
        .get(tag)
        .map_or(((-1.0, 0.0, 1.0), false), |r| {
            ((r.min, r.default, r.max), true)
        });
    let (axis_min, axis_default, axis_max) = range;
    let (filter_min, filter_max) = (f32::from(min) / 16384.0, f32::from(max) / 16384.0);
    if axis_default < filter_min || axis_default > filter_max {
        *apply = false;
    }
    if axis_min > filter_max || axis_max < filter_min || filter_min > filter_max {
        return Keep::DropRecord;
    }
    if by_user && axis_min == axis_max {
        return Keep::DropCondition;
    }
    if filter_max != axis_max || filter_min != axis_min {
        let value =
            (u32::from(max.cast_unsigned()) << 16).wrapping_add(u32::from(min.cast_unsigned()));
        map.insert(axis, value);
        return Keep::Condition;
    }
    Keep::Record
}

/// `Condition::keep_with_variations`.
fn keep(
    c: &VarContext<'_>,
    condition: Option<Condition<'_>>,
    apply: &mut bool,
    map: &mut BTreeMap<u16, u32>,
    depth: u32,
) -> Keep {
    let Some(depth) = depth.checked_sub(1) else {
        *apply = false;
        return Keep::DropRecord;
    };
    let Some(condition) = condition else {
        return Keep::Record;
    };
    match condition.format() {
        0 => return Keep::Record,
        1 => return keep_axis_range(c, condition, apply, map),
        2..=5 => {}
        _ => {
            *apply = false;
            return Keep::DropRecord;
        }
    }
    let applies = evaluate(
        Some(condition),
        c.coords,
        c.deltas,
        crate::limits::MAX_NESTING_LEVEL,
    );
    *apply &= applies;
    if c.axes.all_axes_pinned {
        return if applies {
            Keep::DropCondition
        } else {
            Keep::DropRecord
        };
    }
    if let Some((_, index)) = condition.value() {
        return if index == u32::MAX || !(c.has_delta_set)(index) {
            if applies {
                Keep::Record
            } else {
                Keep::DropRecord
            }
        } else {
            Keep::Condition
        };
    }
    let mut classify = |i: u8| {
        let mut child_apply = true;
        keep(
            c,
            condition.child(i).ok().flatten(),
            &mut child_apply,
            map,
            depth,
        )
    };
    if condition.format() == 5 {
        return match classify(0) {
            Keep::DropRecord => Keep::Record,
            Keep::Condition => Keep::Condition,
            _ => Keep::DropRecord,
        };
    }
    let and = condition.format() == 3;
    let mut variable = false;
    for i in 0..condition.children_len().unwrap_or(0) {
        let result = classify(i);
        if and && result == Keep::DropRecord {
            return Keep::DropRecord;
        }
        if !and && matches!(result, Keep::DropCondition | Keep::Record) {
            return Keep::Record;
        }
        variable |= result == Keep::Condition;
    }
    if variable {
        Keep::Condition
    } else if and {
        Keep::Record
    } else {
        Keep::DropRecord
    }
}

/// What `collect_feature_substitutes_with_variations` finds in the
/// FeatureVariations records for an axis location.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct VariationRecords {
    /// The first record that applies at the new default location: its
    /// substitutes replace the features.
    pub applied: Option<u32>,
    /// `feature_record_cond_idx_map`: the records kept, in first-match
    /// order, with the indices of their conditions that still vary. A
    /// record without such conditions matches everywhere and ends the
    /// list.
    pub retained: BTreeMap<u32, Vec<u16>>,
}

/// `FeatureVariations::collect_feature_substitutes_with_variations`
/// with `ConditionSet::keep_with_variations` (HarfBuzz 15.1.0
/// `hb-ot-layout-common.hh`): each condition is classified as varying,
/// holding over the whole range, holding at a pinned location, or
/// never holding; a condition set of ranges only (formats 0 and 1) that
/// equals an earlier one is not kept again. `None` when the records
/// cannot be read.
pub(crate) fn variation_records(
    fv: FeatureVariations<'_>,
    c: &VarContext<'_>,
) -> Option<VariationRecords> {
    let mut out = VariationRecords::default();
    let mut seen: Vec<BTreeMap<u16, u32>> = Vec::new();
    for i in 0..fv.len() {
        let set = fv.record(i)?.conditions().ok()?;
        let mut apply = true;
        let mut map = BTreeMap::new();
        let mut kept = Vec::new();
        let mut deduplicate = true;
        let mut dropped = false;
        let mut should_keep = false;
        for j in 0..set.map_or(0, |set| set.len()) {
            let condition = set.and_then(|set| set.condition(j).ok().flatten());
            deduplicate &= condition.map_or(0, |c| c.format()) <= 1;
            match keep(
                c,
                condition,
                &mut apply,
                &mut map,
                crate::limits::MAX_NESTING_LEVEL,
            ) {
                Keep::DropRecord => {
                    dropped = true;
                    break;
                }
                Keep::Condition => {
                    kept.push(j);
                    should_keep = true;
                }
                Keep::Record => should_keep = true,
                Keep::DropCondition => {}
            }
        }
        if dropped {
            continue;
        }
        if apply && out.applied.is_none() {
            out.applied = Some(i);
        }
        let universal = kept.is_empty();
        if (should_keep || !c.axes.all_axes_pinned) && !(deduplicate && seen.contains(&map)) {
            if deduplicate {
                seen.push(map);
            }
            out.retained.insert(i, kept);
        }
        if universal {
            break;
        }
    }
    Some(out)
}

/// The substitutes of `features` from `record`: feature index to the
/// offset of the substitute.
fn substitutes_of(t: Gsubgpos<'_>, features: &BitSet, record: Option<u32>) -> BTreeMap<u32, usize> {
    let mut out = BTreeMap::new();
    let subs = record
        .and_then(|i| t.feature_variations_view()?.record(i))
        .and_then(|r| r.substitutions().ok().flatten());
    if let Some(subs) = subs {
        for j in 0..subs.len() {
            let Some(record) = subs.record(j) else {
                continue;
            };
            let fi = u32::from(record.feature_index());
            if features.has(fi) {
                out.insert(
                    fi,
                    t.delta(D(record.feature().ok().flatten().unwrap_or(&[]))),
                );
            }
        }
    }
    out
}

pub(crate) struct LayoutLocation<'a> {
    pub coords: &'a [i32],
    pub fixed: bool,
    pub all_axes_pinned: bool,
    /// The FeatureVariations record whose substitutes apply, when an
    /// axis is set ([`VariationRecords::applied`]).
    pub applied: Option<u32>,
    pub retained_conditions: Option<BTreeMap<u32, Vec<u16>>>,
    pub condition_deltas: &'a BTreeMap<u32, f64>,
}

/// `_closure_glyphs_lookups_features`: what to keep of GSUB or GPOS;
/// for GSUB also grows `glyphs` by the substitution closure. With every
/// axis pinned, FeatureVariations is evaluated there and
/// its substitutes replace the features.
#[allow(clippy::too_many_arguments)]
pub(crate) fn closure_glyphs_lookups_features_prepared(
    t: Gsubgpos<'_>,
    num_glyphs: u32,
    no_layout_closure: bool,
    layout_features: &FilterSet,
    layout_scripts: &RangeSet,
    glyphs: &mut BitSet,
    location: LayoutLocation<'_>,
    prepared: Option<&PreparedLayout>,
) -> LayoutPlan {
    let can_fast_collect = prepared.is_some_and(|pl| !pl.has_feature_variations)
        && location.applied.is_none()
        && location.retained_conditions.is_none()
        && !location.fixed;
    let (mut feature_indices, mut lookup_indices) = if let Some(pl) = prepared
        && can_fast_collect
        && layout_features.is_default_layout_features()
        && layout_scripts == &RangeSet::all()
    {
        (pl.default_features.clone(), pl.default_lookups.clone())
    } else {
        // _collect_layout_indices
        let feature_tags_storage;
        let feature_tags: &[u32] = if let Some(pl) = prepared {
            &pl.feature_tags
        } else {
            feature_tags_storage = (0..t.feature_count())
                .map(|i| t.feature_tag(i))
                .collect::<Vec<u32>>();
            &feature_tags_storage
        };
        let (features, removed_features) = filter_tags(feature_tags, layout_features);
        let script_tags_storage;
        let script_tags: &[u32] = if let Some(pl) = prepared {
            &pl.script_tags
        } else {
            script_tags_storage = (0..t.script_count())
                .map(|i| t.script_tag(i))
                .collect::<Vec<u32>>();
            &script_tags_storage
        };
        let (scripts, removed_scripts) =
            filter_tags(script_tags, &FilterSet::Custom(layout_scripts.clone()));

        let filter = removed_features.then(|| {
            let set: Vec<u32> = features.clone();
            BitSet::from_values(
                (0..t.feature_count())
                    .filter(|&i| set.contains(&t.feature_tag(i)))
                    .map(n32),
            )
        });
        let mut c = Collect {
            t,
            filter,
            out: BitSet::new(),
            visited_script: BitSet::new(),
            visited_langsys: BitSet::new(),
            script_count: 0,
            langsys_count: 0,
            feature_index_count: 0,
        };
        if removed_scripts {
            for &tag in &scripts {
                if let Some(i) = find_script(t, tag) {
                    c.script(t.script(i));
                }
            }
        } else {
            for i in 0..t.script_count() {
                c.script(t.script(i));
            }
        }
        (c.out, BitSet::new())
    };
    let fast_lookups_ready = prepared.is_some_and(|pl| !pl.has_feature_variations)
        && can_fast_collect
        && layout_features.is_default_layout_features()
        && layout_scripts == &RangeSet::all();
    let substitutes = substitutes_of(t, &feature_indices, location.applied);
    // The feature, or its substitute.
    let feature = |i: u32| {
        substitutes
            .get(&i)
            .map_or_else(|| t.feature(i as usize), |&off| t.d.at(off))
    };
    let mut lookup_variations = BTreeMap::new();
    if location.fixed
        && let Some(fv) = t.feature_variations_view()
    {
        for i in 0..fv.lookup_record_count() {
            let Some(record) = fv.lookup_record(i) else {
                continue;
            };
            let fi = u32::from(record.feature_index());
            if !feature_indices.has(fi) {
                continue;
            }
            let Ok(Some(table)) = record.feature_lookups() else {
                continue;
            };
            let mut active = if table.flags() & 1 != 0 {
                feature_lookups(feature(fi)).collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            for j in 0..table.len() {
                let Some(entry) = table.record(j) else {
                    continue;
                };
                let applies = entry.condition().ok().flatten().is_none_or(|condition| {
                    super::feature_variations11::evaluate_condition(
                        condition,
                        location.coords,
                        location.condition_deltas,
                        64,
                    ) == Some(true)
                });
                if !applies {
                    continue;
                }
                if let Some(indices) = entry.lookup_indices().ok().flatten() {
                    active.extend((0..indices.len()).filter_map(|k| indices.get(k).map(u32::from)));
                }
            }
            active.sort_unstable();
            active.dedup();
            lookup_variations.insert(fi, active);
        }
    }
    if !fast_lookups_ready {
        for f in feature_indices.iter() {
            if !location.fixed
                && substitutes.contains_key(&f)
                && location
                    .retained_conditions
                    .as_ref()
                    .is_some_and(|records| records.values().all(|v| !v.is_empty()))
            {
                feature_lookups(t.feature(f as usize)).for_each(|l| lookup_indices.add(l));
            }
            if let Some(active) = lookup_variations.get(&f) {
                for &lookup in active {
                    lookup_indices.add(lookup);
                }
            } else if let Some(pl) = prepared
                && !substitutes.contains_key(&f)
            {
                for &l in pl.feature_to_lookups.neighbors(f) {
                    lookup_indices.add(l);
                }
            } else {
                feature_lookups(feature(f)).for_each(|l| lookup_indices.add(l));
            }
        }
    }
    // Pinning drops FeatureVariations: its lookups are not collected.
    let variations = t.feature_variations_view();
    let mut variable = BitSet::new();
    let source_substitutions = if location.all_axes_pinned {
        Vec::new()
    } else {
        substitutions(variations)
    };
    for &(fi, _) in source_substitutions.iter().flatten() {
        variable.add(fi);
    }
    let subs = if location.fixed {
        Vec::new()
    } else {
        source_substitutions
            .into_iter()
            .enumerate()
            .filter_map(|(i, subs)| {
                location
                    .retained_conditions
                    .as_ref()
                    .is_none_or(|m| m.contains_key(&n32(i)))
                    .then_some(subs)
            })
            .collect()
    };
    for record in &subs {
        for &(fi, f) in record {
            if feature_indices.has(fi) {
                feature_lookups(f).for_each(|l| lookup_indices.add(l));
            }
        }
    }

    if !location.fixed
        && let Some(fv) = t.feature_variations_view()
    {
        for i in 0..fv.lookup_record_count() {
            let Some(record) = fv.lookup_record(i) else {
                continue;
            };
            if !feature_indices.has(u32::from(record.feature_index())) {
                continue;
            }
            let Ok(Some(table)) = record.feature_lookups() else {
                continue;
            };
            for j in 0..table.len() {
                let Some(indices) = table
                    .record(j)
                    .and_then(|r| r.lookup_indices().ok().flatten())
                else {
                    continue;
                };
                for k in 0..indices.len() {
                    if let Some(index) = indices.get(k) {
                        lookup_indices.add(u32::from(index));
                    }
                }
            }
        }
    }

    if t.gsub && !no_layout_closure {
        if let Some(pl) = prepared {
            *glyphs = substitute_closure_prepared(
                pl,
                num_glyphs,
                &lookup_indices,
                core::mem::take(glyphs),
            );
        } else {
            *glyphs = substitute_closure(t, num_glyphs, &lookup_indices, core::mem::take(glyphs));
        }
    }
    if let Some(pl) = prepared {
        closure_lookups_prepared(pl, t, glyphs, &mut lookup_indices);
    } else {
        closure_lookups(t, glyphs, &mut lookup_indices);
    }
    let lookups: IdMap = lookup_indices.iter().zip(0u32..).collect();

    // prune_features
    let mut alternate = BitSet::new();
    for record in &subs {
        for &(fi, f) in record {
            if feature_lookups(f).any(|l| lookups.contains_key(&l)) {
                alternate.add(fi);
            }
        }
    }
    if let Some(fv) = variations {
        for i in 0..fv.lookup_record_count() {
            let Some(record) = fv.lookup_record(i) else {
                continue;
            };
            let feature = u32::from(record.feature_index());
            variable.add(feature);
            let Ok(Some(table)) = record.feature_lookups() else {
                continue;
            };
            let intersects = (0..table.len())
                .filter_map(|i| table.record(i)?.lookup_indices().ok().flatten())
                .any(|indices| {
                    (0..indices.len()).any(|i| {
                        indices
                            .get(i)
                            .is_some_and(|index| lookups.contains_key(&u32::from(index)))
                    })
                });
            if intersects {
                alternate.add(feature);
            }
        }
    }
    let feature_tag_of = |i: u32| -> u32 {
        prepared
            .and_then(|pl| pl.feature_tags.get(i as usize).copied())
            .unwrap_or_else(|| t.feature_tag(i as usize))
    };
    let feature_has_kept_lookup = |i: u32| -> bool {
        if let Some(pl) = prepared
            && !substitutes.contains_key(&i)
        {
            pl.feature_to_lookups
                .neighbors(i)
                .iter()
                .any(|l| lookups.contains_key(l))
        } else {
            feature_lookups(feature(i)).any(|l| lookups.contains_key(&l))
        }
    };
    let feature_has_non_null_params = |i: u32, tag: u32| -> bool {
        if let Some(pl) = prepared
            && !substitutes.contains_key(&i)
        {
            pl.feature_has_params.has(i)
        } else {
            !feature_params(feature(i), tag).is_null()
        }
    };
    feature_indices.retain(|i| {
        let tag = feature_tag_of(i);
        if tag == u32::from_be_bytes(*b"pref") {
            return true;
        }
        if tag == u32::from_be_bytes(*b"size") && feature_has_non_null_params(i, tag) {
            return true;
        }
        feature_has_kept_lookup(i) || alternate.has(i)
    });

    // _GSUBGPOS_find_duplicate_features
    let mut duplicates: IdMap = IdMap::new();
    if !feature_indices.is_empty() {
        let mut unique: BTreeMap<u32, BitSet> = BTreeMap::new();
        for i in feature_indices.iter() {
            let tag = feature_tag_of(i);
            if tag == INVALID {
                continue;
            }
            let Some(same) = unique.get_mut(&tag) else {
                unique.insert(tag, BitSet::from_values([i]));
                duplicates.insert(i, i);
                continue;
            };
            let mut found = None;
            let i_has_params = feature_has_non_null_params(i, tag);
            for other in same.iter() {
                if variable.has(i) || variable.has(other) {
                    continue;
                }
                if i_has_params != feature_has_non_null_params(other, tag) {
                    continue;
                }
                if i_has_params && !equal_params(feature(i), feature(other), tag) {
                    continue;
                }
                let lookups_eq = if let Some(pl) = prepared {
                    match (
                        !substitutes.contains_key(&i),
                        !substitutes.contains_key(&other),
                    ) {
                        (true, true) => {
                            let a = pl
                                .feature_to_lookups
                                .neighbors(i)
                                .iter()
                                .copied()
                                .filter(|l| lookups.contains_key(l));
                            let b = pl
                                .feature_to_lookups
                                .neighbors(other)
                                .iter()
                                .copied()
                                .filter(|l| lookups.contains_key(l));
                            a.eq(b)
                        }
                        (true, false) => {
                            let a = pl
                                .feature_to_lookups
                                .neighbors(i)
                                .iter()
                                .copied()
                                .filter(|l| lookups.contains_key(l));
                            let b =
                                feature_lookups(feature(other)).filter(|l| lookups.contains_key(l));
                            a.eq(b)
                        }
                        (false, true) => {
                            let a = feature_lookups(feature(i)).filter(|l| lookups.contains_key(l));
                            let b = pl
                                .feature_to_lookups
                                .neighbors(other)
                                .iter()
                                .copied()
                                .filter(|l| lookups.contains_key(l));
                            a.eq(b)
                        }
                        (false, false) => {
                            let a = feature_lookups(feature(i)).filter(|l| lookups.contains_key(l));
                            let b =
                                feature_lookups(feature(other)).filter(|l| lookups.contains_key(l));
                            a.eq(b)
                        }
                    }
                } else {
                    let a = feature_lookups(feature(i)).filter(|l| lookups.contains_key(l));
                    let b = feature_lookups(feature(other)).filter(|l| lookups.contains_key(l));
                    a.eq(b)
                };
                if lookups_eq {
                    found = Some(other);
                    break;
                }
            }
            match found {
                Some(o) => {
                    duplicates.insert(i, o);
                }
                None => {
                    same.add(i);
                    duplicates.insert(i, i);
                }
            }
        }
    }

    // prune_langsys
    let (langsys, kept) = prune_langsys(t, &duplicates, layout_scripts);

    // remap_feature_indices
    let mut features_map = IdMap::new();
    let mut with_dups = IdMap::new();
    let mut next = 0u32;
    for f in kept.iter() {
        let target = duplicates.get(&f).copied().unwrap_or(INVALID);
        match features_map.get(&target) {
            Some(&new) => {
                with_dups.insert(f, new);
            }
            None => {
                features_map.insert(f, next);
                with_dups.insert(f, next);
                next = next.wrapping_add(1);
            }
        }
    }
    LayoutPlan {
        retained_conditions: location.retained_conditions,
        fixed_conditions: location.fixed,
        universal_record: None,
        lookups,
        lookup_variations,
        features: features_map,
        features_w_dups: with_dups,
        langsys,
        substitutes,
    }
}

/// `_features_have_equal_params`.
fn equal_params(a: D<'_>, b: D<'_>, tag: u32) -> bool {
    let pa = feature_params(a, tag);
    let pb = feature_params(b, tag);
    if pa.is_null() != pb.is_null() {
        return false;
    }
    if pa.is_null() {
        return true;
    }
    if tag == u32::from_be_bytes(*b"size") {
        return pa.slice(0, 10) == pb.slice(0, 10);
    }
    if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"ss\0\0") {
        return pa.slice(0, 4) == pb.slice(0, 4);
    }
    if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"cv\0\0") {
        let size = |p: D<'_>| 14usize.saturating_add(usize::from(p.u16(12)).saturating_mul(3));
        return size(pa) == size(pb) && pa.slice(0, size(pa)) == pb.slice(0, size(pb));
    }
    true
}

/// `LangSys::compare` through the duplicate map.
fn langsys_equal(a: D<'_>, b: D<'_>, map: &IdMap) -> bool {
    if required(a) != required(b) {
        return false;
    }
    langsys_new_features(a, map).eq(langsys_new_features(b, map))
}

/// The new ids of the kept features of a language system.
fn langsys_new_features(l: D<'_>, map: &IdMap) -> impl Iterator<Item = u32> {
    (0..usize::from(l.u16(4))).filter_map(move |i| map.get(&u32::from(l.u16_at(6, i))).copied())
}

/// `LangSys::collect_features` of `prune_langsys`.
fn langsys_features(l: D<'_>, map: &IdMap, out: &mut BitSet) {
    let req = required(l);
    let n = usize::from(l.u16(4));
    if req == 0xFFFF && n == 0 {
        return;
    }
    if req != 0xFFFF && map.contains_key(&u32::from(req)) {
        out.add(u32::from(req));
    }
    (0..n)
        .map(|i| u32::from(l.u16_at(6, i)))
        .filter(|f| map.contains_key(f))
        .for_each(|f| out.add(f));
}

/// `GSUBGPOS::prune_langsys`: the kept language systems of each script
/// and the features they use.
fn prune_langsys(
    t: Gsubgpos<'_>,
    duplicates: &IdMap,
    layout_scripts: &RangeSet,
) -> (BTreeMap<u32, BitSet>, BitSet) {
    let mut map: BTreeMap<u32, BitSet> = BTreeMap::new();
    let mut features = BitSet::new();
    let mut script_count = 0u32;
    let mut feature_count = 0u32;
    let mut visit_langsys = |n: u16| {
        feature_count = feature_count.saturating_add(u32::from(n));
        feature_count < MAX_LANGSYS_FEATURE_COUNT
    };
    for si in 0..t.script_count() {
        if !layout_scripts.contains(t.script_tag(si)) {
            continue;
        }
        let s = t.script(si);
        let default = s.off16(0);
        let n = usize::from(s.u16(2));
        if default.is_null() && n == 0 {
            continue;
        }
        let visit = script_count < MAX_SCRIPTS;
        script_count = script_count.saturating_add(1);
        if !visit {
            continue;
        }
        let entry = map.entry(n32(si)).or_default();
        let lang = |i: usize| s.off16(4usize.saturating_add(i.saturating_mul(6)).saturating_add(4));
        if !default.is_null() {
            if visit_langsys(default.u16(4)) {
                langsys_features(default, duplicates, &mut features);
            }
            for i in 0..n {
                let l = lang(i);
                if !visit_langsys(l.u16(4)) {
                    continue;
                }
                if langsys_equal(l, default, duplicates) {
                    continue;
                }
                langsys_features(l, duplicates, &mut features);
                entry.add(n32(i));
            }
        } else {
            for i in 0..n {
                let l = lang(i);
                if !visit_langsys(l.u16(4)) {
                    continue;
                }
                langsys_features(l, duplicates, &mut features);
                entry.add(n32(i));
            }
        }
    }
    (map, features)
}

/// The name ids of the feature parameters of the kept features
/// (`GSUBGPOS::collect_name_ids`).
pub(crate) fn collect_name_ids(
    t: Gsubgpos<'_>,
    lp: &LayoutPlan,
    pinned: bool,
    names: &mut RangeSet,
) {
    let features = &lp.features;
    let add = |f: D<'_>, tag: u32, names: &mut RangeSet| {
        let p = feature_params(f, tag);
        if p.is_null() {
            return;
        }
        if tag == u32::from_be_bytes(*b"size") {
            names.add(u32::from(p.u16(4)));
        } else if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"ss\0\0") {
            names.add(u32::from(p.u16(2)));
        } else if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"cv\0\0") {
            [p.u16(2), p.u16(4), p.u16(6)]
                .into_iter()
                .filter(|&n| n != 0)
                .for_each(|n| names.add(u32::from(n)));
            let first = p.u16(10);
            let count = p.u16(8);
            if first == 0 || count == 0 || count >= 0x7FFF {
                return;
            }
            let last = u32::from(first)
                .wrapping_add(u32::from(count))
                .wrapping_sub(1);
            names.add_range(u32::from(first), last);
        }
    };
    for i in 0..t.feature_count() {
        if !features.contains_key(&n32(i)) {
            continue;
        }
        let f = lp
            .substitutes
            .get(&n32(i))
            .map_or_else(|| t.feature(i), |&off| t.d.at(off));
        add(f, t.feature_tag(i), names);
        if !lp.fixed_conditions
            && lp.substitutes.contains_key(&n32(i))
            && lp
                .retained_conditions
                .as_ref()
                .is_some_and(|m| m.values().all(|v| !v.is_empty()))
        {
            add(t.feature(i), t.feature_tag(i), names);
        }
    }
    if pinned {
        return;
    }
    for (index, record) in substitutions(t.feature_variations_view())
        .into_iter()
        .enumerate()
    {
        if lp
            .retained_conditions
            .as_ref()
            .is_some_and(|m| !m.contains_key(&n32(index)))
        {
            continue;
        }
        for (fi, f) in record {
            if features.contains_key(&fi) {
                add(f, t.feature_tag(fi as usize), names);
            }
        }
    }
}
