//! Bounded prototype indexes for the three inputs of PairPos class lookup.

use alloc::{boxed::Box, vec};
use sofel_font::read::{
    GlyphId,
    gpos::PosSubtable,
    layout::{ClassDef, Coverage},
};

pub(super) const PROBE_COVERAGE: bool = true;
pub(super) const PROBE_CLASSES: bool = true;
pub(crate) const PROBE_SELECTED_ONLY: bool = false;
const PROBE_FLAT_CLASSES: bool = true;
pub(super) const PLAN_BUDGET: usize = 64 * 1024;
const MAX_SPAN: usize = 4096;

#[derive(Clone, Debug)]
struct CoverageBits {
    start: u32,
    words: Box<[u64]>,
}

impl CoverageBits {
    fn new(coverage: &Coverage<'_>, budget: &mut usize) -> Option<Self> {
        let ranges = || {
            (0..coverage.num_records()).map(|i| match coverage.format() {
                1 => coverage.glyph(i).map(|g| (g.0, g.0, 0)),
                2 => coverage.range(i).map(|(a, b, _)| (a.0, b.0, 0)),
                _ => None,
            })
        };
        let (start, len) = span(ranges())?;
        let words = len.div_ceil(64);
        let bytes = words * size_of::<u64>();
        let left = budget.checked_sub(bytes)?;
        let mut indexed = vec![0u64; words];
        for range in ranges() {
            let (first, last, _) = range?;
            for id in first..=last {
                let index = (id - start) as usize;
                indexed[index / 64] |= 1 << (index % 64);
            }
        }
        *budget = left;
        Some(Self {
            start,
            words: indexed.into_boxed_slice(),
        })
    }

    #[inline]
    fn has(&self, glyph: GlyphId) -> bool {
        let index = glyph.0.wrapping_sub(self.start) as usize;
        self.words
            .get(index / 64)
            .is_some_and(|word| word & (1 << (index % 64)) != 0)
    }
}

#[derive(Clone, Debug)]
struct ClassValues {
    start: u32,
    values: Box<[u16]>,
}

impl ClassValues {
    fn new(classes: &ClassDef<'_>, budget: &mut usize) -> Option<Self> {
        let start_glyph = classes.start_glyph().0;
        let ranges = || {
            (0..classes.num_records()).map(|i| match classes.format() {
                1 => {
                    let g = start_glyph.checked_add(u32::try_from(i).ok()?)?;
                    classes.class_value(i).map(|v| (g, g, v))
                }
                2 => classes.range(i).map(|(a, b, v)| (a.0, b.0, v)),
                _ => None,
            })
        };
        let (start, len) = span(ranges())?;
        let bytes = len * size_of::<u16>();
        let left = budget.checked_sub(bytes)?;
        let mut indexed = vec![0u16; len];
        for range in ranges() {
            let (first, last, class) = range?;
            indexed[(first - start) as usize..=(last - start) as usize]
                .fill(u16::try_from(class).ok()?);
        }
        *budget = left;
        Some(Self {
            start,
            values: indexed.into_boxed_slice(),
        })
    }

    #[inline]
    fn get(&self, glyph: GlyphId) -> u32 {
        self.values
            .get(glyph.0.wrapping_sub(self.start) as usize)
            .copied()
            .map_or(0, u32::from)
    }
}

fn span(ranges: impl Iterator<Item = Option<(u32, u32, u32)>>) -> Option<(u32, usize)> {
    let mut first = None;
    let mut end = None;
    for range in ranges {
        let (lo, hi, _) = range?;
        if hi < lo || end.is_some_and(|old| old >= lo) {
            return None;
        }
        let start = *first.get_or_insert(lo);
        if usize::try_from(hi - start).ok()? >= MAX_SPAN {
            return None;
        }
        end = Some(hi);
    }
    let start = first?;
    Some((start, usize::try_from(end? - start).ok()? + 1))
}

#[derive(Clone, Debug)]
pub(crate) struct PairIndex {
    coverage: Option<CoverageBits>,
    first: Option<ClassValues>,
    second: Option<ClassValues>,
}

impl PairIndex {
    pub(super) fn new(s: &PosSubtable<'_>, budget: &mut usize) -> Option<Box<Self>> {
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
        let coverage = PROBE_COVERAGE
            .then(|| CoverageBits::new(coverage, &mut remaining))
            .flatten();
        let first = (PROBE_CLASSES && (PROBE_FLAT_CLASSES || class_def1.format() == 2))
            .then(|| ClassValues::new(class_def1, &mut remaining))
            .flatten();
        let second = (PROBE_CLASSES && (PROBE_FLAT_CLASSES || class_def2.format() == 2))
            .then(|| ClassValues::new(class_def2, &mut remaining))
            .flatten();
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn membership_agrees_for_every_glyph() {
        let format1 = [0, 1, 0, 4, 0, 1, 0, 64, 0, 65, 1, 21];
        let format2 = [0, 2, 0, 2, 0, 1, 0, 4, 0, 0, 0, 60, 0, 70, 0, 4];
        for data in [&format1[..], &format2] {
            let coverage = Coverage::new(data).unwrap();
            let dense = CoverageBits::new(&coverage, &mut 1024).unwrap();
            for id in 0..=65537 {
                let glyph = GlyphId(id);
                assert_eq!(dense.has(glyph), coverage.get(glyph).is_some());
            }
        }
    }

    #[test]
    fn classes_agree_for_every_glyph() {
        let format1 = [0, 1, 0, 249, 0, 3, 0, 1, 0, 0, 255, 255];
        let format2 = [0, 2, 0, 2, 0, 5, 0, 20, 0, 1, 0, 38, 0, 40, 255, 255];
        for data in [&format1[..], &format2] {
            let classes = ClassDef::new(data).unwrap();
            let indexed = ClassValues::new(&classes, &mut 1024).unwrap();
            for id in 0..=65537 {
                let glyph = GlyphId(id);
                assert_eq!(indexed.get(glyph), classes.get(glyph));
            }
        }
    }

    #[test]
    fn malformed_sparse_or_overbudget_tables_stay_direct() {
        let overlapping = [0, 2, 0, 2, 0, 1, 0, 4, 0, 0, 0, 4, 0, 5, 0, 4];
        let sparse = [0, 1, 0, 2, 0, 0, 16, 0];
        let small = [0, 1, 0, 1, 0, 12];
        let mut budget = 8;
        assert!(CoverageBits::new(&Coverage::new(&overlapping).unwrap(), &mut budget).is_none());
        assert!(CoverageBits::new(&Coverage::new(&sparse).unwrap(), &mut budget).is_none());
        assert!(CoverageBits::new(&Coverage::new(&small).unwrap(), &mut budget).is_some());
        assert_eq!(budget, 0);
        assert!(CoverageBits::new(&Coverage::new(&small).unwrap(), &mut budget).is_none());
        assert!(ClassValues::new(&ClassDef::new(&overlapping).unwrap(), &mut 1024).is_none());
    }
}
