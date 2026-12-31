//! Reading layout structures the way HarfBuzz's `OT::` types read them:
//! a byte view whose reads past the end give zeros (HarfBuzz's Null
//! object), offsets that are null or point outside the table give the
//! empty view, and Coverage and ClassDef with HarfBuzz's search,
//! iteration and intersection rules (`hb-ot-layout-common.hh`,
//! `OT/Layout/Common/`).

use alloc::vec::Vec;

use crate::bits::BitSet;
use crate::set::INVALID;

/// A structure's bytes, from its start to the end of the table.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct D<'a>(pub &'a [u8]);

impl<'a> D<'a> {
    /// Whether the view is empty (the Null object).
    pub fn is_null(self) -> bool {
        self.0.is_empty()
    }

    /// The byte at `at`, 0 past the end.
    pub fn u8(self, at: usize) -> u8 {
        self.0.get(at).copied().unwrap_or(0)
    }

    /// A big-endian `u16`, 0 past the end.
    #[inline]
    pub fn u16(self, at: usize) -> u16 {
        match self.0.get(at..at.saturating_add(2)) {
            Some(&[a, b]) => u16::from_be_bytes([a, b]),
            // The last byte alone, or nothing.
            _ => u16::from_be_bytes([self.u8(at), 0]),
        }
    }

    /// The `n` records of `N` bytes at `at`; `None` when they do not all
    /// fit.
    #[inline]
    pub fn records<const N: usize>(self, at: usize, n: usize) -> Option<&'a [[u8; N]]> {
        let end = at.checked_add(n.checked_mul(N)?)?;
        Some(self.0.get(at..end)?.as_chunks::<N>().0)
    }

    /// A big-endian `u32`, 0 past the end.
    #[inline]
    pub fn u32(self, at: usize) -> u32 {
        if let Some(&[a, b, c, d]) = self.0.get(at..at.saturating_add(4)) {
            return u32::from_be_bytes([a, b, c, d]);
        }
        u32::from_be_bytes([
            self.u8(at),
            self.u8(at.saturating_add(1)),
            self.u8(at.saturating_add(2)),
            self.u8(at.saturating_add(3)),
        ])
    }

    /// A layout operand stored in two or three bytes.
    pub fn uint(self, at: usize, width: u8) -> u32 {
        if width == 3 {
            self.u32(at) >> 8
        } else {
            u32::from(self.u16(at))
        }
    }
    /// The view at `off` bytes in; empty past the end.
    pub fn at(self, off: usize) -> D<'a> {
        D(self.0.get(off..).unwrap_or(&[]))
    }

    /// The view an offset of `off` points to: empty for a null offset or
    /// one outside the table (HarfBuzz neuters such offsets).
    pub fn follow(self, off: u32) -> D<'a> {
        if off == 0 {
            return D(&[]);
        }
        self.at(off as usize)
    }

    /// The view the 16-bit offset at `at` points to.
    pub fn off16(self, at: usize) -> D<'a> {
        self.follow(u32::from(self.u16(at)))
    }

    /// The view the 32-bit offset at `at` points to.
    pub fn off32(self, at: usize) -> D<'a> {
        self.follow(self.u32(at))
    }

    /// `n` bytes at `at`, as far as they exist.
    pub fn slice(self, at: usize, n: usize) -> &'a [u8] {
        let end = at.saturating_add(n).min(self.0.len());
        self.0.get(at..end).unwrap_or(&[])
    }

    /// The `i`th `u16` of an array starting at `at`.
    pub fn u16_at(self, at: usize, i: usize) -> u16 {
        self.u16(at.saturating_add(i.saturating_mul(2)))
    }
}

/// MultipleSubst and AlternateSubst share a Coverage and an array of sequence offsets.
#[derive(Clone, Copy)]
pub(crate) struct SequenceSets<'a> {
    table: D<'a>,
    pub width: u8,
}

impl<'a> SequenceSets<'a> {
    pub fn new(table: D<'a>) -> Option<Self> {
        let width = match table.u16(0) {
            1 => 2,
            2 => 3,
            _ => return None,
        };
        Some(Self { table, width })
    }
    pub fn coverage(self) -> Cov<'a> {
        Cov(if self.width == 3 {
            self.table.off32(2)
        } else {
            self.table.off16(2)
        })
    }
    pub fn count(self) -> usize {
        self.table
            .uint(if self.width == 3 { 6 } else { 4 }, self.width) as usize
    }
    pub fn set(self, index: usize) -> D<'a> {
        let start: usize = if self.width == 3 { 9 } else { 6 };
        self.table.follow(self.table.uint(
            start.saturating_add(index.saturating_mul(usize::from(self.width))),
            self.width,
        ))
    }
    pub fn sequence(self, index: usize) -> Option<impl Iterator<Item = u32> + 'a> {
        let width = usize::from(self.width);
        let set = self.set(index);
        if set.is_null() {
            return None;
        }
        let count = set.uint(0, self.width) as usize;
        if count.checked_add(1)?.checked_mul(width)? > set.0.len() {
            return None;
        }
        Some(
            (0..count)
                .map(move |i| set.uint(i.saturating_add(1).saturating_mul(width), self.width)),
        )
    }
}

pub(crate) fn ligatures(set: D<'_>, width: u8) -> impl Iterator<Item = D<'_>> {
    (0..usize::from(set.u16(0)))
        .map(move |i| {
            set.follow(set.uint(
                2usize.saturating_add(i.saturating_mul(usize::from(width))),
                width,
            ))
        })
        .filter(|lig| !lig.is_null())
}

pub(crate) fn components(lig: D<'_>, width: u8) -> impl Iterator<Item = u32> {
    let n = usize::from(lig.u16(usize::from(width))).saturating_sub(1);
    (0..n).map(move |i| {
        lig.uint(
            2usize.saturating_add(i.saturating_add(1).saturating_mul(usize::from(width))),
            width,
        )
    })
}

/// SingleSubst uses a long Coverage offset and 24-bit operands in formats 3 and 4.
#[derive(Clone, Copy)]
pub(crate) struct SingleSubst<'a>(pub D<'a>);

impl<'a> SingleSubst<'a> {
    pub fn coverage(self) -> Cov<'a> {
        Cov(if self.0.u16(0) >= 3 {
            self.0.off32(2)
        } else {
            self.0.off16(2)
        })
    }

    pub fn mask(self) -> u32 {
        if self.0.u16(0) >= 3 {
            0xFF_FFFF
        } else {
            0xFFFF
        }
    }

    /// Operand zero is the delta or array length. Subsequent operands are substitutes.
    pub fn operand(self, index: usize) -> u32 {
        if self.0.u16(0) >= 3 {
            self.0.u32(6usize.saturating_add(index.saturating_mul(3))) >> 8
        } else {
            u32::from(self.0.u16_at(4, index))
        }
    }
}

/// `v` as a `u32` (indices and counts of 16-bit arrays always fit).
pub(crate) fn n32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

/// `v` truncated to 16 bits, as HarfBuzz assigns counts to 16-bit fields.
pub(crate) fn n16(v: usize) -> u16 {
    u16::try_from(v & 0xFFFF).unwrap_or(0)
}

/// The low 16 bits of `v` (a glyph id, class or index of a 16-bit field).
pub(crate) fn lo16(v: u32) -> u16 {
    (v & 0xFFFF) as u16
}

/// `hb_bit_storage`: the number of bits needed for `v`.
pub(crate) fn bit_storage(v: u64) -> u64 {
    u64::from(64u32.wrapping_sub(v.leading_zeros()))
}

/// HarfBuzz's binary search (`hb_bsearch_impl`) over `n` items, `cmp`
/// comparing the key with item `i`.
pub(crate) fn bsearch(n: usize, cmp: impl Fn(usize) -> core::cmp::Ordering) -> Option<usize> {
    // `min..=max` of HarfBuzz is `lo..hi` here; `mid` is the same.
    let mut lo = 0usize;
    let mut hi = n;
    while lo < hi {
        let mid = lo.wrapping_add(hi.wrapping_sub(1)) / 2;
        match cmp(mid) {
            core::cmp::Ordering::Less => hi = mid,
            core::cmp::Ordering::Greater => lo = mid.wrapping_add(1),
            core::cmp::Ordering::Equal => return Some(mid),
        }
    }
    None
}

/// The first two, second two and last two bytes of a range record.
#[inline]
fn range6(r: &[u8; 6]) -> (u32, u32, u32) {
    let [a, b, c, d, e, f] = *r;
    (
        u32::from(u16::from_be_bytes([a, b])),
        u32::from(u16::from_be_bytes([c, d])),
        u32::from(u16::from_be_bytes([e, f])),
    )
}

/// How range `r` compares with the glyph `g` for [`bsearch`].
#[inline]
fn range_cmp(g: u32, r: &[u8; 6]) -> core::cmp::Ordering {
    let (a, z, _) = range6(r);
    if g < a {
        core::cmp::Ordering::Less
    } else if g <= z {
        core::cmp::Ordering::Equal
    } else {
        core::cmp::Ordering::Greater
    }
}

/// A Coverage table (formats 1 through 4).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cov<'a>(pub D<'a>);

/// Zero-allocation iterator over a [`Cov`] table's glyphs in coverage order.
pub(crate) struct CovIter<'a> {
    cov: Cov<'a>,
    fmt: u16,
    n: usize,
    i: usize,
    j: u32,
    cur_end: u32,
    coverage: u32,
    done: bool,
}

impl Iterator for CovIter<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.done {
            return None;
        }
        match self.fmt {
            1 | 3 => {
                let g = self.cov.glyph1(self.i);
                self.i = self.i.saturating_add(1);
                if self.i >= self.n {
                    self.done = true;
                }
                Some(g)
            }
            2 | 4 => {
                let res = self.j;
                if self.j >= self.cur_end {
                    self.i = self.i.saturating_add(1);
                    if self.i >= self.n {
                        self.done = true;
                    } else {
                        let old = self.coverage;
                        let (a, z, v) = self.cov.range(self.i);
                        self.j = a;
                        self.cur_end = z;
                        self.coverage = v;
                        if self.coverage != old.wrapping_add(1) {
                            self.done = true;
                        }
                    }
                } else {
                    self.coverage = self.coverage.wrapping_add(1);
                    self.j = self.j.wrapping_add(1);
                }
                Some(res)
            }
            _ => {
                self.done = true;
                None
            }
        }
    }
}

impl<'a> Cov<'a> {
    fn checked(self) -> sofel_font::read::layout::Coverage<'a> {
        sofel_font::read::layout::Coverage::new(self.0.0)
            .unwrap_or_else(|_| sofel_font::read::layout::Coverage::empty())
    }

    fn format(self) -> u16 {
        self.0.u16(0)
    }

    pub fn count(self) -> usize {
        if self.format() >= 3 {
            self.checked().num_records()
        } else {
            usize::from(self.0.u16(2))
        }
    }

    fn glyph1(self, i: usize) -> u32 {
        if self.format() == 3 {
            self.checked().glyph(i).map_or(0, |g| g.0)
        } else {
            u32::from(self.0.u16_at(4, i))
        }
    }

    /// `(first, last, start coverage index)` of range `i` of format 2.
    fn range(self, i: usize) -> (u32, u32, u32) {
        if self.format() == 4 {
            return self
                .checked()
                .range(i)
                .map_or((1, 0, 0), |(a, z, v)| (a.0, z.0, v));
        }
        let at = 4usize.saturating_add(i.saturating_mul(6));
        (
            u32::from(self.0.u16(at)),
            u32::from(self.0.u16(at.saturating_add(2))),
            u32::from(self.0.u16(at.saturating_add(4))),
        )
    }

    /// The records of format 1, when they all fit.
    #[inline]
    fn records1(self) -> Option<&'a [[u8; 2]]> {
        (self.format() == 1)
            .then(|| self.0.records::<2>(4, usize::from(self.0.u16(2))))
            .flatten()
    }

    /// The records of format 2, when they all fit.
    #[inline]
    fn records2(self) -> Option<&'a [[u8; 6]]> {
        (self.format() == 2)
            .then(|| self.0.records::<6>(4, usize::from(self.0.u16(2))))
            .flatten()
    }

    /// Calls `f` with each glyph of [`Self::glyphs_iter`], at most `limit`
    /// of them.
    pub fn for_each(self, limit: usize, mut f: impl FnMut(u32)) {
        if let Some(r) = self.records1() {
            for &g in r.iter().take(limit) {
                f(u32::from(u16::from_be_bytes(g)));
            }
            return;
        }
        let Some(r) = self.records2() else {
            self.glyphs_iter().take(limit).for_each(f);
            return;
        };
        let mut left = limit;
        let mut coverage = 0u32;
        for (i, r) in r.iter().enumerate() {
            let (a, z, v) = range6(r);
            if i == 0 {
                if a > z {
                    return;
                }
            } else if v != coverage.wrapping_add(1) {
                return;
            } else {
                coverage = v;
            }
            // A later range that is reversed still gives its first glyph.
            let steps = z.saturating_sub(a);
            let n = (steps as usize).saturating_add(1).min(left);
            (a..).take(n).for_each(&mut f);
            left = left.saturating_sub(n);
            if left == 0 {
                return;
            }
            coverage = coverage.wrapping_add(steps);
        }
    }

    /// The covered glyphs of `glyphs` (those that [`Self::has`] accepts).
    pub fn covered(self, glyphs: &BitSet) -> BitSet {
        let mut out = BitSet::new();
        if glyphs.is_empty() {
            return out;
        }
        // Records in ascending order can be merged with the set; a search
        // of records in another order depends on where it looks.
        let n = self.count() as u64;
        if n <= glyphs.len().saturating_mul(4) {
            if let Some(r) = self.records1()
                && r.is_sorted()
            {
                for &g in r {
                    let g = u32::from(u16::from_be_bytes(g));
                    if glyphs.has(g) {
                        out.add(g);
                    }
                }
                return out;
            }
            if n.saturating_mul(4) <= glyphs.len()
                && let Some(r) = self.records2()
                && ranges_ascend(r)
            {
                for r in r {
                    let (a, z, _) = range6(r);
                    out.add_range_of(glyphs, a, z);
                }
                return out;
            }
        }
        for g in glyphs.iter() {
            if self.has(g) {
                out.add(g);
            }
        }
        out
    }

    /// The coverage index of `g` (`get_coverage`).
    pub fn get(self, g: u32) -> Option<u32> {
        if let Some(r) = self.records1() {
            return bsearch(r.len(), |i| {
                r.get(i).map_or(core::cmp::Ordering::Less, |&v| {
                    g.cmp(&u32::from(u16::from_be_bytes(v)))
                })
            })
            .map(n32);
        }
        if let Some(r) = self.records2() {
            let i = bsearch(r.len(), |i| {
                r.get(i)
                    .map_or(core::cmp::Ordering::Less, |r| range_cmp(g, r))
            })?;
            let (first, _, value) = range6(r.get(i)?);
            return Some(value.wrapping_add(g.wrapping_sub(first)));
        }
        match self.format() {
            1 | 3 => bsearch(self.count(), |i| g.cmp(&self.glyph1(i)))
                .map(|i| u32::try_from(i).unwrap_or(INVALID)),
            2 | 4 => {
                let (first, last, value) = bsearch(self.count(), |i| {
                    let (a, z, _) = self.range(i);
                    if g < a {
                        core::cmp::Ordering::Less
                    } else if g <= z {
                        core::cmp::Ordering::Equal
                    } else {
                        core::cmp::Ordering::Greater
                    }
                })
                .map_or((1, 0, 0), |i| self.range(i));
                (first <= last).then(|| value.wrapping_add(g.wrapping_sub(first)))
            }
            _ => None,
        }
    }

    /// Whether `g` is covered.
    pub fn has(self, g: u32) -> bool {
        self.get(g).is_some()
    }

    /// The number of covered glyphs (`get_population`).
    pub fn population(self) -> u64 {
        match self.format() {
            1 | 3 => self.count() as u64,
            2 | 4 => (0..self.count())
                .map(|i| {
                    let (a, z, _) = self.range(i);
                    if z < a {
                        0
                    } else {
                        u64::from(z.wrapping_sub(a)).wrapping_add(1)
                    }
                })
                .sum(),
            _ => u64::from(INVALID),
        }
    }

    /// Adds every covered glyph of `self` to `out`.
    pub fn add_to_bitset(self, out: &mut BitSet) {
        match self.format() {
            1 | 3 => {
                for i in 0..self.count() {
                    out.add(self.glyph1(i));
                }
            }
            2 | 4 => {
                for i in 0..self.count() {
                    let (a, z, _) = self.range(i);
                    if a <= z {
                        out.add_range(a, z);
                    }
                }
            }
            _ => {}
        }
    }

    /// The glyphs in coverage order (`Coverage::iter`, which stops at a
    /// format 2 range whose coverage index does not follow on), without allocation.
    pub fn glyphs_iter(self) -> CovIter<'a> {
        let fmt = self.format();
        let n = self.count();
        match fmt {
            1 | 3 => CovIter {
                cov: self,
                fmt,
                n,
                i: 0,
                j: 0,
                cur_end: 0,
                coverage: 0,
                done: n == 0,
            },
            2 | 4 if n > 0 => {
                let (first, last, _) = self.range(0);
                CovIter {
                    cov: self,
                    fmt,
                    n,
                    i: 0,
                    j: first,
                    cur_end: last,
                    coverage: 0,
                    done: first > last,
                }
            }
            _ => CovIter {
                cov: self,
                fmt,
                n: 0,
                i: 0,
                j: 0,
                cur_end: 0,
                coverage: 0,
                done: true,
            },
        }
    }

    /// The glyphs in coverage order (`Coverage::iter`, which stops at a
    /// format 2 range whose coverage index does not follow on).
    pub fn glyphs(self) -> Vec<u32> {
        let mut out = Vec::new();
        self.for_each(usize::MAX, |g| out.push(g));
        out
    }

    /// Whether a glyph of `glyphs` is covered (`intersects`).
    pub fn intersects(self, glyphs: &BitSet) -> bool {
        match self.format() {
            1 | 3 => {
                let n = self.count() as u64;
                if n > glyphs.len().saturating_mul(bit_storage(n)) {
                    return glyphs.iter().any(|g| self.has(g));
                }
                (0..self.count()).any(|i| glyphs.has(self.glyph1(i)))
            }
            2 | 4 => {
                let n = self.count() as u64;
                if n > glyphs.len().saturating_mul(bit_storage(n)) {
                    return glyphs.iter().any(|g| self.has(g));
                }
                (0..self.count()).any(|i| {
                    let (a, z, _) = self.range(i);
                    glyphs.intersects_range(a, z)
                })
            }
            _ => false,
        }
    }

    /// Adds the covered glyphs of `glyphs` to `out` (`intersect_set`).
    pub fn intersect_set(self, glyphs: &BitSet, out: &mut BitSet) {
        match self.format() {
            1 | 3 => (0..self.count())
                .map(|i| self.glyph1(i))
                .filter(|&g| glyphs.has(g))
                .for_each(|g| out.add(g)),
            2 | 4 => {
                let mut last = 0u32;
                for i in 0..self.count() {
                    let (a, z, _) = self.range(i);
                    if a < last {
                        break;
                    }
                    last = z;
                    out.add_range_of(glyphs, a, z);
                }
            }
            _ => {}
        }
    }
}

/// The classes of `glyphs` in the ranges `(first, last, class)`, and 0 when
/// a glyph is found outside of them before their end.
fn range_classes(
    ranges: impl Iterator<Item = (u32, u32, u32)> + Clone,
    glyphs: &BitSet,
    out: &mut BitSet,
) {
    let mut g = INVALID;
    for (a, z, _) in ranges.clone() {
        g = glyphs.next(g);
        if g == INVALID {
            break;
        }
        if g < a {
            out.add(0);
            break;
        }
        g = z;
    }
    if g != INVALID && glyphs.next(g) != INVALID {
        out.add(0);
    }
    for (a, z, v) in ranges {
        if !out.has(v) && glyphs.intersects_range(a, z) {
            out.add(v);
        }
    }
}

/// Whether the ranges are not reversed, disjoint and ascending.
fn ranges_ascend(r: &[[u8; 6]]) -> bool {
    let mut from = 0u32;
    r.iter().all(|r| {
        let (a, z, _) = range6(r);
        let ok = from <= a && a <= z;
        from = z.wrapping_add(1);
        ok
    })
}

/// A ClassDef table (formats 1 through 4).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cls<'a>(pub D<'a>);

impl<'a> Cls<'a> {
    fn checked(self) -> sofel_font::read::layout::ClassDef<'a> {
        sofel_font::read::layout::ClassDef::new(self.0.0)
            .unwrap_or_else(|_| sofel_font::read::layout::ClassDef::empty())
    }

    fn format(self) -> u16 {
        self.0.u16(0)
    }

    fn start(self) -> u32 {
        if self.format() == 3 {
            self.checked().start_glyph().0
        } else {
            u32::from(self.0.u16(2))
        }
    }

    fn count1(self) -> usize {
        if self.format() == 3 {
            self.checked().num_records()
        } else {
            usize::from(self.0.u16(4))
        }
    }

    fn value1(self, i: usize) -> u32 {
        if self.format() == 3 {
            self.checked().class_value(i).unwrap_or(0)
        } else {
            u32::from(self.0.u16_at(6, i))
        }
    }

    fn count2(self) -> usize {
        if self.format() == 4 {
            self.checked().num_records()
        } else {
            usize::from(self.0.u16(2))
        }
    }

    fn range(self, i: usize) -> (u32, u32, u32) {
        if self.format() == 4 {
            return self
                .checked()
                .range(i)
                .map_or((1, 0, 0), |(a, z, v)| (a.0, z.0, v));
        }
        let at = 4usize.saturating_add(i.saturating_mul(6));
        (
            u32::from(self.0.u16(at)),
            u32::from(self.0.u16(at.saturating_add(2))),
            u32::from(self.0.u16(at.saturating_add(4))),
        )
    }

    /// The records of format 2, when they all fit.
    #[inline]
    fn records2(self) -> Option<&'a [[u8; 6]]> {
        (self.format() == 2)
            .then(|| self.0.records::<6>(4, usize::from(self.0.u16(2))))
            .flatten()
    }

    fn find2(self, g: u32) -> Option<usize> {
        if let Some(r) = self.records2() {
            return bsearch(r.len(), |i| {
                r.get(i)
                    .map_or(core::cmp::Ordering::Less, |r| range_cmp(g, r))
            });
        }
        bsearch(self.count2(), |i| {
            let (a, z, _) = self.range(i);
            if g < a {
                core::cmp::Ordering::Less
            } else if g <= z {
                core::cmp::Ordering::Equal
            } else {
                core::cmp::Ordering::Greater
            }
        })
    }

    /// Calls `f(start, end, class)` for every non-zero class entry/range.
    pub fn for_each_non_zero(self, mut f: impl FnMut(u32, u32, u32)) {
        match self.format() {
            1 | 3 => {
                let start = self.start();
                for i in 0..self.count1() {
                    let v = self.value1(i);
                    if v != 0 {
                        let g = start.wrapping_add(n32(i));
                        f(g, g, v);
                    }
                }
            }
            2 | 4 => {
                for i in 0..self.count2() {
                    let (a, z, v) = self.range(i);
                    if v != 0 && a <= z {
                        f(a, z, v);
                    }
                }
            }
            _ => {}
        }
    }

    /// The class of `g` (`get_class`).
    pub fn get(self, g: u32) -> u32 {
        match self.format() {
            1 | 3 => {
                let i = g.wrapping_sub(self.start()) as usize;
                if i < self.count1() { self.value1(i) } else { 0 }
            }
            2 | 4 => self.find2(g).map_or(0, |i| self.range(i).2),
            _ => 0,
        }
    }

    /// The number of glyphs listed (`get_population`).
    pub fn population(self) -> u64 {
        match self.format() {
            1 | 3 => self.count1() as u64,
            2 | 4 => (0..self.count2())
                .map(|i| {
                    let (a, z, _) = self.range(i);
                    if z < a {
                        0
                    } else {
                        u64::from(z.wrapping_sub(a)).wrapping_add(1)
                    }
                })
                .sum(),
            _ => u64::from(INVALID),
        }
    }
}

impl<'a> Cls<'a> {
    /// Whether a glyph of `glyphs` has a class other than 0
    /// (`intersects`).
    pub fn intersects(self, glyphs: &BitSet) -> bool {
        match self.format() {
            1 | 3 => {
                let start = self.start();
                let end = start.wrapping_add(n32(self.count1()));
                let mut g = glyphs.next(start.wrapping_sub(1));
                while g != INVALID && g < end {
                    if self.value1(g.wrapping_sub(start) as usize) != 0 {
                        return true;
                    }
                    g = glyphs.next(g);
                }
                false
            }
            2 | 4 => {
                let n = self.count2() as u64;
                if n > glyphs.len().saturating_mul(bit_storage(n)) {
                    return glyphs.iter().any(|g| self.get(g) != 0);
                }
                (0..self.count2()).any(|i| {
                    let (a, z, v) = self.range(i);
                    glyphs.intersects_range(a, z) && v != 0
                })
            }
            _ => false,
        }
    }

    /// Whether a glyph of `glyphs` has class `klass` (`intersects_class`).
    pub fn intersects_class(self, glyphs: &BitSet, klass: u32) -> bool {
        match self.format() {
            1 | 3 => {
                let count = self.count1();
                let start = self.start();
                if klass == 0 {
                    let g = glyphs.next(INVALID);
                    if g == INVALID {
                        return false;
                    }
                    if g < start {
                        return true;
                    }
                    let g = start.wrapping_add(n32(count)).wrapping_sub(1);
                    if glyphs.next(g) != INVALID {
                        return true;
                    }
                }
                (0..count)
                    .any(|i| self.value1(i) == klass && glyphs.has(start.wrapping_add(n32(i))))
            }
            2 | 4 => {
                let n = self.count2();
                if klass == 0 {
                    if n == 0 {
                        return !glyphs.is_empty();
                    }
                    let mut g = INVALID;
                    let mut last = INVALID;
                    for i in 0..n {
                        let (a, z, _) = self.range(i);
                        if a != last.wrapping_add(1) {
                            g = glyphs.next(g);
                            if g == INVALID {
                                break;
                            }
                            if g < a {
                                return true;
                            }
                        }
                        g = z;
                        last = z;
                    }
                    if g != INVALID && glyphs.next(g) != INVALID {
                        return true;
                    }
                }
                (0..n).any(|i| {
                    let (a, z, v) = self.range(i);
                    v == klass && glyphs.intersects_range(a, z)
                })
            }
            _ => false,
        }
    }

    /// Adds the glyphs of `glyphs` that have class `klass` to `out`
    /// (`intersected_class_glyphs`).
    pub fn intersected_class_glyphs(self, glyphs: &BitSet, klass: u32, out: &mut BitSet) {
        match self.format() {
            1 | 3 => {
                let count = self.count1();
                let start = self.start();
                if klass == 0 {
                    let mut g = glyphs.next(INVALID);
                    while g != INVALID && g < start {
                        out.add(g);
                        g = glyphs.next(g);
                    }
                    let mut g = glyphs.next(start.wrapping_add(n32(count)).wrapping_sub(1));
                    while g != INVALID {
                        out.add(g);
                        g = glyphs.next(g);
                    }
                    return;
                }
                (0..count)
                    .filter(|&i| self.value1(i) == klass && glyphs.has(start.wrapping_add(n32(i))))
                    .for_each(|i| out.add(start.wrapping_add(n32(i))));
            }
            2 | 4 => {
                let n = self.count2();
                if klass == 0 {
                    let mut g = INVALID;
                    for i in 0..n {
                        let (a, z, _) = self.range(i);
                        g = glyphs.next(g);
                        if g == INVALID {
                            return;
                        }
                        while g < a {
                            out.add(g);
                            g = glyphs.next(g);
                            if g == INVALID {
                                return;
                            }
                        }
                        g = z;
                    }
                    loop {
                        g = glyphs.next(g);
                        if g == INVALID {
                            return;
                        }
                        out.add(g);
                    }
                }
                let count = n as u64;
                if count > glyphs.len().saturating_mul(bit_storage(count)) {
                    for g in glyphs.iter() {
                        if self.find2(g).is_some_and(|i| self.range(i).2 == klass) {
                            out.add(g);
                        }
                    }
                    return;
                }
                for i in 0..n {
                    let (a, z, v) = self.range(i);
                    if v != klass {
                        continue;
                    }
                    let end = z.wrapping_add(1);
                    let mut g = glyphs.next(a.wrapping_sub(1));
                    while g != INVALID && g < end {
                        out.add(g);
                        g = glyphs.next(g);
                    }
                }
            }
            _ => {}
        }
    }

    /// The classes of the glyphs of `glyphs` (`intersected_classes`).
    pub fn intersected_classes(self, glyphs: &BitSet, out: &mut BitSet) {
        if glyphs.is_empty() {
            return;
        }
        match self.format() {
            1 | 3 => {
                let count = self.count1();
                if count == 0 {
                    out.add(0);
                    return;
                }
                let start = self.start();
                let end = start.wrapping_add(n32(count)).wrapping_sub(1);
                if glyphs.min() < start || glyphs.max() > end {
                    out.add(0);
                }
                glyphs.for_each_in(start, end, |g| {
                    out.add(self.value1(g.wrapping_sub(start) as usize));
                });
            }
            2 | 4 => {
                let n = self.count2();
                if n == 0 {
                    out.add(0);
                    return;
                }
                match self.records2() {
                    Some(r) => range_classes(r.iter().map(range6), glyphs, out),
                    None => range_classes((0..n).map(|i| self.range(i)), glyphs, out),
                }
            }
            _ => {}
        }
    }

    /// `(glyph, class)` for `ClassDef::subset`: the listed glyphs with a
    /// class other than 0 that `keep` accepts, mapped by `map`; format 1
    /// in glyph order, format 2 by `glyphset` or by range as HarfBuzz
    /// chooses.
    pub fn subset_pairs(
        self,
        glyphset: &BitSet,
        num_glyphs: u32,
        map: impl Fn(u32) -> Option<u32>,
        keep: impl Fn(u32) -> bool,
    ) -> (Vec<(u32, u32)>, BitSet) {
        let mut pairs = Vec::new();
        let mut klasses = BitSet::new();
        self.subset_pairs_into(glyphset, num_glyphs, map, keep, &mut pairs, &mut klasses);
        (pairs, klasses)
    }

    /// [`Self::subset_pairs`] added to `pairs` and `klasses`.
    pub fn subset_pairs_into(
        self,
        glyphset: &BitSet,
        num_glyphs: u32,
        map: impl Fn(u32) -> Option<u32>,
        keep: impl Fn(u32) -> bool,
        pairs: &mut Vec<(u32, u32)>,
        klasses: &mut BitSet,
    ) {
        let mut last = 0u32;
        let mut push = |g: u32, k: u32| {
            if k == 0 {
                return;
            }
            let Some(n) = map(g) else { return };
            if !keep(g) {
                return;
            }
            pairs.push((n, k));
            if k != last {
                klasses.add(k);
                last = k;
            }
        };
        match self.format() {
            1 | 3 => {
                // `map` accepts only glyphs of `glyphset`.
                let start = self.start();
                let end = start.saturating_add(n32(self.count1()));
                let values = (self.format() == 1)
                    .then(|| self.0.records::<2>(6, self.count1()))
                    .flatten();
                if let Some(last) = end.checked_sub(1) {
                    glyphset.for_each_in(start, last, |g| {
                        let i = g.wrapping_sub(start) as usize;
                        let v = match values {
                            Some(r) => r.get(i).map_or(0, |&v| u32::from(u16::from_be_bytes(v))),
                            None => self.value1(i),
                        };
                        push(g, v);
                    });
                }
            }
            2 if let Some(r) = self.records2()
                && ranges_ascend(r) =>
            {
                // Ascending ranges give the same pairs by glyph and by
                // range.
                let end = num_glyphs.saturating_sub(1);
                // No glyph is kept from an empty range to `next`.
                let mut next = 0;
                for r in r {
                    let (a, z, v) = range6(r);
                    if a >= num_glyphs || next == INVALID {
                        break;
                    }
                    if z < next || v == 0 {
                        continue;
                    }
                    let mut found = false;
                    glyphset.for_each_in(a, z.min(end), |g| {
                        found = true;
                        push(g, v);
                    });
                    if !found {
                        next = glyphset.next(z.min(end));
                    }
                }
            }
            2 | 4 => {
                let n = self.count2() as u64;
                if glyphset.len().saturating_mul(bit_storage(n)) < self.population() {
                    glyphset.iter().for_each(|g| push(g, self.get(g)));
                } else {
                    for i in 0..self.count2() {
                        let (a, z, v) = self.range(i);
                        if v == 0 {
                            continue;
                        }
                        let end = z.saturating_add(1).min(num_glyphs);
                        (a..end).for_each(|g| push(g, v));
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adr0441_i2_cov_covered_small_and_large_glyphsets() {
        // Format 1 sorted: [1, 5, 10, 64, 65, 200]
        let mut cov1 = alloc::vec![0u8, 1, 0, 6];
        for g in [1u16, 5, 10, 64, 65, 200] {
            cov1.extend_from_slice(&g.to_be_bytes());
        }
        // Format 2 ascending: [2..=4], [63..=66], [120..=130], [500..=510]
        let mut cov2 = alloc::vec![0u8, 2, 0, 4];
        let mut cov_idx = 0u16;
        for (a, z) in [(2u16, 4u16), (63, 66), (120, 130), (500, 510)] {
            cov2.extend_from_slice(&a.to_be_bytes());
            cov2.extend_from_slice(&z.to_be_bytes());
            cov2.extend_from_slice(&cov_idx.to_be_bytes());
            cov_idx = cov_idx.saturating_add(z - a + 1);
        }
        // Format 2 non-ascending: [10..=12], [2..=3]
        let cov2_unsorted = [0u8, 2, 0, 2, 0, 10, 0, 12, 0, 0, 0, 2, 0, 3, 0, 3];
        for data in [cov1.as_slice(), cov2.as_slice(), cov2_unsorted.as_slice()] {
            let cov = Cov(D(data));
            let empty = BitSet::new();
            assert_eq!(cov.covered(&empty), BitSet::new());

            let small = BitSet::from_values([0, 2, 5, 64, 125, 505, 900]);
            let large = BitSet::from_values((0..600).step_by(2));
            for gs in [&small, &large] {
                let mut reference = BitSet::new();
                for g in gs.iter() {
                    if cov.has(g) {
                        reference.add(g);
                    }
                }
                assert_eq!(cov.covered(gs), reference);
            }
        }
    }
}
