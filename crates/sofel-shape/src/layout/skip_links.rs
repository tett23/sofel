//! Links over the runs of glyphs a lookup ignores.
//!
//! A contextual lookup that filters marks walks the same run of ignored
//! glyphs again from every position it starts at. A [`SkipLinks`]
//! remembers, per lookup props, where such a walk ended, so the next walk
//! that reaches the same glyph jumps there. A link depends only on the
//! glyphs it passes over; the buffer drops the links of the positions it
//! rewrites.

use alloc::vec::Vec;

const SLOTS: usize = 4;
/// No link known.
const UNKNOWN: u32 = 0;
/// The walk left the buffer.
const NONE: u32 = 1;

#[inline]
fn encode(target: Option<usize>) -> u32 {
    match target {
        None => NONE,
        Some(t) => u32::try_from(t)
            .ok()
            .and_then(|t| t.checked_add(2))
            .unwrap_or(UNKNOWN),
    }
}

#[inline]
fn decode(link: u32) -> Option<Option<usize>> {
    match link {
        UNKNOWN => None,
        NONE => Some(None),
        t => Some(Some(t.wrapping_sub(2) as usize)),
    }
}

#[derive(Clone, Debug, Default)]
struct Slot {
    props: u32,
    /// Links of `0..back_end` hold values; the rest is stale.
    back_end: usize,
    back: Vec<u32>,
    /// Links from `fore_start` on hold values; the rest is stale.
    fore_start: usize,
    fore: Vec<u32>,
}

impl Slot {
    fn reset(&mut self) {
        self.back_end = 0;
        self.fore_start = usize::MAX;
    }
}

/// The links of up to four lookup props.
#[derive(Clone, Debug, Default)]
pub(crate) struct SkipLinks {
    slots: [Slot; SLOTS],
    next: usize,
    used: bool,
}

impl SkipLinks {
    /// Drops every link.
    #[inline]
    pub(crate) fn reset(&mut self) {
        if self.used {
            self.used = false;
            for s in &mut self.slots {
                s.props = 0;
                s.reset();
            }
        }
    }

    #[inline]
    fn slot(&mut self, props: u32) -> Option<&mut Slot> {
        let at = match self.slots.iter().position(|s| s.props == props) {
            Some(at) => at,
            None => {
                let at = self.next & SLOTS.wrapping_sub(1);
                self.next = self.next.wrapping_add(1);
                self.used = true;
                if let Some(s) = self.slots.get_mut(at) {
                    s.props = props;
                    s.reset();
                }
                at
            }
        };
        self.slots.get_mut(at)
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
        let mut at = from;
        let target = loop {
            if at < slot.back_end
                && let Some(t) = slot.back.get(at).copied().and_then(decode)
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
                .resize(from.saturating_add(from >> 1).saturating_add(32), UNKNOWN);
        }
        if slot.back_end <= from {
            if let Some(stale) = slot.back.get_mut(slot.back_end..from) {
                stale.fill(UNKNOWN);
            }
            slot.back_end = from.wrapping_add(1);
        }
        if let Some(link) = slot.back.get_mut(from) {
            *link = encode(target);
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
        let mut at = from;
        let target = loop {
            if at >= slot.fore_start
                && let Some(t) = slot.fore.get(at).copied().and_then(decode)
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
            slot.fore.resize(len, UNKNOWN);
        }
        if slot.fore_start > from {
            let end = slot.fore_start.min(slot.fore.len());
            if let Some(stale) = slot.fore.get_mut(from..end) {
                stale.fill(UNKNOWN);
            }
            slot.fore_start = from;
        }
        if let Some(link) = slot.fore.get_mut(from) {
            *link = encode(target);
        }
        target
    }

    /// The backward links from `start` on are stale.
    #[inline]
    pub(crate) fn forget_back(&mut self, start: usize) {
        if self.used {
            for s in &mut self.slots {
                s.back_end = s.back_end.min(start);
            }
        }
    }

    /// The forward links of `start..end` are stale.
    #[inline]
    pub(crate) fn forget_fore(&mut self, start: usize, end: usize) {
        if self.used {
            for s in &mut self.slots {
                let end = end.min(s.fore.len());
                if end > s.fore_start
                    && let Some(stale) = s.fore.get_mut(start.max(s.fore_start)..end)
                {
                    stale.fill(UNKNOWN);
                }
            }
        }
    }

    /// Every forward link is stale (the glyphs moved).
    #[inline]
    pub(crate) fn forget_all_fore(&mut self) {
        if self.used {
            for s in &mut self.slots {
                s.fore_start = usize::MAX;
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
}
