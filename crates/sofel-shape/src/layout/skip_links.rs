//! Links over the runs of glyphs a lookup ignores.
//!
//! A contextual lookup that filters marks walks the same run of ignored
//! glyphs again from every position it starts at. A [`SkipLinks`]
//! remembers, per lookup props, where such a walk ended, so the next walk
//! that reaches the same glyph jumps there. A link depends only on the
//! glyphs it passes over; the buffer drops the links of the positions it
//! rewrites.

use alloc::boxed::Box;
use alloc::vec::Vec;

const SLOTS: usize = 8;
const OVERFLOW_SLOTS: usize = 120;
const OVERFLOW_MAP_LEN: usize = 256;
const MAP_EMPTY: u8 = u8::MAX;
/// Generation tag shift (upper 8 bits hold `1..=255`; `0` is stale/unknown).
const GEN_SHIFT: u32 = 24;
/// Low 24 bits hold the encoded target (`0` = none, `t + 1` = `Some(t)`).
const VALUE_MASK: u32 = (1 << GEN_SHIFT) - 1;

#[inline]
fn encode(epoch: u8, target: Option<usize>) -> u32 {
    let tag = u32::from(epoch) << GEN_SHIFT;
    match target {
        None => tag,
        Some(t) => u32::try_from(t)
            .ok()
            .filter(|&v| v < VALUE_MASK)
            .map_or(0, |v| tag | v.wrapping_add(1)),
    }
}

#[inline]
fn decode(epoch: u8, word: u32) -> Option<Option<usize>> {
    if (word >> GEN_SHIFT) != u32::from(epoch) {
        return None;
    }
    let v = word & VALUE_MASK;
    Some(v.checked_sub(1).map(|t| t as usize))
}

#[derive(Clone, Debug)]
struct Slot {
    props: u32,
    /// Valid entries in `0..back_end` have generation `back_gen`; entries outside `0..back_end` never match `back_gen`.
    back_end: usize,
    back_gen: u8,
    back: Vec<u32>,
    /// Valid entries from `fore_start` on have generation `fore_gen`; entries before `fore_start` never match `fore_gen`.
    fore_start: usize,
    fore_gen: u8,
    fore: Vec<u32>,
}

impl Default for Slot {
    fn default() -> Self {
        Self {
            props: 0,
            back_end: 0,
            back_gen: 1,
            back: Vec::new(),
            fore_start: usize::MAX,
            fore_gen: 1,
            fore: Vec::new(),
        }
    }
}

impl Slot {
    #[inline]
    fn bump_back_gen(&mut self) {
        if self.back_end > 0 {
            self.back_end = 0;
            self.back_gen = self.back_gen.wrapping_add(1);
            if self.back_gen == 0 {
                self.back.fill(0);
                self.back_gen = 1;
            }
        }
    }

    #[inline]
    fn bump_fore_gen(&mut self) {
        if self.fore_start != usize::MAX {
            self.fore_start = usize::MAX;
            self.fore_gen = self.fore_gen.wrapping_add(1);
            if self.fore_gen == 0 {
                self.fore.fill(0);
                self.fore_gen = 1;
            }
        }
    }

    fn reset(&mut self) {
        self.bump_back_gen();
        self.bump_fore_gen();
    }
}

#[derive(Clone, Debug)]
struct OverflowTable {
    slots: Vec<Slot>,
    map: [u8; OVERFLOW_MAP_LEN],
    used_bits: [u64; 2],
    next_evict: usize,
    evicted: bool,
}

impl OverflowTable {
    fn new() -> Self {
        Self {
            slots: Vec::with_capacity(OVERFLOW_SLOTS),
            map: [MAP_EMPTY; OVERFLOW_MAP_LEN],
            used_bits: [0; 2],
            next_evict: 0,
            evicted: false,
        }
    }

    #[inline]
    fn hash(props: u32) -> usize {
        ((props >> 16) ^ props) as usize & OVERFLOW_MAP_LEN.wrapping_sub(1)
    }

    fn reset(&mut self) {
        if (self.used_bits[0] | self.used_bits[1]) == 0 && !self.evicted {
            return;
        }
        for (word_idx, word) in self.used_bits.iter_mut().enumerate() {
            let mut bits = *word;
            *word = 0;
            let base = word_idx.wrapping_mul(64);
            while bits != 0 {
                let b = bits.trailing_zeros() as usize;
                bits &= bits.wrapping_sub(1);
                if let Some(s) = self.slots.get_mut(base.wrapping_add(b)) {
                    s.props = 0;
                    s.reset();
                }
            }
        }
        self.map.fill(MAP_EMPTY);
        self.evicted = false;
    }

    fn find_or_insert(&mut self, props: u32) -> Option<usize> {
        if !self.evicted {
            let h = Self::hash(props);
            for d in 0..OVERFLOW_MAP_LEN {
                let probe = h.wrapping_add(d) & OVERFLOW_MAP_LEN.wrapping_sub(1);
                let Some(&entry) = self.map.get(probe) else {
                    break;
                };
                if entry == MAP_EMPTY {
                    let idx = if self.used_bits[0] != u64::MAX {
                        self.used_bits[0].trailing_ones() as usize
                    } else {
                        64usize.wrapping_add(self.used_bits[1].trailing_ones() as usize)
                    };
                    if idx < OVERFLOW_SLOTS {
                        while self.slots.len() <= idx {
                            self.slots.push(Slot::default());
                        }
                        let w = idx >> 6;
                        let bit = 1u64 << (idx & 63);
                        if let Some(ub) = self.used_bits.get_mut(w) {
                            *ub |= bit;
                        }
                        if let Some(s) = self.slots.get_mut(idx) {
                            s.props = props;
                            s.reset();
                        }
                        if let (Some(slot), Ok(idx_u8)) =
                            (self.map.get_mut(probe), u8::try_from(idx))
                        {
                            *slot = idx_u8;
                        }
                        return Some(idx);
                    }
                    break;
                }
                let idx = entry as usize;
                if self.slots.get(idx).is_some_and(|s| s.props == props) {
                    return Some(idx);
                }
            }
            self.evicted = true;
        }
        if let Some(idx) = self.slots.iter().position(|s| s.props == props) {
            return Some(idx);
        }
        let ev = self.next_evict % OVERFLOW_SLOTS;
        self.next_evict = ev.wrapping_add(1);
        while self.slots.len() <= ev {
            self.slots.push(Slot::default());
        }
        let w = ev >> 6;
        let bit = 1u64 << (ev & 63);
        if let Some(ub) = self.used_bits.get_mut(w) {
            *ub |= bit;
        }
        if let Some(s) = self.slots.get_mut(ev) {
            s.props = props;
            s.reset();
        }
        Some(ev)
    }
}

/// The links of up to eight inline lookup props, plus adaptive overflow up to 128 props.
#[derive(Clone, Debug)]
pub(crate) struct SkipLinks {
    slots: [Slot; SLOTS],
    overflow: Option<Box<OverflowTable>>,
    used_slots: u8,
    last_props: u32,
    last_slot: usize,
}

impl Default for SkipLinks {
    fn default() -> Self {
        Self {
            slots: core::array::from_fn(|_| Slot::default()),
            overflow: None,
            used_slots: 0,
            last_props: 0,
            last_slot: usize::MAX,
        }
    }
}

impl SkipLinks {
    /// Drops every link.
    #[inline(always)]
    pub(crate) fn reset(&mut self) {
        self.last_props = 0;
        self.last_slot = usize::MAX;
        if self.used_slots != 0 || self.overflow.is_some() {
            self.reset_used();
        }
    }

    #[cold]
    fn reset_used(&mut self) {
        let mut bits = self.used_slots;
        self.used_slots = 0;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits.wrapping_sub(1);
            if let Some(s) = self.slots.get_mut(i) {
                s.props = 0;
                s.reset();
            }
        }
        if let Some(ov) = self.overflow.as_deref_mut() {
            ov.reset();
        }
    }

    #[inline(always)]
    fn slot_by_index(&mut self, at: usize) -> Option<&mut Slot> {
        if let Some(s) = self.slots.get_mut(at) {
            return Some(s);
        }
        let ov_idx = at.checked_sub(SLOTS)?;
        self.overflow.as_deref_mut()?.slots.get_mut(ov_idx)
    }

    #[cold]
    fn slot_overflow(&mut self, props: u32) -> Option<&mut Slot> {
        let ov = self
            .overflow
            .get_or_insert_with(|| Box::new(OverflowTable::new()));
        let ov_idx = ov.find_or_insert(props)?;
        let global_idx = SLOTS.wrapping_add(ov_idx);
        self.last_props = props;
        self.last_slot = global_idx;
        ov.slots.get_mut(ov_idx)
    }

    #[cold]
    #[inline(never)]
    fn slot_slow(&mut self, props: u32) -> Option<&mut Slot> {
        if let Some(at) = self.slots.iter().position(|s| s.props == props) {
            self.last_props = props;
            self.last_slot = at;
            return self.slots.get_mut(at);
        }
        let found_at = if self.used_slots != u8::MAX {
            let at = self.used_slots.trailing_ones() as usize;
            if let Some(s) = self.slots.get_mut(at) {
                self.used_slots |= 1u8 << at;
                s.props = props;
                s.reset();
                self.last_props = props;
                self.last_slot = at;
                Some(at)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(at) = found_at {
            return self.slots.get_mut(at);
        }
        self.slot_overflow(props)
    }

    #[inline(always)]
    fn slot(&mut self, props: u32) -> Option<&mut Slot> {
        if props != 0 && self.last_props == props {
            let at = self.last_slot;
            if at < SLOTS.wrapping_add(OVERFLOW_SLOTS) {
                return self.slot_by_index(at);
            }
        }
        self.slot_slow(props)
    }

    /// The nearest glyph at or before `from` that `keep` does not ignore.
    /// `props` is not zero.
    #[inline]
    pub(crate) fn back(
        &mut self,
        props: u32,
        from: usize,
        mut keep: impl FnMut(usize) -> bool,
    ) -> Option<usize> {
        if keep(from) {
            return Some(from);
        }
        let slot = self.slot(props)?;
        let epoch = slot.back_gen;
        let mut at = from;
        let target = loop {
            if at < slot.back_end
                && let Some(t) = slot.back.get(at).copied().and_then(|w| decode(epoch, w))
            {
                break t;
            }
            if at == 0 {
                break None;
            }
            at = at.wrapping_sub(1);
            if keep(at) {
                break Some(at);
            }
        };
        if slot.back.len() <= from {
            slot.back
                .resize(from.saturating_add(from >> 1).saturating_add(32), 0);
        }
        if slot.back_end <= from {
            slot.back_end = from.wrapping_add(1);
        }
        if let Some(link) = slot.back.get_mut(from) {
            *link = encode(epoch, target);
        }
        target
    }

    /// The nearest glyph in `from..len` that `keep` does not ignore.
    /// `props` is not zero and `from < len`.
    #[inline]
    pub(crate) fn fore(
        &mut self,
        props: u32,
        from: usize,
        len: usize,
        mut keep: impl FnMut(usize) -> bool,
    ) -> Option<usize> {
        if keep(from) {
            return Some(from);
        }
        let slot = self.slot(props)?;
        let epoch = slot.fore_gen;
        let mut at = from;
        let target = loop {
            if at >= slot.fore_start
                && let Some(t) = slot.fore.get(at).copied().and_then(|w| decode(epoch, w))
            {
                break t;
            }
            at = at.wrapping_add(1);
            if at >= len {
                break None;
            }
            if keep(at) {
                break Some(at);
            }
        };
        if slot.fore.len() < len {
            slot.fore.resize(len, 0);
        }
        if slot.fore_start > from {
            slot.fore_start = from;
        }
        if let Some(link) = slot.fore.get_mut(from) {
            *link = encode(epoch, target);
        }
        target
    }

    /// Closure-free [`Self::back`] when `props` only tests `IGNORE_FLAGS` (`props & !0x0E == 0`).
    #[inline]
    pub(crate) fn back_ignore(
        &mut self,
        props: u32,
        from: usize,
        glyph_props: &[u16],
    ) -> Option<usize> {
        if u32::from(glyph_props.get(from).copied().unwrap_or(0)) & props == 0 {
            return Some(from);
        }
        let slot = self.slot(props)?;
        let epoch = slot.back_gen;
        let mut at = from;
        let target = loop {
            if at < slot.back_end
                && let Some(t) = slot.back.get(at).copied().and_then(|w| decode(epoch, w))
            {
                break t;
            }
            if at == 0 {
                break None;
            }
            at = at.wrapping_sub(1);
            if u32::from(glyph_props.get(at).copied().unwrap_or(0)) & props == 0 {
                break Some(at);
            }
        };
        if slot.back.len() <= from {
            slot.back
                .resize(from.saturating_add(from >> 1).saturating_add(32), 0);
        }
        if slot.back_end <= from {
            slot.back_end = from.wrapping_add(1);
        }
        if let Some(link) = slot.back.get_mut(from) {
            *link = encode(epoch, target);
        }
        target
    }

    /// Closure-free [`Self::fore`] when `props` only tests `IGNORE_FLAGS` (`props & !0x0E == 0`).
    #[inline]
    pub(crate) fn fore_ignore(
        &mut self,
        props: u32,
        from: usize,
        len: usize,
        glyph_props: &[u16],
    ) -> Option<usize> {
        if u32::from(glyph_props.get(from).copied().unwrap_or(0)) & props == 0 {
            return Some(from);
        }
        let slot = self.slot(props)?;
        let epoch = slot.fore_gen;
        let mut at = from;
        let target = loop {
            if at >= slot.fore_start
                && let Some(t) = slot.fore.get(at).copied().and_then(|w| decode(epoch, w))
            {
                break t;
            }
            at = at.wrapping_add(1);
            if at >= len {
                break None;
            }
            if u32::from(glyph_props.get(at).copied().unwrap_or(0)) & props == 0 {
                break Some(at);
            }
        };
        if slot.fore.len() < len {
            slot.fore.resize(len, 0);
        }
        if slot.fore_start > from {
            slot.fore_start = from;
        }
        if let Some(link) = slot.fore.get_mut(from) {
            *link = encode(epoch, target);
        }
        target
    }

    /// The backward links from `start` on are stale.
    #[inline]
    pub(crate) fn forget_back(&mut self, start: usize) {
        let mut bits = self.used_slots;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits.wrapping_sub(1);
            if let Some(s) = self.slots.get_mut(i)
                && start < s.back_end
            {
                if start == 0 {
                    s.bump_back_gen();
                } else {
                    if let Some(stale) = s.back.get_mut(start..s.back_end) {
                        stale.fill(0);
                    }
                    s.back_end = start;
                }
            }
        }
        if let Some(ov) = self.overflow.as_deref_mut() {
            for (word_idx, &word) in ov.used_bits.iter().enumerate() {
                let mut b = word;
                let base = word_idx.wrapping_mul(64);
                while b != 0 {
                    let i = b.trailing_zeros() as usize;
                    b &= b.wrapping_sub(1);
                    if let Some(s) = ov.slots.get_mut(base.wrapping_add(i))
                        && start < s.back_end
                    {
                        if start == 0 {
                            s.bump_back_gen();
                        } else {
                            if let Some(stale) = s.back.get_mut(start..s.back_end) {
                                stale.fill(0);
                            }
                            s.back_end = start;
                        }
                    }
                }
            }
        }
    }

    /// The forward links of `start..end` are stale.
    #[inline]
    pub(crate) fn forget_fore(&mut self, start: usize, end: usize) {
        let mut bits = self.used_slots;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits.wrapping_sub(1);
            if let Some(s) = self.slots.get_mut(i) {
                let end = end.min(s.fore.len());
                if end > s.fore_start {
                    if start <= s.fore_start && end >= s.fore.len() {
                        s.bump_fore_gen();
                    } else if let Some(stale) = s.fore.get_mut(start.max(s.fore_start)..end) {
                        stale.fill(0);
                    }
                }
            }
        }
        if let Some(ov) = self.overflow.as_deref_mut() {
            for (word_idx, &word) in ov.used_bits.iter().enumerate() {
                let mut b = word;
                let base = word_idx.wrapping_mul(64);
                while b != 0 {
                    let i = b.trailing_zeros() as usize;
                    b &= b.wrapping_sub(1);
                    if let Some(s) = ov.slots.get_mut(base.wrapping_add(i)) {
                        let end = end.min(s.fore.len());
                        if end > s.fore_start {
                            if start <= s.fore_start && end >= s.fore.len() {
                                s.bump_fore_gen();
                            } else if let Some(stale) = s.fore.get_mut(start.max(s.fore_start)..end)
                            {
                                stale.fill(0);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Every forward link is stale (the glyphs moved).
    #[inline]
    pub(crate) fn forget_all_fore(&mut self) {
        let mut bits = self.used_slots;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits.wrapping_sub(1);
            if let Some(s) = self.slots.get_mut(i) {
                s.bump_fore_gen();
            }
        }
        if let Some(ov) = self.overflow.as_deref_mut() {
            for (word_idx, &word) in ov.used_bits.iter().enumerate() {
                let mut b = word;
                let base = word_idx.wrapping_mul(64);
                while b != 0 {
                    let i = b.trailing_zeros() as usize;
                    b &= b.wrapping_sub(1);
                    if let Some(s) = ov.slots.get_mut(base.wrapping_add(i)) {
                        s.bump_fore_gen();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adr0408_i2_links_match_plain_walks_under_rewrites() {
        // A small linear congruential generator drives glyph rewrites.
        let mut state = 12345u32;
        let mut rand = || {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 16) as usize
        };
        let mut keep = [false; 40];
        let mut links = SkipLinks::default();
        for step in 0..20_000 {
            let props = u32::try_from(rand() % 6).unwrap_or(0).wrapping_add(1);
            let from = rand() % 40;
            // Each props value ignores a different part of the glyphs.
            let k = |at: usize| keep.get(at).copied().unwrap_or(false) ^ (at % 7 == props as usize);
            let expected = (0..=from).rev().find(|&at| k(at));
            assert_eq!(links.back(props, from, k), expected, "step {step}");
            let expected = (from..40).find(|&at| k(at));
            assert_eq!(links.fore(props, from, 40, k), expected, "step {step}");
            match rand() % 8 {
                0 => {
                    // Positions `start..` are rewritten: backward links there go,
                    // and every forward link that may pass over them.
                    let start = rand() % 40;
                    for v in keep.get_mut(start..).unwrap_or_default() {
                        *v = rand() % 3 == 0;
                    }
                    links.forget_back(start);
                    links.forget_all_fore();
                }
                1 => {
                    let end = rand() % 41;
                    for v in keep.get_mut(..end).unwrap_or_default() {
                        *v = rand() % 3 == 0;
                    }
                    links.forget_back(0);
                    links.forget_fore(0, end);
                }
                2 => links.reset(),
                _ => {}
            }
        }
    }

    #[test]
    fn adr0435_i2_generation_wraparound_eviction_and_forget_parity() {
        let mut keep = [false; 64];
        for (i, slot) in keep.iter_mut().enumerate() {
            *slot = i % 5 == 0 || i % 11 == 3;
        }
        let mut links = SkipLinks::default();
        // Force > 8 props evictions and > 255 generation wraparounds.
        for cycle in 0..300u32 {
            let props_a = (cycle % 12).wrapping_add(1);
            let props_b = ((cycle + 5) % 12).wrapping_add(1);
            let k_a =
                |at: usize| keep.get(at).copied().unwrap_or(false) ^ (at % 7 == props_a as usize);
            let k_b =
                |at: usize| keep.get(at).copied().unwrap_or(false) ^ (at % 7 == props_b as usize);
            for &pos in &[0usize, 7, 31, 63] {
                assert_eq!(
                    links.back(props_a, pos, k_a),
                    (0..=pos).rev().find(|&at| k_a(at)),
                    "cycle {cycle} back a {pos}"
                );
                assert_eq!(
                    links.fore(props_a, pos, 64, k_a),
                    (pos..64).find(|&at| k_a(at)),
                    "cycle {cycle} fore a {pos}"
                );
                assert_eq!(
                    links.back(props_b, pos, k_b),
                    (0..=pos).rev().find(|&at| k_b(at)),
                    "cycle {cycle} back b {pos}"
                );
            }
            if cycle % 3 == 0 {
                if let Some(v) = keep.get_mut(20) {
                    *v = !*v;
                }
                links.forget_back(20);
                links.forget_fore(20, 21);
                let k_a = |at: usize| {
                    keep.get(at).copied().unwrap_or(false) ^ (at % 7 == props_a as usize)
                };
                for &pos in &[19usize, 20, 21, 50] {
                    assert_eq!(
                        links.back(props_a, pos, k_a),
                        (0..=pos).rev().find(|&at| k_a(at)),
                        "cycle {cycle} post-forget back {pos}"
                    );
                    assert_eq!(
                        links.fore(props_a, pos, 64, k_a),
                        (pos..64).find(|&at| k_a(at)),
                        "cycle {cycle} post-forget fore {pos}"
                    );
                }
            } else if cycle % 3 == 1 {
                if let Some(v) = keep.get_mut(5) {
                    *v = !*v;
                }
                links.forget_back(0);
                links.forget_all_fore();
            }
            links.reset();
        }
    }
}
