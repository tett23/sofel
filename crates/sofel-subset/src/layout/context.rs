//! Contextual and chained contextual lookups shared by GSUB and GPOS
//! (`hb-ot-layout-gsubgpos.hh`: `Rule`, `RuleSet`, `ContextFormat1_4` to
//! `ContextFormat3_6`, `ChainRule`, `ChainRuleSet`,
//! `ChainContextFormat1_4` to `ChainContextFormat3`): their closure,
//! lookup closure, `intersects` and subsetting.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::closure::{Closure, LookupClosure};
use super::common::Sub;
use super::data::{Cls, Cov, D, n16, n32};
use crate::bits::BitSet;

/// How the values of a rule are matched (`ContextFormat`).
#[derive(Clone, Copy)]
pub(crate) enum Vals<'a> {
    /// Glyph ids (`SimpleContext`).
    Glyph,
    /// Classes of a ClassDef (`ClassBasedContext`).
    Class(Cls<'a>),
    /// Offsets to Coverage tables from the subtable
    /// (`CoverageBasedContext`).
    Cov(D<'a>),
}

fn intersects_value(glyphs: &BitSet, v: u32, vals: Vals<'_>) -> bool {
    match vals {
        Vals::Glyph => glyphs.has(v),
        Vals::Class(cd) => cd.intersects_class(glyphs, v),
        Vals::Cov(base) => Cov(base.follow(v)).intersects(glyphs),
    }
}

/// `array_is_subset_of` over a zero-alloc [`UintSliceView`].
pub(crate) fn all_intersect_view(
    glyphs: &BitSet,
    values: UintSliceView<'_>,
    vals: Vals<'_>,
) -> bool {
    values.iter().all(|v| intersects_value(glyphs, v, vals))
}

/// Reused per-subtable `ClassDef` intersection cache frame.
#[derive(Default)]
pub(crate) struct ClassCacheFrame {
    slots: Vec<u32>,
    dirty: Vec<u32>,
    sets: Vec<BitSet>,
    extra: BTreeMap<u32, BitSet>,
}

impl ClassCacheFrame {
    const DENSE_LIMIT: usize = 4096;

    fn get_or_compute(
        &mut self,
        glyphs: &BitSet,
        v: u32,
        cd: super::data::Cls<'_>,
        pool: &mut Vec<BitSet>,
        out: &mut BitSet,
    ) {
        let idx = v as usize;
        if idx < Self::DENSE_LIMIT {
            if self.slots.is_empty() {
                self.slots.resize(Self::DENSE_LIMIT, u32::MAX);
            }
            if let Some(&slot) = self.slots.get(idx)
                && slot != u32::MAX
                && let Some(cached) = self.sets.get(slot as usize)
            {
                out.union(cached);
                return;
            }
            let mut s = pool.pop().map_or_else(BitSet::new, |mut b| {
                b.clear();
                b
            });
            cd.intersected_class_glyphs(glyphs, v, &mut s);
            out.union(&s);
            let slot_idx = u32::try_from(self.sets.len()).unwrap_or(u32::MAX);
            self.sets.push(s);
            if let Some(slot) = self.slots.get_mut(idx) {
                *slot = slot_idx;
                self.dirty.push(v);
            }
            return;
        }
        if let Some(s) = self.extra.get(&v) {
            out.union(s);
            return;
        }
        let mut s = pool.pop().map_or_else(BitSet::new, |mut b| {
            b.clear();
            b
        });
        cd.intersected_class_glyphs(glyphs, v, &mut s);
        out.union(&s);
        self.extra.insert(v, s);
    }

    fn reset(&mut self, pool: &mut Vec<BitSet>) {
        for k in self.dirty.drain(..) {
            if let Some(slot) = self.slots.get_mut(k as usize) {
                *slot = u32::MAX;
            }
        }
        for mut b in self.sets.drain(..) {
            b.clear();
            pool.push(b);
        }
        for (_, mut b) in core::mem::take(&mut self.extra) {
            b.clear();
            pool.push(b);
        }
    }
}

/// Reused buffers across lookups and subtables in layout closure.
#[derive(Default)]
pub(crate) struct ClosureScratch {
    pub scratch_gids: Vec<u32>,
    pub class_cache_pool: Vec<ClassCacheFrame>,
    pub covered_pool: Vec<BitSet>,
    pub pos_pool: Vec<BitSet>,
    pub bitset_pool: Vec<BitSet>,
    pub done_count: Vec<u64>,
    pub done_set: Vec<BitSet>,
    pub done_extra: BTreeMap<u32, (u64, BitSet)>,
    pub active_classes_pop: u64,
    pub active_classes: Vec<(usize, BitSet)>,
}

impl ClosureScratch {
    pub fn ensure_active_class(&mut self, cd: Cls<'_>, glyphs: &BitSet) -> usize {
        let pop = glyphs.len();
        if self.active_classes_pop != pop {
            self.active_classes_pop = pop;
            for (_, mut b) in self.active_classes.drain(..) {
                b.clear();
                self.bitset_pool.push(b);
            }
        }
        let key = cd.0.0.len();
        if let Some(pos) = self.active_classes.iter().position(|&(k, _)| k == key) {
            return pos;
        }
        let mut bs = self.take_bitset();
        cd.intersected_classes(glyphs, &mut bs);
        let idx = self.active_classes.len();
        self.active_classes.push((key, bs));
        idx
    }

    #[inline]
    pub fn active_slice_intersects(&self, idx: usize, values: UintSliceView<'_>) -> bool {
        let Some((_, set)) = self.active_classes.get(idx) else {
            return false;
        };
        values.iter().all(|v| set.has(v))
    }
    pub fn take_bitset(&mut self) -> BitSet {
        self.bitset_pool.pop().map_or_else(BitSet::new, |mut b| {
            b.clear();
            b
        })
    }

    pub fn put_bitset(&mut self, mut b: BitSet) {
        b.clear();
        self.bitset_pool.push(b);
    }

    pub fn take_covered(&mut self) -> BitSet {
        self.covered_pool.pop().map_or_else(BitSet::new, |mut b| {
            b.clear();
            b
        })
    }

    pub fn put_covered(&mut self, mut b: BitSet) {
        b.clear();
        self.covered_pool.push(b);
    }

    pub fn take_pos(&mut self) -> BitSet {
        self.pos_pool.pop().map_or_else(BitSet::new, |mut b| {
            b.clear();
            b
        })
    }

    pub fn put_pos(&mut self, mut b: BitSet) {
        b.clear();
        self.pos_pool.push(b);
    }

    pub fn take_class_cache(&mut self) -> ClassCacheFrame {
        self.class_cache_pool.pop().unwrap_or_default()
    }

    pub fn put_class_cache(&mut self, mut frame: ClassCacheFrame) {
        frame.reset(&mut self.bitset_pool);
        self.class_cache_pool.push(frame);
    }

    pub fn prepare_done(&mut self, lookup_count: usize) {
        self.done_count.clear();
        self.done_count.resize(lookup_count, u64::MAX);
        if self.done_set.len() < lookup_count {
            self.done_set.resize_with(lookup_count, BitSet::new);
        }
        for b in self.done_set.iter_mut().take(lookup_count) {
            b.clear();
        }
        self.done_extra.clear();
        self.active_classes_pop = u64::MAX;
        for (_, mut b) in self.active_classes.drain(..) {
            b.clear();
            self.bitset_pool.push(b);
        }
    }
}

fn intersected_cached(
    glyphs: &BitSet,
    v: u32,
    vals: Vals<'_>,
    cache: Option<&mut ClassCacheFrame>,
    pool: &mut Vec<BitSet>,
    out: &mut BitSet,
) {
    match vals {
        Vals::Glyph => out.add(v),
        Vals::Class(cd) => {
            if let Some(frame) = cache {
                frame.get_or_compute(glyphs, v, cd, pool, out);
            } else {
                cd.intersected_class_glyphs(glyphs, v, out);
            }
        }
        Vals::Cov(base) => Cov(base.follow(v)).intersect_set(glyphs, out),
    }
}

/// A lookup record: `(sequenceIndex, lookupListIndex)`.
pub(crate) type Record = (u16, u16);

/// Zero-allocation view over a 2-byte or 3-byte integer array in [`D`].
#[derive(Clone, Copy)]
pub(crate) struct UintSliceView<'a> {
    data: D<'a>,
    start: usize,
    count: usize,
    width: u8,
}

impl<'a> UintSliceView<'a> {
    pub const fn empty() -> Self {
        Self {
            data: D(&[]),
            start: 0,
            count: 0,
            width: 2,
        }
    }

    pub const fn new(data: D<'a>, start: usize, count: usize, width: u8) -> Self {
        Self {
            data,
            start,
            count,
            width,
        }
    }

    pub fn len(self) -> usize {
        self.count
    }

    pub fn get(self, index: usize) -> Option<u32> {
        if index >= self.count {
            return None;
        }
        Some(
            self.data.uint(
                self.start
                    .saturating_add(index.saturating_mul(usize::from(self.width))),
                self.width,
            ),
        )
    }

    pub fn first(self) -> Option<u32> {
        self.get(0)
    }

    pub fn slice_from(self, from: usize) -> Self {
        if from >= self.count {
            return Self::empty();
        }
        Self {
            data: self.data,
            start: self
                .start
                .saturating_add(from.saturating_mul(usize::from(self.width))),
            count: self.count.saturating_sub(from),
            width: self.width,
        }
    }

    pub fn iter(self) -> impl Iterator<Item = u32> + 'a {
        (0..self.count).map(move |i| {
            self.data.uint(
                self.start
                    .saturating_add(i.saturating_mul(usize::from(self.width))),
                self.width,
            )
        })
    }
}

/// Zero-allocation view over a `SequenceLookupRecord` array `(u16, u16)` in [`D`].
#[derive(Clone, Copy)]
pub(crate) struct RecordSliceView<'a> {
    data: D<'a>,
    start: usize,
    count: usize,
}

impl<'a> RecordSliceView<'a> {
    pub const fn new(data: D<'a>, start: usize, count: usize) -> Self {
        Self { data, start, count }
    }

    pub fn len(self) -> usize {
        self.count
    }

    pub fn iter(self) -> impl Iterator<Item = Record> + 'a {
        (0..self.count).map(move |i| {
            let p = self.start.saturating_add(i.saturating_mul(4));
            (self.data.u16(p), self.data.u16(p.saturating_add(2)))
        })
    }
}

/// Zero-allocation view of a `Rule`.
#[derive(Clone, Copy)]
pub(crate) struct RuleView<'a> {
    pub input_count: u16,
    pub input: UintSliceView<'a>,
    pub lookups: RecordSliceView<'a>,
}

pub(crate) fn rule_view(d: D<'_>, width: u8) -> RuleView<'_> {
    let input_count = d.u16(0);
    let n = usize::from(input_count.saturating_sub(1));
    let lookup_count = usize::from(d.u16(2));
    let lookups_at = 4usize.saturating_add(n.saturating_mul(usize::from(width)));
    RuleView {
        input_count,
        input: UintSliceView::new(d, 4, n, width),
        lookups: RecordSliceView::new(d, lookups_at, lookup_count),
    }
}

/// Header offsets widen to 32 bits in format 4; set offsets and glyph IDs widen to 24.
pub(crate) struct GlyphRuleSets<'a> {
    pub table: D<'a>,
    pub coverage: Cov<'a>,
    pub count: usize,
    pub width: u8,
}

impl<'a> GlyphRuleSets<'a> {
    pub fn new(table: D<'a>) -> Self {
        let wide = table.u16(0) == 4;
        let width = if wide { 3 } else { 2 };
        Self {
            table,
            coverage: Cov(if wide { table.off32(2) } else { table.off16(2) }),
            count: table.uint(if wide { 6 } else { 4 }, width) as usize,
            width,
        }
    }
    pub fn set(&self, index: usize) -> D<'a> {
        let start: usize = if self.width == 3 { 9 } else { 6 };
        self.table.follow(self.table.uint(
            start.saturating_add(index.saturating_mul(usize::from(self.width))),
            self.width,
        ))
    }
}

pub(crate) struct ClassRuleSets<'a> {
    pub table: D<'a>,
    pub coverage: D<'a>,
    pub classes: D<'a>,
    pub count: usize,
    pub start: usize,
    pub outer: u8,
    pub width: u8,
}
impl<'a> ClassRuleSets<'a> {
    pub fn new(table: D<'a>, chained: bool) -> Self {
        let wide = table.u16(0) == 5;
        let (outer, width) = if wide { (4, 3) } else { (2, 2) };
        let count_at = match (chained, wide) {
            (true, true) => 18usize,
            (true, false) => 10,
            (false, true) => 10,
            (false, false) => 6,
        };
        let count_width = if chained { 2 } else { width };
        Self {
            table,
            coverage: if wide { table.off32(2) } else { table.off16(2) },
            classes: if wide { table.off32(6) } else { table.off16(4) },
            count: table.uint(count_at, count_width) as usize,
            start: count_at.saturating_add(usize::from(count_width)),
            outer,
            width,
        }
    }
    pub fn class(&self, index: usize) -> D<'a> {
        let at = 2usize.saturating_add(
            index
                .saturating_add(1)
                .saturating_mul(usize::from(self.outer)),
        );
        if self.outer == 4 {
            self.table.off32(at)
        } else {
            self.table.off16(at)
        }
    }
    pub fn set(&self, index: usize) -> D<'a> {
        self.table.follow(
            self.table.uint(
                self.start
                    .saturating_add(index.saturating_mul(usize::from(self.width))),
                self.width,
            ),
        )
    }
}

/// Zero-allocation view of a `ChainRule`.
#[derive(Clone, Copy)]
pub(crate) struct ChainRuleView<'a> {
    pub backtrack: UintSliceView<'a>,
    pub input_count: u16,
    pub input: UintSliceView<'a>,
    pub lookahead: UintSliceView<'a>,
    pub lookups: RecordSliceView<'a>,
}

pub(crate) fn chain_rule_view(d: D<'_>, width: u8) -> ChainRuleView<'_> {
    let nb = usize::from(d.u16(0));
    let mut at = 2usize.saturating_add(nb.saturating_mul(usize::from(width)));
    let backtrack = UintSliceView::new(d, 2, nb, width);
    let input_count = d.u16(at);
    let ni = usize::from(input_count.saturating_sub(1));
    let input = UintSliceView::new(d, at.saturating_add(2), ni, width);
    at = at
        .saturating_add(2)
        .saturating_add(ni.saturating_mul(usize::from(width)));
    let nl = usize::from(d.u16(at));
    let lookahead = UintSliceView::new(d, at.saturating_add(2), nl, width);
    at = at
        .saturating_add(2)
        .saturating_add(nl.saturating_mul(usize::from(width)));
    let nr = usize::from(d.u16(at));
    ChainRuleView {
        backtrack,
        input_count,
        input,
        lookahead,
        lookups: RecordSliceView::new(d, at.saturating_add(2), nr),
    }
}

/// Zero-allocation iterator following each offset after the 16-bit count at `count_at`.
pub(crate) fn offset_views<'a>(
    d: D<'a>,
    count_at: usize,
    width: u8,
) -> impl Iterator<Item = D<'a>> + 'a {
    UintSliceView::new(
        d,
        count_at.saturating_add(2),
        usize::from(d.u16(count_at)),
        width,
    )
    .iter()
    .map(move |off| d.follow(off))
}

/// Coverage offsets occupy three bytes in format 6 and two in format 3.
pub(crate) fn coverage_offset_width(st: D<'_>) -> u8 {
    if st.u16(0) == 6 { 3 } else { 2 }
}

fn raw_offset_view(st: D<'_>, count_at: usize) -> UintSliceView<'_> {
    UintSliceView::new(
        st,
        count_at.saturating_add(2),
        usize::from(st.u16(count_at)),
        coverage_offset_width(st),
    )
}

/// Zero-allocation view of `ChainContextFormat3` (and format 6).
#[derive(Clone, Copy)]
pub(crate) struct Chain3View<'a> {
    pub backtrack: UintSliceView<'a>,
    pub input: UintSliceView<'a>,
    pub lookahead: UintSliceView<'a>,
    pub lookups: RecordSliceView<'a>,
}

/// Reads a ChainContextFormat3 view without allocating.
pub(crate) fn chain3_view(st: D<'_>) -> Chain3View<'_> {
    let width = usize::from(coverage_offset_width(st));
    let backtrack = raw_offset_view(st, 2);
    let mut at = 4usize.saturating_add(backtrack.len().saturating_mul(width));
    let input = raw_offset_view(st, at);
    at = at
        .saturating_add(2)
        .saturating_add(input.len().saturating_mul(width));
    let lookahead = raw_offset_view(st, at);
    at = at
        .saturating_add(2)
        .saturating_add(lookahead.len().saturating_mul(width));
    let nr = usize::from(st.u16(at));
    Chain3View {
        backtrack,
        input,
        lookahead,
        lookups: RecordSliceView::new(st, at.saturating_add(2), nr),
    }
}

/// `context_closure_recurse_lookups` without per-call heap allocations.
#[allow(clippy::too_many_arguments)]
fn recurse_lookups(
    c: &mut Closure<'_>,
    input_count: u32,
    input: UintSliceView<'_>,
    lookups: RecordSliceView<'_>,
    value: u32,
    vals: Vals<'_>,
    mut cache: Option<&mut ClassCacheFrame>,
) {
    let mut covered = c.scratch.take_covered();
    let mut pos = c.scratch.take_pos();
    for (seq, index) in lookups.iter() {
        let seq = u32::from(seq);
        if seq >= input_count {
            continue;
        }
        let mut has_pos = false;
        if !covered.has(seq) {
            has_pos = true;
            pos.clear();
            if seq == 0 {
                match vals {
                    Vals::Glyph => pos.add(value),
                    Vals::Class(_) => {
                        let parent = c.stack.last().unwrap_or(&c.glyphs);
                        intersected_cached(
                            parent,
                            value,
                            vals,
                            cache.as_deref_mut(),
                            &mut c.scratch.bitset_pool,
                            &mut pos,
                        );
                    }
                    Vals::Cov(_) => {
                        let parent = c.stack.last().unwrap_or(&c.glyphs);
                        pos.copy_from(parent);
                    }
                }
            } else {
                let v = input.get(seq.wrapping_sub(1) as usize).unwrap_or(0);
                intersected_cached(
                    &c.glyphs,
                    v,
                    vals,
                    cache.as_deref_mut(),
                    &mut c.scratch.bitset_pool,
                    &mut pos,
                );
            }
        }
        covered.add(seq);
        let mut active = c.scratch.take_bitset();
        if has_pos {
            active.copy_from(&pos);
        } else {
            active.copy_from(&c.glyphs);
        }
        c.stack.push(active);
        let end = if matches!(vals, Vals::Cov(_)) {
            input_count.wrapping_add(1)
        } else {
            input_count
        };
        c.recurse(u32::from(index), &mut covered, seq, end);
        if let Some(popped) = c.stack.pop() {
            c.scratch.put_bitset(popped);
        }
    }
    c.scratch.put_covered(covered);
    c.scratch.put_pos(pos);
}

/// `context_closure_lookup`.
fn closure_rule(
    c: &mut Closure<'_>,
    input_count: u16,
    input: UintSliceView<'_>,
    lookups: RecordSliceView<'_>,
    value: u32,
    vals: Vals<'_>,
    cache: Option<&mut ClassCacheFrame>,
) {
    if all_intersect_view(&c.glyphs, input, vals) {
        recurse_lookups(
            c,
            u32::from(input_count),
            input,
            lookups,
            value,
            vals,
            cache,
        );
    }
}

fn rule_set_closure(
    c: &mut Closure<'_>,
    set: D<'_>,
    widths: (u8, u8),
    value: u32,
    vals: Vals<'_>,
    mut cache: Option<&mut ClassCacheFrame>,
) {
    if c.limit_exceeded() {
        return;
    }
    for r in offset_views(set, 0, widths.0) {
        if c.limit_exceeded() {
            continue;
        }
        let r = rule_view(r, widths.1);
        closure_rule(
            c,
            r.input_count,
            r.input,
            r.lookups,
            value,
            vals,
            cache.as_deref_mut(),
        );
    }
}

fn chain_rule_set_closure(
    c: &mut Closure<'_>,
    set: D<'_>,
    widths: (u8, u8),
    value: u32,
    vals: [Vals<'_>; 3],
    mut cache: Option<&mut ClassCacheFrame>,
) {
    if c.limit_exceeded() {
        return;
    }
    for r in offset_views(set, 0, widths.0) {
        if c.limit_exceeded() {
            continue;
        }
        let r = chain_rule_view(r, widths.1);
        if chain_all_intersect_view(&c.glyphs, r.backtrack, r.input, r.lookahead, vals) {
            recurse_lookups(
                c,
                u32::from(r.input_count),
                r.input,
                r.lookups,
                value,
                vals[1],
                cache.as_deref_mut(),
            );
        }
    }
}

/// Short-circuiting check over backtrack, input and lookahead views.
/// Checks input, then lookahead, then backtrack so a mismatch aborts immediately.
pub(crate) fn chain_all_intersect_view(
    glyphs: &BitSet,
    backtrack: UintSliceView<'_>,
    input: UintSliceView<'_>,
    lookahead: UintSliceView<'_>,
    vals: [Vals<'_>; 3],
) -> bool {
    all_intersect_view(glyphs, input, vals[1])
        && all_intersect_view(glyphs, lookahead, vals[2])
        && all_intersect_view(glyphs, backtrack, vals[0])
}

/// The closure of a Context subtable.
pub(crate) fn context_closure(c: &mut Closure<'_>, st: D<'_>) {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            let cov = sets.coverage;
            let mut cur = c.scratch.take_bitset();
            cov.intersect_set(c.parent(), &mut cur);
            c.stack.push(cur);
            let n = sets.count;
            for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                if !c.previous_parent().has(g) {
                    continue;
                }
                let set = sets.set(i);
                rule_set_closure(c, set, (2, sets.width), g, Vals::Glyph, None);
            }
            if let Some(popped) = c.stack.pop() {
                c.scratch.put_bitset(popped);
            }
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, false);
            let cov = Cov(sets.coverage);
            if !cov.intersects(&c.glyphs) {
                return;
            }
            let mut cur = c.scratch.take_bitset();
            cov.intersect_set(c.parent(), &mut cur);
            if cur.is_empty() {
                c.scratch.put_bitset(cur);
                return;
            }
            let cd = Cls(sets.classes);
            let mut cur_classes = c.scratch.take_bitset();
            cd.intersected_classes(&cur, &mut cur_classes);
            let active_idx = c.scratch.ensure_active_class(cd, &c.glyphs);
            c.stack.push(cur);
            let mut cache = c.scratch.take_class_cache();
            let n = sets.count;
            for i in 0..n {
                let k = n32(i);
                if !cur_classes.has(k) {
                    continue;
                }
                let set = sets.set(i);
                if c.limit_exceeded() {
                    continue;
                }
                for rv in offset_views(set, 0, sets.width) {
                    if c.limit_exceeded() {
                        continue;
                    }
                    let r = rule_view(rv, 2);
                    if c.scratch.active_slice_intersects(active_idx, r.input) {
                        recurse_lookups(
                            c,
                            u32::from(r.input_count),
                            r.input,
                            r.lookups,
                            k,
                            Vals::Class(cd),
                            Some(&mut cache),
                        );
                    }
                }
            }
            c.scratch.put_class_cache(cache);
            c.scratch.put_bitset(cur_classes);
            if let Some(popped) = c.stack.pop() {
                c.scratch.put_bitset(popped);
            }
        }
        3 | 6 => {
            let count = usize::from(st.u16(2));
            let covs = UintSliceView::new(st, 6, count, coverage_offset_width(st));
            let first = Cov(st.follow(covs.first().unwrap_or(0)));
            if !first.intersects(&c.glyphs) {
                return;
            }
            let mut cur = c.scratch.take_bitset();
            first.intersect_set(c.parent(), &mut cur);
            c.stack.push(cur);
            let lookups = RecordSliceView::new(
                st,
                6usize.saturating_add(count.saturating_mul(usize::from(coverage_offset_width(st)))),
                usize::from(st.u16(4)),
            );
            let input = covs.slice_from(1);
            closure_rule(c, n16(count), input, lookups, 0, Vals::Cov(st), None);
            if let Some(popped) = c.stack.pop() {
                c.scratch.put_bitset(popped);
            }
        }
        _ => {}
    }
}

/// The closure of a ChainContext subtable.
pub(crate) fn chain_closure(c: &mut Closure<'_>, st: D<'_>) {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            let cov = sets.coverage;
            let mut cur = c.scratch.take_bitset();
            cov.intersect_set(c.parent(), &mut cur);
            c.stack.push(cur);
            let n = sets.count;
            for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                if !c.previous_parent().has(g) {
                    continue;
                }
                let set = sets.set(i);
                chain_rule_set_closure(c, set, (sets.width, sets.width), g, [Vals::Glyph; 3], None);
            }
            if let Some(popped) = c.stack.pop() {
                c.scratch.put_bitset(popped);
            }
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, true);
            let cov = Cov(sets.coverage);
            if !cov.intersects(&c.glyphs) {
                return;
            }
            let mut cur = c.scratch.take_bitset();
            cov.intersect_set(c.parent(), &mut cur);
            if cur.is_empty() {
                c.scratch.put_bitset(cur);
                return;
            }
            let cd0 = Cls(sets.class(0));
            let cd1 = Cls(sets.class(1));
            let cd2 = Cls(sets.class(2));
            let vals = [Vals::Class(cd0), Vals::Class(cd1), Vals::Class(cd2)];
            let mut cur_classes = c.scratch.take_bitset();
            cd1.intersected_classes(&cur, &mut cur_classes);
            let idx0 = c.scratch.ensure_active_class(cd0, &c.glyphs);
            let idx1 = c.scratch.ensure_active_class(cd1, &c.glyphs);
            let idx2 = c.scratch.ensure_active_class(cd2, &c.glyphs);
            c.stack.push(cur);
            let mut cache = c.scratch.take_class_cache();
            let n = sets.count;
            for i in 0..n {
                let k = n32(i);
                if !cur_classes.has(k) {
                    continue;
                }
                let set = sets.set(i);
                if c.limit_exceeded() {
                    continue;
                }
                for rv in offset_views(set, 0, sets.width) {
                    if c.limit_exceeded() {
                        continue;
                    }
                    let r = chain_rule_view(rv, 2);
                    if c.scratch.active_slice_intersects(idx1, r.input)
                        && c.scratch.active_slice_intersects(idx2, r.lookahead)
                        && c.scratch.active_slice_intersects(idx0, r.backtrack)
                    {
                        recurse_lookups(
                            c,
                            u32::from(r.input_count),
                            r.input,
                            r.lookups,
                            k,
                            vals[1],
                            Some(&mut cache),
                        );
                    }
                }
            }
            c.scratch.put_class_cache(cache);
            c.scratch.put_bitset(cur_classes);
            if let Some(popped) = c.stack.pop() {
                c.scratch.put_bitset(popped);
            }
        }
        3 | 6 => {
            let ch = chain3_view(st);
            let first = Cov(st.follow(ch.input.first().unwrap_or(0)));
            if !first.intersects(&c.glyphs) {
                return;
            }
            let mut cur = c.scratch.take_bitset();
            first.intersect_set(c.parent(), &mut cur);
            c.stack.push(cur);
            let vals = [Vals::Cov(st); 3];
            let input = ch.input.slice_from(1);
            if chain_all_intersect_view(&c.glyphs, ch.backtrack, input, ch.lookahead, vals) {
                recurse_lookups(c, n32(ch.input.len()), input, ch.lookups, 0, vals[1], None);
            }
            if let Some(popped) = c.stack.pop() {
                c.scratch.put_bitset(popped);
            }
        }
        _ => {}
    }
}

/// `intersects` of a Context subtable.
pub(crate) fn context_intersects(st: D<'_>, glyphs: &BitSet) -> bool {
    let mut scratch = None;
    context_intersects_opt(st, glyphs, &mut scratch)
}

pub(crate) fn context_intersects_with_scratch(
    st: D<'_>,
    glyphs: &BitSet,
    scratch: &mut ClosureScratch,
) -> bool {
    let mut opt = Some(scratch);
    context_intersects_opt(st, glyphs, &mut opt)
}

fn context_intersects_opt(
    st: D<'_>,
    glyphs: &BitSet,
    scratch: &mut Option<&mut ClosureScratch>,
) -> bool {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            let cov = sets.coverage;
            let n = sets.count;
            cov.glyphs_iter()
                .take(n)
                .enumerate()
                .filter(|&(_, g)| glyphs.has(g))
                .any(|(i, _)| {
                    let set = sets.set(i);
                    offset_views(set, 0, 2).any(|r| {
                        all_intersect_view(glyphs, rule_view(r, sets.width).input, Vals::Glyph)
                    })
                })
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, false);
            let cov = Cov(sets.coverage);
            if !cov.intersects(glyphs) {
                return false;
            }
            let cd = Cls(sets.classes);
            let (mut retained, mut classes, idx) = match scratch {
                Some(s) => (
                    s.take_bitset(),
                    s.take_bitset(),
                    Some(s.ensure_active_class(cd, glyphs)),
                ),
                None => (BitSet::new(), BitSet::new(), None),
            };
            cov.intersect_set(glyphs, &mut retained);
            cd.intersected_classes(&retained, &mut classes);
            let n = sets.count;
            let hit = (0..n).any(|i| {
                let k = n32(i);
                classes.has(k)
                    && offset_views(sets.set(i), 0, sets.width).any(|r| {
                        let r = rule_view(r, 2);
                        match (&*scratch, idx) {
                            (Some(s), Some(id)) => s.active_slice_intersects(id, r.input),
                            _ => all_intersect_view(glyphs, r.input, Vals::Class(cd)),
                        }
                    })
            });
            if let Some(s) = scratch {
                s.put_bitset(retained);
                s.put_bitset(classes);
            }
            hit
        }
        3 | 6 => {
            let count = usize::from(st.u16(2));
            let covs = UintSliceView::new(st, 6, count, coverage_offset_width(st));
            if !Cov(st.follow(covs.first().unwrap_or(0))).intersects(glyphs) {
                return false;
            }
            all_intersect_view(glyphs, covs.slice_from(1), Vals::Cov(st))
        }
        _ => false,
    }
}

/// `intersects` of a ChainContext subtable.
pub(crate) fn chain_intersects(st: D<'_>, glyphs: &BitSet) -> bool {
    let mut scratch = None;
    chain_intersects_opt(st, glyphs, &mut scratch)
}

pub(crate) fn chain_intersects_with_scratch(
    st: D<'_>,
    glyphs: &BitSet,
    scratch: &mut ClosureScratch,
) -> bool {
    let mut opt = Some(scratch);
    chain_intersects_opt(st, glyphs, &mut opt)
}

fn chain_intersects_opt(
    st: D<'_>,
    glyphs: &BitSet,
    scratch: &mut Option<&mut ClosureScratch>,
) -> bool {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            let cov = sets.coverage;
            let n = sets.count;
            cov.glyphs_iter()
                .take(n)
                .enumerate()
                .filter(|&(_, g)| glyphs.has(g))
                .any(|(i, _)| {
                    let set = sets.set(i);
                    offset_views(set, 0, sets.width).any(|r| {
                        let r = chain_rule_view(r, sets.width);
                        chain_all_intersect_view(
                            glyphs,
                            r.backtrack,
                            r.input,
                            r.lookahead,
                            [Vals::Glyph; 3],
                        )
                    })
                })
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, true);
            let cov = Cov(sets.coverage);
            if !cov.intersects(glyphs) {
                return false;
            }
            let cd0 = Cls(sets.class(0));
            let cd1 = Cls(sets.class(1));
            let cd2 = Cls(sets.class(2));
            let vals = [Vals::Class(cd0), Vals::Class(cd1), Vals::Class(cd2)];
            let (mut retained, mut classes, idxs) = match scratch {
                Some(s) => {
                    let r = s.take_bitset();
                    let c = s.take_bitset();
                    let i0 = s.ensure_active_class(cd0, glyphs);
                    let i1 = s.ensure_active_class(cd1, glyphs);
                    let i2 = s.ensure_active_class(cd2, glyphs);
                    (r, c, Some((i0, i1, i2)))
                }
                None => (BitSet::new(), BitSet::new(), None),
            };
            cov.intersect_set(glyphs, &mut retained);
            cd1.intersected_classes(&retained, &mut classes);
            let n = sets.count;
            let hit = (0..n).any(|i| {
                let k = n32(i);
                classes.has(k)
                    && offset_views(sets.set(i), 0, sets.width).any(|r| {
                        let r = chain_rule_view(r, 2);
                        match (&*scratch, idxs) {
                            (Some(s), Some((i0, i1, i2))) => {
                                s.active_slice_intersects(i1, r.input)
                                    && s.active_slice_intersects(i2, r.lookahead)
                                    && s.active_slice_intersects(i0, r.backtrack)
                            }
                            _ => chain_all_intersect_view(
                                glyphs,
                                r.backtrack,
                                r.input,
                                r.lookahead,
                                vals,
                            ),
                        }
                    })
            });
            if let Some(s) = scratch {
                s.put_bitset(retained);
                s.put_bitset(classes);
            }
            hit
        }
        3 | 6 => {
            let ch = chain3_view(st);
            if !Cov(st.follow(ch.input.first().unwrap_or(0))).intersects(glyphs) {
                return false;
            }
            chain_all_intersect_view(
                glyphs,
                ch.backtrack,
                ch.input.slice_from(1),
                ch.lookahead,
                [Vals::Cov(st); 3],
            )
        }
        _ => false,
    }
}

fn recurse_records(c: &mut LookupClosure<'_, '_>, lookups: RecordSliceView<'_>) {
    for (_, index) in lookups.iter() {
        c.recurse(u32::from(index));
    }
}

/// The lookup closure of a Context subtable.
pub(crate) fn context_closure_lookups(c: &mut LookupClosure<'_, '_>, st: D<'_>) {
    let glyphs = c.glyphs;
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
                rule_set_closure_lookups(c, set, (2, sets.width), Vals::Glyph);
            }
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, false);
            if !Cov(sets.coverage).intersects(glyphs) {
                return;
            }
            let cd = Cls(sets.classes);
            let id = c.scratch.ensure_active_class(cd, glyphs);
            let n = sets.count;
            for i in 0..n {
                if !c
                    .scratch
                    .active_classes
                    .get(id)
                    .is_some_and(|(_, s)| s.has(n32(i)))
                {
                    continue;
                }
                let set = sets.set(i);
                if c.limit_exceeded() {
                    continue;
                }
                for rv in offset_views(set, 0, sets.width) {
                    if c.limit_exceeded() {
                        continue;
                    }
                    let r = rule_view(rv, 2);
                    if c.scratch.active_slice_intersects(id, r.input) {
                        recurse_records(c, r.lookups);
                    }
                }
            }
        }
        3 | 6 => {
            if !context_intersects_with_scratch(st, glyphs, &mut c.scratch) {
                return;
            }
            let count = usize::from(st.u16(2));
            let lookups = RecordSliceView::new(
                st,
                6usize.saturating_add(count.saturating_mul(usize::from(coverage_offset_width(st)))),
                usize::from(st.u16(4)),
            );
            recurse_records(c, lookups);
        }
        _ => {}
    }
}

fn rule_set_closure_lookups(
    c: &mut LookupClosure<'_, '_>,
    set: D<'_>,
    widths: (u8, u8),
    vals: Vals<'_>,
) {
    if c.limit_exceeded() {
        return;
    }
    for r in offset_views(set, 0, widths.0) {
        if c.limit_exceeded() {
            continue;
        }
        let r = rule_view(r, widths.1);
        if !all_intersect_view(c.glyphs, r.input, vals) {
            continue;
        }
        recurse_records(c, r.lookups);
    }
}

fn chain_rule_set_closure_lookups(
    c: &mut LookupClosure<'_, '_>,
    set: D<'_>,
    widths: (u8, u8),
    vals: [Vals<'_>; 3],
) {
    if c.limit_exceeded() {
        return;
    }
    for r in offset_views(set, 0, widths.0) {
        if c.limit_exceeded() {
            continue;
        }
        let r = chain_rule_view(r, widths.1);
        if !chain_all_intersect_view(c.glyphs, r.backtrack, r.input, r.lookahead, vals) {
            continue;
        }
        recurse_records(c, r.lookups);
    }
}

/// The lookup closure of a ChainContext subtable.
pub(crate) fn chain_closure_lookups(c: &mut LookupClosure<'_, '_>, st: D<'_>) {
    let glyphs = c.glyphs;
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
                chain_rule_set_closure_lookups(c, set, (sets.width, sets.width), [Vals::Glyph; 3]);
            }
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, true);
            if !Cov(sets.coverage).intersects(glyphs) {
                return;
            }
            let cd0 = Cls(sets.class(0));
            let cd1 = Cls(sets.class(1));
            let cd2 = Cls(sets.class(2));
            let i0 = c.scratch.ensure_active_class(cd0, glyphs);
            let i1 = c.scratch.ensure_active_class(cd1, glyphs);
            let i2 = c.scratch.ensure_active_class(cd2, glyphs);
            let n = sets.count;
            for i in 0..n {
                if !c
                    .scratch
                    .active_classes
                    .get(i1)
                    .is_some_and(|(_, s)| s.has(n32(i)))
                {
                    continue;
                }
                let set = sets.set(i);
                if c.limit_exceeded() {
                    continue;
                }
                for rv in offset_views(set, 0, sets.width) {
                    if c.limit_exceeded() {
                        continue;
                    }
                    let r = chain_rule_view(rv, 2);
                    if c.scratch.active_slice_intersects(i1, r.input)
                        && c.scratch.active_slice_intersects(i2, r.lookahead)
                        && c.scratch.active_slice_intersects(i0, r.backtrack)
                    {
                        recurse_records(c, r.lookups);
                    }
                }
            }
        }
        3 | 6 => {
            if !chain_intersects_with_scratch(st, glyphs, &mut c.scratch) {
                return;
            }
            recurse_records(c, chain3_view(st).lookups);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------
// Subsetting.

/// `serialize_lookuprecord_array`: the records whose lookup is kept,
/// renumbered; returns their number.
fn write_records(s: &mut Sub<'_, '_>, lookups: RecordSliceView<'_>) -> u32 {
    let map = s.lookup_map();
    let mut n = 0u32;
    for (seq, index) in lookups.iter() {
        let Some(&new) = map.get(&u32::from(index)) else {
            continue;
        };
        s.s.u16(seq);
        s.s.u16((new & 0xFFFF) as u16);
        n = n.wrapping_add(1);
    }
    n
}

/// `Rule::subset`: `mapping` is the glyph map (`None`) or a class map.
fn rule_subset(
    s: &mut Sub<'_, '_>,
    d: D<'_>,
    width: u8,
    klass_map: Option<&BTreeMap<u32, u32>>,
) -> bool {
    let r = rule_view(d, width);
    if r.input_count == 0 {
        return false;
    }
    let map_val = |v: u32| match klass_map {
        Some(m) => m.get(&v).copied(),
        None => s.p.glyphs.new_gid(v),
    };
    if !r.input.iter().all(|v| map_val(v).is_some()) {
        return false;
    }
    s.s.u16(r.input_count);
    let count_at = s.s.u16(0);
    for v in r.input.iter() {
        let mv = map_val(v).unwrap_or(0);
        if width == 3 {
            s.s.u24(mv);
        } else {
            s.s.u16((mv & 0xFFFF) as u16);
        }
    }
    let n = write_records(s, r.lookups);
    s.s.check_assign_u16(count_at, u64::from(n), sofel_write::Errors::INT_OVERFLOW)
}

/// `RuleSetOf::subset`.
fn rule_set_subset(
    s: &mut Sub<'_, '_>,
    set: D<'_>,
    widths: (u8, u8),
    klass_map: Option<&BTreeMap<u32, u32>>,
) -> bool {
    let snap = s.s.snapshot();
    let count_at = s.s.u16(0);
    let mut n = 0u16;
    for i in 0..usize::from(set.u16(0)) {
        let off = set.uint(
            2usize.saturating_add(i.saturating_mul(usize::from(widths.0))),
            widths.0,
        );
        if off == 0 {
            continue;
        }
        let r = set.follow(off);
        let o_snap = s.s.snapshot();
        let at = s.s.zeros(usize::from(widths.0));
        if s.serialize_subset(at, widths.0, |s| rule_subset(s, r, widths.1, klass_map)) {
            n = n.wrapping_add(1);
        } else {
            s.s.revert(o_snap);
        }
    }
    s.s.set_u16(count_at, n);
    if n == 0 {
        s.s.revert(snap);
    }
    n != 0
}

/// `ChainRule::subset`: glyph maps (`None`) or the three class maps.
fn chain_rule_subset(
    s: &mut Sub<'_, '_>,
    d: D<'_>,
    width: u8,
    maps: Option<[&BTreeMap<u32, u32>; 3]>,
) -> bool {
    let r = chain_rule_view(d, width);
    let lists = [r.backtrack, r.input, r.lookahead];
    match maps {
        None => {
            let gs = &s.p.layout.glyphset_gsub;
            if !lists.iter().all(|l| {
                l.iter()
                    .all(|g| gs.has(g) && s.p.glyphs.new_gid(g).is_some())
            }) {
                return false;
            }
        }
        Some(m) => {
            if !lists
                .iter()
                .zip(m.iter())
                .all(|(l, map)| l.iter().all(|v| map.contains_key(&v)))
            {
                return false;
            }
        }
    }
    let counts = [
        n16(r.backtrack.len()),
        r.input_count,
        n16(r.lookahead.len()),
    ];
    for (idx, (count, values)) in counts.iter().zip(lists.iter()).enumerate() {
        s.s.u16(*count);
        for v in values.iter() {
            let mv = match maps {
                None => s.p.glyphs.new_gid(v).unwrap_or(0),
                Some(m) => m.get(idx).and_then(|map| map.get(&v).copied()).unwrap_or(0),
            };
            if width == 3 {
                s.s.u24(mv);
            } else {
                s.s.u16((mv & 0xFFFF) as u16);
            }
        }
    }
    let count_at = s.s.u16(n16(r.lookups.len()));
    let n = write_records(s, r.lookups);
    s.s.check_assign_u16(count_at, u64::from(n), sofel_write::Errors::INT_OVERFLOW);
    true
}

/// `ChainRuleSetOf::subset`.
fn chain_rule_set_subset(
    s: &mut Sub<'_, '_>,
    set: D<'_>,
    widths: (u8, u8),
    maps: Option<[&BTreeMap<u32, u32>; 3]>,
) -> bool {
    let snap = s.s.snapshot();
    let count_at = s.s.u16(0);
    let mut n = 0u16;
    for i in 0..usize::from(set.u16(0)) {
        let off = set.uint(
            2usize.saturating_add(i.saturating_mul(usize::from(widths.0))),
            widths.0,
        );
        if off == 0 {
            continue;
        }
        let r = set.follow(off);
        let o_snap = s.s.snapshot();
        let at = s.s.zeros(usize::from(widths.0));
        if s.serialize_subset(at, widths.0, |s| chain_rule_subset(s, r, widths.1, maps)) {
            n = n.wrapping_add(1);
        } else {
            s.s.revert(o_snap);
        }
    }
    s.s.set_u16(count_at, n);
    if n == 0 {
        s.s.revert(snap);
    }
    n != 0
}

/// Subsets a Context subtable.
pub(crate) fn context_subset(s: &mut Sub<'_, '_>, st: D<'_>) -> bool {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            s.s.u16(st.u16(0));
            let outer: u8 = if sets.width == 3 { 4 } else { 2 };
            let cov_at = s.s.zeros(usize::from(outer));
            let count_at = s.s.zeros(usize::from(sets.width));
            let cov = sets.coverage;
            let n = sets.count;
            let mut new_cov = Vec::new();
            let mut count = 0u32;
            for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                if !s.p.layout.glyphset_gsub.has(g) {
                    continue;
                }
                let set = sets.set(i);
                if set.is_null() {
                    continue;
                }
                if s.offset_append(sets.width, |s| {
                    rule_set_subset(s, set, (2, sets.width), None)
                }) {
                    count = count.wrapping_add(1);
                    new_cov.push(s.p.glyphs.new_gid(g).unwrap_or(crate::set::INVALID));
                }
            }
            if sets.width == 3 {
                s.s.set_u24(count_at, count)
            } else {
                s.s.set_u16(count_at, n16(count as usize))
            }
            s.serialize_serialize(cov_at, outer, |s| s.coverage(&new_cov));
            !new_cov.is_empty()
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, false);
            s.s.u16(st.u16(0));
            let cov_at = s.s.zeros(usize::from(sets.outer));
            let cd_at = s.s.zeros(usize::from(sets.outer));
            let count_at = s.s.zeros(usize::from(sets.width));
            let cov_d = sets.coverage;
            if !s.serialize_subset_opt(cov_at, sets.outer, cov_d, |s| s.coverage_subset(Cov(cov_d)))
            {
                return false;
            }
            let cd = sets.classes;
            let mut klass_map = BTreeMap::new();
            s.serialize_subset_opt(cd_at, sets.outer, cd, |s| {
                s.class_def_subset(Cls(cd), Some(&mut klass_map), true, true, None)
            });
            let mut retained = BitSet::new();
            Cov(cov_d).intersect_set(&s.p.layout.glyphset_gsub, &mut retained);
            let mut classes = BitSet::new();
            Cls(cd).intersected_classes(&retained, &mut classes);
            let mut non_zero: Option<usize> = None;
            let mut index = 0usize;
            let mut snapshot = s.s.snapshot();
            let n = sets.count;
            for i in 0..n {
                let k = n32(i);
                if !klass_map.contains_key(&k) {
                    continue;
                }
                let at = s.s.zeros(usize::from(sets.width));
                let set = sets.set(i);
                let ok = classes.has(k)
                    && s.serialize_subset_opt(at, sets.width, set, |s| {
                        rule_set_subset(s, set, (sets.width, 2), Some(&klass_map))
                    });
                if ok {
                    non_zero = Some(index);
                    snapshot = s.s.snapshot();
                }
                index = index.wrapping_add(1);
            }
            let Some(nz) = non_zero else {
                return false;
            };
            s.s.revert(snapshot);
            if sets.width == 3 {
                s.s.set_u24(count_at, n32(nz.saturating_add(1)));
            } else {
                s.s.set_u16(count_at, n16(nz.saturating_add(1)));
            }
            true
        }
        3 | 6 => {
            s.s.u16(st.u16(0));
            let width = coverage_offset_width(st);
            let count = usize::from(st.u16(2));
            s.s.u16(n16(count));
            let lc_at = s.s.u16(0);
            for off in UintSliceView::new(st, 6, count, width).iter() {
                let c = st.follow(off);
                let at = s.s.zeros(usize::from(width));
                if !s.serialize_subset_opt(at, width, c, |s| s.coverage_subset(Cov(c))) {
                    return false;
                }
            }
            let lookups = RecordSliceView::new(
                st,
                6usize.saturating_add(count.saturating_mul(usize::from(coverage_offset_width(st)))),
                usize::from(st.u16(4)),
            );
            let n = write_records(s, lookups);
            s.s.check_assign_u16(lc_at, u64::from(n), sofel_write::Errors::INT_OVERFLOW)
        }
        _ => false,
    }
}

/// Subsets a ChainContext subtable.
pub(crate) fn chain_subset(s: &mut Sub<'_, '_>, st: D<'_>) -> bool {
    match st.u16(0) {
        1 | 4 => {
            let sets = GlyphRuleSets::new(st);
            s.s.u16(st.u16(0));
            let outer: u8 = if sets.width == 3 { 4 } else { 2 };
            let cov_at = s.s.zeros(usize::from(outer));
            let count_at = s.s.zeros(usize::from(sets.width));
            let cov = sets.coverage;
            let n = sets.count;
            let mut new_cov = Vec::new();
            let mut count = 0u32;
            for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                if !s.p.layout.glyphset_gsub.has(g) {
                    continue;
                }
                let set = sets.set(i);
                if set.is_null() {
                    continue;
                }
                if s.offset_append(sets.width, |s| {
                    chain_rule_set_subset(s, set, (sets.width, sets.width), None)
                }) {
                    count = count.wrapping_add(1);
                    new_cov.push(s.p.glyphs.new_gid(g).unwrap_or(crate::set::INVALID));
                }
            }
            if sets.width == 3 {
                s.s.set_u24(count_at, count)
            } else {
                s.s.set_u16(count_at, n16(count as usize))
            }
            s.serialize_serialize(cov_at, outer, |s| s.coverage(&new_cov));
            !new_cov.is_empty()
        }
        2 | 5 => {
            let sets = ClassRuleSets::new(st, true);
            s.s.u16(st.u16(0));
            let cov_at = s.s.zeros(usize::from(sets.outer));
            let ats = [0; 3].map(|_| s.s.zeros(usize::from(sets.outer)));
            let count_at = s.s.u16(0);
            let cov_d = sets.coverage;
            s.serialize_subset_opt(cov_at, sets.outer, cov_d, |s| s.coverage_subset(Cov(cov_d)));
            let mut maps: [BTreeMap<u32, u32>; 3] = Default::default();
            for (j, (at, map)) in ats.iter().zip(maps.iter_mut()).enumerate() {
                let cd = sets.class(j);
                s.serialize_subset_opt(*at, sets.outer, cd, |s| {
                    s.class_def_subset(Cls(cd), Some(map), true, true, None)
                });
            }
            let input_cd = Cls(sets.class(1));
            let mut retained = BitSet::new();
            Cov(cov_d).intersect_set(&s.p.layout.glyphset_gsub, &mut retained);
            let mut classes = BitSet::new();
            input_cd.intersected_classes(&retained, &mut classes);
            let mut non_zero: Option<usize> = None;
            let mut index = 0usize;
            let mut last = s.s.snapshot();
            let n = sets.count;
            let refs = [&maps[0], &maps[1], &maps[2]];
            for i in 0..n {
                let k = n32(i);
                if !maps[1].contains_key(&k) {
                    continue;
                }
                let at = s.s.zeros(usize::from(sets.width));
                let set = sets.set(i);
                let ok = classes.has(k)
                    && s.serialize_subset_opt(at, sets.width, set, |s| {
                        chain_rule_set_subset(s, set, (sets.width, 2), Some(refs))
                    });
                if ok {
                    last = s.s.snapshot();
                    non_zero = Some(index);
                }
                index = index.wrapping_add(1);
            }
            let Some(nz) = non_zero else {
                return false;
            };
            if index > nz {
                s.s.revert(last);
            }
            s.s.set_u16(count_at, n16(nz.wrapping_add(1)));
            true
        }
        3 | 6 => {
            s.s.u16(st.u16(0));
            let width = coverage_offset_width(st);
            let ch = chain3_view(st);
            for list in [ch.backtrack, ch.input, ch.lookahead] {
                s.s.u16(0);
                let count_at = s.s.len().wrapping_sub(2);
                let mut n = 0u16;
                for off in list.iter() {
                    let c = st.follow(off);
                    let at = s.s.zeros(usize::from(width));
                    n = n.wrapping_add(1);
                    s.s.set_u16(count_at, n);
                    if !s.serialize_subset_opt(at, width, c, |s| s.coverage_subset(Cov(c))) {
                        return false;
                    }
                }
            }
            let lc_at = s.s.u16(n16(ch.lookups.len()));
            let n = write_records(s, ch.lookups);
            s.s.check_assign_u16(lc_at, u64::from(n), sofel_write::Errors::INT_OVERFLOW)
        }
        _ => false,
    }
}
