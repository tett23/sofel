//! Preindexed `Coverage` entries for format 3/6 contextual subtables
//! (`SequenceContext`, `ChainedSequenceContext`) and `ReverseChainSingle`
//! (ADR 0243).
//!
//! Each `CoverageArray` slot in a reachable subtable is resolved once during
//! `ShapePlan::new` into a deduplicated table of [`CoverageBits`] (when the
//! glyph span is within `MAX_SPAN = 4096`), pre-parsed [`Coverage`] fallback,
//! or an empty marker for null/invalid/out-of-bounds offsets.

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use core::num::NonZeroU32;

use sofel_font::read::GlyphId;
use sofel_font::read::gpos::PosSubtable;
use sofel_font::read::gsub::SubstSubtable;
use sofel_font::read::layout::{ChainedSequenceContext, Coverage, CoverageArray, SequenceContext};

use super::Table;
use super::chain_rules::{VisitedLookups, collect_reachable_lookups, gpos_nested, gsub_nested};
use super::map::LookupMap;
use super::pair_index::CoverageBits;

/// Total bitset byte budget across unique `CoverageBits` entries in one plan.
pub(crate) const CONTEXT_BITS_BUDGET: usize = 256 * 1024;
/// Maximum unique `Coverage` entries indexed in one plan.
pub(crate) const MAX_UNIQUE_COVERAGES: usize = 16_384;
/// Maximum total coverage-array slots indexed in one plan.
pub(crate) const MAX_CONTEXT_SLOTS: usize = 262_144;

pub(crate) const ANCHOR_NONE: u8 = 0;
pub(crate) const ANCHOR_BT: u8 = 1;
pub(crate) const ANCHOR_IN: u8 = 2;
pub(crate) const ANCHOR_LA: u8 = 3;

/// Index of one preindexed subtable inside [`ContextCoverages`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ContextSubtableId(pub(crate) NonZeroU32);

#[derive(Clone, Copy, Debug)]
pub(crate) enum ContextSubtable {
    Sequence {
        start: u32,
        len: u32,
    },
    Chained {
        start: u32,
        bt_len: u16,
        in_len: u16,
        la_len: u16,
        anchor_part: u8,
        anchor_idx: u8,
    },
    ReverseChain {
        start: u32,
        bt_len: u32,
        la_len: u32,
    },
}

#[derive(Clone, Debug)]
enum CoverageEntry<'a> {
    Empty,
    Bits(CoverageBits),
    Table(Coverage<'a>),
}

impl CoverageEntry<'_> {
    #[inline]
    fn has(&self, glyph: GlyphId) -> bool {
        match self {
            Self::Empty => false,
            Self::Bits(bits) => bits.has(glyph),
            Self::Table(cov) => cov.get(glyph).is_some(),
        }
    }
}

/// Deduplicated `Coverage` index and flat slot table shared by a `ShapePlan`.
#[derive(Clone, Debug, Default)]
pub(crate) struct ContextCoverages<'a> {
    entries: Vec<CoverageEntry<'a>>,
    slots: Vec<u32>,
    subtables: Vec<ContextSubtable>,
}

impl<'a> ContextCoverages<'a> {
    /// Builds preindexed coverage slots for all format 3/6 contextual subtables
    /// and reverse chaining subtables reachable from `lookups` (`[GSUB, GPOS]`).
    pub(crate) fn prepare<I>(
        gsub: &mut Table<'a, SubstSubtable<'a>>,
        gpos: &mut Table<'a, PosSubtable<'a>, I>,
        lookups: [&[LookupMap]; 2],
    ) -> Self {
        Self::prepare_with_budget(gsub, gpos, lookups, CONTEXT_BITS_BUDGET)
    }

    pub(super) fn prepare_with_budget<I>(
        gsub: &mut Table<'a, SubstSubtable<'a>>,
        gpos: &mut Table<'a, PosSubtable<'a>, I>,
        lookups: [&[LookupMap]; 2],
        bits_budget: usize,
    ) -> Self {
        let [gsub_initial, gpos_initial] = lookups;
        let mut gsub_visited = VisitedLookups::default();
        let mut gpos_visited = VisitedLookups::default();
        let mut gsub_indices = Vec::new();
        let mut gpos_indices = Vec::new();
        collect_reachable_lookups(
            gsub,
            gsub_initial,
            &mut gsub_visited,
            &mut gsub_indices,
            gsub_nested,
        );
        collect_reachable_lookups(
            gpos,
            gpos_initial,
            &mut gpos_visited,
            &mut gpos_indices,
            gpos_nested,
        );

        let mut builder = Builder {
            entries: vec![CoverageEntry::Empty],
            slots: Vec::new(),
            subtables: Vec::new(),
            seen: BTreeMap::new(),
            budget: bits_budget,
        };

        for lookup_idx in gsub_indices {
            let Some(super::LookupSlot::Prepared(accel)) = gsub.lookups.get_mut(lookup_idx) else {
                continue;
            };
            for sub in &mut accel.subtables {
                match &sub.table {
                    SubstSubtable::Context(SequenceContext::Coverages { coverages, .. }) => {
                        sub.context = builder.add_sequence(*coverages);
                    }
                    SubstSubtable::ChainContext(ChainedSequenceContext::Coverages {
                        backtrack,
                        input,
                        lookahead,
                        ..
                    }) => {
                        sub.context = builder.add_chained(*backtrack, *input, *lookahead);
                    }
                    SubstSubtable::ReverseChainSingle {
                        backtrack,
                        lookahead,
                        ..
                    } => {
                        sub.context = builder.add_reverse_chain(*backtrack, *lookahead);
                    }
                    _ => {}
                }
            }
        }

        for lookup_idx in gpos_indices {
            let Some(super::LookupSlot::Prepared(accel)) = gpos.lookups.get_mut(lookup_idx) else {
                continue;
            };
            for sub in &mut accel.subtables {
                match &sub.table {
                    PosSubtable::Context(SequenceContext::Coverages { coverages, .. }) => {
                        sub.context = builder.add_sequence(*coverages);
                    }
                    PosSubtable::ChainContext(ChainedSequenceContext::Coverages {
                        backtrack,
                        input,
                        lookahead,
                        ..
                    }) => {
                        sub.context = builder.add_chained(*backtrack, *input, *lookahead);
                    }
                    _ => {}
                }
            }
        }

        ContextCoverages {
            entries: builder.entries,
            slots: builder.slots,
            subtables: builder.subtables,
        }
    }

    #[inline]
    pub(crate) fn covers(&self, slot: u32, glyph: GlyphId) -> bool {
        usize::try_from(slot)
            .ok()
            .and_then(|i| self.entries.get(i))
            .is_some_and(|entry| entry.has(glyph))
    }

    #[inline]
    fn subtable(&self, id: ContextSubtableId) -> Option<ContextSubtable> {
        let index = usize::try_from(id.0.get()).ok()?.checked_sub(1)?;
        self.subtables.get(index).copied()
    }

    #[inline]
    fn slice(&self, start: u32, len: u32) -> Option<&[u32]> {
        let start = usize::try_from(start).ok()?;
        let len = usize::try_from(len).ok()?;
        let end = start.checked_add(len)?;
        self.slots.get(start..end)
    }

    #[inline]
    pub(crate) fn sequence(&self, id: ContextSubtableId) -> Option<&[u32]> {
        let ContextSubtable::Sequence { start, len } = self.subtable(id)? else {
            return None;
        };
        self.slice(start, len)
    }

    #[inline]
    pub(crate) fn chained(&self, id: ContextSubtableId) -> Option<(&[u32], &[u32], &[u32])> {
        let ContextSubtable::Chained {
            start,
            bt_len,
            in_len,
            la_len,
            ..
        } = self.subtable(id)?
        else {
            return None;
        };
        let bt_len = u32::from(bt_len);
        let in_len = u32::from(in_len);
        let la_len = u32::from(la_len);
        let bt = self.slice(start, bt_len)?;
        let in_start = start.checked_add(bt_len)?;
        let in_slots = self.slice(in_start, in_len)?;
        let la_start = in_start.checked_add(in_len)?;
        let la = self.slice(la_start, la_len)?;
        Some((bt, in_slots, la))
    }

    #[inline]
    pub(crate) fn reverse_chain(&self, id: ContextSubtableId) -> Option<(&[u32], &[u32])> {
        let ContextSubtable::ReverseChain {
            start,
            bt_len,
            la_len,
        } = self.subtable(id)?
        else {
            return None;
        };
        let bt = self.slice(start, bt_len)?;
        let la_start = start.checked_add(bt_len)?;
        let la = self.slice(la_start, la_len)?;
        Some((bt, la))
    }

    #[cfg(test)]
    pub(super) fn slot_is_bits(&self, slot: u32) -> bool {
        usize::try_from(slot)
            .ok()
            .and_then(|i| self.entries.get(i))
            .is_some_and(|e| matches!(e, CoverageEntry::Bits(_)))
    }

    #[cfg(test)]
    pub(super) fn slot_is_table(&self, slot: u32) -> bool {
        usize::try_from(slot)
            .ok()
            .and_then(|i| self.entries.get(i))
            .is_some_and(|e| matches!(e, CoverageEntry::Table(_)))
    }

    #[cfg(test)]
    pub(super) fn slot_is_empty(&self, slot: u32) -> bool {
        usize::try_from(slot)
            .ok()
            .and_then(|i| self.entries.get(i))
            .is_some_and(|e| matches!(e, CoverageEntry::Empty))
    }

    #[cfg(test)]
    pub(super) fn unique_count(&self) -> usize {
        self.entries.len()
    }
}

struct Builder<'a> {
    entries: Vec<CoverageEntry<'a>>,
    slots: Vec<u32>,
    subtables: Vec<ContextSubtable>,
    seen: BTreeMap<(usize, usize), u32>,
    budget: usize,
}

impl<'a> Builder<'a> {
    fn push_array(&mut self, array: CoverageArray<'a>) -> Option<u32> {
        let len = array.len();
        if self
            .slots
            .len()
            .checked_add(len)
            .is_none_or(|total| total > MAX_CONTEXT_SLOTS)
        {
            return None;
        }
        for i in 0..len {
            let Ok(Some(cov)) = array.get(i) else {
                self.slots.push(0);
                continue;
            };
            if cov.num_records() == 0 {
                self.slots.push(0);
                continue;
            }
            let key = (cov.data().as_ptr().addr(), cov.data().len());
            let entry_idx = if let Some(&existing) = self.seen.get(&key) {
                existing
            } else {
                if self.entries.len() >= MAX_UNIQUE_COVERAGES {
                    return None;
                }
                let idx = u32::try_from(self.entries.len()).ok()?;
                let entry = match CoverageBits::new_all(&cov, &mut self.budget) {
                    Some(bits) => CoverageEntry::Bits(bits),
                    None => CoverageEntry::Table(cov),
                };
                self.entries.push(entry);
                self.seen.insert(key, idx);
                idx
            };
            self.slots.push(entry_idx);
        }
        u32::try_from(len).ok()
    }

    fn push_subtable(&mut self, sub: ContextSubtable) -> Option<ContextSubtableId> {
        let next = self.subtables.len().checked_add(1)?;
        let id = u32::try_from(next).ok().and_then(NonZeroU32::new)?;
        self.subtables.push(sub);
        Some(ContextSubtableId(id))
    }

    fn add_sequence(&mut self, coverages: CoverageArray<'a>) -> Option<ContextSubtableId> {
        let start_usize = self.slots.len();
        let start = u32::try_from(start_usize).ok()?;
        let Some(len) = self.push_array(coverages) else {
            self.slots.truncate(start_usize);
            return None;
        };
        let id = self.push_subtable(ContextSubtable::Sequence { start, len });
        if id.is_none() {
            self.slots.truncate(start_usize);
        }
        id
    }

    fn add_chained(
        &mut self,
        backtrack: CoverageArray<'a>,
        input: CoverageArray<'a>,
        lookahead: CoverageArray<'a>,
    ) -> Option<ContextSubtableId> {
        let start_usize = self.slots.len();
        let start = u32::try_from(start_usize).ok()?;
        let Some(bt_len) = self
            .push_array(backtrack)
            .and_then(|v| u16::try_from(v).ok())
        else {
            self.slots.truncate(start_usize);
            return None;
        };
        let Some(in_len) = self.push_array(input).and_then(|v| u16::try_from(v).ok()) else {
            self.slots.truncate(start_usize);
            return None;
        };
        let Some(la_len) = self
            .push_array(lookahead)
            .and_then(|v| u16::try_from(v).ok())
        else {
            self.slots.truncate(start_usize);
            return None;
        };
        let id = self.push_subtable(ContextSubtable::Chained {
            start,
            bt_len,
            in_len,
            la_len,
            anchor_part: ANCHOR_NONE,
            anchor_idx: 0,
        });
        if id.is_none() {
            self.slots.truncate(start_usize);
        }
        id
    }

    fn add_reverse_chain(
        &mut self,
        backtrack: CoverageArray<'a>,
        lookahead: CoverageArray<'a>,
    ) -> Option<ContextSubtableId> {
        let start_usize = self.slots.len();
        let start = u32::try_from(start_usize).ok()?;
        let Some(bt_len) = self.push_array(backtrack) else {
            self.slots.truncate(start_usize);
            return None;
        };
        let Some(la_len) = self.push_array(lookahead) else {
            self.slots.truncate(start_usize);
            return None;
        };
        let id = self.push_subtable(ContextSubtable::ReverseChain {
            start,
            bt_len,
            la_len,
        });
        if id.is_none() {
            self.slots.truncate(start_usize);
        }
        id
    }
}
