//! [`RangeSet`]: a set of `u32` values with HarfBuzz's `hb_set_t`
//! semantics, including inverted sets.

use alloc::vec::Vec;

/// HarfBuzz's invalid value (`HB_SET_VALUE_INVALID`), never a member.
pub const INVALID: u32 = u32::MAX;
const LAST: u32 = INVALID - 1;

#[derive(Clone, Debug, Default)]
enum RangeStorage {
    #[default]
    Empty,
    One((u32, u32)),
    Two([(u32, u32); 2]),
    /// The ranges of a constant set, copied before the first change.
    Static(&'static [(u32, u32)]),
    Many(Vec<(u32, u32)>),
}

impl RangeStorage {
    fn as_slice(&self) -> &[(u32, u32)] {
        match self {
            RangeStorage::Empty => &[],
            RangeStorage::One(r) => core::slice::from_ref(r),
            RangeStorage::Two(r) => r.as_slice(),
            RangeStorage::Static(r) => r,
            RangeStorage::Many(v) => v.as_slice(),
        }
    }

    fn clear(&mut self) {
        match self {
            RangeStorage::Many(v) => v.clear(),
            _ => *self = RangeStorage::Empty,
        }
    }
}

impl PartialEq for RangeStorage {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for RangeStorage {}

/// A set of `u32` values below [`INVALID`], as sorted, disjoint,
/// non-adjacent inclusive ranges and an inversion flag (HarfBuzz's
/// `hb_set_t`). An inverted set holds every value not in the ranges.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct RangeSet {
    ranges: RangeStorage,
    inverted: bool,
}

impl RangeSet {
    /// The empty set.
    pub const fn new() -> RangeSet {
        RangeSet {
            ranges: RangeStorage::Empty,
            inverted: false,
        }
    }

    /// Every value (an inverted empty set).
    pub const fn all() -> RangeSet {
        RangeSet {
            ranges: RangeStorage::Empty,
            inverted: true,
        }
    }

    /// A set of the values of `it`.
    pub fn from_values(it: impl IntoIterator<Item = u32>) -> RangeSet {
        it.into_iter().fold(RangeSet::new(), |s, v| s.with(v))
    }

    /// The set of constant `ranges`, which are sorted, disjoint and not
    /// adjacent.
    pub(crate) const fn from_static(ranges: &'static [(u32, u32)]) -> RangeSet {
        RangeSet {
            ranges: RangeStorage::Static(ranges),
            inverted: false,
        }
    }

    /// Whether the set is inverted.
    pub fn is_inverted(&self) -> bool {
        self.inverted
    }

    /// Removes every value (`hb_set_clear`), keeping the set not inverted.
    pub fn clear(&mut self) {
        self.ranges.clear();
        self.inverted = false;
    }

    /// Complements the set (`hb_set_invert`).
    pub fn invert(&mut self) {
        self.inverted = !self.inverted;
    }

    /// Adds `v` (`hb_set_add`).
    #[inline]
    pub fn add(&mut self, v: u32) {
        // The most common additions: to the last range, or after it.
        if v < LAST
            && !self.inverted
            && let RangeStorage::Many(r) = &mut self.ranges
            && let Some(last) = r.last_mut()
            && v >= last.0
        {
            if v <= last.1 {
                return;
            }
            if v == last.1.saturating_add(1) {
                last.1 = v;
            } else {
                r.push((v, v));
            }
            return;
        }
        self.add_range(v, v);
    }

    /// The set with `v` added.
    pub fn with(mut self, v: u32) -> RangeSet {
        self.add(v);
        self
    }

    /// Adds `first..=last` (`hb_set_add_range`); nothing when
    /// `first > last` or `first` is [`INVALID`].
    pub fn add_range(&mut self, first: u32, last: u32) {
        if first > last || first == INVALID {
            return;
        }
        let last = last.min(LAST);
        if self.inverted {
            raw_remove(&mut self.ranges, first, last);
        } else {
            raw_add(&mut self.ranges, first, last);
        }
    }

    /// Removes `v` (`hb_set_del`).
    pub fn remove(&mut self, v: u32) {
        self.remove_range(v, v);
    }

    /// Removes `first..=last` (`hb_set_del_range`).
    pub fn remove_range(&mut self, first: u32, last: u32) {
        if first > last || first == INVALID {
            return;
        }
        let last = last.min(LAST);
        if self.inverted {
            raw_add(&mut self.ranges, first, last);
        } else {
            raw_remove(&mut self.ranges, first, last);
        }
    }

    /// Adds `v`, and tells whether it was missing.
    #[inline]
    pub fn insert(&mut self, v: u32) -> bool {
        // Beyond the last range, nothing has to be searched.
        let after = !self.inverted
            && match &self.ranges {
                RangeStorage::Many(r) => r.last().is_none_or(|l| v > l.1),
                _ => false,
            };
        if !after && self.contains(v) {
            return false;
        }
        self.add(v);
        true
    }

    /// Whether `v` is in the set (`hb_set_has`).
    pub fn contains(&self, v: u32) -> bool {
        if v == INVALID {
            return false;
        }
        let slice = self.ranges.as_slice();
        let i = if slice.len() > 1 {
            slice.partition_point(|r| r.1 < v)
        } else {
            0
        };
        let inside = slice.get(i).is_some_and(|r| r.0 <= v && v <= r.1);
        inside != self.inverted
    }

    /// The number of values (`hb_set_get_population`).
    pub fn len(&self) -> u64 {
        let n: u64 = self
            .ranges
            .as_slice()
            .iter()
            .map(|r| u64::from(r.1.saturating_sub(r.0)).saturating_add(1))
            .sum();
        if self.inverted {
            u64::from(INVALID).saturating_sub(n)
        } else {
            n
        }
    }

    /// Whether the set is empty (`hb_set_is_empty`).
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The members as ranges, ascending (`hb_set_next_range`).
    pub fn ranges(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        let slice = self.ranges.as_slice();
        let complement = self.inverted;
        let mut prev_end: Option<u32> = None;
        let mut i = 0usize;
        let mut done = false;
        core::iter::from_fn(move || {
            if !complement {
                let r = slice.get(i).copied();
                i = i.saturating_add(1);
                return r;
            }
            loop {
                if done {
                    return None;
                }
                let start = match prev_end {
                    None => 0,
                    Some(e) if e >= LAST => {
                        done = true;
                        return None;
                    }
                    Some(e) => e.saturating_add(1),
                };
                match slice.get(i).copied() {
                    Some((a, b)) => {
                        i = i.saturating_add(1);
                        prev_end = Some(b);
                        if a > start {
                            return Some((start, a.saturating_sub(1)));
                        }
                    }
                    None => {
                        done = true;
                        return Some((start, LAST));
                    }
                }
            }
        })
    }

    /// The members, ascending.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.ranges().flat_map(|(a, b)| a..=b)
    }

    /// The smallest member, or [`INVALID`] (`hb_set_get_min`).
    pub fn min(&self) -> u32 {
        self.ranges().next().map_or(INVALID, |r| r.0)
    }

    /// The largest member, or [`INVALID`] (`hb_set_get_max`).
    pub fn max(&self) -> u32 {
        let slice = self.ranges.as_slice();
        if self.inverted {
            match slice.last() {
                Some(&(_, b)) if b >= LAST => self.ranges().last().map_or(INVALID, |r| r.1),
                _ => LAST,
            }
        } else {
            slice.last().map_or(INVALID, |r| r.1)
        }
    }

    /// The smallest member greater than `v`; `INVALID` starts from the
    /// beginning (`hb_set_next`).
    pub fn next(&self, v: u32) -> u32 {
        let from = if v == INVALID { 0 } else { v.saturating_add(1) };
        if from == INVALID {
            return INVALID;
        }
        self.ranges()
            .find(|r| r.1 >= from)
            .map_or(INVALID, |r| r.0.max(from))
    }

    /// Adds every member of `other` (`hb_set_union`).
    pub fn union(&mut self, other: &RangeSet) {
        if !self.inverted && !other.inverted {
            other
                .ranges
                .as_slice()
                .iter()
                .for_each(|&(a, b)| raw_add(&mut self.ranges, a, b));
        } else {
            let members: Vec<(u32, u32)> = other.ranges().collect();
            members.into_iter().for_each(|(a, b)| self.add_range(a, b));
        }
    }

    /// Whether every value of `it`, ascending, is in the set.
    pub(crate) fn contains_ascending(&self, it: impl Iterator<Item = u32>) -> bool {
        let mut cursor = self.cursor();
        for v in it {
            if !cursor.contains(v) {
                return false;
            }
        }
        true
    }

    /// A cursor for membership tests of ascending values.
    pub(crate) fn cursor(&self) -> Cursor<'_> {
        Cursor {
            ranges: self.ranges.as_slice(),
            inverted: self.inverted,
            at: 0,
            last: 0,
        }
    }

    /// Removes every value at or above `v` (`del_range (v, INVALID)`).
    pub fn truncate(&mut self, v: u32) {
        self.remove_range(v, LAST);
    }
}

/// Membership tests of mostly ascending values, without searching.
pub(crate) struct Cursor<'a> {
    ranges: &'a [(u32, u32)],
    inverted: bool,
    at: usize,
    last: u32,
}

impl Cursor<'_> {
    /// [`RangeSet::contains`].
    #[inline]
    pub fn contains(&mut self, v: u32) -> bool {
        if v == INVALID {
            return false;
        }
        if v < self.last {
            self.at = 0;
        }
        self.last = v;
        while let Some(&(a, b)) = self.ranges.get(self.at) {
            if v <= b {
                return (a <= v) != self.inverted;
            }
            self.at = self.at.saturating_add(1);
        }
        self.inverted
    }
}

fn touches(x: (u32, u32), y: (u32, u32)) -> bool {
    let before = x.1.saturating_add(1) < y.0 && x.1 != LAST;
    let after = y.1.saturating_add(1) < x.0 && y.1 != LAST;
    !before && !after
}

fn set_from_small(s: &mut RangeStorage, items: &[(u32, u32)], count: usize) {
    match count {
        0 => *s = RangeStorage::Empty,
        1 => {
            if let Some(&r) = items.first() {
                *s = RangeStorage::One(r);
            }
        }
        2 => {
            if let (Some(&r0), Some(&r1)) = (items.first(), items.get(1)) {
                *s = RangeStorage::Two([r0, r1]);
            }
        }
        _ => {}
    }
}

fn raw_add(s: &mut RangeStorage, a: u32, b: u32) {
    match s {
        RangeStorage::Static(r) => {
            let mut r = r.to_vec();
            raw_add_vec(&mut r, a, b);
            *s = RangeStorage::Many(r);
        }
        RangeStorage::Empty => *s = RangeStorage::One((a, b)),
        RangeStorage::One(r) => {
            if touches(*r, (a, b)) {
                *r = (r.0.min(a), r.1.max(b));
            } else if a < r.0 {
                *s = RangeStorage::Two([(a, b), *r]);
            } else {
                *s = RangeStorage::Two([*r, (a, b)]);
            }
        }
        RangeStorage::Two([r0, r1]) => {
            let mut buf = [(0u32, 0u32); 3];
            let mut len = 0usize;
            let mut cur = (a, b);
            let mut inserted = false;
            for r in [*r0, *r1] {
                if touches(r, cur) {
                    cur = (cur.0.min(r.0), cur.1.max(r.1));
                } else if !inserted && cur.1 < r.0 {
                    if let Some(slot) = buf.get_mut(len) {
                        *slot = cur;
                    }
                    len = len.saturating_add(1);
                    if let Some(slot) = buf.get_mut(len) {
                        *slot = r;
                    }
                    len = len.saturating_add(1);
                    inserted = true;
                } else {
                    if let Some(slot) = buf.get_mut(len) {
                        *slot = r;
                    }
                    len = len.saturating_add(1);
                }
            }
            if !inserted {
                if let Some(slot) = buf.get_mut(len) {
                    *slot = cur;
                }
                len = len.saturating_add(1);
            }
            if len <= 2 {
                set_from_small(s, &buf, len);
            } else {
                *s = RangeStorage::Many(buf.to_vec());
            }
        }
        RangeStorage::Many(r) => raw_add_vec(r, a, b),
    }
}

fn raw_add_vec(r: &mut Vec<(u32, u32)>, a: u32, b: u32) {
    if let Some(last) = r.last_mut() {
        if a > last.1.saturating_add(1) && last.1 != LAST {
            r.push((a, b));
            return;
        }
        if a >= last.0 && (a <= last.1.saturating_add(1) || last.1 == LAST) {
            last.1 = last.1.max(b);
            return;
        }
    }
    // Ranges touching or overlapping [a, b] merge with it.
    let lo = r.partition_point(|x| x.1.saturating_add(1) < a && x.1 != LAST);
    let hi = r.partition_point(|x| x.0 <= b.saturating_add(1) || b == LAST);
    let (na, nb) = r
        .get(lo..hi)
        .unwrap_or(&[])
        .iter()
        .fold((a, b), |(s, e), x| (s.min(x.0), e.max(x.1)));
    r.splice(lo..hi.max(lo), core::iter::once((na, nb)));
}

fn raw_remove(s: &mut RangeStorage, a: u32, b: u32) {
    match s {
        RangeStorage::Static(r) => {
            let mut r = r.to_vec();
            raw_remove_vec(&mut r, a, b);
            *s = RangeStorage::Many(r);
        }
        RangeStorage::Empty => {}
        RangeStorage::One(r) => {
            let r = *r;
            if r.1 < a || r.0 > b {
                return;
            }
            let mut buf = [(0u32, 0u32); 2];
            let mut len = 0usize;
            if r.0 < a {
                if let Some(slot) = buf.get_mut(len) {
                    *slot = (r.0, a.saturating_sub(1));
                }
                len = len.saturating_add(1);
            }
            if r.1 > b {
                if let Some(slot) = buf.get_mut(len) {
                    *slot = (b.saturating_add(1), r.1);
                }
                len = len.saturating_add(1);
            }
            set_from_small(s, &buf, len);
        }
        RangeStorage::Two([r0, r1]) => {
            let mut buf = [(0u32, 0u32); 4];
            let mut len = 0usize;
            for r in [*r0, *r1] {
                if r.1 < a || r.0 > b {
                    if let Some(slot) = buf.get_mut(len) {
                        *slot = r;
                    }
                    len = len.saturating_add(1);
                } else {
                    if r.0 < a {
                        if let Some(slot) = buf.get_mut(len) {
                            *slot = (r.0, a.saturating_sub(1));
                        }
                        len = len.saturating_add(1);
                    }
                    if r.1 > b {
                        if let Some(slot) = buf.get_mut(len) {
                            *slot = (b.saturating_add(1), r.1);
                        }
                        len = len.saturating_add(1);
                    }
                }
            }
            if len <= 2 {
                set_from_small(s, &buf, len);
            } else if let Some(slice) = buf.get(..len) {
                *s = RangeStorage::Many(slice.to_vec());
            }
        }
        RangeStorage::Many(r) => raw_remove_vec(r, a, b),
    }
}

fn raw_remove_vec(r: &mut Vec<(u32, u32)>, a: u32, b: u32) {
    let lo = r.partition_point(|x| x.1 < a);
    let hi = r.partition_point(|x| x.0 <= b);
    if lo >= hi {
        return;
    }
    let first = r.get(lo).copied();
    let last = r.get(hi.saturating_sub(1)).copied();
    let mut keep = [(0u32, 0u32); 2];
    let mut keep_len = 0usize;
    if let Some((s, _)) = first.filter(|x| x.0 < a) {
        if let Some(slot) = keep.get_mut(keep_len) {
            *slot = (s, a.saturating_sub(1));
        }
        keep_len = keep_len.saturating_add(1);
    }
    if let Some((_, e)) = last.filter(|x| x.1 > b) {
        if let Some(slot) = keep.get_mut(keep_len) {
            *slot = (b.saturating_add(1), e);
        }
        keep_len = keep_len.saturating_add(1);
    }
    r.splice(lo..hi, keep.get(..keep_len).unwrap_or(&[]).iter().copied());
}
