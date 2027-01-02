//! Which lookups can start at a glyph, answered per glyph.
//!
//! A lookup's digest rules out most lookups for a run, but every lookup it
//! lets through still scans the run, and every subtable of a hit is tried.
//! [`GlyphLookups`] keeps, for each glyph seen, one bit per lookup of the
//! table: whether some subtable covers the glyph. [`Candidates`] keeps,
//! for each pair of a lookup and a glyph, the subtables that cover it, in
//! order. Both are filled as glyphs are met and live in the buffer.

use alloc::vec::Vec;

use super::slots::Slots;

const PAGE: usize = 32;
/// Pages for 65,536 glyphs, and the one that answers "unknown".
const DIR: usize = 2048;
/// The pages taken for a start: enough for short lines of one script.
const FIRST_PAGES: usize = 4;
/// The largest number of words of all pages of one table (2 MiB).
const MAX_WORDS: usize = 256 * 1024;

/// One bit per glyph and lookup.
#[derive(Clone, Debug, Default)]
pub(crate) struct GlyphLookups {
    /// Words per glyph.
    words: usize,
    /// The lookups whose bits are exact; the others' bits are set.
    active: Vec<u64>,
    dir: Vec<u16>,
    /// Page 0 is all ones: a glyph not filled may start any lookup.
    bits: Vec<u64>,
    known: Vec<u32>,
}

#[inline(always)]
fn split(glyph: u32) -> (usize, usize) {
    ((glyph >> 5) as usize, (glyph & 31) as usize)
}

impl GlyphLookups {
    pub(crate) fn clear(&mut self) {
        self.words = 0;
        self.active.clear();
        self.bits.clear();
        self.known.clear();
        self.dir.fill(0);
    }

    /// Makes the bits of `lookups` exact for glyphs filled from now on;
    /// drops what is known when that adds a lookup.
    #[inline]
    pub(crate) fn activate(&mut self, lookups: &[u64]) {
        if self.words == 1
            && let ([a], [l]) = (self.active.as_slice(), lookups)
            && (l & !a) == 0
        {
            return;
        }
        if self.words == lookups.len() && self.active.iter().zip(lookups).all(|(a, l)| l & !a == 0)
        {
            return;
        }
        self.activate_rebuild(lookups);
    }

    #[cold]
    #[inline(never)]
    fn activate_rebuild(&mut self, lookups: &[u64]) {
        let mut active = core::mem::take(&mut self.active);
        if self.words != lookups.len() {
            active.clear();
        }
        self.clear();
        active.resize(lookups.len(), 0);
        for (a, l) in active.iter_mut().zip(lookups) {
            *a |= l;
        }
        self.active = active;
        self.words = lookups.len();
        self.dir.resize(DIR, 0);
        self.add_page();
    }

    /// Takes the memory of the first pages for `words` words of lookups.
    pub(crate) fn reserve(&mut self, words: usize) {
        if words != 0 && self.dir.capacity() == 0 {
            self.dir.reserve_exact(DIR);
            self.active.reserve_exact(words);
            self.bits
                .reserve_exact(PAGE.wrapping_mul(words).wrapping_mul(FIRST_PAGES));
            self.known.reserve_exact(FIRST_PAGES);
        }
    }

    fn add_page(&mut self) {
        let end = self.bits.len().wrapping_add(PAGE.wrapping_mul(self.words));
        self.bits.resize(end, u64::MAX);
        self.known.push(0);
    }

    pub(crate) fn active(&self) -> &[u64] {
        &self.active
    }

    #[inline(always)]
    fn at(&self, glyph: u32) -> usize {
        let (page, slot) = split(glyph);
        usize::from(self.dir.get(page).copied().unwrap_or(0))
            .wrapping_mul(PAGE)
            .wrapping_add(slot)
            .wrapping_mul(self.words)
    }

    /// Whether the glyph has been filled.
    #[inline(always)]
    pub(crate) fn knows(&self, glyph: u32) -> bool {
        let (page, slot) = split(glyph);
        let page = usize::from(self.dir.get(page).copied().unwrap_or(0));
        self.known
            .get(page)
            .is_some_and(|k| k & (1u32 << slot) != 0)
    }

    /// The bits of lookups `64 * word..` for the glyph.
    #[inline(always)]
    pub(crate) fn word(&self, glyph: u32, word: usize) -> u64 {
        self.bits
            .get(self.at(glyph).wrapping_add(word))
            .copied()
            .unwrap_or(u64::MAX)
    }

    /// Reads the bits of lookups `64 * word..` for every glyph in `cps` into `dst`,
    /// returning their bitwise OR.
    #[inline]
    pub(crate) fn load_word_into(&self, word: usize, cps: &[u32], dst: &mut [u64]) -> u64 {
        let words = self.words;
        let dir = self.dir.as_slice();
        let bits = self.bits.as_slice();
        let mut all = 0u64;
        if words == 1 && word == 0 {
            for (&cp, slot_dst) in cps.iter().zip(dst.iter_mut()) {
                let (page, slot) = split(cp);
                let p = usize::from(dir.get(page).copied().unwrap_or(0));
                let b = bits
                    .get(p.wrapping_mul(PAGE).wrapping_add(slot))
                    .copied()
                    .unwrap_or(u64::MAX);
                all |= b;
                *slot_dst = b;
            }
            return all;
        }
        for (&cp, slot_dst) in cps.iter().zip(dst.iter_mut()) {
            let (page, slot) = split(cp);
            let p = usize::from(dir.get(page).copied().unwrap_or(0));
            let idx = p
                .wrapping_mul(PAGE)
                .wrapping_add(slot)
                .wrapping_mul(words)
                .wrapping_add(word);
            let b = bits.get(idx).copied().unwrap_or(u64::MAX);
            all |= b;
            *slot_dst = b;
        }
        all
    }

    /// Collects word-0 lookup bits for `cps` into `out` and ORs them into `all`.
    /// Stops and returns the relative index and glyph on the first unknown glyph.
    #[inline]
    pub(crate) fn collect_word0_into(
        &self,
        cps: &[u32],
        out: &mut [u64],
        all: &mut u64,
    ) -> Option<(usize, u32)> {
        if self.words != 1 {
            return cps.first().copied().map(|cp| (0, cp));
        }
        let Some(dir) = self.dir.first_chunk::<DIR>() else {
            return cps.first().copied().map(|cp| (0, cp));
        };
        let (pages_bits, _) = self.bits.as_chunks::<PAGE>();
        let page_count = pages_bits.len().min(self.known.len());
        let (Some(pages_bits), Some(known)) =
            (pages_bits.get(..page_count), self.known.get(..page_count))
        else {
            return cps.first().copied().map(|cp| (0, cp));
        };
        let mut acc = *all;
        for (i, (&cp, dst)) in cps.iter().zip(out.iter_mut()).enumerate() {
            if cp >> 16 != 0 {
                *all = acc;
                return Some((i, cp));
            }
            let page = ((cp >> 5) as usize) & (DIR - 1);
            let Some(&p) = dir.get(page) else {
                *all = acc;
                return Some((i, cp));
            };
            if p == 0 {
                *all = acc;
                return Some((i, cp));
            }
            let p_idx = usize::from(p);
            let (Some(page_bits), Some(&k)) = (pages_bits.get(p_idx), known.get(p_idx)) else {
                *all = acc;
                return Some((i, cp));
            };
            let slot = (cp & 31) as usize;
            if ((k >> slot) & 1) == 0 {
                *all = acc;
                return Some((i, cp));
            }
            let b = page_bits.get(slot).copied().unwrap_or(u64::MAX);
            acc |= b;
            *dst = b;
        }
        if out.len() < cps.len() {
            *all = acc;
            return cps.get(out.len()).copied().map(|cp| (out.len(), cp));
        }
        *all = acc;
        None
    }

    /// Collects multi-word lookup bits for `cps` into `present` and word-0 bits into `out_word0`.
    /// Stops and returns the relative index and glyph on the first unknown glyph.
    #[inline]
    pub(crate) fn collect_words_into(
        &self,
        cps: &[u32],
        out_word0: &mut [u64],
        present: &mut [u64],
    ) -> Option<(usize, u32)> {
        let words = self.words;
        if words == 0 || present.len() != words {
            return cps.first().copied().map(|cp| (0, cp));
        }
        let Some(dir) = self.dir.first_chunk::<DIR>() else {
            return cps.first().copied().map(|cp| (0, cp));
        };
        let known = &self.known;
        if words == 2 {
            let (pairs, _) = self.bits.as_chunks::<2>();
            let Some([s0, s1]) = present.first_chunk_mut::<2>() else {
                return cps.first().copied().map(|cp| (0, cp));
            };
            let (mut p0, mut p1) = (*s0, *s1);
            let mut hit = None;
            for (i, (&cp, dst)) in cps.iter().zip(out_word0.iter_mut()).enumerate() {
                if cp >> 16 != 0 {
                    hit = Some((i, cp));
                    break;
                }
                let page = ((cp >> 5) as usize) & (DIR - 1);
                let Some(&p) = dir.get(page) else {
                    hit = Some((i, cp));
                    break;
                };
                if p == 0 {
                    hit = Some((i, cp));
                    break;
                }
                let p_idx = usize::from(p);
                let slot = (cp & 31) as usize;
                let Some(&k) = known.get(p_idx) else {
                    hit = Some((i, cp));
                    break;
                };
                if ((k >> slot) & 1) == 0 {
                    hit = Some((i, cp));
                    break;
                }
                let Some(&[b0, b1]) = pairs.get(p_idx.wrapping_mul(PAGE).wrapping_add(slot)) else {
                    hit = Some((i, cp));
                    break;
                };
                p0 |= b0;
                p1 |= b1;
                *dst = b0;
            }
            *s0 = p0;
            *s1 = p1;
            if hit.is_some() {
                return hit;
            }
            if out_word0.len() < cps.len() {
                return cps
                    .get(out_word0.len())
                    .copied()
                    .map(|cp| (out_word0.len(), cp));
            }
            return None;
        }
        if words == 3 {
            let (triples, _) = self.bits.as_chunks::<3>();
            let Some([s0, s1, s2]) = present.first_chunk_mut::<3>() else {
                return cps.first().copied().map(|cp| (0, cp));
            };
            let (mut p0, mut p1, mut p2) = (*s0, *s1, *s2);
            let mut hit = None;
            for (i, (&cp, dst)) in cps.iter().zip(out_word0.iter_mut()).enumerate() {
                if cp >> 16 != 0 {
                    hit = Some((i, cp));
                    break;
                }
                let page = ((cp >> 5) as usize) & (DIR - 1);
                let Some(&p) = dir.get(page) else {
                    hit = Some((i, cp));
                    break;
                };
                if p == 0 {
                    hit = Some((i, cp));
                    break;
                }
                let p_idx = usize::from(p);
                let slot = (cp & 31) as usize;
                let Some(&k) = known.get(p_idx) else {
                    hit = Some((i, cp));
                    break;
                };
                if ((k >> slot) & 1) == 0 {
                    hit = Some((i, cp));
                    break;
                }
                let Some(&[b0, b1, b2]) = triples.get(p_idx.wrapping_mul(PAGE).wrapping_add(slot))
                else {
                    hit = Some((i, cp));
                    break;
                };
                p0 |= b0;
                p1 |= b1;
                p2 |= b2;
                *dst = b0;
            }
            *s0 = p0;
            *s1 = p1;
            *s2 = p2;
            if hit.is_some() {
                return hit;
            }
            if out_word0.len() < cps.len() {
                return cps
                    .get(out_word0.len())
                    .copied()
                    .map(|cp| (out_word0.len(), cp));
            }
            return None;
        }
        for (i, (&cp, dst)) in cps.iter().zip(out_word0.iter_mut()).enumerate() {
            if cp >> 16 != 0 {
                return Some((i, cp));
            }
            let page = ((cp >> 5) as usize) & (DIR - 1);
            let Some(&p) = dir.get(page) else {
                return Some((i, cp));
            };
            if p == 0 {
                return Some((i, cp));
            }
            let p_idx = usize::from(p);
            let slot = (cp & 31) as usize;
            let Some(&k) = known.get(p_idx) else {
                return Some((i, cp));
            };
            if ((k >> slot) & 1) == 0 {
                return Some((i, cp));
            }
            let at = p_idx
                .wrapping_mul(PAGE)
                .wrapping_add(slot)
                .wrapping_mul(words);
            let Some(bits) = self.bits.get(at..at.wrapping_add(words)) else {
                return Some((i, cp));
            };
            for (pr, &b) in present.iter_mut().zip(bits) {
                *pr |= b;
            }
            *dst = bits.first().copied().unwrap_or(u64::MAX);
        }
        if out_word0.len() < cps.len() {
            return cps
                .get(out_word0.len())
                .copied()
                .map(|cp| (out_word0.len(), cp));
        }
        None
    }

    /// Collects word-0 lookup bits for `cps` into `out` and ORs them into `all`.
    /// Stops and returns the relative index and glyph on the first unknown glyph.
    #[cfg(test)]
    #[inline]
    pub(crate) fn collect_word0(
        &self,
        cps: &[u32],
        out: &mut Vec<u64>,
        all: &mut u64,
    ) -> Option<(usize, u32)> {
        if self.words != 1 {
            return cps.first().copied().map(|cp| (0, cp));
        }
        let start = out.len();
        out.resize(start.saturating_add(cps.len()), 0);
        let hit = {
            let dst = out.get_mut(start..).unwrap_or_default();
            self.collect_word0_into(cps, dst, all)
        };
        match hit {
            Some((rel, cp)) => {
                out.truncate(start.wrapping_add(rel));
                Some((rel, cp))
            }
            None => None,
        }
    }

    /// Adds the glyph's bits to `present` if known; returns `false` if unknown.
    #[inline(always)]
    pub(crate) fn add_known_to(&self, glyph: u32, present: &mut [u64]) -> bool {
        let (page, slot) = split(glyph);
        let p = usize::from(self.dir.get(page).copied().unwrap_or(0));
        if self.known.get(p).is_none_or(|k| k & (1u32 << slot) == 0) {
            return false;
        }
        let at = p
            .wrapping_mul(PAGE)
            .wrapping_add(slot)
            .wrapping_mul(self.words);
        match (
            self.bits.get(at..at.wrapping_add(self.words)),
            present.len() == self.words,
        ) {
            (Some(bits), true) => {
                for (pr, b) in present.iter_mut().zip(bits) {
                    *pr |= b;
                }
            }
            _ => present.fill(u64::MAX),
        }
        true
    }

    /// Adds the glyph's bits to `present`.
    #[inline(always)]
    pub(crate) fn add_to(&self, glyph: u32, present: &mut [u64]) {
        let at = self.at(glyph);
        match (
            self.bits.get(at..at.wrapping_add(self.words)),
            present.len() == self.words,
        ) {
            (Some(bits), true) => {
                for (p, b) in present.iter_mut().zip(bits) {
                    *p |= b;
                }
            }
            _ => present.fill(u64::MAX),
        }
    }

    /// Stores the bits of a glyph, unless the pages are full.
    pub(crate) fn store(&mut self, glyph: u32, bits: &[u64]) {
        let (page, slot) = split(glyph);
        let Some(&at) = self.dir.get(page) else {
            return;
        };
        if at == 0 {
            if self.bits.len() >= MAX_WORDS {
                return;
            }
            let Ok(new) = u16::try_from(self.known.len()) else {
                return;
            };
            self.add_page();
            if let Some(d) = self.dir.get_mut(page) {
                *d = new;
            }
        }
        let start = self.at(glyph);
        if let Some(to) = self.bits.get_mut(start..start.wrapping_add(self.words))
            && to.len() == bits.len()
        {
            to.copy_from_slice(bits);
            let page = usize::from(self.dir.get(page).copied().unwrap_or(0));
            if let Some(k) = self.known.get_mut(page) {
                *k |= 1u32 << slot;
            }
        }
    }
}

/// What applying a subtable that covers a glyph takes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CandidateKind {
    /// A single substitution; the value is the new glyph.
    Single,
    /// Anything else; the value is the coverage index.
    Other,
}

/// A subtable that covers a glyph.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Candidate {
    /// The position among the lookup's subtables.
    pub(crate) subtable: u32,
    pub(crate) kind: CandidateKind,
    pub(crate) value: u32,
}

const CANDIDATE_SLOTS: usize = 4096;
const MAX_CANDIDATES: usize = 64 * 1024;

/// The subtables that cover a glyph, by lookup and glyph.
#[derive(Clone, Debug, Default)]
pub(crate) struct Candidates {
    slots: Slots<(u32, u32)>,
    items: Vec<Candidate>,
    ready: bool,
}

#[inline(always)]
fn key(table: usize, lookup: usize, glyph: u32) -> u64 {
    // Never zero, which marks an empty slot.
    ((table as u64) << 49) | (1 << 48) | ((lookup as u64 & 0xFFFF) << 32) | u64::from(glyph)
}

impl Candidates {
    pub(crate) fn clear(&mut self) {
        self.slots.clear();
        self.items.clear();
        self.ready = false;
    }

    #[inline(always)]
    pub(crate) fn is_ready(&self) -> bool {
        self.ready
    }

    /// Takes the memory of the first table.
    pub(crate) fn reserve(&mut self) {
        self.slots.reserve();
        if self.items.capacity() == 0 {
            self.items.reserve(256);
        }
    }

    /// Makes room between shaping calls; lists handed out before are void.
    pub(crate) fn make_room(&mut self) {
        if self.items.len() > MAX_CANDIDATES / 4 * 3 {
            self.clear();
        }
        self.slots.start();
        if self.items.capacity() == 0 {
            self.items.reserve(256);
        }
        self.ready = true;
    }

    /// The list of a lookup and glyph: its start and length.
    #[inline(always)]
    pub(crate) fn find(&self, table: usize, lookup: usize, glyph: u32) -> Option<(usize, usize)> {
        let (start, len) = self.slots.get(key(table, lookup, glyph))?;
        Some((start as usize, len as usize))
    }

    #[inline(always)]
    pub(crate) fn get(&self, at: usize) -> Option<Candidate> {
        self.items.get(at).copied()
    }

    /// Adds a list; `None` when there is no room, and nothing is added.
    pub(crate) fn add(
        &mut self,
        table: usize,
        lookup: usize,
        glyph: u32,
        list: impl Iterator<Item = Candidate>,
    ) -> Option<(usize, usize)> {
        let start = self.items.len();
        self.items.extend(list);
        if self.items.len() > MAX_CANDIDATES {
            self.items.truncate(start);
            return None;
        }
        if self.items.len() > MAX_CANDIDATES / 4 * 3 {
            self.ready = false;
        }
        let len = self.items.len().wrapping_sub(start);
        let list = (u32::try_from(start).ok()?, u32::try_from(len).ok()?);
        self.slots
            .put(key(table, lookup, glyph), list, CANDIDATE_SLOTS);
        Some((start, len))
    }
}

/// The first entry of `column` with a bit of `bit`.
#[inline(always)]
pub(crate) fn position(column: &[u64], bit: u64) -> Option<usize> {
    let (&first, rest) = column.split_first()?;
    if first & bit != 0 {
        return Some(0);
    }
    let (chunks, tail) = rest.as_chunks::<4>();
    let mut i = 1usize;
    for &[c0, c1, c2, c3] in chunks {
        if (c0 | c1 | c2 | c3) & bit != 0 {
            if c0 & bit != 0 {
                return Some(i);
            }
            if c1 & bit != 0 {
                return Some(i.wrapping_add(1));
            }
            if c2 & bit != 0 {
                return Some(i.wrapping_add(2));
            }
            return Some(i.wrapping_add(3));
        }
        i = i.wrapping_add(4);
    }
    for &w in tail {
        if w & bit != 0 {
            return Some(i);
        }
        i = i.wrapping_add(1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adr0408_i2_unknown_glyphs_may_start_everything_and_filled_ones_are_exact() {
        let mut g = GlyphLookups::default();
        g.activate(&[0b1011, 1]);
        assert!(!g.knows(40));
        assert_eq!((g.word(40, 0), g.word(40, 1)), (u64::MAX, u64::MAX));
        g.store(40, &[0b10, 0]);
        assert!(g.knows(40) && !g.knows(41));
        assert_eq!((g.word(40, 0), g.word(40, 1)), (0b10, 0));
        assert_eq!(g.word(41, 0), u64::MAX);
        let mut present = [0, 0];
        g.add_to(40, &mut present);
        assert_eq!(present, [0b10, 0]);
        // A subset of the active lookups changes nothing, a new one resets.
        g.activate(&[0b11, 0]);
        assert!(g.knows(40));
        g.activate(&[0b100, 0]);
        assert!(!g.knows(40));
        assert_eq!(g.active(), [0b1111, 1]);
        // Glyphs past the directory stay unknown.
        g.store(1 << 20, &[0, 0]);
        assert!(!g.knows(1 << 20));
        assert_eq!(g.word(1 << 20, 0), u64::MAX);
    }

    #[test]
    fn adr0408_i2_positions_are_those_of_a_plain_search() {
        for len in 0..40usize {
            for at in 0..=len {
                let mut column = alloc::vec![!4u64; len];
                if let Some(c) = column.get_mut(at) {
                    *c = 4;
                }
                assert_eq!(position(&column, 4), (at < len).then_some(at));
            }
        }
    }

    #[test]
    fn adr0408_i2_candidates_are_found_by_lookup_and_glyph() {
        let mut c = Candidates::default();
        assert_eq!(c.find(0, 3, 7), None);
        let one = Candidate {
            subtable: 2,
            kind: CandidateKind::Other,
            value: 5,
        };
        let (start, len) = c.add(0, 3, 7, [one].into_iter()).unwrap_or((9, 9));
        assert_eq!(len, 1);
        assert_eq!(c.find(0, 3, 7), Some((start, 1)));
        assert_eq!(c.find(1, 3, 7), None);
        assert_eq!(c.find(0, 7, 3), None);
        assert_eq!(c.get(start).map(|c| c.value), Some(5));
        c.clear();
        assert_eq!(c.find(0, 3, 7), None);
    }

    #[test]
    fn adr0420_i5_collect_word0_matches_word_lookup() {
        let mut g = GlyphLookups::default();
        g.activate(&[0b1111]);
        g.store(10, &[0b0010]);
        g.store(11, &[u64::MAX]);
        g.store(64, &[0b0101]);

        let cps = [10u32, 11, 64, 99, 10, 1 << 20];
        let mut out = Vec::new();
        let mut all = 0u64;
        assert_eq!(g.collect_word0(&cps, &mut out, &mut all), Some((3, 99)));
        assert_eq!(out, [0b0010, u64::MAX, 0b0101]);
        assert_eq!(all, u64::MAX);

        g.store(99, &[0b1000]);
        out.push(g.word(99, 0));
        all |= g.word(99, 0);
        assert_eq!(
            g.collect_word0(&cps[4..], &mut out, &mut all),
            Some((1, 1 << 20))
        );
        assert_eq!(out, [0b0010, u64::MAX, 0b0101, 0b1000, 0b0010]);

        // Empty slice returns None without modifying output.
        let mut empty_out = Vec::new();
        let mut empty_all = 0u64;
        assert_eq!(g.collect_word0(&[], &mut empty_out, &mut empty_all), None);
        assert!(empty_out.is_empty());
        assert_eq!(empty_all, 0);

        // Full directory capacity leaves unstored glyphs unknown and returns u64::MAX via word().
        let mut full = GlyphLookups::default();
        full.activate(&[1]);
        for page in 0..(MAX_WORDS / PAGE) {
            let gid = u32::try_from(page * PAGE).unwrap_or(0);
            full.store(gid, &[1]);
        }
        let unstored = u32::try_from((MAX_WORDS / PAGE) * PAGE).unwrap_or(u32::MAX);
        let mut full_out = Vec::new();
        let mut full_all = 0u64;
        assert_eq!(
            full.collect_word0(&[0, unstored], &mut full_out, &mut full_all),
            Some((1, unstored))
        );
        assert_eq!(full_out, [1]);
        assert!(!full.knows(unstored));
        assert_eq!(full.word(unstored, 0), u64::MAX);
    }

    #[test]
    fn adr0427_i3_collect_word0_into_matches_collect_word0() {
        let mut g = GlyphLookups::default();
        g.activate(&[0b1111]);
        g.store(10, &[0b0010]);
        g.store(11, &[u64::MAX]);
        g.store(64, &[0b0101]);

        let cps = [10u32, 11, 64, 99, 10, 1 << 20];
        let mut vec_out = Vec::new();
        let mut vec_all = 0u64;
        let vec_res = g.collect_word0(&cps, &mut vec_out, &mut vec_all);

        let mut slice_buf = [0xDEAD_BEEFu64; 6];
        let mut slice_all = 0u64;
        let slice_res = g.collect_word0_into(&cps, &mut slice_buf, &mut slice_all);
        assert_eq!(slice_res, vec_res);
        assert_eq!(slice_all, vec_all);
        assert_eq!(slice_buf.get(..3), Some(vec_out.as_slice()));

        // Resume after storing glyph 99 with non-zero initial `all`.
        g.store(99, &[0b1000]);
        let w99 = g.word(99, 0);
        if let Some(slot) = slice_buf.get_mut(3) {
            *slot = w99;
        }
        slice_all |= w99;
        vec_out.push(w99);
        vec_all |= w99;
        let (Some(tail_cps), Some(tail_buf)) = (cps.get(4..), slice_buf.get_mut(4..)) else {
            return;
        };
        assert_eq!(
            g.collect_word0_into(tail_cps, tail_buf, &mut slice_all),
            g.collect_word0(tail_cps, &mut vec_out, &mut vec_all)
        );
        assert_eq!(slice_all, vec_all);
        assert_eq!(slice_buf.get(..5), Some(vec_out.as_slice()));

        // Empty slice returns None without modifying `all`.
        let mut empty_all = 0b0100;
        assert_eq!(g.collect_word0_into(&[], &mut [], &mut empty_all), None);
        assert_eq!(empty_all, 0b0100);
    }

    #[test]
    fn adr0452_i1_position_boundary_lengths() {
        let bit = 1u64 << 17;
        assert_eq!(position(&[], bit), None);
        for len in [1usize, 4, 8, 9, 17] {
            let empty = alloc::vec![0u64; len];
            assert_eq!(position(&empty, bit), None);
            for hit in 0..len {
                let mut col = alloc::vec![0u64; len];
                if let Some(slot) = col.get_mut(hit) {
                    *slot = bit;
                }
                assert_eq!(position(&col, bit), Some(hit));
            }
        }
    }

    #[test]
    fn adr0498_i3_load_word_into_matches_word_across_widths() {
        // words == 1, word == 0 (known, unknown on same page, unallocated page, cp >> 16 != 0).
        let mut g1 = GlyphLookups::default();
        g1.activate(&[0b1111]);
        g1.store(10, &[0b0010]);
        g1.store(64, &[0b0101]);
        let cps = [10u32, 11, 64, 99, 1 << 20];
        let mut dst1 = [0u64; 5];
        let all1 = g1.load_word_into(0, &cps, &mut dst1);
        let exp1: alloc::vec::Vec<u64> = cps.iter().map(|&cp| g1.word(cp, 0)).collect();
        assert_eq!(dst1.as_slice(), exp1.as_slice());
        assert_eq!(all1, exp1.iter().copied().fold(0, |a, b| a | b));

        // words == 2, word == 0 and word == 1, plus word >= words.
        let mut g2 = GlyphLookups::default();
        g2.activate(&[0b1111, 0b1010]);
        g2.store(10, &[0b0010, 0b1000]);
        g2.store(64, &[0b0101, 0b0010]);
        for w in 0..=2 {
            let mut dst2 = [0u64; 5];
            let all2 = g2.load_word_into(w, &cps, &mut dst2);
            let exp2: alloc::vec::Vec<u64> = cps.iter().map(|&cp| g2.word(cp, w)).collect();
            assert_eq!(dst2.as_slice(), exp2.as_slice());
            assert_eq!(all2, exp2.iter().copied().fold(0, |a, b| a | b));
        }

        // words == 0 returns u64::MAX for every glyph.
        let g0 = GlyphLookups::default();
        let mut dst0 = [0u64; 5];
        let all0 = g0.load_word_into(0, &cps, &mut dst0);
        assert_eq!(dst0, [u64::MAX; 5]);
        assert_eq!(all0, u64::MAX);

        // Empty slice returns 0 without touching dst.
        assert_eq!(g1.load_word_into(0, &[], &mut []), 0);
    }
}
