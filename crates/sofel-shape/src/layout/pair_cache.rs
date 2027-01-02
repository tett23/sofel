//! What a positioning lookup does to a pair of glyphs, kept from one
//! application to the next: pair lookups that add to the advance of the
//! first glyph and nothing else, and marks attached to a base, a ligature
//! or another mark.

use alloc::boxed::Box;
use alloc::vec::Vec;

use super::slots::Slots;

/// The most slots of a cache; a power of two.
const SLOTS: usize = 8192;

/// What a lookup does to a pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PairResult {
    /// Added to the advance of the first glyph.
    pub(crate) delta: i32,
    /// Four times what is added to its horizontal offset, and two flags.
    bits: i32,
}

/// The changes a [`PairResult`] can hold are less than this in size.
pub(crate) const PAIR_LIMIT: u32 = 1 << 29;

impl PairResult {
    /// `applied`: whether a subtable applied. `broke`: whether the pair
    /// became unsafe to break. `None` for changes too large to keep.
    pub(crate) fn new(delta: i32, shift: i32, applied: bool, broke: bool) -> Option<PairResult> {
        if delta.unsigned_abs() >= PAIR_LIMIT || shift.unsigned_abs() >= PAIR_LIMIT {
            return None;
        }
        let flags = i32::from(applied) | i32::from(broke) << 1;
        Some(PairResult {
            delta,
            bits: shift.wrapping_shl(2) | flags,
        })
    }

    #[inline(always)]
    pub(crate) fn applied(self) -> bool {
        self.bits & 1 != 0
    }

    #[inline(always)]
    pub(crate) fn broke(self) -> bool {
        self.bits & 2 != 0
    }

    /// Added to the horizontal offset of the first glyph.
    #[inline(always)]
    pub(crate) fn shift(self) -> i32 {
        self.bits >> 2
    }
}

/// Where a mark goes on another glyph.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct MarkResult {
    /// The anchor of the other glyph less that of the mark; `None` when no
    /// subtable attaches the mark.
    pub(crate) offset: Option<(i32, i32)>,
}

/// The changes a [`CursiveResult`] can hold are less than this in size.
pub(crate) const CURSIVE_LIMIT: u32 = 1 << 20;
const CURSIVE_BIAS: i32 = 1 << 20;
const CURSIVE_MASK21: u64 = (1 << 21) - 1;

/// How a cursive pair attaches in horizontal direction, packed into 64 bits:
/// bit 0 is `1` when a subtable attaches the pair (`0` when none does),
/// bits 1..22 hold biased `exit_x`, bits 22..43 hold biased `entry_x`, and
/// bits 43..64 hold biased `y_offset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CursiveResult(u64);

impl CursiveResult {
    /// Packs `attach` into a single `u64`; returns `None` if any value is too large to keep.
    pub(crate) fn new(attach: Option<(i32, i32, i32)>) -> Option<CursiveResult> {
        let Some((exit_x, entry_x, y_offset)) = attach else {
            return Some(CursiveResult(0));
        };
        if exit_x.unsigned_abs() >= CURSIVE_LIMIT
            || entry_x.unsigned_abs() >= CURSIVE_LIMIT
            || y_offset.unsigned_abs() >= CURSIVE_LIMIT
        {
            return None;
        }
        let ex = u64::from(u32::try_from(exit_x.wrapping_add(CURSIVE_BIAS)).ok()?);
        let en = u64::from(u32::try_from(entry_x.wrapping_add(CURSIVE_BIAS)).ok()?);
        let yo = u64::from(u32::try_from(y_offset.wrapping_add(CURSIVE_BIAS)).ok()?);
        Some(CursiveResult(1 | (ex << 1) | (en << 22) | (yo << 43)))
    }

    #[inline(always)]
    pub(crate) fn attach(self) -> Option<(i32, i32, i32)> {
        if self.0 & 1 == 0 {
            return None;
        }
        let v = self.0;
        let ex = i32::try_from((v >> 1) & CURSIVE_MASK21)
            .unwrap_or(0)
            .wrapping_sub(CURSIVE_BIAS);
        let en = i32::try_from((v >> 22) & CURSIVE_MASK21)
            .unwrap_or(0)
            .wrapping_sub(CURSIVE_BIAS);
        let yo = i32::try_from((v >> 43) & CURSIVE_MASK21)
            .unwrap_or(0)
            .wrapping_sub(CURSIVE_BIAS);
        Some((ex, en, yo))
    }
}

/// What of a lookup is kept.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kept {
    #[default]
    Unknown,
    Nothing,
    Pairs,
    Cursive,
    MarkBase,
    MarkLig,
    MarkMark,
}

/// The cache, for one font, scale and set of coordinates.
#[derive(Clone, Debug, Default)]
pub(crate) struct PairCache {
    font_serial: u64,
    slots: Slots<PairResult>,
    marks: Slots<MarkResult>,
    cursives: Option<Box<Slots<CursiveResult>>>,
    kinds: Vec<Kept>,
    scale: [i32; 2],
    ppem: [u32; 2],
    coords: Vec<i32>,
}

/// The key of a pair; `None` for glyphs beyond 24 bits.
#[inline(always)]
pub(crate) fn key(lookup: usize, first: u32, second: u32) -> Option<u64> {
    if (first | second) >> 24 != 0 {
        return None;
    }
    let lookup = u64::from(u16::try_from(lookup).ok().filter(|l| l >> 15 == 0)?);
    // The top bit keeps it from zero.
    Some(1 << 63 | lookup << 48 | u64::from(first) << 24 | u64::from(second))
}

/// The key of a mark and the glyph it may go on, with the component of a
/// ligature (0 for the last); `None` for glyphs beyond 16 bits.
#[inline(always)]
pub(crate) fn mark_key(lookup: usize, mark: u32, on: u32, component: u8) -> Option<u64> {
    if (mark | on) >> 16 != 0 {
        return None;
    }
    let lookup = u64::from(u16::try_from(lookup).ok().filter(|l| l >> 15 == 0)?);
    let glyphs = u64::from(mark) << 16 | u64::from(on);
    Some(1 << 63 | lookup << 48 | u64::from(component) << 32 | glyphs)
}

impl PairCache {
    /// Forgets the font.
    pub(crate) fn clear(&mut self) {
        self.font_serial = 0;
        self.slots.clear();
        self.marks.clear();
        if let Some(c) = self.cursives.as_deref_mut() {
            c.clear();
        }
        self.kinds.clear();
    }

    /// Forgets the pairs unless they were for this font, scale and these
    /// coordinates.
    #[inline(always)]
    pub(crate) fn bind(
        &mut self,
        font_serial: u64,
        scale: [i32; 2],
        ppem: [u32; 2],
        coords: &[i32],
    ) {
        if self.font_serial == font_serial
            && self.scale == scale
            && self.ppem == ppem
            && ((self.coords.is_empty() && coords.is_empty()) || self.coords.as_slice() == coords)
        {
            return;
        }
        self.bind_slow(font_serial, scale, ppem, coords);
    }

    #[cold]
    #[inline(never)]
    fn bind_slow(&mut self, font_serial: u64, scale: [i32; 2], ppem: [u32; 2], coords: &[i32]) {
        let serial_changed = self.font_serial != font_serial;
        if serial_changed {
            self.font_serial = font_serial;
            self.kinds.clear();
        }
        if serial_changed
            || self.scale != scale
            || self.ppem != ppem
            || ((!self.coords.is_empty() || !coords.is_empty()) && self.coords.as_slice() != coords)
        {
            self.scale = scale;
            self.ppem = ppem;
            self.coords.clear();
            self.coords.extend_from_slice(coords);
            self.slots.clear();
            self.marks.clear();
            if let Some(c) = self.cursives.as_deref_mut() {
                c.clear();
            }
        }
    }

    pub(crate) fn kept(&self, lookup: usize) -> Kept {
        self.kinds.get(lookup).copied().unwrap_or_default()
    }

    pub(crate) fn set_kept(&mut self, lookup: usize, kept: Kept) {
        if self.kinds.len() <= lookup {
            self.kinds.resize(lookup.saturating_add(1), Kept::Unknown);
        }
        if let Some(k) = self.kinds.get_mut(lookup) {
            *k = kept;
        }
    }

    #[inline(always)]
    pub(crate) fn mark(&self, key: u64) -> Option<MarkResult> {
        self.marks.get(key)
    }

    pub(crate) fn put_mark(&mut self, key: u64, result: MarkResult) {
        self.marks.put(key, result, SLOTS);
    }

    #[inline(always)]
    pub(crate) fn cursive(&self, key: u64) -> Option<CursiveResult> {
        self.cursives.as_deref()?.get(key)
    }

    #[inline(always)]
    pub(crate) fn raw_cursive_slots(&self) -> Option<&[(u64, CursiveResult)]> {
        self.cursives.as_deref().map(Slots::raw_slots)
    }

    #[inline(always)]
    pub(crate) fn probe_cursive_slice(
        slots: &[(u64, CursiveResult)],
        key: u64,
    ) -> Option<CursiveResult> {
        Slots::probe_slice(slots, key)
    }

    pub(crate) fn put_cursive(&mut self, key: u64, result: CursiveResult) {
        self.cursives
            .get_or_insert_with(Default::default)
            .put(key, result, SLOTS);
    }

    #[inline(always)]
    pub(crate) fn raw_slots(&self) -> &[(u64, PairResult)] {
        self.slots.raw_slots()
    }

    #[inline(always)]
    pub(crate) fn probe_slice(slots: &[(u64, PairResult)], key: u64) -> Option<PairResult> {
        Slots::probe_slice(slots, key)
    }

    #[inline(always)]
    pub(crate) fn raw_mark_slots(&self) -> &[(u64, MarkResult)] {
        self.marks.raw_slots()
    }

    #[inline(always)]
    pub(crate) fn probe_mark_slice(slots: &[(u64, MarkResult)], key: u64) -> Option<MarkResult> {
        Slots::probe_slice(slots, key)
    }

    #[inline(always)]
    pub(crate) fn get(&self, key: u64) -> Option<PairResult> {
        self.slots.get(key)
    }

    pub(crate) fn put(&mut self, key: u64, result: PairResult) {
        self.slots.put(key, result, SLOTS);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn adr0408_i3_a_pair_is_kept_for_its_scale_and_coordinates() {
        let mut c = PairCache::default();
        c.bind(1, [1000; 2], [0; 2], &[5]);
        let k = key(3, 7, 9).unwrap();
        assert_eq!(c.get(k), None);
        let r = PairResult::new(-20, -7, true, false).unwrap();
        assert_eq!((r.shift(), r.applied(), r.broke()), (-7, true, false));
        assert_eq!(PairResult::new(0, 1 << 29, true, true), None);
        c.put(k, r);
        assert_eq!(c.get(k), Some(r));
        assert_eq!(c.get(key(3, 9, 7).unwrap()), None);
        c.bind(1, [1000; 2], [0; 2], &[5]);
        assert_eq!(c.get(k), Some(r));
        c.bind(1, [1000; 2], [0; 2], &[6]);
        assert_eq!(c.get(k), None);
        c.put(k, r);
        c.bind(2, [1000; 2], [0; 2], &[6]);
        assert_eq!(c.get(k), None);
        assert_eq!(key(0, 1 << 24, 0), None);
        let m = mark_key(3, 7, 9, 1).unwrap();
        assert_ne!(mark_key(3, 7, 9, 0), Some(m));
        assert_eq!(c.mark(m), None);
        let r = MarkResult {
            offset: Some((3, -4)),
        };
        c.put_mark(m, r);
        assert_eq!(c.mark(m), Some(r));
        c.bind(2, [1000, 1], [0; 2], &[6]);
        assert_eq!(c.mark(m), None);
    }

    #[test]
    fn adr0471_i2_cursive_result_packing_and_cache_invalidation() {
        let max_v = i32::try_from(CURSIVE_LIMIT - 1).unwrap();
        let min_v = -max_v;
        for &(ex, en, yo) in &[
            (0, 0, 0),
            (120, -45, 33),
            (-300, 250, -175),
            (max_v, min_v, max_v),
            (min_v, max_v, min_v),
        ] {
            let r = CursiveResult::new(Some((ex, en, yo))).unwrap();
            assert_eq!(r.attach(), Some((ex, en, yo)));
        }
        let none_res = CursiveResult::new(None).unwrap();
        assert_eq!(none_res.attach(), None);
        let over = i32::try_from(CURSIVE_LIMIT).unwrap();
        assert_eq!(CursiveResult::new(Some((over, 0, 0))), None);
        assert_eq!(CursiveResult::new(Some((0, -over, 0))), None);
        assert_eq!(CursiveResult::new(Some((0, 0, over))), None);

        let mut c = PairCache::default();
        c.bind(1, [1000, 1000], [12, 12], &[5]);
        let k = key(2, 10, 11).unwrap();
        assert_eq!(c.cursive(k), None);
        let r = CursiveResult::new(Some((120, -45, 33))).unwrap();
        c.put_cursive(k, r);
        c.put_cursive(key(2, 10, 12).unwrap(), none_res);
        assert_eq!(c.cursive(k), Some(r));
        assert_eq!(
            c.cursive(key(2, 10, 12).unwrap())
                .map(CursiveResult::attach),
            Some(None)
        );

        // Same bind parameters keep entries.
        c.bind(1, [1000, 1000], [12, 12], &[5]);
        assert_eq!(c.cursive(k), Some(r));

        // ppem change invalidates.
        c.bind(1, [1000, 1000], [14, 14], &[5]);
        assert_eq!(c.cursive(k), None);

        // scale change invalidates.
        c.put_cursive(k, r);
        c.bind(1, [2000, 2000], [14, 14], &[5]);
        assert_eq!(c.cursive(k), None);

        // coords change invalidates.
        c.put_cursive(k, r);
        c.bind(1, [2000, 2000], [14, 14], &[6]);
        assert_eq!(c.cursive(k), None);

        // font serial change invalidates.
        c.put_cursive(k, r);
        c.bind(2, [2000, 2000], [14, 14], &[6]);
        assert_eq!(c.cursive(k), None);
    }
}
