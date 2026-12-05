//! Bounded, borrowed chain rule views for an explicitly prepared plan.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use sofel_font::read::gpos::PosSubtable;
use sofel_font::read::gsub::SubstSubtable;
use sofel_font::read::layout::{ChainRule, ChainRuleSets, ChainedSequenceContext};

use super::{GPOS, GSUB, Layout, map};

/// Borrowed, readable chained rules selected by the plan's final lookup map.
/// The subtable key is its source byte position in the borrowed font data.
pub(crate) type PreparedKey = (usize, usize, usize, usize);
type PreparedRange = (usize, usize, usize);

#[derive(Clone, Debug, Default)]
pub(crate) struct PreparedChainRules<'a> {
    ranges: BTreeMap<PreparedKey, PreparedRange>,
    rules: Vec<ChainRule<'a>>,
    /// Reused only while building; extension aliases can name the same set.
    shared: BTreeMap<PreparedKey, PreparedRange>,
}

impl<'a> PreparedChainRules<'a> {
    const LIMIT: usize = 32_768;

    pub(crate) fn new(layout: &Layout<'a>, map: &map::Map) -> Self {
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
                        for subtable in &lookup.subtables {
                            if let SubstSubtable::ChainContext(context) = &subtable.table {
                                result.prepare_context(table, lookup_index, context);
                            }
                        }
                    }
                } else if let Some(lookup) = layout.gpos.lookup(lookup_index) {
                    for subtable in &lookup.subtables {
                        if let PosSubtable::ChainContext(context) = &subtable.table {
                            result.prepare_context(table, lookup_index, context);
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
        context: &ChainedSequenceContext<'a>,
    ) {
        let sets = match context {
            ChainedSequenceContext::Glyphs { rule_sets, .. }
            | ChainedSequenceContext::Classes { rule_sets, .. } => rule_sets,
            ChainedSequenceContext::Coverages { .. } => return,
        };
        let subtable = sets.data().as_ptr().addr();
        for set in 0..sets.len() {
            self.prepare_set((table, lookup, subtable, set), sets, set, Self::LIMIT);
        }
    }

    fn prepare_set(
        &mut self,
        key: PreparedKey,
        sets: &ChainRuleSets<'a>,
        index: usize,
        limit: usize,
    ) {
        let Ok(Some(set)) = sets.get(index) else {
            return;
        };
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
                self.rules.push(rule);
            }
        }
        let count = self.rules.len().saturating_sub(start);
        let range = (start, count, set.len());
        self.ranges.insert(key, range);
        self.shared.insert(identity, range);
    }

    pub(crate) fn get(&self, key: PreparedKey) -> Option<(&[ChainRule<'a>], usize)> {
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
                .saturating_mul(core::mem::size_of::<ChainRule<'a>>()),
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
    use crate::layout::{Digest, Gdef, LookupAccel, Sub, Table};
    use alloc::vec;
    use sofel_font::{Font, read::Tag};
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
            .filter_map(|i| rule_sets.get(0).unwrap().unwrap().get(i).ok().flatten())
            .collect();
        let view = |r: &ChainRule<'_>| {
            (
                r.backtrack.data().as_ptr(),
                r.input.data().as_ptr(),
                r.lookahead.data().as_ptr(),
                r.lookups.data().as_ptr(),
            )
        };
        assert_eq!(
            rules.iter().map(view).collect::<Vec<_>>(),
            expected.iter().map(view).collect::<Vec<_>>()
        );
        assert!(prepared.get((GSUB, 3, 0, 0)).is_none());
        let huge = sets(1, None);
        let ChainedSequenceContext::Glyphs { rule_sets, .. } =
            ChainedSequenceContext::new(&huge).unwrap()
        else {
            panic!()
        };
        prepared.prepare_set((GPOS, 2, 0, 0), &rule_sets, 0, 5);
        assert_eq!(prepared.get((GPOS, 2, 0, 0)).unwrap().0.len(), 1);
        prepared.prepare_set((GPOS, 2, 1, 0), &rule_sets, 0, 5);
        assert_eq!(prepared.get((GPOS, 2, 1, 0)).unwrap().0.len(), 1);
        let distinct = sets(2, None);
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
        assert_eq!(prepared.get((GSUB, 0, 0, 0)).unwrap().1, 0);
        assert_eq!(prepared.get((GSUB, 0, 1, 0)).unwrap().1, 4);
        assert_eq!(prepared.get((GSUB, 0, 1, 0)).unwrap().0.len(), 4);
        assert!(prepared.get((GSUB, 0, 2, 0)).is_none());
    }

    #[test]
    fn adr0123_i3_only_selected_lookup_and_distinct_subtables_are_prepared() {
        let a = sets(1, None);
        let b = sets(2, None);
        let c = sets(3, None);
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
        assert_eq!(
            prepared
                .get((GSUB, 1, b.as_ptr().addr(), 0))
                .unwrap()
                .0
                .len(),
            2
        );
        assert_eq!(
            prepared
                .get((GSUB, 1, c.as_ptr().addr(), 0))
                .unwrap()
                .0
                .len(),
            3
        );
        assert_eq!(
            prepared
                .get((GPOS, 0, a.as_ptr().addr(), 0))
                .unwrap()
                .0
                .len(),
            1
        );
        assert_eq!(prepared.stats().1, 6);
    }

    #[test]
    fn adr0123_i1_same_set_bytes_with_different_offset_width_do_not_alias() {
        let mut data = vec![0u8; 96];
        data[0..2].copy_from_slice(&1u16.to_be_bytes());
        data[4..6].copy_from_slice(&1u16.to_be_bytes());
        data[6..8].copy_from_slice(&64u16.to_be_bytes());
        data[16..18].copy_from_slice(&5u16.to_be_bytes());
        data[34..36].copy_from_slice(&1u16.to_be_bytes());
        data[36..39].copy_from_slice(&[0, 0, 48]);
        data[64..66].copy_from_slice(&1u16.to_be_bytes());
        data[66..69].copy_from_slice(&[0, 0, 9]);
        data[73..81].copy_from_slice(&[0, 0, 0, 1, 0, 0, 0, 0]);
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
        let plan = crate::plan::ShapePlan::new(font.default_instance(), props, &[])
            .with_prepared_chain_rules();
        std::eprintln!(
            "prepared chain rules (sets, rules, arena bytes): {:?}",
            plan.prepared_chain_rules.as_ref().unwrap().stats()
        );
    }
}
