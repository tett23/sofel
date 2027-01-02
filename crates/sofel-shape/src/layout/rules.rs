//! The rules of a lookup that can start at a glyph, as one list.
//!
//! A contextual or ligature lookup tries, at a glyph, every rule of every
//! subtable that covers it, and nearly all of them fail at the glyph right
//! before or right after. [`Rules`] keeps, for a lookup and a glyph, the
//! rules in the order they are tried ([`Unit`]), and for that and one
//! neighbour a bit per rule: whether the neighbour is one the rule asks
//! for. The rules left after both neighbours are the ones to try.

use alloc::vec::Vec;

use sofel_font::read::GlyphId;
use sofel_font::read::gsub::{Ligature, SubstSubtable};
use sofel_font::read::layout::{
    ChainRule, ChainedSequenceContext, Coverage, CoverageArray, Rule, SequenceContext,
};

use super::slots::Slots;

/// The most units of one list; longer ones keep whole subtables.
const MAX_LIST: usize = 4096;
/// The most units of all lists.
const MAX_UNITS: usize = 256 * 1024;
/// The lists turned away before the others are dropped to make room.
const MAX_REFUSED: u32 = 64 * 1024;
/// The most slots; powers of two.
const MAX_LISTS: usize = 64 * 1024;
const MAX_MASKS: usize = 128 * 1024;
/// The most words of the masks of long lists (4 MiB).
const MAX_WIDE: usize = 512 * 1024;

/// What a unit tries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum UnitKind {
    /// A single substitution; the value is the new glyph.
    Single,
    /// A whole subtable that needs no neighbour. The value is 0.
    Whole,
    /// A whole contextual subtable. The value is 0.
    WholeContext,
    /// A whole forward-only contextual subtable (no backtrack). The value is 0.
    WholeForwardContext,
    /// A ligature; the value is its offset in the table. So for the others,
    /// and the number is the width of a value.
    Ligature(u8),
    Rule(u8),
    ChainRule(u8),
    /// A pre-validated `ChainRule` whose section lengths fit in `u8`.
    ChainRulePacked {
        width: u8,
        bt: u8,
        inp: u8,
        la: u8,
        rec: u8,
    },
    /// A `ChainedSequenceContext::Coverages` (Format 3) subtable with pre-extracted
    /// section lengths and an optional single-glyph anchor.
    ChainCoverages {
        bt_len: u8,
        in_len: u8,
        la_len: u8,
        anchor_kind: u8,
        anchor_depth: u8,
    },
}

/// One thing to try.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Unit {
    pub(crate) value: u32,
    /// The position among the lookup's subtables.
    pub(crate) subtable: u16,
    pub(crate) kind: UnitKind,
}

pub(crate) const SIDE_NEXT0: u8 = 1 << 0;
pub(crate) const SIDE_PREV0: u8 = 1 << 1;
pub(crate) const SIDE_NEXT1: u8 = 1 << 2;
pub(crate) const SIDE_PREV1: u8 = 1 << 3;
pub(crate) const SIDE_ALL: u8 = SIDE_NEXT0 | SIDE_PREV0 | SIDE_NEXT1 | SIDE_PREV1;

const LIST_CONTEXTUAL: u8 = 1 << 0;
const LIST_LONG: u8 = 1 << 1;
const LIST_HAS_PACKED_CLASSES: u8 = 1 << 2;
const LIST_TRIE_FORE_CANDIDATE: u8 = 1 << 3;
const LIST_HAS_RULE_CLASSES: u8 = 1 << 4;
const LIST_SINGLE_CLASS_CHAIN: u8 = 1 << 5;

/// The units of a lookup and a glyph.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct List {
    pub(crate) start: u32,
    pub(crate) len: u32,
    /// When all units come from one subtable and set, their subtable and set indices.
    pub(crate) subtable: u16,
    pub(crate) set_index: u16,
    /// Bitmask of `SIDE_*` sides any unit in this list may inspect.
    pub(crate) side_mask: u8,
    flags: u8,
}

impl List {
    #[inline(always)]
    pub(crate) fn contextual(self) -> bool {
        self.flags & LIST_CONTEXTUAL != 0
    }

    #[inline(always)]
    pub(crate) fn long(self) -> bool {
        self.flags & LIST_LONG != 0
    }

    #[inline(always)]
    pub(crate) fn has_packed_classes(self) -> bool {
        self.flags & LIST_HAS_PACKED_CLASSES != 0
    }

    #[inline(always)]
    pub(crate) fn trie_fore_candidate(self) -> bool {
        self.flags & LIST_TRIE_FORE_CANDIDATE != 0
    }

    #[inline(always)]
    pub(crate) fn has_rule_classes(self) -> bool {
        self.flags & LIST_HAS_RULE_CLASSES != 0
    }

    #[inline(always)]
    pub(crate) fn is_single_class_chain(self) -> bool {
        self.flags & LIST_SINGLE_CLASS_CHAIN != 0
    }
}

/// The units of a list that one or two neighbours leave.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Mask {
    /// A bit per unit; in a long list, a bit per 64 units.
    pub(crate) bits: u64,
    /// Where the bits per unit of a long list are, a word for each bit set
    /// in `bits`; 0 for every unit.
    at: u32,
}

impl Mask {
    pub(crate) const ALL: Mask = Mask {
        bits: u64::MAX,
        at: 0,
    };
}

/// The lists and the masks met so far.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rules {
    lists: Slots<List>,
    /// The bits, or for a long list where they are in `wide`.
    masks: Slots<u64>,
    /// For each mask of a long list, [`Mask::bits`] and the words after it.
    wide: Vec<u64>,
    /// The lists by what they hold, as their lookup, start and length: many
    /// glyphs of a lookup have the same one.
    same: Slots<(u32, u32, u32)>,
    units: Vec<Unit>,
    /// The lists turned away since the units were full.
    refused: u32,
    ready: bool,
}

/// A side of the current glyph and the glyph there that the lookup does not
/// ignore, or the one past it for a depth of 1; `None` past the edge of the
/// buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Prev(u8, Option<GlyphId>),
    Next(u8, Option<GlyphId>),
}

/// The key of a lookup and a glyph; `None` for ones that do not fit.
#[inline(always)]
pub(crate) fn list_key(table: usize, lookup: usize, glyph: u32) -> Option<u64> {
    if glyph >> 16 != 0 || lookup >> 15 != 0 {
        return None;
    }
    let lookup = (lookup << 1 | (table & 1)) as u64;
    Some(1 << 63 | lookup << 16 | u64::from(glyph))
}

/// The key of a list and a neighbour.
#[inline(always)]
fn mask_key(list: List, side: Side) -> Option<u64> {
    let (glyph, side) = match side {
        Side::Prev(depth, g) => (g, u64::from(depth & 1) << 1),
        Side::Next(depth, g) => (g, u64::from(depth & 1) << 1 | 1),
    };
    // 0 is the edge.
    let glyph = match glyph {
        Some(g) if g.0 >> 16 == 0 => u64::from(g.0).wrapping_add(1),
        Some(_) => return None,
        None => 0,
    };
    Some(1 << 63 | glyph << 34 | side << 32 | u64::from(list.start))
}

impl Rules {
    pub(crate) fn clear(&mut self) {
        self.lists.clear();
        self.masks.clear();
        self.same.clear();
        self.units.clear();
        self.wide.clear();
        self.refused = 0;
        self.ready = false;
    }

    #[inline(always)]
    pub(crate) fn is_ready(&self) -> bool {
        self.ready
    }

    /// Takes the memory of the first tables, for runs after a first one that
    /// does without them.
    pub(crate) fn reserve(&mut self) {
        self.lists.reserve();
        self.same.reserve();
        self.masks.reserve();
        if self.units.capacity() == 0 {
            self.units.reserve(256);
        }
    }

    /// Makes room between shaping calls; lists handed out before are void.
    pub(crate) fn make_room(&mut self) {
        if self.refused > MAX_REFUSED {
            self.clear();
        }
        self.lists.start();
        self.same.start();
        self.masks.start();
        if self.units.capacity() == 0 {
            self.units.reserve(256);
        }
        self.ready = true;
    }

    #[inline(always)]
    pub(crate) fn list(&self, key: u64) -> Option<List> {
        self.lists.get(key)
    }

    #[inline(always)]
    pub(crate) fn unit(&self, list: List, i: u32) -> Option<Unit> {
        self.units.get(list.start.wrapping_add(i) as usize).copied()
    }

    #[inline(always)]
    pub(crate) fn mask(&self, list: List, side: Side) -> Option<Mask> {
        let value = self.masks.get(mask_key(list, side)?)?;
        if !list.long() {
            return Some(Mask { bits: value, at: 0 });
        }
        let at = u32::try_from(value).ok()?;
        Some(Mask {
            bits: *self.wide.get(at as usize)?,
            at: at.wrapping_add(1),
        })
    }

    /// The bits of units `64 * word..` of a long list.
    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn word(&self, mask: Mask, word: u32) -> u64 {
        if mask.at == 0 {
            return u64::MAX;
        }
        let before = mask.bits & 1u64.wrapping_shl(word).wrapping_sub(1);
        self.wide
            .get(mask.at.wrapping_add(before.count_ones()) as usize)
            .copied()
            .unwrap_or(u64::MAX)
    }

    /// Bitwise AND of units `64 * word..` across four masks of a long list.
    #[inline(always)]
    pub(crate) fn word_and4(&self, masks: &[Mask; 4], word: u32) -> u64 {
        let before_mask = 1u64.wrapping_shl(word).wrapping_sub(1);
        let wide = self.wide.as_slice();
        let mut out = u64::MAX;
        for &m in masks {
            if m.at != 0 {
                let before = m.bits & before_mask;
                let w = wide
                    .get(m.at.wrapping_add(before.count_ones()) as usize)
                    .copied()
                    .unwrap_or(u64::MAX);
                out &= w;
                if out == 0 {
                    return 0;
                }
            }
        }
        out
    }

    /// Adds a list. Each subtable that covers the glyph comes as its
    /// position, the coverage index, and what it is.
    pub(crate) fn add<'a>(
        &mut self,
        key: u64,
        glyph: GlyphId,
        table: &[u8],
        subtables: impl Iterator<Item = (u32, u32, Subtable<'a>)> + Clone,
    ) -> Option<List> {
        let start = self.units.len();
        if start > MAX_UNITS - MAX_LIST {
            self.refused = self.refused.saturating_add(1);
            if self.refused > MAX_REFUSED {
                self.ready = false;
            }
            return None;
        }
        let mut has_packed_classes = false;
        let mut all_packed_classes = true;
        let mut non_empty_subtables = 0u32;
        let mut has_rule_classes = false;
        let mut only_subtable = u16::MAX;
        let mut only_set = u16::MAX;
        for (subtable, index, s) in subtables.clone() {
            let sub_u16 = u16::try_from(subtable).ok()?;
            let before = self.units.len();
            if let Some(info) = push_rules(&mut self.units, table, glyph, sub_u16, index, &s) {
                has_packed_classes |= info.has_packed_classes;
                has_rule_classes |= info.has_rule_classes;
                if self.units.len() > before {
                    non_empty_subtables = non_empty_subtables.saturating_add(1);
                    all_packed_classes &= info.all_packed_classes;
                    if non_empty_subtables == 1 {
                        only_subtable = sub_u16;
                        only_set = info.set_index;
                    } else {
                        only_subtable = u16::MAX;
                        only_set = u16::MAX;
                    }
                }
            } else {
                all_packed_classes = false;
                self.units.truncate(before);
                self.units.push(whole(sub_u16, &s));
                non_empty_subtables = non_empty_subtables.saturating_add(1);
                only_subtable = u16::MAX;
                only_set = u16::MAX;
            }
        }
        if self.units.len().wrapping_sub(start) > MAX_LIST {
            has_packed_classes = false;
            all_packed_classes = false;
            has_rule_classes = false;
            only_subtable = u16::MAX;
            only_set = u16::MAX;
            self.units.truncate(start);
            for (subtable, _, s) in subtables {
                let sub_u16 = u16::try_from(subtable).ok()?;
                self.units.push(whole(sub_u16, &s));
            }
        }
        if self.units.len() > MAX_UNITS {
            self.units.truncate(start);
            return None;
        }
        let mut side_mask = 0u8;
        let mut has_deep_fore = false;
        for u in self.units.get(start..)? {
            side_mask |= match u.kind {
                UnitKind::Single | UnitKind::Whole => 0,
                UnitKind::WholeForwardContext | UnitKind::Ligature(_) | UnitKind::Rule(_) => {
                    SIDE_NEXT0 | SIDE_NEXT1
                }
                UnitKind::WholeContext | UnitKind::ChainRule(_) => SIDE_ALL,
                UnitKind::ChainRulePacked { bt, inp, la, .. } => {
                    let mut m = 0u8;
                    if bt >= 1 {
                        m |= SIDE_PREV0;
                    }
                    if bt >= 2 {
                        m |= SIDE_PREV1;
                    }
                    let fore = inp.saturating_add(la);
                    if fore >= 1 {
                        m |= SIDE_NEXT0;
                    }
                    if fore >= 2 {
                        m |= SIDE_NEXT1;
                    }
                    if fore > 2 {
                        has_deep_fore = true;
                    }
                    m
                }
                UnitKind::ChainCoverages {
                    bt_len,
                    in_len,
                    la_len,
                    ..
                } => {
                    let mut m = 0u8;
                    if bt_len >= 1 {
                        m |= SIDE_PREV0;
                    }
                    if bt_len >= 2 {
                        m |= SIDE_PREV1;
                    }
                    if in_len.saturating_sub(1).saturating_add(la_len) >= 1 {
                        m |= SIDE_NEXT0;
                    }
                    if in_len.saturating_sub(1).saturating_add(la_len) >= 2 {
                        m |= SIDE_NEXT1;
                    }
                    m
                }
            };
        }
        let contextual = side_mask != 0
            || self
                .units
                .get(start..)?
                .iter()
                .any(|u| !matches!(u.kind, UnitKind::Single | UnitKind::Whole));
        let len = self.units.len().wrapping_sub(start);
        // The position of a subtable means nothing in another lookup.
        let lookup = u32::try_from(key >> 16 & 0xFFFF).ok()?;
        let seed = u64::from(lookup) << 32 | len as u64;
        let hash = self.units.get(start..)?.iter().fold(seed, |h, u| {
            h.rotate_left(5)
                .wrapping_mul(0x517C_C1B7_2722_0A95)
                .wrapping_add(u64::from(u.subtable) << 32 | u64::from(u.value))
        });
        let hash = hash | 1 << 63;
        let same = self.same.get(hash).filter(|&(l, at, n)| {
            let at = at as usize;
            l == lookup
                && n as usize == len
                && self.units.get(at..at.wrapping_add(len)) == self.units.get(start..)
        });
        let start = match same {
            Some((_, at, _)) => {
                self.units.truncate(start);
                at
            }
            None => {
                let start = u32::try_from(start).ok()?;
                self.same
                    .put(hash, (lookup, start, u32::try_from(len).ok()?), MAX_LISTS);
                start
            }
        };
        let mut flags = 0u8;
        if contextual {
            flags |= LIST_CONTEXTUAL;
        }
        if len > 64 {
            flags |= LIST_LONG;
        }
        if has_packed_classes {
            flags |= LIST_HAS_PACKED_CLASSES;
        }
        if non_empty_subtables == 1
            && all_packed_classes
            && has_packed_classes
            && len > 64
            && (side_mask & (SIDE_PREV0 | SIDE_PREV1)) == 0
            && has_deep_fore
        {
            flags |= LIST_TRIE_FORE_CANDIDATE;
        }
        if has_rule_classes {
            flags |= LIST_HAS_RULE_CLASSES;
        }
        if non_empty_subtables == 1
            && only_set != u16::MAX
            && all_packed_classes
            && has_packed_classes
        {
            flags |= LIST_SINGLE_CLASS_CHAIN;
        }
        let list = List {
            start,
            len: u32::try_from(len).ok()?,
            subtable: only_subtable,
            set_index: only_set,
            side_mask,
            flags,
        };
        self.lists.put(key, list, MAX_LISTS);
        Some(list)
    }

    /// The bits of the units of `list` that a neighbour does not rule out,
    /// using lightweight neighbour ID resolution and whole-subtable callbacks.
    pub(crate) fn add_mask_with(
        &mut self,
        list: List,
        side: Side,
        table: &[u8],
        mut neighbour: impl FnMut(u16, Side) -> Option<(Option<u32>, Option<u32>)>,
        mut whole: impl FnMut(u16, Side) -> Option<bool>,
    ) -> Option<Mask> {
        let key = mask_key(list, side)?;
        // The words of a long list, and which of them have bits.
        let first = self.wide.len();
        if list.long() && first > MAX_WIDE - MAX_LIST / 64 - 1 {
            self.refused = self.refused.saturating_add(1);
            if self.refused > MAX_REFUSED {
                self.ready = false;
            }
            return None;
        }
        if list.long() {
            self.wide.push(0);
        }
        let mut words = 0u64;
        let mut mask = 0u64;
        let mut open: Option<(u16, Option<Asks>)> = None;
        for i in 0..list.len {
            let unit = self.unit(list, i)?;
            if i != 0 && i & 63 == 0 && mask != 0 {
                words |= 1u64 << (i.wrapping_sub(1) >> 6 & 63);
                self.wide.push(mask);
                mask = 0;
            }
            let may = match unit.kind {
                UnitKind::Single | UnitKind::Whole => true,
                UnitKind::WholeContext
                | UnitKind::WholeForwardContext
                | UnitKind::ChainCoverages { .. } => whole(unit.subtable, side).unwrap_or(true),
                _ => {
                    let cached = matches!(&open, Some((at, _)) if *at == unit.subtable);
                    if !cached {
                        let asks = neighbour(unit.subtable, side)
                            .map(|(near, ahead)| Asks { near, ahead });
                        open = Some((unit.subtable, asks));
                    }
                    open.as_ref()
                        .and_then(|(_, asks)| asks.as_ref())
                        .and_then(|asks| asks.unit(unit, side, table))
                        .unwrap_or(true)
                }
            };
            if may {
                mask |= 1u64 << (i & 63);
            }
        }
        if !list.long() {
            self.masks.put(key, mask, MAX_MASKS);
            return Some(Mask { bits: mask, at: 0 });
        }
        if mask != 0 {
            words |= 1u64 << (list.len.wrapping_sub(1) >> 6 & 63);
            self.wide.push(mask);
        }
        *self.wide.get_mut(first)? = words;
        self.masks.put(key, first as u64, MAX_MASKS);
        self.mask(list, side)
    }

    /// The bits of the units of `list` that a neighbour does not rule out.
    #[cfg(test)]
    pub(crate) fn add_mask<'a>(
        &mut self,
        list: List,
        side: Side,
        table: &'a [u8],
        subtable: impl Fn(u32) -> Option<Subtable<'a>>,
    ) -> Option<Mask> {
        self.add_mask_with(
            list,
            side,
            table,
            |pos, side| subtable(u32::from(pos)).map(|s| Asks::ids_from_subtable(&s, side)),
            |pos, side| subtable(u32::from(pos)).and_then(|s| whole_covers(&s, side)),
        )
    }
}

/// A subtable, as much of it as is told apart here.
#[derive(Clone, Copy)]
pub(crate) enum Subtable<'a> {
    Single(u32),
    Ligature(SubstSubtable<'a>),
    Context(SequenceContext<'a>),
    Chain(ChainedSequenceContext<'a>),
    /// A reverse chaining substitution: its backtrack and its lookahead.
    Reverse(CoverageArray<'a>, CoverageArray<'a>),
    Other,
}

fn whole(subtable: u16, s: &Subtable<'_>) -> Unit {
    let (kind, value) = match s {
        Subtable::Single(glyph) => (UnitKind::Single, *glyph),
        Subtable::Other => (UnitKind::Whole, 0),
        Subtable::Context(_) | Subtable::Ligature(_) => (UnitKind::WholeForwardContext, 0),
        _ => (UnitKind::WholeContext, 0),
    };
    Unit {
        value,
        subtable,
        kind,
    }
}

fn offset_in(table: &[u8], part: &[u8]) -> Option<usize> {
    let at = part.as_ptr().addr().checked_sub(table.as_ptr().addr())?;
    (at.checked_add(part.len())? <= table.len()).then_some(at)
}

#[derive(Default)]
struct PushInfo {
    has_packed_classes: bool,
    has_rule_classes: bool,
    all_packed_classes: bool,
    set_index: u16,
}

impl PushInfo {
    const fn empty() -> Self {
        Self {
            has_packed_classes: false,
            has_rule_classes: false,
            all_packed_classes: false,
            set_index: u16::MAX,
        }
    }
}

/// Adds the rules of a subtable; returns [`PushInfo`],
/// or `None` when they cannot be listed.
fn push_rules(
    units: &mut Vec<Unit>,
    table: &[u8],
    glyph: GlyphId,
    subtable: u16,
    index: u32,
    s: &Subtable<'_>,
) -> Option<PushInfo> {
    let mut info = PushInfo::empty();
    let mut push = |set: &[u8], offset: u32, kind: UnitKind| -> Option<()> {
        let at = offset_in(table, set)?.checked_add(offset as usize)?;
        units.push(Unit {
            value: u32::try_from(at).ok()?,
            subtable,
            kind,
        });
        Some(())
    };
    match s {
        Subtable::Ligature(SubstSubtable::Ligature { ligature_sets, .. }) => {
            if index as usize >= ligature_sets.len() {
                return Some(info);
            }
            let Some(set) = ligature_sets.get(index as usize).ok()? else {
                return Some(info);
            };
            for i in 0..set.len().min(MAX_LIST) {
                if set.get(i).ok()?.is_some() {
                    let kind = UnitKind::Ligature(u8::try_from(set.width()).ok()?);
                    push(set.data(), set.offset(i)?, kind)?;
                }
            }
        }
        Subtable::Context(s) => {
            let (sets, set, width, is_classes) = match s {
                SequenceContext::Glyphs { rule_sets, .. } => {
                    (rule_sets, index, rule_sets.value_width(), false)
                }
                SequenceContext::Classes {
                    class_def,
                    rule_sets,
                    ..
                } => (
                    rule_sets,
                    class_def.get(glyph),
                    rule_sets.value_width(),
                    true,
                ),
                SequenceContext::Coverages { .. } => return None,
            };
            if set as usize >= sets.len() {
                return Some(info);
            }
            let Some(set_val) = sets.get(set as usize).ok()? else {
                return Some(info);
            };
            info.set_index = u16::try_from(set).unwrap_or(u16::MAX);
            for i in 0..set_val.len().min(MAX_LIST) {
                if set_val.get(i).ok()?.is_some() {
                    let w = u8::try_from(width).ok()?;
                    if is_classes && w == 2 {
                        info.has_rule_classes = true;
                    }
                    push(set_val.data(), set_val.offset(i)?, UnitKind::Rule(w))?;
                }
            }
        }
        Subtable::Chain(s) => {
            let (sets, set, width, is_classes) = match s {
                ChainedSequenceContext::Glyphs { rule_sets, .. } => {
                    (rule_sets, index, rule_sets.value_width(), false)
                }
                ChainedSequenceContext::Classes {
                    input_class_def,
                    rule_sets,
                    ..
                } => (
                    rule_sets,
                    input_class_def.get(glyph),
                    rule_sets.value_width(),
                    true,
                ),
                ChainedSequenceContext::Coverages {
                    backtrack,
                    input,
                    lookahead,
                    ..
                } => {
                    let (Ok(bt_len), Ok(in_len), Ok(la_len)) = (
                        u8::try_from(backtrack.len()),
                        u8::try_from(input.len()),
                        u8::try_from(lookahead.len()),
                    ) else {
                        return None;
                    };
                    if in_len == 0 {
                        return None;
                    }
                    let mut anchor_kind = super::context_index::ANCHOR_NONE;
                    let mut anchor_depth = 0u8;
                    let mut anchor_glyph = 0u32;
                    for k in (0..backtrack.len()).rev() {
                        if let Ok(Some(cov)) = backtrack.get(k)
                            && let Some(g) = crate::buffer::single_coverage_glyph(&cov)
                            && let Ok(depth) = u8::try_from(k)
                        {
                            anchor_kind = super::context_index::ANCHOR_BT;
                            anchor_depth = depth;
                            anchor_glyph = g;
                            break;
                        }
                    }
                    if anchor_kind == super::context_index::ANCHOR_NONE {
                        for k in (0..lookahead.len()).rev() {
                            if let Ok(Some(cov)) = lookahead.get(k)
                                && let Some(g) = crate::buffer::single_coverage_glyph(&cov)
                                && let Ok(depth) = u8::try_from(k)
                            {
                                anchor_kind = super::context_index::ANCHOR_LA;
                                anchor_depth = depth;
                                anchor_glyph = g;
                                break;
                            }
                        }
                    }
                    if anchor_kind == super::context_index::ANCHOR_NONE {
                        for k in (1..input.len()).rev() {
                            if let Ok(Some(cov)) = input.get(k)
                                && let Some(g) = crate::buffer::single_coverage_glyph(&cov)
                                && let Ok(depth) = u8::try_from(k.wrapping_sub(1))
                            {
                                anchor_kind = super::context_index::ANCHOR_IN;
                                anchor_depth = depth;
                                anchor_glyph = g;
                                break;
                            }
                        }
                    }
                    units.push(Unit {
                        value: anchor_glyph,
                        subtable,
                        kind: UnitKind::ChainCoverages {
                            bt_len,
                            in_len,
                            la_len,
                            anchor_kind,
                            anchor_depth,
                        },
                    });
                    return Some(info);
                }
            };
            if set as usize >= sets.len() {
                return Some(info);
            }
            let Some(set_val) = sets.get(set as usize).ok()? else {
                return Some(info);
            };
            info.set_index = u16::try_from(set).unwrap_or(u16::MAX);
            info.all_packed_classes =
                is_classes && width == 2 && !set_val.is_empty() && set_val.len() <= MAX_LIST;
            let mut pushed = 0usize;
            for i in 0..set_val.len().min(MAX_LIST) {
                if let Some(rule) = set_val.get(i).ok()? {
                    let w = u8::try_from(width).ok()?;
                    let kind = match (
                        u8::try_from(rule.backtrack.len()),
                        u8::try_from(rule.input.len()),
                        u8::try_from(rule.lookahead.len()),
                        u8::try_from(rule.lookups.len()),
                    ) {
                        (Ok(bt), Ok(inp), Ok(la), Ok(rec)) => {
                            if is_classes && w == 2 {
                                info.has_packed_classes = true;
                            }
                            UnitKind::ChainRulePacked {
                                width: w,
                                bt,
                                inp,
                                la,
                                rec,
                            }
                        }
                        _ => {
                            info.all_packed_classes = false;
                            UnitKind::ChainRule(w)
                        }
                    };
                    push(set_val.data(), set_val.offset(i)?, kind)?;
                    pushed = pushed.wrapping_add(1);
                } else {
                    info.all_packed_classes = false;
                }
            }
            if pushed != set_val.len() {
                info.all_packed_classes = false;
            }
        }
        _ => return None,
    }
    Some(info)
}

fn covers(coverage: Option<Coverage<'_>>, glyph: Option<GlyphId>) -> bool {
    match (coverage, glyph) {
        (Some(c), Some(g)) => c.get(g).is_some(),
        _ => false,
    }
}

/// Whether a value a rule asks for is there; it is when the rule asks for
/// none.
fn agrees(asked: Option<u32>, there: Option<u32>) -> bool {
    asked.is_none() || asked == there
}

/// The bytes a unit's rule is read from.
pub(crate) fn rule_bytes(table: &[u8], unit: Unit) -> Option<&[u8]> {
    table.get(unit.value as usize..)
}

/// Reads a 2- or 3-byte big-endian unsigned integer at `at`.
#[inline(always)]
fn read_uint(data: &[u8], at: usize, width: usize) -> Option<u32> {
    match width {
        2 => sofel_font::read::be::u16_at(data, at).map(u32::from),
        3 => sofel_font::read::be::u24_at(data, at),
        _ => None,
    }
}

/// The neighbour as a subtable's rules name it (16 bytes, no `Subtable`).
#[derive(Clone, Copy)]
pub(crate) struct Asks {
    /// As an input or a backtrack value.
    pub(crate) near: Option<u32>,
    /// As a lookahead value.
    pub(crate) ahead: Option<u32>,
}

impl Asks {
    pub(crate) fn ids_from_subtable(s: &Subtable<'_>, side: Side) -> (Option<u32>, Option<u32>) {
        let (Side::Prev(_, glyph) | Side::Next(_, glyph)) = side;
        let id = glyph.map(|g| g.0);
        match (s, side) {
            (Subtable::Context(SequenceContext::Classes { class_def, .. }), Side::Next(..)) => {
                (glyph.map(|g| class_def.get(g)), None)
            }
            (
                Subtable::Chain(ChainedSequenceContext::Classes {
                    backtrack_class_def,
                    ..
                }),
                Side::Prev(..),
            ) => (glyph.map(|g| backtrack_class_def.get(g)), None),
            (
                Subtable::Chain(ChainedSequenceContext::Classes {
                    input_class_def,
                    lookahead_class_def,
                    ..
                }),
                Side::Next(..),
            ) => (
                glyph.map(|g| input_class_def.get(g)),
                glyph.map(|g| lookahead_class_def.get(g)),
            ),
            _ => (id, id),
        }
    }

    /// Whether the unit may apply; `None` when that cannot be told.
    #[inline]
    fn unit(&self, unit: Unit, side: Side, table: &[u8]) -> Option<bool> {
        match (unit.kind, side) {
            (
                UnitKind::ChainRulePacked {
                    width, bt, inp, la, ..
                },
                side,
            ) => {
                let w = usize::from(width);
                let bytes = rule_bytes(table, unit)?;
                Some(match side {
                    Side::Prev(depth, _) => {
                        let d = usize::from(depth);
                        if d >= usize::from(bt) {
                            true
                        } else {
                            let off = 2usize.wrapping_add(d.wrapping_mul(w));
                            agrees(read_uint(bytes, off, w), self.near)
                        }
                    }
                    Side::Next(depth, _) => {
                        let d = usize::from(depth);
                        let in_len = usize::from(inp);
                        let bt_bytes = usize::from(bt).wrapping_mul(w);
                        if d < in_len {
                            let off = 4usize
                                .wrapping_add(bt_bytes)
                                .wrapping_add(d.wrapping_mul(w));
                            agrees(read_uint(bytes, off, w), self.near)
                        } else {
                            let past = d.wrapping_sub(in_len);
                            if past >= usize::from(la) {
                                true
                            } else {
                                let in_bytes = in_len.wrapping_mul(w);
                                let off = 6usize
                                    .wrapping_add(bt_bytes)
                                    .wrapping_add(in_bytes)
                                    .wrapping_add(past.wrapping_mul(w));
                                agrees(read_uint(bytes, off, w), self.ahead)
                            }
                        }
                    }
                })
            }
            (UnitKind::Ligature(w), Side::Next(depth, _)) => {
                let bytes = rule_bytes(table, unit)?;
                let l = Ligature::new(bytes, w.into()).ok()?;
                Some(agrees(l.components.get(depth.into()), self.near))
            }
            (UnitKind::Rule(w), Side::Next(depth, _)) => {
                let bytes = rule_bytes(table, unit)?;
                let r = Rule::new(bytes, w.into()).ok()?;
                Some(agrees(r.input.get(depth.into()), self.near))
            }
            (UnitKind::ChainRule(w), side) => {
                let bytes = rule_bytes(table, unit)?;
                let r = ChainRule::new(bytes, w.into()).ok()?;
                Some(match side {
                    Side::Prev(depth, _) => agrees(r.backtrack.get(depth.into()), self.near),
                    // The lookahead comes after the input.
                    Side::Next(depth, _) => match usize::from(depth).checked_sub(r.input.len()) {
                        Some(past) => agrees(r.lookahead.get(past), self.ahead),
                        None => agrees(r.input.get(depth.into()), self.near),
                    },
                })
            }
            _ => Some(true),
        }
    }
}

pub(crate) fn whole_covers(s: &Subtable<'_>, side: Side) -> Option<bool> {
    let (coverages, at, glyph) = match (s, side) {
        (Subtable::Context(SequenceContext::Coverages { coverages, .. }), Side::Next(depth, g)) => {
            (coverages, usize::from(depth).wrapping_add(1), g)
        }
        (
            Subtable::Chain(ChainedSequenceContext::Coverages {
                input, lookahead, ..
            }),
            Side::Next(depth, g),
        ) => {
            // The current glyph is the first of the input.
            let at = usize::from(depth).wrapping_add(1);
            match at.checked_sub(input.len()) {
                Some(past) => (lookahead, past, g),
                None => (input, at, g),
            }
        }
        (
            Subtable::Chain(ChainedSequenceContext::Coverages { backtrack, .. }),
            Side::Prev(depth, g),
        ) => (backtrack, usize::from(depth), g),
        (Subtable::Reverse(_, lookahead), Side::Next(depth, g)) => {
            (lookahead, usize::from(depth), g)
        }
        (Subtable::Reverse(backtrack, _), Side::Prev(depth, g)) => {
            (backtrack, usize::from(depth), g)
        }
        _ => return None,
    };
    if at >= coverages.len() {
        return Some(true);
    }
    Some(covers(coverages.get(at).ok()?, glyph))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use alloc::vec;
    use sofel_font::read::gsub;

    fn masks(ty: u16, data: &[u8], prev: Option<u32>, next: Option<u32>) -> (u32, u64) {
        let s = || match gsub::parse(ty, data).unwrap() {
            SubstSubtable::Context(s) => Subtable::Context(s),
            SubstSubtable::ChainContext(s) => Subtable::Chain(s),
            s => Subtable::Ligature(s),
        };
        let mut rules = Rules::default();
        let key = list_key(0, 1, 5).unwrap();
        let list = rules
            .add(key, GlyphId(5), data, [(0, 0, s())].into_iter())
            .unwrap();
        assert_eq!(rules.list(key).map(|l| l.len), Some(list.len));
        let mut mask = !0;
        for side in [
            Side::Prev(0, prev.map(GlyphId)),
            Side::Next(0, next.map(GlyphId)),
        ] {
            let m = rules.add_mask(list, side, data, |_| Some(s())).unwrap();
            assert_eq!(rules.mask(list, side), Some(m));
            mask &= m.bits;
        }
        (list.len, mask)
    }

    #[test]
    fn adr0408_i2_a_ligature_needs_its_second_component() {
        // LigatureSubstFormat1: glyph 5 with 7 makes 9, with 8 makes 10.
        let data = [
            0, 1, 0, 26, 0, 1, 0, 8, // format, coverage, one set at 8
            0, 2, 0, 6, 0, 12, // two ligatures
            0, 9, 0, 2, 0, 7, // glyph 9, two components, 7
            0, 10, 0, 2, 0, 8, // glyph 10, two components, 8
            0, 1, 0, 1, 0, 5, // coverage of 5
        ];
        let ask = |next| masks(gsub::LIGATURE, &data, None, next);
        assert_eq!(ask(Some(7)), (2, 0b01));
        assert_eq!(ask(Some(8)), (2, 0b10));
        assert_eq!(ask(Some(9)), (2, 0));
        assert_eq!(ask(None), (2, 0));
    }

    #[test]
    fn adr0408_i2_a_long_list_has_a_bit_for_each_unit() {
        // 200 ligatures of glyph 5, the second component being their number
        // modulo 150.
        const N: u16 = 200;
        // Format, coverage, one set at 8, then the set.
        let mut data = vec![1, 10 + 8 * N, 1, 8, N];
        data.extend((0..N).map(|i| 2 + 2 * N + 6 * i));
        data.extend((0..N).flat_map(|i| [9, 2, i % 150]));
        data.extend([1, 1, 5]);
        let data: Vec<u8> = data.iter().flat_map(|v| v.to_be_bytes()).collect();
        let s = || Subtable::Ligature(gsub::parse(gsub::LIGATURE, &data).unwrap());
        let mut rules = Rules::default();
        let key = list_key(0, 1, 5).unwrap();
        let list = rules
            .add(key, GlyphId(5), &data, [(0, 0, s())].into_iter())
            .unwrap();
        assert!(list.long());
        assert_eq!(list.len, 200);
        for next in [0u32, 1, 63, 64, 100, 149, 150] {
            let side = Side::Next(0, Some(GlyphId(next)));
            let made = rules.add_mask(list, side, &data, |_| Some(s())).unwrap();
            assert_eq!(rules.mask(list, side), Some(made));
            let units: Vec<u32> = (0..4u32)
                .filter(|w| made.bits & 1 << w != 0)
                .flat_map(|w| {
                    let bits = rules.word(made, w);
                    (0..64)
                        .filter(move |i| bits & 1 << i != 0)
                        .map(move |i| w * 64 + i)
                })
                .collect();
            let expected: Vec<u32> = (0..200).filter(|i| i % 150 == next).collect();
            assert_eq!(units, expected, "{next}");
        }
        assert_eq!(rules.word(Mask::ALL, 3), u64::MAX);
    }

    #[test]
    fn adr0408_i2_a_chain_needs_both_neighbours() {
        // ChainedSequenceContextFormat1: 3 before 5 before 7.
        let data = [
            0, 1, 0, 24, 0, 1, 0, 8, // format, coverage, one set at 8
            0, 1, 0, 4, // one rule at 4
            0, 1, 0, 3, 0, 1, 0, 1, 0, 7, 0, 0, // backtrack 3, no more input, lookahead 7
            0, 1, 0, 1, 0, 5, // coverage of 5
        ];
        let ask = |prev, next| masks(gsub::CHAIN_CONTEXT, &data, prev, next).1;
        assert_eq!(ask(Some(3), Some(7)), 1);
        assert_eq!(ask(Some(3), Some(5)), 0);
        assert_eq!(ask(Some(7), Some(7)), 0);
        assert_eq!(ask(None, Some(7)), 0);
        assert_eq!(ask(Some(3), None), 0);
    }

    #[test]
    fn adr0408_i2_the_second_glyph_on_a_side_counts() {
        // ChainedSequenceContextFormat1: 3 and 4 before 5 6 before 7.
        let data = [
            0, 1, 0, 28, 0, 1, 0, 8, // format, coverage, one set at 8
            0, 1, 0, 4, // one rule at 4
            0, 2, 0, 4, 0, 3, // backtrack 4, then 3
            0, 2, 0, 6, 0, 1, 0, 7, 0, 0, // input 5 6, lookahead 7
            0, 1, 0, 1, 0, 5, // coverage of 5
        ];
        let s = || match gsub::parse(gsub::CHAIN_CONTEXT, &data).unwrap() {
            SubstSubtable::ChainContext(s) => Subtable::Chain(s),
            _ => Subtable::Other,
        };
        let mut rules = Rules::default();
        let key = list_key(0, 1, 5).unwrap();
        let list = rules
            .add(key, GlyphId(5), &data, [(0, 0, s())].into_iter())
            .unwrap();
        let mut ask = |side| {
            let m = rules.add_mask(list, side, &data, |_| Some(s()));
            m.unwrap().bits
        };
        let g = |g| Some(GlyphId(g));
        assert_eq!(ask(Side::Prev(0, g(4))), 1);
        assert_eq!(ask(Side::Prev(1, g(3))), 1);
        assert_eq!(ask(Side::Prev(1, g(4))), 0);
        assert_eq!(ask(Side::Prev(1, None)), 0);
        assert_eq!(ask(Side::Next(0, g(6))), 1);
        assert_eq!(ask(Side::Next(1, g(7))), 1);
        assert_eq!(ask(Side::Next(1, g(6))), 0);
        assert_eq!(ask(Side::Next(1, None)), 0);
    }

    #[test]
    fn adr0408_i2_a_reverse_chain_asks_for_its_neighbours() {
        // ReverseChainSingleSubstFormat1: 5 to 9 between 3 and 7.
        let data = [
            0, 1, 0, 16, 0, 1, 0, 22, // format, coverage, backtrack
            0, 1, 0, 28, 0, 1, 0, 9, // lookahead, substitute
            0, 1, 0, 1, 0, 5, // coverage of 5
            0, 1, 0, 1, 0, 3, // coverage of 3
            0, 1, 0, 1, 0, 7, // coverage of 7
        ];
        let s = || match gsub::parse(gsub::REVERSE_CHAIN_SINGLE, &data).unwrap() {
            SubstSubtable::ReverseChainSingle {
                backtrack,
                lookahead,
                ..
            } => Subtable::Reverse(backtrack, lookahead),
            _ => Subtable::Other,
        };
        let mut rules = Rules::default();
        let key = list_key(0, 1, 5).unwrap();
        let list = rules
            .add(key, GlyphId(5), &data, [(0, 0, s())].into_iter())
            .unwrap();
        assert!(list.contextual());
        let mut ask = |side| {
            let m = rules.add_mask(list, side, &data, |_| Some(s()));
            m.unwrap().bits
        };
        let g = |g| Some(GlyphId(g));
        assert_eq!(ask(Side::Prev(0, g(3))), 1);
        assert_eq!(ask(Side::Prev(0, g(7))), 0);
        assert_eq!(ask(Side::Prev(1, g(7))), 1);
        assert_eq!(ask(Side::Next(0, g(7))), 1);
        assert_eq!(ask(Side::Next(0, None)), 0);
    }

    #[test]
    fn adr0408_i4_glyphs_of_one_lookup_share_a_list() {
        let mut rules = Rules::default();
        let mut add = |lookup, glyph, subtable| {
            let key = list_key(0, lookup, glyph).unwrap();
            let one = (subtable, glyph, Subtable::Other);
            rules
                .add(key, GlyphId(glyph), &[], [one].into_iter())
                .unwrap()
                .start
        };
        let first = add(1, 5, 0);
        assert_eq!(add(1, 6, 0), first);
        assert_ne!(add(1, 7, 1), first);
        assert_ne!(add(2, 5, 0), first);
    }

    #[test]
    fn adr0408_i3_i4_keys_differ_by_side_and_edge() {
        let list = List::default();
        let g = |g| Some(GlyphId(g));
        let keys = [
            mask_key(list, Side::Prev(0, g(0))),
            mask_key(list, Side::Next(0, g(0))),
            mask_key(list, Side::Prev(0, None)),
            mask_key(list, Side::Next(0, None)),
            mask_key(list, Side::Prev(1, None)),
            mask_key(list, Side::Next(1, None)),
            mask_key(list, Side::Next(1, g(0))),
        ];
        assert!(
            keys.iter()
                .enumerate()
                .all(|(i, k)| { k.is_some() && !keys.iter().take(i).any(|j| j == k) })
        );
        assert_eq!(mask_key(list, Side::Next(0, g(1 << 16))), None);
        assert_eq!(list_key(0, 0, 1 << 16), None);
        assert_eq!(list_key(0, 1 << 15, 0), None);
    }

    #[test]
    fn adr0425_i1_i2_chain_rule_packed_and_wide_fallback_match() {
        // Build a ChainedSequenceContextFormat1 with two rules for glyph 5:
        // Rule 0 (packed): bt=[3, 4], input=[5, 6], la=[7], lookups=[(0, 1)]
        // Rule 1 (wide, 256 backtrack glyphs -> falls back to UnitKind::ChainRule(2)):
        let mut r0 = Vec::new();
        for w in [2u16, 4, 3, 2, 6, 1, 7, 1, 0, 1] {
            r0.extend_from_slice(&w.to_be_bytes());
        }
        let mut r1 = Vec::new();
        r1.extend_from_slice(&256u16.to_be_bytes());
        for i in 0..256u16 {
            r1.extend_from_slice(&(100 + i).to_be_bytes());
        }
        for w in [1u16, 1, 8, 0] {
            r1.extend_from_slice(&w.to_be_bytes());
        }
        // Coverage of 5: [1, 1, 5] = 6 bytes.
        // Header (8): format=1, cov_off, count=1, set_off=8+6=14.
        // Set header (6): rule_count=2, off0=6, off1=6+r0.len().
        let cov_off = 8u16;
        let set_off = cov_off + 6;
        let off0 = 6u16;
        let off1 = off0.wrapping_add(u16::try_from(r0.len()).unwrap());
        let mut data = Vec::new();
        for w in [1u16, cov_off, 1, set_off, 1, 1, 5, 2, off0, off1] {
            data.extend_from_slice(&w.to_be_bytes());
        }
        data.extend_from_slice(&r0);
        data.extend_from_slice(&r1);

        let s = || match gsub::parse(gsub::CHAIN_CONTEXT, &data).unwrap() {
            SubstSubtable::ChainContext(s) => Subtable::Chain(s),
            _ => Subtable::Other,
        };
        let mut rules = Rules::default();
        let key = list_key(0, 1, 5).unwrap();
        let list = rules
            .add(key, GlyphId(5), &data, [(0, 0, s())].into_iter())
            .unwrap();
        assert_eq!(list.len, 2);
        assert!(matches!(
            rules.unit(list, 0).unwrap().kind,
            UnitKind::ChainRulePacked {
                width: 2,
                bt: 2,
                inp: 1,
                la: 1,
                rec: 1,
            }
        ));
        assert!(matches!(
            rules.unit(list, 1).unwrap().kind,
            UnitKind::ChainRule(2)
        ));

        let g = |v| Some(GlyphId(v));
        let mut mask_bits = |side| {
            rules
                .add_mask(list, side, &data, |_| Some(s()))
                .unwrap()
                .bits
        };
        assert_eq!(mask_bits(Side::Prev(0, g(4))), 0b01);
        assert_eq!(mask_bits(Side::Prev(0, g(100))), 0b10);
        assert_eq!(mask_bits(Side::Prev(1, g(3))), 0b01);
        assert_eq!(mask_bits(Side::Next(0, g(6))), 0b01);
        assert_eq!(mask_bits(Side::Next(0, g(8))), 0b10);
        assert_eq!(mask_bits(Side::Next(1, g(7))), 0b11);
        assert_eq!(mask_bits(Side::Next(1, g(9))), 0b10);

        // Also check add_mask_with for WholeContext callback path.
        let mut whole_rules = Rules::default();
        let wkey = list_key(0, 2, 5).unwrap();
        let wlist = whole_rules
            .add(
                wkey,
                GlyphId(5),
                &[],
                [(
                    0,
                    0,
                    Subtable::Reverse(
                        match gsub::parse(
                            gsub::REVERSE_CHAIN_SINGLE,
                            &[
                                0, 1, 0, 16, 0, 1, 0, 22, 0, 1, 0, 28, 0, 1, 0, 9, 0, 1, 0, 1, 0,
                                5, 0, 1, 0, 1, 0, 3, 0, 1, 0, 1, 0, 7,
                            ],
                        )
                        .unwrap()
                        {
                            SubstSubtable::ReverseChainSingle { backtrack, .. } => backtrack,
                            _ => unreachable!(),
                        },
                        match gsub::parse(
                            gsub::REVERSE_CHAIN_SINGLE,
                            &[
                                0, 1, 0, 16, 0, 1, 0, 22, 0, 1, 0, 28, 0, 1, 0, 9, 0, 1, 0, 1, 0,
                                5, 0, 1, 0, 1, 0, 3, 0, 1, 0, 1, 0, 7,
                            ],
                        )
                        .unwrap()
                        {
                            SubstSubtable::ReverseChainSingle { lookahead, .. } => lookahead,
                            _ => unreachable!(),
                        },
                    ),
                )]
                .into_iter(),
            )
            .unwrap();
        let m_yes = whole_rules
            .add_mask_with(
                wlist,
                Side::Prev(0, g(3)),
                &[],
                |_, _| Some((None, None)),
                |_, _| Some(true),
            )
            .unwrap();
        let m_no = whole_rules
            .add_mask_with(
                wlist,
                Side::Prev(0, g(7)),
                &[],
                |_, _| Some((None, None)),
                |_, _| Some(false),
            )
            .unwrap();
        assert_eq!(m_yes.bits, 1);
        assert_eq!(m_no.bits, 0);
    }

    #[test]
    fn adr0498_i4_word_and4_matches_fold_word() {
        let mut rules = Rules::default();
        let key = list_key(0, 1, 5).unwrap();
        let units: alloc::vec::Vec<(u32, u32, Subtable<'_>)> =
            (0u32..130).map(|i| (i, 0, Subtable::Single(i))).collect();
        let list = rules.add(key, GlyphId(5), &[], units.into_iter()).unwrap();
        assert!(list.long());
        let m_all = Mask::ALL;
        let m_even = rules
            .add_mask_with(
                list,
                Side::Prev(0, Some(GlyphId(1))),
                &[],
                |_, _| Some((None, None)),
                |pos, _| Some((pos & 2) == 0),
            )
            .unwrap();
        let m_mod3 = rules
            .add_mask_with(
                list,
                Side::Next(0, Some(GlyphId(2))),
                &[],
                |_, _| Some((None, None)),
                |pos, _| Some((pos % 6) == 0),
            )
            .unwrap();
        let m_zero = rules
            .add_mask_with(
                list,
                Side::Next(1, Some(GlyphId(3))),
                &[],
                |_, _| Some((None, None)),
                |_, _| Some(false),
            )
            .unwrap();
        for masks in [
            [m_all, m_even, m_mod3, m_all],
            [m_even, m_mod3, m_zero, m_all],
            [m_all, m_all, m_all, m_all],
        ] {
            for w in 0..4u32 {
                let expected = masks.iter().fold(u64::MAX, |b, &m| b & rules.word(m, w));
                assert_eq!(rules.word_and4(&masks, w), expected);
            }
        }
    }
}
