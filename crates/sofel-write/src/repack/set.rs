//! The parts of HarfBuzz's `hb_set_t` the repacker uses: an ordered set of
//! `u32` that can be inverted.

use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// Members from here on are kept in a tree; the vertices of a graph are
/// all below (`MAX_VERTICES`).
const DENSE: u32 = 1 << 20;

/// `hb_set_t`.
#[derive(Clone, Debug, Default)]
pub(crate) struct HbSet {
    /// One bit for each value below [`DENSE`], as far as was needed.
    bits: Vec<u64>,
    high: BTreeSet<u32>,
    len: u32,
    inverted: bool,
}

/// The word and the bit of `v`.
fn place(v: u32) -> (usize, u64) {
    ((v >> 6) as usize, 1u64 << (v & 63))
}

impl HbSet {
    /// An empty set.
    pub(crate) fn new() -> HbSet {
        HbSet::default()
    }

    fn contains(&self, v: u32) -> bool {
        if v >= DENSE {
            return self.high.contains(&v);
        }
        let (word, bit) = place(v);
        self.bits.get(word).is_some_and(|w| w & bit != 0)
    }

    fn insert(&mut self, v: u32) {
        let added = if v >= DENSE {
            self.high.insert(v)
        } else {
            let (word, bit) = place(v);
            if word >= self.bits.len() {
                self.bits.resize(word.saturating_add(1), 0);
            }
            self.bits.get_mut(word).is_some_and(|w| {
                let added = *w & bit == 0;
                *w |= bit;
                added
            })
        };
        self.len = self.len.wrapping_add(u32::from(added));
    }

    fn remove(&mut self, v: u32) {
        let removed = if v >= DENSE {
            self.high.remove(&v)
        } else {
            let (word, bit) = place(v);
            self.bits.get_mut(word).is_some_and(|w| {
                let removed = *w & bit != 0;
                *w &= !bit;
                removed
            })
        };
        self.len = self.len.wrapping_sub(u32::from(removed));
    }

    /// Whether `v` is in the set.
    pub(crate) fn has(&self, v: u32) -> bool {
        self.contains(v) != self.inverted
    }

    /// Adds `v`.
    pub(crate) fn add(&mut self, v: u32) {
        if self.inverted {
            self.remove(v);
        } else {
            self.insert(v);
        }
    }

    /// Removes `v`.
    pub(crate) fn del(&mut self, v: u32) {
        if self.inverted {
            self.insert(v);
        } else {
            self.remove(v);
        }
    }

    /// Removes everything (and the inversion).
    pub(crate) fn clear(&mut self) {
        self.bits.clear();
        self.high.clear();
        self.len = 0;
        self.inverted = false;
    }

    /// `invert`.
    pub(crate) fn invert(&mut self) {
        self.inverted = !self.inverted;
    }

    /// The number of members (of a set that is not inverted).
    pub(crate) fn population(&self) -> u32 {
        if self.inverted { u32::MAX } else { self.len }
    }

    /// Whether the set is empty.
    pub(crate) fn is_empty(&self) -> bool {
        !self.inverted && self.len == 0
    }

    /// The smallest member.
    pub(crate) fn min(&self) -> Option<u32> {
        if self.inverted {
            return (0..=u32::MAX).find(|&v| !self.contains(v));
        }
        self.iter().next()
    }

    /// The largest member.
    pub(crate) fn max(&self) -> Option<u32> {
        if let Some(&v) = self.high.last() {
            return Some(v);
        }
        let (i, &w) = self.bits.iter().enumerate().rfind(|(_, w)| **w != 0)?;
        let base = u32::try_from(i).ok()?.checked_mul(64)?;
        Some(base | w.ilog2())
    }

    /// The members in ascending order (of a set that is not inverted).
    pub(crate) fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        (0u32..)
            .step_by(64)
            .zip(&self.bits)
            .flat_map(|(base, &w)| {
                let mut w = w;
                core::iter::from_fn(move || {
                    let bit = (w != 0).then(|| w.trailing_zeros())?;
                    w &= w.wrapping_sub(1);
                    Some(base | bit)
                })
            })
            .chain(self.high.iter().copied())
    }

    /// The runs of consecutive members (`next_range`).
    pub(crate) fn ranges(&self) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for v in self.iter() {
            match out.last_mut() {
                Some(r) if r.1.checked_add(1) == Some(v) => r.1 = v,
                _ => out.push((v, v)),
            }
        }
        out
    }

    /// Adds every member of `other` (`union_`).
    pub(crate) fn union(&mut self, other: &HbSet) {
        other.iter().for_each(|v| self.add(v));
    }
}

impl FromIterator<u32> for HbSet {
    fn from_iter<I: IntoIterator<Item = u32>>(iter: I) -> Self {
        let mut out = HbSet::new();
        iter.into_iter().for_each(|v| out.insert(v));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Against a tree, over dense and high members, plain and inverted.
    #[test]
    fn adr0404_i3_hb_set_matches_btree_around_2_to_20() {
        let mut set = HbSet::new();
        let mut tree = BTreeSet::new();
        for boundary in [(1 << 20) - 1, 1 << 20] {
            set.add(boundary);
            tree.insert(boundary);
            assert_eq!(set.has(boundary), tree.contains(&boundary));
            assert_eq!(set.population() as usize, tree.len());
            assert_eq!(set.min(), tree.first().copied());
            assert_eq!(set.max(), tree.last().copied());
        }
        let mut x = 1u32;
        for i in 0..4000u32 {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let v = (x >> 8) % if i % 5 == 0 { 1 << 22 } else { 700 };
            if x & 0x40 == 0 {
                set.add(v);
                tree.insert(v);
            } else {
                set.del(v);
                tree.remove(&v);
            }
            assert_eq!(set.has(v), tree.contains(&v));
            assert_eq!(set.population() as usize, tree.len());
            assert_eq!(set.min(), tree.first().copied());
            assert_eq!(set.max(), tree.last().copied());
        }
        assert!(set.iter().eq(tree.iter().copied()));
        set.invert();
        assert!((0..800).all(|v| set.has(v) != tree.contains(&v)));
        assert_eq!(set.min(), (0..).find(|v| !tree.contains(v)));
        set.clear();
        assert!(set.is_empty() && !set.has(0) && set.max().is_none());
    }
}
