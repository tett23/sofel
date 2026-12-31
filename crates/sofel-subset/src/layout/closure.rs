//! The GSUB glyph closure (`hb_closure_context_t`,
//! `hb_ot_layout_lookups_substitute_closure`), the lookup closure of GSUB
//! and GPOS (`hb_closure_lookups_context_t`, `GSUBGPOS::closure_lookups`)
//! and the subtable `intersects` tests.

use alloc::vec::Vec;

use super::context::{self, ClosureScratch};
use super::data::{Cov, D};
use super::limits::{CLOSURE_MAX_STAGES, MAX_LOOKUP_VISIT_COUNT, MAX_NESTING_LEVEL};
use super::{Gsubgpos, Kind, subtables_iter};
use crate::bits::BitSet;
use crate::set::INVALID;

/// The glyph closure state (`hb_closure_context_t`).
pub(crate) struct Closure<'a> {
    pub table: Gsubgpos<'a>,
    pub num_glyphs: u32,
    pub glyphs: BitSet,
    pub output: BitSet,
    pub stack: Vec<BitSet>,
    pub scratch: ClosureScratch,
    nesting_left: u32,
    lookup_count: u32,
}

impl<'a> Closure<'a> {
    fn new(table: Gsubgpos<'a>, num_glyphs: u32, glyphs: BitSet) -> Closure<'a> {
        let mut scratch = ClosureScratch::default();
        scratch.prepare_done(table.lookup_count());
        Closure {
            table,
            num_glyphs,
            glyphs,
            output: BitSet::new(),
            stack: Vec::new(),
            scratch,
            nesting_left: MAX_NESTING_LEVEL,
            lookup_count: 0,
        }
    }

    /// `parent_active_glyphs`.
    pub fn parent(&self) -> &BitSet {
        self.stack.last().unwrap_or(&self.glyphs)
    }

    /// `previous_parent_active_glyphs`.
    pub fn previous_parent(&self) -> &BitSet {
        match self.stack.len() {
            0 | 1 => &self.glyphs,
            n => self.stack.get(n.wrapping_sub(2)).unwrap_or(&self.glyphs),
        }
    }

    /// `lookup_limit_exceeded`.
    pub fn limit_exceeded(&self) -> bool {
        self.lookup_count > MAX_LOOKUP_VISIT_COUNT
    }

    fn should_visit(&mut self, index: u32) -> bool {
        let over = self.lookup_count > MAX_LOOKUP_VISIT_COUNT;
        self.lookup_count = self.lookup_count.saturating_add(1);
        if over {
            return false;
        }
        !self.is_done(index)
    }

    fn is_done(&mut self, index: u32) -> bool {
        const FULL_GLYPHS_BIT: u64 = 1u64 << 63;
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
                return true;
            }
            if top_level {
                *cnt = full_marker;
                return false;
            }
            if *cnt != pop {
                *cnt = pop;
                covered.clear();
            }
            if parent.is_subset(covered) {
                return true;
            }
            covered.union(parent);
            false
        } else {
            let entry = self
                .scratch
                .done_extra
                .entry(index)
                .or_insert_with(|| (u64::MAX, BitSet::new()));
            if entry.0 == full_marker {
                return true;
            }
            if top_level {
                entry.0 = full_marker;
                return false;
            }
            if entry.0 != pop {
                entry.0 = pop;
                entry.1.clear();
            }
            if parent.is_subset(&entry.1) {
                return true;
            }
            entry.1.union(parent);
            false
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

    /// `recurse`: the closure of lookup `index` from a contextual rule.
    pub fn recurse(&mut self, index: u32, covered: &mut BitSet, seq: u32, end: u32) {
        if self.nesting_left == 0 {
            return;
        }
        self.nesting_left = self.nesting_left.wrapping_sub(1);
        if self.should_visit(index) {
            let lookup = self.table.lookup(index as usize);
            if may_have_non_1to1(lookup, true) {
                covered.add_range(seq, end);
            }
            self.dispatch(lookup);
        }
        self.nesting_left = self.nesting_left.wrapping_add(1);
    }

    fn lookup_closure(&mut self, index: u32) {
        if !self.should_visit(index) {
            return;
        }
        let lookup = self.table.lookup(index as usize);
        self.dispatch(lookup);
        self.flush();
    }

    fn dispatch(&mut self, lookup: D<'a>) {
        for (k, st) in subtables_iter(lookup, true) {
            self.subtable(k, st);
        }
    }

    fn subtable(&mut self, k: Kind, st: D<'a>) {
        match k {
            Kind::SingleSubst => self.single(st),
            Kind::MultipleSubst | Kind::AlternateSubst => {
                let Some(sets) = super::data::SequenceSets::new(st) else {
                    return;
                };
                let parent = self.stack.last().unwrap_or(&self.glyphs);
                for (i, g) in sets.coverage().glyphs_iter().take(sets.count()).enumerate() {
                    if parent.has(g)
                        && let Some(seq) = sets.sequence(i)
                    {
                        seq.for_each(|out| self.output.add(out));
                    }
                }
            }
            Kind::LigatureSubst => {
                let Some(sets) = super::data::SequenceSets::new(st) else {
                    return;
                };
                let parent = self.stack.last().unwrap_or(&self.glyphs);
                for (i, g) in sets.coverage().glyphs_iter().take(sets.count()).enumerate() {
                    if parent.has(g) {
                        for lig in super::data::ligatures(sets.set(i), sets.width) {
                            if ligature_intersects(lig, sets.width, &self.glyphs) {
                                self.output.add(lig.uint(0, sets.width));
                            }
                        }
                    }
                }
            }
            Kind::Context => context::context_closure(self, st),
            Kind::ChainContext => context::chain_closure(self, st),
            Kind::ReverseChain => {
                if !reverse_intersects(st, &self.glyphs) {
                    return;
                }
                let (cov, width, _, subst) = reverse_parts(st);
                let n = subst.uint(0, width) as usize;
                let parent = self.stack.last().unwrap_or(&self.glyphs);
                for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                    if parent.has(g) {
                        self.output.add(subst.uint(
                            i.saturating_add(1).saturating_mul(usize::from(width)),
                            width,
                        ));
                    }
                }
            }
            _ => {}
        }
    }

    fn single(&mut self, st: D<'a>) {
        let sub = super::data::SingleSubst(st);
        let cov = sub.coverage();
        match st.u16(0) {
            1 | 3 => {
                let d = sub.operand(0);
                let mask = sub.mask();
                if cov.population() >= u64::from(mask) {
                    return;
                }
                let mut inter = self.scratch.take_bitset();
                {
                    let parent = self.stack.last().unwrap_or(&self.glyphs);
                    cov.intersect_set(parent, &mut inter);
                }
                let min_before = inter.min();
                let max_before = inter.max();
                let min_after = min_before.wrapping_add(d) & mask;
                let max_after = max_before.wrapping_add(d) & mask;
                if inter.len() == u64::from(max_before.wrapping_sub(min_before).wrapping_add(1))
                    && ((min_before <= min_after && min_after <= max_before)
                        || (min_before <= max_after && max_after <= max_before))
                {
                    self.scratch.put_bitset(inter);
                    return;
                }
                for g in inter.iter() {
                    self.output.add(g.wrapping_add(d) & mask);
                }
                self.scratch.put_bitset(inter);
            }
            2 | 4 => {
                let n = sub.operand(0) as usize;
                let parent = self.stack.last().unwrap_or(&self.glyphs);
                if n as u64 > parent.len().saturating_mul(4) {
                    for g in parent.iter() {
                        let Some(i) = cov.get(g) else { continue };
                        let i = i as usize;
                        if i >= n {
                            continue;
                        }
                        self.output.add(sub.operand(i.saturating_add(1)));
                    }
                } else {
                    for (i, g) in cov.glyphs_iter().take(n).enumerate() {
                        if parent.has(g) {
                            self.output.add(sub.operand(i.saturating_add(1)));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// `Ligature::intersects`: every component is in `glyphs`.
pub(crate) fn ligature_intersects(lig: D<'_>, width: u8, glyphs: &BitSet) -> bool {
    super::data::components(lig, width).all(|g| glyphs.has(g))
}

/// Coverage, operand width, context arrays and substitutes of a reverse chaining lookup.
pub(crate) fn reverse_parts(st: D<'_>) -> (Cov<'_>, u8, [D<'_>; 2], D<'_>) {
    let (cov, width, start) = if st.u16(0) == 2 {
        (st.off32(2), 3u8, 6)
    } else {
        (st.off16(2), 2, 4)
    };
    let next =
        |a: D<'_>| 2usize.saturating_add(usize::from(a.u16(0)).saturating_mul(usize::from(width)));
    let back = st.at(start);
    let ahead = back.at(next(back));
    (Cov(cov), width, [back, ahead], ahead.at(next(ahead)))
}

fn reverse_intersects(st: D<'_>, glyphs: &BitSet) -> bool {
    if !matches!(st.u16(0), 1 | 2) {
        return false;
    }
    let (cov, width, contexts, _) = reverse_parts(st);
    cov.intersects(glyphs)
        && contexts.iter().all(|arr| {
            (0..usize::from(arr.u16(0))).all(|i| {
                let at = 2usize.saturating_add(i.saturating_mul(usize::from(width)));
                Cov(st.follow(arr.uint(at, width))).intersects(glyphs)
            })
        })
}

/// `may_have_non_1to1` of a GSUB lookup.
pub(crate) fn may_have_non_1to1(lookup: D<'_>, gsub: bool) -> bool {
    subtables_iter(lookup, gsub).any(|(k, _)| {
        matches!(
            k,
            Kind::MultipleSubst | Kind::LigatureSubst | Kind::Context | Kind::ChainContext
        )
    })
}

/// Whether a subtable applies to some glyph of `glyphs` (`intersects`).
pub(crate) fn subtable_intersects(k: Kind, st: D<'_>, glyphs: &BitSet) -> bool {
    subtable_intersects_opt(k, st, glyphs, None)
}

fn subtable_intersects_opt(
    k: Kind,
    st: D<'_>,
    glyphs: &BitSet,
    scratch: Option<&mut ClosureScratch>,
) -> bool {
    let cov = Cov(st.off16(2));
    match k {
        Kind::SingleSubst => {
            matches!(st.u16(0), 1..=4) && super::data::SingleSubst(st).coverage().intersects(glyphs)
        }
        Kind::MultipleSubst | Kind::AlternateSubst => super::data::SequenceSets::new(st)
            .is_some_and(|sets| sets.coverage().intersects(glyphs)),
        Kind::LigatureSubst => super::data::SequenceSets::new(st).is_some_and(|sets| {
            sets.coverage()
                .glyphs_iter()
                .take(sets.count())
                .enumerate()
                .any(|(i, g)| {
                    glyphs.has(g)
                        && super::data::ligatures(sets.set(i), sets.width)
                            .any(|lig| ligature_intersects(lig, sets.width, glyphs))
                })
        }),
        Kind::Context => match scratch {
            Some(s) => context::context_intersects_with_scratch(st, glyphs, s),
            None => context::context_intersects(st, glyphs),
        },
        Kind::ChainContext => match scratch {
            Some(s) => context::chain_intersects_with_scratch(st, glyphs, s),
            None => context::chain_intersects(st, glyphs),
        },
        Kind::ReverseChain => reverse_intersects(st, glyphs),
        Kind::SinglePos => match st.u16(0) {
            1 | 2 => cov.intersects(glyphs),
            3 | 4 => Cov(st.off32(2)).intersects(glyphs),
            _ => false,
        },
        Kind::PairPos => match st.u16(0) {
            1 | 3 => super::gpos::pair1_intersects(st, glyphs),
            2 => cov.intersects(glyphs) && super::data::Cls(st.off16(10)).intersects(glyphs),
            4 => {
                Cov(st.off32(2)).intersects(glyphs)
                    && super::data::Cls(st.off32(14)).intersects(glyphs)
            }
            _ => false,
        },
        Kind::CursivePos => match st.u16(0) {
            1 => cov.intersects(glyphs),
            2 => Cov(st.off32(2)).intersects(glyphs),
            _ => false,
        },
        Kind::MarkBasePos | Kind::MarkLigPos | Kind::MarkMarkPos => match st.u16(0) {
            1 => cov.intersects(glyphs) && Cov(st.off16(4)).intersects(glyphs),
            2 => Cov(st.off32(2)).intersects(glyphs) && Cov(st.off32(6)).intersects(glyphs),
            _ => false,
        },
        Kind::Unknown => false,
    }
}

fn lookup_intersects_with_scratch(
    lookup: D<'_>,
    gsub: bool,
    glyphs: &BitSet,
    scratch: &mut ClosureScratch,
) -> bool {
    subtables_iter(lookup, gsub)
        .any(|(k, st)| subtable_intersects_opt(k, st, glyphs, Some(scratch)))
}

/// `hb_ot_layout_lookups_substitute_closure`: grows `glyphs` by the
/// substitutions of `lookups`.
pub(crate) fn substitute_closure(
    table: Gsubgpos<'_>,
    num_glyphs: u32,
    lookups: &BitSet,
    glyphs: BitSet,
) -> BitSet {
    let mut c = Closure::new(table, num_glyphs, glyphs);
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

/// The lookup closure state (`hb_closure_lookups_context_t`).
pub(crate) struct LookupClosure<'a, 'g> {
    pub table: Gsubgpos<'a>,
    pub glyphs: &'g BitSet,
    pub scratch: ClosureScratch,
    visited: BitSet,
    inactive: BitSet,
    nesting_left: u32,
    lookup_count: u32,
}

impl<'a> LookupClosure<'a, '_> {
    /// `lookup_limit_exceeded`.
    pub fn limit_exceeded(&self) -> bool {
        self.lookup_count > MAX_LOOKUP_VISIT_COUNT
    }

    /// `recurse`.
    pub fn recurse(&mut self, index: u32) {
        if self.nesting_left == 0 {
            return;
        }
        if self.limit_exceeded() || self.visited.has(index) {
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
        let lookup = self.table.lookup(index as usize);
        if !lookup_intersects_with_scratch(lookup, self.table.gsub, self.glyphs, &mut self.scratch)
        {
            self.inactive.add(index);
            return;
        }
        for (k, st) in subtables_iter(lookup, self.table.gsub) {
            match k {
                Kind::Context => context::context_closure_lookups(self, st),
                Kind::ChainContext => context::chain_closure_lookups(self, st),
                _ => {}
            }
        }
    }
}

/// `GSUBGPOS::closure_lookups`: adds the lookups reached from `lookups`
/// through contextual rules that apply to `glyphs`, and removes the
/// lookups that apply to none of them.
pub(crate) fn closure_lookups(table: Gsubgpos<'_>, glyphs: &BitSet, lookups: &mut BitSet) {
    let mut c = LookupClosure {
        table,
        glyphs,
        scratch: ClosureScratch::default(),
        visited: BitSet::new(),
        inactive: BitSet::new(),
        nesting_left: MAX_NESTING_LEVEL,
        lookup_count: 0,
    };
    let mut roots = core::mem::take(&mut c.scratch.scratch_gids);
    roots.clear();
    roots.extend(lookups.iter());
    for &i in &roots {
        c.lookup(i);
    }
    lookups.union(&c.visited);
    lookups.subtract(&c.inactive);
}
