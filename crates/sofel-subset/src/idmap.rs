//! [`IdMap`]: a map from small ids (lookup, feature and class indices)
//! to small ids, with a table for the ids below [`DENSE`].

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::set::INVALID;

/// The ids kept in the table. A higher id costs a tree node instead, so
/// one high id of a malicious font does not allocate a long table.
const DENSE: u32 = 1024;

/// A map ordered by key.
#[derive(Clone, Debug, Default)]
pub(crate) struct IdMap {
    /// The value of each low key, [`INVALID`] for none.
    low: Vec<u32>,
    low_len: usize,
    high: BTreeMap<u32, u32>,
}

impl IdMap {
    pub fn new() -> IdMap {
        IdMap::default()
    }

    /// Inserts or replaces. [`INVALID`] is not a value.
    pub fn insert(&mut self, key: u32, value: u32) {
        if value == INVALID {
            return;
        }
        if key >= DENSE {
            self.high.insert(key, value);
            return;
        }
        let k = key as usize;
        if k >= self.low.len() {
            self.low.resize((k | 0x1F).saturating_add(1), INVALID);
        }
        if let Some(slot) = self.low.get_mut(k) {
            if *slot == INVALID {
                self.low_len = self.low_len.saturating_add(1);
            }
            *slot = value;
        }
    }

    #[inline]
    pub fn get(&self, key: &u32) -> Option<&u32> {
        if *key < DENSE {
            self.low.get(*key as usize).filter(|v| **v != INVALID)
        } else {
            self.high.get(key)
        }
    }

    #[inline]
    pub fn contains_key(&self, key: &u32) -> bool {
        self.get(key).is_some()
    }

    pub fn len(&self) -> usize {
        self.low_len.saturating_add(self.high.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl FromIterator<(u32, u32)> for IdMap {
    fn from_iter<T: IntoIterator<Item = (u32, u32)>>(it: T) -> IdMap {
        let mut map = IdMap::new();
        it.into_iter().for_each(|(k, v)| map.insert(k, v));
        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adr0404_i4_dense_map_matches_btree_map() {
        let mut state = 7u32;
        let mut a = IdMap::new();
        let mut b = BTreeMap::new();
        for (k, v) in [(1023, 11), (1024, 22), (1025, 33)] {
            a.insert(k, v);
            b.insert(k, v);
        }
        for _ in 0..4000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let k = (state >> 8) % 3000;
            let v = state >> 20;
            a.insert(k, v);
            b.insert(k, v);
            assert_eq!(a.len(), b.len());
        }
        for k in 0..3100 {
            assert_eq!(a.get(&k), b.get(&k));
            assert_eq!(a.contains_key(&k), b.contains_key(&k));
        }
        assert_eq!(a.get(&1023), b.get(&1023));
        assert_eq!(a.get(&1024), b.get(&1024));
        assert!(!a.is_empty() && IdMap::new().is_empty());
    }
}
