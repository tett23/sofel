//! Table queries of `meta`, the GPOS `size` feature, GDEF glyph classes
//! and attachment points, the `ssXX` and `cvXX` FeatureParams, GSUB
//! alternates and `feat` (sofel ADR 0189), with HarfBuzz's results.
//!
//! The lists copy a page as [`Font::feature_tags`] does: they take a
//! start and the caller's slice and return `(written, total)`.

use alloc::vec::Vec;
use core::ops::RangeInclusive;

use sofel_read::{
    GlyphId, Tag,
    feat::Feat,
    gdef::{self, Gdef},
    gsub::{self, SubstSubtable},
    layout::{ClassDef, Feature, LayoutTable as LayoutView, Lookup},
    meta::Meta,
};

use crate::{Font, LayoutTable};

/// The values of the GPOS `size` feature (`hb_ot_layout_get_size_params`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SizeParams {
    /// The design size in decipoints.
    pub design_size: u16,
    /// The identifier of the fonts of a subfamily.
    pub subfamily_id: u16,
    /// The `name` ID of the subfamily.
    pub subfamily_name_id: u16,
    /// The start of the recommended size range (exclusive), in decipoints.
    pub range_start: u16,
    /// The end of the recommended size range (inclusive), in decipoints.
    pub range_end: u16,
}

/// A GDEF GlyphClassDef value, kept as the ClassDef has it (values past 4
/// occur, as in HarfBuzz's `hb_ot_layout_get_glyph_class`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlyphClass(pub u16);

impl GlyphClass {
    /// No class: a glyph the ClassDef does not list, or listed as 0.
    pub const UNCLASSIFIED: GlyphClass = GlyphClass(0);
    /// A base glyph.
    pub const BASE: GlyphClass = GlyphClass(1);
    /// A ligature glyph.
    pub const LIGATURE: GlyphClass = GlyphClass(2);
    /// A mark glyph.
    pub const MARK: GlyphClass = GlyphClass(3);
    /// A component glyph.
    pub const COMPONENT: GlyphClass = GlyphClass(4);
}

/// The `name` IDs of an `ssXX` or `cvXX` feature
/// (`hb_ot_layout_feature_get_name_ids`). `None` is HarfBuzz's
/// `HB_OT_NAME_ID_INVALID`: an `ssXX` feature has only its UI name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FeatureNameIds {
    /// The UI name of the feature.
    pub label: Option<u16>,
    /// The tooltip text (`cvXX` only).
    pub tooltip: Option<u16>,
    /// The sample text (`cvXX` only).
    pub sample: Option<u16>,
    /// The UI name of the first parameter (`cvXX` only).
    pub first_param_label: Option<u16>,
    /// The number of named parameters (`cvXX` only, else 0).
    pub num_named_parameters: u16,
}

/// One setting of a `feat` feature type
/// (`hb_aat_layout_feature_selector_info_t`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AatSelector {
    /// The `name` ID of the setting.
    pub name_id: u16,
    /// The selector that turns the setting on.
    pub enable: u16,
    /// The selector that turns it off: the default setting's for an
    /// exclusive type, else the setting's value plus 1.
    pub disable: u16,
}

/// The page of [`Font::aat_feature_selectors`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AatSelectors {
    /// The selectors copied.
    pub written: usize,
    /// The selectors of the type.
    pub total: usize,
    /// The index of the default setting of an exclusive type, as HarfBuzz
    /// reads it (it may be past the settings); `None` for a type that is
    /// not exclusive (`HB_AAT_LAYOUT_NO_SELECTOR_INDEX`).
    pub default_index: Option<u16>,
}

/// Copies `total` values from `start` into `out` with `value`, and
/// returns `(written, total)`.
fn page<T>(
    total: usize,
    start: u32,
    out: &mut [T],
    value: impl Fn(usize) -> Option<T>,
) -> (usize, usize) {
    let start = usize::try_from(start).unwrap_or(usize::MAX).min(total);
    let written = out
        .iter_mut()
        .zip(start..total)
        .map_while(|(dest, i)| value(i).map(|v| *dest = v))
        .count();
    (written, total)
}

/// The FeatureParams of a feature: `None` for a null offset. The tables
/// shaping uses passed HarfBuzz's check of every FeatureParams (`size`
/// values, `ssXX` of 4 bytes, `cvXX` whose characters fit): HarfBuzz
/// drops a whole GSUB or GPOS when one fails, and so does the
/// shaping-time check.
fn feature_params<'a>(feature: &Feature<'a>) -> Option<&'a [u8]> {
    let offset = usize::from(feature.feature_params_offset());
    (offset != 0)
        .then(|| feature.data().get(offset..))
        .flatten()
}

fn size_values(params: &[u8]) -> Option<SizeParams> {
    let u16_at = |at| sofel_read::be::u16_at(params, at);
    Some(SizeParams {
        design_size: u16_at(0)?,
        subfamily_id: u16_at(2)?,
        subfamily_name_id: u16_at(4)?,
        range_start: u16_at(6)?,
        range_end: u16_at(8)?,
    })
}

impl<'a> Font<'a> {
    /// The `meta` table HarfBuzz keeps.
    fn meta(&self) -> Option<Meta<'a>> {
        self.table(Tag::new(b"meta")).and_then(Meta::new)
    }

    /// Copy a page of the `meta` tags in record order
    /// (`hb_ot_meta_get_entry_tags`). Returns `(written, total)`; a
    /// missing table, or one HarfBuzz's check rejects, is empty.
    pub fn meta_tags(&self, start: u32, out: &mut [Tag]) -> (usize, usize) {
        self.meta()
            .map_or((0, 0), |meta| page(meta.len(), start, out, |i| meta.tag(i)))
    }

    /// The data of the first `meta` record with `tag`
    /// (`hb_ot_meta_reference_entry`); `None` when there is none.
    pub fn meta_entry(&self, tag: Tag) -> Option<&'a [u8]> {
        self.meta()?.entry(tag)
    }

    /// The GSUB or GPOS table shaping uses.
    fn shaping_layout(&self, table: LayoutTable) -> Option<LayoutView<'a>> {
        self.shaping_table(table.tag())
            .and_then(|data| LayoutView::new(data).ok())
    }

    /// Feature `index` of a shaping table, with its tag.
    fn layout_feature(&self, table: LayoutTable, index: u32) -> Option<(Tag, Feature<'a>)> {
        let features = self.shaping_layout(table)?.feature_list().ok().flatten()?;
        let index = usize::try_from(index).ok()?;
        Some((
            features.tag(index)?,
            features.feature(index).ok().flatten()?,
        ))
    }

    /// Lookup `index` of a shaping table.
    pub(crate) fn layout_lookup(&self, table: LayoutTable, index: u32) -> Option<Lookup<'a>> {
        self.shaping_layout(table)?
            .lookup_list()
            .ok()
            .flatten()?
            .lookup(usize::try_from(index).ok()?)
            .ok()
            .flatten()
    }

    /// The GPOS `size` values (`hb_ot_layout_get_size_params`): those of
    /// the first `size` feature whose FeatureParams pass HarfBuzz's check
    /// and have a design size; `None` when there is none.
    pub fn size_params(&self) -> Option<SizeParams> {
        let features = self
            .shaping_layout(LayoutTable::Gpos)?
            .feature_list()
            .ok()
            .flatten()?;
        let size = Tag::new(b"size");
        (0..features.len())
            .filter(|&i| features.tag(i) == Some(size))
            .filter_map(|i| features.feature(i).ok().flatten())
            .filter_map(|feature| feature_params(&feature).and_then(size_values))
            .find(|params| params.design_size != 0)
    }

    /// The `name` IDs of an `ssXX` or `cvXX` feature of GSUB or GPOS
    /// (`hb_ot_layout_feature_get_name_ids`); `None` for another tag, a
    /// feature without FeatureParams and an index past the features.
    pub fn feature_name_ids(&self, table: LayoutTable, index: u32) -> Option<FeatureNameIds> {
        let (tag, feature) = self.layout_feature(table, index)?;
        let params = feature_params(&feature)?;
        let u16_at = |at| sofel_read::be::u16_at(params, at);
        match tag.0 {
            [b's', b's', _, _] => Some(FeatureNameIds {
                label: Some(u16_at(2)?),
                ..FeatureNameIds::default()
            }),
            [b'c', b'v', _, _] => Some(FeatureNameIds {
                label: Some(u16_at(2)?),
                tooltip: Some(u16_at(4)?),
                sample: Some(u16_at(6)?),
                num_named_parameters: u16_at(8)?,
                first_param_label: Some(u16_at(10)?),
            }),
            _ => None,
        }
    }

    /// Copy a page of the characters of a `cvXX` feature of GSUB or GPOS
    /// (`hb_ot_layout_feature_get_characters`). The 24-bit values are
    /// returned as stored, Unicode scalar values or not. Returns
    /// `(written, total)`; empty for other features.
    pub fn feature_characters(
        &self,
        table: LayoutTable,
        index: u32,
        start: u32,
        out: &mut [u32],
    ) -> (usize, usize) {
        let Some(chars) = self
            .layout_feature(table, index)
            .filter(|(tag, _)| matches!(tag.0, [b'c', b'v', _, _]))
            .and_then(|(_, feature)| feature_params(&feature))
        else {
            return (0, 0);
        };
        let count = sofel_read::be::u16_at(chars, 12).map_or(0, usize::from);
        page(count, start, out, |i| {
            sofel_read::be::u24_at(chars, i.checked_mul(3)?.checked_add(14)?)
        })
    }

    /// The GDEF table shaping uses: accepted by the shaping-time check
    /// and not on HarfBuzz's blocklist.
    pub(crate) fn shaping_gdef(&self) -> Option<Gdef<'a>> {
        let len = |t: &[u8; 4]| self.table(Tag::new(t)).map_or(0, <[u8]>::len);
        self.shaping_table(gdef::TAG)
            .filter(|data| !gdef::is_blocklisted(data.len(), len(b"GSUB"), len(b"GPOS")))
            .and_then(|data| Gdef::new(data).ok())
    }

    fn glyph_class_def(&self) -> Option<ClassDef<'a>> {
        self.shaping_gdef()?.glyph_class_def().ok().flatten()
    }

    /// The GDEF GlyphClassDef class of `glyph`
    /// (`hb_ot_layout_get_glyph_class`); [`GlyphClass::UNCLASSIFIED`]
    /// without a GDEF table shaping uses.
    pub fn glyph_class(&self, glyph: GlyphId) -> GlyphClass {
        GlyphClass(
            self.glyph_class_def()
                .map_or(0, |c| u16::try_from(c.get(glyph)).unwrap_or(u16::MAX)),
        )
    }

    /// The glyphs the GDEF GlyphClassDef lists with `class`
    /// (`hb_ot_layout_get_glyphs_in_class`), as ascending ranges that
    /// neither overlap nor touch. Glyphs the ClassDef does not list are
    /// not in class 0 here. As in HarfBuzz, a range record whose first
    /// glyph is past its last ends the collection.
    pub fn glyphs_in_class(
        &self,
        class: GlyphClass,
    ) -> impl Iterator<Item = RangeInclusive<GlyphId>> + use<> {
        let class = u32::from(class.0);
        let mut ranges: Vec<(u32, u32)> = match self.glyph_class_def() {
            Some(c) if matches!(c.format(), 1 | 3) => (0..c.num_records())
                .filter(|&i| c.class_value(i) == Some(class))
                .filter_map(|i| {
                    let g = c.start_glyph().0.checked_add(u32::try_from(i).ok()?)?;
                    Some((g, g))
                })
                .collect(),
            Some(c) => (0..c.num_records())
                .filter_map(|i| c.range(i))
                .filter(|&(_, _, value)| value == class)
                .map_while(|(first, last, _)| (first <= last).then_some((first.0, last.0)))
                .collect(),
            None => Vec::new(),
        };
        ranges.sort_unstable();
        let merged = ranges
            .into_iter()
            .fold(Vec::new(), |mut acc: Vec<(u32, u32)>, (a, b)| {
                match acc.last_mut() {
                    Some(last) if a <= last.1.saturating_add(1) => last.1 = last.1.max(b),
                    _ => acc.push((a, b)),
                }
                acc
            });
        merged.into_iter().map(|(a, b)| GlyphId(a)..=GlyphId(b))
    }

    /// Copy a page of the contour point indices of `glyph` in the GDEF
    /// AttachList (`hb_ot_layout_get_attach_points`). Returns
    /// `(written, total)`; empty for a glyph the list does not cover.
    pub fn attach_points(&self, glyph: GlyphId, start: u32, out: &mut [u16]) -> (usize, usize) {
        self.shaping_gdef()
            .and_then(|g| g.attach_list().ok().flatten())
            .and_then(|list| list.points_of(glyph).ok().flatten())
            .map_or((0, 0), |points| {
                page(points.len(), start, out, |i| points.get(i))
            })
    }

    /// Copy a page of the alternates of `glyph` in GSUB lookup `lookup`
    /// (`hb_ot_layout_lookup_get_glyph_alternates`), from the first
    /// Single or Alternate subtable (through extensions) that covers it.
    ///
    /// As in HarfBuzz, a Single subtable gives its substitute whatever
    /// `start` is, when `out` is not empty, with a total of 1; and after
    /// a Single subtable that does not cover the glyph, nothing is
    /// written, only the total. Returns `(written, total)`; empty for a
    /// lookup past the lookups and for other lookup types.
    pub fn glyph_alternates(
        &self,
        lookup: u32,
        glyph: GlyphId,
        start: u32,
        out: &mut [GlyphId],
    ) -> (usize, usize) {
        let Some(lookup) = self.layout_lookup(LayoutTable::Gsub, lookup) else {
            return (0, 0);
        };
        // HarfBuzz's `*alternate_count`: the capacity, set to 0 by a
        // Single subtable that does not cover the glyph.
        let mut capacity = out.len();
        for i in 0..lookup.num_subtables() {
            let single = |coverage: sofel_read::layout::Coverage<'_>,
                          substitute: &dyn Fn(u32) -> u32|
             -> Option<u32> { coverage.get(glyph).map(substitute) };
            let found = match gsub::subtable(&lookup, i) {
                Ok(SubstSubtable::SingleDelta {
                    coverage,
                    delta,
                    mask,
                }) => Some(single(coverage, &|_| glyph.0.wrapping_add(delta) & mask)),
                Ok(SubstSubtable::SingleList {
                    coverage,
                    substitutes,
                }) => Some(single(coverage, &|index| {
                    substitutes
                        .get(sofel_read::be::to_usize(index))
                        .unwrap_or(0)
                })),
                Ok(SubstSubtable::Alternate {
                    coverage,
                    alternate_sets,
                }) => {
                    let set = coverage.get(glyph).and_then(|index| {
                        alternate_sets
                            .get(sofel_read::be::to_usize(index))
                            .ok()
                            .flatten()
                    });
                    match set.filter(|set| !set.is_empty()) {
                        Some(set) => {
                            let end = capacity.min(out.len());
                            return page(
                                set.len(),
                                start,
                                out.get_mut(..end).unwrap_or_default(),
                                |k| set.get(k).map(GlyphId),
                            );
                        }
                        None => None,
                    }
                }
                _ => None,
            };
            match found {
                Some(Some(substitute)) => {
                    return match out.first_mut().filter(|_| capacity > 0) {
                        Some(dest) => {
                            *dest = GlyphId(substitute);
                            (1, 1)
                        }
                        None => (0, 1),
                    };
                }
                Some(None) => capacity = 0,
                None => {}
            }
        }
        (0, 0)
    }

    /// The `feat` table HarfBuzz keeps.
    fn feat(&self) -> Option<Feat<'a>> {
        self.table(Tag::new(b"feat")).and_then(Feat::new)
    }

    /// Copy a page of the `feat` feature types in record order
    /// (`hb_aat_layout_get_feature_types`). Returns `(written, total)`.
    pub fn aat_feature_types(&self, start: u32, out: &mut [u16]) -> (usize, usize) {
        self.feat().map_or((0, 0), |feat| {
            page(feat.len(), start, out, |i| {
                feat.get(i).map(|f| f.feature_type())
            })
        })
    }

    /// The `name` ID of a `feat` feature type
    /// (`hb_aat_layout_feature_type_get_name_id`), its 16 bits as stored
    /// (HarfBuzz sign-extends values from 0x8000); 0 for a type the table
    /// does not have.
    pub fn aat_feature_name_id(&self, feature_type: u16) -> u16 {
        self.feat()
            .and_then(|feat| feat.find(feature_type))
            .map_or(0, |f| f.name_index())
    }

    /// Copy a page of the settings of a `feat` feature type
    /// (`hb_aat_layout_feature_type_get_selector_infos`); empty for a
    /// type the table does not have.
    pub fn aat_feature_selectors(
        &self,
        feature_type: u16,
        start: u32,
        out: &mut [AatSelector],
    ) -> AatSelectors {
        let Some(name) = self.feat().and_then(|feat| feat.find(feature_type)) else {
            return AatSelectors::default();
        };
        let default_index = name.default_index();
        // HarfBuzz's default selector: the value of the default setting
        // of an exclusive type. Its Null setting past the settings has
        // the value 0xFFFF, which is also its invalid selector, the one
        // of a type that is not exclusive: then each setting is turned
        // off with its value plus 1.
        let default = default_index.map_or(0xFFFF, |i| {
            name.setting(usize::from(i))
                .map_or(0xFFFF, |(value, _)| value)
        });
        let (written, total) = page(name.len(), start, out, |i| {
            name.setting(i).map(|(value, name_id)| AatSelector {
                name_id,
                enable: value,
                disable: if default == 0xFFFF {
                    value.wrapping_add(1)
                } else {
                    default
                },
            })
        });
        AatSelectors {
            written,
            total,
            default_index,
        }
    }
}
