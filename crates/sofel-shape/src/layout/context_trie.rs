//! Lazy 2D flat lookup tables (`AB1a`) and forward-only decision tries (`AB1b`)
//! for `Chain2` (`ChainedSequenceContext::Classes`) rule sets (root ADR 0501).

use alloc::vec::Vec;
use core::mem::size_of;

use sofel_font::read::GlyphId;
use sofel_font::read::layout::ChainRuleSet;

use super::pair_index::ClassValues;

/// Memory budget for compiled `AB1` tables and tries (`luts`, `lut_cells`,
/// `tries`, `nodes`, `edges`, `rules`; excludes `slots`) in `LazyLayoutCache` (1 MiB).
pub(crate) const MAX_AB1_BYTES: usize = 1024 * 1024;
/// Maximum slot entries across all subtable set maps.
pub(crate) const MAX_AB1_SLOTS: usize = 65_536;
/// Maximum rule sets indexed in one subtable's direct slot table.
pub(crate) const MAX_AB1_SETS_PER_SUBTABLE: usize = 8192;
/// Maximum cells in one 2D flat lookup table (`AB1a`).
const MAX_LUT2D_CELLS: usize = 4096;
/// Minimum rule count to dispatch `Chain2` via `AB1` and compile `AB1a` 2D LUTs.
pub(crate) const MIN_DISPATCH_RULES: u32 = 8;
/// Minimum rule count for `AB1b` forward-only `Chain2` decision trie compilation.
pub(crate) const MIN_FORE_TRIE_RULES: usize = 65;
/// Minimum rule count for `AB1a` 2D flat LUT compilation.
const MIN_LUT2D_RULES: usize = MIN_DISPATCH_RULES as usize;
/// Maximum context depth per forward axis in `Ab1Trie` (matches `PACKED_FORE_CAP`).
pub(crate) const AB1_CAP: usize = 16;

/// `LazySubtableCache::ab1_len` sentinel disabling `AB1` for an oversized subtable.
pub(crate) const AB1_DISABLED: u32 = u32::MAX;
/// Slot value indicating the `(subtable, set)` was checked and is not eligible for `AB1`.
pub(crate) const AB1_UNSUPPORTED: u32 = u32::MAX;
const AB1_TAG_MASK: u32 = 0xC000_0000;
pub(crate) const AB1_TAG_LUT: u32 = 0x4000_0000;
pub(crate) const AB1_TAG_TRIE: u32 = 0x8000_0000;

/// Minimum hits on a cold (`shape_count == 0`) run before compiling `AB1`.
pub(crate) const AB1_COLD_COMPILE_HITS: u32 = 4;

pub(crate) const AXIS_NONE: u8 = 0;
pub(crate) const AXIS_IN: u8 = 2;
pub(crate) const AXIS_LA: u8 = 3;
pub(crate) const TRIE_LEAF_BIT: u32 = 0x8000_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lut2dKind {
    /// Uniform `(bt=1, in=0, la=1)`: axis A is `bt[0]`, axis B is `la[0]`.
    Bt1La1,
    /// Uniform `(bt=0, in=0, la=2)`: axis A is `la[0]`, axis B is `la[1]`.
    La2,
    /// Uniform `(bt=2, in=0, la=0)`: axis A is `bt[0]`, axis B is `bt[1]`.
    Bt2,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ab1Rule {
    pub(crate) rec_off: u32,
    pub(crate) rec_bytes: u16,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ab1Lut2d {
    pub(crate) kind: Lut2dKind,
    pub(crate) a_cd_idx: Option<u16>,
    pub(crate) b_cd_idx: Option<u16>,
    pub(crate) a_len: u16,
    pub(crate) b_len: u16,
    pub(crate) cells_start: u32,
    pub(crate) rules_start: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ab1Node {
    pub(crate) edge_start: u32,
    pub(crate) edge_len: u16,
    pub(crate) min_term: u16,
    pub(crate) fallback_node: u32,
    pub(crate) min_rule: u16,
    pub(crate) axis: u8,
    pub(crate) step: u8,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ab1Edge {
    pub(crate) sym: u16,
    pub(crate) min_rule: u16,
    pub(crate) child: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Ab1Trie {
    pub(crate) in_cd_idx: Option<u16>,
    pub(crate) la_cd_idx: Option<u16>,
    pub(crate) root: u32,
    pub(crate) rules_start: u32,
    pub(crate) has_in: bool,
}

#[derive(Clone, Copy)]
struct BuildRuleSpan {
    in_start: u32,
    in_len: u8,
    la_start: u32,
    la_len: u8,
}

/// Buffer-owned cache of lazy 2D flat LUTs and decision tries for contextual rule sets.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ab1Cache {
    pub(crate) slots: Vec<u32>,
    pub(crate) luts: Vec<Ab1Lut2d>,
    pub(crate) lut_cells: Vec<u16>,
    pub(crate) tries: Vec<Ab1Trie>,
    pub(crate) nodes: Vec<Ab1Node>,
    pub(crate) edges: Vec<Ab1Edge>,
    pub(crate) rules: Vec<Ab1Rule>,
    pub(crate) bytes_used: usize,
}

impl Ab1Cache {
    pub(crate) fn clear(&mut self) {
        self.slots.clear();
        self.luts.clear();
        self.lut_cells.clear();
        self.tries.clear();
        self.nodes.clear();
        self.edges.clear();
        self.rules.clear();
        self.bytes_used = 0;
    }

    #[inline(always)]
    pub(crate) fn decode_slot(val: u32) -> Ab1SlotState {
        match val & AB1_TAG_MASK {
            AB1_TAG_LUT => Ab1SlotState::Lut(val & !AB1_TAG_MASK),
            AB1_TAG_TRIE => Ab1SlotState::Trie(val & !AB1_TAG_MASK),
            _ if val == AB1_UNSUPPORTED => Ab1SlotState::Unsupported,
            _ => Ab1SlotState::Pending,
        }
    }

    fn record_slice(raw_bytes: Option<&[u8]>, rec_data: &[u8]) -> Option<(u32, u16)> {
        if rec_data.is_empty() {
            return Some((0, 0));
        }
        let b = raw_bytes?;
        let off = rec_data.as_ptr().addr().checked_sub(b.as_ptr().addr())?;
        if off
            .checked_add(rec_data.len())
            .is_none_or(|end| end > b.len())
        {
            return None;
        }
        Some((
            u32::try_from(off).ok()?,
            u16::try_from(rec_data.len()).ok()?,
        ))
    }

    pub(crate) fn try_compile_chain_lut2d(
        &mut self,
        raw_bytes: Option<&[u8]>,
        set: &ChainRuleSet<'_>,
        bt_cd_idx: Option<u16>,
        bt_empty: bool,
        la_cd_idx: Option<u16>,
        la_empty: bool,
    ) -> Option<u32> {
        let n = set.len();
        if n < MIN_LUT2D_RULES || n >= usize::from(u16::MAX) {
            return None;
        }
        let first = set.get(0).ok()??;
        let kind = match (
            first.backtrack.len(),
            first.input.len(),
            first.lookahead.len(),
        ) {
            (1, 0, 1) => Lut2dKind::Bt1La1,
            (0, 0, 2) => Lut2dKind::La2,
            (2, 0, 0) => Lut2dKind::Bt2,
            _ => return None,
        };
        let (a_cd_idx, b_cd_idx) = match kind {
            Lut2dKind::Bt1La1 => {
                if (!bt_empty && bt_cd_idx.is_none()) || (!la_empty && la_cd_idx.is_none()) {
                    return None;
                }
                (bt_cd_idx, la_cd_idx)
            }
            Lut2dKind::La2 => {
                if !la_empty && la_cd_idx.is_none() {
                    return None;
                }
                (la_cd_idx, la_cd_idx)
            }
            Lut2dKind::Bt2 => {
                if !bt_empty && bt_cd_idx.is_none() {
                    return None;
                }
                (bt_cd_idx, bt_cd_idx)
            }
        };

        let mut max_a = 0u16;
        let mut max_b = 0u16;
        for i in 0..n {
            let rule = set.get(i).ok()??;
            let (a, b) = match kind {
                Lut2dKind::Bt1La1 => {
                    if rule.backtrack.len() != 1
                        || !rule.input.is_empty()
                        || rule.lookahead.len() != 1
                    {
                        return None;
                    }
                    (
                        u16::try_from(rule.backtrack.get(0)?).ok()?,
                        u16::try_from(rule.lookahead.get(0)?).ok()?,
                    )
                }
                Lut2dKind::La2 => {
                    if !rule.backtrack.is_empty()
                        || !rule.input.is_empty()
                        || rule.lookahead.len() != 2
                    {
                        return None;
                    }
                    (
                        u16::try_from(rule.lookahead.get(0)?).ok()?,
                        u16::try_from(rule.lookahead.get(1)?).ok()?,
                    )
                }
                Lut2dKind::Bt2 => {
                    if rule.backtrack.len() != 2
                        || !rule.input.is_empty()
                        || !rule.lookahead.is_empty()
                    {
                        return None;
                    }
                    (
                        u16::try_from(rule.backtrack.get(0)?).ok()?,
                        u16::try_from(rule.backtrack.get(1)?).ok()?,
                    )
                }
            };
            max_a = max_a.max(a);
            max_b = max_b.max(b);
        }

        let a_len = usize::from(max_a).checked_add(1)?;
        let b_len = usize::from(max_b).checked_add(1)?;
        let cells_len = a_len.checked_mul(b_len)?;
        if cells_len > MAX_LUT2D_CELLS {
            return None;
        }
        let extra_bytes = size_of::<Ab1Lut2d>()
            .saturating_add(cells_len.saturating_mul(size_of::<u16>()))
            .saturating_add(n.saturating_mul(size_of::<Ab1Rule>()));
        if self.bytes_used.saturating_add(extra_bytes) > MAX_AB1_BYTES {
            return None;
        }

        let cells_start = self.lut_cells.len();
        let rules_start = self.rules.len();
        let cells_start_u32 = u32::try_from(cells_start).ok()?;
        let rules_start_u32 = u32::try_from(rules_start).ok()?;
        let a_len_u16 = u16::try_from(a_len).ok()?;
        let b_len_u16 = u16::try_from(b_len).ok()?;

        self.lut_cells
            .resize(cells_start.saturating_add(cells_len), u16::MAX);
        self.rules.reserve(n);

        for i in 0..n {
            let Some(rule) = set.get(i).ok().flatten() else {
                self.lut_cells.truncate(cells_start);
                self.rules.truncate(rules_start);
                return None;
            };
            let (a, b) = match kind {
                Lut2dKind::Bt1La1 => (
                    rule.backtrack.get(0).unwrap_or(0) as usize,
                    rule.lookahead.get(0).unwrap_or(0) as usize,
                ),
                Lut2dKind::La2 => (
                    rule.lookahead.get(0).unwrap_or(0) as usize,
                    rule.lookahead.get(1).unwrap_or(0) as usize,
                ),
                Lut2dKind::Bt2 => (
                    rule.backtrack.get(0).unwrap_or(0) as usize,
                    rule.backtrack.get(1).unwrap_or(0) as usize,
                ),
            };
            let cell_idx = cells_start.saturating_add(a.saturating_mul(b_len).saturating_add(b));
            if let Some(cell) = self.lut_cells.get_mut(cell_idx)
                && *cell == u16::MAX
                && let Ok(rule_u16) = u16::try_from(i)
            {
                *cell = rule_u16;
            }
            let Some((rec_off, rec_bytes)) = Self::record_slice(raw_bytes, rule.lookups.data())
            else {
                self.lut_cells.truncate(cells_start);
                self.rules.truncate(rules_start);
                return None;
            };
            self.rules.push(Ab1Rule { rec_off, rec_bytes });
        }

        let lut_idx = self.luts.len();
        let lut_idx_u32 = u32::try_from(lut_idx).ok()?;
        if (lut_idx_u32 & AB1_TAG_MASK) != 0 {
            self.lut_cells.truncate(cells_start);
            self.rules.truncate(rules_start);
            return None;
        }
        self.luts.push(Ab1Lut2d {
            kind,
            a_cd_idx,
            b_cd_idx,
            a_len: a_len_u16,
            b_len: b_len_u16,
            cells_start: cells_start_u32,
            rules_start: rules_start_u32,
        });
        self.bytes_used = self.bytes_used.saturating_add(extra_bytes);
        Some(AB1_TAG_LUT | lut_idx_u32)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_compile_chain_fore_trie(
        &mut self,
        raw_bytes: Option<&[u8]>,
        set: &ChainRuleSet<'_>,
        in_cd_idx: Option<u16>,
        in_empty: bool,
        la_cd_idx: Option<u16>,
        la_empty: bool,
        min_rules: usize,
    ) -> Option<u32> {
        let n = set.len();
        if n < min_rules || n >= usize::from(u16::MAX) {
            return None;
        }
        let rules_start = self.rules.len();
        let mut syms = Vec::new();
        let mut spans = Vec::with_capacity(n);
        let mut has_in = false;
        let mut max_fore = 0usize;
        for i in 0..n {
            let Some(rule) = set.get(i).ok().flatten() else {
                self.rules.truncate(rules_start);
                return None;
            };
            let in_len = rule.input.len();
            let la_len = rule.lookahead.len();
            if !rule.backtrack.is_empty() || in_len > AB1_CAP || la_len > AB1_CAP {
                self.rules.truncate(rules_start);
                return None;
            }
            if in_len > 0 {
                has_in = true;
                if !in_empty && in_cd_idx.is_none() {
                    self.rules.truncate(rules_start);
                    return None;
                }
            }
            if la_len > 0 && !la_empty && la_cd_idx.is_none() {
                self.rules.truncate(rules_start);
                return None;
            }
            max_fore = max_fore.max(in_len.saturating_add(la_len));

            let Ok(in_start) = u32::try_from(syms.len()) else {
                self.rules.truncate(rules_start);
                return None;
            };
            for v in rule.input.iter() {
                let Ok(v16) = u16::try_from(v) else {
                    self.rules.truncate(rules_start);
                    return None;
                };
                syms.push(v16);
            }
            let Ok(la_start) = u32::try_from(syms.len()) else {
                self.rules.truncate(rules_start);
                return None;
            };
            for v in rule.lookahead.iter() {
                let Ok(v16) = u16::try_from(v) else {
                    self.rules.truncate(rules_start);
                    return None;
                };
                syms.push(v16);
            }
            let Some((rec_off, rec_bytes)) = Self::record_slice(raw_bytes, rule.lookups.data())
            else {
                self.rules.truncate(rules_start);
                return None;
            };
            let in_u8 = u8::try_from(in_len).unwrap_or(u8::MAX);
            let la_u8 = u8::try_from(la_len).unwrap_or(u8::MAX);
            self.rules.push(Ab1Rule { rec_off, rec_bytes });
            spans.push(BuildRuleSpan {
                in_start,
                in_len: in_u8,
                la_start,
                la_len: la_u8,
            });
        }
        if max_fore < 2 {
            self.rules.truncate(rules_start);
            return None;
        }
        self.finish_compile_trie(rules_start, spans, syms, in_cd_idx, la_cd_idx, has_in)
    }

    fn finish_compile_trie(
        &mut self,
        rules_start: usize,
        spans: Vec<BuildRuleSpan>,
        syms: Vec<u16>,
        in_cd_idx: Option<u16>,
        la_cd_idx: Option<u16>,
        has_in: bool,
    ) -> Option<u32> {
        let nodes_start = self.nodes.len();
        let edges_start = self.edges.len();
        let rules_count = self.rules.len().saturating_sub(rules_start);
        let initial_indices: Vec<u16> = (0..rules_count)
            .filter_map(|i| u16::try_from(i).ok())
            .collect();
        if initial_indices.len() != rules_count {
            self.rules.truncate(rules_start);
            return None;
        }
        let max_bytes_left = MAX_AB1_BYTES
            .saturating_sub(self.bytes_used)
            .saturating_sub(size_of::<Ab1Trie>())
            .saturating_sub(rules_count.saturating_mul(size_of::<Ab1Rule>()));
        let Ok(root) = self.build_trie_node(
            &spans,
            &syms,
            &initial_indices,
            0,
            0,
            nodes_start,
            edges_start,
            max_bytes_left,
        ) else {
            self.nodes.truncate(nodes_start);
            self.edges.truncate(edges_start);
            self.rules.truncate(rules_start);
            return None;
        };
        let extra_bytes = size_of::<Ab1Trie>()
            .saturating_add(rules_count.saturating_mul(size_of::<Ab1Rule>()))
            .saturating_add(
                self.nodes
                    .len()
                    .saturating_sub(nodes_start)
                    .saturating_mul(size_of::<Ab1Node>()),
            )
            .saturating_add(
                self.edges
                    .len()
                    .saturating_sub(edges_start)
                    .saturating_mul(size_of::<Ab1Edge>()),
            );
        if self.bytes_used.saturating_add(extra_bytes) > MAX_AB1_BYTES {
            self.nodes.truncate(nodes_start);
            self.edges.truncate(edges_start);
            self.rules.truncate(rules_start);
            return None;
        }
        let trie_idx = self.tries.len();
        let Ok(trie_idx_u32) = u32::try_from(trie_idx) else {
            self.nodes.truncate(nodes_start);
            self.edges.truncate(edges_start);
            self.rules.truncate(rules_start);
            return None;
        };
        if (trie_idx_u32 & AB1_TAG_MASK) != 0 {
            self.nodes.truncate(nodes_start);
            self.edges.truncate(edges_start);
            self.rules.truncate(rules_start);
            return None;
        }
        let Ok(rules_start_u32) = u32::try_from(rules_start) else {
            self.nodes.truncate(nodes_start);
            self.edges.truncate(edges_start);
            self.rules.truncate(rules_start);
            return None;
        };
        self.tries.push(Ab1Trie {
            in_cd_idx,
            la_cd_idx,
            root,
            rules_start: rules_start_u32,
            has_in,
        });
        self.bytes_used = self.bytes_used.saturating_add(extra_bytes);
        Some(AB1_TAG_TRIE | trie_idx_u32)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_trie_node(
        &mut self,
        spans: &[BuildRuleSpan],
        syms: &[u16],
        rule_indices: &[u16],
        in_done: u8,
        la_done: u8,
        nodes_start: usize,
        edges_start: usize,
        max_bytes_left: usize,
    ) -> Result<u32, ()> {
        let min_rule = *rule_indices.first().ok_or(())?;
        let mut min_term = u16::MAX;
        let mut rem = Vec::new();
        for &ri in rule_indices {
            let sp = spans.get(usize::from(ri)).ok_or(())?;
            if sp.in_len == in_done && sp.la_len == la_done {
                if min_term == u16::MAX {
                    min_term = ri;
                }
            } else {
                rem.push(ri);
            }
        }
        if rem.is_empty() {
            return Ok(TRIE_LEAF_BIT | u32::from(min_term));
        }

        let used_so_far = self
            .nodes
            .len()
            .saturating_sub(nodes_start)
            .saturating_mul(size_of::<Ab1Node>())
            .saturating_add(
                self.edges
                    .len()
                    .saturating_sub(edges_start)
                    .saturating_mul(size_of::<Ab1Edge>()),
            );
        if used_so_far.saturating_add(size_of::<Ab1Node>()) > max_bytes_left {
            return Err(());
        }

        let mut in_cov = 0usize;
        let mut la_cov = 0usize;
        for &ri in &rem {
            let sp = spans.get(usize::from(ri)).ok_or(())?;
            if sp.in_len > in_done {
                in_cov = in_cov.saturating_add(1);
            } else if sp.la_len > la_done {
                la_cov = la_cov.saturating_add(1);
            }
        }

        let count_distinct = |axis: u8| -> usize {
            let mut vals = Vec::with_capacity(rem.len());
            for &ri in &rem {
                let Some(sp) = spans.get(usize::from(ri)) else {
                    continue;
                };
                let v = match axis {
                    AXIS_IN if sp.in_len > in_done => syms
                        .get((sp.in_start as usize).saturating_add(usize::from(in_done)))
                        .copied(),
                    AXIS_LA if sp.in_len == in_done && sp.la_len > la_done => syms
                        .get((sp.la_start as usize).saturating_add(usize::from(la_done)))
                        .copied(),
                    _ => None,
                };
                if let Some(s) = v {
                    vals.push(s);
                }
            }
            vals.sort_unstable();
            vals.dedup();
            vals.len()
        };

        let mut best_axis = AXIS_NONE;
        let mut best_score = (0usize, 0usize, 0u8);
        for (axis, cov, tie) in [(AXIS_IN, in_cov, 2u8), (AXIS_LA, la_cov, 1u8)] {
            if cov == 0 {
                continue;
            }
            let distinct = count_distinct(axis);
            let all_cov = usize::from(cov == rem.len());
            let score = (
                all_cov,
                distinct.saturating_mul(1024).saturating_add(cov),
                tie,
            );
            if score > best_score {
                best_score = score;
                best_axis = axis;
            }
        }
        if best_axis == AXIS_NONE {
            return Err(());
        }

        let step = match best_axis {
            AXIS_IN => in_done,
            AXIS_LA => la_done,
            _ => return Err(()),
        };

        let mut pairs: Vec<(u16, u16)> = Vec::new();
        let mut unconstrained: Vec<u16> = Vec::new();
        for &ri in &rem {
            let sp = spans.get(usize::from(ri)).ok_or(())?;
            let sym_opt = match best_axis {
                AXIS_IN if sp.in_len > in_done => syms
                    .get((sp.in_start as usize).saturating_add(usize::from(in_done)))
                    .copied(),
                AXIS_LA if sp.in_len == in_done && sp.la_len > la_done => syms
                    .get((sp.la_start as usize).saturating_add(usize::from(la_done)))
                    .copied(),
                _ => None,
            };
            match sym_opt {
                Some(sym) => pairs.push((sym, ri)),
                None => unconstrained.push(ri),
            }
        }
        pairs.sort_by_key(|&(sym, ri)| (sym, ri));

        let fallback_node = if unconstrained.is_empty() {
            u32::MAX
        } else {
            self.build_trie_node(
                spans,
                syms,
                &unconstrained,
                in_done,
                la_done,
                nodes_start,
                edges_start,
                max_bytes_left,
            )?
        };

        let (next_in, next_la) = match best_axis {
            AXIS_IN => (in_done.saturating_add(1), la_done),
            AXIS_LA => (in_done, la_done.saturating_add(1)),
            _ => return Err(()),
        };

        let mut built_edges: Vec<Ab1Edge> = Vec::new();
        let mut idx = 0usize;
        while let Some(&(sym, _)) = pairs.get(idx) {
            let start = idx;
            while pairs.get(idx).is_some_and(|&(s, _)| s == sym) {
                idx = idx.saturating_add(1);
            }
            let bucket: Vec<u16> = pairs
                .get(start..idx)
                .ok_or(())?
                .iter()
                .map(|&(_, ri)| ri)
                .collect();
            let bucket_min = *bucket.first().ok_or(())?;
            let child = self.build_trie_node(
                spans,
                syms,
                &bucket,
                next_in,
                next_la,
                nodes_start,
                edges_start,
                max_bytes_left,
            )?;
            built_edges.push(Ab1Edge {
                sym,
                min_rule: bucket_min,
                child,
            });
        }

        let edge_start = u32::try_from(self.edges.len()).map_err(|_| ())?;
        let edge_len = u16::try_from(built_edges.len()).map_err(|_| ())?;
        self.edges.extend_from_slice(&built_edges);

        let node_idx = u32::try_from(self.nodes.len()).map_err(|_| ())?;
        if (node_idx & TRIE_LEAF_BIT) != 0 {
            return Err(());
        }
        self.nodes.push(Ab1Node {
            edge_start,
            edge_len,
            min_term,
            fallback_node,
            min_rule,
            axis: best_axis,
            step,
        });
        Ok(node_idx)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Ab1SlotState {
    Pending,
    Unsupported,
    Lut(u32),
    Trie(u32),
}

#[inline(always)]
pub(crate) fn ab1_class_of(
    class_defs: &[((usize, usize), Option<ClassValues>)],
    cd_idx: Option<u16>,
    cp: u32,
) -> usize {
    let Some(idx) = cd_idx else {
        return 0;
    };
    class_defs
        .get(usize::from(idx))
        .and_then(|(_, v)| v.as_ref())
        .map_or(0, |cv| cv.get(GlyphId(cp)) as usize)
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod tests {
    use alloc::vec;
    use sofel_font::read::layout::ChainedSequenceContext;

    use super::*;

    type RuleSpec = (Vec<u16>, Vec<u16>, Vec<u16>, Vec<(u16, u16)>);

    fn build_chain_subtable_bytes(rules: &[RuleSpec]) -> Vec<u8> {
        let mut blobs = Vec::with_capacity(rules.len());
        for (bt, inp, la, recs) in rules {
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
        let header = 2usize.saturating_add(2usize.saturating_mul(blobs.len()));
        let mut body = Vec::new();
        let mut set_bytes = Vec::new();
        set_bytes.extend_from_slice(&u16::try_from(blobs.len()).unwrap_or(0).to_be_bytes());
        for b in &blobs {
            let off = u16::try_from(header.saturating_add(body.len())).unwrap_or(0);
            set_bytes.extend_from_slice(&off.to_be_bytes());
            body.extend_from_slice(b);
        }
        set_bytes.extend_from_slice(&body);

        let mut sub = Vec::with_capacity(14usize.saturating_add(set_bytes.len()));
        sub.extend_from_slice(&2u16.to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes());
        sub.extend_from_slice(&1u16.to_be_bytes());
        sub.extend_from_slice(&14u16.to_be_bytes());
        sub.extend_from_slice(&set_bytes);
        sub
    }

    fn parse_first_set(sub: &[u8]) -> ChainRuleSet<'_> {
        let ChainedSequenceContext::Classes { rule_sets, .. } =
            ChainedSequenceContext::new(sub).unwrap()
        else {
            panic!("expected Chain2");
        };
        rule_sets.get(0).unwrap().unwrap()
    }

    #[test]
    fn adr0501_i1_lut2d_first_match_wins_and_bt2_kind() {
        // Uniform (1,0,1) with duplicate `(1, 2)` at index 0 and index 5: rule 0 must win.
        let mut bt1_la1_rules: Vec<RuleSpec> = Vec::new();
        bt1_la1_rules.push((vec![1], vec![], vec![2], vec![(0, 10)]));
        for k in 1u16..8 {
            bt1_la1_rules.push((
                vec![k.wrapping_add(1)],
                vec![],
                vec![k.wrapping_add(2)],
                vec![(0, k)],
            ));
        }
        bt1_la1_rules[5] = (vec![1], vec![], vec![2], vec![(0, 99)]);

        let raw_bt1 = build_chain_subtable_bytes(&bt1_la1_rules);
        let set_bt1 = parse_first_set(&raw_bt1);
        let mut cache = Ab1Cache::default();
        let tag =
            cache.try_compile_chain_lut2d(Some(&raw_bt1), &set_bt1, Some(0), false, Some(1), false);
        assert!(matches!(
            tag.map(Ab1Cache::decode_slot),
            Some(Ab1SlotState::Lut(0))
        ));
        let lut = cache.luts[0];
        assert_eq!(lut.kind, Lut2dKind::Bt1La1);
        let cell = cache.lut_cells[lut.cells_start as usize + usize::from(lut.b_len) + 2];
        assert_eq!(cell, 0);

        // Uniform (2,0,0) `Bt2`: 9 rules, distinct `(bt[0], bt[1])`.
        let mut bt2_rules: Vec<RuleSpec> = Vec::new();
        for k in 0u16..9 {
            bt2_rules.push((vec![1, k.wrapping_add(1)], vec![], vec![], vec![(0, k)]));
        }
        let raw_bt2 = build_chain_subtable_bytes(&bt2_rules);
        let set_bt2 = parse_first_set(&raw_bt2);
        let tag2 =
            cache.try_compile_chain_lut2d(Some(&raw_bt2), &set_bt2, Some(0), false, Some(1), false);
        assert!(matches!(
            tag2.map(Ab1Cache::decode_slot),
            Some(Ab1SlotState::Lut(1))
        ));
        assert_eq!(cache.luts[1].kind, Lut2dKind::Bt2);

        // Uniform (0,0,2) `La2` at exact `MAX_LUT2D_CELLS` (4096 = 64 x 64) succeeds; 4097 (= 1 x 4097) fails.
        let mut la2_ok_rules: Vec<RuleSpec> = Vec::new();
        la2_ok_rules.push((vec![], vec![], vec![63, 63], vec![(0, 7)]));
        for k in 1u16..8 {
            la2_ok_rules.push((vec![], vec![], vec![k, k], vec![(0, k)]));
        }
        let raw_la2_ok = build_chain_subtable_bytes(&la2_ok_rules);
        let set_la2_ok = parse_first_set(&raw_la2_ok);
        let tag3 = cache.try_compile_chain_lut2d(
            Some(&raw_la2_ok),
            &set_la2_ok,
            Some(0),
            false,
            Some(1),
            false,
        );
        assert!(matches!(
            tag3.map(Ab1Cache::decode_slot),
            Some(Ab1SlotState::Lut(2))
        ));
        assert_eq!(cache.luts[2].kind, Lut2dKind::La2);

        let mut la2_too_big = la2_ok_rules;
        la2_too_big[0] = (vec![], vec![], vec![0, 4096], vec![(0, 7)]);
        let raw_la2_big = build_chain_subtable_bytes(&la2_too_big);
        let set_la2_big = parse_first_set(&raw_la2_big);
        assert!(
            cache
                .try_compile_chain_lut2d(
                    Some(&raw_la2_big),
                    &set_la2_big,
                    Some(0),
                    false,
                    Some(1),
                    false,
                )
                .is_none()
        );
    }

    #[test]
    fn adr0501_i1_chain_fore_trie_min_rule_and_bt_rejection() {
        // 65 rules with bt==0, fore>=2; includes shorter `(in=1, la=0)` `[2]`, `(in=1, la=1)`,
        // and multi-step `AXIS_IN` `(in=2, la=1)` `[2, 3] + [4]`.
        let mut rules: Vec<RuleSpec> = Vec::new();
        rules.push((vec![], vec![2], vec![], vec![(0, 1)]));
        rules.push((vec![], vec![2], vec![3], vec![(0, 2)]));
        rules.push((vec![], vec![2, 3], vec![4], vec![(0, 3)]));
        for k in 3u16..65 {
            rules.push((vec![], vec![k], vec![k.wrapping_add(1)], vec![(0, k)]));
        }
        let raw = build_chain_subtable_bytes(&rules);
        let set = parse_first_set(&raw);
        let mut cache = Ab1Cache::default();
        let tag = cache.try_compile_chain_fore_trie(
            Some(&raw),
            &set,
            Some(0),
            false,
            Some(1),
            false,
            MIN_FORE_TRIE_RULES,
        );
        assert!(matches!(
            tag.map(Ab1Cache::decode_slot),
            Some(Ab1SlotState::Trie(0))
        ));
        let trie = cache.tries[0];
        let root = cache.nodes[trie.root as usize];
        assert_eq!(root.axis, AXIS_IN);
        assert_eq!(root.min_rule, 0);
        assert!(trie.has_in);

        // Any rule with backtrack > 0 is rejected cleanly.
        let mut bt_rules = rules.clone();
        bt_rules[10] = (vec![1], vec![2], vec![3], vec![(0, 5)]);
        let raw_bt = build_chain_subtable_bytes(&bt_rules);
        let set_bt = parse_first_set(&raw_bt);
        assert!(
            cache
                .try_compile_chain_fore_trie(
                    Some(&raw_bt),
                    &set_bt,
                    Some(0),
                    false,
                    Some(1),
                    false,
                    MIN_FORE_TRIE_RULES,
                )
                .is_none()
        );

        // Empty rule set returns None cleanly.
        let raw_empty = build_chain_subtable_bytes(&[]);
        let set_empty = parse_first_set(&raw_empty);
        assert!(
            cache
                .try_compile_chain_lut2d(
                    Some(&raw_empty),
                    &set_empty,
                    Some(0),
                    false,
                    Some(1),
                    false
                )
                .is_none()
        );
        assert!(
            cache
                .try_compile_chain_fore_trie(
                    Some(&raw_empty),
                    &set_empty,
                    Some(0),
                    false,
                    Some(1),
                    false,
                    1,
                )
                .is_none()
        );

        // Null rule offset inside ChainRuleSet cleanly returns None without panic.
        let mut raw_null = raw_bt2_with_null_rule();
        let set_null = parse_first_set(&raw_null);
        assert!(
            cache
                .try_compile_chain_lut2d(Some(&raw_null), &set_null, Some(0), false, Some(1), false)
                .is_none()
        );
        // Truncated rule data cleanly returns None without panic.
        raw_null.pop();
        let set_trunc = parse_first_set(&raw_null);
        assert!(
            cache
                .try_compile_chain_fore_trie(
                    Some(&raw_null),
                    &set_trunc,
                    Some(0),
                    false,
                    Some(1),
                    false,
                    1,
                )
                .is_none()
        );
    }

    fn raw_bt2_with_null_rule() -> Vec<u8> {
        let rules = vec![(vec![], vec![], vec![1, 2], vec![(0, 1)]); 8];
        let mut sub = build_chain_subtable_bytes(&rules);
        // Null out the first rule offset (`rule_sets[0]` starts at byte 14; first rule offset is bytes 16..18).
        sub[16] = 0;
        sub[17] = 0;
        sub
    }
}
