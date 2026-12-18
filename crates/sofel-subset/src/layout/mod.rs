//! GDEF, GSUB and GPOS: the layout closure and subsetting, as HarfBuzz
//! 15.1.0's `hb-subset-plan-layout.cc`, `hb-ot-layout-common.hh`,
//! `hb-ot-layout-gsubgpos.hh`, `OT/Layout/GSUB/`, `OT/Layout/GPOS/` and
//! `OT/Layout/GDEF/GDEF.hh` (ADR 0022, stage 3).

pub(crate) mod closure;
pub(crate) mod common;
pub(crate) mod context;
pub(crate) mod data;
mod feature_variations11;
pub(crate) mod gdef;
pub(crate) mod gpos;
pub(crate) mod gsub;
pub(crate) mod plan;
pub(crate) mod prepared;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use crate::bits::BitSet;
use data::D;
use sofel_font::read::feature_variations::{Condition, FeatureVariations};

/// HarfBuzz's limits (`src/hb-limits.hh`) used by the layout code.
pub(crate) mod limits {
    /// `HB_MAX_NESTING_LEVEL`.
    pub const MAX_NESTING_LEVEL: u32 = 64;
    /// `HB_CLOSURE_MAX_STAGES`.
    pub const CLOSURE_MAX_STAGES: u32 = 12;
    /// `HB_MAX_SCRIPTS`.
    pub const MAX_SCRIPTS: u32 = 500;
    /// `HB_MAX_LANGSYS`.
    pub const MAX_LANGSYS: u32 = 2000;
    /// `HB_MAX_LANGSYS_FEATURE_COUNT`.
    pub const MAX_LANGSYS_FEATURE_COUNT: u32 = 50000;
    /// `HB_MAX_FEATURE_INDICES`.
    pub const MAX_FEATURE_INDICES: u32 = 8000;
    /// `HB_MAX_LOOKUP_VISIT_COUNT`.
    pub const MAX_LOOKUP_VISIT_COUNT: u32 = 35000;
}

/// What the plan decided for one of GSUB and GPOS (the `gsub_*` and
/// `gpos_*` members of `hb_subset_plan_t`).
#[derive(Clone, Debug, Default)]
pub(crate) struct LayoutPlan {
    pub retained_conditions: Option<BTreeMap<u32, Vec<u16>>>,
    pub fixed_conditions: bool,
    pub universal_record: Option<usize>,
    /// Old lookup index to new (`gsub_lookups`).
    pub lookups: BTreeMap<u32, u32>,
    /// Active lookup indices per feature after every axis is fixed.
    pub lookup_variations: BTreeMap<u32, Vec<u32>>,
    /// Old feature index to new, duplicates left out (`gsub_features`).
    pub features: BTreeMap<u32, u32>,
    /// Old feature index to new, duplicates mapped to the feature they
    /// duplicate (`gsub_features_w_duplicates`).
    pub features_w_dups: BTreeMap<u32, u32>,
    /// Script index to the indices of its kept language systems
    /// (`gsub_langsys`).
    pub langsys: BTreeMap<u32, BitSet>,
    /// Feature index to the offset (from the start of the table) of the
    /// feature that replaces it, from the FeatureVariations record that
    /// applies at the pinned location (`gsub_feature_substitutes_map`).
    pub substitutes: BTreeMap<u32, usize>,
}

/// The kinds of lookup subtables of GSUB and GPOS.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    SingleSubst,
    MultipleSubst,
    AlternateSubst,
    LigatureSubst,
    Context,
    ChainContext,
    ReverseChain,
    SinglePos,
    PairPos,
    CursivePos,
    MarkBasePos,
    MarkLigPos,
    MarkMarkPos,
    Unknown,
}

/// The extension lookup type of GSUB (7) or GPOS (9).
pub(crate) fn extension_type(gsub: bool) -> u16 {
    if gsub { 7 } else { 9 }
}

/// The kind of a lookup type of GSUB or GPOS.
pub(crate) fn kind(gsub: bool, lookup_type: u16) -> Kind {
    match (gsub, lookup_type) {
        (true, 1) => Kind::SingleSubst,
        (true, 2) => Kind::MultipleSubst,
        (true, 3) => Kind::AlternateSubst,
        (true, 4) => Kind::LigatureSubst,
        (true, 5) | (false, 7) => Kind::Context,
        (true, 6) | (false, 8) => Kind::ChainContext,
        (true, 8) => Kind::ReverseChain,
        (false, 1) => Kind::SinglePos,
        (false, 2) => Kind::PairPos,
        (false, 3) => Kind::CursivePos,
        (false, 4) => Kind::MarkBasePos,
        (false, 5) => Kind::MarkLigPos,
        (false, 6) => Kind::MarkMarkPos,
        _ => Kind::Unknown,
    }
}

/// A GSUB or GPOS table (`GSUBGPOS`), versions 1.0 through 1.2.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Gsubgpos<'a> {
    pub d: D<'a>,
    pub gsub: bool,
}

/// Whether a list's count and records fit in the view (`ArrayOf::sanitize_shallow`).
fn list_fits(list: D<'_>, record: usize) -> bool {
    usize::from(list.u16(0))
        .checked_mul(record)
        .and_then(|n| n.checked_add(2))
        .is_some_and(|n| n <= list.0.len())
}

/// Whether the list at the 16-bit offset at `at16`, or at the 32-bit
/// offset at `at32` when that is used, is null or fits. As in
/// `GSUBGPOS::sanitize`, a non-null 32-bit offset of version 1.2 decides
/// alone, and an offset past the table fails.
fn list_sanitizes(d: D<'_>, wide: bool, at16: usize, at32: usize, record: usize) -> bool {
    let off = if wide && d.u32(at32) != 0 {
        d.u32(at32)
    } else {
        u32::from(d.u16(at16))
    };
    off == 0 || list_fits(d.at(off as usize), record)
}

/// Whether HarfBuzz's sanitizer can accept a GSUB or GPOS table: the
/// version is 1.x, the header fits, and the ScriptList, FeatureList and
/// LookupList arrays fit in the table (`GSUBGPOS::sanitize`). A table that
/// fails is the empty blob to HarfBuzz, which fails the subset
/// (`_hb_subset_table`). The records' targets are not checked here.
pub(crate) fn sanitizes(data: &[u8]) -> bool {
    let d = D(data);
    let version = d.u32(0);
    let size = match version {
        0x0001_0000 => 10,
        0x0001_0001 => 14,
        v if v >> 16 == 1 => 26,
        _ => return false,
    };
    let wide = version >= 0x0001_0002;
    let lookup_record = if wide && d.u32(22) != 0 { 4 } else { 2 };
    data.len() >= size
        && list_sanitizes(d, wide, 4, 14, 6)
        && list_sanitizes(d, wide, 6, 18, 6)
        && list_sanitizes(d, wide, 8, 22, lookup_record)
}

impl<'a> Gsubgpos<'a> {
    /// The table read from `data`: the empty table when HarfBuzz's
    /// sanitizer rejects it (`sanitizes`), as HarfBuzz's accelerator sees it.
    pub fn new(data: &'a [u8], gsub: bool) -> Gsubgpos<'a> {
        let data = if sanitizes(data) { data } else { &[] };
        Gsubgpos { d: D(data), gsub }
    }

    /// The version as `major << 16 | minor`.
    pub fn version(self) -> u32 {
        self.d.u32(0)
    }

    /// The ScriptList.
    pub fn script_list(self) -> D<'a> {
        if self.version() >= 0x0001_0002 && self.d.u32(14) != 0 {
            self.d.off32(14)
        } else {
            self.d.off16(4)
        }
    }

    /// The FeatureList.
    pub fn feature_list(self) -> D<'a> {
        if self.version() >= 0x0001_0002 && self.d.u32(18) != 0 {
            self.d.off32(18)
        } else {
            self.d.off16(6)
        }
    }

    /// The LookupList.
    pub fn lookup_list(self) -> D<'a> {
        if self.version() >= 0x0001_0002 && self.d.u32(22) != 0 {
            self.d.off32(22)
        } else {
            self.d.off16(8)
        }
    }

    /// The FeatureVariations table, empty below version 1.1.
    pub fn feature_variations(self) -> D<'a> {
        if self.version() >= 0x0001_0001 {
            self.d.off32(10)
        } else {
            D(&[])
        }
    }

    /// The checked view of FeatureVariations, if present and readable.
    pub fn feature_variations_view(self) -> Option<FeatureVariations<'a>> {
        FeatureVariations::new(self.feature_variations().0).ok()
    }

    /// Whether every copied condition is known to be independent of the GDEF store.
    pub fn conditions_are_store_independent(self) -> bool {
        let Some(fv) = self.feature_variations_view() else {
            return false;
        };
        let mut inspected = BTreeSet::new();
        let mut independent = |condition: Option<Condition<'_>>| {
            condition.is_none_or(|c| condition_is_store_independent(c, &mut inspected))
        };
        for i in 0..fv.len() {
            let Some(Ok(set)) = fv.record(i).map(|r| r.conditions()) else {
                return false;
            };
            if let Some(set) = set
                && !(0..set.len()).all(|j| set.condition(j).is_ok_and(&mut independent))
            {
                return false;
            }
        }
        for i in 0..fv.lookup_record_count() {
            let Some(Ok(table)) = fv.lookup_record(i).map(|r| r.feature_lookups()) else {
                return false;
            };
            if let Some(table) = table
                && (table.version() != 0x0001_0000
                    || !(0..table.len()).all(|j| {
                        table
                            .record(j)
                            .is_some_and(|r| r.condition().is_ok_and(&mut independent))
                    }))
            {
                return false;
            }
        }
        true
    }

    /// The number of scripts.
    pub fn script_count(self) -> usize {
        usize::from(self.script_list().u16(0))
    }

    /// The tag of script `i`.
    pub fn script_tag(self, i: usize) -> u32 {
        if i >= self.script_count() {
            return 0;
        }
        self.script_list()
            .u32(2usize.saturating_add(i.saturating_mul(6)))
    }

    /// Script `i`.
    pub fn script(self, i: usize) -> D<'a> {
        if i >= self.script_count() {
            return D(&[]);
        }
        let l = self.script_list();
        l.off16(6usize.saturating_add(i.saturating_mul(6)))
    }

    /// The number of features.
    pub fn feature_count(self) -> usize {
        usize::from(self.feature_list().u16(0))
    }

    /// The tag of feature `i` (`get_feature_tag`; 0 out of range).
    pub fn feature_tag(self, i: usize) -> u32 {
        if i >= self.feature_count() {
            return 0;
        }
        self.feature_list()
            .u32(2usize.saturating_add(i.saturating_mul(6)))
    }

    /// Feature `i`.
    pub fn feature(self, i: usize) -> D<'a> {
        if i >= self.feature_count() {
            return D(&[]);
        }
        let l = self.feature_list();
        l.off16(6usize.saturating_add(i.saturating_mul(6)))
    }

    pub fn wide_lookup_offsets(self) -> bool {
        self.version() >= 0x0001_0002 && self.d.u32(22) != 0
    }

    /// The number of lookups.
    pub fn lookup_count(self) -> usize {
        usize::from(self.lookup_list().u16(0))
    }

    /// Lookup `i` (empty out of range).
    pub fn lookup(self, i: usize) -> D<'a> {
        if i >= self.lookup_count() {
            return D(&[]);
        }
        if self.wide_lookup_offsets() {
            self.lookup_list()
                .off32(2usize.saturating_add(i.saturating_mul(4)))
        } else {
            self.lookup_list()
                .off16(2usize.saturating_add(i.saturating_mul(2)))
        }
    }

    /// The offset of `d` from the start of the table: views are suffixes
    /// of the table, so this identifies a structure as HarfBuzz's pointer
    /// arithmetic does.
    pub fn delta(self, d: D<'a>) -> usize {
        self.d.0.len().saturating_sub(d.0.len())
    }
}

/// Offsets point forward in the table. Shared subexpressions have the same suffix.
fn condition_is_store_independent(root: Condition<'_>, inspected: &mut BTreeSet<usize>) -> bool {
    let mut pending = alloc::vec![root];
    while let Some(condition) = pending.pop() {
        if !inspected.insert(condition.data().len()) {
            continue;
        }
        match condition.format() {
            0 | 1 => {}
            2 if condition
                .value()
                .is_some_and(|(_, index)| index == u32::MAX) => {}
            3..=5 => {
                for i in 0..condition.children_len().unwrap_or(0) {
                    match condition.child(i) {
                        Ok(Some(child)) => pending.push(child),
                        Ok(None) => {}
                        Err(_) => return false,
                    }
                }
            }
            _ => return false,
        }
    }
    true
}

/// A lookup's subtables with extensions resolved: `(kind, subtable)`, without allocation.
pub(crate) fn subtables_iter<'a>(
    lookup: D<'a>,
    gsub: bool,
) -> impl Iterator<Item = (Kind, D<'a>)> + 'a {
    let ty = lookup.u16(0);
    let n = usize::from(lookup.u16(4));
    (0..n).filter_map(move |i| {
        let st = lookup.off16(6usize.saturating_add(i.saturating_mul(2)));
        resolve(ty, st, gsub)
    })
}

/// The kind and data of a subtable of lookup type `ty`, through an
/// extension subtable (format 1 only).
pub(crate) fn resolve(ty: u16, st: D<'_>, gsub: bool) -> Option<(Kind, D<'_>)> {
    if ty == extension_type(gsub) {
        if st.u16(0) != 1 {
            return None;
        }
        let inner = st.u16(2);
        if inner == extension_type(gsub) {
            return None;
        }
        return Some((kind(gsub, inner), st.off32(4)));
    }
    Some((kind(gsub, ty), st))
}

/// A Feature's FeatureParams table as HarfBuzz keeps it after sanitizing
/// with the feature's tag: empty when the offset is null or the table
/// fails its check (`FeatureParams::sanitize`).
pub(crate) fn feature_params(feature: D<'_>, tag: u32) -> D<'_> {
    let p = feature.off16(0);
    if p.is_null() {
        return p;
    }
    let len = p.0.len();
    let ok = if tag == u32::from_be_bytes(*b"size") {
        let design = p.u16(0);
        let subfamily = p.u16(2);
        let name = p.u16(4);
        let start = p.u16(6);
        let end = p.u16(8);
        len >= 10
            && design != 0
            && ((subfamily == 0 && name == 0 && start == 0 && end == 0)
                || !(design < start || design > end || !(256..=32767).contains(&name)))
    } else if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"ss\0\0") {
        len >= 4
    } else if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"cv\0\0") {
        len >= 14 && len >= 14usize.saturating_add(usize::from(p.u16(12)).saturating_mul(3))
    } else {
        true
    };
    if ok { p } else { D(&[]) }
}

/// The size of FeatureParams for `tag` as HarfBuzz copies it; `None`
/// for tags without parameters (`FeatureParams::subset`).
pub(crate) fn feature_params_size(params: D<'_>, tag: u32) -> Option<usize> {
    if tag == u32::from_be_bytes(*b"size") {
        Some(10)
    } else if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"ss\0\0") {
        Some(4)
    } else if tag & 0xFFFF_0000 == u32::from_be_bytes(*b"cv\0\0") {
        Some(14usize.saturating_add(usize::from(params.u16(12)).saturating_mul(3)))
    } else {
        None
    }
}
