//! The `meta` table, accepted as HarfBuzz's sanitizer accepts it (sofel
//! ADR 0189): version 1 and every DataMap's data inside the table.

use crate::{Tag, be};

/// A `meta` table whose header, DataMap records and data all fit.
#[derive(Clone, Copy, Debug)]
pub struct Meta<'a> {
    data: &'a [u8],
    maps: &'a [[u8; 12]],
}

impl<'a> Meta<'a> {
    /// The table, or `None` when it is not version 1, its records do not
    /// fit, or the data of a record runs past the table (HarfBuzz then
    /// keeps no table at all).
    pub fn new(data: &'a [u8]) -> Option<Meta<'a>> {
        if be::u32_at(data, 0)? != 1 {
            return None;
        }
        let count = usize::try_from(be::u32_at(data, 12)?).ok()?;
        let maps = be::chunks_at::<12>(data, 16, count)?;
        maps.iter()
            .all(|map| {
                let at = be::u32_at(map, 4).map(be::to_usize);
                let len = be::u32_at(map, 8).map(be::to_usize);
                at.zip(len)
                    .and_then(|(at, len)| be::slice_at(data, at, len))
                    .is_some()
            })
            .then_some(Meta { data, maps })
    }

    /// The number of DataMap records.
    pub fn len(&self) -> usize {
        self.maps.len()
    }

    /// Whether there are no DataMap records.
    pub fn is_empty(&self) -> bool {
        self.maps.is_empty()
    }

    /// The tag of record `index`.
    pub fn tag(&self, index: usize) -> Option<Tag> {
        self.maps
            .get(index)
            .and_then(|map| be::array_at::<4>(map, 0))
            .map(|t| Tag(*t))
    }

    /// The data of record `index`.
    pub fn data_of(&self, index: usize) -> Option<&'a [u8]> {
        let map = self.maps.get(index)?;
        let at = be::to_usize(be::u32_at(map, 4)?);
        let len = be::to_usize(be::u32_at(map, 8)?);
        be::slice_at(self.data, at, len)
    }

    /// The data of the first record with `tag`, searched from the start
    /// as HarfBuzz's `hb_ot_meta_reference_entry` searches.
    pub fn entry(&self, tag: Tag) -> Option<&'a [u8]> {
        (0..self.len())
            .find(|&i| self.tag(i) == Some(tag))
            .and_then(|i| self.data_of(i))
    }
}
