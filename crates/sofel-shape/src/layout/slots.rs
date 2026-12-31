//! A cache keyed by a number, with two places for each key.

use alloc::vec::Vec;

/// Slots at first; a power of two.
const FIRST_SLOTS: usize = 256;

/// A table that grows until it holds what it is given, and then forgets. A
/// key is never zero.
#[derive(Clone, Debug)]
pub(crate) struct Slots<T> {
    slots: Vec<(u64, T)>,
    puts: usize,
}

impl<T> Default for Slots<T> {
    fn default() -> Self {
        Slots {
            slots: Vec::new(),
            puts: 0,
        }
    }
}

impl<T: Copy + Default> Slots<T> {
    /// Forgets everything. The table starts small again, so that going from
    /// font to font costs little.
    pub(crate) fn clear(&mut self) {
        if self.puts == 0 {
            return;
        }
        self.slots.truncate(FIRST_SLOTS);
        self.slots.fill((0, T::default()));
        self.puts = 0;
    }

    #[inline(always)]
    fn at(&self, key: u64) -> usize {
        let h = key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
        h as usize & self.slots.len().wrapping_sub(1)
    }

    #[inline(always)]
    pub(crate) fn raw_slots(&self) -> &[(u64, T)] {
        &self.slots
    }

    #[inline(always)]
    pub(crate) fn probe_slice(slots: &[(u64, T)], key: u64) -> Option<T> {
        let len = slots.len();
        if len < 2 {
            return None;
        }
        let h = key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40;
        let base = h as usize & len.wrapping_sub(1) & !1;
        let Some(&[(k0, v0), (k1, v1)]) = slots.get(base..base.wrapping_add(2)) else {
            return None;
        };
        let hit0 = k0 == key;
        let hit1 = k1 == key;
        (hit0 | hit1).then_some(if hit0 { v0 } else { v1 })
    }

    #[inline(always)]
    pub(crate) fn get(&self, key: u64) -> Option<T> {
        let at = self.at(key);
        let &(k, v) = self.slots.get(at)?;
        if k == key {
            return Some(v);
        }
        let &(k, v) = self.slots.get(at ^ 1)?;
        (k == key).then_some(v)
    }

    /// Takes the memory of the first slots and leaves it empty.
    pub(crate) fn reserve(&mut self) {
        if self.slots.capacity() == 0 {
            self.slots.reserve_exact(FIRST_SLOTS);
        }
    }

    /// Takes the first slots, so that short texts later need no memory.
    pub(crate) fn start(&mut self) {
        if self.slots.is_empty() {
            self.slots.resize(FIRST_SLOTS, (0, T::default()));
        }
    }

    pub(crate) fn put(&mut self, key: u64, value: T, most: usize) {
        if self.puts >= self.slots.len() / 2 && self.slots.len() < most {
            let len = self
                .slots
                .len()
                .saturating_mul(4)
                .max(FIRST_SLOTS)
                .min(most);
            self.slots.clear();
            self.slots.resize(len, (0, T::default()));
            self.puts = 0;
        }
        self.puts = self.puts.saturating_add(1);
        // The newest first; the one there before moves to the second place.
        let at = self.at(key);
        let new = (key, value);
        let old = self
            .slots
            .get_mut(at)
            .map(|slot| core::mem::replace(slot, new));
        if let Some(old) = old.filter(|o| o.0 != 0 && o.0 != key)
            && let Some(slot) = self.slots.get_mut(at ^ 1)
        {
            *slot = old;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn adr0408_i4_slots_grow_and_keep_only_what_was_put() {
        let mut s = Slots::<u64>::default();
        assert_eq!(s.get(1), None);
        for k in 1..5000u64 {
            s.put(k, k * 3, 1024);
            assert_eq!(s.get(k), Some(k * 3));
        }
        assert_eq!(s.slots.len(), 1024);
        assert!((1..5000u64).all(|k| s.get(k).is_none_or(|v| v == k * 3)));
        // Two keys of one place stay.
        let at = s.at(4999);
        let twin = (5000..).find(|&k| s.at(k) == at).unwrap();
        s.put(twin, 7, 1024);
        assert_eq!((s.get(4999), s.get(twin)), (Some(4999 * 3), Some(7)));
        assert_eq!(
            (
                Slots::probe_slice(s.raw_slots(), 4999),
                Slots::probe_slice(s.raw_slots(), twin)
            ),
            (Some(4999 * 3), Some(7))
        );
        s.clear();
        assert_eq!(s.slots.len(), FIRST_SLOTS);
        assert!((1..5000u64).all(|k| s.get(k).is_none()));
    }
}
