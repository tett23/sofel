//! [`BitSet`]: a dense set of small `u32` values with the operations of
//! HarfBuzz's `hb_set_t` that the layout closure uses.
//!
//! Glyph ids, lookup, feature and class indices are at most 24 bits, so
//! a bit array is both simpler and faster than [`RangeSet`] for the many
//! membership tests and unions of the closure. Values of 2^24 and above
//! are never members.

use alloc::vec::Vec;

use crate::set::{INVALID, RangeSet};

/// The largest value a [`BitSet`] holds.
const CAP: u32 = 0x00FF_FFFF;

/// A set of values up to 2^24 - 1, ascending when iterated.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct BitSet {
    words: Vec<u64>,
    pop: u64,
}

fn split(v: u32) -> (usize, u32) {
    ((v >> 6) as usize, v & 63)
}

impl BitSet {
    /// The empty set.
    pub fn new() -> BitSet {
        BitSet::default()
    }

    /// The allocated capacity in 64-bit words.
    pub fn capacity(&self) -> usize {
        self.words.capacity()
    }

    /// Reserves backing words for at least `bits` entries (`0..bits`).
    pub fn reserve_bits(&mut self, bits: usize) {
        let needed = bits.saturating_add(63) >> 6;
        if let Some(extra) = needed.checked_sub(self.words.len())
            && extra > 0
        {
            self.words.reserve(extra);
        }
    }

    /// The members of `s` up to the cap (`s` must not be inverted to be
    /// copied exactly).
    pub fn from_range_set(s: &RangeSet) -> BitSet {
        let mut b = BitSet::new();
        s.ranges().for_each(|(a, z)| b.add_range(a, z));
        b
    }

    /// The members as a [`RangeSet`].
    pub fn to_range_set(&self) -> RangeSet {
        let mut r = RangeSet::new();
        self.for_each_range(|a, b| r.add_range(a, b));
        r
    }

    /// The members from `a` to `b`, ascending.
    pub fn for_each_in(&self, a: u32, b: u32, mut f: impl FnMut(u32)) {
        if a > b {
            return;
        }
        let ((first, lo), (last, hi)) = (split(a), split(b));
        let words = self.words.get(first..).unwrap_or(&[]);
        let count = last.saturating_sub(first).saturating_add(1);
        let mut mask = u64::MAX << lo;
        for (i, &word) in (first..).zip(words.iter().take(count)) {
            if i == last {
                mask &= u64::MAX >> 63u32.wrapping_sub(hi);
            }
            let mut rest = word & mask;
            mask = u64::MAX;
            let base = u32::try_from(i).unwrap_or(0).wrapping_mul(64);
            while rest != 0 {
                f(base.wrapping_add(rest.trailing_zeros()));
                rest &= rest.wrapping_sub(1);
            }
        }
    }

    /// The members as ranges, ascending and not adjacent.
    pub fn for_each_range(&self, mut f: impl FnMut(u32, u32)) {
        let mut cur: Option<(u32, u32)> = None;
        for (i, &word) in (0u32..).zip(&self.words) {
            let base = i.wrapping_mul(64);
            let mut rest = word;
            while rest != 0 {
                let at = rest.trailing_zeros();
                let ones = (!(rest >> at))
                    .trailing_zeros()
                    .min(64u32.saturating_sub(at));
                let a = base.wrapping_add(at);
                let b = a.wrapping_add(ones).wrapping_sub(1);
                cur = Some(match cur {
                    Some((s, e)) if e.wrapping_add(1) == a => (s, b),
                    Some((s, e)) => {
                        f(s, e);
                        (a, b)
                    }
                    None => (a, b),
                });
                let next = at.wrapping_add(ones);
                rest = if next >= 64 {
                    0
                } else {
                    rest & (u64::MAX << next)
                };
            }
        }
        if let Some((s, e)) = cur {
            f(s, e);
        }
    }

    /// A set of the values of `it`.
    pub fn from_values(it: impl IntoIterator<Item = u32>) -> BitSet {
        let mut b = BitSet::new();
        it.into_iter().for_each(|v| b.add(v));
        b
    }

    /// Whether `v` is a member (`has`).
    #[inline]
    pub fn has(&self, v: u32) -> bool {
        let (w, b) = split(v);
        self.words.get(w).is_some_and(|x| x >> b & 1 == 1)
    }

    /// Adds `v`; values above the cap are ignored.
    pub fn add(&mut self, v: u32) {
        let _ = self.insert(v);
    }

    /// Adds `v` and returns whether it was newly added; values above the
    /// cap are ignored and return `false`.
    #[inline]
    pub fn insert(&mut self, v: u32) -> bool {
        if v > CAP {
            return false;
        }
        let (w, b) = split(v);
        if self.words.len() <= w {
            self.words.resize(w.saturating_add(1), 0);
        }
        if let Some(x) = self.words.get_mut(w)
            && *x >> b & 1 == 0
        {
            *x |= 1 << b;
            self.pop = self.pop.saturating_add(1);
            return true;
        }
        false
    }

    /// Adds `a..=b` (`add_range`); nothing when `a > b`.
    pub fn add_range(&mut self, a: u32, b: u32) {
        if a > b || a > CAP {
            return;
        }
        let b = b.min(CAP);
        let (wa, _) = split(a);
        let (wb, _) = split(b);
        if self.words.len() <= wb {
            self.words.resize(wb.saturating_add(1), 0);
        }
        let mut added = 0u64;
        for w in wa..=wb {
            let base = u32::try_from(w).unwrap_or(0) << 6;
            let lo = a.max(base).wrapping_sub(base);
            let hi = b.min(base | 63).wrapping_sub(base);
            let mask = (u64::MAX >> 63u32.wrapping_sub(hi)) & (u64::MAX << lo);
            if let Some(x) = self.words.get_mut(w) {
                let old = *x;
                let new = old | mask;
                if new != old {
                    *x = new;
                    added = added.saturating_add(u64::from((new ^ old).count_ones()));
                }
            }
        }
        self.pop = self.pop.saturating_add(added);
    }

    /// Adds the members of `other` in `a..=b`.
    pub fn add_range_of(&mut self, other: &BitSet, a: u32, b: u32) {
        if a > b || a > CAP || other.pop == 0 {
            return;
        }
        let b = b.min(CAP);
        let (wa, lo) = split(a);
        let (wb, hi) = split(b);
        if wa >= other.words.len() {
            return;
        }
        let end_w = wb.min(other.words.len().saturating_sub(1));
        let first_mask = u64::MAX << lo;
        let last_mask = u64::MAX >> 63u32.wrapping_sub(hi);
        let mut last_nz = None;
        let mut mask = first_mask;
        for (i, &w) in (wa..=end_w).zip(other.words.get(wa..=end_w).unwrap_or(&[])) {
            if i == wb {
                mask &= last_mask;
            }
            if w & mask != 0 {
                last_nz = Some(i);
            }
            mask = u64::MAX;
        }
        let Some(last_nz) = last_nz else {
            return;
        };
        if self.words.len() <= last_nz {
            self.words.resize(last_nz.saturating_add(1), 0);
        }
        let mut added = 0u64;
        let mut mask = first_mask;
        for (i, (dst, &src)) in (wa..=last_nz).zip(
            self.words
                .get_mut(wa..=last_nz)
                .into_iter()
                .flatten()
                .zip(other.words.get(wa..=last_nz).unwrap_or(&[])),
        ) {
            if i == wb {
                mask &= last_mask;
            }
            let bits = src & mask;
            if bits != 0 {
                added = added.wrapping_add(u64::from((bits & !*dst).count_ones()));
                *dst |= bits;
            }
            mask = u64::MAX;
        }
        self.pop = self.pop.saturating_add(added);
    }

    /// Removes `v` (`del`).
    pub fn remove(&mut self, v: u32) {
        let (w, b) = split(v);
        if let Some(x) = self.words.get_mut(w)
            && *x >> b & 1 == 1
        {
            *x &= !(1 << b);
            self.pop = self.pop.saturating_sub(1);
        }
    }

    /// Removes every value at or above `v` (`del_range (v, INVALID)`) in place.
    pub fn truncate(&mut self, v: u32) {
        if v > CAP {
            return;
        }
        if v == 0 {
            self.clear();
            return;
        }
        let (w, b) = split(v);
        if w >= self.words.len() {
            return;
        }
        let mut removed = 0u64;
        if let Some(word) = self.words.get_mut(w) {
            let keep = (1u64 << b).wrapping_sub(1);
            let old = *word;
            let new = old & keep;
            if new != old {
                removed = u64::from((old ^ new).count_ones());
                *word = new;
            }
        }
        for &word in self.words.iter().skip(w.saturating_add(1)) {
            removed = removed.saturating_add(u64::from(word.count_ones()));
        }
        self.pop = self.pop.saturating_sub(removed);
        self.words.truncate(w.saturating_add(1));
        while self.words.last() == Some(&0) {
            self.words.pop();
        }
    }

    /// Copies all members from `other`, reusing existing backing capacity.
    pub fn copy_from(&mut self, other: &BitSet) {
        self.words.clear();
        self.words.extend_from_slice(&other.words);
        self.pop = other.pop;
    }

    /// The number of members (`get_population`).
    pub fn len(&self) -> u64 {
        self.pop
    }

    /// Whether the set is empty.
    pub fn is_empty(&self) -> bool {
        self.pop == 0
    }

    /// Removes every member.
    pub fn clear(&mut self) {
        self.words.clear();
        self.pop = 0;
    }

    /// The members, ascending.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(i, &w)| {
            let base = u32::try_from(i).unwrap_or(0) << 6;
            let mut bits = w;
            core::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let t = bits.trailing_zeros();
                bits &= bits.wrapping_sub(1);
                Some(base | t)
            })
        })
    }

    /// The smallest member greater than `v`, or the smallest member when
    /// `v` is [`INVALID`]; [`INVALID`] when there is none (`next`).
    #[inline]
    pub fn next(&self, v: u32) -> u32 {
        let from = if v == INVALID {
            0
        } else {
            match v.checked_add(1) {
                Some(f) if f <= CAP => f,
                _ => return INVALID,
            }
        };
        let (mut w, b) = split(from);
        let mut mask = u64::MAX << b;
        while let Some(&x) = self.words.get(w) {
            let m = x & mask;
            if m != 0 {
                let base = u32::try_from(w).unwrap_or(0) << 6;
                return base | m.trailing_zeros();
            }
            w = w.saturating_add(1);
            mask = u64::MAX;
        }
        INVALID
    }

    /// The smallest member, or [`INVALID`].
    pub fn min(&self) -> u32 {
        self.next(INVALID)
    }

    /// The largest member, or [`INVALID`].
    pub fn max(&self) -> u32 {
        self.words
            .iter()
            .enumerate()
            .rev()
            .find(|(_, w)| **w != 0)
            .map_or(INVALID, |(i, w)| {
                (u32::try_from(i).unwrap_or(0) << 6) | 63u32.wrapping_sub(w.leading_zeros())
            })
    }

    /// Adds every member of `other` (`union_`).
    pub fn union(&mut self, other: &BitSet) {
        if other.pop == 0 {
            return;
        }
        if self.words.len() < other.words.len() {
            self.words.resize(other.words.len(), 0);
        }
        let n = self.words.len().min(other.words.len());
        let mut added = 0u64;
        for (a, &b) in self.words.iter_mut().take(n).zip(other.words.iter()) {
            added = added.wrapping_add(u64::from((b & !*a).count_ones()));
            *a |= b;
        }
        self.pop = self.pop.saturating_add(added);
    }

    /// Removes every member of `other` (`subtract`).
    pub fn subtract(&mut self, other: &BitSet) {
        if self.pop == 0 || other.pop == 0 {
            return;
        }
        let n = self.words.len().min(other.words.len());
        let mut removed = 0u64;
        for (a, &b) in self.words.iter_mut().take(n).zip(other.words.iter()) {
            if b == 0 || *a == 0 {
                continue;
            }
            let old = *a;
            let new = old & !b;
            if new != old {
                *a = new;
                removed = removed.saturating_add(u64::from((old ^ new).count_ones()));
            }
        }
        self.pop = self.pop.saturating_sub(removed);
    }

    /// Whether any member is also in `other`.
    pub fn intersects(&self, other: &BitSet) -> bool {
        if self.pop == 0 || other.pop == 0 {
            return false;
        }
        self.words
            .iter()
            .zip(other.words.iter())
            .any(|(&a, &b)| (a & b) != 0)
    }

    /// Adds `a ∩ b` to `self`.
    pub fn union_intersect(&mut self, a: &BitSet, b: &BitSet) {
        if a.pop == 0 || b.pop == 0 {
            return;
        }
        let n = a.words.len().min(b.words.len());
        let mut last_non_zero = None;
        for (i, (&wa, &wb)) in a.words.iter().take(n).zip(b.words.iter()).enumerate().rev() {
            if (wa & wb) != 0 {
                last_non_zero = Some(i);
                break;
            }
        }
        let Some(last) = last_non_zero else {
            return;
        };
        let both = a
            .words
            .iter()
            .zip(&b.words)
            .take(last.saturating_add(1))
            .map(|(&wa, &wb)| wa & wb);
        if self.pop == 0 {
            // Every bit is new.
            self.words.clear();
            self.words.extend(both);
            self.pop = self
                .words
                .iter()
                .fold(0, |n, w| n.wrapping_add(u64::from(w.count_ones())));
            return;
        }
        if self.words.len() <= last {
            self.words.resize(last.saturating_add(1), 0);
        }
        let mut added = 0u64;
        for (dst, m) in self.words.iter_mut().zip(both) {
            added = added.wrapping_add(u64::from((m & !*dst).count_ones()));
            *dst |= m;
        }
        self.pop = self.pop.saturating_add(added);
    }

    /// Whether `self` and `other` intersect, checking each element in `a - b` if `sub` is true:
    /// specifically, whether `self` has any member NOT in `other` (`!self.is_subset(other)`).
    pub fn intersects_complement(&self, excluded: &BitSet) -> bool {
        !self.is_subset(excluded)
    }

    /// Whether every member is in `other` (`is_subset`).
    pub fn is_subset(&self, other: &BitSet) -> bool {
        self.words
            .iter()
            .enumerate()
            .all(|(i, &w)| w & !other.words.get(i).copied().unwrap_or(0) == 0)
    }

    /// Removes every member for which `keep` returns `false`, in ascending order.
    pub fn retain(&mut self, mut keep: impl FnMut(u32) -> bool) {
        let mut removed = 0u64;
        for (i, word) in self.words.iter_mut().enumerate() {
            let mut rest = *word;
            if rest == 0 {
                continue;
            }
            let base = u32::try_from(i).unwrap_or(0) << 6;
            let mut clear = 0u64;
            while rest != 0 {
                let tz = rest.trailing_zeros();
                if !keep(base | tz) {
                    clear |= 1u64 << tz;
                }
                rest &= rest.wrapping_sub(1);
            }
            if clear != 0 {
                *word &= !clear;
                removed = removed.saturating_add(u64::from(clear.count_ones()));
            }
        }
        while self.words.last() == Some(&0) {
            self.words.pop();
        }
        self.pop = self.pop.saturating_sub(removed);
    }

    /// Whether a member lies in `a..=b` (`intersects (first, last)`).
    pub fn intersects_range(&self, a: u32, b: u32) -> bool {
        if a > b {
            return false;
        }
        // `next (INVALID)` is the smallest member, which covers `a == 0`.
        let n = self.next(a.wrapping_sub(1));
        n != INVALID && n <= b
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn hb_set_semantics() {
        let mut s = BitSet::new();
        assert_eq!(
            (s.min(), s.max(), s.next(INVALID)),
            (INVALID, INVALID, INVALID)
        );
        s.add_range(60, 130);
        s.add(5);
        assert_eq!(s.len(), 72);
        assert_eq!((s.min(), s.max()), (5, 130));
        // `next (INVALID)` starts from the beginning.
        assert_eq!(s.next(INVALID), 5);
        assert_eq!(s.next(5), 60);
        assert_eq!(s.next(130), INVALID);
        assert!(s.intersects_range(0, 5) && !s.intersects_range(131, 200));
        assert!(s.intersects_range(6, 60) && !s.intersects_range(6, 59));
        let mut t = s.clone();
        t.truncate(64);
        assert_eq!((t.len(), t.max()), (5, 63));
        assert!(t.is_subset(&s) && !s.is_subset(&t));
        s.subtract(&t);
        assert_eq!((s.len(), s.min()), (67, 64));
        s.union(&t);
        assert_eq!(s.len(), 72);
        assert_eq!(
            s.to_range_set(),
            BitSet::from_range_set(&s.to_range_set()).to_range_set()
        );
        assert_eq!(
            s.to_range_set().ranges().collect::<alloc::vec::Vec<_>>(),
            [(5, 5), (60, 130)]
        );
        // Values beyond 24 bits are never members.
        s.add(0x0100_0000);
        assert!(!s.has(0x0100_0000) && s.len() == 72);
    }

    #[test]
    fn adr0257_i2_i3_bitset_incremental_pop_and_in_place_truncate() {
        let mut s = BitSet::new();
        assert_eq!(s.len(), 0);
        s.truncate(0);
        assert_eq!(s.len(), 0);

        // Word boundary 63, 64, 65 and large sparse entries.
        s.add_range(62, 66);
        s.add_range(0, 2);
        s.add_range(5000, 5065);
        assert_eq!(s.len(), s.iter().count() as u64);

        let mut other = BitSet::new();
        other.add_range(63, 64);
        other.add_range(128, 130);
        other.add(10_000);
        assert_eq!(other.len(), other.iter().count() as u64);

        s.union(&other);
        assert_eq!(s.len(), s.iter().count() as u64);

        let mut sub = BitSet::new();
        sub.add(64);
        sub.add_range(5000, 5010);
        sub.add(999_999);
        s.subtract(&sub);
        assert_eq!(s.len(), s.iter().count() as u64);

        // In-place truncate across word boundary must preserve capacity & pointer.
        let cap_before = s.capacity();
        let ptr_before = s.words.as_ptr();
        s.truncate(65);
        assert_eq!(s.len(), s.iter().count() as u64);
        assert!(s.max() < 65);
        assert_eq!(s.capacity(), cap_before);
        assert_eq!(s.words.as_ptr(), ptr_before);

        // Truncate to empty.
        s.truncate(0);
        assert_eq!(s.len(), 0);
        assert!(s.is_empty());
        assert_eq!(s.capacity(), cap_before);
    }

    #[test]
    fn adr0441_i2_bitset_add_range_of_and_retain() {
        let mut src = BitSet::new();
        for g in [0, 1, 63, 64, 65, 127, 128, 255, 500, CAP] {
            src.add(g);
        }
        for (a, b) in [
            (10, 5),
            (CAP + 1, CAP + 10),
            (200, 250),
            (0, 64),
            (63, 128),
            (400, INVALID),
        ] {
            let mut fast = BitSet::new();
            fast.add_range_of(&src, a, b);
            let mut reference = BitSet::new();
            let mut g = src.next(a.wrapping_sub(1));
            while g <= b && g != INVALID {
                reference.add(g);
                g = src.next(g);
            }
            assert_eq!(fast, reference);
            assert_eq!(fast.len(), reference.iter().count() as u64);
        }
        let mut retained = src.clone();
        retained.retain(|v| v % 2 == 0 || v == 127);
        let expected = BitSet::from_values(src.iter().filter(|&v| v % 2 == 0 || v == 127));
        assert_eq!(retained, expected);
        assert_eq!(retained.len(), expected.iter().count() as u64);
    }
}
