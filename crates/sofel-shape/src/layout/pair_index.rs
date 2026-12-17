//! Bounded indexes for GPOS PairPos format 2.

use alloc::{boxed::Box, vec};
use sofel_font::read::{
    GlyphId, be,
    gpos::{self, PosSubtable},
    layout::{ClassDef, Coverage, Lookup},
};

pub(super) const PLAN_BUDGET: usize = 64 * 1024;
const MAX_SPAN: usize = 4096;
/// The widest GDEF GlyphClassDef that a plan expands (root ADR 0211).
pub(super) const GDEF_MAX_SPAN: usize = 16_384;
/// The bytes of a GDEF glyph class index: 16,384 `u16` values, 32 KiB.
pub(super) const GDEF_BUDGET: usize = GDEF_MAX_SPAN * size_of::<u16>();

/// GPOS subtable state. Only PairPos format 2 is eligible for preparation.
#[derive(Clone, Debug)]
pub(crate) enum Index {
    Direct,
    Eligible,
    Prepared(Box<PairIndex>),
}

impl Index {
    pub(super) fn read<'a>(lookup: &Lookup<'a>, i: usize) -> Option<(PosSubtable<'a>, Self)> {
        let table = gpos::subtable(lookup, i).ok()?;
        let index = if matches!(table, PosSubtable::PairClasses { .. })
            && pair_format(lookup, i) == Some(2)
        {
            Self::Eligible
        } else {
            Self::Direct
        };
        Some((table, index))
    }

    pub(super) fn prepare(&mut self, table: &PosSubtable<'_>, budget: &mut usize) {
        if matches!(self, Self::Eligible) {
            *self = PairIndex::new(table, budget).map_or(Self::Direct, Self::Prepared);
        }
    }

    #[inline]
    pub(super) fn as_deref(&self) -> Option<&PairIndex> {
        match self {
            Self::Prepared(index) => Some(index.as_ref()),
            _ => None,
        }
    }
}

// The parsed PairClasses variant represents both formats 2 and 4.
fn pair_format(lookup: &Lookup<'_>, i: usize) -> Option<u16> {
    let mut data = lookup.subtable_data(i)?;
    if lookup.lookup_type() == gpos::EXTENSION {
        let offset = usize::try_from(be::u32_at(data, 4)?).ok()?;
        data = data.get(offset..)?;
    }
    be::u16_at(data, 0)
}

#[derive(Clone, Debug)]
pub(super) struct CoverageBits {
    start: u32,
    words: Box<[u64]>,
}

impl CoverageBits {
    pub(super) fn new(coverage: &Coverage<'_>, budget: &mut usize) -> Option<Self> {
        Self::build(coverage, budget, false)
    }

    pub(super) fn new_all(coverage: &Coverage<'_>, budget: &mut usize) -> Option<Self> {
        Self::build(coverage, budget, true)
    }

    fn build(coverage: &Coverage<'_>, budget: &mut usize, allow_wide: bool) -> Option<Self> {
        let ranges = || {
            (0..coverage.num_records()).map(|i| match coverage.format() {
                1 => coverage.glyph(i).map(|g| (g.0, g.0, 0)),
                2 => coverage.range(i).map(|(a, b, _)| (a.0, b.0, 0)),
                3 if allow_wide => coverage.glyph(i).map(|g| (g.0, g.0, 0)),
                4 if allow_wide => coverage.range(i).map(|(a, b, _)| (a.0, b.0, 0)),
                _ => None,
            })
        };
        let (start, len) = span(ranges(), MAX_SPAN)?;
        let words = len.div_ceil(64);
        let bytes = words.checked_mul(size_of::<u64>())?;
        let left = budget.checked_sub(bytes)?;
        let mut indexed = vec![0u64; words];
        for range in ranges() {
            let (first, last, _) = range?;
            for id in first..=last {
                let index = usize::try_from(id.checked_sub(start)?).ok()?;
                *indexed.get_mut(index / 64)? |= 1 << (index % 64);
            }
        }
        *budget = left;
        Some(Self {
            start,
            words: indexed.into_boxed_slice(),
        })
    }

    #[inline]
    pub(super) fn has(&self, glyph: GlyphId) -> bool {
        let Some(diff) = glyph.0.checked_sub(self.start) else {
            return false;
        };
        let Ok(index) = usize::try_from(diff) else {
            return false;
        };
        self.words
            .get(index / 64)
            .is_some_and(|word| word & (1 << (index % 64)) != 0)
    }
}

#[derive(Clone, Debug)]
pub(super) struct ClassValues {
    start: u32,
    values: Box<[u16]>,
}

impl ClassValues {
    pub(super) fn new(classes: &ClassDef<'_>, budget: &mut usize) -> Option<Self> {
        Self::with_span(classes, budget, MAX_SPAN)
    }

    /// The index of a format 2 ClassDef whose ranges are ascending, do not
    /// overlap, and span fewer than `max_span` glyph ids; allocated only
    /// after the ranges pass and when `budget` holds it.
    pub(super) fn with_span(
        classes: &ClassDef<'_>,
        budget: &mut usize,
        max_span: usize,
    ) -> Option<Self> {
        if classes.format() != 2 {
            return None;
        }
        let ranges = || {
            (0..classes.num_records())
                .map(|i| classes.range(i).map(|(a, b, class)| (a.0, b.0, class)))
        };
        let (start, len) = span(ranges(), max_span)?;
        let bytes = len.checked_mul(size_of::<u16>())?;
        let left = budget.checked_sub(bytes)?;
        let mut indexed = vec![0u16; len];
        for range in ranges() {
            let (first, last, class) = range?;
            let first = usize::try_from(first.checked_sub(start)?).ok()?;
            let last = usize::try_from(last.checked_sub(start)?).ok()?;
            indexed
                .get_mut(first..=last)?
                .fill(u16::try_from(class).ok()?);
        }
        *budget = left;
        Some(Self {
            start,
            values: indexed.into_boxed_slice(),
        })
    }

    /// The number of glyph ids in the index.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.values.len()
    }

    #[inline]
    pub(super) fn get(&self, glyph: GlyphId) -> u32 {
        self.values
            .get(glyph.0.wrapping_sub(self.start) as usize)
            .copied()
            .map_or(0, u32::from)
    }
}

fn span(
    ranges: impl Iterator<Item = Option<(u32, u32, u32)>>,
    max_span: usize,
) -> Option<(u32, usize)> {
    let mut first = None;
    let mut end = None;
    for range in ranges {
        let (lo, hi, _) = range?;
        if hi < lo || end.is_some_and(|old| old >= lo) {
            return None;
        }
        let start = *first.get_or_insert(lo);
        if usize::try_from(hi.checked_sub(start)?).ok()? >= max_span {
            return None;
        }
        end = Some(hi);
    }
    let start = first?;
    let len = usize::try_from(end?.checked_sub(start)?)
        .ok()?
        .checked_add(1)?;
    Some((start, len))
}

#[derive(Clone, Debug)]
pub(crate) struct PairIndex {
    coverage: Option<CoverageBits>,
    first: Option<ClassValues>,
    second: Option<ClassValues>,
}

impl PairIndex {
    fn new(s: &PosSubtable<'_>, budget: &mut usize) -> Option<Box<Self>> {
        let PosSubtable::PairClasses {
            coverage,
            class_def1,
            class_def2,
            ..
        } = s
        else {
            return None;
        };
        let mut remaining = budget.checked_sub(size_of::<Self>())?;
        let coverage = CoverageBits::new(coverage, &mut remaining);
        let first = ClassValues::new(class_def1, &mut remaining);
        let second = ClassValues::new(class_def2, &mut remaining);
        if coverage.is_none() && first.is_none() && second.is_none() {
            return None;
        }
        *budget = remaining;
        Some(Box::new(Self {
            coverage,
            first,
            second,
        }))
    }

    #[inline]
    pub(super) fn covers(&self, coverage: &Coverage<'_>, glyph: GlyphId) -> bool {
        self.coverage
            .as_ref()
            .map_or_else(|| coverage.get(glyph).is_some(), |i| i.has(glyph))
    }

    #[inline]
    pub(super) fn classes(
        &self,
        first: &ClassDef<'_>,
        second: &ClassDef<'_>,
        glyph1: GlyphId,
        glyph2: GlyphId,
    ) -> (u32, u32) {
        (
            self.first
                .as_ref()
                .map_or_else(|| first.get(glyph1), |i| i.get(glyph1)),
            self.second
                .as_ref()
                .map_or_else(|| second.get(glyph2), |i| i.get(glyph2)),
        )
    }
}
