//! Applying `GPOS` subtables, and finishing attachments
//! (`position_finish_offsets`).
//!
//! Ported from HarfBuzz 15.1.0 `src/OT/Layout/GPOS/`, and HarfRust
//! 0.15.0 `src/ot/lookup/gpos.rs` and `src/ot/gpos/mod.rs`, MIT; see
//! THIRD_PARTY_NOTICES.md.

use core::cell::Cell;

use sofel_font::read::gpos::{
    Anchor, AnchorMatrix, AnchorResult, LigatureArray, MarkArray, PairSet, PosSubtable,
    ValueFormat, ValueRecord,
};
use sofel_font::read::{GlyphId, ReadError, be, device::Device, layout::lookup_flag};
use sofel_font::var::{HbF32, StoreKind};
use sofel_geom::float::i32_to_f32;

use super::apply::{
    ApplyContext, Match, NeighborWindow, Which, apply_chain_context_cold_win,
    apply_chain_context_win, apply_context_cold_win, apply_context_win,
};
use super::pair_cache::Kept;
use crate::buffer::{Buffer, Pos, gprops, scratch};
use crate::digest::Digest;
use crate::direction::Direction;
use crate::font::round_to_i32;

/// `ATTACH_TYPE_MARK`.
pub(crate) const ATTACH_TYPE_MARK: u8 = 0x01;
/// `ATTACH_TYPE_CURSIVE`.
pub(crate) const ATTACH_TYPE_CURSIVE: u8 = 0x02;

/// `LookupFlag::IgnoreMarks`.
const IGNORE_MARKS: u32 = 0x0008;
/// `LookupFlag::IgnoreFlags`.
const IGNORE_FLAGS: u32 = 0x000E;

#[inline]
fn cached_variation_delta(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    outer: u16,
    inner: u16,
) -> f32 {
    if !c.font.varied {
        return 0.0;
    }
    if let Some(lc) = c.buffer.lazy_cache.as_deref_mut() {
        let coords = c.font.instance.location().coords_normalized();
        lc.sync_gdef_var(c.plan.layout.font_serial, coords);
        if let Some(cached) = lc.lookup_gdef_var(outer, inner) {
            return cached;
        }
    }
    let delta = match c.plan.layout.gdef.variation_store.as_ref() {
        Some(store) => c
            .font
            .instance
            .item_delta_with_store::<HbF32>(StoreKind::Gdef, store, outer, inner)
            .unwrap_or(0.0),
        None => 0.0,
    };
    if let Some(lc) = c.buffer.lazy_cache.as_deref_mut() {
        lc.store_gdef_var(outer, inner, delta);
    }
    delta
}

#[inline]
fn cached_x_device_delta(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    device: Option<&Device<'_>>,
) -> i32 {
    let Some(dev) = device else { return 0 };
    if let Some((outer, inner)) = dev.variation_index() {
        let delta = cached_variation_delta(c, outer, inner);
        return c.font.scale.scale.em_scalef_x(delta);
    }
    c.font.x_device_delta(device)
}

#[inline]
fn cached_y_device_delta(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    device: Option<&Device<'_>>,
) -> i32 {
    let Some(dev) = device else { return 0 };
    if let Some((outer, inner)) = dev.variation_index() {
        let delta = cached_variation_delta(c, outer, inner);
        return c.font.scale.scale.em_scalef_y(delta);
    }
    c.font.y_device_delta(device)
}

#[inline]
fn cached_x_device_fdelta(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    device: Option<&Device<'_>>,
) -> f32 {
    let Some(dev) = device else { return 0.0 };
    if let Some((outer, inner)) = dev.variation_index() {
        if !c.font.instance.location().hb_nonzero() {
            return i32_to_f32(c.font.x_device_delta(device));
        }
        let delta = cached_variation_delta(c, outer, inner);
        return delta
            * (i32_to_f32(c.font.scale.scale.x_scale())
                / f32::from(c.font.font.hb_units_per_em()));
    }
    c.font.x_device_fdelta(device)
}

#[inline]
fn cached_y_device_fdelta(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    device: Option<&Device<'_>>,
) -> f32 {
    let Some(dev) = device else { return 0.0 };
    if let Some((outer, inner)) = dev.variation_index() {
        if !c.font.instance.location().hb_nonzero() {
            return i32_to_f32(c.font.y_device_delta(device));
        }
        let delta = cached_variation_delta(c, outer, inner);
        return delta
            * (i32_to_f32(c.font.scale.scale.y_scale())
                / f32::from(c.font.font.hb_units_per_em()));
    }
    c.font.y_device_fdelta(device)
}

/// `ValueFormat::apply_value`: adds the record's values to `pos` and
/// says whether any was not zero.
fn apply_value(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    v: &ValueRecord<'_>,
    pos: &mut Pos,
) -> bool {
    let f = v.format.0;
    if f == 0 {
        return false;
    }
    let font = c.font;
    let horizontal = c.direction.is_horizontal();
    let mut ret = false;
    use sofel_font::read::gpos::ValueFormat as VF;
    if f & VF::X_PLACEMENT != 0 {
        ret |= v.x_placement != 0;
        pos.x_offset = pos.x_offset.saturating_add(font.em_scale_x(v.x_placement));
    }
    if f & VF::Y_PLACEMENT != 0 {
        ret |= v.y_placement != 0;
        pos.y_offset = pos.y_offset.saturating_add(font.em_scale_y(v.y_placement));
    }
    if f & VF::X_ADVANCE != 0 && horizontal {
        ret |= v.x_advance != 0;
        pos.x_advance = pos.x_advance.saturating_add(font.em_scale_x(v.x_advance));
    }
    if f & VF::Y_ADVANCE != 0 && !horizontal {
        ret |= v.y_advance != 0;
        pos.y_advance = pos.y_advance.saturating_sub(font.em_scale_y(v.y_advance));
    }
    if f & VF::DEVICES == 0 {
        return ret;
    }
    let use_x = font.scale.x_ppem != 0 || font.instance.location().hb_nonzero();
    let use_y = font.scale.y_ppem != 0 || font.instance.location().hb_nonzero();
    if !use_x && !use_y {
        return ret;
    }
    if f & VF::X_PLACEMENT_DEVICE != 0 && use_x {
        ret |= v.x_placement_device.is_some();
        let d = cached_x_device_delta(c, v.x_placement_device.as_ref());
        pos.x_offset = pos.x_offset.saturating_add(d);
    }
    if f & VF::Y_PLACEMENT_DEVICE != 0 && use_y {
        ret |= v.y_placement_device.is_some();
        let d = cached_y_device_delta(c, v.y_placement_device.as_ref());
        pos.y_offset = pos.y_offset.saturating_add(d);
    }
    if f & VF::X_ADVANCE_DEVICE != 0 && horizontal && use_x {
        ret |= v.x_advance_device.is_some();
        let d = cached_x_device_delta(c, v.x_advance_device.as_ref());
        pos.x_advance = pos.x_advance.saturating_add(d);
    }
    if f & VF::Y_ADVANCE_DEVICE != 0 && !horizontal && use_y {
        ret |= v.y_advance_device.is_some();
        let d = cached_y_device_delta(c, v.y_advance_device.as_ref());
        pos.y_advance = pos.y_advance.saturating_sub(d);
    }
    ret
}

/// An anchor as HarfBuzz uses it: `None` when the offset is null or
/// the table cannot be read (sanitize fails); an unknown format is
/// found at (0, 0).
#[derive(Clone, Copy)]
enum AnchorRef<'a> {
    Known(Anchor<'a>),
    Unknown,
}

fn anchor(r: AnchorResult<'_>) -> Option<AnchorRef<'_>> {
    match r {
        Ok(Some(a)) => Some(AnchorRef::Known(a)),
        Err(ReadError::UnknownFormat(_)) => Some(AnchorRef::Unknown),
        _ => None,
    }
}

/// `Anchor::get_anchor`.
fn get_anchor(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    a: Option<AnchorRef<'_>>,
) -> (f32, f32) {
    let font = c.font;
    match a {
        Some(AnchorRef::Known(Anchor::Format1 { x, y }))
        | Some(AnchorRef::Known(Anchor::Format2 { x, y, .. })) => font.em_fscale_xy(x, y),
        Some(AnchorRef::Known(Anchor::Format3 {
            x,
            y,
            x_device,
            y_device,
        })) => {
            let (mut fx, mut fy) = font.em_fscale_xy(x, y);
            if font.scale.x_ppem != 0 || font.instance.location().hb_nonzero() {
                fx += cached_x_device_fdelta(c, x_device.as_ref());
            }
            if font.scale.y_ppem != 0 || font.instance.location().hb_nonzero() {
                fy += cached_y_device_fdelta(c, y_device.as_ref());
            }
            (fx, fy)
        }
        _ => (0.0, 0.0),
    }
}

#[inline(always)]
pub(crate) fn next_pair_pos<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    idx: usize,
) -> Option<usize> {
    let next = idx.wrapping_add(1);
    if c.lookup_props == 0
        && !c.per_syllable
        && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0
        && next < c.buffer.len
        && (c.buffer.soa.mask_at(next) & c.lookup_mask) != 0
    {
        return Some(next);
    }
    if c.lookup_props == IGNORE_MARKS
        && !c.per_syllable
        && (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) == 0
    {
        let len = c.buffer.len;
        if let Some(gps) = c.buffer.soa.glyph_props.get(next..len) {
            for (rel, &gp) in gps.iter().enumerate() {
                if gp & gprops::MARK == 0 {
                    let at = next.wrapping_add(rel);
                    if (c.buffer.soa.mask_at(at) & c.lookup_mask) != 0 {
                        return Some(at);
                    }
                    if TRACK_UNSAFE {
                        c.buffer.unsafe_to_concat(idx, at.wrapping_add(1));
                    }
                    return None;
                }
            }
        }
        if TRACK_UNSAFE && len > 0 {
            c.buffer.unsafe_to_concat(idx, len);
        }
        return None;
    }
    c.iter_reset_fast(Which::Input, idx);
    match c.iter_next(Which::Input) {
        Ok(()) => Some(c.iter_input.idx),
        Err(unsafe_to) => {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, unsafe_to);
            }
            None
        }
    }
}

/// Fast path for cached `PairPos` subtables (`PairClasses` format 2 and `PairGlyphs` format 1)
/// avoiding `gpos::parse`, `Coverage::new`, and `ClassDef::new` on every glyph (ADR 0256).
#[inline]
pub(crate) fn apply_lazy_pair_fast<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    sub_slice: &[u8],
    pair_index: Option<u32>,
    pair_cov_map: Option<u32>,
    digest_second: Digest,
    cov_index: Option<u32>,
) -> Option<bool> {
    if !c.direction.is_horizontal() {
        return None;
    }
    let format = be::u16_at(sub_slice, 0)?;
    const X_ADV_DEV: u16 = ValueFormat::X_ADVANCE | ValueFormat::X_ADVANCE_DEVICE;
    if format == 2 {
        let pi_idx = pair_index? as usize;
        let has_all = c
            .buffer
            .lazy_cache
            .as_deref()
            .and_then(|lc| lc.pair_indexes.get(pi_idx))
            .is_some_and(|p| p.has_all());
        if !has_all {
            return None;
        }
        let f1 = be::u16_at(sub_slice, 4)?;
        let f2 = be::u16_at(sub_slice, 6)?;
        if (f1 != ValueFormat::X_ADVANCE && f1 != X_ADV_DEV) || f2 != 0 {
            return None;
        }
        let c1_count = u32::from(be::u16_at(sub_slice, 12)?);
        let c2_count = u32::from(be::u16_at(sub_slice, 14)?);
        let glyph = GlyphId(c.buffer.soa.codepoint_at(c.buffer.idx));
        if cov_index.is_none() {
            let covers = c
                .buffer
                .lazy_cache
                .as_deref()
                .and_then(|lc| lc.pair_indexes.get(pi_idx))
                .is_some_and(|p| p.covers_indexed(glyph));
            if !covers {
                return Some(false);
            }
        }
        let idx = c.buffer.idx;
        let Some(pos) = next_pair_pos::<TRACK_UNSAFE>(c, idx) else {
            return Some(false);
        };
        let second = GlyphId(c.buffer.soa.codepoint_at(pos));
        let pi = c
            .buffer
            .lazy_cache
            .as_deref()
            .and_then(|lc| lc.pair_indexes.get(pi_idx));
        if !digest_second.is_full() && !digest_second.may_have(second.0) {
            let k1 = pi.map_or(0, |p| p.class1_indexed(glyph));
            if k1 >= c1_count {
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                return Some(false);
            }
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            c.buffer.idx = pos;
            return Some(true);
        }
        let (k1, k2) = pi.map_or((0, 0), |p| {
            (p.class1_indexed(glyph), p.class2_indexed(second))
        });
        if k1 >= c1_count || k2 >= c2_count {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return Some(false);
        }
        let val_idx = (k1 as usize)
            .wrapping_mul(c2_count as usize)
            .wrapping_add(k2 as usize);
        if f1 == ValueFormat::X_ADVANCE {
            let byte_off = 16usize.wrapping_add(val_idx.wrapping_mul(2));
            let adv = sub_slice
                .get(byte_off..byte_off.wrapping_add(2))
                .and_then(|b| <[u8; 2]>::try_from(b).ok())
                .map_or(0, i16::from_be_bytes);
            apply_pair_x_advance_only::<TRACK_UNSAFE>(c, idx, pos, adv);
        } else {
            let byte_off = 16usize.wrapping_add(val_idx.wrapping_mul(4));
            let (adv, dev_off) = sub_slice
                .get(byte_off..byte_off.wrapping_add(4))
                .and_then(|b| <[u8; 4]>::try_from(b).ok())
                .map_or((0, 0), |[b0, b1, b2, b3]| {
                    (i16::from_be_bytes([b0, b1]), u16::from_be_bytes([b2, b3]))
                });
            apply_pair_x_advance_dev::<TRACK_UNSAFE>(c, idx, pos, adv, dev_off, sub_slice);
        }
        return Some(true);
    }
    if format == 1 {
        let f1 = be::u16_at(sub_slice, 4)?;
        let f2 = be::u16_at(sub_slice, 6)?;
        if (f1 != ValueFormat::X_ADVANCE && f1 != X_ADV_DEV) || f2 != 0 {
            return None;
        }
        let index = match cov_index {
            Some(i) => i,
            None => {
                let map_idx = pair_cov_map? as usize;
                let glyph = GlyphId(c.buffer.soa.codepoint_at(c.buffer.idx));
                let Some(i) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.pair_cov_maps.get(map_idx))
                    .and_then(|m| m.get(glyph))
                else {
                    return Some(false);
                };
                i
            }
        };
        let idx = c.buffer.idx;
        let Some(pos) = next_pair_pos::<TRACK_UNSAFE>(c, idx) else {
            return Some(false);
        };
        let second = GlyphId(c.buffer.soa.codepoint_at(pos));
        if !digest_second.is_full() && !digest_second.may_have(second.0) {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return Some(false);
        }
        let pair_set_count = usize::from(be::u16_at(sub_slice, 8)?);
        let i = index as usize;
        if i >= pair_set_count {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return Some(false);
        }
        let Some(set_off) = be::u16_at(sub_slice, 10usize.wrapping_add(i.wrapping_mul(2)))
            .map(usize::from)
            .filter(|&o| o != 0)
        else {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return Some(false);
        };
        let Some(set_slice) = sub_slice.get(set_off..) else {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return Some(false);
        };
        let Some(count) = be::u16_at(set_slice, 0).map(usize::from) else {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return Some(false);
        };
        let Ok(target) = u16::try_from(second.0) else {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return Some(false);
        };
        let records = set_slice.get(2..).unwrap_or(&[]);
        if f1 == ValueFormat::X_ADVANCE {
            let chunks = records.as_chunks::<4>().0;
            let len = chunks.len().min(count);
            let Some(adv) = chunks
                .get(..len)
                .and_then(|s| {
                    s.binary_search_by(|r| u16::from_be_bytes([r[0], r[1]]).cmp(&target))
                        .ok()
                        .and_then(|b| s.get(b))
                })
                .map(|r| i16::from_be_bytes([r[2], r[3]]))
            else {
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                return Some(false);
            };
            apply_pair_x_advance_only::<TRACK_UNSAFE>(c, idx, pos, adv);
        } else {
            let chunks = records.as_chunks::<6>().0;
            let len = chunks.len().min(count);
            let Some((adv, dev_off)) = chunks
                .get(..len)
                .and_then(|s| {
                    s.binary_search_by(|r| u16::from_be_bytes([r[0], r[1]]).cmp(&target))
                        .ok()
                        .and_then(|b| s.get(b))
                })
                .map(|r| {
                    (
                        i16::from_be_bytes([r[2], r[3]]),
                        u16::from_be_bytes([r[4], r[5]]),
                    )
                })
            else {
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                return Some(false);
            };
            apply_pair_x_advance_dev::<TRACK_UNSAFE>(c, idx, pos, adv, dev_off, set_slice);
        }
        return Some(true);
    }
    None
}

#[inline(always)]
fn apply_pair_x_advance_dev<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    idx: usize,
    pos: usize,
    adv: i16,
    dev_off: u16,
    base: &[u8],
) {
    let use_x = c.font.scale.x_ppem != 0 || c.font.varied;
    let mut delta = c.font.em_scale_x(adv);
    let mut applied = adv != 0;
    if use_x
        && dev_off != 0
        && let Some(ref d) = base
            .get(usize::from(dev_off)..)
            .and_then(|s| Device::new(s).ok())
    {
        applied = true;
        delta = delta.saturating_add(cached_x_device_delta(c, Some(d)));
    }
    if delta != 0
        && let Some(p) = c.buffer.pos.v.get_mut(idx)
    {
        p.x_advance = p.x_advance.saturating_add(delta);
    }
    if applied {
        c.buffer.unsafe_to_break(idx, pos.wrapping_add(1));
    } else if TRACK_UNSAFE {
        c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
    }
    c.buffer.idx = pos;
}

#[inline(always)]
fn apply_pair_x_advance_only<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    idx: usize,
    pos: usize,
    adv: i16,
) {
    if adv != 0 {
        let delta = c.font.em_scale_x(adv);
        if let Some(p) = c.buffer.pos.v.get_mut(idx) {
            p.x_advance = p.x_advance.saturating_add(delta);
        }
        c.buffer.unsafe_to_break(idx, pos.wrapping_add(1));
    } else if TRACK_UNSAFE {
        c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
    }
    c.buffer.idx = pos;
}

/// Whether a pair subtable adds to the advance or the horizontal offset of
/// the first glyph and does nothing else.
pub(crate) fn is_simple_pair(sub_slice: &[u8]) -> bool {
    const ONLY: u16 = ValueFormat::X_PLACEMENT
        | ValueFormat::X_ADVANCE
        | ValueFormat::X_PLACEMENT_DEVICE
        | ValueFormat::X_ADVANCE_DEVICE;
    matches!(be::u16_at(sub_slice, 0), Some(1 | 2))
        && be::u16_at(sub_slice, 4).is_some_and(|f| f & !ONLY == 0)
        && be::u16_at(sub_slice, 6) == Some(0)
}

/// Applies a subtable at the current glyph.
pub(crate) fn apply<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &PosSubtable<'a>,
    index: Option<&super::pair_index::PairIndex>,
    lazy_pair_idx: Option<u32>,
    lazy_pair_cov_map: Option<u32>,
    digest_second: Digest,
    context_id: Option<super::context_index::ContextSubtableId>,
) -> bool {
    apply_with::<TRACK_UNSAFE, false>(
        c,
        s,
        index,
        lazy_pair_idx,
        lazy_pair_cov_map,
        digest_second,
        context_id,
        None,
        None,
    )
}

/// Applies a positioning subtable with an optional pre-resolved primary coverage index and shared neighbor window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_covered_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &PosSubtable<'a>,
    index: Option<&super::pair_index::PairIndex>,
    lazy_pair_idx: Option<u32>,
    lazy_pair_cov_map: Option<u32>,
    digest_second: Digest,
    context_id: Option<super::context_index::ContextSubtableId>,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_with::<TRACK_UNSAFE, false>(
        c,
        s,
        index,
        lazy_pair_idx,
        lazy_pair_cov_map,
        digest_second,
        context_id,
        cov_index,
        win,
    )
}

/// Applies a positioning subtable on the cold path when the current glyph is
/// already known to be covered by the subtable's primary coverage, with an optional neighbor window.
pub(crate) fn apply_cold_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &PosSubtable<'a>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_with::<TRACK_UNSAFE, true>(c, s, None, None, None, Digest::full(), None, None, win)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn apply_with<'p, 'a, const TRACK_UNSAFE: bool, const FIRST_COVERED: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &PosSubtable<'a>,
    index: Option<&super::pair_index::PairIndex>,
    lazy_pair_idx: Option<u32>,
    lazy_pair_cov_map: Option<u32>,
    digest_second: Digest,
    context_id: Option<super::context_index::ContextSubtableId>,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let glyph = GlyphId(c.buffer.soa.codepoint_at(c.buffer.idx));
    match s {
        PosSubtable::Context(ctx) => {
            if FIRST_COVERED || cov_index.is_some() {
                apply_context_cold_win::<TRACK_UNSAFE>(c, ctx, win)
            } else {
                apply_context_win::<TRACK_UNSAFE>(c, ctx, digest_second, context_id, win)
            }
        }
        PosSubtable::ChainContext(ctx) => {
            if FIRST_COVERED || cov_index.is_some() {
                apply_chain_context_cold_win::<TRACK_UNSAFE>(c, ctx, win)
            } else {
                apply_chain_context_win::<TRACK_UNSAFE>(c, ctx, digest_second, context_id, win)
            }
        }
        PosSubtable::Single { .. } | PosSubtable::SingleArray { .. } => {
            apply_single_pos(c, s, glyph, cov_index)
        }
        PosSubtable::PairGlyphs { .. } | PosSubtable::PairClasses { .. } => {
            apply_pair_subtable::<TRACK_UNSAFE>(
                c,
                s,
                glyph,
                index,
                lazy_pair_idx,
                lazy_pair_cov_map,
                digest_second,
                cov_index,
            )
        }
        PosSubtable::Cursive { .. }
        | PosSubtable::MarkBase { .. }
        | PosSubtable::MarkLig { .. }
        | PosSubtable::MarkMark { .. } => apply_attach_pos::<TRACK_UNSAFE>(c, s, glyph, cov_index),
    }
}

#[inline]
fn read_uint(data: &[u8], at: usize, width: usize) -> Option<u32> {
    match width {
        2 => be::u16_at(data, at).map(u32::from),
        3 => be::u24_at(data, at),
        4 => be::u32_at(data, at),
        _ => None,
    }
}

#[inline]
pub(super) fn apply_single_value(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    value: &ValueRecord<'_>,
) -> bool {
    let mut p = *c.buffer.cur_pos_mut();
    apply_value(c, value, &mut p);
    *c.buffer.cur_pos_mut() = p;
    c.buffer.idx = c.buffer.idx.wrapping_add(1);
    true
}

#[cfg_attr(debug_assertions, inline(never))]
fn apply_single_pos<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    s: &PosSubtable<'a>,
    glyph: GlyphId,
    cov_index: Option<u32>,
) -> bool {
    match s {
        PosSubtable::Single { coverage, value } => {
            if cov_index.is_none() && coverage.get(glyph).is_none() {
                return false;
            }
            apply_single_value(c, value)
        }
        PosSubtable::SingleArray { coverage, values } => {
            let Some(index) = cov_index.or_else(|| coverage.get(glyph)) else {
                return false;
            };
            let Some(v) = usize::try_from(index).ok().and_then(|i| values.get(i)) else {
                return false;
            };
            apply_single_value(c, &v)
        }
        _ => false,
    }
}

#[inline]
pub(super) fn apply_pair_glyph_set<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    set: Option<PairSet<'_>>,
    idx: usize,
    pos: usize,
    second: GlyphId,
    format1: ValueFormat,
    format2: ValueFormat,
) -> bool {
    if let Some(s) = set
        && s.is_x_advance_only()
    {
        let Some(adv) = s.find_x_advance(second) else {
            if TRACK_UNSAFE {
                c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
            }
            return false;
        };
        apply_pair_x_advance_only::<TRACK_UNSAFE>(c, idx, pos, adv);
        return true;
    }
    let Some((v1, v2)) = set.and_then(|s| s.find(second)) else {
        if TRACK_UNSAFE {
            c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
        }
        return false;
    };
    apply_pair::<TRACK_UNSAFE>(c, &v1, &v2, format1.len(), format2.len(), pos);
    true
}

#[inline]
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_pair_class_values<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    idx: usize,
    pos: usize,
    k1: u32,
    k2: u32,
    c1: u16,
    c2: u16,
    format1: ValueFormat,
    format2: ValueFormat,
    base: &[u8],
    values: &[u8],
) -> bool {
    if k1 >= u32::from(c1) || k2 >= u32::from(c2) {
        if TRACK_UNSAFE {
            c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
        }
        return false;
    }
    if format1.0 == ValueFormat::X_ADVANCE && format2.0 == 0 {
        let adv = u16::try_from(k1)
            .ok()
            .zip(u16::try_from(k2).ok())
            .and_then(|(a, b)| {
                let index = usize::from(a)
                    .checked_mul(usize::from(c2))?
                    .checked_add(usize::from(b))?;
                be::i16_at(values, index.checked_mul(2)?)
            })
            .unwrap_or(0);
        apply_pair_x_advance_only::<TRACK_UNSAFE>(c, idx, pos, adv);
        return true;
    }
    let s1 = format1.size();
    let size = s1.saturating_add(format2.size());
    let pair = u16::try_from(k1)
        .ok()
        .zip(u16::try_from(k2).ok())
        .and_then(|(a, b)| {
            let index = usize::from(a)
                .checked_mul(usize::from(c2))?
                .checked_add(usize::from(b))?;
            let v1 = values.get(index.checked_mul(size)?..)?;
            let v2 = v1.get(s1..)?;
            Some((
                ValueRecord::read(v1, base, format1),
                ValueRecord::read(v2, base, format2),
            ))
        });
    match pair {
        Some((v1, v2)) => {
            apply_pair::<TRACK_UNSAFE>(c, &v1, &v2, format1.len(), format2.len(), pos);
        }
        None => {
            let v1 = ValueRecord::read(&[], &[], format1);
            let v2 = ValueRecord::read(&[], &[], format2);
            apply_pair::<TRACK_UNSAFE>(c, &v1, &v2, format1.len(), format2.len(), pos);
        }
    }
    true
}

#[cfg_attr(debug_assertions, inline(never))]
#[allow(clippy::too_many_arguments)]
fn apply_pair_subtable<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &PosSubtable<'a>,
    glyph: GlyphId,
    index: Option<&super::pair_index::PairIndex>,
    lazy_pair_idx: Option<u32>,
    lazy_pair_cov_map: Option<u32>,
    digest_second: Digest,
    cov_index: Option<u32>,
) -> bool {
    match s {
        PosSubtable::PairGlyphs {
            coverage,
            format1,
            format2,
            pair_sets,
        } => {
            let cov_idx = if cov_index.is_some() {
                cov_index
            } else if let Some(mi) = lazy_pair_cov_map
                && let Some(m) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.pair_cov_maps.get(mi as usize))
            {
                m.get(glyph)
            } else {
                coverage.get(glyph)
            };
            let Some(index) = cov_idx else {
                return false;
            };
            let idx = c.buffer.idx;
            let Some(pos) = next_pair_pos::<TRACK_UNSAFE>(c, idx) else {
                return false;
            };
            let second = GlyphId(c.buffer.soa.codepoint_at(pos));
            if !digest_second.is_full() && !digest_second.may_have(second.0) {
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                return false;
            }
            let set = usize::try_from(index)
                .ok()
                .and_then(|i| pair_sets.get(i).ok().flatten());
            apply_pair_glyph_set::<TRACK_UNSAFE>(c, set, idx, pos, second, *format1, *format2)
        }
        PosSubtable::PairClasses {
            coverage,
            format1,
            format2,
            class_def1,
            class_def2,
            class1_count,
            class2_count,
            values,
        } => {
            let covers = if cov_index.is_some() {
                true
            } else if let Some(p) = index {
                p.covers(coverage, glyph)
            } else if let Some(pi) = lazy_pair_idx
                && let Some(p) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.pair_indexes.get(pi as usize))
            {
                p.covers(coverage, glyph)
            } else {
                coverage.get(glyph).is_some()
            };
            if !covers {
                return false;
            }
            let idx = c.buffer.idx;
            let Some(pos) = next_pair_pos::<TRACK_UNSAFE>(c, idx) else {
                return false;
            };
            let second = GlyphId(c.buffer.soa.codepoint_at(pos));
            if !digest_second.is_full() && !digest_second.may_have(second.0) {
                let k1 = if let Some(p) = index {
                    p.classes(class_def1, class_def2, glyph, second).0
                } else if let Some(pi) = lazy_pair_idx
                    && let Some(p) = c
                        .buffer
                        .lazy_cache
                        .as_deref()
                        .and_then(|lc| lc.pair_indexes.get(pi as usize))
                {
                    p.classes(class_def1, class_def2, glyph, second).0
                } else {
                    class_def1.get(glyph)
                };
                if k1 >= u32::from(*class1_count) {
                    if TRACK_UNSAFE {
                        c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                    }
                    return false;
                }
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                c.buffer.idx = pos;
                return true;
            }
            let (k1, k2) = if let Some(p) = index {
                p.classes(class_def1, class_def2, glyph, second)
            } else if let Some(pi) = lazy_pair_idx
                && let Some(p) = c
                    .buffer
                    .lazy_cache
                    .as_deref()
                    .and_then(|lc| lc.pair_indexes.get(pi as usize))
            {
                p.classes(class_def1, class_def2, glyph, second)
            } else {
                (class_def1.get(glyph), class_def2.get(second))
            };
            if k1 >= u32::from(*class1_count) || k2 >= u32::from(*class2_count) {
                if TRACK_UNSAFE {
                    c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
                }
                return false;
            }
            if values.is_x_advance_only() {
                let adv = u16::try_from(k1)
                    .ok()
                    .zip(u16::try_from(k2).ok())
                    .and_then(|(a, b)| values.x_advance_only(a, b))
                    .unwrap_or(0);
                apply_pair_x_advance_only::<TRACK_UNSAFE>(c, idx, pos, adv);
                return true;
            }
            let pair = u16::try_from(k1)
                .ok()
                .zip(u16::try_from(k2).ok())
                .and_then(|(a, b)| values.get(a, b));
            match pair {
                Some((v1, v2)) => {
                    apply_pair::<TRACK_UNSAFE>(c, &v1, &v2, format1.len(), format2.len(), pos);
                }
                None => {
                    // Values past the data read as zero.
                    let v1 = ValueRecord::read(&[], &[], *format1);
                    let v2 = ValueRecord::read(&[], &[], *format2);
                    apply_pair::<TRACK_UNSAFE>(c, &v1, &v2, format1.len(), format2.len(), pos);
                }
            }
            true
        }
        _ => false,
    }
}

#[inline]
pub(super) fn prev_cursive_pos<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    idx: usize,
) -> Option<usize> {
    let props_no_rtl = c.lookup_props & !u32::from(lookup_flag::RIGHT_TO_LEFT);
    let has_di = (c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES) != 0;
    if (props_no_rtl & !IGNORE_FLAGS) == 0
        && !c.per_syllable
        && !has_di
        && !c.buffer.have_separate_output
    {
        let ignore = u16::try_from(props_no_rtl).unwrap_or(0);
        if let Some(gps) = c.buffer.soa.glyph_props.get(..idx) {
            for (rev_off, &gp) in gps.iter().rev().enumerate() {
                if gp & ignore == 0 {
                    let at = idx.wrapping_sub(1).wrapping_sub(rev_off);
                    if (c.buffer.soa.mask_at(at) & c.lookup_mask) != 0 {
                        return Some(at);
                    }
                    if TRACK_UNSAFE {
                        c.buffer.unsafe_to_concat_from_outbuffer(
                            at.saturating_sub(1),
                            idx.wrapping_add(1),
                        );
                    }
                    return None;
                }
            }
        }
        if TRACK_UNSAFE {
            c.buffer
                .unsafe_to_concat_from_outbuffer(0, idx.wrapping_add(1));
        }
        return None;
    }
    c.iter_reset_fast(Which::Input, idx);
    match c.iter_prev(Which::Input) {
        Ok(()) => Some(c.iter_input.idx),
        Err(unsafe_from) => {
            if TRACK_UNSAFE {
                c.buffer
                    .unsafe_to_concat_from_outbuffer(unsafe_from, idx.wrapping_add(1));
            }
            None
        }
    }
}

pub(super) fn apply_cursive_raw<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    entry_idx: u32,
    base: &[u8],
    records: &[u8],
    width: usize,
    prev_cov: impl Fn(u32) -> Option<u32>,
) -> bool {
    let read_anchor = |idx: u32, is_exit: bool| -> Option<AnchorRef<'_>> {
        let i = usize::try_from(idx).ok()?;
        let stride = width.checked_mul(2)?;
        let off_at = i
            .checked_mul(stride)?
            .checked_add(if is_exit { width } else { 0 })?;
        let offset = read_uint(records, off_at, width)?;
        if offset == 0 {
            return None;
        }
        let slice = base.get(usize::try_from(offset).ok()?..)?;
        anchor(Anchor::new(slice).map(Some))
    };
    let Some(entry) = read_anchor(entry_idx, false) else {
        return false;
    };
    let idx = c.buffer.idx;
    let Some(i) = prev_cursive_pos::<TRACK_UNSAFE>(c, idx) else {
        return false;
    };
    let prev_glyph = c.buffer.soa.codepoint_at(i);
    let Some(exit) = prev_cov(prev_glyph).and_then(|k| read_anchor(k, true)) else {
        if TRACK_UNSAFE {
            c.buffer
                .unsafe_to_concat_from_outbuffer(i, idx.wrapping_add(1));
        }
        return false;
    };
    apply_cursive(c, exit, entry, i);
    true
}

pub(super) fn apply_mark_base_with<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    mark_index: u32,
    class_count: u16,
    marks: &MarkArray<'_>,
    bases: &AnchorMatrix<'_>,
    base_cov: impl Fn(u32) -> Option<u32>,
) -> bool {
    let accept = |b: &Buffer, i: usize| {
        let soa = &b.soa;
        let prev = i.wrapping_sub(1);
        !soa.multiplied_at(i)
            || soa.lig_comp_at(i) == 0
            || i == 0
            || soa.is_mark_at(prev)
            || !soa.multiplied_at(prev)
            || soa.lig_id_at(i) != soa.lig_id_at(prev)
            || soa.lig_comp_at(i) != soa.lig_comp_at(prev).wrapping_add(1)
    };
    let Some(idx) = find_base::<TRACK_UNSAFE>(c, |b, i| {
        accept(b, i) || base_cov(b.soa.codepoint_at(i)).is_some()
    }) else {
        return false;
    };
    let Some(base_index) = base_cov(c.buffer.soa.codepoint_at(idx)) else {
        if TRACK_UNSAFE {
            let cur = c.buffer.idx;
            c.buffer
                .unsafe_to_concat_from_outbuffer(idx, cur.wrapping_add(1));
        }
        return false;
    };
    mark_array_apply(c, marks, mark_index, base_index, bases, class_count, idx)
}

pub(super) fn apply_mark_lig_with<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    mark_index: u32,
    class_count: u16,
    marks: &MarkArray<'_>,
    ligatures: &LigatureArray<'_>,
    lig_cov: impl Fn(u32) -> Option<u32>,
) -> bool {
    let Some(idx) = find_base::<TRACK_UNSAFE>(c, |b, i| {
        let soa = &b.soa;
        !soa.multiplied_at(i) || soa.lig_comp_at(i) == 0 || lig_cov(soa.codepoint_at(i)).is_some()
    }) else {
        return false;
    };
    let cur = c.buffer.idx;
    let Some(lig_index) = lig_cov(c.buffer.soa.codepoint_at(idx)) else {
        if TRACK_UNSAFE {
            c.buffer
                .unsafe_to_concat_from_outbuffer(idx, cur.wrapping_add(1));
        }
        return false;
    };
    let attach = usize::try_from(lig_index)
        .ok()
        .and_then(|i| ligatures.get(i).ok().flatten())
        .unwrap_or(AnchorMatrix::empty());
    let comp_count = attach.rows();
    if comp_count == 0 {
        if TRACK_UNSAFE {
            c.buffer
                .unsafe_to_concat_from_outbuffer(idx, cur.wrapping_add(1));
        }
        return false;
    }
    let lig_id = c.buffer.soa.lig_id_at(idx);
    let mark_id = c.buffer.soa.lig_id_at(cur);
    let mark_comp = usize::from(c.buffer.soa.lig_comp_at(cur));
    let comp_index = if lig_id != 0 && lig_id == mark_id && mark_comp > 0 {
        comp_count.min(mark_comp).wrapping_sub(1)
    } else {
        comp_count.wrapping_sub(1)
    };
    let row = u32::try_from(comp_index).unwrap_or(u32::MAX);
    mark_array_apply(c, marks, mark_index, row, &attach, class_count, idx)
}

pub(super) fn apply_mark_mark_with<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    mark1_index: u32,
    class_count: u16,
    marks: &MarkArray<'_>,
    mark2s: &AnchorMatrix<'_>,
    mark2_cov: impl Fn(u32) -> Option<u32>,
) -> bool {
    let idx = c.buffer.idx;
    c.iter_reset_fast(Which::Input, idx);
    let props = c.lookup_props & !IGNORE_FLAGS;
    c.iter_input.set_lookup_props(props);
    let j = match c.iter_prev(Which::Input) {
        Ok(()) => c.iter_input.idx,
        Err(unsafe_from) => {
            if TRACK_UNSAFE {
                c.buffer
                    .unsafe_to_concat_from_outbuffer(unsafe_from, idx.wrapping_add(1));
            }
            return false;
        }
    };
    if !c.buffer.soa.is_mark_at(j) {
        if TRACK_UNSAFE {
            c.buffer
                .unsafe_to_concat_from_outbuffer(j, idx.wrapping_add(1));
        }
        return false;
    }
    if !marks_go_together(c.buffer, idx, j) {
        if TRACK_UNSAFE {
            c.buffer
                .unsafe_to_concat_from_outbuffer(j, idx.wrapping_add(1));
        }
        return false;
    }
    let prev_cp = c.buffer.soa.codepoint_at(j);
    let Some(mark2_index) = mark2_cov(prev_cp) else {
        if TRACK_UNSAFE {
            c.buffer
                .unsafe_to_concat_from_outbuffer(j, idx.wrapping_add(1));
        }
        return false;
    };
    mark_array_apply(c, marks, mark1_index, mark2_index, mark2s, class_count, j)
}

#[cfg_attr(debug_assertions, inline(never))]
fn apply_attach_pos<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &PosSubtable<'a>,
    glyph: GlyphId,
    cov_index: Option<u32>,
) -> bool {
    match s {
        PosSubtable::Cursive {
            coverage,
            entry_exits,
        } => {
            let entry_idx = cov_index.or_else(|| coverage.get(glyph));
            let Some(entry) = entry_idx
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| entry_exits.get(i))
                .and_then(|(entry, _)| anchor(entry))
            else {
                return false;
            };
            let idx = c.buffer.idx;
            let Some(i) = prev_cursive_pos::<TRACK_UNSAFE>(c, idx) else {
                return false;
            };
            let prev_glyph = GlyphId(c.buffer.soa.codepoint_at(i));
            let Some(exit) = coverage
                .get(prev_glyph)
                .and_then(|k| usize::try_from(k).ok())
                .and_then(|k| entry_exits.get(k))
                .and_then(|(_, exit)| anchor(exit))
            else {
                if TRACK_UNSAFE {
                    c.buffer
                        .unsafe_to_concat_from_outbuffer(i, idx.wrapping_add(1));
                }
                return false;
            };
            apply_cursive(c, exit, entry, i);
            true
        }
        PosSubtable::MarkBase {
            mark_coverage,
            base_coverage,
            class_count,
            marks,
            bases,
        } => {
            let Some(mark_index) = cov_index.or_else(|| mark_coverage.get(glyph)) else {
                return false;
            };
            apply_mark_base_with::<TRACK_UNSAFE>(c, mark_index, *class_count, marks, bases, |g| {
                base_coverage.get(GlyphId(g))
            })
        }
        PosSubtable::MarkLig {
            mark_coverage,
            ligature_coverage,
            class_count,
            marks,
            ligatures,
        } => {
            let Some(mark_index) = cov_index.or_else(|| mark_coverage.get(glyph)) else {
                return false;
            };
            apply_mark_lig_with::<TRACK_UNSAFE>(
                c,
                mark_index,
                *class_count,
                marks,
                ligatures,
                |g| ligature_coverage.get(GlyphId(g)),
            )
        }
        PosSubtable::MarkMark {
            mark1_coverage,
            mark2_coverage,
            class_count,
            marks,
            mark2s,
        } => {
            let Some(mark1_index) = cov_index.or_else(|| mark1_coverage.get(glyph)) else {
                return false;
            };
            apply_mark_mark_with::<TRACK_UNSAFE>(c, mark1_index, *class_count, marks, mark2s, |g| {
                mark2_coverage.get(GlyphId(g))
            })
        }
        _ => false,
    }
}

/// The glyph that the current mark may go on.
pub(super) enum MarkTarget {
    /// No subtable finds one.
    None,
    /// It depends on the subtable.
    Unclear,
    At {
        on: usize,
        /// The component of a ligature the mark belongs to; 0 for the last.
        component: u8,
    },
}

/// Finds the glyph that a lookup of marks tries to put the current mark on,
/// as [`apply_attach_pos`] does for each subtable.
pub(super) fn mark_target(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    kind: Kept,
) -> MarkTarget {
    let idx = c.buffer.idx;
    let has_di = c.buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0;
    if kind == Kept::MarkMark {
        let props = c.lookup_props & !IGNORE_FLAGS;
        if !has_di && props == 0 && idx > 0 {
            let on = idx.wrapping_sub(1);
            let soa = &c.buffer.soa;
            if (soa.masks.get(on).copied().unwrap_or(0) & c.lookup_mask) != 0
                && soa.is_mark_at(on)
                && marks_go_together(c.buffer, idx, on)
            {
                return MarkTarget::At { on, component: 0 };
            }
            return MarkTarget::None;
        }
        c.iter_reset_fast(Which::Input, idx);
        c.iter_input.set_lookup_props(props);
        if c.iter_prev(Which::Input).is_err() {
            return MarkTarget::None;
        }
        let on = c.iter_input.idx;
        return if c.buffer.soa.is_mark_at(on) && marks_go_together(c.buffer, idx, on) {
            MarkTarget::At { on, component: 0 }
        } else {
            MarkTarget::None
        };
    }
    if !has_di && idx > 0 {
        let at = idx.wrapping_sub(1);
        let soa = &c.buffer.soa;
        let gp = soa.glyph_props.get(at).copied().unwrap_or(0);
        if (u32::from(gp) & IGNORE_MARKS) == 0
            && (soa.masks.get(at).copied().unwrap_or(0) & c.lookup_mask) != 0
            && !soa.multiplied_at(at)
        {
            c.last_base = Some(at);
            c.last_base_until = idx;
            let id = soa.lig_id_at(at);
            let component = if kind == Kept::MarkLig && id != 0 && id == soa.lig_id_at(idx) {
                soa.lig_comp_at(idx)
            } else {
                0
            };
            return MarkTarget::At { on: at, component };
        }
    }
    // What a glyph out of a multiple substitution is depends on the
    // subtable's coverage.
    let unclear = Cell::new(false);
    let before = (c.last_base, c.last_base_until);
    let found = find_base::<false>(c, |b, i| {
        if b.soa.multiplied_at(i) && b.soa.lig_comp_at(i) != 0 {
            unclear.set(true);
        }
        true
    });
    if unclear.get() {
        (c.last_base, c.last_base_until) = before;
        return MarkTarget::Unclear;
    }
    let Some(on) = found else {
        return MarkTarget::None;
    };
    let soa = &c.buffer.soa;
    let id = soa.lig_id_at(on);
    let component = if kind == Kept::MarkLig && id != 0 && id == soa.lig_id_at(idx) {
        soa.lig_comp_at(idx)
    } else {
        0
    };
    MarkTarget::At { on, component }
}

/// Whether two marks are on the same base or component.
fn marks_go_together(b: &Buffer, mark: usize, on: usize) -> bool {
    let (id1, id2) = (b.soa.lig_id_at(mark), b.soa.lig_id_at(on));
    let (comp1, comp2) = (b.soa.lig_comp_at(mark), b.soa.lig_comp_at(on));
    if id1 == id2 {
        id1 == 0 || comp1 == comp2
    } else {
        (id1 > 0 && comp1 == 0) || (id2 > 0 && comp2 == 0)
    }
}

/// The search for the base or ligature of `MarkBasePos` and
/// `MarkLigPos`, which keeps the last base found for the lookup:
/// `accept` says whether a matching glyph may be used.
fn find_base<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    accept: impl Fn(&Buffer, usize) -> bool,
) -> Option<usize> {
    c.iter(Which::Input).set_lookup_props(IGNORE_MARKS);
    let idx = c.buffer.idx;
    if c.last_base_until > idx {
        c.last_base_until = 0;
        c.last_base = None;
    }
    let mut j = idx;
    while j > c.last_base_until {
        let at = j.wrapping_sub(1);
        let mut m = c.match_at(Which::Input, at);
        if m == Match::Match && !accept(c.buffer, at) {
            m = Match::Skip;
        }
        if m == Match::Match {
            c.last_base = Some(at);
            break;
        }
        j = at;
    }
    c.last_base_until = idx;
    match c.last_base {
        Some(b) => Some(b),
        None => {
            if TRACK_UNSAFE {
                c.buffer
                    .unsafe_to_concat_from_outbuffer(0, idx.wrapping_add(1));
            }
            None
        }
    }
}

/// `PairSet::apply` and the tail of `PairPosFormat2::apply`.
fn apply_pair<const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    v1: &ValueRecord<'_>,
    v2: &ValueRecord<'_>,
    len1: usize,
    len2: usize,
    pos: usize,
) {
    let idx = c.buffer.idx;
    let mut p1 = *c.buffer.cur_pos_mut();
    let applied_first = len1 > 0 && apply_value(c, v1, &mut p1);
    *c.buffer.cur_pos_mut() = p1;
    let mut p2 = c.buffer.pos[pos];
    let applied_second = len2 > 0 && apply_value(c, v2, &mut p2);
    c.buffer.pos[pos] = p2;
    if applied_first || applied_second {
        c.buffer.unsafe_to_break(idx, pos.wrapping_add(1));
    } else if TRACK_UNSAFE {
        c.buffer.unsafe_to_concat(idx, pos.wrapping_add(1));
    }
    let mut pos = pos;
    if len2 > 0 {
        pos = pos.wrapping_add(1);
        c.buffer.unsafe_to_break(idx, pos.wrapping_add(1));
    }
    c.buffer.idx = pos;
}

/// `MarkArray::apply`.
#[allow(clippy::too_many_arguments)]
fn mark_array_apply(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    marks: &MarkArray<'_>,
    mark_index: u32,
    row: u32,
    anchors: &AnchorMatrix<'_>,
    class_count: u16,
    glyph_pos: usize,
) -> bool {
    let (mark_class, mark_anchor) =
        match usize::try_from(mark_index).ok().and_then(|i| marks.get(i)) {
            // A Null anchor (format 0) is (0, 0).
            Some((class, a)) => (class, anchor(a).or(Some(AnchorRef::Unknown))),
            None => (0, Some(AnchorRef::Unknown)),
        };
    let row = usize::try_from(row).unwrap_or(usize::MAX);
    if row >= anchors.rows() || mark_class >= class_count {
        return false;
    }
    let found = match anchors.offset(row, mark_class) {
        Some(0) | None => return false,
        Some(_) => anchors.get(row, mark_class),
    };
    let glyph_anchor = match found {
        Ok(Some(a)) => AnchorRef::Known(a),
        Err(ReadError::UnknownFormat(_)) => AnchorRef::Unknown,
        _ => return false,
    };
    apply_mark_attachment(c, mark_anchor, Some(glyph_anchor), glyph_pos);
    true
}

/// `resolve_cross_offset`.
pub(crate) fn resolve_cross_offset(
    pos: &[Pos],
    glyph_pos: usize,
    direction: Direction,
    reversed: bool,
) -> i32 {
    let horizontal = direction.is_horizontal();
    let cross = |p: &Pos| if horizontal { p.y_offset } else { p.x_offset };
    let len = pos.len();
    let mut g = glyph_pos;
    let Some(p) = pos.get(g) else { return 0 };
    let mut offset = cross(p);
    let mut count = 1usize;
    while count < len {
        let Some(p) = pos.get(g) else { break };
        if p.attach_type & ATTACH_TYPE_CURSIVE == 0 || p.attach_chain == 0 {
            break;
        }
        let parent = isize::try_from(g).unwrap_or(0).wrapping_add(if reversed {
            isize::from(p.attach_chain).wrapping_neg()
        } else {
            isize::from(p.attach_chain)
        });
        let Ok(parent) = usize::try_from(parent) else {
            break;
        };
        if parent >= len {
            break;
        }
        g = parent;
        offset = offset.saturating_add(pos.get(g).map_or(0, cross));
        count = count.wrapping_add(1);
    }
    offset
}

/// `apply_mark_attachment`.
fn apply_mark_attachment(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    mark_anchor: Option<AnchorRef<'_>>,
    glyph_anchor: Option<AnchorRef<'_>>,
    glyph_pos: usize,
) {
    let idx = c.buffer.idx;
    c.buffer.unsafe_to_break(glyph_pos, idx.wrapping_add(1));
    let (mark_x, mark_y) = get_anchor(c, mark_anchor);
    let (base_x, base_y) = get_anchor(c, glyph_anchor);
    let offset = (round_to_i32(base_x - mark_x), round_to_i32(base_y - mark_y));
    c.mark_offset = Some(offset);
    place_mark(c, glyph_pos, offset);
}

/// Attaches the current mark to the glyph at `glyph_pos`, `offset` from it.
pub(super) fn attach_mark(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    glyph_pos: usize,
    offset: (i32, i32),
) {
    let idx = c.buffer.idx;
    c.buffer.unsafe_to_break(glyph_pos, idx.wrapping_add(1));
    place_mark(c, glyph_pos, offset);
}

fn place_mark(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    glyph_pos: usize,
    (x, y): (i32, i32),
) {
    let idx = c.buffer.idx;
    let direction = c.buffer.direction;
    let len = c.buffer.len;
    let horizontal = direction.is_horizontal();
    let base_offset = match c.buffer.pos.v.get(..len).and_then(|s| s.get(glyph_pos)) {
        Some(p) if (p.attach_type & ATTACH_TYPE_CURSIVE) == 0 || p.attach_chain == 0 => {
            if horizontal {
                p.y_offset
            } else {
                p.x_offset
            }
        }
        Some(_) => resolve_cross_offset(c.buffer.pos.range(0, len), glyph_pos, direction, false),
        None => 0,
    };
    let chain = i64::try_from(glyph_pos)
        .unwrap_or(0)
        .wrapping_sub(i64::try_from(idx).unwrap_or(0));
    let mark = c.buffer.cur_pos_mut();
    match i16::try_from(chain) {
        Ok(ch) => {
            mark.attach_chain = ch;
            mark.attach_type = ATTACH_TYPE_MARK;
            mark.x_offset = x;
            mark.y_offset = y;
            if direction.is_horizontal() {
                mark.y_offset = mark.y_offset.saturating_add(base_offset);
            } else {
                mark.x_offset = mark.x_offset.saturating_add(base_offset);
            }
            c.buffer.scratch_flags |= scratch::HAS_GPOS_ATTACHMENT;
        }
        Err(_) => mark.attach_chain = 0,
    }
    c.buffer.idx = idx.wrapping_add(1);
}

/// `reverse_cursive_minor_offset`.
pub(super) fn reverse_cursive_minor_offset(
    pos: &mut [Pos],
    i: usize,
    direction: Direction,
    new_parent: usize,
    nesting: u32,
) {
    if nesting > super::apply::MAX_NESTING_LEVEL {
        return;
    }
    let Some(p) = pos.get(i) else { return };
    let (chain, ty) = (p.attach_chain, p.attach_type);
    if chain == 0 || ty & ATTACH_TYPE_CURSIVE == 0 {
        return;
    }
    if let Some(p) = pos.get_mut(i) {
        p.attach_chain = 0;
    }
    let j = isize::try_from(i)
        .unwrap_or(0)
        .wrapping_add(isize::from(chain));
    let Ok(j) = usize::try_from(j) else { return };
    if j >= pos.len() || j == new_parent {
        return;
    }
    let Some(reversed) = chain.checked_neg() else {
        return;
    };
    reverse_cursive_minor_offset(pos, j, direction, new_parent, nesting.wrapping_add(1));
    let pi = pos.get(i).copied().unwrap_or_default();
    if let Some(pj) = pos.get_mut(j) {
        if direction.is_horizontal() {
            pj.y_offset = pi.y_offset.checked_neg().unwrap_or(i32::MAX);
        } else {
            pj.x_offset = pi.x_offset.checked_neg().unwrap_or(i32::MAX);
        }
        pj.attach_chain = reversed;
        pj.attach_type = ty;
    }
}

/// Applies a horizontal cursive attachment from cached or newly resolved anchor deltas.
pub(super) fn finish_cursive_horiz(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    i: usize,
    exit_x: i32,
    entry_x: i32,
    mut y_offset: i32,
) {
    let j = c.buffer.idx;
    c.buffer.unsafe_to_break(i, j.wrapping_add(1));
    let direction = c.direction;
    let rtl_flag = c.lookup_props & u32::from(lookup_flag::RIGHT_TO_LEFT) != 0;
    let len = c.buffer.len;
    let pos = c.buffer.pos.range_mut(0, len);
    let (mut pi, mut pj) = (
        pos.get(i).copied().unwrap_or_default(),
        pos.get(j).copied().unwrap_or_default(),
    );
    match direction {
        Direction::Ltr => {
            pi.x_advance = exit_x.saturating_add(pi.x_offset);
            let d = entry_x.saturating_add(pj.x_offset);
            pj.x_advance = pj.x_advance.saturating_sub(d);
            pj.x_offset = pj.x_offset.saturating_sub(d);
        }
        Direction::Rtl => {
            let d = exit_x.saturating_add(pi.x_offset);
            pi.x_advance = pi.x_advance.saturating_sub(d);
            pi.x_offset = pi.x_offset.saturating_sub(d);
            pj.x_advance = entry_x.saturating_add(pj.x_offset);
        }
        Direction::Ttb | Direction::Btt => return,
    }
    if let Some(p) = pos.get_mut(i) {
        *p = pi;
    }
    if let Some(p) = pos.get_mut(j) {
        *p = pj;
    }

    let (mut child, mut parent) = (i, j);
    if !rtl_flag {
        core::mem::swap(&mut child, &mut parent);
        y_offset = y_offset.checked_neg().unwrap_or(i32::MAX);
    }
    reverse_cursive_minor_offset(pos, child, direction, parent, 0);
    let chain = i64::try_from(parent)
        .unwrap_or(0)
        .wrapping_sub(i64::try_from(child).unwrap_or(0));
    if let Ok(ch) = i16::try_from(chain) {
        if let Some(p) = pos.get_mut(child) {
            p.attach_chain = ch;
            p.attach_type = ATTACH_TYPE_CURSIVE;
            p.y_offset = y_offset;
        }
        let parent_chain = pos.get(parent).map_or(0, |p| p.attach_chain);
        if i32::from(parent_chain) == i32::from(ch).wrapping_neg()
            && let Some(p) = pos.get_mut(parent)
        {
            p.attach_chain = 0;
            p.y_offset = 0;
        }
        c.buffer.scratch_flags |= scratch::HAS_GPOS_ATTACHMENT;
    } else if let Some(p) = pos.get_mut(child) {
        p.attach_chain = 0;
    }
    c.buffer.idx = j.wrapping_add(1);
}

/// `apply_cursive_attachment`.
fn apply_cursive(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    exit: AnchorRef<'_>,
    entry: AnchorRef<'_>,
    i: usize,
) {
    let (exit_x, exit_y) = get_anchor(c, Some(exit));
    let (entry_x, entry_y) = get_anchor(c, Some(entry));
    let direction = c.direction;
    if direction.is_horizontal() {
        let exit_x_px = round_to_i32(exit_x);
        let entry_x_px = round_to_i32(entry_x);
        let y_off_px = round_to_i32(entry_y - exit_y);
        c.cursive_attach = Some((exit_x_px, entry_x_px, y_off_px));
        finish_cursive_horiz(c, i, exit_x_px, entry_x_px, y_off_px);
        return;
    }
    let j = c.buffer.idx;
    c.buffer.unsafe_to_break(i, j.wrapping_add(1));
    let rtl_flag = c.lookup_props & u32::from(lookup_flag::RIGHT_TO_LEFT) != 0;
    let len = c.buffer.len;
    let pos = c.buffer.pos.range_mut(0, len);
    let (mut pi, mut pj) = (
        pos.get(i).copied().unwrap_or_default(),
        pos.get(j).copied().unwrap_or_default(),
    );
    match direction {
        Direction::Ttb => {
            pi.y_advance = round_to_i32(exit_y).saturating_add(pi.y_offset);
            let d = round_to_i32(entry_y).saturating_add(pj.y_offset);
            pj.y_advance = pj.y_advance.saturating_sub(d);
            pj.y_offset = pj.y_offset.saturating_sub(d);
        }
        Direction::Btt => {
            let d = round_to_i32(exit_y).saturating_add(pi.y_offset);
            pi.y_advance = pi.y_advance.saturating_sub(d);
            pi.y_offset = pi.y_offset.saturating_sub(d);
            pj.y_advance = round_to_i32(entry_y);
        }
        Direction::Ltr | Direction::Rtl => return,
    }
    if let Some(p) = pos.get_mut(i) {
        *p = pi;
    }
    if let Some(p) = pos.get_mut(j) {
        *p = pj;
    }

    let (mut child, mut parent) = (i, j);
    let mut x_offset = round_to_i32(entry_x - exit_x);
    if !rtl_flag {
        core::mem::swap(&mut child, &mut parent);
        x_offset = x_offset.checked_neg().unwrap_or(i32::MAX);
    }
    reverse_cursive_minor_offset(pos, child, direction, parent, 0);
    let chain = i64::try_from(parent)
        .unwrap_or(0)
        .wrapping_sub(i64::try_from(child).unwrap_or(0));
    if let Ok(ch) = i16::try_from(chain) {
        if let Some(p) = pos.get_mut(child) {
            p.attach_chain = ch;
            p.attach_type = ATTACH_TYPE_CURSIVE;
            p.x_offset = x_offset;
        }
        let parent_chain = pos.get(parent).map_or(0, |p| p.attach_chain);
        if i32::from(parent_chain) == i32::from(ch).wrapping_neg()
            && let Some(p) = pos.get_mut(parent)
        {
            p.attach_chain = 0;
            p.x_offset = 0;
        }
        c.buffer.scratch_flags |= scratch::HAS_GPOS_ATTACHMENT;
    } else if let Some(p) = pos.get_mut(child) {
        p.attach_chain = 0;
    }
    c.buffer.idx = j.wrapping_add(1);
}

/// `propagate_attachment_offsets`.
fn propagate_attachment_offsets(pos: &mut [Pos], i: usize, direction: Direction, nesting: u32) {
    let Some(p) = pos.get_mut(i) else { return };
    let (chain, ty) = (p.attach_chain, p.attach_type);
    p.attach_chain = 0;
    let j = isize::try_from(i)
        .unwrap_or(0)
        .wrapping_add(isize::from(chain));
    let Ok(j) = usize::try_from(j) else { return };
    if j >= pos.len() || nesting == 0 {
        return;
    }
    if pos.get(j).is_some_and(|p| p.attach_chain != 0) {
        propagate_attachment_offsets(pos, j, direction, nesting.wrapping_sub(1));
    }
    let pj = pos.get(j).copied().unwrap_or_default();
    let horizontal = direction.is_horizontal();
    let forward = direction.is_forward();
    if ty & ATTACH_TYPE_CURSIVE != 0 {
        if let Some(p) = pos.get_mut(i) {
            if horizontal {
                p.y_offset = p.y_offset.saturating_add(pj.y_offset);
            } else {
                p.x_offset = p.x_offset.saturating_add(pj.x_offset);
            }
        }
        return;
    }
    let (mut x, mut y) = pos.get(i).map_or((0, 0), |p| (p.x_offset, p.y_offset));
    if horizontal {
        x = x.saturating_add(pj.x_offset);
    } else {
        y = y.saturating_add(pj.y_offset);
    }
    let adv = |k: usize| pos.get(k).map_or((0, 0), |p| (p.x_advance, p.y_advance));
    if j < i {
        if forward {
            for k in j..i {
                let (ax, ay) = adv(k);
                x = x.saturating_sub(ax);
                y = y.saturating_sub(ay);
            }
        } else {
            for k in j.wrapping_add(1)..i.wrapping_add(1) {
                let (ax, ay) = adv(k);
                x = x.saturating_add(ax);
                y = y.saturating_add(ay);
            }
        }
    } else if forward {
        for k in i..j {
            let (ax, ay) = adv(k);
            x = x.saturating_add(ax);
            y = y.saturating_add(ay);
        }
    } else {
        for k in i.wrapping_add(1)..j.wrapping_add(1) {
            let (ax, ay) = adv(k);
            x = x.saturating_sub(ax);
            y = y.saturating_sub(ay);
        }
    }
    if let Some(p) = pos.get_mut(i) {
        p.x_offset = x;
        p.y_offset = y;
    }
}

/// `GPOS::position_finish_offsets`.
pub(crate) fn position_finish_offsets(buffer: &mut Buffer) {
    if buffer.scratch_flags & scratch::HAS_GPOS_ATTACHMENT == 0 {
        return;
    }
    let direction = buffer.direction;
    let pos = buffer.positions_mut();
    let n = pos.len();
    let nest = super::apply::MAX_NESTING_LEVEL;
    if direction.is_forward() {
        for i in 0..n {
            if pos.get(i).is_some_and(|p| p.attach_chain != 0) {
                propagate_attachment_offsets(pos, i, direction, nest);
            }
        }
    } else {
        for i in (0..n).rev() {
            if pos.get(i).is_some_and(|p| p.attach_chain != 0) {
                propagate_attachment_offsets(pos, i, direction, nest);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair_header(format: u16, f1: u16, f2: u16) -> [u8; 8] {
        let mut buf = [0u8; 8];
        buf[0..2].copy_from_slice(&format.to_be_bytes());
        buf[4..6].copy_from_slice(&f1.to_be_bytes());
        buf[6..8].copy_from_slice(&f2.to_be_bytes());
        buf
    }

    #[test]
    fn adr0420_i1_is_simple_pair_allows_x_device_tables() {
        assert!(is_simple_pair(&pair_header(1, ValueFormat::X_ADVANCE, 0)));
        assert!(is_simple_pair(&pair_header(
            1,
            ValueFormat::X_ADVANCE | ValueFormat::X_ADVANCE_DEVICE,
            0
        )));
        assert!(is_simple_pair(&pair_header(
            2,
            ValueFormat::X_PLACEMENT
                | ValueFormat::X_ADVANCE
                | ValueFormat::X_PLACEMENT_DEVICE
                | ValueFormat::X_ADVANCE_DEVICE,
            0
        )));
        assert!(!is_simple_pair(&pair_header(
            1,
            ValueFormat::X_ADVANCE | ValueFormat::Y_ADVANCE_DEVICE,
            0
        )));
        assert!(!is_simple_pair(&pair_header(
            1,
            ValueFormat::X_ADVANCE | ValueFormat::X_ADVANCE_DEVICE,
            ValueFormat::X_ADVANCE
        )));
    }
}
