//! Variable-font coordinates and variation arithmetic (ADR 0027, ADR 0030).

mod cff2;
pub use cff2::{BlendError, BlendScalars};
#[cfg(test)]
mod generated_stores;
pub mod gvar;

use alloc::vec::Vec;
use alloc::{format, string::String};
use sofel_geom::float::{hb_clamp_to_i32, hb_roundf32, i32_to_f32};
use sofel_geom::{div_fix, mul_div, mul_fix};
use sofel_read::item_variation::{ItemVariationData, ItemVariationStore, Region};
use sofel_read::sfnt::Sfnt;
use sofel_read::{
    Fixed, GlyphId, ReadError, Tag,
    avar::{Avar, SegmentMap},
    base::{Base, BaseCoord},
    colr::Colr,
    delta_set_index_map::DeltaSetIndexMap,
    fvar::{Fvar, InstanceRecord},
    gdef::Gdef,
    gvar::{self as read_gvar, Gvar},
    hvar::{Hvar, Vvar},
    mvar::Mvar,
};

use crate::{Cff, Direction, Font, FontExtents, GlyphExtents, HbScale, MetricsTag};

/// ItemVariationStore belonging to a variable font table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreKind {
    /// Horizontal metrics.
    Hvar,
    /// Vertical metrics.
    Vvar,
    /// Metric values.
    Mvar,
    /// GDEF variation devices.
    Gdef,
    /// BASE variation devices.
    Base,
    /// COLR paint parameters.
    Colr,
    /// CFF2 blend values.
    Cff2,
}

impl StoreKind {
    const ALL: [Self; STORE_COUNT] = [
        Self::Hvar,
        Self::Vvar,
        Self::Mvar,
        Self::Gdef,
        Self::Base,
        Self::Colr,
        Self::Cff2,
    ];
    const fn index(self) -> usize {
        self as usize
    }
    const fn mask(self) -> u8 {
        1u8.wrapping_shl(self as u32)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PreparedItemData<'data> {
    rows: &'data [u8],
    row_size: u32,
    item_count: u16,
    region_index_count: u16,
}

impl<'data> PreparedItemData<'data> {
    pub(crate) fn from_data(data: &ItemVariationData<'data>) -> Option<Self> {
        let (row_size, _, _) = data.row_layout()?;
        Some(Self {
            rows: data.rows(),
            row_size,
            item_count: data.item_count,
            region_index_count: data.region_index_count(),
        })
    }

    #[inline]
    pub(crate) fn row(&self, inner: u16) -> Option<&'data [u8]> {
        if inner >= self.item_count || self.region_index_count == 0 {
            return None;
        }
        let row_size = usize::try_from(self.row_size).ok()?;
        let row_at = usize::from(inner).checked_mul(row_size)?;
        self.rows.get(row_at..row_at.checked_add(row_size)?)
    }
}

/// Pre-opened `HVAR` table metadata and the first delta data borrowed from [`Font`].
#[derive(Clone, Copy, Debug)]
pub struct PreparedHvar<'data> {
    table_bytes: &'data [u8],
    advance_map: Option<DeltaSetIndexMap<'data>>,
    advance_map_ok: bool,
    store: Option<ItemVariationStore<'data>>,
    /// The first subtables.
    outers: [Option<PreparedItemData<'data>>; 4],
}

impl<'data> PreparedHvar<'data> {
    fn open(table_bytes: &'data [u8]) -> Option<Self> {
        let hvar = Hvar::new(table_bytes).ok()?;
        let (advance_map, advance_map_ok) = match hvar.advance_map() {
            Ok(map) => (map, true),
            Err(_) => (None, false),
        };
        let store = hvar.store().ok();
        let outers = [0, 1, 2, 3].map(|outer| {
            store
                .and_then(|s| s.item_data(outer))
                .and_then(|d| PreparedItemData::from_data(&d))
        });
        Some(Self {
            table_bytes,
            advance_map,
            advance_map_ok,
            store,
            outers,
        })
    }

    #[inline]
    pub(crate) fn item_data(&self, outer: u16) -> Option<PreparedItemData<'data>> {
        if let Some(data) = self.outers.get(usize::from(outer)) {
            return *data;
        }
        let data = self.store?.item_data(outer)?;
        PreparedItemData::from_data(&data)
    }

    #[inline]
    fn advance_index(&self, glyph: GlyphId) -> Option<(u16, u16)> {
        if !self.advance_map_ok {
            return None;
        }
        match self.advance_map {
            Some(map) => Some(map.map_pair(glyph.0)),
            None => u16::try_from(glyph.0).ok().map(|inner| (0, inner)),
        }
    }
}

#[inline]
fn resolve_map_pair(
    map: Result<Option<DeltaSetIndexMap<'_>>, ReadError>,
    glyph: GlyphId,
) -> Option<(u16, u16)> {
    match map {
        Ok(Some(map)) => Some(map.map_pair(glyph.0)),
        Ok(None) => u16::try_from(glyph.0).ok().map(|inner| (0, inner)),
        Err(_) => None,
    }
}

/// Pre-opened `VVAR` table metadata and `outer == 0` delta data borrowed from [`Font`].
#[derive(Clone, Copy, Debug)]
pub struct PreparedVvar<'data> {
    table_bytes: &'data [u8],
    advance_map: Option<DeltaSetIndexMap<'data>>,
    advance_map_ok: bool,
    vorg_map: Option<DeltaSetIndexMap<'data>>,
    store: Option<ItemVariationStore<'data>>,
    outer0: Option<PreparedItemData<'data>>,
}

impl<'data> PreparedVvar<'data> {
    fn open(table_bytes: &'data [u8]) -> Option<Self> {
        let vvar = Vvar::new(table_bytes).ok()?;
        let (advance_map, advance_map_ok) = match vvar.advance_map() {
            Ok(map) => (map, true),
            Err(_) => (None, false),
        };
        let vorg_map = vvar.vorg_map().ok().flatten();
        let store = vvar.store().ok();
        let outer0 = store
            .and_then(|s| s.item_data(0))
            .and_then(|d| PreparedItemData::from_data(&d));
        Some(Self {
            table_bytes,
            advance_map,
            advance_map_ok,
            vorg_map,
            store,
            outer0,
        })
    }

    #[inline]
    pub(crate) fn item_data(&self, outer: u16) -> Option<PreparedItemData<'data>> {
        if outer == 0 {
            return self.outer0;
        }
        let data = self.store?.item_data(outer)?;
        PreparedItemData::from_data(&data)
    }

    #[inline]
    fn advance_index(&self, glyph: GlyphId) -> Option<(u16, u16)> {
        if !self.advance_map_ok {
            return None;
        }
        match self.advance_map {
            Some(map) => Some(map.map_pair(glyph.0)),
            None => u16::try_from(glyph.0).ok().map(|inner| (0, inner)),
        }
    }
}

/// Pre-opened metric and glyph variation tables borrowed from [`Font`].
#[derive(Clone, Copy, Debug, Default)]
pub struct VarTables<'data> {
    pub(crate) has_fvar: bool,
    pub(crate) has_hvar_table: bool,
    pub(crate) has_vvar_table: bool,
    pub(crate) has_mvar: bool,
    pub(crate) hvar: Option<PreparedHvar<'data>>,
    pub(crate) vvar: Option<PreparedVvar<'data>>,
    pub(crate) gvar: Option<Gvar<'data>>,
}

impl<'data> VarTables<'data> {
    pub(crate) fn open(sfnt: &Sfnt<'data>, wide_glyf: bool) -> Self {
        let hvar_bytes = sfnt.table(Tag::new(b"HVAR"));
        let vvar_bytes = sfnt.table(Tag::new(b"VVAR"));
        let has_mvar = sfnt.table(Tag::new(b"MVAR")).is_some();
        let gvar_tag = if wide_glyf {
            read_gvar::GVAR_TAG
        } else {
            read_gvar::TAG
        };
        let gvar = sfnt
            .table(gvar_tag)
            .and_then(|bytes| Gvar::new(bytes, gvar_tag).ok());
        Self {
            has_fvar: true,
            has_hvar_table: hvar_bytes.is_some(),
            has_vvar_table: vvar_bytes.is_some(),
            has_mvar,
            hvar: hvar_bytes.and_then(PreparedHvar::open),
            vvar: vvar_bytes.and_then(PreparedVvar::open),
            gvar,
        }
    }

    /// Whether the font has an `fvar` table.
    #[inline]
    pub fn has_fvar(&self) -> bool {
        self.has_fvar
    }

    /// Whether the font contains a raw `HVAR` table.
    #[inline]
    pub fn has_hvar(&self) -> bool {
        self.has_hvar_table
    }

    /// Whether the font contains a raw `VVAR` table.
    #[inline]
    pub fn has_vvar(&self) -> bool {
        self.has_vvar_table
    }

    /// Whether the font contains a readable `gvar` or `GVAR` table.
    #[inline]
    pub fn has_gvar(&self) -> bool {
        self.gvar.is_some()
    }
}

fn variation_store<'a>(font: &Font<'a>, kind: StoreKind) -> Option<ItemVariationStore<'a>> {
    match kind {
        StoreKind::Hvar => {
            if let Some(hvar) = font.var_tables.hvar.as_ref() {
                return hvar.store;
            }
            if font.var_tables.has_fvar {
                return None;
            }
            font.table(Tag::new(b"HVAR"))
                .and_then(|d| Hvar::new(d).ok()?.store().ok())
        }
        StoreKind::Vvar => {
            if let Some(vvar) = font.var_tables.vvar.as_ref() {
                return vvar.store;
            }
            if font.var_tables.has_fvar {
                return None;
            }
            font.table(Tag::new(b"VVAR"))
                .and_then(|d| Vvar::new(d).ok()?.store().ok())
        }
        StoreKind::Mvar => font
            .table(Tag::new(b"MVAR"))
            .and_then(|d| Mvar::new(d).ok()?.store().ok()),
        StoreKind::Gdef => font
            .shaping_table(Tag::new(b"GDEF"))
            .and_then(|d| Gdef::new(d).ok()?.variation_store().ok().flatten()),
        StoreKind::Base => font
            .table(Tag::new(b"BASE"))
            .and_then(|d| Base::new(d).ok()?.variation_store().ok().flatten()),
        StoreKind::Colr => font
            .table(Tag::new(b"COLR"))
            .and_then(|d| Colr::new(d).ok()?.variation_store().ok().flatten()),
        StoreKind::Cff2 => Cff::new(font).ok()?.variation_store(),
    }
}

const STORE_COUNT: usize = 7;

/// One HarfBuzz-style design-space axis setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Variation {
    /// Four-byte axis tag.
    pub tag: Tag,
    /// Design-space value.
    pub value: f32,
}

/// HarfBuzz's information for one design axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VarAxisInfo {
    /// Zero-based axis index.
    pub index: u32,
    /// Axis tag.
    pub tag: Tag,
    /// Axis name ID.
    pub name_id: u16,
    /// Whether the axis is hidden in a user interface.
    pub hidden: bool,
    /// Ordered minimum design value.
    pub min: f32,
    /// Default design value.
    pub default: f32,
    /// Ordered maximum design value.
    pub max: f32,
}

/// HarfBuzz's information for one fvar named instance.
#[derive(Clone, Copy, Debug)]
pub struct NamedInstanceInfo<'a> {
    /// Subfamily name ID.
    pub subfamily_name_id: u16,
    /// PostScript name ID, when present in the fvar record.
    pub postscript_name_id: Option<u16>,
    record: InstanceRecord<'a>,
}

impl NamedInstanceInfo<'_> {
    /// Design coordinates in fvar axis order.
    pub fn design_coords(&self) -> impl Iterator<Item = f32> + '_ {
        (0..self.record.num_coordinates())
            .filter_map(|i| self.record.coordinate(i).map(fixed_to_f32))
    }
}

/// FreeType's information for one design axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FtAxisInfo {
    /// Axis tag.
    pub tag: Tag,
    /// Raw axis name ID.
    pub name_id: u16,
    /// `FT_Get_Var_Axis_Flags` value.
    pub flags: u16,
    /// Minimum design value in 16.16.
    pub min: Fixed,
    /// Default design value in 16.16.
    pub default: Fixed,
    /// Maximum design value in 16.16.
    pub max: Fixed,
}

/// FreeType's information for one named style.
#[derive(Clone, Copy, Debug)]
pub struct FtNamedStyle<'a> {
    /// Subfamily string ID.
    pub strid: u16,
    /// PostScript string ID, or 0xFFFF when absent from fvar.
    pub psid: u16,
    fvar: Fvar<'a>,
    record: Option<InstanceRecord<'a>>,
    zero_coords: bool,
}

impl FtNamedStyle<'_> {
    /// Design coordinates in fvar axis order, in 16.16.
    pub fn design_coords(&self) -> impl Iterator<Item = Fixed> + '_ {
        (0..self.fvar.axis_count()).filter_map(|i| {
            if self.zero_coords {
                return Some(Fixed(0));
            }
            self.record
                .and_then(|record| record.coordinate(i))
                .or_else(|| self.fvar.axis(i).map(|axis| axis.default))
        })
    }
}

/// A zero-copy view corresponding to FreeType's `FT_MM_Var`.
#[derive(Clone, Copy, Debug)]
pub struct FtMmVar<'a> {
    fvar: Fvar<'a>,
    synthetic: bool,
    synthetic_strid: u16,
    synthetic_psid: u16,
}

impl<'a> FtMmVar<'a> {
    /// FreeType axes, including its invalid-range collapse.
    pub fn axes(&self) -> impl Iterator<Item = FtAxisInfo> + '_ {
        self.fvar.axes().map(|axis| {
            let (min, max) = if axis.min.0 > axis.default.0 || axis.default.0 > axis.max.0 {
                (axis.default, axis.default)
            } else {
                (axis.min, axis.max)
            };
            FtAxisInfo {
                tag: axis.tag,
                name_id: axis.name_id,
                flags: axis.flags,
                min,
                default: axis.default,
                max,
            }
        })
    }

    /// FreeType named styles, including a valid synthesized default style.
    pub fn named_styles(&self) -> impl Iterator<Item = FtNamedStyle<'a>> + '_ {
        let count = self
            .fvar
            .instance_count()
            .saturating_add(usize::from(self.synthetic));
        (0..count).map(move |i| {
            if let Some(record) = self.fvar.instance(i) {
                FtNamedStyle {
                    strid: record.subfamily_name_id,
                    psid: record.postscript_name_id.unwrap_or(0xFFFF),
                    fvar: self.fvar,
                    record: Some(record),
                    zero_coords: false,
                }
            } else {
                FtNamedStyle {
                    strid: self.synthetic_strid,
                    psid: self.synthetic_psid,
                    fvar: self.fvar,
                    record: None,
                    zero_coords: self.synthetic_strid == 0,
                }
            }
        })
    }

    /// One-based index from `FT_Get_Default_Named_Instance`.
    pub fn default_named_instance(&self) -> Option<u16> {
        for index in 0..self.fvar.instance_count() {
            let Some(record) = self.fvar.instance(index) else {
                continue;
            };
            if (0..self.fvar.axis_count())
                .all(|axis| self.fvar.axis(axis).map(|a| a.default) == record.coordinate(axis))
            {
                return u16::try_from(index.saturating_add(1)).ok();
            }
        }
        self.synthetic
            .then(|| self.fvar.instance_count().saturating_add(1))
            .and_then(|index| u16::try_from(index).ok())
    }
}

fn ft_has_name_id(font: &Font<'_>, name_id: u16) -> bool {
    (0..font.sfnt_name_count())
        .filter_map(|index| font.sfnt_name(index))
        .any(|record| {
            record.name_id == name_id
                && ((record.platform_id == 3 && matches!(record.encoding_id, 0 | 1))
                    || (record.platform_id == 1 && record.encoding_id == 0))
        })
}

fn name_string(font: &Font<'_>, name_id: u16) -> Option<String> {
    let len = font.name_utf8(name_id, None, &mut []).total;
    if len == 0 {
        return None;
    }
    let mut bytes = alloc::vec![0; len.saturating_add(1)];
    let written = font.name_utf8(name_id, None, &mut bytes).written;
    bytes.truncate(written);
    String::from_utf8(bytes).ok()
}

fn write_name(name: &str, out: &mut [u8]) -> usize {
    let bytes = name.as_bytes();
    let copied = out.len().min(bytes.len());
    if let (Some(dest), Some(src)) = (out.get_mut(..copied), bytes.get(..copied)) {
        dest.copy_from_slice(src);
    }
    bytes.len()
}

/// FreeType's `fixed2float` shortest decimal for a 16.16 design value.
fn ft_fixed_to_short_decimal(value: Fixed) -> String {
    if value.0 == 0 {
        return String::from("0");
    }
    let mut result = String::new();
    if value.0 < 0 {
        result.push('-');
    }
    let absolute = value.0.unsigned_abs();
    let integer = absolute >> 16;
    if integer != 0 {
        result.push_str(&format!("{integer}"));
    }
    let fraction = absolute & 0xFFFF;
    if fraction == 0 {
        return result;
    }
    result.push('.');
    let mut remaining = fraction.saturating_mul(10).saturating_add(5);
    let mut digits = [0u8; 5];
    let mut count = 0usize;
    for digit in &mut digits {
        *digit = b'0'.saturating_add(u8::try_from(remaining >> 16).unwrap_or(0));
        count = count.saturating_add(1);
        let remainder = remaining & 0xFFFF;
        if remainder == 0 {
            break;
        }
        remaining = remainder.saturating_mul(10);
    }
    if count == 5
        && let Some(last) = digits.get_mut(4)
        && ((remaining < 344_800 && *last == b'1')
            || (remaining == 172_320 && *last & 1 != 0)
            || (remaining < 172_320 && *last != b'0'))
    {
        *last = last.saturating_sub(1);
    }
    while count > 0 && digits.get(count.saturating_sub(1)) == Some(&b'0') {
        count = count.saturating_sub(1);
    }
    for digit in digits.iter().take(count) {
        result.push(char::from(*digit));
    }
    result
}

#[allow(clippy::indexing_slicing)] // Fixed four-word MurmurHash3 state follows FreeType.
fn ft_ps_hash(data: &[u8]) -> [u32; 4] {
    const C1: u32 = 0x239b_961b;
    const C2: u32 = 0xab0e_9789;
    const C3: u32 = 0x38b3_4ae5;
    const C4: u32 = 0xa1e3_8b93;
    let word = |bytes: &[u8], offset: usize| {
        u32::from_le_bytes(core::array::from_fn(|i| {
            bytes.get(offset.saturating_add(i)).copied().unwrap_or(0)
        }))
    };
    let mut hash = [123_456_789u32; 4];
    let (chunks, tail) = data.as_chunks::<16>();
    for block in chunks {
        let (mut k1, mut k2, mut k3, mut k4) = (
            word(block, 0),
            word(block, 4),
            word(block, 8),
            word(block, 12),
        );
        k1 = k1.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);
        hash[0] ^= k1;
        hash[0] = hash[0]
            .rotate_left(19)
            .wrapping_add(hash[1])
            .wrapping_mul(5)
            .wrapping_add(0x561c_cd1b);
        k2 = k2.wrapping_mul(C2).rotate_left(16).wrapping_mul(C3);
        hash[1] ^= k2;
        hash[1] = hash[1]
            .rotate_left(17)
            .wrapping_add(hash[2])
            .wrapping_mul(5)
            .wrapping_add(0x0bca_a747);
        k3 = k3.wrapping_mul(C3).rotate_left(17).wrapping_mul(C4);
        hash[2] ^= k3;
        hash[2] = hash[2]
            .rotate_left(15)
            .wrapping_add(hash[3])
            .wrapping_mul(5)
            .wrapping_add(0x96cd_1c35);
        k4 = k4.wrapping_mul(C4).rotate_left(18).wrapping_mul(C1);
        hash[3] ^= k4;
        hash[3] = hash[3]
            .rotate_left(13)
            .wrapping_add(hash[0])
            .wrapping_mul(5)
            .wrapping_add(0x32ac_3b17);
    }
    if !tail.is_empty() {
        hash[0] ^= word(tail, 0)
            .wrapping_mul(C1)
            .rotate_left(15)
            .wrapping_mul(C2);
    }
    if tail.len() > 4 {
        hash[1] ^= word(tail, 4)
            .wrapping_mul(C2)
            .rotate_left(16)
            .wrapping_mul(C3);
    }
    if tail.len() > 8 {
        hash[2] ^= word(tail, 8)
            .wrapping_mul(C3)
            .rotate_left(17)
            .wrapping_mul(C4);
    }
    if tail.len() > 12 {
        hash[3] ^= word(tail, 12)
            .wrapping_mul(C4)
            .rotate_left(18)
            .wrapping_mul(C1);
    }
    let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
    for h in &mut hash {
        *h ^= length;
    }
    hash[0] = hash[0]
        .wrapping_add(hash[1])
        .wrapping_add(hash[2])
        .wrapping_add(hash[3]);
    for index in 1..4 {
        hash[index] = hash[index].wrapping_add(hash[0]);
    }
    for h in &mut hash {
        *h = ft_fmix32(*h);
    }
    hash[0] = hash[0]
        .wrapping_add(hash[1])
        .wrapping_add(hash[2])
        .wrapping_add(hash[3]);
    for index in 1..4 {
        hash[index] = hash[index].wrapping_add(hash[0]);
    }
    hash
}

fn ft_fmix32(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x85eb_ca6b);
    value ^= value >> 13;
    value = value.wrapping_mul(0xc2b2_ae35);
    value ^= value >> 16;
    value
}

impl<'data> Font<'data> {
    /// Axis information in HarfBuzz's order.
    pub fn var_axes(&self) -> impl Iterator<Item = VarAxisInfo> + '_ {
        let fvar = self
            .table(Tag::new(b"fvar"))
            .and_then(|d| Fvar::new(d).ok());
        let count = fvar.map_or(0, |view| view.axis_count());
        (0..count).filter_map(move |index| {
            let axis = fvar?.axis(index)?;
            let (min, default, max) = axis.ordered();
            Some(VarAxisInfo {
                index: u32::try_from(index).unwrap_or(u32::MAX),
                tag: axis.tag,
                name_id: axis.name_id,
                hidden: axis.is_hidden(),
                min: fixed_to_f32(min),
                default: fixed_to_f32(default),
                max: fixed_to_f32(max),
            })
        })
    }

    /// Find the first axis with this tag, as HarfBuzz does.
    pub fn find_var_axis(&self, tag: Tag) -> Option<VarAxisInfo> {
        self.var_axes().find(|axis| axis.tag == tag)
    }

    /// Named instances stored in fvar, excluding FreeType's synthetic style.
    pub fn named_instances(&self) -> impl Iterator<Item = NamedInstanceInfo<'data>> + '_ {
        let fvar = self
            .table(Tag::new(b"fvar"))
            .and_then(|d| Fvar::new(d).ok());
        let count = fvar.map_or(0, |view| view.instance_count());
        (0..count).filter_map(move |index| {
            let record = fvar?.instance(index)?;
            Some(NamedInstanceInfo {
                subfamily_name_id: record.subfamily_name_id,
                postscript_name_id: record.postscript_name_id,
                record,
            })
        })
    }

    /// Strict FreeType MM Var view of a valid fvar table.
    pub fn ft_mm_var(&self) -> Option<FtMmVar<'data>> {
        let data = self.table(Tag::new(b"fvar"))?;
        if !data.starts_with(&[0, 1, 0, 0]) {
            return None;
        }
        let fvar = Fvar::new(data).ok()?;
        let axes = fvar.axis_count();
        if axes == 0 || axes > 0x3FFE || fvar.instance_count() > 0x7EFF {
            return None;
        }
        let short = axes.checked_mul(4)?.checked_add(4)?;
        if fvar.instance_size() != short && fvar.instance_size() != short.checked_add(2)? {
            return None;
        }
        let has_default = (0..fvar.instance_count()).any(|index| {
            fvar.instance(index).is_some_and(|record| {
                (0..axes).all(|axis| fvar.axis(axis).map(|a| a.default) == record.coordinate(axis))
            })
        });
        let synthetic_strid = if ft_has_name_id(self, 6) && ft_has_name_id(self, 17) {
            17
        } else if ft_has_name_id(self, 6) && ft_has_name_id(self, 2) {
            2
        } else {
            0
        };
        Some(FtMmVar {
            fvar,
            synthetic: !has_default,
            synthetic_strid,
            synthetic_psid: if synthetic_strid == 0 { 0 } else { 6 },
        })
    }

    /// One-based default named instance index reported by FreeType.
    pub fn ft_default_named_instance(&self) -> Option<u16> {
        self.ft_mm_var()?.default_named_instance()
    }
}

impl Variation {
    /// Parse a HarfBuzz or CSS font variation setting.
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        let (tag, rest) = if let Some(quote @ ('\'' | '"')) = input.chars().next() {
            let tail = input.get(1..)?;
            let end = tail.find(quote)?;
            if end != 4 {
                return None;
            }
            (tail.get(..end)?, tail.get(end.saturating_add(1)..)?)
        } else {
            let end = input
                .find(|c: char| c.is_ascii_whitespace() || c == '=')
                .unwrap_or(input.len());
            (input.get(..end)?, input.get(end..)?)
        };
        if tag.is_empty() || tag.len() > 4 || !tag.is_ascii() {
            return None;
        }
        let rest = rest.trim_start();
        let rest = rest.strip_prefix('=').unwrap_or(rest).trim();
        if rest.is_empty() {
            return None;
        }
        let value = rest.parse::<f64>().ok()?;
        let mut bytes = [b' '; 4];
        bytes.get_mut(..tag.len())?.copy_from_slice(tag.as_bytes());
        #[allow(clippy::cast_possible_truncation)]
        Some(Self {
            tag: Tag(bytes),
            value: value as f32,
        })
    }

    /// Format as `hb_variation_to_string` does, with six significant digits.
    pub fn format(&self) -> String {
        let end = self
            .tag
            .0
            .iter()
            .rposition(|b| *b != b' ')
            .map_or(0, |i| i.saturating_add(1));
        let name = core::str::from_utf8(self.tag.0.get(..end).unwrap_or(&[])).unwrap_or("????");
        format!("{name}={}", format_g6(self.value))
    }
}

fn format_g6(value: f32) -> String {
    if value.is_nan() {
        return String::from("nan");
    }
    if value == f32::INFINITY {
        return String::from("inf");
    }
    if value == f32::NEG_INFINITY {
        return String::from("-inf");
    }
    let scientific = format!("{:.5e}", f64::from(value));
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent = exponent.parse::<i32>().unwrap_or(0);
    if (-4..6).contains(&exponent) {
        let precision = usize::try_from(5i32.saturating_sub(exponent)).unwrap_or(0);
        let fixed = format!("{:.*}", precision, f64::from(value));
        if fixed.contains('.') {
            fixed.trim_end_matches('0').trim_end_matches('.').into()
        } else {
            fixed
        }
    } else {
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        format!(
            "{mantissa}e{}{:#02}",
            if exponent < 0 { '-' } else { '+' },
            exponent.unsigned_abs()
        )
    }
}

const INLINE_AXES: usize = 16;

#[derive(Clone, Debug)]
enum CoordBuf<T: Copy> {
    Inline { data: [T; INLINE_AXES], len: u8 },
    Heap(Vec<T>),
}

impl<T: Copy> CoordBuf<T> {
    const fn empty(zero: T) -> Self {
        Self::Inline {
            data: [zero; INLINE_AXES],
            len: 0,
        }
    }

    #[inline]
    fn from_fn(len: usize, zero: T, mut fill: impl FnMut(usize) -> T) -> Self {
        if len <= INLINE_AXES {
            let mut data = [zero; INLINE_AXES];
            for (i, slot) in data.iter_mut().take(len).enumerate() {
                *slot = fill(i);
            }
            #[allow(clippy::cast_possible_truncation)]
            let len = len as u8;
            return Self::Inline { data, len };
        }
        Self::Heap((0..len).map(fill).collect())
    }

    #[inline]
    fn as_slice(&self) -> &[T] {
        match self {
            Self::Inline { data, len } => data.get(..usize::from(*len)).unwrap_or(&[]),
            Self::Heap(vec) => vec.as_slice(),
        }
    }

    #[inline]
    fn as_mut_slice(&mut self) -> &mut [T] {
        match self {
            Self::Inline { data, len } => data.get_mut(..usize::from(*len)).unwrap_or(&mut []),
            Self::Heap(vec) => vec.as_mut_slice(),
        }
    }

    #[inline]
    fn push(&mut self, value: T) {
        match self {
            Self::Inline { data, len } => {
                let idx = usize::from(*len);
                if let Some(slot) = data.get_mut(idx) {
                    *slot = value;
                    *len = len.wrapping_add(1);
                } else {
                    let mut vec = Vec::with_capacity(INLINE_AXES.saturating_add(1));
                    vec.extend_from_slice(data);
                    vec.push(value);
                    *self = Self::Heap(vec);
                }
            }
            Self::Heap(vec) => vec.push(value),
        }
    }
}

impl<T: Copy> core::ops::Deref for CoordBuf<T> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        self.as_slice()
    }
}

impl<T: Copy> core::ops::DerefMut for CoordBuf<T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut [T] {
        self.as_mut_slice()
    }
}

impl<T: Copy + Default> FromIterator<T> for CoordBuf<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        let mut buf = Self::empty(T::default());
        for value in iter {
            buf.push(value);
        }
        buf
    }
}

impl<T: Copy + PartialEq> PartialEq for CoordBuf<T> {
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

/// A normalized location and its cached variation-region coefficients.
///
/// A location borrows the font bytes, so they must outlive it (ADR 0030 I03).
/// The font handle itself can be dropped first.
///
/// ```compile_fail,E0515
/// use sofel_font::{Font, var::Location};
/// fn invalid() -> Location<'static> {
///     let bytes = Vec::from([0u8; 64]);
///     let font = Font::new(&bytes, 0).unwrap();
///     Location::new(&font, None, &[])
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Location<'data> {
    hb_coords: CoordBuf<i32>,
    hb_design: CoordBuf<f32>,
    ft_coords: CoordBuf<Fixed>,
    ft_design: CoordBuf<Fixed>,
    named_instance: Option<u16>,
    hb_nonzero: bool,
    ft_default: bool,
    ft_coords_supplied: bool,
    ft_error: Option<FtLocationError>,
    source: Option<SourceFont<'data>>,
    hb_scalars: [Option<StoreScalars<f32>>; STORE_COUNT],
    ft_scalars: [Option<StoreScalars<i32>>; STORE_COUNT],
    gvar_hb: Vec<f32>,
    gvar_ft: Vec<i32>,
    prepared_stores: u8,
    gvar_prepared: bool,
}

impl Location<'static> {
    /// The static default location, usable with any font.
    #[inline]
    pub fn default_ref() -> &'static Self {
        static DEFAULT: Location<'static> = Location {
            hb_coords: CoordBuf::empty(0),
            hb_design: CoordBuf::empty(0.0),
            ft_coords: CoordBuf::empty(Fixed(0)),
            ft_design: CoordBuf::empty(Fixed(0)),
            named_instance: None,
            hb_nonzero: false,
            ft_default: true,
            ft_coords_supplied: false,
            ft_error: None,
            source: None,
            hb_scalars: [const { None }; STORE_COUNT],
            ft_scalars: [const { None }; STORE_COUNT],
            gvar_hb: Vec::new(),
            gvar_ft: Vec::new(),
            prepared_stores: 0,
            gvar_prepared: false,
        };
        &DEFAULT
    }
}

/// `hb_clamp_to_i32(hb_roundf32(v))`.
#[inline]
fn round_to_i32(v: f32) -> i32 {
    let half_up = f64::from(v) + 0.5;
    if half_up.abs() < 2_147_483_648.0 {
        // Truncated toward zero, and one less where that is not the floor.
        #[allow(clippy::cast_possible_truncation)]
        let i = half_up as i32;
        i.wrapping_sub(i32::from(f64::from(i) > half_up))
    } else {
        hb_clamp_to_i32(hb_roundf32(v))
    }
}

#[inline]
fn normalize_hb_axis(axis: sofel_read::fvar::VariationAxis, value: f32) -> i32 {
    if value == fixed_to_f32(axis.default) {
        return 0;
    }
    let (min, default, max) = axis.ordered();
    let normalized = normalize_axis_value(
        fixed_to_f32(min),
        fixed_to_f32(default),
        fixed_to_f32(max),
        value,
    );
    round_to_i32(normalized * 65536.0)
}

#[inline]
fn normalize_ft_axis(axis: sofel_read::fvar::VariationAxis, value: Fixed) -> Fixed {
    let normalized = if value.0 > axis.default.0 {
        if value.0 >= axis.max.0 {
            0x10000
        } else {
            div_fix(
                value.0.wrapping_sub(axis.default.0),
                axis.max.0.wrapping_sub(axis.default.0),
            )
        }
    } else if value.0 < axis.default.0 {
        if value.0 <= axis.min.0 {
            -0x10000
        } else {
            div_fix(
                value.0.wrapping_sub(axis.default.0),
                axis.default.0.wrapping_sub(axis.min.0),
            )
        }
    } else {
        0
    };
    Fixed(normalized)
}

impl<'data> Location<'data> {
    /// Set a named instance, then apply variations in input order.
    pub fn new(font: &Font<'data>, named_instance: Option<u16>, variations: &[Variation]) -> Self {
        let Some(fvar) = font
            .table(Tag::new(b"fvar"))
            .and_then(|d| Fvar::new(d).ok())
        else {
            let mut location =
                Self::from_coords(font, CoordBuf::empty(0), CoordBuf::empty(Fixed(0)), false);
            location.named_instance = named_instance;
            if named_instance.is_some() {
                location.ft_error = Some(FtLocationError::InvalidArgument);
            }
            return location;
        };
        if named_instance.is_none() && variations.len() <= 1 {
            let variation = variations.first().copied();
            let mut first = true;
            let mut design = CoordBuf::empty(0.0);
            let mut ft_design = CoordBuf::empty(Fixed(0));
            let mut hb_coords = CoordBuf::empty(0);
            let mut ft_coords = CoordBuf::empty(Fixed(0));
            for axis in fvar.axes() {
                let mut hb_val = fixed_to_f32(axis.default);
                let mut ft_val = axis.default;
                if let Some(var) = variation
                    && axis.tag == var.tag
                {
                    hb_val = var.value;
                    if core::mem::take(&mut first) {
                        ft_val = Fixed(hb_clamp_to_i32(f64::from(var.value * 65536.0)));
                    }
                }
                design.push(hb_val);
                ft_design.push(ft_val);
                hb_coords.push(normalize_hb_axis(axis, hb_val));
                ft_coords.push(normalize_ft_axis(axis, ft_val));
            }
            return Self::finish_design_location(
                font, &fvar, design, ft_design, hb_coords, ft_coords,
            );
        }
        let mut design = CoordBuf::empty(0.0);
        for axis in fvar.axes() {
            design.push(fixed_to_f32(axis.default));
        }
        let named = named_instance.and_then(|i| fvar.instance(usize::from(i)));
        let ft_style =
            named_instance.and_then(|i| font.ft_mm_var()?.named_styles().nth(usize::from(i)));
        let mut ft_design = if let Some(style) = ft_style {
            let mut buf = CoordBuf::empty(Fixed(0));
            for coord in style.design_coords() {
                buf.push(coord);
            }
            buf
        } else {
            let mut buf = CoordBuf::empty(Fixed(0));
            for axis in fvar.axes() {
                buf.push(axis.default);
            }
            buf
        };
        if let Some(record) = named {
            for (axis, value) in design.iter_mut().enumerate() {
                if let Some(coord) = record.coordinate(axis) {
                    *value = fixed_to_f32(coord);
                }
            }
        }
        for variation in variations {
            let mut first = true;
            for (index, (axis, value)) in fvar.axes().zip(design.iter_mut()).enumerate() {
                if axis.tag != variation.tag {
                    continue;
                }
                *value = variation.value;
                // FreeType sets the first axis of the tag only.
                if core::mem::take(&mut first)
                    && let Some(ft) = ft_design.get_mut(index)
                {
                    *ft = Fixed(hb_clamp_to_i32(f64::from(variation.value * 65536.0)));
                }
            }
        }
        let mut location = Self::design_location(font, &fvar, design, ft_design);
        location.named_instance = named_instance;
        location.ft_default = named_instance.is_none() && location.ft_default;
        if named_instance.is_some() && named.is_none() && ft_style.is_none() {
            location.ft_error = Some(FtLocationError::InvalidArgument);
        }
        location
    }

    /// Select one zero-based fvar named instance.
    pub fn named_instance(font: &Font<'data>, index: u16) -> Self {
        Self::new(font, Some(index), &[])
    }

    /// Set design coordinates as `hb_font_set_var_coords_design` and FreeType do.
    pub fn from_design(font: &Font<'data>, values: &[f32]) -> Self {
        let Some(fvar) = font
            .table(Tag::new(b"fvar"))
            .and_then(|d| Fvar::new(d).ok())
        else {
            return Self::from_coords(font, CoordBuf::empty(0), CoordBuf::empty(Fixed(0)), false);
        };
        let mut design = CoordBuf::empty(0.0);
        let mut ft_design = CoordBuf::empty(Fixed(0));
        for (i, axis) in fvar.axes().enumerate() {
            match values.get(i).copied() {
                Some(v) => {
                    design.push(v);
                    ft_design.push(Fixed(hb_clamp_to_i32(f64::from(v * 65536.0))));
                }
                None => {
                    design.push(fixed_to_f32(axis.default));
                    ft_design.push(axis.default);
                }
            }
        }
        Self::design_location(font, &fvar, design, ft_design)
    }

    /// The location at the design coordinates of HarfBuzz and FreeType, one
    /// for each axis.
    fn design_location(
        font: &Font<'data>,
        fvar: &Fvar<'_>,
        design: CoordBuf<f32>,
        ft_design: CoordBuf<Fixed>,
    ) -> Self {
        let mut hb_coords = CoordBuf::empty(0);
        let mut ft_coords = CoordBuf::empty(Fixed(0));
        for (axis, (&hb_val, &ft_val)) in fvar.axes().zip(design.iter().zip(ft_design.iter())) {
            hb_coords.push(normalize_hb_axis(axis, hb_val));
            ft_coords.push(normalize_ft_axis(axis, ft_val));
        }
        Self::finish_design_location(font, fvar, design, ft_design, hb_coords, ft_coords)
    }

    #[inline]
    fn finish_design_location(
        font: &Font<'data>,
        fvar: &Fvar<'_>,
        design: CoordBuf<f32>,
        mut ft_design: CoordBuf<Fixed>,
        mut hb_coords: CoordBuf<i32>,
        mut ft_coords: CoordBuf<Fixed>,
    ) -> Self {
        if let Some(avar) = font
            .table(Tag::new(b"avar"))
            .and_then(|d| Avar::new(d).ok())
        {
            let same_axes = avar.axis_count() == fvar.axis_count();
            for ((hb, ft), map) in hb_coords
                .iter_mut()
                .zip(ft_coords.iter_mut())
                .zip(avar.segment_maps())
            {
                let value = i32_to_f32(*hb) / 65536.0;
                *hb = round_to_i32(map_float(&map, value) * 65536.0);
                if same_axes {
                    *ft = Fixed(map_ft_avar(&map, ft.0));
                }
            }
            apply_avar2(&avar, &mut hb_coords, &mut ft_coords, same_axes);
        }
        for coord in &mut *hb_coords {
            *coord = coord.wrapping_add(2) >> 2;
        }
        let mut location = Self::from_coords(font, hb_coords, ft_coords, fvar.axis_count() != 0);
        // FT_Get_Var_Design_Coordinates returns axis defaults when avar
        // maps every supplied coordinate to zero (TT_Get_Var_Design).
        if location.ft_default {
            for (coord, axis) in ft_design.iter_mut().zip(fvar.axes()) {
                *coord = axis.default;
            }
        }
        location.hb_design = design;
        location.ft_design = ft_design;
        location
    }

    /// Set normalized 16.16 coordinates as `FT_Set_Var_Blend_Coordinates` does.
    pub fn from_normalized_16_16(font: &Font<'data>, values: &[Fixed]) -> Self {
        let axes = font
            .table(Tag::new(b"fvar"))
            .and_then(|d| Fvar::new(d).ok())
            .map_or(0, |f| f.axis_count());
        let ft_coords = CoordBuf::from_fn(axes, Fixed(0), |i| {
            values.get(i).copied().unwrap_or_default()
        });
        let hb_coords = CoordBuf::from_fn(axes, 0, |i| {
            ft_coords.get(i).map_or(0, |c| c.0.wrapping_add(2) >> 2)
        });
        let invalid = ft_coords
            .iter()
            .any(|c| !(-0x10000..=0x10000).contains(&c.0));
        let mut location = Self::from_coords(font, hb_coords, ft_coords, axes != 0);
        location.hb_design = CoordBuf::from_fn(axes, 0.0, |_| f32::NAN);
        location.ft_design = ft_to_design(font, &location.ft_coords);
        if invalid {
            location.ft_error = Some(FtLocationError::InvalidArgument);
        }
        location
    }

    /// Set normalized 2.14 coordinates as `hb_font_set_var_coords_normalized` does.
    pub fn from_normalized_2_14(font: &Font<'data>, values: &[i32]) -> Self {
        let axes = font
            .table(Tag::new(b"fvar"))
            .and_then(|d| Fvar::new(d).ok())
            .map_or(0, |f| f.axis_count());
        let hb_coords = CoordBuf::from_fn(axes, 0, |i| values.get(i).copied().unwrap_or(0));
        let invalid = hb_coords.iter().any(|c| !(-0x4000..=0x4000).contains(c));
        let ft_coords = CoordBuf::from_fn(axes, Fixed(0), |i| {
            Fixed(hb_coords.get(i).map_or(0, |c| c.saturating_mul(4)))
        });
        let mut location = Self::from_coords(font, hb_coords, ft_coords, axes != 0);
        location.hb_design = CoordBuf::from_fn(axes, 0.0, |_| f32::NAN);
        location.ft_design = ft_to_design(font, &location.ft_coords);
        if invalid {
            location.ft_error = Some(FtLocationError::InvalidArgument);
        }
        location
    }

    /// HarfBuzz 2.14 normalized coordinates.
    pub fn coords_normalized(&self) -> &[i32] {
        &self.hb_coords
    }
    /// HarfBuzz design coordinates.
    pub fn coords_design(&self) -> &[f32] {
        &self.hb_design
    }
    /// FreeType 16.16 normalized coordinates.
    pub fn ft_coords(&self) -> &[Fixed] {
        &self.ft_coords
    }
    /// FreeType design coordinates.
    pub fn ft_design_coords(&self) -> &[Fixed] {
        &self.ft_design
    }
    /// Selected named instance, if any.
    pub fn named_instance_index(&self) -> Option<u16> {
        self.named_instance
    }
    /// Whether HarfBuzz has any nonzero normalized coordinate.
    pub fn hb_nonzero(&self) -> bool {
        self.hb_nonzero
    }
    /// Whether FreeType treats this as the default instance.
    pub fn ft_default(&self) -> bool {
        self.ft_default
    }

    fn from_coords(
        font: &Font<'data>,
        hb_coords: CoordBuf<i32>,
        ft_coords: CoordBuf<Fixed>,
        supplied: bool,
    ) -> Self {
        let source = Some(SourceFont {
            data: font.sfnt.file(),
            face_index: font.face_index,
        });
        let hb_nonzero = hb_coords.iter().any(|c| *c != 0);
        let ft_default = ft_coords.iter().all(|c| c.0 == 0);
        Self {
            hb_coords,
            hb_design: CoordBuf::empty(0.0),
            ft_coords,
            ft_design: CoordBuf::empty(Fixed(0)),
            named_instance: None,
            hb_nonzero,
            ft_default,
            ft_coords_supplied: supplied,
            ft_error: None,
            source,
            hb_scalars: [const { None }; STORE_COUNT],
            ft_scalars: [const { None }; STORE_COUNT],
            gvar_hb: Vec::new(),
            gvar_ft: Vec::new(),
            prepared_stores: 0,
            gvar_prepared: false,
        }
    }

    fn matches_source(&self, font: &Font<'_>) -> bool {
        self.source
            .is_some_and(|source| source.matches(font.sfnt.file(), font.face_index))
    }

    /// Whether `kind`'s Variation Store scalars have been prepared for `font`.
    pub fn is_store_prepared(&self, font: &Font<'_>, kind: StoreKind) -> bool {
        self.matches_source(font) && (self.prepared_stores & kind.mask() != 0)
    }

    /// Whether shared `gvar` tuple scalars have been prepared for `font`.
    pub fn is_gvar_prepared(&self, font: &Font<'_>) -> bool {
        self.matches_source(font) && self.gvar_prepared
    }

    /// Clone this location's coordinates and state bound to `font` with empty caches.
    pub fn clone_for_font<'f>(&self, font: &Font<'f>) -> Location<'f> {
        Location {
            hb_coords: self.hb_coords.clone(),
            hb_design: self.hb_design.clone(),
            ft_coords: self.ft_coords.clone(),
            ft_design: self.ft_design.clone(),
            named_instance: self.named_instance,
            hb_nonzero: self.hb_nonzero,
            ft_default: self.ft_default,
            ft_coords_supplied: self.ft_coords_supplied,
            ft_error: self.ft_error,
            source: Some(SourceFont {
                data: font.sfnt.file(),
                face_index: font.face_index,
            }),
            hb_scalars: [const { None }; STORE_COUNT],
            ft_scalars: [const { None }; STORE_COUNT],
            gvar_hb: Vec::new(),
            gvar_ft: Vec::new(),
            prepared_stores: 0,
            gvar_prepared: false,
        }
    }

    fn prepare_store_with(
        &mut self,
        font: &Font<'_>,
        kind: StoreKind,
        store: Option<ItemVariationStore<'_>>,
    ) {
        if !self.matches_source(font) {
            return;
        }
        let mask = kind.mask();
        if self.prepared_stores & mask != 0 {
            return;
        }
        let index = kind.index();
        let (hb, ft) = if let Some(store) = store {
            (
                Some(StoreScalars::from_store::<HbF32>(
                    &store,
                    &self.hb_coords,
                    true,
                )),
                Some(StoreScalars::from_store::<Ft>(
                    &store,
                    &self.ft_coords,
                    self.ft_coords_supplied,
                )),
            )
        } else {
            (None, None)
        };
        if let Some(slot) = self.hb_scalars.get_mut(index) {
            *slot = hb;
        }
        if let Some(slot) = self.ft_scalars.get_mut(index) {
            *slot = ft;
        }
        self.prepared_stores |= mask;
    }

    /// Precompute region scalars for `kind` on `font`.
    /// Does nothing when already prepared for `kind` or when `font` is not this location's source.
    pub fn prepare_store(&mut self, font: &Font<'_>, kind: StoreKind) {
        if !self.matches_source(font) || self.prepared_stores & kind.mask() != 0 {
            return;
        }
        let store = variation_store(font, kind);
        self.prepare_store_with(font, kind, store);
    }

    /// Precompute `CFF2` region scalars from an already-parsed `Cff` table.
    pub fn prepare_cff2(&mut self, font: &Font<'_>, cff: &Cff<'_>) {
        if !self.matches_source(font) || self.prepared_stores & StoreKind::Cff2.mask() != 0 {
            return;
        }
        let store = cff.variation_store();
        self.prepare_store_with(font, StoreKind::Cff2, store);
    }

    /// Precompute shared `gvar` tuple scalars for `font`.
    /// Does nothing when already prepared or when `font` is not this location's source.
    pub fn prepare_gvar(&mut self, font: &Font<'_>) {
        if !self.matches_source(font) || self.gvar_prepared {
            return;
        }
        let gvar = gvar::table(font);
        self.gvar_hb = gvar
            .as_ref()
            .filter(|_| self.hb_nonzero)
            .map(|table| gvar::shared_hb(table, &self.hb_coords))
            .unwrap_or_default();
        self.gvar_ft = gvar
            .as_ref()
            .filter(|_| {
                self.ft_error.is_none()
                    && self.ft_coords_supplied
                    && self.ft_coords.iter().any(|coord| coord.0 != 0)
            })
            .map(|table| gvar::shared_ft_fixed(table, &self.ft_coords))
            .unwrap_or_default();
        self.gvar_prepared = true;
    }

    /// Precompute all Variation Store scalars (`HVAR`, `VVAR`, `MVAR`, `GDEF`,
    /// `BASE`, `COLR`, `CFF2`) and shared `gvar` tuple scalars for `font`.
    /// Does nothing when `font` is not this location's source.
    pub fn prepare(&mut self, font: &Font<'_>) {
        if !self.matches_source(font) {
            return;
        }
        for kind in StoreKind::ALL {
            self.prepare_store(font, kind);
        }
        self.prepare_gvar(font);
    }

    /// FreeType's coordinate-setting error, when that side rejected this location.
    pub fn ft_error(&self) -> Option<FtLocationError> {
        self.ft_error
    }
}

fn fixed_to_f32(value: Fixed) -> f32 {
    i32_to_f32(value.0) * (1.0 / 65536.0)
}

/// HarfBuzz's axis normalization with an ordered design-space range.
pub fn normalize_axis_value(min: f32, default: f32, max: f32, value: f32) -> f32 {
    let value = if value >= min { value } else { min };
    let value = if value <= max { value } else { max };
    if value == default {
        0.0
    } else if value < default {
        (value - default) / (default - min)
    } else {
        (value - default) / (max - default)
    }
}

/// Apply the avar version 2 store to segment-mapped 2.14 coordinates.
pub fn apply_avar2_2_14(avar: &Avar<'_>, coords: &mut [i32]) {
    let Some(store) = avar.variation_store().ok().flatten() else {
        return;
    };
    let map = avar.axis_index_map().ok().flatten();
    let scalars = StoreScalars::from_store::<HbF32>(&store, coords, true);
    for (axis, coord) in coords.iter_mut().enumerate() {
        let axis = u32::try_from(axis).unwrap_or(u32::MAX);
        let index = map.as_ref().map_or(axis, |m| m.map(axis));
        let outer = u16::try_from(index >> 16).unwrap_or(u16::MAX);
        let inner = u16::try_from(index & 0xffff).unwrap_or(u16::MAX);
        let delta = item_delta::<HbF32>(&store, &scalars, outer, inner);
        let delta = hb_clamp_to_i32(hb_roundf32(delta)).clamp(-32768, 32768);
        *coord = coord.saturating_add(delta).clamp(-16384, 16384);
    }
}

fn apply_avar2(avar: &Avar<'_>, hb: &mut [i32], ft: &mut [Fixed], ft_enabled: bool) {
    let Some(store) = avar.variation_store().ok().flatten() else {
        return;
    };
    let map = avar.axis_index_map().ok().flatten();
    let index = |axis: usize| {
        let axis = u32::try_from(axis).unwrap_or(u32::MAX);
        let value = map.as_ref().map_or(axis, |m| m.map(axis));
        (
            u16::try_from(value >> 16).unwrap_or(u16::MAX),
            u16::try_from(value & 0xffff).unwrap_or(u16::MAX),
        )
    };
    let hb_pre: Vec<i32> = hb
        .iter()
        .map(|c| hb_clamp_to_i32(hb_roundf32(i32_to_f32(*c) / 4.0)))
        .collect();
    let hb_live = OnTheFly::<HbF32>::new(&store, &hb_pre, true);
    let hb_new: Vec<i32> = hb
        .iter()
        .enumerate()
        .map(|(axis, old)| {
            let (outer, inner) = index(axis);
            let delta = item_delta::<HbF32>(&store, &hb_live, outer, inner);
            let rounded = hb_clamp_to_i32(hb_roundf32((delta * 4.0).clamp(-131072.0, 131072.0)));
            old.saturating_add(rounded).clamp(-65536, 65536)
        })
        .collect();
    hb.copy_from_slice(&hb_new);
    if ft_enabled {
        let ft_live = OnTheFly::<Ft>::new(&store, ft, true);
        let ft_new: Vec<Fixed> = ft
            .iter()
            .enumerate()
            .map(|(axis, old)| {
                let (outer, inner) = index(axis);
                let delta = item_delta::<Ft>(&store, &ft_live, outer, inner);
                Fixed(
                    old.0
                        .saturating_add(delta.saturating_mul(4))
                        .clamp(-65536, 65536),
                )
            })
            .collect();
        ft.copy_from_slice(&ft_new);
    }
}

/// HarfBuzz's `SegmentMaps::map_float`, including its duplicate endpoint rules.
pub fn map_float(map: &SegmentMap<'_>, value: f32) -> f32 {
    map_float_direction(map, value, false)
}

/// Map an avar output coordinate back to its input for axis-range subsetting.
pub fn unmap_float(map: &SegmentMap<'_>, value: f32) -> f32 {
    map_float_direction(map, value, true)
}

#[inline]
fn decode_segment_pair(raw: [u8; 4], reverse: bool) -> (f32, f32) {
    let f = i16::from_be_bytes([raw[0], raw[1]]);
    let t = i16::from_be_bytes([raw[2], raw[3]]);
    let (f, t) = if reverse { (t, f) } else { (f, t) };
    (
        i32_to_f32(i32::from(f)) / 16384.0,
        i32_to_f32(i32::from(t)) / 16384.0,
    )
}

#[inline]
fn raw_segment_pair(raw: [u8; 4], reverse: bool) -> (i16, i16) {
    let f = i16::from_be_bytes([raw[0], raw[1]]);
    let t = i16::from_be_bytes([raw[2], raw[3]]);
    if reverse { (t, f) } else { (f, t) }
}

fn map_float_direction(map: &SegmentMap<'_>, value: f32, reverse: bool) -> f32 {
    let mut pairs = map.pairs_raw();
    if pairs.len() < 2 {
        return pairs.first().map_or(value, |&raw| {
            let (f, t) = decode_segment_pair(raw, reverse);
            value - f + t
        });
    }
    if let (Some(&p0), Some(&p1)) = (pairs.first(), pairs.get(1))
        && raw_segment_pair(p0, reverse) == (-16384, -16384)
        && raw_segment_pair(p1, reverse).0 == -16384
        && let Some(rest) = pairs.get(1..)
    {
        pairs = rest;
    }
    if pairs.len() >= 2
        && let (Some(&plast), Some(&pprev)) =
            (pairs.last(), pairs.get(pairs.len().saturating_sub(2)))
        && raw_segment_pair(plast, reverse) == (16384, 16384)
        && raw_segment_pair(pprev, reverse).0 == 16384
        && let Some(head) = pairs.get(..pairs.len().saturating_sub(1))
    {
        pairs = head;
    }
    let mut prev = None;
    for (i, &raw) in pairs.iter().enumerate() {
        let (f, t) = decode_segment_pair(raw, reverse);
        if value == f {
            let mut j = i;
            let mut to_j = t;
            while let Some(&next_raw) = pairs.get(j.saturating_add(1)) {
                let (nf, nt) = decode_segment_pair(next_raw, reverse);
                if value != nf {
                    break;
                }
                j = j.saturating_add(1);
                to_j = nt;
            }
            if i == j {
                return t;
            }
            if i.saturating_add(2) == j
                && let Some(&mid_raw) = pairs.get(i.saturating_add(1))
            {
                return decode_segment_pair(mid_raw, reverse).1;
            }
            if value < 0.0 {
                return to_j;
            }
            if value > 0.0 {
                return t;
            }
            return if t.abs() < to_j.abs() { t } else { to_j };
        }
        if value < f {
            let Some((pf, pt)) = prev else {
                return value - f + t;
            };
            return pt + ((t - pt) * (value - pf)) / (f - pf);
        }
        prev = Some((f, t));
    }
    prev.map_or(value, |(f, t)| value - f + t)
}

#[inline]
fn map_ft_avar(map: &SegmentMap<'_>, mut value: i32) -> i32 {
    let mut pairs = map.pairs_raw().iter();
    let Some(&first) = pairs.next() else {
        return value;
    };
    let mut from_prev = i32::from(i16::from_be_bytes([first[0], first[1]])).saturating_mul(4);
    let mut to_prev = i32::from(i16::from_be_bytes([first[2], first[3]])).saturating_mul(4);
    for &raw in pairs {
        let from = i32::from(i16::from_be_bytes([raw[0], raw[1]])).saturating_mul(4);
        let to = i32::from(i16::from_be_bytes([raw[2], raw[3]])).saturating_mul(4);
        if value < from {
            value = mul_div(
                value.wrapping_sub(from_prev),
                to.wrapping_sub(to_prev),
                from.wrapping_sub(from_prev),
            )
            .wrapping_add(to_prev);
            break;
        }
        from_prev = from;
        to_prev = to;
    }
    value
}

fn ft_to_design(font: &Font<'_>, coords: &[Fixed]) -> CoordBuf<Fixed> {
    let Some(fvar) = font
        .table(Tag::new(b"fvar"))
        .and_then(|d| Fvar::new(d).ok())
    else {
        return CoordBuf::empty(Fixed(0));
    };
    let avar = font
        .table(Tag::new(b"avar"))
        .and_then(|d| Avar::new(d).ok())
        .filter(|a| a.axis_count() == fvar.axis_count());
    let mut out = CoordBuf::empty(Fixed(0));
    for (index, coord) in coords.iter().enumerate() {
        let Some(axis) = fvar.axis(index) else {
            out.push(Fixed(0));
            continue;
        };
        let mut normalized = coord.0;
        if let Some(map) = avar.and_then(|a| a.segment_map(index)) {
            let mut pairs = map.pairs_raw().iter();
            if let Some(&first) = pairs.next() {
                let mut from_prev =
                    i32::from(i16::from_be_bytes([first[0], first[1]])).saturating_mul(4);
                let mut to_prev =
                    i32::from(i16::from_be_bytes([first[2], first[3]])).saturating_mul(4);
                for &raw in pairs {
                    let from = i32::from(i16::from_be_bytes([raw[0], raw[1]])).saturating_mul(4);
                    let to = i32::from(i16::from_be_bytes([raw[2], raw[3]])).saturating_mul(4);
                    if normalized < to {
                        normalized = mul_div(
                            normalized.wrapping_sub(to_prev),
                            from.wrapping_sub(from_prev),
                            to.wrapping_sub(to_prev),
                        )
                        .wrapping_add(from_prev);
                        break;
                    }
                    from_prev = from;
                    to_prev = to;
                }
            }
        }
        let value = if normalized < 0 {
            axis.default
                .0
                .wrapping_add(mul_fix(normalized, axis.default.0.wrapping_sub(axis.min.0)))
        } else if normalized > 0 {
            axis.default
                .0
                .wrapping_add(mul_fix(normalized, axis.max.0.wrapping_sub(axis.default.0)))
        } else {
            axis.default.0
        };
        out.push(Fixed(value));
    }
    out
}

/// A FreeType-side location error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FtLocationError {
    /// A coordinate or selected named instance is invalid.
    InvalidArgument,
}

/// An error evaluating a variable-font value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarError {
    /// FreeType rejected the location before table evaluation.
    FtLocation(FtLocationError),
}

/// A font paired with one immutable location.
#[derive(Clone, Copy, Debug)]
pub struct Instance<'font, 'data, 'loc, 'source> {
    font: &'font Font<'data>,
    location: &'loc Location<'source>,
}

/// A caller-owned horizontal advance cache bound to one font and location.
pub struct AdvanceCache<'font, 'data, 'loc, 'source> {
    instance: Instance<'font, 'data, 'loc, 'source>,
    slots: AdvanceSlots,
}

struct AdvanceSlots([u64; 128]);

impl AdvanceSlots {
    fn new() -> Self {
        Self([u64::MAX; 128])
    }

    #[inline]
    fn get_or_compute(&mut self, glyph: u32, compute: impl FnOnce() -> u32) -> u32 {
        if glyph == u32::MAX {
            return compute();
        }
        let Some(slot) = self.0.get_mut(usize::try_from(glyph & 127).unwrap_or(0)) else {
            return compute();
        };
        let cached = *slot;
        if u32::try_from(cached >> 32).unwrap_or(u32::MAX) == glyph {
            return u32::try_from(cached & u64::from(u32::MAX)).unwrap_or(0);
        }
        let advance = compute();
        *slot = (u64::from(glyph) << 32) | u64::from(advance);
        advance
    }
}

impl<'font, 'data, 'loc, 'source> AdvanceCache<'font, 'data, 'loc, 'source> {
    /// Creates empty slots for this instance. The cache cannot be rebound.
    pub fn new(instance: Instance<'font, 'data, 'loc, 'source>) -> Self {
        Self {
            instance,
            slots: AdvanceSlots::new(),
        }
    }

    /// Returns the final horizontal advance, evaluating a miss with `scratch`.
    #[inline]
    pub fn advance_with_scratch(
        &mut self,
        glyph: GlyphId,
        scratch: &mut crate::GlyphScratch,
    ) -> u32 {
        let instance = &self.instance;
        self.slots
            .get_or_compute(glyph.0, || instance.advance_with_scratch(glyph, scratch))
    }
}

impl<'font, 'data> From<&'font Font<'data>> for Instance<'font, 'data, 'static, 'static> {
    fn from(font: &'font Font<'data>) -> Self {
        font.default_instance()
    }
}

impl<'font, 'data, 'loc, 'source> Instance<'font, 'data, 'loc, 'source> {
    /// The font whose tables this instance reads.
    pub fn font(&self) -> &'font Font<'data> {
        self.font
    }

    /// The normalized location used by this instance.
    pub fn location(&self) -> &'loc Location<'source> {
        self.location
    }

    /// Horizontal advance in font units at this location.
    #[inline]
    pub fn advance(&self, glyph: GlyphId) -> u32 {
        if !self.location.hb_nonzero {
            return self.base_advance(glyph);
        }
        self.varied_advance(glyph)
    }

    #[inline]
    fn varied_advance(&self, glyph: GlyphId) -> u32 {
        match self.prepared_advance(glyph) {
            Some(advance) => advance,
            None => self.evaluated_advance(glyph),
        }
    }

    /// The advance from the region scalars of `HVAR` that the location
    /// has: that of [`Instance::evaluated_advance`] without its calls. `None`
    /// for other glyphs, fonts and locations.
    #[inline]
    fn prepared_advance(&self, glyph: GlyphId) -> Option<u32> {
        let hvar = self.font.var_tables.hvar.as_ref()?;
        let scalars = HbF32::cached(self.location, StoreKind::Hvar)?;
        let same = self
            .location
            .source
            .is_some_and(|source| source.matches(self.font.sfnt.file(), self.font.face_index));
        if !same {
            return None;
        }
        let (outer, inner) = hvar.advance_index(glyph)?;
        let data = hvar.outers.get(usize::from(outer))?.as_ref()?;
        let base = self.font.metrics.known_advance(glyph)?;
        let delta = item_delta_from_prepared::<HbF32>(data, scalars, outer, inner);
        Some(Self::finish_hb_advance(u32::from(base), delta))
    }

    // Keep the owned work area and HVAR setup off the default caller's stack frame.
    #[inline(never)]
    fn evaluated_advance(&self, glyph: GlyphId) -> u32 {
        if !self.font.metrics.has_data() {
            return u32::from(self.font.hb_units_per_em() / 2);
        }
        if let Some(hvar) = self.font.var_tables.hvar.as_ref() {
            let base = self.base_advance(glyph);
            return self.advance_with_prepared_hvar(glyph, base, hvar, None);
        }
        // Single-glyph queries drop the temporary scratch on return, so skip populating its HVAR vector cache.
        self.advance_with_scratch_mode(glyph, &mut crate::GlyphScratch::default(), false)
    }

    #[inline]
    fn base_advance(&self, glyph: GlyphId) -> u32 {
        let default = self.font.hb_units_per_em() / 2;
        // HarfBuzz's `hb_ot_get_glyph_h_advances`: no metrics data (a
        // missing or unreadable header) gives half the em (root ADR 0204).
        if !self.font.metrics.has_data() {
            return u32::from(default);
        }
        u32::from(self.font.metrics.advance(glyph, default))
    }

    /// Gives `each` the [`Instance::advance`] of the glyphs in order.
    #[inline]
    pub fn advances(&self, glyphs: impl Iterator<Item = u32>, mut each: impl FnMut(u32)) {
        if self.location.hb_nonzero {
            for glyph in glyphs {
                each(self.varied_advance(GlyphId(glyph)));
            }
            return;
        }
        let default = self.font.hb_units_per_em() / 2;
        if !self.font.metrics.has_data() {
            glyphs.for_each(|_| each(u32::from(default)));
            return;
        }
        self.font
            .metrics
            .advances(glyphs, default, |a| each(u32::from(a)));
    }

    /// Horizontal advance using a reusable glyf variation work area.
    pub fn advance_with_scratch(&self, glyph: GlyphId, scratch: &mut crate::GlyphScratch) -> u32 {
        self.advance_with_scratch_mode(glyph, scratch, true)
    }

    fn advance_with_scratch_mode(
        &self,
        glyph: GlyphId,
        scratch: &mut crate::GlyphScratch,
        cache_store: bool,
    ) -> u32 {
        let base = self.base_advance(glyph);
        if !self.font.metrics.has_data() || !self.location.hb_nonzero {
            return base;
        }
        if let Some(hvar) = self.font.var_tables.hvar.as_ref() {
            return self.advance_with_prepared_hvar(
                glyph,
                base,
                hvar,
                cache_store.then_some(&mut scratch.cache.hvar),
            );
        }
        if !self.font.var_tables.has_fvar
            && let Some((hvar_bytes, hvar)) = self
                .font
                .table(Tag::new(b"HVAR"))
                .and_then(|data| Some((data, Hvar::new(data).ok()?)))
        {
            return self.advance_with_delta(
                glyph,
                base,
                StoreKind::Hvar,
                hvar_bytes,
                hvar.advance_map(),
                hvar.store(),
                cache_store.then_some(&mut scratch.cache.hvar),
            );
        }
        let Some(phantoms) = crate::hb_glyf::phantoms(*self, glyph, scratch) else {
            return base;
        };
        let value = hb_roundf32(phantoms[1][0] - phantoms[0][0]);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let result = value.clamp(0.0, f64::from(u32::MAX)) as u32;
        result
    }

    #[inline]
    fn finish_hb_advance(base: u32, delta: f32) -> u32 {
        // HarfBuzz's `_hb_roundf(float)` returns float, so the unsigned
        // advance and rounded delta are added in float precision. The cast
        // saturates at 0 and at the largest u32, and gives 0 for a NaN.
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let advance = (base as f32 + hb_roundf32(delta) as f32) as u32;
        advance
    }

    #[inline]
    fn advance_with_prepared_hvar(
        &self,
        glyph: GlyphId,
        base: u32,
        hvar: &PreparedHvar<'_>,
        cache: Option<&mut StoreCacheEntry<i32, f32>>,
    ) -> u32 {
        let Some((outer, inner)) = hvar.advance_index(glyph) else {
            return base;
        };
        let Some(store) = hvar.store else {
            return base;
        };
        let delta = self.item_delta_prepared_cached::<HbF32>(
            StoreKind::Hvar,
            hvar.table_bytes,
            &store,
            hvar.item_data(outer),
            outer,
            inner,
            cache,
        );
        Self::finish_hb_advance(base, delta)
    }

    #[allow(clippy::too_many_arguments)]
    fn advance_with_delta(
        &self,
        glyph: GlyphId,
        base: u32,
        kind: StoreKind,
        table_bytes: &[u8],
        map: Result<Option<DeltaSetIndexMap<'_>>, ReadError>,
        store: Result<ItemVariationStore<'_>, ReadError>,
        cache: Option<&mut StoreCacheEntry<i32, f32>>,
    ) -> u32 {
        let Some((outer, inner)) = resolve_map_pair(map, glyph) else {
            return base;
        };
        let delta = store
            .ok()
            .map(|store| {
                self.item_delta_from_store_cached::<HbF32>(
                    kind,
                    table_bytes,
                    &store,
                    outer,
                    inner,
                    cache,
                )
            })
            .unwrap_or(0.0);
        Self::finish_hb_advance(base, delta)
    }

    /// Horizontal font extents in font units at this location.
    pub fn h_extents(&self) -> FontExtents {
        self.scaled_h_extents(&HbScale::unscaled(self.font))
    }

    /// Horizontal font extents at a HarfBuzz scale.
    pub fn scaled_h_extents(&self, scale: &HbScale) -> FontExtents {
        if !self.font.has_variable_h_extents {
            return scale.h_extents(self.font);
        }
        let get = |tag| self.scaled_metrics_position(scale, tag);
        match (
            get(MetricsTag::HorizontalAscender),
            get(MetricsTag::HorizontalDescender),
            get(MetricsTag::HorizontalLineGap),
        ) {
            (Some(ascender), Some(descender), Some(line_gap)) => FontExtents {
                ascender,
                descender,
                line_gap,
            },
            _ => scale.h_extents(self.font),
        }
    }

    /// Vertical font extents in font units at this location.
    pub fn v_extents(&self) -> FontExtents {
        self.scaled_v_extents(&HbScale::unscaled(self.font))
    }

    /// Vertical font extents at a HarfBuzz scale.
    pub fn scaled_v_extents(&self, scale: &HbScale) -> FontExtents {
        let get = |tag| self.scaled_metrics_position(scale, tag);
        match (
            get(MetricsTag::VerticalAscender),
            get(MetricsTag::VerticalDescender),
            get(MetricsTag::VerticalLineGap),
        ) {
            (Some(ascender), Some(descender), Some(line_gap)) => FontExtents {
                ascender,
                descender,
                line_gap,
            },
            _ => scale.v_extents(self.font),
        }
    }

    /// Vertical advance in font units at this location.
    #[inline]
    pub fn v_advance(&self, glyph: GlyphId) -> i32 {
        if !self.location.hb_nonzero && !self.font.has_variable_h_extents {
            return HbScale::unscaled(self.font).v_advance(self.font, glyph);
        }
        self.varied_v_advance(glyph)
    }

    #[inline(never)]
    fn varied_v_advance(&self, glyph: GlyphId) -> i32 {
        // Single-glyph queries drop the temporary scratch on return, so skip populating its VVAR vector cache.
        self.v_advance_with_scratch_mode(glyph, &mut crate::GlyphScratch::default(), false)
    }

    /// Vertical advance using a reusable glyf variation work area.
    pub fn v_advance_with_scratch(&self, glyph: GlyphId, scratch: &mut crate::GlyphScratch) -> i32 {
        self.v_advance_with_scratch_mode(glyph, scratch, true)
    }

    fn v_advance_with_scratch_mode(
        &self,
        glyph: GlyphId,
        scratch: &mut crate::GlyphScratch,
        cache_store: bool,
    ) -> i32 {
        if !self.font.vmetrics.has_data() {
            let extents = self.h_extents();
            return extents.descender.wrapping_sub(extents.ascender);
        }
        let base = u32::from(
            self.font
                .vmetrics
                .advance(glyph, self.font.hb_units_per_em()),
        );
        let advance = if self.location.hb_nonzero {
            if let Some(vvar) = self.font.var_tables.vvar.as_ref() {
                if let (Some((outer, inner)), Some(store)) = (vvar.advance_index(glyph), vvar.store)
                {
                    let delta = self.item_delta_prepared_cached::<HbF32>(
                        StoreKind::Vvar,
                        vvar.table_bytes,
                        &store,
                        vvar.item_data(outer),
                        outer,
                        inner,
                        cache_store.then_some(&mut scratch.cache.vvar),
                    );
                    Self::finish_hb_advance(base, delta)
                } else {
                    base
                }
            } else if !self.font.var_tables.has_fvar
                && let Some((vvar_bytes, vvar)) = self
                    .font
                    .table(Tag::new(b"VVAR"))
                    .and_then(|data| Some((data, Vvar::new(data).ok()?)))
            {
                self.advance_with_delta(
                    glyph,
                    base,
                    StoreKind::Vvar,
                    vvar_bytes,
                    vvar.advance_map(),
                    vvar.store(),
                    cache_store.then_some(&mut scratch.cache.vvar),
                )
            } else {
                crate::hb_glyf::phantoms(*self, glyph, scratch).map_or(base, |phantoms| {
                    let value = hb_roundf32(phantoms[2][1] - phantoms[3][1]);
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let result = value.clamp(0.0, f64::from(u32::MAX)) as u32;
                    result
                })
            }
        } else {
            base
        };
        #[allow(clippy::cast_possible_wrap)] // HarfBuzz casts its unsigned advance to int.
        let signed = advance as i32;
        signed.wrapping_neg()
    }

    /// Vertical advance at a HarfBuzz scale, including the font-extents fallback.
    pub fn scaled_v_advance(&self, scale: &HbScale, glyph: GlyphId) -> i32 {
        if !self.location.hb_nonzero {
            if !self.font.vmetrics.has_data() {
                let extents = self.scaled_h_extents(scale);
                return extents.descender.wrapping_sub(extents.ascender);
            }
            let base = self
                .font
                .vmetrics
                .advance(glyph, self.font.hb_units_per_em());
            return scale.em_scale_y(0i32.wrapping_sub(i32::from(base)));
        }
        self.scaled_v_advance_with_scratch(scale, glyph, &mut crate::GlyphScratch::default())
    }

    /// Scaled vertical advance using a reusable glyf variation work area.
    pub fn scaled_v_advance_with_scratch(
        &self,
        scale: &HbScale,
        glyph: GlyphId,
        scratch: &mut crate::GlyphScratch,
    ) -> i32 {
        if !self.font.vmetrics.has_data() {
            let extents = self.scaled_h_extents(scale);
            return extents.descender.wrapping_sub(extents.ascender);
        }
        scale.em_scale_y(self.v_advance_with_scratch(glyph, scratch))
    }

    /// Vertical origin in font units at this location.
    pub fn v_origin(
        &self,
        glyph: GlyphId,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
    ) -> (i32, i32) {
        let scale = HbScale::unscaled(self.font);
        self.scaled_v_origin(&scale, glyph, |g| {
            extents(g).map(|value| scale.scale_glyph_extents(value))
        })
    }

    /// Vertical origin at a HarfBuzz scale; `extents` gives scaled boxes.
    pub fn scaled_v_origin(
        &self,
        scale: &HbScale,
        glyph: GlyphId,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
    ) -> (i32, i32) {
        if !self.location.hb_nonzero {
            if self.font.vorg.is_some() || self.font.vmetrics.has_data() {
                return scale.v_origin_scaled(self.font, glyph, extents);
            }
            #[allow(clippy::cast_possible_wrap)]
            let x = scale.em_scale_x(self.base_advance(glyph) as i32) / 2;
            return (x, self.default_v_origin_y(scale, glyph, extents));
        }
        self.scaled_v_origin_with_scratch(
            scale,
            glyph,
            extents,
            &mut crate::GlyphScratch::default(),
        )
    }

    /// Scaled vertical origin using a reusable glyf variation work area.
    pub fn scaled_v_origin_with_scratch(
        &self,
        scale: &HbScale,
        glyph: GlyphId,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
        scratch: &mut crate::GlyphScratch,
    ) -> (i32, i32) {
        #[allow(clippy::cast_possible_wrap)]
        // HarfBuzz passes its unsigned advance as hb_position_t.
        let advance = self.advance_with_scratch(glyph, scratch) as i32;
        let x = scale.em_scale_x(advance) / 2;
        if let Some(vorg) = self.font.vorg {
            let base = f32::from(vorg.y_origin(glyph));
            let delta = if self.location.hb_nonzero {
                if let Some(vvar) = self.font.var_tables.vvar.as_ref() {
                    if let (Some(map), Some(store)) = (vvar.vorg_map, vvar.store) {
                        let (outer, inner) = map.map_pair(glyph.0);
                        self.item_delta_prepared_cached::<HbF32>(
                            StoreKind::Vvar,
                            vvar.table_bytes,
                            &store,
                            vvar.item_data(outer),
                            outer,
                            inner,
                            Some(&mut scratch.cache.vvar),
                        )
                    } else {
                        0.0
                    }
                } else if !self.font.var_tables.has_fvar {
                    self.font
                        .table(Tag::new(b"VVAR"))
                        .and_then(|data| Some((data, Vvar::new(data).ok()?)))
                        .and_then(|(vvar_bytes, vvar)| {
                            let map = vvar.vorg_map().ok().flatten()?;
                            let store = vvar.store().ok()?;
                            Some((vvar_bytes, map, store))
                        })
                        .map_or(0.0, |(vvar_bytes, map, store)| {
                            let (outer, inner) = map.map_pair(glyph.0);
                            self.item_delta_from_store_cached::<HbF32>(
                                StoreKind::Vvar,
                                vvar_bytes,
                                &store,
                                outer,
                                inner,
                                Some(&mut scratch.cache.vvar),
                            )
                        })
                } else {
                    0.0
                }
            } else {
                0.0
            };
            return (x, scale.em_scalef_y(base + delta));
        }
        if self.location.hb_nonzero
            && self.font.vmetrics.has_data()
            && let Some(phantoms) = crate::hb_glyf::phantoms(*self, glyph, scratch)
        {
            return (x, scale.em_scalef_y(phantoms[2][1]));
        }
        (x, self.default_v_origin_y(scale, glyph, extents))
    }

    /// The y of the vertical origin without `VORG` and gvar.
    fn default_v_origin_y(
        &self,
        scale: &HbScale,
        glyph: GlyphId,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
    ) -> i32 {
        if !self.font.vmetrics.has_data() {
            let h = self.scaled_h_extents(scale);
            let advance = i64::from(h.ascender).saturating_sub(i64::from(h.descender));
            return extents(glyph).map_or(h.ascender, |bounds| {
                let value = i64::from(bounds.y_bearing)
                    .saturating_add(advance.saturating_add(i64::from(bounds.height)) >> 1);
                i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
            });
        }
        scale.v_origin_scaled(self.font, glyph, extents).1
    }

    /// The glyf glyph box in font units at this location.
    pub fn glyf_extents(&self, glyph: GlyphId) -> Option<GlyphExtents> {
        if self.location.hb_nonzero {
            return self.glyf_extents_with_scratch(glyph, &mut crate::GlyphScratch::default());
        }
        HbScale::unscaled(self.font).glyf_extents(self.font, glyph)
    }

    /// The glyf glyph box using a reusable glyf variation work area.
    pub fn glyf_extents_with_scratch(
        &self,
        glyph: GlyphId,
        scratch: &mut crate::GlyphScratch,
    ) -> Option<GlyphExtents> {
        if self.location.hb_nonzero {
            return crate::hb_glyf::extents(*self, glyph, scratch);
        }
        HbScale::unscaled(self.font).glyf_extents(self.font, glyph)
    }

    /// Unrounded control box for painting a glyf outline at this location
    /// (decodes non-variable simple glyphs via `GlyfPoints` without outline/gvar
    /// vector assembly, returns `Rect::default()` for empty glyphs, and
    /// returns `None` for composites, `VARC`, and non-`glyf` fonts).
    pub fn varied_glyf_control_box(
        &self,
        glyph: GlyphId,
        scratch: &mut crate::GlyphScratch,
    ) -> Option<sofel_geom::Rect> {
        let has_varc = !self.location.hb_nonzero && self.font.table(Tag::new(b"VARC")).is_some();
        self.glyf_control_box(glyph, has_varc, scratch)
    }

    /// [`Instance::varied_glyf_control_box`] when the caller already knows
    /// whether the font has a `VARC` table.
    pub fn glyf_control_box(
        &self,
        glyph: GlyphId,
        has_varc: bool,
        scratch: &mut crate::GlyphScratch,
    ) -> Option<sofel_geom::Rect> {
        if !self.location.hb_nonzero && has_varc {
            return None;
        }
        crate::hb_glyf::control_box(*self, glyph, scratch)
    }

    /// A font-wide metric in font units at this location.
    pub fn metrics_position(&self, tag: MetricsTag) -> Option<i32> {
        self.scaled_metrics_position(&HbScale::unscaled(self.font), tag)
    }

    /// A font-wide metric at a HarfBuzz scale.
    pub fn scaled_metrics_position(&self, scale: &HbScale, tag: MetricsTag) -> Option<i32> {
        scale.metrics_position_with_var(self.font, tag, self.metrics_variation(tag.tag()))
    }

    /// A font-wide metric with HarfBuzz's fallback at a scale.
    pub fn scaled_metrics_position_with_fallback(
        &self,
        scale: &HbScale,
        tag: MetricsTag,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
    ) -> i32 {
        scale.with_fallback_using(self.font, tag, &extents, &|tag| {
            self.scaled_metrics_position(scale, tag)
        })
    }

    /// Unscaled MVAR delta, as returned by HarfBuzz's hb_ot_metrics_get_variation.
    pub fn metrics_variation(&self, tag: Tag) -> f32 {
        let record = self
            .font
            .table(Tag::new(b"MVAR"))
            .and_then(|data| Mvar::new(data).ok())
            .and_then(|mvar| mvar.find(tag));
        record.map_or(0.0, |record| {
            self.item_delta::<HbF32>(StoreKind::Mvar, record.outer, record.inner)
                .unwrap_or(0.0)
        })
    }

    /// The MVAR delta at the horizontal font scale.
    pub fn metrics_x_variation(&self, scale: &HbScale, tag: Tag) -> i32 {
        scale.em_scalef_x(self.metrics_variation(tag))
    }

    /// The MVAR delta at the vertical font scale.
    pub fn metrics_y_variation(&self, scale: &HbScale, tag: Tag) -> i32 {
        scale.em_scalef_y(self.metrics_variation(tag))
    }

    /// A font-wide metric with HarfBuzz's fallback at this location.
    pub fn metrics_position_with_fallback(
        &self,
        tag: MetricsTag,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
    ) -> i32 {
        let scale = HbScale::unscaled(self.font);
        self.scaled_metrics_position_with_fallback(&scale, tag, |glyph| {
            extents(glyph).map(|value| scale.scale_glyph_extents(value))
        })
    }

    /// BASE baseline in font units at this location.
    pub fn baseline(&self, tag: Tag, direction: Direction, script: Tag) -> Option<i32> {
        self.scaled_baseline(&HbScale::unscaled(self.font), tag, direction, script)
    }

    /// BASE baseline at a HarfBuzz scale.
    pub fn scaled_baseline(
        &self,
        scale: &HbScale,
        tag: Tag,
        direction: Direction,
        script: Tag,
    ) -> Option<i32> {
        let coord = crate::layout::base_coord(self.font, tag, direction, script)?;
        Some(self.scaled_base_coord(scale, direction, coord))
    }

    fn scaled_base_coord(
        &self,
        scale: &HbScale,
        direction: Direction,
        coord: BaseCoord<'_>,
    ) -> i32 {
        self.layout_queries(*scale, 0, 0)
            .base_coord(coord, direction)
    }

    /// BASE baseline with HarfBuzz's fallback at this location.
    pub fn baseline_with_fallback(
        &self,
        tag: Tag,
        direction: Direction,
        script: Tag,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
    ) -> i32 {
        let scale = HbScale::unscaled(self.font);
        self.scaled_baseline_with_fallback(&scale, tag, direction, script, |glyph| {
            extents(glyph).map(|value| scale.scale_glyph_extents(value))
        })
    }

    /// BASE baseline or HarfBuzz's fallback at a scale; `extents` gives scaled boxes.
    pub fn scaled_baseline_with_fallback(
        &self,
        scale: &HbScale,
        tag: Tag,
        direction: Direction,
        script: Tag,
        extents: impl Fn(GlyphId) -> Option<GlyphExtents>,
    ) -> i32 {
        scale.baseline_fallback_using(
            self.font,
            tag,
            direction,
            script,
            &extents,
            &crate::layout::BaselineFallback {
                baseline: &|tag, direction, script| {
                    self.scaled_baseline(scale, tag, direction, script)
                },
                metric: &|tag| self.scaled_metrics_position_with_fallback(scale, tag, &extents),
                font_extents: &|direction| match direction {
                    Direction::Horizontal => self.scaled_h_extents(scale),
                    Direction::Vertical => self.scaled_v_extents(scale),
                },
            },
        )
    }

    /// Script and language extents from BASE at this location.
    pub fn layout_font_extents(
        &self,
        direction: Direction,
        script: Tag,
        language: Tag,
    ) -> (FontExtents, bool) {
        self.scaled_layout_font_extents(&HbScale::unscaled(self.font), direction, script, language)
    }

    /// Script and language extents from BASE at a HarfBuzz scale.
    pub fn scaled_layout_font_extents(
        &self,
        scale: &HbScale,
        direction: Direction,
        script: Tag,
        language: Tag,
    ) -> (FontExtents, bool) {
        scale.layout_font_extents_using(
            self.font,
            direction,
            script,
            language,
            &|coord| self.scaled_base_coord(scale, direction, coord),
            &|direction| match direction {
                Direction::Horizontal => self.scaled_h_extents(scale),
                Direction::Vertical => self.scaled_v_extents(scale),
            },
        )
    }

    /// FreeType's left side bearing in font units at this location.
    pub fn ft_left_side_bearing(&self, glyph: GlyphId) -> i16 {
        self.font.ft_metrics.left_side_bearing(glyph)
    }

    /// The glyph whose phantom points FreeType's glyf loader keeps for
    /// `glyph`: `glyph` itself, or for a composite glyph the last
    /// component with USE_MY_METRICS, followed down the components
    /// (`TT_Process_Composite_Component`). `None` for a font without glyf
    /// or a glyph not below the glyph count.
    pub fn ft_metrics_glyph(&self, glyph: GlyphId) -> Option<GlyphId> {
        crate::ft_glyf::metrics_source_glyph(*self, glyph)
    }

    /// FreeType's first unscaled horizontal advance on a fresh face.
    pub fn ft_h_advance(&self, glyph: GlyphId) -> Option<u16> {
        self.ft_h_advance_with_scratch(glyph, &mut crate::FtAdvanceScratch::default())
    }

    /// Reuse gvar storage across FreeType horizontal advance queries.
    pub fn ft_h_advance_with_scratch(
        &self,
        glyph: GlyphId,
        scratch: &mut crate::FtAdvanceScratch,
    ) -> Option<u16> {
        if self.font.glyf.is_some() && !self.location.ft_default() && self.ft_hvar_supported() {
            let source = crate::ft_glyf::metrics_source_glyph(*self, glyph)?;
            return self.ft_h_advance_before_gvar_cached(source, Some(&mut scratch.cache.hvar));
        }
        if self.font.glyf.is_some() && !self.location.ft_default() {
            return crate::ft_glyf::advances(*self, glyph, scratch)?.0;
        }
        self.ft_h_advance_before_gvar_cached(glyph, Some(&mut scratch.cache.hvar))
    }

    /// Horizontal metric used to initialize the outline's gvar phantom points.
    #[doc(hidden)]
    pub fn ft_h_advance_before_gvar(&self, glyph: GlyphId) -> Option<u16> {
        self.ft_h_advance_before_gvar_cached(glyph, None)
    }

    pub(crate) fn ft_h_advance_before_gvar_cached(
        &self,
        glyph: GlyphId,
        cache: Option<&mut StoreCacheEntry<Fixed, i32>>,
    ) -> Option<u16> {
        let base = self.font.ft_h_advance_default(glyph)?;
        if self.location.ft_default() {
            return Some(base);
        }
        if let Some(hvar) = self.font.var_tables.hvar.as_ref() {
            let Some((outer, inner)) = hvar.advance_index(glyph) else {
                return Some(base);
            };
            let delta = hvar
                .store
                .map(|store| {
                    self.item_delta_prepared_cached::<Ft>(
                        StoreKind::Hvar,
                        hvar.table_bytes,
                        &store,
                        hvar.item_data(outer),
                        outer,
                        inner,
                        cache,
                    )
                })
                .unwrap_or(0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let advance = i32::from(base).wrapping_add(delta) as u16;
            return Some(advance);
        }
        if self.font.var_tables.has_fvar {
            return Some(base);
        }
        let Some((hvar_bytes, hvar)) = self
            .font
            .table(Tag::new(b"HVAR"))
            .and_then(|data| Some((data, Hvar::new(data).ok()?)))
        else {
            return Some(base);
        };
        let Some((outer, inner)) = resolve_map_pair(hvar.advance_map(), glyph) else {
            return Some(base);
        };
        let delta = hvar
            .store()
            .ok()
            .map(|store| {
                self.item_delta_from_store_cached::<Ft>(
                    StoreKind::Hvar,
                    hvar_bytes,
                    &store,
                    outer,
                    inner,
                    cache,
                )
            })
            .unwrap_or(0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // `tt_face_get_metrics` stores the adjusted FT_Int as FT_UShort.
        let advance = i32::from(base).wrapping_add(delta) as u16;
        Some(advance)
    }

    /// The HVAR delta of `tt_hadvance_adjust` for `glyph` at this
    /// location: 0 at FreeType's default location, without a usable
    /// HVAR, or when it gives none.
    pub(crate) fn ft_hvar_delta(&self, glyph: GlyphId) -> i32 {
        if self.location.ft_default() {
            return 0;
        }
        if let Some(hvar) = self.font.var_tables.hvar.as_ref() {
            let Some((outer, inner)) = hvar.advance_index(glyph) else {
                return 0;
            };
            let Some(store) = hvar.store else {
                return 0;
            };
            return self.item_delta_prepared_cached::<Ft>(
                StoreKind::Hvar,
                hvar.table_bytes,
                &store,
                hvar.item_data(outer),
                outer,
                inner,
                None,
            );
        }
        if self.font.var_tables.has_fvar {
            return 0;
        }
        let Some(hvar) = self
            .font
            .table(Tag::new(b"HVAR"))
            .and_then(|data| Hvar::new(data).ok())
        else {
            return 0;
        };
        let Some((outer, inner)) = resolve_map_pair(hvar.advance_map(), glyph) else {
            return 0;
        };
        self.item_delta::<Ft>(StoreKind::Hvar, outer, inner)
            .unwrap_or(0)
    }

    /// FreeType's unscaled top side bearing; its VVAR callback is absent.
    pub fn ft_top_side_bearing(&self, glyph: GlyphId, y_max: i16) -> Option<i16> {
        self.font.ft_top_side_bearing_default(glyph, y_max)
    }

    /// FreeType's face metrics at this location.
    pub fn ft_face_metrics(&self) -> crate::FtFaceMetrics {
        let mut metrics = self.font.ft_face_metrics_default();
        if !self.font.ft_has_outline() {
            return metrics;
        }
        let hasc = self.ft_mvar_delta(Tag::new(b"hasc"));
        let hdsc = self.ft_mvar_delta(Tag::new(b"hdsc"));
        let hlgp = self.ft_mvar_delta(Tag::new(b"hlgp"));
        metrics.ascender = metrics.ascender.wrapping_add(hasc);
        metrics.descender = metrics.descender.wrapping_add(hdsc);
        metrics.height = metrics
            .height
            .wrapping_add(hasc)
            .wrapping_sub(hdsc)
            .wrapping_add(hlgp);
        let original_underline_position = metrics
            .underline_position
            .wrapping_add(metrics.underline_thickness / 2);
        metrics.underline_thickness = metrics
            .underline_thickness
            .wrapping_add(self.ft_mvar_delta(Tag::new(b"unds")));
        let varied_underline_position =
            original_underline_position.wrapping_add(self.ft_mvar_delta(Tag::new(b"undo")));
        metrics.underline_position =
            varied_underline_position.wrapping_sub(metrics.underline_thickness / 2);
        metrics
    }

    pub(crate) fn ft_mvar_delta(&self, tag: Tag) -> i16 {
        self.ft_mvar_delta_cached(tag, None)
    }

    pub(crate) fn ft_mvar_delta_cached(
        &self,
        tag: Tag,
        cache: Option<&mut StoreCacheEntry<Fixed, i32>>,
    ) -> i16 {
        if self.font.var_tables.has_fvar && !self.font.var_tables.has_mvar {
            return 0;
        }
        let found = self.font.table(Tag::new(b"MVAR")).and_then(|data| {
            let mvar = Mvar::new(data).ok()?;
            let record = mvar.find(tag)?;
            let store = mvar.store().ok()?;
            Some((data, store, record))
        });
        let value = found.map_or(0, |(mvar_bytes, store, record)| {
            self.item_delta_from_store_cached::<Ft>(
                StoreKind::Mvar,
                mvar_bytes,
                &store,
                record.outer,
                record.inner,
                cache,
            )
        });
        #[allow(clippy::cast_possible_truncation)]
        // FreeType stores each adjusted value as FT_Short.
        let short = value as i16;
        short
    }

    /// FreeType's first unscaled vertical advance on a fresh face.
    pub fn ft_v_advance(&self, glyph: GlyphId) -> Option<u16> {
        self.ft_v_advance_with_scratch(glyph, &mut crate::FtAdvanceScratch::default())
    }

    /// Reuse gvar storage across FreeType vertical advance queries.
    pub fn ft_v_advance_with_scratch(
        &self,
        glyph: GlyphId,
        scratch: &mut crate::FtAdvanceScratch,
    ) -> Option<u16> {
        if self.font.glyf.is_some() && !self.location.ft_default() && self.ft_vvar_supported() {
            let source = crate::ft_glyf::metrics_source_glyph(*self, glyph)?;
            return self.ft_v_advance_before_gvar_cached(
                source,
                Some(&mut scratch.cache.vvar),
                Some(&mut scratch.cache.mvar),
            );
        }
        if self.font.glyf.is_some()
            && self.font.ft_vertical().is_some()
            && !self.location.ft_default()
        {
            return crate::ft_glyf::advances(*self, glyph, scratch)?.1;
        }
        self.ft_v_advance_before_gvar_cached(
            glyph,
            Some(&mut scratch.cache.vvar),
            Some(&mut scratch.cache.mvar),
        )
    }

    pub(crate) fn ft_hvar_supported(&self) -> bool {
        if let Some(hvar) = self.font.var_tables.hvar.as_ref() {
            return hvar.store.is_some() && hvar.advance_map_ok;
        }
        if self.font.var_tables.has_fvar {
            return false;
        }
        self.font
            .table(Tag::new(b"HVAR"))
            .and_then(|data| Hvar::new(data).ok())
            .is_some_and(|hvar| hvar.store().is_ok() && hvar.advance_map().is_ok())
    }

    pub(crate) fn ft_vvar_supported(&self) -> bool {
        if let Some(vvar) = self.font.var_tables.vvar.as_ref() {
            return vvar.store.is_some() && vvar.advance_map_ok;
        }
        if self.font.var_tables.has_fvar {
            return false;
        }
        self.font
            .table(Tag::new(b"VVAR"))
            .and_then(|data| Vvar::new(data).ok())
            .is_some_and(|vvar| vvar.store().is_ok() && vvar.advance_map().is_ok())
    }

    /// Vertical metric used to initialize the outline's gvar phantom points.
    #[doc(hidden)]
    pub fn ft_v_advance_before_gvar(&self, glyph: GlyphId) -> Option<u16> {
        self.ft_v_advance_before_gvar_cached(glyph, None, None)
    }

    pub(crate) fn ft_v_advance_before_gvar_cached(
        &self,
        glyph: GlyphId,
        vvar_cache: Option<&mut StoreCacheEntry<Fixed, i32>>,
        mvar_cache: Option<&mut StoreCacheEntry<Fixed, i32>>,
    ) -> Option<u16> {
        let base = self.font.ft_v_advance_default(glyph)?;
        if self.font.ft_vertical().is_none() {
            let mut mvar_cache = mvar_cache;
            let ascender = self.ft_mvar_delta_cached(Tag::new(b"hasc"), mvar_cache.as_deref_mut());
            let descender = self.ft_mvar_delta_cached(Tag::new(b"hdsc"), mvar_cache);
            let adjusted = i32::from(base)
                .wrapping_add(i32::from(ascender))
                .wrapping_sub(i32::from(descender));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            return Some(adjusted as u16);
        }
        if let Some(vvar) = self.font.var_tables.vvar.as_ref() {
            let Some((outer, inner)) = vvar.advance_index(glyph) else {
                return Some(base);
            };
            let delta = vvar
                .store
                .map(|store| {
                    self.item_delta_prepared_cached::<Ft>(
                        StoreKind::Vvar,
                        vvar.table_bytes,
                        &store,
                        vvar.item_data(outer),
                        outer,
                        inner,
                        vvar_cache,
                    )
                })
                .unwrap_or(0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let advance = i32::from(base).wrapping_add(delta) as u16;
            return Some(advance);
        }
        if self.font.var_tables.has_fvar {
            return Some(base);
        }
        let vvar = self
            .font
            .table(Tag::new(b"VVAR"))
            .and_then(|data| Some((data, Vvar::new(data).ok()?)));
        let Some((vvar_bytes, vvar)) = vvar else {
            return Some(base);
        };
        let Some((outer, inner)) = resolve_map_pair(vvar.advance_map(), glyph) else {
            return Some(base);
        };
        let delta = vvar
            .store()
            .ok()
            .map(|store| {
                self.item_delta_from_store_cached::<Ft>(
                    StoreKind::Vvar,
                    vvar_bytes,
                    &store,
                    outer,
                    inner,
                    vvar_cache,
                )
            })
            .unwrap_or(0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let advance = i32::from(base).wrapping_add(delta) as u16;
        Some(advance)
    }

    /// HarfBuzz 2.14 normalized coordinates.
    pub fn coords_normalized(&self) -> &[i32] {
        self.location.coords_normalized()
    }

    /// HarfBuzz design coordinates.
    pub fn coords_design(&self) -> &[f32] {
        self.location.coords_design()
    }

    /// FreeType 16.16 normalized coordinates.
    pub fn ft_coords(&self) -> &[Fixed] {
        self.location.ft_coords()
    }

    /// FreeType design coordinates in 16.16.
    pub fn ft_design_coords(&self) -> &[Fixed] {
        self.location.ft_design_coords()
    }

    /// FreeType's PostScript name for this location.
    pub fn postscript_name(&self, out: &mut [u8]) -> Option<usize> {
        if self.location.ft_default {
            return self.font.postscript_name(out);
        }
        let fvar = self
            .font
            .table(Tag::new(b"fvar"))
            .and_then(|data| Fvar::new(data).ok())?;
        let prefix = [25, 16, 1]
            .into_iter()
            .find_map(|id| name_string(self.font, id))?;
        let mut name: String = prefix
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(91)
            .collect();
        let prefix_len = name.len();
        let named = self
            .location
            .named_instance
            .and_then(|index| {
                self.font
                    .ft_mm_var()?
                    .named_styles()
                    .nth(usize::from(index))
            })
            .filter(|style| {
                // FreeType retains the selected name when the blend stays at
                // the named position or returns to the all-zero blend.
                self.location.ft_coords.iter().all(|value| value.0 == 0)
                    || style
                        .design_coords()
                        .eq(self.location.ft_design.iter().copied())
                    || Location::design_location(
                        self.font,
                        &fvar,
                        fvar.axes().map(|a| fixed_to_f32(a.default)).collect(),
                        style.design_coords().collect(),
                    )
                    .ft_coords
                        == self.location.ft_coords
            });
        let named_part = named.and_then(|style| {
            if (style.psid == 6 || (256..32768).contains(&style.psid))
                && let Some(ps) = name_string(self.font, style.psid)
            {
                return Some(ps);
            }
            let subfamily = name_string(self.font, style.strid)?;
            let mut result = name.clone();
            result.push('-');
            result.extend(subfamily.chars().filter(char::is_ascii_alphanumeric));
            Some(result)
        });
        if let Some(named) = named_part {
            name = named;
        } else {
            for (index, axis) in fvar.axes().enumerate() {
                let value = self
                    .location
                    .ft_design
                    .get(index)
                    .copied()
                    .unwrap_or(axis.default);
                if value == axis.default {
                    continue;
                }
                name.push('_');
                let number = ft_fixed_to_short_decimal(value);
                name.push_str(&number);
                for byte in axis.tag.to_u32().to_be_bytes() {
                    if byte.is_ascii_alphanumeric() {
                        name.push(char::from(byte));
                    }
                }
            }
        }
        if name.len().saturating_add(1) > 127 {
            let mut hashed = name.into_bytes();
            hashed.push(0);
            let [h1, h2, h3, h4] = ft_ps_hash(&hashed);
            name = format!(
                "{}-{h1:08X}{h2:08X}{h3:08X}{h4:08X}...",
                String::from_utf8_lossy(hashed.get(..prefix_len).unwrap_or_default())
            );
        }
        Some(write_name(&name, out))
    }

    /// Evaluate one ItemVariationStore row with the selected reference arithmetic.
    pub fn item_delta<A: Arith>(
        &self,
        kind: StoreKind,
        outer: u16,
        inner: u16,
    ) -> Result<A::Delta, VarError> {
        if A::checks_ft_error()
            && let Some(error) = self.location.ft_error
        {
            return Err(VarError::FtLocation(error));
        }
        let zero = A::finish(A::zero());
        let Some(store) = variation_store(self.font, kind) else {
            return Ok(zero);
        };
        Ok(self.item_delta_from_store::<A>(kind, &store, outer, inner))
    }

    /// Evaluate one ItemVariationStore row with an already-opened store and
    /// the selected reference arithmetic.
    pub fn item_delta_with_store<A: Arith>(
        &self,
        kind: StoreKind,
        store: &ItemVariationStore<'_>,
        outer: u16,
        inner: u16,
    ) -> Result<A::Delta, VarError> {
        if A::checks_ft_error()
            && let Some(error) = self.location.ft_error
        {
            return Err(VarError::FtLocation(error));
        }
        Ok(self.item_delta_from_store::<A>(kind, store, outer, inner))
    }

    fn item_delta_from_store<A: Arith>(
        &self,
        kind: StoreKind,
        store: &ItemVariationStore<'_>,
        outer: u16,
        inner: u16,
    ) -> A::Delta {
        self.item_delta_from_store_cached::<A>(kind, &[], store, outer, inner, None)
    }

    pub(crate) fn item_delta_from_store_cached<A: Arith>(
        &self,
        kind: StoreKind,
        table_bytes: &[u8],
        store: &ItemVariationStore<'_>,
        outer: u16,
        inner: u16,
        cache: Option<&mut StoreCacheEntry<A::Coord, A::Scalar>>,
    ) -> A::Delta {
        let prepared = store
            .item_data(outer)
            .and_then(|d| PreparedItemData::from_data(&d));
        self.item_delta_prepared_cached::<A>(
            kind,
            table_bytes,
            store,
            prepared,
            outer,
            inner,
            cache,
        )
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn item_delta_prepared_cached<A: Arith>(
        &self,
        kind: StoreKind,
        table_bytes: &[u8],
        store: &ItemVariationStore<'_>,
        prepared: Option<PreparedItemData<'_>>,
        outer: u16,
        inner: u16,
        cache: Option<&mut StoreCacheEntry<A::Coord, A::Scalar>>,
    ) -> A::Delta {
        if A::checks_ft_error() && self.location.ft_error.is_some() {
            return A::finish(A::zero());
        }
        let same = self
            .location
            .source
            .is_some_and(|source| source.matches(self.font.sfnt.file(), self.font.face_index));
        if same && let Some(cached) = A::cached(self.location, kind) {
            let Some(data) = prepared else {
                return A::finish(A::zero());
            };
            return item_delta_from_prepared::<A>(&data, cached, outer, inner);
        }
        self.item_delta_evaluated::<A>(table_bytes, store, prepared, outer, inner, cache)
    }

    /// The delta from region scalars that the location does not have.
    #[inline(never)]
    fn item_delta_evaluated<A: Arith>(
        &self,
        table_bytes: &[u8],
        store: &ItemVariationStore<'_>,
        prepared: Option<PreparedItemData<'_>>,
        outer: u16,
        inner: u16,
        cache: Option<&mut StoreCacheEntry<A::Coord, A::Scalar>>,
    ) -> A::Delta {
        if let Some(cache) = cache {
            let cached = cache.resolve::<A>(
                self.font,
                table_bytes,
                store,
                A::coords(self.location),
                A::supplied(self.location),
            );
            let Some(data) = prepared else {
                return A::finish(A::zero());
            };
            return item_delta_from_prepared::<A>(&data, cached, outer, inner);
        }
        let live = OnTheFly::<A>::new(store, A::coords(self.location), A::supplied(self.location));
        item_delta::<A>(store, &live, outer, inner)
    }
}

impl<'data> Font<'data> {
    /// Pair this font with a location. The location may originate from another font.
    #[inline]
    pub fn instance<'font, 'loc, 'source>(
        &'font self,
        location: &'loc Location<'source>,
    ) -> Instance<'font, 'data, 'loc, 'source> {
        Instance {
            font: self,
            location,
        }
    }

    /// Pair this font with the static default location.
    #[inline]
    pub fn default_instance(&self) -> Instance<'_, 'data, 'static, 'static> {
        self.instance(Location::default_ref())
    }
}

mod sealed {
    pub trait Sealed {}
}

/// Arithmetic policy for ItemVariationStore regions and delta rows.
pub trait Arith: sealed::Sealed {
    /// Normalized coordinate type.
    type Coord: Copy + Default + PartialEq;
    /// Region scalar type.
    type Scalar: Copy + Default + PartialEq;
    /// Delta accumulation type.
    type Acc: Copy;
    /// Finished delta type.
    type Delta: Copy;

    /// Scalar one.
    fn one() -> Self::Scalar;
    /// Fold one region axis into the accumulated scalar.
    fn fold_region_axis(
        acc: Self::Scalar,
        coord: Self::Coord,
        start: i16,
        peak: i16,
        end: i16,
    ) -> Self::Scalar;
    /// Initial delta accumulator.
    fn zero() -> Self::Acc;
    /// Add a scalar times an integer delta in column order.
    fn mul_add(acc: Self::Acc, scalar: Self::Scalar, delta: i32) -> Self::Acc;
    /// Finish the accumulated delta.
    fn finish(acc: Self::Acc) -> Self::Delta;
    /// Normalized coordinates for this arithmetic policy.
    fn coords<'a>(location: &'a Location<'_>) -> &'a [Self::Coord];
    /// Cached scalars for this arithmetic policy.
    fn cached<'a>(
        location: &'a Location<'_>,
        kind: StoreKind,
    ) -> Option<&'a StoreScalars<Self::Scalar>>;
    /// Whether this policy evaluates region scalars for the location.
    fn supplied(location: &Location<'_>) -> bool;
    /// Whether a FreeType location error prevents evaluation.
    fn checks_ft_error() -> bool;
}

/// HarfBuzz's f32 ItemVariationStore arithmetic.
#[derive(Clone, Copy, Debug)]
pub struct HbF32;
/// HarfBuzz's f32 region scalars and f64 delta sum.
#[derive(Clone, Copy, Debug)]
pub struct HbF64;
/// FreeType's 16.16 scalars and 64-bit delta sum.
#[derive(Clone, Copy, Debug)]
pub struct Ft;

impl sealed::Sealed for HbF32 {}
impl sealed::Sealed for HbF64 {}
impl sealed::Sealed for Ft {}

fn hb_fold(acc: f32, coord: i32, start: i16, peak: i16, end: i16) -> f32 {
    let peak = i32::from(peak);
    if peak == 0 || coord == peak {
        return acc;
    }
    if coord == 0 {
        return 0.0;
    }
    let (start, end) = (i32::from(start), i32::from(end));
    if start > peak || peak > end || (start < 0 && end > 0) {
        return acc;
    }
    if coord <= start || end <= coord {
        return 0.0;
    }
    let factor = if coord < peak {
        i32_to_f32(coord.wrapping_sub(start)) / i32_to_f32(peak.wrapping_sub(start))
    } else {
        i32_to_f32(end.wrapping_sub(coord)) / i32_to_f32(end.wrapping_sub(peak))
    };
    acc * factor
}

fn ft_fold(acc: i32, coord: i32, start: i16, peak: i16, end: i16) -> i32 {
    let (start, mut peak, end) = (
        i32::from(start).saturating_mul(4),
        i32::from(peak).saturating_mul(4),
        i32::from(end).saturating_mul(4),
    );
    if start > peak || peak > end || (start < 0 && end > 0) {
        peak = 0;
    }
    if peak == coord || peak == 0 {
        return acc;
    }
    if coord <= start || coord >= end {
        return 0;
    }
    if coord < peak {
        mul_div(acc, coord.wrapping_sub(start), peak.wrapping_sub(start))
    } else {
        mul_div(acc, end.wrapping_sub(coord), end.wrapping_sub(peak))
    }
}

impl Arith for HbF32 {
    type Coord = i32;
    type Scalar = f32;
    type Acc = f32;
    type Delta = f32;
    fn one() -> f32 {
        1.0
    }
    fn fold_region_axis(acc: f32, coord: i32, start: i16, peak: i16, end: i16) -> f32 {
        hb_fold(acc, coord, start, peak, end)
    }
    fn zero() -> f32 {
        0.0
    }
    fn mul_add(acc: f32, scalar: f32, delta: i32) -> f32 {
        acc + scalar * i32_to_f32(delta)
    }
    fn finish(acc: f32) -> f32 {
        acc
    }
    fn coords<'a>(location: &'a Location<'_>) -> &'a [i32] {
        &location.hb_coords
    }
    fn cached<'a>(location: &'a Location<'_>, kind: StoreKind) -> Option<&'a StoreScalars<f32>> {
        location
            .hb_scalars
            .get(kind.index())
            .and_then(Option::as_ref)
    }
    fn supplied(_: &Location<'_>) -> bool {
        true
    }
    fn checks_ft_error() -> bool {
        false
    }
}

impl Arith for HbF64 {
    type Coord = i32;
    type Scalar = f32;
    type Acc = f64;
    type Delta = f64;
    fn one() -> f32 {
        1.0
    }
    fn fold_region_axis(acc: f32, coord: i32, start: i16, peak: i16, end: i16) -> f32 {
        hb_fold(acc, coord, start, peak, end)
    }
    fn zero() -> f64 {
        0.0
    }
    fn mul_add(acc: f64, scalar: f32, delta: i32) -> f64 {
        acc + f64::from(scalar) * f64::from(delta)
    }
    fn finish(acc: f64) -> f64 {
        acc
    }
    fn coords<'a>(location: &'a Location<'_>) -> &'a [i32] {
        &location.hb_coords
    }
    fn cached<'a>(location: &'a Location<'_>, kind: StoreKind) -> Option<&'a StoreScalars<f32>> {
        location
            .hb_scalars
            .get(kind.index())
            .and_then(Option::as_ref)
    }
    fn supplied(_: &Location<'_>) -> bool {
        true
    }
    fn checks_ft_error() -> bool {
        false
    }
}

impl Arith for Ft {
    type Coord = Fixed;
    type Scalar = i32;
    type Acc = i64;
    type Delta = i32;
    fn one() -> i32 {
        0x10000
    }
    fn fold_region_axis(acc: i32, coord: Fixed, start: i16, peak: i16, end: i16) -> i32 {
        ft_fold(acc, coord.0, start, peak, end)
    }
    fn zero() -> i64 {
        0
    }
    fn mul_add(acc: i64, scalar: i32, delta: i32) -> i64 {
        acc.wrapping_add(i64::from(scalar).wrapping_mul(i64::from(delta)))
    }
    fn finish(acc: i64) -> i32 {
        // FreeType casts the rounded FT_INT64 to a 32-bit delta before shifting.
        #[allow(clippy::cast_possible_truncation)]
        let low = acc.wrapping_add(0x8000) as i32;
        low >> 16
    }
    fn coords<'a>(location: &'a Location<'_>) -> &'a [Fixed] {
        &location.ft_coords
    }
    fn cached<'a>(location: &'a Location<'_>, kind: StoreKind) -> Option<&'a StoreScalars<i32>> {
        location
            .ft_scalars
            .get(kind.index())
            .and_then(Option::as_ref)
    }
    fn supplied(location: &Location<'_>) -> bool {
        location.ft_coords_supplied
    }
    fn checks_ft_error() -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct ActiveCol<S> {
    row_offset: u32,
    width: u8, // 1 = i8, 2 = i16, 4 = i32
    scalar: S,
}

/// Dense region scalars, stored once per ItemVariationStore and location.
#[derive(Clone, Debug, Default)]
pub struct StoreScalars<S> {
    regions: Vec<S>,
    all_zero: bool,
    active_cols: Vec<ActiveCol<S>>,
    outer0_len: u32,
    outer_ranges: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ScratchKey<C> {
    pub(crate) active: bool,
    file_ptr: usize,
    file_len: usize,
    face_index: u32,
    table_ptr: usize,
    table_len: usize,
    supplied: bool,
    coords: Vec<C>,
}

impl<C: Copy + PartialEq> ScratchKey<C> {
    pub(crate) fn update_if_miss(
        &mut self,
        font: &Font<'_>,
        table_bytes: &[u8],
        supplied: bool,
        coords: &[C],
    ) -> bool {
        let file = font.sfnt.file();
        let file_ptr = file.as_ptr().addr();
        let file_len = file.len();
        let table_ptr = table_bytes.as_ptr().addr();
        let table_len = table_bytes.len();
        if self.active
            && self.file_ptr == file_ptr
            && self.file_len == file_len
            && self.face_index == font.face_index
            && self.table_ptr == table_ptr
            && self.table_len == table_len
            && self.supplied == supplied
            && self.coords.as_slice() == coords
        {
            return false;
        }
        self.active = true;
        self.file_ptr = file_ptr;
        self.file_len = file_len;
        self.face_index = font.face_index;
        self.table_ptr = table_ptr;
        self.table_len = table_len;
        self.supplied = supplied;
        self.coords.clear();
        self.coords.extend_from_slice(coords);
        true
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct StoreCacheEntry<C, S> {
    pub(crate) key: ScratchKey<C>,
    scalars: StoreScalars<S>,
}

impl<C: Copy + PartialEq, S: Copy + Default + PartialEq> StoreCacheEntry<C, S> {
    pub(crate) fn resolve<A: Arith<Coord = C, Scalar = S>>(
        &mut self,
        font: &Font<'_>,
        table_bytes: &[u8],
        store: &ItemVariationStore<'_>,
        coords: &[C],
        supplied: bool,
    ) -> &StoreScalars<S> {
        if self.key.update_if_miss(font, table_bytes, supplied, coords) {
            self.scalars = StoreScalars::from_store_active_only::<A>(store, coords, supplied);
        }
        &self.scalars
    }
}

impl<S: Copy + Default + PartialEq> StoreScalars<S> {
    fn from_store_active_only<A: Arith<Scalar = S>>(
        store: &ItemVariationStore<'_>,
        coords: &[A::Coord],
        coords_supplied: bool,
    ) -> Self {
        let region_count = usize::from(store.region_count());
        if region_count > 32 {
            return Self::from_store::<A>(store, coords, coords_supplied);
        }
        let mut stack_regions = [S::default(); 32];
        let mut all_zero = true;
        if let Some(dst) = stack_regions.get_mut(..region_count) {
            for (index, slot) in dst.iter_mut().enumerate() {
                let s = region_scalar::<A>(
                    store.region(u16::try_from(index).unwrap_or(u16::MAX)),
                    coords,
                    coords_supplied,
                );
                if s != S::default() {
                    all_zero = false;
                }
                *slot = s;
            }
        }
        if all_zero {
            return Self {
                regions: Vec::new(),
                all_zero: true,
                active_cols: Vec::new(),
                outer0_len: 0,
                outer_ranges: Vec::new(),
            };
        }
        let (active_cols, outer0_len, outer_ranges) =
            Self::build_active(stack_regions.get(..region_count).unwrap_or(&[]), store);
        Self {
            regions: Vec::new(),
            all_zero: false,
            active_cols,
            outer0_len,
            outer_ranges,
        }
    }

    fn build_active(
        region_slice: &[S],
        store: &ItemVariationStore<'_>,
    ) -> (Vec<ActiveCol<S>>, u32, Vec<(u32, u32)>) {
        let data_count = store.data_count();
        let mut active_count = 0usize;
        for outer in 0..data_count {
            if let Some(data) = store.item_data(outer)
                && data.row_layout().is_some()
            {
                let count = data.region_index_count();
                for col in 0..count {
                    let Some(region) = data.region_index(usize::from(col)) else {
                        break;
                    };
                    if region_slice
                        .get(usize::from(region))
                        .copied()
                        .unwrap_or_default()
                        != S::default()
                    {
                        active_count = active_count.saturating_add(1);
                    }
                }
            }
        }
        let mut active_cols = Vec::with_capacity(active_count);
        let mut outer0_len = 0u32;
        let mut outer_ranges = if data_count > 1 {
            Vec::with_capacity(usize::from(data_count))
        } else {
            Vec::new()
        };
        for outer in 0..data_count {
            let start = u32::try_from(active_cols.len()).unwrap_or(u32::MAX);
            if let Some(data) = store.item_data(outer)
                && let Some((_row_size, words, long)) = data.row_layout()
            {
                let count = data.region_index_count();
                let big: u32 = if long { 4 } else { 2 };
                let small: u32 = if long { 2 } else { 1 };
                let big_w = u8::try_from(big).unwrap_or(4);
                let small_w = u8::try_from(small).unwrap_or(1);
                let words_bytes = u32::from(words).saturating_mul(big);
                for col in 0..count {
                    let Some(region) = data.region_index(usize::from(col)) else {
                        break;
                    };
                    let scalar = region_slice
                        .get(usize::from(region))
                        .copied()
                        .unwrap_or_default();
                    if scalar == S::default() {
                        continue;
                    }
                    let (row_offset, width) = if col < words {
                        (u32::from(col).saturating_mul(big), big_w)
                    } else {
                        let tail_col = col.saturating_sub(words);
                        (
                            words_bytes.saturating_add(u32::from(tail_col).saturating_mul(small)),
                            small_w,
                        )
                    };
                    active_cols.push(ActiveCol {
                        row_offset,
                        width,
                        scalar,
                    });
                }
            }
            let end = u32::try_from(active_cols.len()).unwrap_or(u32::MAX);
            if data_count <= 1 {
                if outer == 0 {
                    outer0_len = end;
                }
            } else {
                outer_ranges.push((start, end));
            }
        }
        (active_cols, outer0_len, outer_ranges)
    }

    /// Evaluate every region with `A` and keep scalars in region-number order.
    pub fn from_store<A: Arith<Scalar = S>>(
        store: &ItemVariationStore<'_>,
        coords: &[A::Coord],
        coords_supplied: bool,
    ) -> Self {
        let regions: Vec<S> = (0..store.region_count())
            .map(|index| region_scalar::<A>(store.region(index), coords, coords_supplied))
            .collect();
        let all_zero = regions.iter().all(|value| *value == S::default());
        if all_zero {
            return Self {
                regions,
                all_zero: true,
                active_cols: Vec::new(),
                outer0_len: 0,
                outer_ranges: Vec::new(),
            };
        }
        let (active_cols, outer0_len, outer_ranges) = Self::build_active(&regions, store);
        Self {
            regions,
            all_zero: false,
            active_cols,
            outer0_len,
            outer_ranges,
        }
    }

    /// The scalar of every region, in table order.
    pub fn regions(&self) -> &[S] {
        &self.regions
    }
    /// True when every region has a zero scalar.
    pub fn all_zero(&self) -> bool {
        self.all_zero
    }
}

fn region_scalar<A: Arith>(
    region: Option<Region<'_>>,
    coords: &[A::Coord],
    supplied: bool,
) -> A::Scalar {
    if !supplied {
        return A::Scalar::default();
    }
    let Some(region) = region else {
        return A::Scalar::default();
    };
    let mut value = A::one();
    let mut coord_iter = coords.iter();
    for &[s0, s1, p0, p1, e0, e1] in region.axes_raw() {
        let start = i16::from_be_bytes([s0, s1]);
        let peak = i16::from_be_bytes([p0, p1]);
        let end = i16::from_be_bytes([e0, e1]);
        let coord = coord_iter.next().copied().unwrap_or_default();
        value = A::fold_region_axis(value, coord, start, peak, end);
        if value == A::Scalar::default() {
            break;
        }
    }
    value
}

pub(crate) trait ScalarSource<S> {
    fn scalar(&self, region: u16) -> S;
    fn all_zero(&self) -> bool;
}

/// The borrowed source of a location's cached coefficients.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SourceFont<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) face_index: u32,
}

impl SourceFont<'_> {
    pub(crate) fn matches(&self, data: &[u8], face_index: u32) -> bool {
        self.face_index == face_index && core::ptr::eq(self.data, data)
    }
}

/// Computes region coefficients against the target store when the source differs.
pub(crate) struct OnTheFly<'a, 'b, A: Arith> {
    store: &'a ItemVariationStore<'b>,
    coords: &'a [A::Coord],
    supplied: bool,
}

impl<'a, 'b, A: Arith> OnTheFly<'a, 'b, A> {
    pub(crate) fn new(
        store: &'a ItemVariationStore<'b>,
        coords: &'a [A::Coord],
        supplied: bool,
    ) -> Self {
        Self {
            store,
            coords,
            supplied,
        }
    }
}

impl<A: Arith> ScalarSource<A::Scalar> for OnTheFly<'_, '_, A> {
    fn scalar(&self, region: u16) -> A::Scalar {
        region_scalar::<A>(self.store.region(region), self.coords, self.supplied)
    }
    fn all_zero(&self) -> bool {
        !self.supplied || self.store.region_count() == 0
    }
}

impl<S: Copy + Default + PartialEq> ScalarSource<S> for StoreScalars<S> {
    fn scalar(&self, region: u16) -> S {
        self.regions
            .get(usize::from(region))
            .copied()
            .unwrap_or_default()
    }
    fn all_zero(&self) -> bool {
        self.all_zero
    }
}

#[inline]
fn col_delta(row: &[u8], row_offset: u32, width: u8) -> Option<i32> {
    let off = usize::try_from(row_offset).ok()?;
    match width {
        1 => sofel_read::be::i8_at(row, off).map(i32::from),
        2 => sofel_read::be::i16_at(row, off).map(i32::from),
        _ => sofel_read::be::i32_at(row, off),
    }
}

#[inline]
fn item_delta_from_prepared<A: Arith>(
    data: &PreparedItemData<'_>,
    scalars: &StoreScalars<A::Scalar>,
    outer: u16,
    inner: u16,
) -> A::Delta {
    let zero = A::finish(A::zero());
    if scalars.all_zero {
        return zero;
    }
    let Some(row) = data.row(inner) else {
        return zero;
    };
    let range = if scalars.outer_ranges.is_empty() {
        (outer == 0).then_some((0, scalars.outer0_len))
    } else {
        scalars.outer_ranges.get(usize::from(outer)).copied()
    };
    let Some((start, end)) = range else {
        return zero;
    };
    let (Ok(start), Ok(end)) = (usize::try_from(start), usize::try_from(end)) else {
        return zero;
    };
    let Some(cols) = scalars.active_cols.get(start..end) else {
        return zero;
    };
    let mut sum = A::zero();
    for col in cols {
        let Some(delta) = col_delta(row, col.row_offset, col.width) else {
            return zero;
        };
        sum = A::mul_add(sum, col.scalar, delta);
    }
    A::finish(sum)
}

/// Evaluate a delta row using dense region scalars or on-the-fly scalars.
pub(crate) fn item_delta<A: Arith>(
    store: &ItemVariationStore<'_>,
    source: &impl ScalarSource<A::Scalar>,
    outer: u16,
    inner: u16,
) -> A::Delta {
    let zero = A::finish(A::zero());
    if source.all_zero() {
        return zero;
    }
    let Some(data) = store.item_data(outer) else {
        return zero;
    };
    let Some((_, words, long)) = data.row_layout() else {
        return zero;
    };
    let Some(prepared) = PreparedItemData::from_data(&data) else {
        return zero;
    };
    let Some(row) = prepared.row(inner) else {
        return zero;
    };
    let words = usize::from(words);
    let regions = data.region_indices();
    let split = words.saturating_mul(if long { 4 } else { 2 });
    let Some((word_bytes, byte_bytes)) = row.split_at_checked(split) else {
        return zero;
    };
    let (word_regs, byte_regs) = regions.split_at_checked(words).unwrap_or((regions, &[]));
    let mut sum = A::zero();
    if long {
        for (&reg_bytes, chunk) in word_regs.iter().zip(word_bytes.as_chunks::<4>().0) {
            let delta = i32::from_be_bytes(*chunk);
            if delta == 0 {
                continue;
            }
            let scalar = source.scalar(u16::from_be_bytes(reg_bytes));
            if scalar != A::Scalar::default() {
                sum = A::mul_add(sum, scalar, delta);
            }
        }
        for (&reg_bytes, chunk) in byte_regs.iter().zip(byte_bytes.as_chunks::<2>().0) {
            let delta = i32::from(i16::from_be_bytes(*chunk));
            if delta == 0 {
                continue;
            }
            let scalar = source.scalar(u16::from_be_bytes(reg_bytes));
            if scalar != A::Scalar::default() {
                sum = A::mul_add(sum, scalar, delta);
            }
        }
    } else {
        for (&reg_bytes, chunk) in word_regs.iter().zip(word_bytes.as_chunks::<2>().0) {
            let delta = i32::from(i16::from_be_bytes(*chunk));
            if delta == 0 {
                continue;
            }
            let scalar = source.scalar(u16::from_be_bytes(reg_bytes));
            if scalar != A::Scalar::default() {
                sum = A::mul_add(sum, scalar, delta);
            }
        }
        for (&reg_bytes, &byte) in byte_regs.iter().zip(byte_bytes) {
            let delta = i32::from(i8::from_be_bytes([byte]));
            if delta == 0 {
                continue;
            }
            let scalar = source.scalar(u16::from_be_bytes(reg_bytes));
            if scalar != A::Scalar::default() {
                sum = A::mul_add(sum, scalar, delta);
            }
        }
    }
    A::finish(sum)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use sofel_read::item_variation::ItemVariationStore;

    #[test]
    fn adr0049_i1_direct_slots_hit_collision_and_sentinel() {
        let mut slots = AdvanceSlots::new();
        let mut computed = 0;
        for glyph in 0..128 {
            assert_eq!(
                slots.get_or_compute(glyph, || {
                    computed += 1;
                    glyph + 10
                }),
                glyph + 10
            );
        }
        assert_eq!(computed, 128);
        for glyph in 0..128 {
            assert_eq!(
                slots.get_or_compute(glyph, || {
                    computed += 1;
                    0
                }),
                glyph + 10
            );
        }
        assert_eq!(computed, 128);
        assert_eq!(
            slots.get_or_compute(128, || {
                computed += 1;
                138
            }),
            138
        );
        assert_eq!(
            slots.get_or_compute(0, || {
                computed += 1;
                10
            }),
            10
        );
        assert_eq!(computed, 130);
        for _ in 0..2 {
            assert_eq!(
                slots.get_or_compute(u32::MAX, || {
                    computed += 1;
                    7
                }),
                7
            );
        }
        assert_eq!(computed, 132);
    }

    #[test]
    fn adr0049_i2_cache_is_send_and_sync() {
        fn require_send_sync<T: Send + Sync>() {}
        require_send_sync::<AdvanceCache<'static, 'static, 'static, 'static>>();
        assert_eq!(core::mem::size_of::<AdvanceSlots>(), 1024);
        assert_eq!(
            core::mem::size_of::<AdvanceCache<'static, 'static, 'static, 'static>>(),
            1024 + core::mem::size_of::<Instance<'static, 'static, 'static, 'static>>()
        );
    }

    fn store(row: &[u8]) -> alloc::vec::Vec<u8> {
        let mut data = alloc::vec![
            0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, // store header
            0, 1, 0, 1, 0, 0, 0, 8, 0, 16, // region: [0, 8, 16]
            0, 1, 0, 1, 0, 1, 0, 0, // one item, one 16-bit delta, region 0
        ];
        data.extend_from_slice(row);
        data
    }

    #[test]
    fn adr0030_i1_ft_cumulative_rounding() {
        let first = Ft::fold_region_axis(0x10000, Fixed(16), 0, 8, 16);
        assert_eq!(first, 32768);
        assert_eq!(Ft::fold_region_axis(first, Fixed(4), 0, 6, 12), 5461);
        assert_eq!(HbF32::fold_region_axis(1.0, 4, 0, 8, 16), 0.5);
        assert_eq!(HbF64::fold_region_axis(1.0, 4, 0, 8, 16), 0.5);
    }

    #[test]
    fn adr0030_i1_item_finish_and_order() {
        assert_eq!(Ft::finish(Ft::mul_add(0, 32768, 7)), 4);
        assert_eq!(HbF32::finish(HbF32::mul_add(0.0, 0.5, 7)), 3.5);
        assert_eq!(HbF64::finish(HbF64::mul_add(0.0, 0.5, 7)), 3.5);
    }

    #[test]
    fn adr0030_i1_mixed_width_rows_keep_column_order_and_ft_rounding() {
        // All columns use the same region at its peak. The first word is
        // followed by short deltas (16/8 bits, or 32/16 with LONG_WORDS).
        for (words, row, sum) in [
            (1u16, &[0xff, 0x00, 0xff, 2][..], -255),
            (0x8001, &[0, 1, 0, 0, 0xff, 0xff, 0, 2][..], 65_537),
        ] {
            let mut bytes = store(&[]);
            bytes.truncate(24);
            bytes.extend_from_slice(&words.to_be_bytes());
            bytes.extend_from_slice(&[0, 3, 0, 0, 0, 0, 0, 0]);
            bytes.extend_from_slice(row);
            let view = ItemVariationStore::new(&bytes).unwrap();
            let full = OnTheFly::<HbF64>::new(&view, &[8], true);
            assert_eq!(item_delta::<HbF64>(&view, &full, 0, 0), f64::from(sum));
            let fixed = OnTheFly::<Ft>::new(&view, &[Fixed(32)], true);
            assert_eq!(
                item_delta::<Ft>(&view, &fixed, 0, 0),
                if words == 1 { -255 } else { 1 }
            );
        }
        let mut bytes = store(&[]);
        bytes.truncate(24);
        bytes.extend_from_slice(&[0x80, 3, 0, 3, 0, 0, 0, 0, 0, 0]);
        for delta in [100_000_000i32, 1, -100_000_000] {
            bytes.extend_from_slice(&delta.to_be_bytes());
        }
        let view = ItemVariationStore::new(&bytes).unwrap();
        let single = OnTheFly::<HbF32>::new(&view, &[8], true);
        let double = OnTheFly::<HbF64>::new(&view, &[8], true);
        assert_eq!(item_delta::<HbF32>(&view, &single, 0, 0), 0.0);
        assert_eq!(item_delta::<HbF64>(&view, &double, 0, 0), 1.0);

        for (acc, expected) in [
            (0x7fff, 0),
            (0x8000, 1),
            (0x8001, 1),
            (-0x8001, -1),
            (-0x8000, 0),
            (0x7fff_8000, -32768),
        ] {
            assert_eq!(Ft::finish(acc), expected);
        }
    }

    #[test]
    fn adr0030_i5_i9_delta_boundaries_and_dense_regions() {
        let bytes = store(&7i16.to_be_bytes());
        let view = ItemVariationStore::new(&bytes).unwrap();
        let scalars = StoreScalars::<f32>::from_store::<HbF32>(&view, &[4], true);
        assert_eq!(scalars.regions().len(), 1);
        assert_eq!(item_delta::<HbF32>(&view, &scalars, 0, 0), 3.5);
        assert_eq!(item_delta::<HbF32>(&view, &scalars, 0, 1), 0.0);
        assert_eq!(
            item_delta::<HbF32>(&view, &scalars, u16::MAX, u16::MAX),
            0.0
        );
        let cut = store(&[0]);
        let cut = ItemVariationStore::new(&cut).unwrap();
        assert_eq!(item_delta::<HbF32>(&cut, &scalars, 0, 0), 0.0);
    }

    fn compare_sources<A: Arith>(
        view: &ItemVariationStore<'_>,
        coords: &[A::Coord],
        supplied: bool,
        outer: u16,
        inner: u16,
    ) where
        A::Delta: core::fmt::Debug + PartialEq,
    {
        let cached = StoreScalars::<A::Scalar>::from_store::<A>(view, coords, supplied);
        let live = OnTheFly::<A>::new(view, coords, supplied);
        assert_eq!(
            item_delta::<A>(view, &cached, outer, inner),
            item_delta::<A>(view, &live, outer, inner)
        );
    }

    #[test]
    fn adr0030_i2_cached_equals_on_the_fly() {
        let mut seed = 27_u32;
        for i in 0..1000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let octets = seed.to_le_bytes();
            let mut bytes = store(&octets[..2]);
            if i % 7 == 0 {
                bytes
                    .get_mut(16..22)
                    .unwrap()
                    .copy_from_slice(&[0xff, 0xff, 0, 8, 0, 16]);
            }
            if i % 11 == 0 {
                bytes
                    .get_mut(28..30)
                    .unwrap()
                    .copy_from_slice(&u16::MAX.to_be_bytes());
            }
            let view = ItemVariationStore::new(&bytes).unwrap();
            let coord = match i % 5 {
                0 | 1 => 0,
                _ => i32::from(octets[2] % 24) - 4,
            };
            let hb = [coord];
            let ft = [Fixed(coord * 4)];
            let empty = i % 5 == 0;
            let outer = if i % 17 == 0 { u16::MAX } else { 0 };
            let inner = if i % 19 == 0 { 1 } else { 0 };
            compare_sources::<HbF32>(&view, if empty { &[] } else { &hb }, !empty, outer, inner);
            compare_sources::<HbF64>(&view, if empty { &[] } else { &hb }, !empty, outer, inner);
            compare_sources::<Ft>(&view, if empty { &[] } else { &ft }, !empty, outer, inner);
        }
    }

    #[test]
    fn adr0030_i9_shared_data_memory() {
        let single = store(&7i16.to_be_bytes());
        for count in [1_u16, u16::MAX] {
            let regions_offset = 8 + 4 * u32::from(count);
            let mut bytes = Vec::from(1u16.to_be_bytes());
            bytes.extend_from_slice(&regions_offset.to_be_bytes());
            bytes.extend_from_slice(&count.to_be_bytes());
            let data_offset = (regions_offset + 10).to_be_bytes();
            for _ in 0..count {
                bytes.extend_from_slice(&data_offset);
            }
            bytes.extend_from_slice(single.get(12..).unwrap());
            let view = ItemVariationStore::new(&bytes).unwrap();
            let scalars = StoreScalars::<f32>::from_store::<HbF32>(&view, &[4], true);
            assert_eq!(scalars.regions(), &[0.5]);
            assert_eq!(item_delta::<HbF32>(&view, &scalars, count - 1, 0), 3.5);
        }
    }

    #[test]
    fn adr0030_i3_source_identity_checks_slice_and_face() {
        let data = [1, 2, 3, 4];
        let copy = data;
        let source = SourceFont {
            data: &data,
            face_index: 1,
        };
        assert!(source.matches(&data, 1));
        assert!(!source.matches(&data, 0));
        assert!(!source.matches(&data[..3], 1));
        assert!(!source.matches(&copy, 1));
    }

    #[test]
    #[allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation)]
    fn adr0248_i1_on_the_fly_all_zero_boundaries() {
        let build_store = |regions: &[(i16, i16, i16)], deltas: &[(u16, i16)]| -> Vec<u8> {
            let data_offset = 12usize;
            let region_list_offset = 12 + 6 + deltas.len() * 3;
            let mut out = Vec::new();
            out.extend_from_slice(&1u16.to_be_bytes());
            out.extend_from_slice(&(region_list_offset as u32).to_be_bytes());
            out.extend_from_slice(&1u16.to_be_bytes());
            out.extend_from_slice(&(data_offset as u32).to_be_bytes());
            // ItemVariationData (outer = 0, item_count = 1, short_delta_count = 0)
            out.extend_from_slice(&1u16.to_be_bytes());
            out.extend_from_slice(&0u16.to_be_bytes());
            out.extend_from_slice(&(deltas.len() as u16).to_be_bytes());
            for (region_idx, _) in deltas {
                out.extend_from_slice(&region_idx.to_be_bytes());
            }
            for (_, delta) in deltas {
                out.extend_from_slice(&i8::try_from(*delta).unwrap().to_be_bytes());
            }
            while out.len() < region_list_offset {
                out.push(0);
            }
            // RegionList: axis_count = 1
            out.extend_from_slice(&1u16.to_be_bytes());
            out.extend_from_slice(&(regions.len() as u16).to_be_bytes());
            for &(start, peak, end) in regions {
                out.extend_from_slice(&start.to_be_bytes());
                out.extend_from_slice(&peak.to_be_bytes());
                out.extend_from_slice(&end.to_be_bytes());
            }
            out
        };

        // Case 1: MVAR peak == 0 region evaluates to 1 even at coords = &[0] / &[] when supplied = true.
        let mvar_bytes = build_store(&[(0, 0, 0)], &[(0, 42)]);
        let mvar_view = ItemVariationStore::new(&mvar_bytes).unwrap();
        compare_sources::<HbF32>(&mvar_view, &[0], true, 0, 0);
        compare_sources::<HbF32>(&mvar_view, &[], true, 0, 0);
        compare_sources::<HbF32>(&mvar_view, &[], false, 0, 0);
        compare_sources::<Ft>(&mvar_view, &[Fixed(0)], true, 0, 0);
        compare_sources::<Ft>(&mvar_view, &[], false, 0, 0);
        assert_eq!(
            item_delta::<HbF32>(
                &mvar_view,
                &OnTheFly::<HbF32>::new(&mvar_view, &[0], true),
                0,
                0
            ),
            42.0
        );
        assert_eq!(
            item_delta::<HbF32>(
                &mvar_view,
                &OnTheFly::<HbF32>::new(&mvar_view, &[], false),
                0,
                0
            ),
            0.0
        );

        // Case 2: Invalid FT region (start > peak) resets peak=0 in ft_fold -> scalar=1 at coord=0.
        let invalid_ft_bytes = build_store(&[(0x2000, 0x1000, 0x4000)], &[(0, 17)]);
        let invalid_ft_view = ItemVariationStore::new(&invalid_ft_bytes).unwrap();
        compare_sources::<Ft>(&invalid_ft_view, &[Fixed(0)], true, 0, 0);
        compare_sources::<Ft>(&invalid_ft_view, &[Fixed(0)], false, 0, 0);
        assert_eq!(
            item_delta::<Ft>(
                &invalid_ft_view,
                &OnTheFly::<Ft>::new(&invalid_ft_view, &[Fixed(0)], true),
                0,
                0
            ),
            17
        );

        // Case 3: Empty RegionList (region_count == 0) with corrupt region index returns 0.
        let empty_regions_bytes = build_store(&[], &[(0, 99)]);
        let empty_view = ItemVariationStore::new(&empty_regions_bytes).unwrap();
        compare_sources::<HbF32>(&empty_view, &[0x4000], true, 0, 0);
        compare_sources::<Ft>(&empty_view, &[Fixed(0x10000)], true, 0, 0);

        // Case 4: Mixed active and zero regions.
        let mixed_bytes = build_store(&[(0, 0x4000, 0x4000), (-0x4000, -0x4000, 0)], &[(1, -12)]);
        let mixed_view = ItemVariationStore::new(&mixed_bytes).unwrap();
        compare_sources::<HbF32>(&mixed_view, &[0x4000], true, 0, 0);
        compare_sources::<HbF32>(&mixed_view, &[-0x2000], true, 0, 0);
        compare_sources::<Ft>(&mixed_view, &[Fixed(-0x8000)], true, 0, 0);
    }
}
