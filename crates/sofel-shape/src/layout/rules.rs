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
    /// A ligature; the value is its offset in the table. So for the others,
    /// and the number is the width of a value.
    Ligature(u8),
    Rule(u8),
    ChainRule(u8),
}

/// One thing to try.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Unit {
    /// The position among the lookup's subtables.
    pub(crate) subtable: u32,
    pub(crate) value: u32,
    pub(crate) kind: UnitKind,
}

/// The units of a lookup and a glyph.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct List {
    pub(crate) start: u32,
    pub(crate) len: u32,
    /// Whether some unit asks for a neighbour.
    pub(crate) contextual: bool,
    /// Whether it has more units than a word has bits.
    pub(crate) long: bool,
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
        if !list.long {
            return Some(Mask { bits: value, at: 0 });
        }
        let at = u32::try_from(value).ok()?;
        Some(Mask {
            bits: *self.wide.get(at as usize)?,
            at: at.wrapping_add(1),
        })
    }

    /// The bits of units `64 * word..` of a long list.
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
            return None;
        }
        for (subtable, index, s) in subtables.clone() {
            let before = self.units.len();
            if push_rules(&mut self.units, table, glyph, subtable, index, &s).is_none() {
                self.units.truncate(before);
                self.units.push(whole(subtable, &s));
            }
        }
        if self.units.len().wrapping_sub(start) > MAX_LIST {
            self.units.truncate(start);
            self.units
                .extend(subtables.map(|(subtable, _, s)| whole(subtable, &s)));
        }
        if self.units.len() > MAX_UNITS {
            self.units.truncate(start);
            return None;
        }
        let contextual = self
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
        let list = List {
            start,
            len: u32::try_from(len).ok()?,
            contextual,
            long: len > 64,
        };
        self.lists.put(key, list, MAX_LISTS);
        Some(list)
    }

    /// The bits of the units of `list` that a neighbour does not rule out.
    pub(crate) fn add_mask<'a>(
        &mut self,
        list: List,
        side: Side,
        table: &'a [u8],
        subtable: impl Fn(u32) -> Option<Subtable<'a>>,
    ) -> Option<Mask> {
        let key = mask_key(list, side)?;
        // The words of a long list, and which of them have bits.
        let first = self.wide.len();
        if list.long && first > MAX_WIDE - MAX_LIST / 64 - 1 {
            self.refused = self.refused.saturating_add(1);
            return None;
        }
        if list.long {
            self.wide.push(0);
        }
        let mut words = 0u64;
        let mut mask = 0u64;
        let mut open: Option<(u32, Option<Asks<'a>>)> = None;
        for i in 0..list.len {
            let unit = self.unit(list, i)?;
            if i != 0 && i & 63 == 0 && mask != 0 {
                words |= 1u64 << (i.wrapping_sub(1) >> 6 & 63);
                self.wide.push(mask);
                mask = 0;
            }
            let asks = match open {
                Some((at, asks)) if at == unit.subtable => asks,
                _ => {
                    let asks = subtable(unit.subtable).map(|s| Asks::new(s, side));
                    open = Some((unit.subtable, asks));
                    asks
                }
            };
            let may = asks
                .and_then(|asks| asks.unit(unit, side, table))
                .unwrap_or(true);
            if may {
                mask |= 1u64 << (i & 63);
            }
        }
        if !list.long {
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

fn whole(subtable: u32, s: &Subtable<'_>) -> Unit {
    let (kind, value) = match s {
        Subtable::Single(glyph) => (UnitKind::Single, *glyph),
        Subtable::Other => (UnitKind::Whole, 0),
        _ => (UnitKind::WholeContext, 0),
    };
    Unit {
        subtable,
        value,
        kind,
    }
}

fn offset_in(table: &[u8], part: &[u8]) -> Option<usize> {
    let at = part.as_ptr().addr().checked_sub(table.as_ptr().addr())?;
    (at.checked_add(part.len())? <= table.len()).then_some(at)
}

/// Adds the rules of a subtable; `None` when they cannot be listed.
fn push_rules(
    units: &mut Vec<Unit>,
    table: &[u8],
    glyph: GlyphId,
    subtable: u32,
    index: u32,
    s: &Subtable<'_>,
) -> Option<()> {
    let mut push = |set: &[u8], offset: u32, kind: UnitKind| -> Option<()> {
        let at = offset_in(table, set)?.checked_add(offset as usize)?;
        units.push(Unit {
            subtable,
            value: u32::try_from(at).ok()?,
            kind,
        });
        Some(())
    };
    match s {
        Subtable::Ligature(SubstSubtable::Ligature { ligature_sets, .. }) => {
            if index as usize >= ligature_sets.len() {
                return Some(());
            }
            let Some(set) = ligature_sets.get(index as usize).ok()? else {
                return Some(());
            };
            for i in 0..set.len().min(MAX_LIST) {
                if set.get(i).ok()?.is_some() {
                    let kind = UnitKind::Ligature(u8::try_from(set.width()).ok()?);
                    push(set.data(), set.offset(i)?, kind)?;
                }
            }
        }
        Subtable::Context(s) => {
            let (sets, set, width) = match s {
                SequenceContext::Glyphs { rule_sets, .. } => {
                    (rule_sets, index, rule_sets.value_width())
                }
                SequenceContext::Classes {
                    class_def,
                    rule_sets,
                    ..
                } => (rule_sets, class_def.get(glyph), rule_sets.value_width()),
                SequenceContext::Coverages { .. } => return None,
            };
            if set as usize >= sets.len() {
                return Some(());
            }
            let Some(set) = sets.get(set as usize).ok()? else {
                return Some(());
            };
            for i in 0..set.len().min(MAX_LIST) {
                if set.get(i).ok()?.is_some() {
                    let kind = UnitKind::Rule(u8::try_from(width).ok()?);
                    push(set.data(), set.offset(i)?, kind)?;
                }
            }
        }
        Subtable::Chain(s) => {
            let (sets, set, width) = match s {
                ChainedSequenceContext::Glyphs { rule_sets, .. } => {
                    (rule_sets, index, rule_sets.value_width())
                }
                ChainedSequenceContext::Classes {
                    input_class_def,
                    rule_sets,
                    ..
                } => (
                    rule_sets,
                    input_class_def.get(glyph),
                    rule_sets.value_width(),
                ),
                ChainedSequenceContext::Coverages { .. } => return None,
            };
            if set as usize >= sets.len() {
                return Some(());
            }
            let Some(set) = sets.get(set as usize).ok()? else {
                return Some(());
            };
            for i in 0..set.len().min(MAX_LIST) {
                if set.get(i).ok()?.is_some() {
                    let kind = UnitKind::ChainRule(u8::try_from(width).ok()?);
                    push(set.data(), set.offset(i)?, kind)?;
                }
            }
        }
        _ => return None,
    }
    Some(())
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

/// A subtable and the neighbour as its rules name it.
#[derive(Clone, Copy)]
struct Asks<'a> {
    s: Subtable<'a>,
    /// As an input or a backtrack value.
    near: Option<u32>,
    /// As a lookahead value.
    ahead: Option<u32>,
}

impl<'a> Asks<'a> {
    fn new(s: Subtable<'a>, side: Side) -> Asks<'a> {
        let (Side::Prev(_, glyph) | Side::Next(_, glyph)) = side;
        let id = glyph.map(|g| g.0);
        let (near, ahead) = match (&s, side) {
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
        };
        Asks { s, near, ahead }
    }

    /// Whether the unit may apply; `None` when that cannot be told.
    fn unit(&self, unit: Unit, side: Side, table: &[u8]) -> Option<bool> {
        let bytes = rule_bytes(table, unit);
        match (unit.kind, side) {
            (UnitKind::Ligature(w), Side::Next(depth, _)) => {
                let l = Ligature::new(bytes?, w.into()).ok()?;
                Some(agrees(l.components.get(depth.into()), self.near))
            }
            (UnitKind::Rule(w), Side::Next(depth, _)) => {
                let r = Rule::new(bytes?, w.into()).ok()?;
                Some(agrees(r.input.get(depth.into()), self.near))
            }
            (UnitKind::ChainRule(w), side) => {
                let r = ChainRule::new(bytes?, w.into()).ok()?;
                Some(match side {
                    Side::Prev(depth, _) => agrees(r.backtrack.get(depth.into()), self.near),
                    // The lookahead comes after the input.
                    Side::Next(depth, _) => match usize::from(depth).checked_sub(r.input.len()) {
                        Some(past) => agrees(r.lookahead.get(past), self.ahead),
                        None => agrees(r.input.get(depth.into()), self.near),
                    },
                })
            }
            (UnitKind::WholeContext, side) => self.whole(side),
            _ => Some(true),
        }
    }

    fn whole(&self, side: Side) -> Option<bool> {
        let (coverages, at, glyph) = match (&self.s, side) {
            (
                Subtable::Context(SequenceContext::Coverages { coverages, .. }),
                Side::Next(depth, g),
            ) => (coverages, usize::from(depth).wrapping_add(1), g),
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
        assert!(list.long);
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
        assert!(list.contextual);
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
}
