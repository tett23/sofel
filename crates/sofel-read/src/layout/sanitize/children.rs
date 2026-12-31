//! Nested references checked while loading a lookup subtable.
use super::super::{Coverage, counted, follow, uint};
use super::target;
use crate::{be, gpos::ValueFormat};

pub(super) struct Budget(usize);
impl Budget {
    pub(super) fn new(bytes: usize) -> Self {
        Self(bytes.saturating_mul(64).clamp(16384, 0x3fffffff))
    }
    pub(super) fn fits(&self, n: usize) -> bool {
        n < self.0
    }
    pub(super) fn take(&mut self, n: usize) -> bool {
        self.0 = self.0.saturating_sub(n);
        self.0 > 0
    }
}

const MEMO_SLOTS: usize = 512;
const MEMO_MASK: usize = MEMO_SLOTS - 1;
const CLASS_KEY_BIT: u32 = 0x8000_0000;

/// Fixed-size stack-allocated memo of validated `Coverage` and `ClassDef`
/// record byte lengths keyed by offset inside the layout table.
pub(super) struct TableMemo {
    base_addr: usize,
    base_end: usize,
    slots: Option<[(u32, u32); MEMO_SLOTS]>,
}

impl TableMemo {
    pub(super) fn new(data: &[u8]) -> Self {
        let base_addr = data.as_ptr().addr();
        Self {
            base_addr,
            base_end: base_addr.saturating_add(data.len()),
            slots: None,
        }
    }

    #[inline(always)]
    pub(super) fn subslice_rel(&self, slice: &[u8]) -> Option<usize> {
        let addr = slice.as_ptr().addr();
        if addr.checked_add(slice.len()) != Some(self.base_end) {
            return None;
        }
        addr.checked_sub(self.base_addr)
    }

    #[inline(always)]
    fn key(rel: usize, class: bool) -> Option<u32> {
        let raw = u32::try_from(rel).ok()?.checked_add(1)?;
        if raw >= CLASS_KEY_BIT {
            return None;
        }
        Some(if class { raw | CLASS_KEY_BIT } else { raw })
    }

    #[inline(always)]
    fn slot_index(rel: usize) -> usize {
        ((rel >> 1) ^ (rel >> 10)) & MEMO_MASK
    }

    #[inline(always)]
    pub(super) fn get(&self, rel: usize, class: bool) -> Option<u32> {
        let slots = self.slots.as_ref()?;
        let k = Self::key(rel, class)?;
        let &(slot_key, cost_plus_1) = slots.get(Self::slot_index(rel))?;
        (slot_key == k).then_some(cost_plus_1)
    }

    #[inline(always)]
    pub(super) fn put(&mut self, rel: usize, class: bool, cost_plus_1: u32) {
        if let Some(k) = Self::key(rel, class) {
            let slots = match self.slots {
                Some(ref mut s) => s,
                None => self.slots.insert([(0, 0); MEMO_SLOTS]),
            };
            if let Some(slot) = slots.get_mut(Self::slot_index(rel)) {
                *slot = (k, cost_plus_1);
            }
        }
    }
}

#[inline(always)]
pub(super) fn apply_cost(cost_plus_1: u32, budget: &mut Budget) -> bool {
    match cost_plus_1.checked_sub(1) {
        None => true,
        Some(cost) => budget.take(be::to_usize(cost)),
    }
}

pub(super) fn covers(
    base: &[u8],
    offsets: &[u8],
    width: usize,
    budget: &mut Budget,
    memo: &mut TableMemo,
) -> bool {
    if !budget.take(offsets.len()) {
        return false;
    }
    if width == 2 {
        let base_rel = memo.subslice_rel(base);
        let mut prev_off = 0u16;
        let mut prev_cost = 0u32;
        offsets.as_chunks::<2>().0.iter().all(|&[a, b]| {
            let off = u16::from_be_bytes([a, b]);
            if off == 0 {
                return true;
            }
            if off == prev_off {
                return apply_cost(prev_cost, budget);
            }
            if let Some(b_rel) = base_rel
                && let Some(rel) = b_rel.checked_add(usize::from(off))
                && let Some(cost_plus_1) = memo.get(rel, false)
            {
                prev_off = off;
                prev_cost = cost_plus_1;
                return apply_cost(cost_plus_1, budget);
            }
            let Some(d) = base.get(usize::from(off)..) else {
                return false;
            };
            match super::lookups::coverage_cost(d) {
                super::lookups::Cost::Invalid => false,
                super::lookups::Cost::Unknown => {
                    if let Some(b_rel) = base_rel
                        && let Some(rel) = b_rel.checked_add(usize::from(off))
                    {
                        memo.put(rel, false, 0);
                    }
                    prev_off = off;
                    prev_cost = 0;
                    true
                }
                super::lookups::Cost::Bytes(n) => {
                    if let Some(cost_plus_1) = u32::try_from(n).ok().and_then(|v| v.checked_add(1))
                    {
                        if let Some(b_rel) = base_rel
                            && let Some(rel) = b_rel.checked_add(usize::from(off))
                        {
                            memo.put(rel, false, cost_plus_1);
                        }
                        prev_off = off;
                        prev_cost = cost_plus_1;
                    }
                    budget.take(n)
                }
            }
        })
    } else {
        offsets.chunks_exact(width).all(|chunk| {
            uint(chunk, 0, width).is_some_and(|off| {
                target(base, off, |d| {
                    super::lookups::coverage_memo(d, budget, memo)
                })
            })
        })
    }
}

pub(super) fn visit_sets(
    base: &[u8],
    offsets: &[u8],
    set_w: usize,
    rule_w: usize,
    budget: &mut Budget,
    mut inner: impl FnMut(&[u8], &mut Budget) -> bool,
) -> bool {
    if !budget.take(offsets.len()) {
        return false;
    }
    offsets.chunks_exact(set_w).all(|chunk| {
        uint(chunk, 0, set_w).is_some_and(|off| {
            target(base, off, |set_data| {
                let Ok((_, rule_offsets)) = counted(set_data, 0, 2, rule_w) else {
                    return false;
                };
                budget.take(rule_offsets.len())
                    && rule_offsets.chunks_exact(rule_w).all(|r_chunk| {
                        uint(r_chunk, 0, rule_w).is_some_and(|r_off| {
                            target(set_data, r_off, |r_data| inner(r_data, budget))
                        })
                    })
            })
        })
    })
}

pub(super) fn rule_bytes_len(data: &[u8], width: usize) -> Option<usize> {
    let input_count = be::u16_at(data, 0)?;
    let lookup_count = be::u16_at(data, 2)?;
    let n = usize::from(input_count.saturating_sub(1)).checked_mul(width)?;
    let m = usize::from(lookup_count).checked_mul(4)?;
    let needed = n.checked_add(m)?.checked_add(4)?;
    (data.len() >= needed).then_some(n.saturating_add(m))
}

pub(super) fn chain_rule_lookups_len(data: &[u8], width: usize) -> Option<usize> {
    let bt_count = usize::from(be::u16_at(data, 0)?);
    let bt_bytes = bt_count.checked_mul(width)?;
    let at = bt_bytes.checked_add(2)?;
    let in_count = be::u16_at(data, at)?;
    let in_bytes = usize::from(in_count.saturating_sub(1)).checked_mul(width)?;
    let at = at.checked_add(2)?.checked_add(in_bytes)?;
    let la_count = usize::from(be::u16_at(data, at)?);
    let la_bytes = la_count.checked_mul(width)?;
    let at = at.checked_add(2)?.checked_add(la_bytes)?;
    let rec_count = usize::from(be::u16_at(data, at)?);
    let rec_bytes = rec_count.checked_mul(4)?;
    let end = at.checked_add(2)?.checked_add(rec_bytes)?;
    (data.len() >= end).then_some(rec_bytes)
}

pub(super) fn ligature_components_len(data: &[u8], width: usize) -> Option<usize> {
    let header = width.checked_add(2)?;
    if data.len() < header {
        return None;
    }
    let count = be::u16_at(data, width)?;
    let n = usize::from(count.saturating_sub(1)).checked_mul(width)?;
    let end = header.checked_add(n)?;
    (data.len() >= end).then_some(n)
}

/// Charges half the covered glyph population for `SingleSubst` formats 1/3
/// and `SinglePos` formats 1/3 (HarfBuzz `get_population() >> 1`). An
/// invalid, null, or out-of-range `Coverage` falls back to `Coverage::empty()`
/// (format 0), which yields `NOT_COVERED` (`u32::MAX`) and exhausts the
/// budget (root ADR 0238).
pub(super) fn single_coverage_budget(
    data: &[u8],
    cw: usize,
    extra_take: usize,
    budget: &mut Budget,
) -> bool {
    let offset = uint(data, 2, cw).unwrap_or(0);
    let coverage = follow(data, offset, Coverage::new)
        .ok()
        .flatten()
        .unwrap_or(Coverage::empty());
    let rec_len = coverage.records_bytes().len();
    if !budget.fits(rec_len) {
        return false;
    }
    let population =
        match coverage.format() {
            1 | 3 => u32::try_from(coverage.num_records()).unwrap_or(u32::MAX),
            2 => coverage.records_bytes().as_chunks::<6>().0.iter().fold(
                0u32,
                |n, &[a, b, c, d, ..]| {
                    let first = u16::from_be_bytes([a, b]);
                    let last = u16::from_be_bytes([c, d]);
                    if first <= last {
                        n.saturating_add(u32::from(last.wrapping_sub(first)).saturating_add(1))
                    } else {
                        n
                    }
                },
            ),
            4 => coverage.ranges().fold(0u32, |n, (first, last)| {
                n.saturating_add(last.0.saturating_sub(first.0).saturating_add(1))
            }),
            _ => u32::MAX,
        };
    budget.take(be::to_usize(population >> 1))
        && (extra_take == 0 || budget.take(extra_take))
        && budget.take(rec_len)
}

pub(super) fn context_body(
    data: &[u8],
    fmt: u16,
    budget: &mut Budget,
    memo: &mut TableMemo,
) -> Option<bool> {
    match fmt {
        1 | 4 => {
            let (cw, w_set, w_val) = if fmt == 1 {
                (2usize, 2usize, 2usize)
            } else {
                (4, 3, 3)
            };
            let at = cw.saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, w_set, w_set) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w_set, 2, budget, |r, b| {
                rule_bytes_len(r, w_val).is_some_and(|n| b.take(n))
            }))
        }
        2 | 5 => {
            let (cw, w_set, w_rule) = if fmt == 2 {
                (2usize, 2usize, 2usize)
            } else {
                (4, 3, 3)
            };
            let at = cw.saturating_mul(2).saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, w_set, w_set) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w_set, w_rule, budget, |r, b| {
                rule_bytes_len(r, 2).is_some_and(|n| b.take(n))
            }))
        }
        3 | 6 => {
            let width = if fmt == 3 { 2usize } else { 3 };
            let (Some(glyphs), Some(lookups)) = (be::u16_at(data, 2), be::u16_at(data, 4)) else {
                return Some(false);
            };
            if glyphs == 0 {
                return Some(false);
            }
            let n = usize::from(glyphs).saturating_mul(width);
            let m = usize::from(lookups).saturating_mul(4);
            let Some(offsets) = be::slice_at(data, 6, n) else {
                return Some(false);
            };
            if be::slice_at(data, n.saturating_add(6), m).is_none() {
                return Some(false);
            }
            Some(covers(data, offsets, width, budget, memo) && budget.take(m))
        }
        _ => None,
    }
}

pub(super) fn chain_body(
    data: &[u8],
    fmt: u16,
    budget: &mut Budget,
    memo: &mut TableMemo,
) -> Option<bool> {
    match fmt {
        1 | 4 => {
            let (cw, w) = if fmt == 1 { (2usize, 2usize) } else { (4, 3) };
            let at = cw.saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, w, w) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w, w, budget, |r, b| {
                chain_rule_lookups_len(r, w).is_some_and(|n| b.take(n))
            }))
        }
        2 | 5 => {
            let (cw, w) = if fmt == 2 { (2usize, 2usize) } else { (4, 3) };
            let at = cw.saturating_mul(4).saturating_add(2);
            if data.len() < at {
                return Some(false);
            }
            let Ok((_, offsets)) = counted(data, at, 2, w) else {
                return Some(false);
            };
            Some(visit_sets(data, offsets, w, w, budget, |r, b| {
                chain_rule_lookups_len(r, 2).is_some_and(|n| b.take(n))
            }))
        }
        3 => {
            let Ok((_, backtrack)) = counted(data, 2, 2, 2) else {
                return Some(false);
            };
            let at = backtrack.len().saturating_add(4);
            let Ok((_, input)) = counted(data, at, 2, 2) else {
                return Some(false);
            };
            let at = at.saturating_add(2).saturating_add(input.len());
            let Ok((_, lookahead)) = counted(data, at, 2, 2) else {
                return Some(false);
            };
            let at = at.saturating_add(2).saturating_add(lookahead.len());
            let Ok((_, lookups)) = counted(data, at, 2, 4) else {
                return Some(false);
            };
            if input.is_empty() {
                return Some(false);
            }
            Some(
                covers(data, backtrack, 2, budget, memo)
                    && covers(data, input, 2, budget, memo)
                    && covers(data, lookahead, 2, budget, memo)
                    && budget.take(lookups.len()),
            )
        }
        _ => None,
    }
}

pub(super) fn single_value_size(data: &[u8], at: usize) -> usize {
    ValueFormat(be::u16_at(data, at).unwrap_or(0)).size()
}
