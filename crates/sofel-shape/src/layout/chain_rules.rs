//! Chained context rule sets compiled into native `u16` arrays, 64-bit
//! `ruleset_digest`, and flattened prefix tries `ChainRuleTrie` (root ADR
//! 0123, root ADR 0127, ADR 0242, and ADR 0256).
//!
//! A plan holds them after [`crate::ShapePlan::with_prepared_chain_rules`],
//! and `LazyLayoutCache` compiles hot `ChainRuleSet`s on demand per buffer.

use alloc::vec::Vec;
use core::mem::size_of;

use sofel_font::read::gpos::{self as gpos_view, PosSubtable};
use sofel_font::read::gsub::{self as gsub_view, SubstSubtable};
use sofel_font::read::layout::{
    ChainRule, ChainRuleSet, ChainRuleSets, ChainedSequenceContext, LookupRecords, SequenceContext,
};

use super::map::LookupMap;
use super::{GPOS, GSUB, Layout, Table};

/// The most rules a plan prepares (ADR 0242, updated from 32,768 in root ADR 0123).
pub(crate) const MAX_PREPARED_CHAIN_RULES: usize = 65_536;

/// The most rule sets a plan prepares, bounding pathological empty-set inputs (ADR 0242).
pub(crate) const MAX_PREPARED_CHAIN_SETS: usize = 65_536;

/// Total byte budget across prepared sets, rules, pools, and tries (~8 MiB, ADR 0242, ADR 0256).
pub(crate) const MAX_PREPARED_CHAIN_BYTES: usize = 8 * 1024 * 1024;

/// Where a prepared set is: `(table, lookup, subtable, set)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    table: u8,
    lookup: u16,
    subtable: u32,
    set: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FlatChainRule {
    pub(crate) backtrack_start: u32,
    pub(crate) backtrack_len: u16,
    pub(crate) input_start: u32,
    pub(crate) input_len: u16,
    pub(crate) lookahead_start: u32,
    pub(crate) lookahead_len: u16,
    pub(crate) lookups_start: u32,
    pub(crate) lookups_len: u16,
}

/// Packed node read out of `words`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TrieNode {
    pub(crate) term_start: u32,
    pub(crate) term_len: u16,
    pub(crate) edge_start: u32,
    pub(crate) edge_len: u16,
}

/// One prepared set: its key, 64-bit digests for 2nd element, flat rule range,
/// original record count, and optional flattened prefix trie root word offset.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PreparedSet {
    key: Key,
    pub(crate) ruleset_digest_in: u64,
    pub(crate) ruleset_digest_la: u64,
    pub(crate) rules_start: u32,
    pub(crate) rules_len: u32,
    pub(crate) records: u32,
    pub(crate) root_node: Option<u32>,
}

const INLINE_VISITED_WORDS: usize = 16;

/// Bounded visited bitset over the lookups of one layout table (zero heap
/// allocations up to 1024 lookups).
pub(super) struct VisitedLookups {
    inline: [u64; INLINE_VISITED_WORDS],
    overflow: Vec<u64>,
    count: usize,
    visited: usize,
}

impl Default for VisitedLookups {
    fn default() -> Self {
        Self {
            inline: [0; INLINE_VISITED_WORDS],
            overflow: Vec::new(),
            count: 0,
            visited: 0,
        }
    }
}

impl VisitedLookups {
    fn reset(&mut self, count: usize) {
        let needed = count.div_ceil(64);
        if needed <= INLINE_VISITED_WORDS {
            if let Some(s) = self.inline.get_mut(..needed) {
                s.fill(0);
            }
            self.overflow.clear();
        } else {
            self.inline.fill(0);
            let extra = needed.saturating_sub(INLINE_VISITED_WORDS);
            self.overflow.clear();
            self.overflow.resize(extra, 0);
        }
        self.count = count;
        self.visited = 0;
    }

    fn insert(&mut self, index: usize) -> bool {
        if index >= self.count {
            return false;
        }
        let word_idx = index / 64;
        let word = if word_idx < INLINE_VISITED_WORDS {
            let Some(w) = self.inline.get_mut(word_idx) else {
                return false;
            };
            w
        } else if let Some(w) = self
            .overflow
            .get_mut(word_idx.saturating_sub(INLINE_VISITED_WORDS))
        {
            w
        } else {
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

/// A borrowed view over a compiled rule set and its shared storage pools.
#[derive(Clone, Copy)]
pub(crate) struct CompiledSetView<'a> {
    pub(crate) set: PreparedSet,
    pub(crate) rules: &'a [FlatChainRule],
    pub(crate) u16_pool: &'a [u16],
    pub(crate) words: &'a [u32],
}

impl<'a> CompiledSetView<'a> {
    #[inline]
    pub(crate) fn slice_u16(&self, start: u32, len: u16) -> &'a [u16] {
        let s = start as usize;
        let e = s.saturating_add(usize::from(len));
        self.u16_pool.get(s..e).unwrap_or(&[])
    }

    #[inline]
    pub(crate) fn rule_lookups_words(&self, r: &FlatChainRule) -> &'a [u32] {
        let s = r.lookups_start as usize;
        let e = s.saturating_add(usize::from(r.lookups_len));
        self.words.get(s..e).unwrap_or(&[])
    }

    #[inline]
    pub(crate) fn rule_lookup_at(&self, r: &FlatChainRule, i: usize) -> Option<(u16, u16)> {
        if i >= usize::from(r.lookups_len) {
            return None;
        }
        let w = *self
            .words
            .get((r.lookups_start as usize).saturating_add(i))?;
        Some((
            u16::try_from(w >> 16).unwrap_or(0),
            u16::try_from(w & 0xFFFF).unwrap_or(0),
        ))
    }

    #[inline]
    pub(crate) fn node(&self, word_idx: u32) -> Option<TrieNode> {
        let s = word_idx as usize;
        let &[w0, w1, w2] = self
            .words
            .get(s..s.saturating_add(3))
            .and_then(|sl| <[u32; 3]>::try_from(sl).ok())
            .as_ref()?;
        Some(TrieNode {
            term_start: w0,
            term_len: u16::try_from(w1 >> 16).unwrap_or(0),
            edge_start: w2,
            edge_len: u16::try_from(w1 & 0xFFFF).unwrap_or(0),
        })
    }

    #[inline]
    pub(crate) fn node_terminals(&self, node: TrieNode) -> &'a [u32] {
        let s = node.term_start as usize;
        let e = s.saturating_add(usize::from(node.term_len));
        self.words.get(s..e).unwrap_or(&[])
    }

    #[inline]
    pub(crate) fn node_edge_words(&self, node: TrieNode) -> &'a [u32] {
        let s = node.edge_start as usize;
        let e = s.saturating_add(usize::from(node.edge_len).saturating_mul(3));
        self.words.get(s..e).unwrap_or(&[])
    }

    #[inline]
    pub(crate) fn find_trie_edge(
        edge_words: &[u32],
        is_lookahead: bool,
        symbol: u16,
    ) -> Option<(u32, u32)> {
        let key = (u32::from(is_lookahead) << 16) | u32::from(symbol);
        let edges = edge_words.as_chunks::<3>().0;
        if edges.len() <= 8 {
            edges.iter().find(|e| e[0] == key).map(|e| (e[1], e[2]))
        } else {
            edges
                .binary_search_by_key(&key, |e| e[0])
                .ok()
                .and_then(|idx| edges.get(idx))
                .map(|e| (e[1], e[2]))
        }
    }
}

/// The prepared rule sets of a plan (or lazy buffer cache), sorted by key or indexed by slot.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreparedChainRules<'a> {
    sets: Vec<PreparedSet>,
    rules: Vec<FlatChainRule>,
    u16_pool: Vec<u16>,
    words: Vec<u32>,
    _marker: core::marker::PhantomData<&'a ()>,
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
        let cap_hint = gsub.len().saturating_add(gpos.len()).min(64);
        let mut indices = if cap_hint > 0 {
            Vec::with_capacity(cap_hint)
        } else {
            Vec::new()
        };
        collect_reachable_lookups_any(
            &layout.gsub,
            gsub_view::EXTENSION,
            |l, i| gsub_view::subtable(l, i).ok(),
            gsub,
            &mut visited,
            &mut indices,
            gsub_nested,
        );
        let gsub_count = indices.len();
        collect_reachable_lookups_any(
            &layout.gpos,
            gpos_view::EXTENSION,
            |l, i| gpos_view::subtable(l, i).ok(),
            gpos,
            &mut visited,
            &mut indices,
            gpos_nested,
        );
        let (gsub_indices, gpos_indices) = indices.split_at(gsub_count);

        let max_rules = limit.min(
            MAX_PREPARED_CHAIN_BYTES
                .checked_div(size_of::<FlatChainRule>())
                .unwrap_or(0),
        );
        let max_sets = MAX_PREPARED_CHAIN_SETS.min(
            MAX_PREPARED_CHAIN_BYTES
                .checked_div(size_of::<PreparedSet>())
                .unwrap_or(0),
        );

        let c_gsub = count_table_any(
            &layout.gsub,
            |l, i| gsub_view::subtable(l, i).ok(),
            gsub_indices,
            max_sets,
            gsub_rule_sets,
        );
        let c_gpos = count_table_any(
            &layout.gpos,
            |l, i| gpos_view::subtable(l, i).ok(),
            gpos_indices,
            max_sets.saturating_sub(c_gsub.sets),
            gpos_rule_sets,
        );
        let total_sets = c_gsub.sets.saturating_add(c_gpos.sets).min(max_sets);
        let total_rules = c_gsub.rules.saturating_add(c_gpos.rules).min(max_rules);
        let total_u16s = c_gsub.u16s.saturating_add(c_gpos.u16s);
        let total_words = c_gsub
            .words
            .saturating_add(c_gpos.words)
            .min(MAX_PREPARED_CHAIN_BYTES / 4);
        let max_scratch = c_gsub.max_scratch.max(c_gpos.max_scratch);

        let mut prepared = PreparedChainRules {
            sets: Vec::with_capacity(total_sets),
            rules: Vec::with_capacity(total_rules),
            u16_pool: Vec::with_capacity(total_u16s),
            words: Vec::with_capacity(total_words),
            _marker: core::marker::PhantomData,
        };
        let mut scratch = if max_scratch > 0 {
            Vec::with_capacity(max_scratch)
        } else {
            Vec::new()
        };
        prepared.add_table(
            GSUB,
            &layout.gsub,
            |l, i| gsub_view::subtable(l, i).ok(),
            gsub_indices,
            max_rules,
            max_sets,
            gsub_rule_sets,
            &mut scratch,
        );
        prepared.add_table(
            GPOS,
            &layout.gpos,
            |l, i| gpos_view::subtable(l, i).ok(),
            gpos_indices,
            max_rules,
            max_sets,
            gpos_rule_sets,
            &mut scratch,
        );
        prepared
    }

    pub(crate) fn clear(&mut self) {
        self.sets.clear();
        self.rules.clear();
        self.u16_pool.clear();
        self.words.clear();
    }

    pub(crate) fn byte_size(&self) -> usize {
        self.sets
            .len()
            .saturating_mul(size_of::<PreparedSet>())
            .saturating_add(self.rules.len().saturating_mul(size_of::<FlatChainRule>()))
            .saturating_add(self.u16_pool.len().saturating_mul(size_of::<u16>()))
            .saturating_add(self.words.len().saturating_mul(size_of::<u32>()))
    }

    fn fits_byte_budget_with(&self, extra_bytes: usize) -> bool {
        self.byte_size().saturating_add(extra_bytes) <= MAX_PREPARED_CHAIN_BYTES
    }

    #[allow(clippy::too_many_arguments)]
    fn add_table<S, I>(
        &mut self,
        table: usize,
        layout: &Table<'a, S, I>,
        read_subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<S>,
        indices: &[usize],
        max_rules: usize,
        max_sets: usize,
        sets_of: impl Fn(&S) -> Option<ChainRuleSets<'a>>,
        scratch: &mut Vec<u32>,
    ) {
        let Ok(table_u8) = u8::try_from(table) else {
            return;
        };
        for &lookup in indices {
            let Ok(lookup_u16) = u16::try_from(lookup) else {
                continue;
            };
            if let Some(accel) = layout.lookup(lookup) {
                for (position, sub) in accel.subtables.iter().enumerate() {
                    let Some(sets) = sets_of(&sub.table) else {
                        continue;
                    };
                    self.add_sets_for_subtable(
                        table_u8, lookup_u16, position, sets, max_rules, max_sets, scratch,
                    );
                }
            } else if let Some(raw_lookup) = layout.raw_lookup(lookup) {
                let mut position = 0usize;
                for k in 0..raw_lookup.num_subtables() {
                    let Some(sub_table) = read_subtable(&raw_lookup, k) else {
                        continue;
                    };
                    if let Some(sets) = sets_of(&sub_table) {
                        self.add_sets_for_subtable(
                            table_u8, lookup_u16, position, sets, max_rules, max_sets, scratch,
                        );
                    }
                    position = position.saturating_add(1);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn add_sets_for_subtable(
        &mut self,
        table_u8: u8,
        lookup_u16: u16,
        position: usize,
        sets: ChainRuleSets<'a>,
        max_rules: usize,
        max_sets: usize,
        scratch: &mut Vec<u32>,
    ) {
        let Ok(subtable_u32) = u32::try_from(position) else {
            return;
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
            let key = Key {
                table: table_u8,
                lookup: lookup_u16,
                subtable: subtable_u32,
                set: set_u32,
            };
            let _ = self.compile_set(key, set, max_rules, false, scratch);
        }
    }

    /// Compiles one `ChainRuleSet` into `self` if it fits within `max_rules`
    /// and [`MAX_PREPARED_CHAIN_BYTES`]. Returns the index in `self.sets` on success.
    pub(crate) fn compile_one_lazy<'s>(
        &mut self,
        table: usize,
        lookup: usize,
        subtable: usize,
        set_idx: usize,
        set: ChainRuleSet<'s>,
        scratch: &mut Vec<u32>,
    ) -> Option<usize> {
        if self.sets.len() >= MAX_PREPARED_CHAIN_SETS {
            return None;
        }
        let key = Key {
            table: u8::try_from(table).ok()?,
            lookup: u16::try_from(lookup).ok()?,
            subtable: u32::try_from(subtable).ok()?,
            set: u32::try_from(set_idx).ok()?,
        };
        let mut counts = TableCounts::default();
        count_set_sizes(&set, &mut counts);
        if self.rules.len().saturating_add(counts.rules) > MAX_PREPARED_CHAIN_RULES {
            return None;
        }
        self.rules.reserve(counts.rules);
        self.u16_pool.reserve(counts.u16s);
        self.words.reserve(counts.words);
        if counts.max_scratch > 0 {
            scratch.reserve(counts.max_scratch.saturating_sub(scratch.len()));
        }
        self.compile_set(key, set, MAX_PREPARED_CHAIN_RULES, false, scratch)
    }

    fn compile_set(
        &mut self,
        key: Key,
        set: ChainRuleSet<'_>,
        max_rules: usize,
        insert_sorted: bool,
        scratch: &mut Vec<u32>,
    ) -> Option<usize> {
        let records = u32::try_from(set.len()).ok()?;
        let rules_start = self.rules.len();
        let u16_start = self.u16_pool.len();
        let words_start = self.words.len();

        let mut ruleset_digest_in = 0u64;
        let mut ruleset_digest_la = 0u64;
        let mut fits = true;

        for i in 0..set.len() {
            let Ok(Some(rule)) = set.get(i) else {
                continue;
            };
            if self.rules.len() >= max_rules {
                fits = false;
                break;
            }
            let Ok(backtrack_start) = u32::try_from(self.u16_pool.len()) else {
                fits = false;
                break;
            };
            let Ok(backtrack_len) = u16::try_from(rule.backtrack.len()) else {
                fits = false;
                break;
            };
            for v in rule.backtrack.iter() {
                let Ok(v16) = u16::try_from(v) else {
                    fits = false;
                    break;
                };
                self.u16_pool.push(v16);
            }
            if !fits {
                break;
            }

            let Ok(input_start) = u32::try_from(self.u16_pool.len()) else {
                fits = false;
                break;
            };
            let Ok(input_len) = u16::try_from(rule.input.len()) else {
                fits = false;
                break;
            };
            for v in rule.input.iter() {
                let Ok(v16) = u16::try_from(v) else {
                    fits = false;
                    break;
                };
                self.u16_pool.push(v16);
            }
            if !fits {
                break;
            }

            let Ok(lookahead_start) = u32::try_from(self.u16_pool.len()) else {
                fits = false;
                break;
            };
            let Ok(lookahead_len) = u16::try_from(rule.lookahead.len()) else {
                fits = false;
                break;
            };
            for v in rule.lookahead.iter() {
                let Ok(v16) = u16::try_from(v) else {
                    fits = false;
                    break;
                };
                self.u16_pool.push(v16);
            }
            if !fits {
                break;
            }

            let Ok(lookups_start) = u32::try_from(self.words.len()) else {
                fits = false;
                break;
            };
            let Ok(lookups_len) = u16::try_from(rule.lookups.len()) else {
                fits = false;
                break;
            };
            for rec in rule.lookups.iter() {
                self.words
                    .push((u32::from(rec.sequence_index) << 16) | u32::from(rec.lookup_index));
            }

            if input_len == 0 && lookahead_len == 0 {
                ruleset_digest_in = u64::MAX;
                ruleset_digest_la = u64::MAX;
            } else if input_len > 0 {
                if let Some(&sym) = self.u16_pool.get(input_start as usize) {
                    ruleset_digest_in |= 1u64 << (sym & 63);
                }
            } else if let Some(&sym) = self.u16_pool.get(lookahead_start as usize) {
                ruleset_digest_la |= 1u64 << (sym & 63);
            }

            self.rules.push(FlatChainRule {
                backtrack_start,
                backtrack_len,
                input_start,
                input_len,
                lookahead_start,
                lookahead_len,
                lookups_start,
                lookups_len,
            });
            if !self.fits_byte_budget_with(size_of::<PreparedSet>()) {
                fits = false;
                break;
            }
        }

        if !fits || !self.fits_byte_budget_with(size_of::<PreparedSet>()) {
            self.rules.truncate(rules_start);
            self.u16_pool.truncate(u16_start);
            self.words.truncate(words_start);
            return None;
        }
        let Ok(rules_start_u32) = u32::try_from(rules_start) else {
            self.rules.truncate(rules_start);
            self.u16_pool.truncate(u16_start);
            self.words.truncate(words_start);
            return None;
        };
        let Ok(rules_len_u32) = u32::try_from(self.rules.len().saturating_sub(rules_start)) else {
            self.rules.truncate(rules_start);
            self.u16_pool.truncate(u16_start);
            self.words.truncate(words_start);
            return None;
        };

        let root_node = if rules_len_u32 > 4 {
            self.build_trie_for_range(rules_start, self.rules.len(), scratch)
        } else {
            None
        };

        let compiled = PreparedSet {
            key,
            ruleset_digest_in,
            ruleset_digest_la,
            rules_start: rules_start_u32,
            rules_len: rules_len_u32,
            records,
            root_node,
        };
        if insert_sorted {
            let pos = match self.sets.binary_search_by(|s| s.key.cmp(&key)) {
                Ok(p) => {
                    if let Some(slot) = self.sets.get_mut(p) {
                        *slot = compiled;
                    }
                    p
                }
                Err(p) => {
                    self.sets.insert(p, compiled);
                    p
                }
            };
            Some(pos)
        } else {
            self.sets.push(compiled);
            Some(self.sets.len().saturating_sub(1))
        }
    }

    fn build_trie_for_range(
        &mut self,
        rules_start: usize,
        rules_end: usize,
        scratch: &mut Vec<u32>,
    ) -> Option<u32> {
        let slice = self.rules.get(rules_start..rules_end)?;
        let syms_sum: usize = slice
            .iter()
            .map(|r| usize::from(r.input_len).saturating_add(usize::from(r.lookahead_len)))
            .sum();
        let max_nodes = syms_sum.saturating_add(1);
        let max_edges = syms_sum;
        let max_terms = slice.len();
        let needed_scratch = max_nodes
            .saturating_mul(2)
            .saturating_add(max_terms.saturating_mul(2))
            .saturating_add(max_edges.saturating_mul(4));
        if scratch.len() < needed_scratch {
            scratch.resize(needed_scratch, u32::MAX);
        }
        let head_len = max_nodes.saturating_mul(2);
        scratch.get_mut(..head_len)?.fill(u32::MAX);
        let edge_head_base = 0usize;
        let term_head_base = max_nodes;
        let term_base = max_nodes.saturating_mul(2);
        let edge_base = term_base.saturating_add(max_terms.saturating_mul(2));

        let mut node_count = 1usize;
        let mut edge_count = 0usize;
        let mut term_count = 0usize;

        for (r_idx, rule) in slice.iter().enumerate() {
            let r_u32 = u32::try_from(r_idx).ok()?;
            let mut cur = 0usize;
            let in_s = rule.input_start as usize;
            let in_e = in_s.saturating_add(usize::from(rule.input_len));
            for &sym in self.u16_pool.get(in_s..in_e)? {
                cur = Self::trie_step_scratch(
                    scratch,
                    edge_head_base,
                    edge_base,
                    cur,
                    sym,
                    false,
                    r_u32,
                    &mut node_count,
                    &mut edge_count,
                )?;
            }
            let la_s = rule.lookahead_start as usize;
            let la_e = la_s.saturating_add(usize::from(rule.lookahead_len));
            for &sym in self.u16_pool.get(la_s..la_e)? {
                cur = Self::trie_step_scratch(
                    scratch,
                    edge_head_base,
                    edge_base,
                    cur,
                    sym,
                    true,
                    r_u32,
                    &mut node_count,
                    &mut edge_count,
                )?;
            }
            let toff = term_base.saturating_add(term_count.saturating_mul(2));
            let thead = term_head_base.saturating_add(cur);
            let prev_head = *scratch.get(thead)?;
            let term_pair = scratch.get_mut(toff..toff.saturating_add(2))?;
            term_pair.copy_from_slice(&[r_u32, prev_head]);
            *scratch.get_mut(thead)? = u32::try_from(term_count).ok()?;
            term_count = term_count.saturating_add(1);
        }

        let new_words = node_count
            .saturating_mul(3)
            .saturating_add(edge_count.saturating_mul(3))
            .saturating_add(term_count);
        let extra_bytes = new_words
            .saturating_mul(size_of::<u32>())
            .saturating_add(size_of::<PreparedSet>());
        if !self.fits_byte_budget_with(extra_bytes) {
            return None;
        }
        let base_node = u32::try_from(self.words.len()).ok()?;
        let _ = u32::try_from(self.words.len().saturating_add(new_words)).ok()?;
        self.words.resize(
            self.words
                .len()
                .saturating_add(node_count.saturating_mul(3)),
            0,
        );

        for n in 0..node_count {
            let term_start_idx = self.words.len();
            let term_start = u32::try_from(term_start_idx).ok()?;
            let mut t_ptr = *scratch.get(term_head_base.saturating_add(n))?;
            while t_ptr != u32::MAX {
                let toff = term_base.saturating_add((t_ptr as usize).saturating_mul(2));
                self.words.push(*scratch.get(toff)?);
                t_ptr = *scratch.get(toff.saturating_add(1))?;
            }
            let term_len = self.words.len().saturating_sub(term_start_idx);
            self.words.get_mut(term_start_idx..)?.reverse();
            let term_len_u16 = u16::try_from(term_len).ok()?;

            let edge_start_idx = self.words.len();
            let edge_start = u32::try_from(edge_start_idx).ok()?;
            let mut e_ptr = *scratch.get(edge_head_base.saturating_add(n))?;
            while e_ptr != u32::MAX {
                let eoff = edge_base.saturating_add((e_ptr as usize).saturating_mul(4));
                let &[sym_key, child_idx, first_rule, next_e] = scratch
                    .get(eoff..eoff.saturating_add(4))
                    .and_then(|sl| <[u32; 4]>::try_from(sl).ok())
                    .as_ref()?;
                let child_word = base_node.saturating_add(child_idx.saturating_mul(3));
                self.words.push(sym_key);
                self.words.push(child_word);
                self.words.push(first_rule);
                e_ptr = next_e;
            }
            let edge_len = self.words.len().saturating_sub(edge_start_idx) / 3;
            let edge_len_u16 = u16::try_from(edge_len).ok()?;
            // Insertion sort 3-word edge triples by key word [sym_is_la].
            for i in 1..edge_len {
                let mut j = i;
                while j > 0 {
                    let a = edge_start_idx.saturating_add(j.saturating_sub(1).saturating_mul(3));
                    let b = edge_start_idx.saturating_add(j.saturating_mul(3));
                    if self.words.get(a) <= self.words.get(b) {
                        break;
                    }
                    if let Some(pair) = self.words.get_mut(a..a.saturating_add(6)) {
                        let (left, right) = pair.split_at_mut(3);
                        left.swap_with_slice(right);
                    }
                    j = j.saturating_sub(1);
                }
            }

            let noff = (base_node as usize).saturating_add(n.saturating_mul(3));
            let node_words = self.words.get_mut(noff..noff.saturating_add(3))?;
            node_words.copy_from_slice(&[
                term_start,
                (u32::from(term_len_u16) << 16) | u32::from(edge_len_u16),
                edge_start,
            ]);
        }
        Some(base_node)
    }

    #[allow(clippy::too_many_arguments)]
    fn trie_step_scratch(
        scratch: &mut [u32],
        edge_head_base: usize,
        edge_base: usize,
        cur: usize,
        sym: u16,
        is_lookahead: bool,
        rule_idx: u32,
        node_count: &mut usize,
        edge_count: &mut usize,
    ) -> Option<usize> {
        let key = (u32::from(is_lookahead) << 16) | u32::from(sym);
        let ehead = edge_head_base.saturating_add(cur);
        let mut e_ptr = *scratch.get(ehead)?;
        while e_ptr != u32::MAX {
            let eoff = edge_base.saturating_add((e_ptr as usize).saturating_mul(4));
            if *scratch.get(eoff)? == key {
                let r_slot = scratch.get_mut(eoff.saturating_add(2))?;
                *r_slot = (*r_slot).min(rule_idx);
                return Some(*scratch.get(eoff.saturating_add(1))? as usize);
            }
            e_ptr = *scratch.get(eoff.saturating_add(3))?;
        }
        let next_node = u32::try_from(*node_count).ok()?;
        let new_e = u32::try_from(*edge_count).ok()?;
        let eoff = edge_base.saturating_add((*edge_count).saturating_mul(4));
        let prev_ehead = *scratch.get(ehead)?;
        scratch
            .get_mut(eoff..eoff.saturating_add(4))?
            .copy_from_slice(&[key, next_node, rule_idx, prev_ehead]);
        *scratch.get_mut(ehead)? = new_e;
        *node_count = node_count.saturating_add(1);
        *edge_count = edge_count.saturating_add(1);
        Some(next_node as usize)
    }

    #[inline]
    pub(crate) fn view_at(&self, set_idx: usize) -> Option<CompiledSetView<'_>> {
        let s = *self.sets.get(set_idx)?;
        let start = s.rules_start as usize;
        let end = start.saturating_add(s.rules_len as usize);
        Some(CompiledSetView {
            set: s,
            rules: self.rules.get(start..end)?,
            u16_pool: &self.u16_pool,
            words: &self.words,
        })
    }

    #[inline]
    pub(crate) fn find_set_index(
        &self,
        table: usize,
        lookup: usize,
        subtable: usize,
        set: usize,
    ) -> Option<usize> {
        let key = Key {
            table: u8::try_from(table).ok()?,
            lookup: u16::try_from(lookup).ok()?,
            subtable: u32::try_from(subtable).ok()?,
            set: u32::try_from(set).ok()?,
        };
        self.sets.binary_search_by(|s| s.key.cmp(&key)).ok()
    }

    #[cold]
    #[inline(never)]
    pub(crate) fn find_set_index_linear(
        &self,
        table: usize,
        lookup: usize,
        subtable: usize,
        set: usize,
    ) -> Option<usize> {
        let key = Key {
            table: u8::try_from(table).ok()?,
            lookup: u16::try_from(lookup).ok()?,
            subtable: u32::try_from(subtable).ok()?,
            set: u32::try_from(set).ok()?,
        };
        self.sets.iter().position(|s| s.key == key)
    }

    /// Compiled rules and trie view for `(table, lookup, subtable, set)`.
    #[inline]
    pub(crate) fn get_compiled(
        &self,
        table: usize,
        lookup: usize,
        subtable: usize,
        set: usize,
    ) -> Option<CompiledSetView<'_>> {
        let i = self.find_set_index(table, lookup, subtable, set)?;
        self.view_at(i)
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

    #[cfg(test)]
    pub(crate) fn trie_node_count(&self) -> usize {
        fn visit_node(view: &CompiledSetView<'_>, word_idx: u32, total: &mut usize) {
            let Some(node) = view.node(word_idx) else {
                return;
            };
            *total = total.saturating_add(1);
            for edge in view.node_edge_words(node).as_chunks::<3>().0 {
                visit_node(view, edge[1], total);
            }
        }
        let mut total = 0usize;
        for i in 0..self.sets.len() {
            if let Some(view) = self.view_at(i)
                && let Some(root) = view.set.root_node
            {
                visit_node(&view, root, &mut total);
            }
        }
        total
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
    if count == 0 {
        return;
    }
    let mut iter = initial.into_iter().peekable();
    if iter.peek().is_none() {
        return;
    }
    let start = out.len();
    visited.reset(count);
    for raw in iter {
        let idx = usize::from(raw);
        if visited.insert(idx) {
            out.push(idx);
        }
    }
    let mut head = start;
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

fn collect_reachable_lookups_any<'a, S, I>(
    layout: &Table<'a, S, I>,
    extension: u16,
    read_subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<S>,
    initial: &[LookupMap],
    visited: &mut VisitedLookups,
    out: &mut Vec<usize>,
    nested_of: impl Fn(&S, &mut dyn FnMut(u16) -> bool),
) {
    let start = out.len();
    let table_count = layout.lookup_count();
    if initial.is_empty() || table_count == 0 {
        return;
    }
    let cap = start.saturating_add(table_count.min(64).max(initial.len()));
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
            } else if let Some(raw_lookup) = layout
                .raw_lookup(lookup_idx)
                .filter(|l| l.extension_types_agree(extension))
            {
                for k in 0..raw_lookup.num_subtables() {
                    if let Some(sub_table) = read_subtable(&raw_lookup, k) {
                        visit(&sub_table);
                    }
                }
            }
        },
        nested_of,
    );
    if let Some(slice) = out.get_mut(start..) {
        slice.sort_unstable();
    }
}

#[derive(Default)]
struct TableCounts {
    sets: usize,
    rules: usize,
    u16s: usize,
    words: usize,
    max_scratch: usize,
}

fn count_set_sizes(set: &ChainRuleSet<'_>, out: &mut TableCounts) {
    out.sets = out.sets.saturating_add(1);
    let r_count = set.len();
    out.rules = out.rules.saturating_add(r_count);
    let mut set_syms = 0usize;
    for j in 0..r_count {
        let Ok(Some(rule)) = set.get(j) else {
            continue;
        };
        let bt = rule.backtrack.len();
        let inp = rule.input.len();
        let la = rule.lookahead.len();
        out.u16s = out
            .u16s
            .saturating_add(bt)
            .saturating_add(inp)
            .saturating_add(la);
        out.words = out.words.saturating_add(rule.lookups.len());
        set_syms = set_syms.saturating_add(inp).saturating_add(la);
    }
    if r_count > 4 {
        let max_nodes = set_syms.saturating_add(1);
        let trie_words = max_nodes
            .saturating_mul(3)
            .saturating_add(set_syms.saturating_mul(3))
            .saturating_add(r_count);
        out.words = out.words.saturating_add(trie_words);
        let scratch = max_nodes
            .saturating_mul(2)
            .saturating_add(r_count.saturating_mul(2))
            .saturating_add(set_syms.saturating_mul(4));
        out.max_scratch = out.max_scratch.max(scratch);
    }
}

fn count_table_any<'a, S, I>(
    layout: &Table<'a, S, I>,
    read_subtable: impl Fn(&sofel_font::read::layout::Lookup<'a>, usize) -> Option<S>,
    indices: &[usize],
    max_sets: usize,
    sets_of: impl Fn(&S) -> Option<ChainRuleSets<'a>>,
) -> TableCounts {
    let mut out = TableCounts::default();
    for &lookup in indices {
        if let Some(accel) = layout.lookup(lookup) {
            for sub in &accel.subtables {
                let Some(sets) = sets_of(&sub.table) else {
                    continue;
                };
                for index in 0..sets.len() {
                    if out.sets >= max_sets {
                        return out;
                    }
                    let Ok(Some(set)) = sets.get(index) else {
                        continue;
                    };
                    count_set_sizes(&set, &mut out);
                }
            }
        } else if let Some(raw_lookup) = layout.raw_lookup(lookup) {
            for k in 0..raw_lookup.num_subtables() {
                let Some(sub_table) = read_subtable(&raw_lookup, k) else {
                    continue;
                };
                let Some(sets) = sets_of(&sub_table) else {
                    continue;
                };
                for index in 0..sets.len() {
                    if out.sets >= max_sets {
                        return out;
                    }
                    let Ok(Some(set)) = sets.get(index) else {
                        continue;
                    };
                    count_set_sizes(&set, &mut out);
                }
            }
        }
    }
    out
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

#[allow(dead_code)]
fn _keep_chain_rule_import(_: ChainRule<'_>) {}
