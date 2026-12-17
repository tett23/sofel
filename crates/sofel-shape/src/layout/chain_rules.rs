//! Chained context rule sets prepared on request (root ADR 0123, root
//! ADR 0127, and ADR 0242): the readable rules of each rule set of the
//! chained context subtables reachable from a plan's selected lookups
//! (including nested lookups reached via `SequenceLookupRecord`), as
//! views over the font data in record order, with the set's original
//! record count.
//!
//! A plan holds them only after [`crate::ShapePlan::with_prepared_chain_rules`];
//! the apply context looks a set up by layout table, lookup, subtable
//! position and set index, and evaluates the set directly without
//! allocating when it is absent.

use alloc::vec::Vec;
use core::mem::size_of;

use sofel_font::read::gpos::PosSubtable;
use sofel_font::read::gsub::SubstSubtable;
use sofel_font::read::layout::{
    ChainRule, ChainRuleSets, ChainedSequenceContext, LookupRecords, SequenceContext,
};

use super::map::LookupMap;
use super::{GPOS, GSUB, Layout, Table};

/// The most rules a plan prepares (ADR 0242, updated from 32,768 in root ADR 0123).
pub(crate) const MAX_PREPARED_CHAIN_RULES: usize = 65_536;

/// The most rule sets a plan prepares, bounding pathological empty-set inputs (ADR 0242).
pub(crate) const MAX_PREPARED_CHAIN_SETS: usize = 65_536;

/// Total byte budget across prepared sets and rules (~8 MiB, ADR 0242).
pub(crate) const MAX_PREPARED_CHAIN_BYTES: usize = 8 * 1024 * 1024;

/// Where a prepared set is: `(table, lookup, subtable, set)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    table: u8,
    lookup: u16,
    subtable: u32,
    set: u32,
}

/// One prepared set: its key, its range in the rule array and the
/// number of records it had.
#[derive(Clone, Copy, Debug)]
struct PreparedSet {
    key: Key,
    start: u32,
    end: u32,
    records: u32,
}

/// Bounded visited bitset over the lookups of one layout table.
#[derive(Default)]
pub(super) struct VisitedLookups {
    words: Vec<u64>,
    count: usize,
    visited: usize,
}

impl VisitedLookups {
    fn reset(&mut self, count: usize) {
        self.words.clear();
        self.words.resize(count.div_ceil(64), 0);
        self.count = count;
        self.visited = 0;
    }

    fn insert(&mut self, index: usize) -> bool {
        if index >= self.count {
            return false;
        }
        let Some(word) = self.words.get_mut(index / 64) else {
            return false;
        };
        let bit = 1u64.wrapping_shl(u32::try_from(index % 64).unwrap_or(0));
        if *word & bit != 0 {
            return false;
        }
        *word |= bit;
        self.visited = self.visited.saturating_add(1);
        true
    }

    fn is_full(&self) -> bool {
        self.visited >= self.count
    }
}

/// The prepared rule sets of a plan, sorted by key.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparedChainRules<'a> {
    sets: Vec<PreparedSet>,
    rules: Vec<ChainRule<'a>>,
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
std::thread_local! {
    /// How many times a plan prepared its rule sets, for the tests.
    pub(crate) static PREPARE_RUNS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

impl<'a> PreparedChainRules<'a> {
    /// Prepares the sets of `layout`'s lookups reachable from `lookups`
    /// (`GSUB` and `GPOS`), including nested lookups reached via
    /// `SequenceLookupRecord`, keeping at most `limit` rules and staying
    /// within [`MAX_PREPARED_CHAIN_BYTES`].
    pub(crate) fn new(
        layout: &Layout<'a>,
        lookups: [&[LookupMap]; 2],
        limit: usize,
    ) -> PreparedChainRules<'a> {
        #[cfg(test)]
        PREPARE_RUNS.with(|runs| runs.set(runs.get().saturating_add(1)));

        let [gsub, gpos] = lookups;
        let mut visited = VisitedLookups::default();
        let mut gsub_indices = Vec::new();
        let mut gpos_indices = Vec::new();
        collect_reachable_lookups(
            &layout.gsub,
            gsub,
            &mut visited,
            &mut gsub_indices,
            gsub_nested,
        );
        collect_reachable_lookups(
            &layout.gpos,
            gpos,
            &mut visited,
            &mut gpos_indices,
            gpos_nested,
        );

        let max_rules = limit.min(
            MAX_PREPARED_CHAIN_BYTES
                .checked_div(size_of::<ChainRule<'a>>())
                .unwrap_or(0),
        );
        let max_sets = MAX_PREPARED_CHAIN_SETS.min(
            MAX_PREPARED_CHAIN_BYTES
                .checked_div(size_of::<PreparedSet>())
                .unwrap_or(0),
        );

        let (gsub_sets, gsub_rules) =
            count_table(&layout.gsub, &gsub_indices, max_sets, gsub_rule_sets);
        let (gpos_sets, gpos_rules) = count_table(
            &layout.gpos,
            &gpos_indices,
            max_sets.saturating_sub(gsub_sets),
            gpos_rule_sets,
        );
        let total_sets = gsub_sets.saturating_add(gpos_sets).min(max_sets);
        let total_rules = gsub_rules.saturating_add(gpos_rules).min(max_rules);

        let mut prepared = PreparedChainRules {
            sets: Vec::with_capacity(total_sets),
            rules: Vec::with_capacity(total_rules),
        };
        prepared.add_table(
            GSUB,
            &layout.gsub,
            &gsub_indices,
            max_rules,
            max_sets,
            gsub_rule_sets,
        );
        prepared.add_table(
            GPOS,
            &layout.gpos,
            &gpos_indices,
            max_rules,
            max_sets,
            gpos_rule_sets,
        );
        prepared
    }

    fn fits_byte_budget(&self) -> bool {
        let sets_bytes = self
            .sets
            .len()
            .saturating_add(1)
            .saturating_mul(size_of::<PreparedSet>());
        let rules_bytes = self.rules.len().saturating_mul(size_of::<ChainRule<'a>>());
        sets_bytes.saturating_add(rules_bytes) <= MAX_PREPARED_CHAIN_BYTES
    }

    fn add_table<S, I>(
        &mut self,
        table: usize,
        layout: &Table<'a, S, I>,
        indices: &[usize],
        max_rules: usize,
        max_sets: usize,
        sets_of: impl Fn(&S) -> Option<ChainRuleSets<'a>>,
    ) {
        let Ok(table_u8) = u8::try_from(table) else {
            return;
        };
        for &lookup in indices {
            let Some(accel) = layout.lookup(lookup) else {
                continue;
            };
            let Ok(lookup_u16) = u16::try_from(lookup) else {
                continue;
            };
            for (position, sub) in accel.subtables.iter().enumerate() {
                let Some(sets) = sets_of(&sub.table) else {
                    continue;
                };
                let Ok(subtable_u32) = u32::try_from(position) else {
                    continue;
                };
                for index in 0..sets.len() {
                    if self.sets.len() >= max_sets {
                        return;
                    }
                    let Ok(Some(set)) = sets.get(index) else {
                        continue;
                    };
                    let Ok(set_u32) = u32::try_from(index) else {
                        continue;
                    };
                    let Ok(records) = u32::try_from(set.len()) else {
                        continue;
                    };
                    let start = self.rules.len();
                    let mut fits = true;
                    for i in 0..set.len() {
                        let Ok(Some(rule)) = set.get(i) else {
                            continue;
                        };
                        if self.rules.len() >= max_rules {
                            fits = false;
                            break;
                        }
                        self.rules.push(rule);
                    }
                    if !fits || !self.fits_byte_budget() {
                        self.rules.truncate(start);
                        continue;
                    }
                    let Ok(start_u32) = u32::try_from(start) else {
                        self.rules.truncate(start);
                        continue;
                    };
                    let Ok(end_u32) = u32::try_from(self.rules.len()) else {
                        self.rules.truncate(start);
                        continue;
                    };
                    self.sets.push(PreparedSet {
                        key: Key {
                            table: table_u8,
                            lookup: lookup_u16,
                            subtable: subtable_u32,
                            set: set_u32,
                        },
                        start: start_u32,
                        end: end_u32,
                        records,
                    });
                }
            }
        }
    }

    /// The rules of a prepared set and its original record count.
    pub(crate) fn get(
        &self,
        table: usize,
        lookup: usize,
        subtable: usize,
        set: usize,
    ) -> Option<(&[ChainRule<'a>], usize)> {
        let key = Key {
            table: u8::try_from(table).ok()?,
            lookup: u16::try_from(lookup).ok()?,
            subtable: u32::try_from(subtable).ok()?,
            set: u32::try_from(set).ok()?,
        };
        let i = self.sets.binary_search_by(|s| s.key.cmp(&key)).ok()?;
        let s = self.sets.get(i)?;
        let start = usize::try_from(s.start).ok()?;
        let end = usize::try_from(s.end).ok()?;
        let records = usize::try_from(s.records).ok()?;
        Some((self.rules.get(start..end)?, records))
    }

    /// The number of prepared rules.
    #[cfg(test)]
    pub(crate) fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// The number of prepared sets.
    #[cfg(test)]
    pub(crate) fn set_count(&self) -> usize {
        self.sets.len()
    }
}

/// Traverses `initial` lookups and their transitive `SequenceLookupRecord`
/// closure within `0..count`, guarding against cycles with `visited`
/// (shared between ADR 0242 and ADR 0252).
pub(super) fn visit_reachable_lookups<S>(
    count: usize,
    initial: impl IntoIterator<Item = u16>,
    visited: &mut VisitedLookups,
    out: &mut Vec<usize>,
    mut on_lookup: impl FnMut(usize, bool, &mut dyn FnMut(&S)),
    nested_of: impl Fn(&S, &mut dyn FnMut(u16) -> bool),
) {
    out.clear();
    if count == 0 {
        return;
    }
    let mut iter = initial.into_iter().peekable();
    if iter.peek().is_none() {
        return;
    }
    visited.reset(count);
    for raw in iter {
        let idx = usize::from(raw);
        if visited.insert(idx) {
            out.push(idx);
        }
    }
    let mut head = 0usize;
    while let Some(&lookup_idx) = out.get(head) {
        head = head.saturating_add(1);
        let all_visited = visited.is_full();
        on_lookup(lookup_idx, all_visited, &mut |table| {
            if !visited.is_full() {
                nested_of(table, &mut |target| {
                    let idx = usize::from(target);
                    if visited.insert(idx) {
                        out.push(idx);
                    }
                    !visited.is_full()
                });
            }
        });
    }
}

pub(super) fn collect_reachable_lookups<S, I>(
    layout: &Table<'_, S, I>,
    initial: &[LookupMap],
    visited: &mut VisitedLookups,
    out: &mut Vec<usize>,
    nested_of: impl Fn(&S, &mut dyn FnMut(u16) -> bool),
) {
    out.clear();
    if initial.is_empty() || layout.lookups.is_empty() {
        return;
    }
    let table_count = layout.lookup_count().min(layout.lookups.len());
    let cap = table_count.min(64).max(initial.len());
    if out.capacity() < cap {
        out.reserve(cap.saturating_sub(out.capacity()));
    }
    visit_reachable_lookups(
        table_count,
        initial.iter().map(|m| m.index),
        visited,
        out,
        |lookup_idx, all_visited, visit| {
            if all_visited {
                return;
            }
            if let Some(accel) = layout.lookup(lookup_idx) {
                for sub in &accel.subtables {
                    visit(&sub.table);
                }
            }
        },
        nested_of,
    );
    out.sort_unstable();
}

fn count_table<'a, S, I>(
    layout: &Table<'a, S, I>,
    indices: &[usize],
    max_sets: usize,
    sets_of: impl Fn(&S) -> Option<ChainRuleSets<'a>>,
) -> (usize, usize) {
    let mut total_sets = 0usize;
    let mut total_rules = 0usize;
    for &lookup in indices {
        let Some(accel) = layout.lookup(lookup) else {
            continue;
        };
        for sub in &accel.subtables {
            let Some(sets) = sets_of(&sub.table) else {
                continue;
            };
            for index in 0..sets.len() {
                if total_sets >= max_sets {
                    return (total_sets, total_rules);
                }
                let Ok(Some(set)) = sets.get(index) else {
                    continue;
                };
                total_sets = total_sets.saturating_add(1);
                total_rules = total_rules.saturating_add(set.len());
            }
        }
    }
    (total_sets, total_rules)
}

fn visit_records(records: LookupRecords<'_>, push: &mut dyn FnMut(u16) -> bool) -> bool {
    for rec in records.iter() {
        if !push(rec.lookup_index) {
            return false;
        }
    }
    true
}

fn visit_sequence_context(ctx: &SequenceContext<'_>, push: &mut dyn FnMut(u16) -> bool) {
    match ctx {
        SequenceContext::Glyphs { rule_sets, .. } | SequenceContext::Classes { rule_sets, .. } => {
            for i in 0..rule_sets.len() {
                let Ok(Some(set)) = rule_sets.get(i) else {
                    continue;
                };
                for j in 0..set.len() {
                    let Ok(Some(rule)) = set.get(j) else {
                        continue;
                    };
                    if !visit_records(rule.lookups, push) {
                        return;
                    }
                }
            }
        }
        SequenceContext::Coverages { lookups, .. } => {
            let _ = visit_records(*lookups, push);
        }
    }
}

fn visit_chain_context(ctx: &ChainedSequenceContext<'_>, push: &mut dyn FnMut(u16) -> bool) {
    match ctx {
        ChainedSequenceContext::Glyphs { rule_sets, .. }
        | ChainedSequenceContext::Classes { rule_sets, .. } => {
            for i in 0..rule_sets.len() {
                let Ok(Some(set)) = rule_sets.get(i) else {
                    continue;
                };
                for j in 0..set.len() {
                    let Ok(Some(rule)) = set.get(j) else {
                        continue;
                    };
                    if !visit_records(rule.lookups, push) {
                        return;
                    }
                }
            }
        }
        ChainedSequenceContext::Coverages { lookups, .. } => {
            let _ = visit_records(*lookups, push);
        }
    }
}

pub(super) fn gsub_nested(sub: &SubstSubtable<'_>, push: &mut dyn FnMut(u16) -> bool) {
    match sub {
        SubstSubtable::Context(ctx) => visit_sequence_context(ctx, push),
        SubstSubtable::ChainContext(ctx) => visit_chain_context(ctx, push),
        _ => {}
    }
}

pub(super) fn gpos_nested(sub: &PosSubtable<'_>, push: &mut dyn FnMut(u16) -> bool) {
    match sub {
        PosSubtable::Context(ctx) => visit_sequence_context(ctx, push),
        PosSubtable::ChainContext(ctx) => visit_chain_context(ctx, push),
        _ => {}
    }
}

fn gsub_rule_sets<'a>(s: &SubstSubtable<'a>) -> Option<ChainRuleSets<'a>> {
    match s {
        SubstSubtable::ChainContext(c) => rule_sets(c),
        _ => None,
    }
}

fn gpos_rule_sets<'a>(s: &PosSubtable<'a>) -> Option<ChainRuleSets<'a>> {
    match s {
        PosSubtable::ChainContext(c) => rule_sets(c),
        _ => None,
    }
}

/// The rule sets of a chained context subtable that selects them by
/// glyph or class.
fn rule_sets<'a>(c: &ChainedSequenceContext<'a>) -> Option<ChainRuleSets<'a>> {
    match c {
        ChainedSequenceContext::Glyphs { rule_sets, .. }
        | ChainedSequenceContext::Classes { rule_sets, .. } => Some(*rule_sets),
        ChainedSequenceContext::Coverages { .. } => None,
    }
}
