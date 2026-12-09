//! Validated Apple feature name and selector records.
use crate::be;
use crate::search::hb_bsearch;

/// A feature table whose feature names and selector arrays fit in the input.
#[derive(Clone, Copy, Debug)]
pub struct Feat<'a> {
    data: &'a [u8],
    names: &'a [[u8; 12]],
}

/// One FeatureName record of a [`Feat`] table.
#[derive(Clone, Copy, Debug)]
pub struct FeatureName<'a> {
    record: &'a [u8; 12],
    settings: &'a [[u8; 4]],
}

/// `featureFlags`: the settings are mutually exclusive.
const EXCLUSIVE: u16 = 0x8000;
/// `featureFlags`: the default setting is `featureFlags & 0xFF`, not 0.
const NOT_DEFAULT: u16 = 0x4000;

impl<'a> Feat<'a> {
    /// Checks the version and every selector array before exposing any feature.
    pub fn new(data: &'a [u8]) -> Option<Self> {
        if be::u16_at(data, 0)? != 1 {
            return None;
        }
        let names = be::chunks_at::<12>(data, 12, usize::from(be::u16_at(data, 4)?))?;
        for row in names {
            settings_of(data, row)?;
        }
        Some(Self { data, names })
    }

    /// The number of FeatureName records.
    pub fn len(self) -> usize {
        self.names.len()
    }

    /// Whether there are no FeatureName records.
    pub fn is_empty(self) -> bool {
        self.names.is_empty()
    }

    /// Record `index`, in table order.
    pub fn get(self, index: usize) -> Option<FeatureName<'a>> {
        let record = self.names.get(index)?;
        Some(FeatureName {
            record,
            settings: settings_of(self.data, record)?,
        })
    }

    /// The record of a feature type, found with HarfBuzz's binary search
    /// (records out of order may hide a type, as in HarfBuzz).
    pub fn find(self, kind: u16) -> Option<FeatureName<'a>> {
        hb_bsearch(self.names.len(), |i| {
            self.names
                .get(i)
                .map(|r| kind.cmp(&u16::from_be_bytes([r[0], r[1]])))
        })
        .and_then(|i| self.get(i))
    }

    /// Reports whether the named feature has mutually exclusive settings.
    /// Returns None for a missing feature or a feature with no selectors.
    pub fn exclusive(self, kind: u16) -> Option<bool> {
        let index = self
            .names
            .binary_search_by_key(&kind, |r| u16::from_be_bytes([r[0], r[1]]))
            .ok()?;
        let row = self.names.get(index)?;
        (be::u16_at(row, 2)? != 0).then_some(be::u16_at(row, 8)? & 0x8000 != 0)
    }
}

fn settings_of<'a>(data: &'a [u8], row: &[u8; 12]) -> Option<&'a [[u8; 4]]> {
    be::chunks_at::<4>(
        data,
        be::to_usize(be::u32_at(row, 4)?),
        usize::from(be::u16_at(row, 2)?),
    )
}

impl<'a> FeatureName<'a> {
    /// The feature type.
    pub fn feature_type(&self) -> u16 {
        u16::from_be_bytes([self.record[0], self.record[1]])
    }

    /// `featureFlags`.
    pub fn flags(&self) -> u16 {
        u16::from_be_bytes([self.record[8], self.record[9]])
    }

    /// `nameIndex`, as stored (the table declares it signed).
    pub fn name_index(&self) -> u16 {
        u16::from_be_bytes([self.record[10], self.record[11]])
    }

    /// The number of settings.
    pub fn len(&self) -> usize {
        self.settings.len()
    }

    /// Whether there are no settings.
    pub fn is_empty(&self) -> bool {
        self.settings.is_empty()
    }

    /// Setting `index`: its value and its `nameIndex`.
    pub fn setting(&self, index: usize) -> Option<(u16, u16)> {
        self.settings.get(index).map(|s| {
            (
                u16::from_be_bytes([s[0], s[1]]),
                u16::from_be_bytes([s[2], s[3]]),
            )
        })
    }

    /// The index of the default setting of an exclusive feature, as
    /// HarfBuzz reads it: `featureFlags & 0xFF` with the NotDefault flag,
    /// otherwise 0, even past the settings. `None` for a feature that is
    /// not exclusive.
    pub fn default_index(&self) -> Option<u16> {
        let flags = self.flags();
        (flags & EXCLUSIVE != 0).then_some(if flags & NOT_DEFAULT != 0 {
            flags & 0xFF
        } else {
            0
        })
    }
}
