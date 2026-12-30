//! HarfBuzz 15.1.0's `hb_priority_queue_t<int64_t>`
//! (`src/hb-priority-queue.hh`): a binary min-heap of `(priority, value)`
//! stored in an array, children of `i` at `2i + 1` and `2i + 2`.
//!
//! Items of equal priority come out in the order the heap's sift steps
//! leave them, not in insertion order; the repacker's results depend on
//! that order, so the sift steps are HarfBuzz's exactly (an item moves up
//! only past a strictly larger parent, and down only to a strictly
//! smaller child, preferring the right child on ties).

use alloc::vec::Vec;

/// A min-heap of `(priority, value)`.
#[derive(Clone, Debug, Default)]
pub(crate) struct PriorityQueue {
    heap: Vec<(i64, u32)>,
}

impl PriorityQueue {
    /// An empty queue.
    pub(crate) fn new() -> PriorityQueue {
        PriorityQueue { heap: Vec::new() }
    }

    /// Adds an item.
    pub(crate) fn insert(&mut self, priority: i64, value: u32) {
        self.heap.push((priority, value));
        self.bubble_up(self.heap.len().saturating_sub(1));
    }

    /// Removes and returns the item of the lowest priority.
    pub(crate) fn pop_minimum(&mut self) -> Option<(i64, u32)> {
        let last = self.heap.pop()?;
        let Some(first) = self.heap.first_mut() else {
            return Some(last);
        };
        let result = core::mem::replace(first, last);
        self.bubble_down(0);
        Some(result)
    }

    // Both sifts keep the moving item out of the heap until its place is
    // found, which gives the same heap as swapping step by step.
    fn bubble_down(&mut self, mut index: usize) {
        let heap = self.heap.as_mut_slice();
        let Some(&me) = heap.get(index) else { return };
        loop {
            let left = index.wrapping_mul(2).wrapping_add(1);
            let right = left.wrapping_add(1);
            let Some(&l) = heap.get(left) else { break };
            let (child, c) = match heap.get(right) {
                Some(&r) if l.0 >= r.0 => (right, r),
                _ => (left, l),
            };
            if me.0 <= c.0 {
                break;
            }
            if let Some(slot) = heap.get_mut(index) {
                *slot = c;
            }
            index = child;
        }
        if let Some(slot) = heap.get_mut(index) {
            *slot = me;
        }
    }

    fn bubble_up(&mut self, mut index: usize) {
        let heap = self.heap.as_mut_slice();
        let Some(&me) = heap.get(index) else { return };
        while index != 0 {
            let parent = index.wrapping_sub(1) / 2;
            let Some(&p) = heap.get(parent) else { break };
            if p.0 <= me.0 {
                break;
            }
            if let Some(slot) = heap.get_mut(index) {
                *slot = p;
            }
            index = parent;
        }
        if let Some(slot) = heap.get_mut(index) {
            *slot = me;
        }
    }
}

/// A min-heap of `(priority, value)` with four children to a node, which
/// moves less than [`PriorityQueue`]. Items of equal priority come out in
/// another order than HarfBuzz's, so it only takes priorities that are
/// all different, or uses where the order of equal ones does not matter.
#[derive(Debug, Default)]
pub(crate) struct QuadQueue {
    heap: Vec<(i64, u32)>,
}

/// What a search over a graph needs of a queue.
pub(crate) trait Queue {
    fn insert(&mut self, priority: i64, value: u32);
    fn pop_minimum(&mut self) -> Option<(i64, u32)>;
}

impl Queue for PriorityQueue {
    fn insert(&mut self, priority: i64, value: u32) {
        PriorityQueue::insert(self, priority, value);
    }
    fn pop_minimum(&mut self) -> Option<(i64, u32)> {
        PriorityQueue::pop_minimum(self)
    }
}

impl Queue for QuadQueue {
    fn insert(&mut self, priority: i64, value: u32) {
        let mut index = self.heap.len();
        let me = (priority, value);
        self.heap.push(me);
        while index != 0 {
            let parent = index.wrapping_sub(1) / 4;
            let Some(&p) = self.heap.get(parent) else {
                break;
            };
            if p.0 <= priority {
                break;
            }
            if let Some(slot) = self.heap.get_mut(index) {
                *slot = p;
            }
            index = parent;
        }
        if let Some(slot) = self.heap.get_mut(index) {
            *slot = me;
        }
    }

    fn pop_minimum(&mut self) -> Option<(i64, u32)> {
        let me = self.heap.pop()?;
        let heap = self.heap.as_mut_slice();
        let Some(&result) = heap.first() else {
            return Some(me);
        };
        let mut index = 0usize;
        loop {
            let first = index.wrapping_mul(4).wrapping_add(1);
            let (child, c) = if let Some(&[a, b, c, d]) =
                heap.get(first..).and_then(<[(i64, u32)]>::first_chunk::<4>)
            {
                let ab = if b.0 < a.0 { (1, b) } else { (0, a) };
                let cd = if d.0 < c.0 { (3, d) } else { (2, c) };
                if cd.1.0 < ab.1.0 { cd } else { ab }
            } else {
                let rest = heap.get(first..).unwrap_or(&[]);
                match (0usize..).zip(rest).min_by_key(|(_, c)| c.0) {
                    Some((i, &c)) => (i, c),
                    None => break,
                }
            };
            if me.0 <= c.0 {
                break;
            }
            if let Some(slot) = heap.get_mut(index) {
                *slot = c;
            }
            index = first.wrapping_add(child);
        }
        if let Some(slot) = heap.get_mut(index) {
            *slot = me;
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]
    use super::*;

    fn drain(q: &mut PriorityQueue) -> Vec<(i64, u32)> {
        core::iter::from_fn(|| q.pop_minimum()).collect()
    }

    #[test]
    fn pops_in_priority_order() {
        let mut q = PriorityQueue::new();
        for (p, v) in [(10, 0), (3, 1), (7, 2), (1, 3), (8, 4), (2, 5)] {
            q.insert(p, v);
        }
        let got: Vec<i64> = drain(&mut q).iter().map(|x| x.0).collect();
        assert_eq!(got, [1, 2, 3, 7, 8, 10]);
        assert!(q.heap.is_empty());
        assert_eq!(q.pop_minimum(), None);
    }

    #[test]
    fn adr0404_i3_four_ary_heap_matches_binary_heap_order() {
        let (mut a, mut b) = (PriorityQueue::new(), QuadQueue::default());
        let mut state = 3u32;
        for i in 0..5000u32 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if state >> 30 == 0 {
                assert_eq!(a.pop_minimum(), b.pop_minimum());
            } else {
                let p = (i64::from(state >> 12) << 13) | i64::from(i);
                a.insert(p, i);
                b.insert(p, i);
            }
        }
        while let Some(x) = a.pop_minimum() {
            assert_eq!(Some(x), b.pop_minimum());
        }
        assert_eq!(b.pop_minimum(), None);
    }

    // The order of equal priorities is the heap's, as in HarfBuzz
    // (traced by hand from hb-priority-queue.hh).
    #[test]
    fn ties_follow_the_heap() {
        let mut q = PriorityQueue::new();
        for v in 0..5 {
            q.insert(1, v);
        }
        // Heap [0,1,2,3,4]: nothing moves on insert. Each pop moves the
        // last item to the root, which then sinks only past a strictly
        // smaller child, so it stays at the root.
        let got: Vec<u32> = drain(&mut q).iter().map(|x| x.1).collect();
        assert_eq!(got, [0, 4, 3, 2, 1]);

        let mut q = PriorityQueue::new();
        q.insert(5, 0);
        q.insert(1, 1);
        q.insert(1, 2);
        q.insert(1, 3);
        // Insert 1 swaps up past 5: [1:1, 5:0]; insert 2 stays: [1:1,5:0,1:2];
        // insert 3 at index 3 swaps past 5:0 (index 1) and stops at the
        // equal root: [1:1, 1:3, 1:2, 5:0].
        let got: Vec<u32> = drain(&mut q).iter().map(|x| x.1).collect();
        // Pop 1 -> root 5:0, children 1:3 and 1:2 are equal, so it goes
        // right: [1:2, 1:3, 5:0]. Pop 2 -> [5:0, 1:3] -> [1:3, 5:0].
        assert_eq!(got, [1, 2, 3, 0]);
    }

    #[test]
    fn right_child_is_preferred_on_ties() {
        let mut q = PriorityQueue::new();
        for (p, v) in [(0, 0), (2, 1), (2, 2), (9, 3)] {
            q.insert(p, v);
        }
        // Pop 0: last item 9:3 to the root; children 2:1 and 2:2 are
        // equal, so it swaps with the right one, 2:2.
        assert_eq!(q.pop_minimum(), Some((0, 0)));
        assert_eq!(q.pop_minimum(), Some((2, 2)));
        assert_eq!(q.pop_minimum(), Some((2, 1)));
        assert_eq!(q.pop_minimum(), Some((9, 3)));
    }
}
