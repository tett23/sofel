//! Chained context rule sets prepared on request (root ADR 0123 and root
//! ADR 0127): the readable rules of each rule set of the chained context
//! subtables of a plan's selected lookups, as views over the font data in
//! record order, with the set's original record count.
//!
//! A plan holds them only after [`crate::ShapePlan::with_prepared_chain_rules`];
//! the apply context looks a set up by layout table, lookup, subtable
//! position and set index, and reads the set itself when it is absent.

use alloc::vec::Vec;

use sofel_font::read::gpos::PosSubtable;
use sofel_font::read::gsub::SubstSubtable;
use sofel_font::read::layout::{ChainRule, ChainRuleSets, ChainedSequenceContext};

use super::map::LookupMap;
use super::{GPOS, GSUB, Layout, Table};

/// The most rules a plan prepares (root ADR 0123, データ構造).
pub(crate) const MAX_PREPARED_CHAIN_RULES: usize = 32_768;

/// Where a prepared set is: `(table, lookup, subtable position, set)`.
type Key = (usize, usize, usize, usize);

/// One prepared set: its key, its range in the rule array and the
/// number of records it had.
#[derive(Clone, Copy, Debug)]
struct PreparedSet {
    key: Key,
    start: usize,
    end: usize,
    records: usize,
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
    /// Prepares the sets of `layout`'s lookups in `lookups` (`GSUB` and
    /// `GPOS`), keeping at most `limit` rules.
    pub(crate) fn new(
        layout: &Layout<'a>,
        lookups: [&[LookupMap]; 2],
        limit: usize,
    ) -> PreparedChainRules<'a> {
        #[cfg(test)]
        PREPARE_RUNS.with(|runs| runs.set(runs.get().saturating_add(1)));
        let mut prepared = PreparedChainRules::default();
        let [gsub, gpos] = lookups;
        prepared.add_table(GSUB, &layout.gsub, gsub, limit, |s| match s {
            SubstSubtable::ChainContext(c) => rule_sets(c),
            _ => None,
        });
        prepared.add_table(GPOS, &layout.gpos, gpos, limit, |s| match s {
            PosSubtable::ChainContext(c) => rule_sets(c),
            _ => None,
        });
        prepared
    }

    fn add_table<S, I>(
        &mut self,
        table: usize,
        layout: &Table<'a, S, I>,
        lookups: &[LookupMap],
        limit: usize,
        sets_of: impl Fn(&S) -> Option<ChainRuleSets<'a>>,
    ) {
        let mut indices: Vec<usize> = lookups.iter().map(|l| usize::from(l.index)).collect();
        indices.sort_unstable();
        indices.dedup();
        for lookup in indices {
            let Some(accel) = layout.lookup(lookup) else {
                continue;
            };
            for (position, sub) in accel.subtables.iter().enumerate() {
                let Some(sets) = sets_of(&sub.table) else {
                    continue;
                };
                for index in 0..sets.len() {
                    let Ok(Some(set)) = sets.get(index) else {
                        continue;
                    };
                    let rules: Vec<ChainRule<'a>> = (0..set.len())
                        .filter_map(|i| set.get(i).ok().flatten())
                        .collect();
                    let start = self.rules.len();
                    let end = start.saturating_add(rules.len());
                    if end > limit {
                        continue;
                    }
                    self.rules.extend(rules);
                    self.sets.push(PreparedSet {
                        key: (table, lookup, position, index),
                        start,
                        end,
                        records: set.len(),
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
        let key = (table, lookup, subtable, set);
        let i = self.sets.binary_search_by(|s| s.key.cmp(&key)).ok()?;
        let s = self.sets.get(i)?;
        Some((self.rules.get(s.start..s.end)?, s.records))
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

/// The rule sets of a chained context subtable that selects them by
/// glyph or class.
fn rule_sets<'a>(c: &ChainedSequenceContext<'a>) -> Option<ChainRuleSets<'a>> {
    match c {
        ChainedSequenceContext::Glyphs { rule_sets, .. }
        | ChainedSequenceContext::Classes { rule_sets, .. } => Some(*rule_sets),
        ChainedSequenceContext::Coverages { .. } => None,
    }
}
