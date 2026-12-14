//! Views of the VARC variable-composite table (sofel ADR 0067).

use crate::be;
use crate::cff::Version;
use crate::cff::hb::{HbIndex, Sanitizer};
use crate::layout::Coverage;
use crate::{Diagnostic, GlyphId, Kind, ReadError, Tag};

/// The VARC table tag.
pub const TAG: Tag = Tag::new(b"VARC");

/// Validates a VARC table, including its referenced stores and components.
///
/// A table that [`Varc::new`] rejects is reported as `truncated`,
/// `unknown_version` or `invalid_varc`, and nothing else. A table it
/// opens is checked further (root ADR 0221): a Coverage that covers more
/// glyphs than there are glyph records, Coverage entries not above the
/// one before them (root ADR 0231), INDEX offsets that do not start
/// at 1 or go down, a MultiItemVariationStore whose regions, axes or data
/// sets do not fit or whose data sets have another format than 1, and
/// region indices not below the number of regions (all Warning); and the
/// variation indices of the components of the glyphs drawing reads
/// whose deltas drawing cannot read ([`Kind::VarcDeltaUnreadable`],
/// Error).
pub fn validate(data: &[u8], report: &mut dyn FnMut(Diagnostic)) {
    let (offset, kind) = match Varc::new(data) {
        Ok(varc) => return Checker::new(data, report).check(&varc),
        Err(ReadError::UnknownVersion(found)) => (0, Kind::UnknownVersion { found }),
        Err(ReadError::Truncated { needed, available }) => (
            0,
            Kind::Truncated {
                needed: u32::try_from(needed).unwrap_or(u32::MAX),
                available: u32::try_from(available).unwrap_or(u32::MAX),
            },
        ),
        Err(_) => (0, Kind::InvalidVarc),
    };
    report(Diagnostic::new(TAG, offset, kind));
}

/// The checks of root ADR 0221 over a table that [`Varc::new`] opened.
/// Positions are from the start of the table. The checks do not
/// allocate, and they stop, without a report, when a budget of 64 steps
/// per byte of the table (at least 16384) runs out.
struct Checker<'a, 'r> {
    data: &'a [u8],
    report: &'r mut dyn FnMut(Diagnostic),
    budget: usize,
}

/// The position of an INDEX that fits in the table, as HarfBuzz's
/// `CFFIndex::sanitize` checks it, with its count and offset size.
#[derive(Clone, Copy)]
struct IndexAt {
    at: usize,
    count: u32,
    off_size: usize,
}

impl<'a, 'r> Checker<'a, 'r> {
    fn new(data: &'a [u8], report: &'r mut dyn FnMut(Diagnostic)) -> Self {
        let budget = data.len().saturating_mul(64).clamp(16384, 0x3FFF_FFFF);
        Self {
            data,
            report,
            budget,
        }
    }

    fn spend(&mut self, n: usize) -> bool {
        match self.budget.checked_sub(n.max(1)) {
            Some(b) => {
                self.budget = b;
                true
            }
            None => {
                self.budget = 0;
                false
            }
        }
    }

    fn emit(&mut self, at: usize, kind: Kind) {
        if self.spend(1) {
            (self.report)(Diagnostic::new(TAG, to_u32(at), kind));
        }
    }

    fn out_of_bounds(&mut self, field: usize, offset: usize, length: usize) {
        let kind = Kind::VarcStoreOutOfBounds {
            offset: to_u32(offset),
            length: to_u32(length),
            available: to_u32(self.data.len()),
        };
        self.emit(field, kind);
    }

    fn u16(&self, at: usize) -> Option<usize> {
        be::u16_at(self.data, at).map(usize::from)
    }

    fn u32(&self, at: usize) -> Option<usize> {
        be::u32_at(self.data, at).map(be::to_usize)
    }

    fn check(&mut self, varc: &Varc<'a>) {
        let covered = self.covered_glyphs(&varc.coverage);
        let records = varc.record_count();
        if covered > records {
            let at = self.u32(4).unwrap_or(0);
            let kind = Kind::VarcCoverageExceedsRecords {
                coverage: covered,
                count: records,
            };
            self.emit(at, kind);
        }
        self.coverage_order(&varc.coverage);
        for field in [20, 16] {
            if let Some(at) = self.u32(field).filter(|&at| at != 0)
                && let Some(index) = self.index_at(at)
            {
                self.index_order(index);
            }
        }
        let Some(store) = varc.store_offset else {
            return;
        };
        self.store(store);
        self.drawn_deltas(varc, store, covered.min(records));
    }

    /// Root ADR 0231: one `varc_coverage_not_sorted` at each glyph of a
    /// format 1 Coverage, or each startGlyphID of a format 2 one, that is
    /// not above the one before it.
    fn coverage_order(&mut self, coverage: &Coverage<'_>) {
        let size = match coverage.format() {
            1 => 2,
            2 => 6,
            _ => return,
        };
        let n = coverage.num_records();
        if !self.spend(n) {
            return;
        }
        let Some(base) = self.u32(4) else {
            return;
        };
        let glyphs = (0..n).map_while(|i| first_glyph(coverage, i));
        let previous = (0..n).map_while(|i| first_glyph(coverage, i));
        for (i, (g, p)) in glyphs.skip(1).zip(previous).enumerate() {
            if g <= p {
                let index = i.saturating_add(1);
                let at = base
                    .saturating_add(4)
                    .saturating_add(index.saturating_mul(size));
                self.emit(
                    at,
                    Kind::VarcCoverageNotSorted {
                        index: to_u32(index),
                    },
                );
            }
        }
    }

    /// The number of glyphs the Coverage covers.
    fn covered_glyphs(&mut self, coverage: &Coverage<'_>) -> u32 {
        if !self.spend(coverage.num_records()) {
            return 0;
        }
        coverage.ranges().fold(0u32, |n, (first, last)| {
            n.saturating_add(last.0.saturating_sub(first.0).saturating_add(1))
        })
    }

    /// The INDEX at `at` when it fits; `Err` with the bytes it needs
    /// otherwise.
    fn index_fits(&self, at: usize) -> Result<IndexAt, usize> {
        let len = self.data.len();
        let count = be::u32_at(self.data, at).ok_or(4usize)?;
        if count == 0 {
            return Ok(IndexAt {
                at,
                count,
                off_size: 0,
            });
        }
        let off_size = be::u8_at(self.data, at.saturating_add(4))
            .map(usize::from)
            .ok_or(5usize)?;
        let array = off_size.saturating_mul(be::to_usize(count).saturating_add(1));
        let header = array.saturating_add(5);
        let index = IndexAt {
            at,
            count,
            off_size,
        };
        let mut sanitizer = Sanitizer::new(len);
        let position = i64::try_from(at).unwrap_or(i64::MAX);
        if HbIndex::sanitize(self.data, position, Version::Cff2, &mut sanitizer).is_some() {
            return Ok(index);
        }
        if !(1..=4).contains(&off_size) || at.saturating_add(header) > len {
            return Err(header);
        }
        let last = be::to_usize(self.offset(index, count));
        Err(header.saturating_add(last.saturating_sub(1)))
    }

    fn index_at(&self, at: usize) -> Option<IndexAt> {
        self.index_fits(at).ok()
    }

    /// Offset `i` of an INDEX that fits.
    fn offset(&self, index: IndexAt, i: u32) -> u32 {
        let at = index
            .at
            .saturating_add(5)
            .saturating_add(be::to_usize(i).saturating_mul(index.off_size));
        be::slice_at(self.data, at, index.off_size)
            .map_or(0, |b| b.iter().fold(0u32, |v, &x| (v << 8) | u32::from(x)))
    }

    /// The first offset of an INDEX that is not 1, or else the first
    /// offset below the one before it, as the CFF validator checks them.
    fn index_order(&mut self, index: IndexAt) {
        if index.count == 0 || !self.spend(be::to_usize(index.count)) {
            return;
        }
        let first = self.offset(index, 0);
        if first != 1 {
            return self.emit(index.at, Kind::VarcIndexFirstOffsetNotOne { found: first });
        }
        let mut previous = first;
        for i in 1..=index.count {
            let o = self.offset(index, i);
            if o < previous {
                return self.emit(index.at, Kind::VarcIndexOffsetsNotSorted { index: i });
            }
            previous = o;
        }
    }

    /// The ranges that HarfBuzz's `MultiItemVariationStore::sanitize`
    /// checks, with 0 offsets of regions and axes read as null, the data
    /// set formats, the region indices and the order of the delta sets
    /// INDEX of each data set that opens. [`Varc::new`] checked the header
    /// and its offset array, the region count and 7 bytes of each data
    /// set.
    fn store(&mut self, store: usize) {
        let len = self.data.len();
        let list = store.saturating_add(self.u32(store.saturating_add(2)).unwrap_or(0));
        let regions = self.u32(list).unwrap_or(0);
        let first = list.saturating_add(4);
        if first.saturating_add(regions.saturating_mul(4)) > len {
            self.out_of_bounds(first, first, regions.saturating_mul(4));
        }
        let present = regions.min(len.saturating_sub(first) / 4);
        if !self.spend(present) {
            return;
        }
        for i in 0..present {
            let field = first.saturating_add(i.saturating_mul(4));
            match self.u32(field) {
                Some(0) | None => {}
                Some(relative) => self.region(field, list.saturating_add(relative)),
            }
        }
        let datasets = self.u16(store.saturating_add(6)).unwrap_or(0);
        for k in 0..datasets {
            if self.budget == 0 {
                return;
            }
            let field = store.saturating_add(8).saturating_add(k.saturating_mul(4));
            let dataset = store.saturating_add(self.u32(field).unwrap_or(0));
            self.dataset(dataset, regions);
        }
    }

    fn region(&mut self, field: usize, region: usize) {
        let len = self.data.len();
        let Some(axes) = self.u16(region) else {
            return self.out_of_bounds(field, region, 2);
        };
        let first = region.saturating_add(2);
        if first.saturating_add(axes.saturating_mul(4)) > len {
            self.out_of_bounds(first, first, axes.saturating_mul(4));
        }
        let present = axes.min(len.saturating_sub(first) / 4);
        if !self.spend(present) {
            return;
        }
        for j in 0..present {
            let field = first.saturating_add(j.saturating_mul(4));
            if let Some(relative) = self.u32(field).filter(|&r| r != 0) {
                let axis = region.saturating_add(relative);
                if axis.saturating_add(8) > len {
                    self.out_of_bounds(field, axis, 8);
                }
            }
        }
    }

    fn dataset(&mut self, dataset: usize, regions: usize) {
        let format = be::u8_at(self.data, dataset).unwrap_or(0);
        if format != 1 {
            let kind = Kind::VarcDataSetUnknownFormat {
                found: u32::from(format),
            };
            return self.emit(dataset, kind);
        }
        let count = self.u16(dataset.saturating_add(1)).unwrap_or(0);
        let indices = dataset.saturating_add(3);
        let field = indices.saturating_add(count.saturating_mul(2));
        if field.saturating_add(4) > self.data.len() {
            let length = count.saturating_mul(2).saturating_add(4);
            return self.out_of_bounds(indices, indices, length);
        }
        if !self.spend(count) {
            return;
        }
        for i in 0..count {
            let at = indices.saturating_add(i.saturating_mul(2));
            let index = self.u16(at).unwrap_or(0);
            if index >= regions {
                let kind = Kind::SparseRegionIndexOutOfRange {
                    index: to_u32(index),
                    count: to_u32(regions),
                };
                self.emit(at, kind);
            }
        }
        let delta_sets = dataset.saturating_add(self.u32(field).unwrap_or(0));
        match self.index_fits(delta_sets) {
            Ok(index) => self.index_order(index),
            Err(length) => self.out_of_bounds(field, delta_sets, length),
        }
    }

    /// Reports each component, of the first `records` glyph records, with
    /// a variation index that drawing reads (the store has its data set)
    /// and whose deltas `MultiItemVariationStore::add_delta` cannot read
    /// at some coordinates, leaving out an item index not below the
    /// count of the delta sets INDEX and values that run short.
    fn drawn_deltas(&mut self, varc: &Varc<'a>, store: usize, records: u32) {
        let datasets = self.u16(store.saturating_add(6)).unwrap_or(0);
        for i in 0..records {
            let Some(record) = varc.record_at(i) else {
                continue;
            };
            for component in Components::new(record, varc.axis_indices).flatten() {
                if !self.spend(1) {
                    return;
                }
                // Drawing reads the axis values' deltas only with axis
                // values.
                let axis_values = component
                    .axis_values_var_index
                    .filter(|_| component.axis_indices_index.is_some());
                let unreadable = [axis_values, component.transform_var_index]
                    .into_iter()
                    .flatten()
                    .filter(|&index| be::to_usize(index >> 16) < datasets)
                    .find_map(|index| {
                        let at = self.unreadable_at(store, index)?;
                        Some((index, at))
                    });
                if let Some((index, at)) = unreadable {
                    let kind = Kind::VarcDeltaUnreadable {
                        outer: index >> 16,
                        inner: index & 0xFFFF,
                    };
                    self.emit(at, kind);
                }
            }
        }
    }

    /// The field at which drawing fails to read the deltas of `index`,
    /// whose data set the store has.
    fn unreadable_at(&mut self, store: usize, index: u32) -> Option<usize> {
        let len = self.data.len();
        let field = store
            .saturating_add(8)
            .saturating_add(be::to_usize(index >> 16).saturating_mul(4));
        let dataset = store.saturating_add(self.u32(field).unwrap_or(0));
        if be::u8_at(self.data, dataset) != Some(1) {
            return Some(dataset);
        }
        let count = self.u16(dataset.saturating_add(1)).unwrap_or(0);
        let indices = dataset.saturating_add(3);
        let offset_field = indices.saturating_add(count.saturating_mul(2));
        let Some(relative) = self.u32(offset_field) else {
            return Some(indices);
        };
        let delta_sets = dataset.saturating_add(relative);
        let mut sanitizer = Sanitizer::new(len);
        let position = i64::try_from(delta_sets).unwrap_or(i64::MAX);
        let Some(tuples) = HbIndex::sanitize(self.data, position, Version::Cff2, &mut sanitizer)
        else {
            return Some(offset_field);
        };
        let inner = index & 0xFFFF;
        if inner < tuples.len() && tuples.get(inner).is_none() {
            return Some(delta_sets);
        }
        let list = store.saturating_add(self.u32(store.saturating_add(2)).unwrap_or(0));
        let regions = self.u32(list).unwrap_or(0);
        if !self.spend(count) {
            return None;
        }
        (0..count).find_map(|i| {
            let region_index = self.u16(indices.saturating_add(i.saturating_mul(2)))?;
            if region_index >= regions {
                return None;
            }
            self.unreadable_region(list, region_index)
        })
    }

    /// The field at which drawing fails to read region `index` of the
    /// SparseVarRegionList at `list`: its offset, its axis count, its
    /// axis offsets, or an axis that a nonzero offset points to.
    fn unreadable_region(&mut self, list: usize, index: usize) -> Option<usize> {
        let len = self.data.len();
        let field = list
            .saturating_add(4)
            .saturating_add(index.saturating_mul(4));
        let Some(relative) = self.u32(field) else {
            return Some(field);
        };
        let region = list.saturating_add(relative);
        let Some(axes) = self.u16(region) else {
            return Some(field);
        };
        let first = region.saturating_add(2);
        if first.saturating_add(axes.saturating_mul(4)) > len {
            return Some(first);
        }
        if !self.spend(axes) {
            return None;
        }
        (0..axes).find_map(|j| {
            let field = first.saturating_add(j.saturating_mul(4));
            let relative = self.u32(field).filter(|&r| r != 0)?;
            (region.saturating_add(relative).saturating_add(8) > len).then_some(field)
        })
    }
}

/// The glyph of entry `i` of a format 1 Coverage, or the startGlyphID of
/// range `i` of a format 2 one.
fn first_glyph(coverage: &Coverage<'_>, i: usize) -> Option<GlyphId> {
    match coverage.format() {
        1 => coverage.glyph(i),
        _ => coverage.range(i).map(|(start, _, _)| start),
    }
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A checked view of a VARC table.
#[derive(Clone, Copy)]
pub struct Varc<'a> {
    data: &'a [u8],
    coverage: Coverage<'a>,
    records: HbIndex<'a>,
    axis_indices: Option<HbIndex<'a>>,
    condition_offset: Option<usize>,
    store_offset: Option<usize>,
}

impl<'a> Varc<'a> {
    /// Opens the version 1 header, coverage, and CFF2-indexed records.
    pub fn new(data: &'a [u8]) -> Result<Self, ReadError> {
        if data.len() < 24 {
            return Err(ReadError::truncated(24, data.len()));
        }
        let version = be::u32_at(data, 0).ok_or(ReadError::truncated(4, data.len()))?;
        if version >> 16 != 1 {
            return Err(ReadError::UnknownVersion(version));
        }
        let offset = |at| be::u32_at(data, at).and_then(|x| usize::try_from(x).ok());
        let coverage_offset = offset(4).ok_or(ReadError::truncated(8, data.len()))?;
        if coverage_offset == 0 {
            return Err(ReadError::InvalidValue);
        }
        let record_offset = offset(20).ok_or(ReadError::truncated(24, data.len()))?;
        let coverage = Coverage::new(
            data.get(coverage_offset..)
                .ok_or(ReadError::truncated(coverage_offset, data.len()))?,
        )?;
        let mut sanitizer = Sanitizer::new(data.len());
        let records = HbIndex::sanitize(
            data,
            i64::try_from(record_offset).unwrap_or(i64::MAX),
            Version::Cff2,
            &mut sanitizer,
        )
        .ok_or(ReadError::truncated(record_offset, data.len()))?;
        let axis_indices = match offset(16).ok_or(ReadError::truncated(20, data.len()))? {
            0 => None,
            at => Some(
                HbIndex::sanitize(
                    data,
                    i64::try_from(at).unwrap_or(i64::MAX),
                    Version::Cff2,
                    &mut sanitizer,
                )
                .ok_or(ReadError::OutOfBounds)?,
            ),
        };
        let subtable_offset = |at| {
            offset(at)
                .filter(|&at| at == 0 || at < data.len())
                .map(|at| (at != 0).then_some(at))
                .ok_or(ReadError::OutOfBounds)
        };
        let store_offset = subtable_offset(8)?;
        let condition_offset = subtable_offset(12)?;
        if let Some(at) = store_offset {
            MultiItemVariationStore::new(data.get(at..).ok_or(ReadError::OutOfBounds)?)?;
        }
        if let Some(at) = condition_offset {
            ConditionList::new(data.get(at..).ok_or(ReadError::OutOfBounds)?)?;
        }
        let view = Self {
            data,
            coverage,
            records,
            axis_indices,
            condition_offset,
            store_offset,
        };
        for index in 0..view.record_count() {
            let record = view.record_at(index).ok_or(ReadError::OutOfBounds)?;
            if Components::new(record, axis_indices).any(|part| part.is_none()) {
                return Err(ReadError::InvalidValue);
            }
        }
        Ok(view)
    }

    /// Raw table bytes.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// Covered glyphs in record order.
    pub fn coverage(&self) -> Coverage<'a> {
        self.coverage
    }

    /// The record for a covered glyph.
    pub fn record(&self, glyph: GlyphId) -> Option<&'a [u8]> {
        self.coverage.get(glyph).and_then(|i| self.records.get(i))
    }

    /// Number of indexed glyph records.
    pub fn record_count(&self) -> u32 {
        self.records.len()
    }

    /// The record at a coverage index.
    pub fn record_at(&self, index: u32) -> Option<&'a [u8]> {
        self.records.get(index)
    }

    /// Components of a covered glyph in record order.
    pub fn components(&self, glyph: GlyphId) -> Option<Components<'a>> {
        self.coverage
            .get(glyph)
            .map(|index| Components::new(self.records.get(index).unwrap_or(&[]), self.axis_indices))
    }

    /// The packed axis indices for one component axis-list index.
    pub fn axis_indices(&self, index: u32) -> Option<&'a [u8]> {
        self.axis_indices?.get(index)
    }

    /// The condition list bytes, if present.
    pub fn condition_list(&self) -> Option<ConditionList<'a>> {
        ConditionList::new(self.data.get(self.condition_offset?..)?).ok()
    }

    /// The MultiItemVariationStore bytes, if present.
    pub fn variation_store(&self) -> Option<MultiItemVariationStore<'a>> {
        MultiItemVariationStore::new(self.data.get(self.store_offset?..)?).ok()
    }
}

/// A component's parsed fields and its original encoded length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Component {
    /// Variable flags.
    pub flags: u32,
    /// Referenced glyph.
    pub glyph: GlyphId,
    /// Offset of the glyph ID within this record.
    pub glyph_offset: usize,
    /// Width of the encoded glyph ID.
    pub glyph_size: usize,
    /// Optional condition-list index.
    pub condition_index: Option<u32>,
    /// Optional axis-index-list index.
    pub axis_indices_index: Option<u32>,
    /// Offset of the packed axis values within this component.
    pub axis_values_offset: Option<usize>,
    /// End offset of the packed axis values within this component.
    pub axis_values_end: Option<usize>,
    /// Number of packed axis values.
    pub axis_values_count: usize,
    /// Optional axis-value variation index.
    pub axis_values_var_index: Option<u32>,
    /// Optional transform variation index.
    pub transform_var_index: Option<u32>,
    /// Unscaled encoded transform values in flag order.
    pub transform: [i16; 9],
    /// Number of bytes consumed in this component.
    pub size: usize,
}

/// A cursor over the component records of one VARC glyph.
pub struct Components<'a> {
    remaining: &'a [u8],
    axis_indices: Option<HbIndex<'a>>,
}

impl<'a> Components<'a> {
    /// Reads components from one record; `axis_indices` is the table's
    /// axis-indices CFF2 INDEX, if present.
    pub fn new(record: &'a [u8], axis_indices: Option<HbIndex<'a>>) -> Self {
        Self {
            remaining: record,
            axis_indices,
        }
    }
}

impl Iterator for Components<'_> {
    type Item = Option<Component>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining.is_empty() {
            return None;
        }
        let parsed = Component::parse(self.remaining, self.axis_indices);
        match parsed {
            Some(component) if component.size > 0 => {
                self.remaining = self.remaining.get(component.size..).unwrap_or(&[]);
                Some(Some(component))
            }
            _ => {
                self.remaining = &[];
                Some(None)
            }
        }
    }
}

impl Component {
    /// Decodes one component without reading past the record.
    pub fn parse(data: &[u8], axis_indices: Option<HbIndex<'_>>) -> Option<Self> {
        let mut at = 0;
        let flags = varint(data, &mut at)?;
        let glyph_offset = at;
        let glyph_size = if flags & (1 << 12) != 0 { 3 } else { 2 };
        let glyph = GlyphId(read_uint(data, &mut at, glyph_size)?);
        let condition_index = (flags & (1 << 7) != 0)
            .then(|| varint(data, &mut at))
            .flatten();
        if flags & (1 << 7) != 0 && condition_index.is_none() {
            return None;
        }
        let axis_indices_index = (flags & (1 << 1) != 0)
            .then(|| varint(data, &mut at))
            .flatten();
        let mut axis_values_offset = None;
        let mut axis_values_end = None;
        let mut axis_values_count = 0;
        if flags & (1 << 1) != 0 {
            let indices = axis_indices?.get(axis_indices_index?)?;
            let count = tuple_count(indices)?;
            axis_values_offset = Some(at);
            axis_values_count = count;
            skip_tuple(data, &mut at, count)?;
            axis_values_end = Some(at);
        }
        let axis_values_var_index = (flags & (1 << 2) != 0)
            .then(|| varint(data, &mut at))
            .flatten();
        if flags & (1 << 2) != 0 && axis_values_var_index.is_none() {
            return None;
        }
        let transform_var_index = (flags & (1 << 3) != 0)
            .then(|| varint(data, &mut at))
            .flatten();
        if flags & (1 << 3) != 0 && transform_var_index.is_none() {
            return None;
        }
        let mut transform = [0; 9];
        for (index, bit) in [4, 5, 6, 8, 9, 13, 14, 10, 11].into_iter().enumerate() {
            if flags & (1 << bit) != 0 {
                *transform.get_mut(index)? = u16::try_from(read_uint(data, &mut at, 2)?)
                    .ok()?
                    .cast_signed();
            }
        }
        for _ in 0..(flags >> 15).count_ones() {
            varint(data, &mut at)?;
        }
        Some(Self {
            flags,
            glyph,
            glyph_offset,
            glyph_size,
            condition_index,
            axis_indices_index,
            axis_values_offset,
            axis_values_end,
            axis_values_count,
            axis_values_var_index,
            transform_var_index,
            transform,
            size: at,
        })
    }
}

fn read_uint(data: &[u8], at: &mut usize, len: usize) -> Option<u32> {
    let end = at.checked_add(len)?;
    let bytes = data.get(*at..end)?;
    *at = end;
    Some(
        bytes
            .iter()
            .fold(0, |value, &byte| (value << 8) | u32::from(byte)),
    )
}

fn varint(data: &[u8], at: &mut usize) -> Option<u32> {
    let first = *data.get(*at)?;
    let len = if first < 0x80 {
        1
    } else if first < 0xc0 {
        2
    } else if first < 0xe0 {
        3
    } else if first < 0xf0 {
        4
    } else {
        5
    };
    let value = read_uint(data, at, len)?;
    Some(match len {
        1 => value,
        2 => value & 0x3fff,
        3 => value & 0x1f_ffff,
        4 => value & 0x0fff_ffff,
        _ => value,
    })
}

fn tuple_count(data: &[u8]) -> Option<usize> {
    let mut at = 0;
    let mut count = 0usize;
    while at < data.len() {
        let control = *data.get(at)?;
        at = at.checked_add(1)?;
        let run = usize::from(control & 0x3f) + 1;
        let width = match control & 0xc0 {
            0x80 => 0,
            0x00 => 1,
            0x40 => 2,
            _ => 4,
        };
        at = at.checked_add(run.checked_mul(width)?)?;
        if at > data.len() {
            return None;
        }
        count = count.checked_add(run)?;
    }
    Some(count)
}

fn skip_tuple(data: &[u8], at: &mut usize, count: usize) -> Option<()> {
    let mut skipped = 0;
    while skipped < count {
        let control = *data.get(*at)?;
        *at = at.checked_add(1)?;
        let run = usize::from(control & 0x3f) + 1;
        let width = match control & 0xc0 {
            0x80 => 0,
            0x00 => 1,
            0x40 => 2,
            _ => 4,
        };
        let end = at.checked_add(run.checked_mul(width)?)?;
        data.get(*at..end)?;
        *at = end;
        skipped = skipped.checked_add(run)?;
    }
    (skipped == count).then_some(())
}

/// Decodes the run-packed integer tuples used by VARC axis lists and values.
pub struct TupleValues<'a> {
    data: &'a [u8],
    at: usize,
    remaining_run: usize,
    width: usize,
}

impl<'a> TupleValues<'a> {
    /// Opens a complete packed tuple after validating every run.
    pub fn new(data: &'a [u8]) -> Option<Self> {
        tuple_count(data)?;
        Some(Self {
            data,
            at: 0,
            remaining_run: 0,
            width: 0,
        })
    }

    /// Number of values in the packed tuple.
    pub fn len(&self) -> usize {
        tuple_count(self.data).unwrap_or(0)
    }

    /// Whether the tuple has no values.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

impl Iterator for TupleValues<'_> {
    type Item = i32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.remaining_run == 0 {
            let control = *self.data.get(self.at)?;
            self.at = self.at.checked_add(1)?;
            self.remaining_run = usize::from(control & 0x3f) + 1;
            self.width = match control & 0xc0 {
                0x80 => 0,
                0x00 => 1,
                0x40 => 2,
                _ => 4,
            };
        }
        self.remaining_run = self.remaining_run.checked_sub(1)?;
        if self.width == 0 {
            return Some(0);
        }
        let raw = read_uint(self.data, &mut self.at, self.width)?;
        let shift = 32usize.checked_sub(self.width.checked_mul(8)?)?;
        Some((raw << shift).cast_signed() >> shift)
    }
}

/// A checked condition-list view. Evaluation follows the VARC condition
/// formats with a caller-supplied variation delta lookup.
#[derive(Clone, Copy)]
pub struct ConditionList<'a> {
    data: &'a [u8],
    count: usize,
}

impl<'a> ConditionList<'a> {
    /// Opens the offset array and checks each referenced condition start.
    pub fn new(data: &'a [u8]) -> Result<Self, ReadError> {
        let count =
            usize::try_from(be::u32_at(data, 0).ok_or(ReadError::truncated(4, data.len()))?)
                .map_err(|_| ReadError::InvalidValue)?;
        let end = 4usize
            .checked_add(count.checked_mul(4).ok_or(ReadError::InvalidValue)?)
            .ok_or(ReadError::InvalidValue)?;
        if end > data.len() {
            return Err(ReadError::truncated(end, data.len()));
        }
        for index in 0..count {
            let at = 4usize.saturating_add(index.saturating_mul(4));
            let offset = usize::try_from(be::u32_at(data, at).ok_or(ReadError::OutOfBounds)?)
                .map_err(|_| ReadError::OutOfBounds)?;
            if offset != 0 && offset.checked_add(2).is_none_or(|end| end > data.len()) {
                return Err(ReadError::OutOfBounds);
            }
        }
        Ok(Self { data, count })
    }

    /// Number of conditions.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Whether no conditions are indexed.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Evaluate one condition with normalized 2.14 coordinates.
    /// `delta` resolves a MultiItemVariationStore index for format 2.
    pub fn evaluate(
        &self,
        index: usize,
        coords: &[i32],
        delta: &impl Fn(u32) -> f64,
    ) -> Option<bool> {
        self.evaluate_policy(index, coords, delta, false)
    }

    /// Evaluate a component condition with FreeType's null-offset semantics.
    /// Null conditions are true, including in logical subconditions.
    pub fn evaluate_ft(
        &self,
        index: usize,
        coords: &[i32],
        delta: &impl Fn(u32) -> f64,
    ) -> Option<bool> {
        self.evaluate_policy(index, coords, delta, true)
    }

    fn evaluate_policy(
        &self,
        index: usize,
        coords: &[i32],
        delta: &impl Fn(u32) -> f64,
        null: bool,
    ) -> Option<bool> {
        let at = 4usize.checked_add(index.checked_mul(4)?)?;
        if index >= self.count {
            return None;
        }
        let offset = be::u32_at(self.data, at)? as usize;
        if offset == 0 {
            return Some(null);
        }
        self.evaluate_at(offset, coords, delta, 64, null)
    }

    fn evaluate_at(
        &self,
        at: usize,
        coords: &[i32],
        delta: &impl Fn(u32) -> f64,
        depth: usize,
        null: bool,
    ) -> Option<bool> {
        if depth == 0 {
            return None;
        }
        match be::u16_at(self.data, at)? {
            1 => {
                let axis = usize::from(be::u16_at(self.data, at.checked_add(2)?)?);
                let min = i32::from(be::u16_at(self.data, at.checked_add(4)?)?.cast_signed());
                let max = i32::from(be::u16_at(self.data, at.checked_add(6)?)?.cast_signed());
                let value = coords.get(axis).copied().unwrap_or(0);
                Some(min <= value && value <= max)
            }
            2 => {
                let value = i16::from_be_bytes(
                    self.data
                        .get(at.checked_add(2)?..at.checked_add(4)?)?
                        .try_into()
                        .ok()?,
                );
                let var_index = be::u32_at(self.data, at.checked_add(4)?)?;
                Some(f64::from(value) + delta(var_index) > 0.0)
            }
            3 | 4 => {
                let and = be::u16_at(self.data, at)? == 3;
                let count = usize::from(*self.data.get(at.checked_add(2)?)?);
                let mut result = and;
                for index in 0..count {
                    let field = at.checked_add(3)?.checked_add(index.checked_mul(3)?)?;
                    let relative = read_uint_at(self.data, field, 3)? as usize;
                    let child = if relative == 0 {
                        null
                    } else {
                        self.evaluate_at(
                            at.checked_add(relative)?,
                            coords,
                            delta,
                            depth.checked_sub(1)?,
                            null,
                        )?
                    };
                    if and && !child {
                        return Some(false);
                    }
                    if !and && child {
                        return Some(true);
                    }
                    result = child;
                }
                Some(result)
            }
            5 => {
                let relative = read_uint_at(self.data, at.checked_add(2)?, 3)? as usize;
                if relative == 0 {
                    Some(!null)
                } else {
                    self.evaluate_at(
                        at.checked_add(relative)?,
                        coords,
                        delta,
                        depth.checked_sub(1)?,
                        null,
                    )
                    .map(|value| !value)
                }
            }
            _ => None,
        }
    }
}

fn read_uint_at(data: &[u8], at: usize, len: usize) -> Option<u32> {
    let mut cursor = at;
    read_uint(data, &mut cursor, len)
}

/// A bounded view of VARC's multi-item variation store and sparse regions.
#[derive(Clone, Copy)]
pub struct MultiItemVariationStore<'a> {
    data: &'a [u8],
    regions_offset: usize,
    dataset_count: usize,
}

impl<'a> MultiItemVariationStore<'a> {
    /// Opens a format 1 store and its offset array.
    pub fn new(data: &'a [u8]) -> Result<Self, ReadError> {
        if be::u16_at(data, 0) != Some(1) {
            return Err(ReadError::UnknownFormat(be::u16_at(data, 0).unwrap_or(0)));
        }
        let regions_offset =
            be::u32_at(data, 2).ok_or(ReadError::truncated(6, data.len()))? as usize;
        let dataset_count =
            usize::from(be::u16_at(data, 6).ok_or(ReadError::truncated(8, data.len()))?);
        let end = 8usize
            .checked_add(
                dataset_count
                    .checked_mul(4)
                    .ok_or(ReadError::InvalidValue)?,
            )
            .ok_or(ReadError::InvalidValue)?;
        if end > data.len()
            || regions_offset
                .checked_add(4)
                .is_none_or(|at| at > data.len())
        {
            return Err(ReadError::OutOfBounds);
        }
        for i in 0..dataset_count {
            let field = 8usize.saturating_add(i.saturating_mul(4));
            let offset = be::u32_at(data, field).ok_or(ReadError::OutOfBounds)? as usize;
            if offset.checked_add(7).is_none_or(|at| at > data.len()) {
                return Err(ReadError::OutOfBounds);
            }
        }
        Ok(Self {
            data,
            regions_offset,
            dataset_count,
        })
    }

    /// Number of indexed multi-item data sets.
    pub fn dataset_count(&self) -> usize {
        self.dataset_count
    }

    /// Adds the deltas for an index to `values` at normalized 2.14 `coords`.
    /// An out-of-range outer index contributes zero, as in HarfBuzz.
    #[allow(clippy::arithmetic_side_effects)]
    pub fn add_delta(&self, index: u32, coords: &[i32], values: &mut [f64]) -> Option<()> {
        let outer = usize::try_from(index >> 16).ok()?;
        let inner = index & 0xffff;
        if outer >= self.dataset_count {
            return Some(());
        }
        let field = 8usize.checked_add(outer.checked_mul(4)?)?;
        let dataset = be::u32_at(self.data, field)? as usize;
        if *self.data.get(dataset)? != 1 {
            return None;
        }
        let count = usize::from(be::u16_at(self.data, dataset.checked_add(1)?)?);
        let indices_start = dataset.checked_add(3)?;
        let tuple_offset_field = indices_start.checked_add(count.checked_mul(2)?)?;
        let tuple_offset = be::u32_at(self.data, tuple_offset_field)? as usize;
        let tuple_start = dataset.checked_add(tuple_offset)?;
        let mut sanitizer = Sanitizer::new(self.data.len());
        let tuples = HbIndex::sanitize(
            self.data,
            i64::try_from(tuple_start).ok()?,
            Version::Cff2,
            &mut sanitizer,
        )?;
        let packed = tuples.get(inner)?;
        let mut decoded = TupleValues::new(packed)?;
        for region in 0..count {
            let region_index = be::u16_at(
                self.data,
                indices_start.checked_add(region.checked_mul(2)?)?,
            )?;
            let scalar = self.region_scalar(usize::from(region_index), coords)?;
            for value in values.iter_mut() {
                let delta = decoded.next()?;
                *value += f64::from(delta) * f64::from(scalar);
            }
        }
        Some(())
    }

    fn region_scalar(&self, index: usize, coords: &[i32]) -> Option<f32> {
        let list = self.regions_offset;
        let count = be::u32_at(self.data, list)? as usize;
        if index >= count {
            return Some(0.0);
        }
        let field = list.checked_add(4)?.checked_add(index.checked_mul(4)?)?;
        let relative = be::u32_at(self.data, field)? as usize;
        let region = list.checked_add(relative)?;
        let axis_count = usize::from(be::u16_at(self.data, region)?);
        let mut scalar = 1.0f32;
        for i in 0..axis_count {
            let field = region.checked_add(2)?.checked_add(i.checked_mul(4)?)?;
            let relative = be::u32_at(self.data, field)? as usize;
            let axis = region.checked_add(relative)?;
            let axis_index = usize::from(be::u16_at(self.data, axis)?);
            let start = i32::from(be::u16_at(self.data, axis.checked_add(2)?)?.cast_signed());
            let peak = i32::from(be::u16_at(self.data, axis.checked_add(4)?)?.cast_signed());
            let end = i32::from(be::u16_at(self.data, axis.checked_add(6)?)?.cast_signed());
            let coord = coords.get(axis_index).copied().unwrap_or(0);
            let factor = if peak == 0 || coord == peak {
                1.0
            } else if coord == 0 {
                0.0
            } else if start > peak || peak > end || (start < 0 && end > 0) {
                1.0
            } else if coord <= start || coord >= end {
                0.0
            } else if coord < peak {
                coord.saturating_sub(start) as f32 / peak.saturating_sub(start) as f32
            } else {
                end.saturating_sub(coord) as f32 / end.saturating_sub(peak) as f32
            };
            scalar *= factor;
            if scalar == 0.0 {
                break;
            }
        }
        Some(scalar)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn adr0067_i3_packed_tuple_run_boundaries() {
        let bytes = [0x01, 0xff, 0x7f, 0x80, 0x40, 0xff, 0x00, 0xc0, 0, 0, 0, 1];
        let mut values = TupleValues::new(&bytes).unwrap();
        for expected in [-1, 127, 0, -256, 1] {
            assert_eq!(values.next(), Some(expected));
        }
        assert_eq!(values.next(), None);
        assert!(TupleValues::new(&[0x40, 0xff]).is_none());
        assert!(TupleValues::new(&[0xc0, 0, 0, 0]).is_none());
    }

    #[test]
    fn adr0067_i1_condition_range_boundaries() {
        let bytes = [
            0, 0, 0, 1, // count
            0, 0, 0, 8, // condition offset
            0, 1, // format 1
            0, 0, // axis 0
            0, 10, // inclusive start
            0, 20, // inclusive end
        ];
        let conditions = ConditionList::new(&bytes).unwrap();
        assert_eq!(conditions.evaluate(0, &[9], &|_| 0.0), Some(false));
        assert_eq!(conditions.evaluate(0, &[10], &|_| 0.0), Some(true));
        assert_eq!(conditions.evaluate(0, &[20], &|_| 0.0), Some(true));
        assert_eq!(conditions.evaluate(0, &[21], &|_| 0.0), Some(false));
    }

    #[test]
    fn adr0067_i3_null_negated_condition_is_bounded() {
        let bytes = [
            0, 0, 0, 1, // count
            0, 0, 0, 8, // condition offset
            0, 5, // negate
            0, 0, 0, // null child
        ];
        let conditions = ConditionList::new(&bytes).unwrap();
        assert_eq!(conditions.evaluate(0, &[], &|_| 0.0), Some(true));
    }

    #[test]
    fn adr0064_i1_varc_freetype_null_conditions() {
        let top = [0, 0, 0, 1, 0, 0, 0, 0];
        let conditions = ConditionList::new(&top).unwrap();
        assert_eq!(conditions.evaluate_ft(0, &[], &|_| 0.0), Some(true));
        assert_eq!(conditions.evaluate(0, &[], &|_| 0.0), Some(false));
        for format in [3, 4] {
            let bytes = [0, 0, 0, 1, 0, 0, 0, 8, 0, format, 1, 0, 0, 0];
            let conditions = ConditionList::new(&bytes).unwrap();
            assert_eq!(conditions.evaluate_ft(0, &[], &|_| 0.0), Some(true));
            assert_eq!(conditions.evaluate(0, &[], &|_| 0.0), Some(false));
        }
        let negate = [0, 0, 0, 1, 0, 0, 0, 8, 0, 5, 0, 0, 0];
        let conditions = ConditionList::new(&negate).unwrap();
        assert_eq!(conditions.evaluate_ft(0, &[], &|_| 0.0), Some(false));
        assert_eq!(conditions.evaluate(0, &[], &|_| 0.0), Some(true));
    }

    #[test]
    fn adr0067_i1_sparse_region_delta_boundaries() {
        let bytes = [
            0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 34, // store header
            0, 0, 0, 1, 0, 0, 0, 8, // one sparse region
            0, 1, 0, 0, 0, 6, // one axis at region+6
            0, 0, 0, 0, 0x40, 0, 0x40, 0, // axis 0, 0..1..1
            1, 0, 1, 0, 0, 0, 0, 0, 9, // one dataset, one region
            0, 0, 0, 1, 1, 1, 3, 0, 5, // CFF2 INDEX with +5
        ];
        let store = MultiItemVariationStore::new(&bytes).unwrap();
        for (coord, expected) in [(0, 0.0), (8192, 2.5), (16384, 5.0)] {
            let mut value = [10.0];
            store.add_delta(0, &[coord], &mut value).unwrap();
            assert_eq!(value, [10.0 + expected]);
        }
    }
}
