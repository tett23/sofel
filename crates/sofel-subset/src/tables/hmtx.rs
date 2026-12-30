//! hmtx and vmtx (and HMTX and VMTX) with their headers
//! (`src/hb-ot-hmtx-table.hh`).

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::be::{i16_at, u16_at, u32_at};
use sofel_write::{Errors, Serializer};

use crate::error::SubsetError;
use crate::plan::Plan;
use crate::tables::Tables;

/// The header tag of a metrics table, and whether its count is 32-bit.
fn header_of(tag: Tag) -> (Tag, bool) {
    match &tag.0 {
        b"hmtx" => (Tag::new(b"hhea"), false),
        b"HMTX" => (Tag::new(b"HHEA"), true),
        b"vmtx" => (Tag::new(b"vhea"), false),
        _ => (Tag::new(b"VHEA"), true),
    }
}

/// HarfBuzz's view of a header: the table when it passes the sanitizer
/// (version 1 and the fixed size).
fn header<'a>(font: &Font<'a>, tag: Tag, wide: bool) -> Option<&'a [u8]> {
    let size = if wide { 38 } else { 36 };
    font.table(tag)
        .filter(|h| h.len() >= size && u16_at(h, 0) == Some(1))
}

/// `hmtxvmtx::accelerator_t`, without variations.
pub(crate) struct MetricsAccel<'a> {
    data: &'a [u8],
    num_long_metrics: u32,
    num_bearings: u32,
    num_advances: u32,
    default_advance: u32,
}

impl<'a> MetricsAccel<'a> {
    pub fn new(font: &Font<'a>, tag: Tag) -> MetricsAccel<'a> {
        let (htag, wide) = header_of(tag);
        let nlm = header(font, htag, wide).map_or(0, |h| {
            if wide {
                u32_at(h, 34).unwrap_or(0)
            } else {
                u32::from(u16_at(h, 34).unwrap_or(0))
            }
        });
        let data = font.table(tag).unwrap_or(&[]);
        let mut len = u32::try_from(data.len()).unwrap_or(u32::MAX);
        if len & 1 != 0 {
            len = len.saturating_sub(1);
        }
        let mut num_long_metrics = nlm.min(len / 4);
        len = len.saturating_sub(num_long_metrics.saturating_mul(4));
        let mut num_bearings = maxp_num_glyphs(font).max(num_long_metrics);
        if u64::from(num_bearings.saturating_sub(num_long_metrics)).saturating_mul(2)
            > u64::from(len)
        {
            num_bearings = num_long_metrics.saturating_add(len / 2);
        }
        len = len.saturating_sub(
            num_bearings
                .saturating_sub(num_long_metrics)
                .saturating_mul(2),
        );
        if num_long_metrics == 0 {
            num_bearings = 0;
            num_long_metrics = 0;
        }
        let upem = crate::tables::hb_upem(font);
        let horizontal = matches!(&tag.0, b"hmtx" | b"HMTX");
        MetricsAccel {
            data,
            num_long_metrics,
            num_bearings,
            num_advances: num_bearings.saturating_add(len / 2),
            default_advance: if horizontal { upem / 2 } else { upem },
        }
    }

    /// `has_data`: whether the table has metrics.
    pub fn has_data(&self) -> bool {
        self.num_bearings != 0
    }

    /// `hmtx_accelerator_t` (or `vmtx_accelerator_t` with `vertical`):
    /// HMTX (VMTX) when it has metrics, else hmtx (vmtx), as
    /// `hb_dual_accelerator_t`.
    pub fn dual(font: &Font<'a>, vertical: bool) -> MetricsAccel<'a> {
        let (upper, lower) = if vertical {
            (Tag::new(b"VMTX"), Tag::new(b"vmtx"))
        } else {
            (Tag::new(b"HMTX"), Tag::new(b"hmtx"))
        };
        let u = MetricsAccel::new(font, upper);
        if u.has_data() {
            u
        } else {
            MetricsAccel::new(font, lower)
        }
    }

    /// The advance and side bearing records.
    fn long_metrics(&self) -> &'a [[u8; 4]] {
        let len = (self.num_long_metrics as usize).saturating_mul(4);
        self.data.get(..len).unwrap_or(&[]).as_chunks::<4>().0
    }

    /// `get_leading_bearing_without_var_unscaled`.
    pub fn side_bearing(&self, g: u32) -> i32 {
        if g < self.num_long_metrics {
            return i32::from(
                i16_at(self.data, (g as usize).saturating_mul(4).saturating_add(2)).unwrap_or(0),
            );
        }
        if g >= self.num_bearings {
            return 0;
        }
        let at = (self.num_long_metrics as usize)
            .saturating_mul(4)
            .saturating_add((g.saturating_sub(self.num_long_metrics) as usize).saturating_mul(2));
        i32::from(i16_at(self.data, at).unwrap_or(0))
    }

    /// `get_advance_without_var_unscaled`.
    pub fn advance(&self, g: u32) -> u32 {
        if g < self.num_bearings {
            let i = g.min(self.num_long_metrics.saturating_sub(1)) as usize;
            return u32::from(u16_at(self.data, 4 * i).unwrap_or(0));
        }
        if self.num_advances == 0 {
            return self.default_advance;
        }
        0
    }
}

/// maxp's (or MAXP's) glyph count, as `face->table.maxp`.
fn maxp_num_glyphs(font: &Font<'_>) -> u32 {
    font.num_glyphs()
}

/// Computes `numLongMetrics` (`nlm`) by walking `new_to_old` (or `map`)
/// backward from `num_output_glyphs` instead of binary-searching excluded
/// `RETAIN_GIDS` gaps.
fn compute_nlm(
    plan: &Plan,
    mtx: &MetricsAccel<'_>,
    map: &alloc::collections::BTreeMap<u32, (u32, i32)>,
    wide: bool,
) -> u32 {
    let max = if wide { u32::MAX } else { 0xFFFF };
    let start_nlm = plan.num_output_glyphs.min(max);
    if start_nlm <= 1 {
        return start_nlm;
    }
    let prev_limit = start_nlm.saturating_sub(1);
    if map.is_empty() {
        let list = &plan.glyphs.new_to_old;
        let kept = match list.last() {
            Some(&(n, _)) if n >= start_nlm => {
                let end = list.partition_point(|&(n, _)| n < start_nlm);
                list.get(..end).unwrap_or(&[])
            }
            _ => list.as_slice(),
        };
        let (last, tail) = match kept.split_last() {
            Some((&(n, o), rest)) if n == prev_limit => (mtx.advance(o), rest),
            _ => (0, kept),
        };
        if last == 0 {
            return match tail.iter().rev().find(|&&(_, o)| mtx.advance(o) != 0) {
                Some(&(k, _)) => k.saturating_add(2),
                None => 1,
            };
        }
        let mut nlm = start_nlm;
        for &(k, o) in tail.iter().rev() {
            if nlm <= 1 || k != nlm.saturating_sub(2) || mtx.advance(o) != last {
                break;
            }
            nlm = nlm.saturating_sub(1);
        }
        nlm
    } else {
        let last = map.get(&prev_limit).map_or(0, |m| m.0);
        if last == 0 {
            return match map.range(..prev_limit).rev().find(|&(_, m)| m.0 != 0) {
                Some((&k, _)) => k.saturating_add(2),
                None => 1,
            };
        }
        let mut nlm = start_nlm;
        for (&k, m) in map.range(..prev_limit).rev() {
            if nlm <= 1 || k != nlm.saturating_sub(2) || m.0 != last {
                break;
            }
            nlm = nlm.saturating_sub(1);
        }
        nlm
    }
}

/// `hmtxvmtx::subset`.
pub(crate) fn subset(
    plan: &Plan,
    font: &Font<'_>,
    tag: Tag,
    _src: &[u8],
    s: &mut Serializer,
    tables: &mut Tables,
) -> Result<bool, SubsetError> {
    let (htag, wide) = header_of(tag);
    let mtx = MetricsAccel::new(font, tag);
    let horizontal = matches!(&tag.0, b"hmtx" | b"HMTX");
    let (map, bounds) = if horizontal {
        (&plan.var.metrics.hmtx, &plan.var.metrics.bounds_width)
    } else {
        (&plan.var.metrics.vmtx, &plan.var.metrics.bounds_height)
    };
    let nlm = compute_nlm(plan, &mtx, map, wide);
    let total = plan.num_output_glyphs;
    let long_len = (nlm as usize).saturating_mul(4);
    let out_len = long_len.saturating_add((total.saturating_sub(nlm) as usize).saturating_mul(2));
    s.note_held(out_len);
    // `subset_update_header` returns false for a header that fails the
    // sanitizer, and HarfBuzz drops the header and this table without
    // failing (root ADR 0204).
    let Some(h_src) = header(font, htag, wide) else {
        return Ok(false);
    };
    if !wide && nlm > 0xFFFF {
        s.err(Errors::INT_OVERFLOW);
        return Ok(false);
    }
    tables.push_with(tag, |out| -> Result<(), SubsetError> {
        let start = out.len();
        out.resize(start.saturating_add(out_len), 0);
        let slice = out.get_mut(start..).unwrap_or(&mut []);
        let (long, short) = slice.split_at_mut(long_len.min(slice.len()));
        let (long, short) = (long.as_chunks_mut::<4>().0, short.as_chunks_mut::<2>().0);
        let src_long = mtx.long_metrics();
        for &(new, old) in &plan.glyphs.new_to_old {
            let slot = long.get_mut(new as usize);
            if map.is_empty()
                && let Some(rec) = src_long.get(old as usize)
            {
                // The advance and the bearing are next to each other.
                if let Some(d) = slot {
                    *d = *rec;
                } else if let Some(d) = short.get_mut(new.saturating_sub(nlm) as usize) {
                    *d = [rec[2], rec[3]];
                }
                continue;
            }
            let (adv, sb) = map
                .get(&new)
                .copied()
                .unwrap_or_else(|| (mtx.advance(old), mtx.side_bearing(old)));
            let [a0, a1] = ((adv & 0xFFFF) as u16).to_be_bytes();
            let [b0, b1] = u16::try_from(sb & 0xFFFF).unwrap_or(0).to_be_bytes();
            if let Some(d) = slot {
                *d = [a0, a1, b0, b1];
            } else if let Some(d) = short.get_mut(new.saturating_sub(nlm) as usize) {
                *d = [b0, b1];
            }
        }
        Ok(())
    })?;
    tables.push_with(htag, |out| -> Result<(), SubsetError> {
        let start = out.len();
        out.extend_from_slice(h_src);
        let h = out.get_mut(start..).unwrap_or(&mut []);
        if wide {
            if let Some(f) = h.get_mut(34..38) {
                f.copy_from_slice(&nlm.to_be_bytes());
            }
        } else if let Some(f) = h.get_mut(34..36) {
            f.copy_from_slice(&((nlm & 0xFFFF) as u16).to_be_bytes());
        }
        if plan.var.instancing() {
            update_header(h, map, bounds);
            super::mvar::apply(plan, font, htag, h)?;
        }
        Ok(())
    })?;
    Ok(false)
}

/// The instancing part of `subset_update_header`: the maximum advance
/// and, from the glyphs with bounds, the minimum side bearings and the
/// maximum extent.
fn update_header(
    h: &mut [u8],
    map: &alloc::collections::BTreeMap<u32, (u32, i32)>,
    bounds: &[u32],
) {
    let mut empty = true;
    let (mut min_lsb, mut min_rsb, mut max_extent) = (0x7FFFi32, 0x7FFFi32, -0x7FFFi32);
    let mut max_adv = 0u32;
    for (&gid, &(adv, lsb)) in map {
        max_adv = max_adv.max(adv);
        let Some(&width) = bounds.get(gid as usize).filter(|&&w| w != u32::MAX) else {
            continue;
        };
        empty = false;
        // `int rsb = adv - lsb - bound_width` in unsigned arithmetic.
        let rsb = adv
            .wrapping_sub(lsb.cast_unsigned())
            .wrapping_sub(width)
            .cast_signed();
        let extent = lsb.cast_unsigned().wrapping_add(width).cast_signed();
        min_lsb = min_lsb.min(lsb);
        min_rsb = min_rsb.min(rsb);
        max_extent = max_extent.max(extent);
    }
    let mut put = |at: usize, v: u16| {
        if let Some(f) = h.get_mut(at..at.saturating_add(2)) {
            f.copy_from_slice(&v.to_be_bytes());
        }
    };
    put(10, (max_adv & 0xFFFF) as u16);
    if !empty {
        put(12, crate::instance::lo16(min_lsb));
        put(14, crate::instance::lo16(min_rsb));
        put(16, crate::instance::lo16(max_extent));
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation
    )]

    use alloc::collections::BTreeMap;
    use alloc::vec;
    use alloc::vec::Vec;
    use sofel_write::build_sfnt;

    use super::*;
    use crate::input::Flags;
    use crate::plan::GlyphMap;
    use crate::set::INVALID;

    fn test_plan(
        num_output_glyphs: u32,
        new_to_old: Vec<(u32, u32)>,
        map: BTreeMap<u32, (u32, i32)>,
    ) -> Plan {
        let mut glyphs = GlyphMap::default();
        glyphs.new_to_old = new_to_old;
        let mut var = crate::instance::VarPlan::default();
        var.metrics.hmtx = map;
        Plan {
            flags: Flags::RETAIN_GIDS,
            num_output_glyphs,
            glyphs,
            unicodes: crate::RangeSet::new(),
            unicode_to_new_gid: Vec::new(),
            unicode_to_old: Vec::new(),
            glyphset: crate::RangeSet::new(),
            glyphs_requested: crate::RangeSet::new(),
            name_overrides: BTreeMap::new(),
            name_ids: crate::RangeSet::new(),
            name_languages: crate::RangeSet::new(),
            drop_tables: crate::plan::FilterSet::default(),
            no_subset_tables: crate::plan::FilterSet::default(),
            os2_min_cp: INVALID,
            os2_max_cp: INVALID,
            force_long_loca: false,
            var,
            inert_gvar: false,
            room_scale: 0.0,
            source_glyphs: 0,
            layout: crate::plan::PlanLayout::default(),
            glyphset_cmaped: crate::RangeSet::new(),
            glyphset_mathed: crate::RangeSet::new(),
            glyphset_varced: crate::RangeSet::new(),
            color: crate::tables::colr::ColorPlan::default(),
            prepared: None,
        }
    }

    fn nlm_reference(
        plan: &Plan,
        mtx: &MetricsAccel<'_>,
        map: &BTreeMap<u32, (u32, i32)>,
        wide: bool,
    ) -> u32 {
        let max = if wide { u32::MAX } else { 0xFFFF };
        let new_adv = |new: u32| {
            if map.is_empty() {
                plan.glyphs
                    .new_to_old
                    .binary_search_by_key(&new, |p| p.0)
                    .ok()
                    .and_then(|i| plan.glyphs.new_to_old.get(i))
                    .map_or(0, |&(_, o)| mtx.advance(o))
            } else {
                map.get(&new).map_or(0, |m| m.0)
            }
        };
        let mut nlm = plan.num_output_glyphs.min(max);
        let last = new_adv(nlm.wrapping_sub(1));
        while nlm > 1 && last == new_adv(nlm.saturating_sub(2)) {
            nlm = nlm.saturating_sub(1);
        }
        nlm
    }

    fn hmtx_font_bytes(advances: &[(u16, i16)], wide: bool) -> Vec<u8> {
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());

        let mut maxp = vec![0u8; 6];
        maxp[0..4].copy_from_slice(&0x0000_5000u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&(advances.len().min(0xFFFF) as u16).to_be_bytes());

        let mut hmtx_bytes = Vec::with_capacity(advances.len() * 4);
        for &(adv, lsb) in advances {
            hmtx_bytes.extend_from_slice(&adv.to_be_bytes());
            hmtx_bytes.extend_from_slice(&lsb.to_be_bytes());
        }

        if wide {
            let mut hhea = vec![0u8; 38];
            hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
            hhea[34..38].copy_from_slice(&(advances.len() as u32).to_be_bytes());
            build_sfnt(&[
                (Tag::new(b"HHEA"), &hhea),
                (Tag::new(b"HMTX"), &hmtx_bytes),
                (Tag::new(b"head"), &head),
                (Tag::new(b"maxp"), &maxp),
            ])
            .unwrap()
        } else {
            let mut hhea = vec![0u8; 36];
            hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
            hhea[34..36].copy_from_slice(&(advances.len() as u16).to_be_bytes());
            build_sfnt(&[
                (Tag::new(b"head"), &head),
                (Tag::new(b"hhea"), &hhea),
                (Tag::new(b"hmtx"), &hmtx_bytes),
                (Tag::new(b"maxp"), &maxp),
            ])
            .unwrap()
        }
    }

    fn subset_hmtx_reference(
        plan: &Plan,
        font: &Font<'_>,
        tag: Tag,
        nlm: u32,
    ) -> (Vec<u8>, Vec<u8>) {
        let (htag, wide) = header_of(tag);
        let mtx = MetricsAccel::new(font, tag);
        let map = &plan.var.metrics.hmtx;
        let total = plan.num_output_glyphs;
        let long_len = (nlm as usize) * 4;
        let mut out = vec![0u8; long_len + (total.saturating_sub(nlm) as usize) * 2];
        for &(new, old) in &plan.glyphs.new_to_old {
            let (adv, sb) = map
                .get(&new)
                .copied()
                .unwrap_or_else(|| (mtx.advance(old), mtx.side_bearing(old)));
            let [a0, a1] = ((adv & 0xFFFF) as u16).to_be_bytes();
            let [b0, b1] = u16::try_from(sb & 0xFFFF).unwrap_or(0).to_be_bytes();
            if new < nlm {
                let at = (new as usize) * 4;
                out[at..at + 4].copy_from_slice(&[a0, a1, b0, b1]);
            } else {
                let at = long_len + ((new - nlm) as usize) * 2;
                out[at..at + 2].copy_from_slice(&[b0, b1]);
            }
        }
        let mut h = font.table(htag).unwrap().to_vec();
        if wide {
            h[34..38].copy_from_slice(&nlm.to_be_bytes());
        } else {
            h[34..36].copy_from_slice(&((nlm & 0xFFFF) as u16).to_be_bytes());
        }
        (out, h)
    }

    #[test]
    fn adr0432_i1_i2_hmtx_retain_gids_nlm_and_parity() {
        let advances = [
            (500, 10),
            (0, 20),
            (600, -15),
            (600, 25),
            (0, -5),
            (700, 30),
            (700, 35),
            (700, 40),
        ];
        let font_bytes = hmtx_font_bytes(&advances, false);
        let font = Font::new(&font_bytes, 0).unwrap();
        let tag = Tag::new(b"hmtx");
        let htag = Tag::new(b"hhea");
        let mtx = MetricsAccel::new(&font, tag);

        type Case = (u32, Vec<(u32, u32)>, BTreeMap<u32, (u32, i32)>);
        let cases: Vec<Case> = vec![
            (0, vec![], BTreeMap::new()),
            (1, vec![(0, 0)], BTreeMap::new()),
            (2, vec![(0, 0), (1, 1)], BTreeMap::new()),
            (2, vec![(0, 1), (1, 4)], BTreeMap::new()),
            (2, vec![(0, 2), (1, 3)], BTreeMap::new()),
            // Trailing zero gap (`last == 0`) stopping at non-zero glyph 2.
            (100, vec![(0, 0), (2, 2), (99, 1)], BTreeMap::new()),
            // Trailing zero gap (`last == 0`) with RETAIN_NUM_GLYPHS style excluded tail.
            (100, vec![(0, 0), (3, 3)], BTreeMap::new()),
            // All zero advances (`nlm == 1`).
            (50, vec![(0, 1), (10, 4), (49, 1)], BTreeMap::new()),
            // Trailing non-zero contiguous advances (`5, 6, 7` all 700 -> nlm = 6).
            (8, vec![(0, 0), (5, 5), (6, 6), (7, 7)], BTreeMap::new()),
            // Trailing non-zero with preceding gap (`6` excluded, `7` = 700 -> nlm = 8).
            (8, vec![(0, 0), (5, 5), (7, 7)], BTreeMap::new()),
            // Non-empty instancing map with trailing zero gap (`last == 0`).
            (
                40,
                vec![(0, 0), (4, 2), (39, 1)],
                BTreeMap::from([(0, (500, 10)), (4, (650, -3)), (39, (0, 7))]),
            ),
            // Non-empty instancing map with trailing contiguous non-zero advances.
            (
                5,
                vec![(0, 0), (2, 2), (3, 3), (4, 4)],
                BTreeMap::from([(0, (500, 10)), (2, (800, 1)), (3, (800, 2)), (4, (800, 3))]),
            ),
        ];

        for (num_out, new_to_old, map) in cases {
            let plan = test_plan(num_out, new_to_old, map);
            let actual_nlm = compute_nlm(&plan, &mtx, &plan.var.metrics.hmtx, false);
            let ref_nlm = nlm_reference(&plan, &mtx, &plan.var.metrics.hmtx, false);
            assert_eq!(actual_nlm, ref_nlm, "num_out={num_out}");

            let mut s = Serializer::new();
            let mut tables = Tables::default();
            let needed = subset(&plan, &font, tag, &[], &mut s, &mut tables).unwrap();
            assert!(!needed);
            assert_eq!(
                s.peak_len(),
                (actual_nlm as usize) * 4 + (num_out.saturating_sub(actual_nlm) as usize) * 2
            );
            let (ref_hmtx, ref_hhea) = subset_hmtx_reference(&plan, &font, tag, ref_nlm);
            assert_eq!(tables.get(tag).unwrap(), ref_hmtx.as_slice());
            assert_eq!(tables.get(htag).unwrap(), ref_hhea.as_slice());
        }

        // `num_output_glyphs > 0xFFFF`: `hmtx` caps `nlm` at `0xFFFF`, `HMTX` does not.
        let wide_plan = test_plan(
            70_000,
            vec![(0, 0), (50_000, 2), (69_999, 5)],
            BTreeMap::new(),
        );
        assert_eq!(
            compute_nlm(&wide_plan, &mtx, &wide_plan.var.metrics.hmtx, false),
            nlm_reference(&wide_plan, &mtx, &wide_plan.var.metrics.hmtx, false)
        );
        let wide_font_bytes = hmtx_font_bytes(&advances, true);
        let wide_font = Font::new(&wide_font_bytes, 0).unwrap();
        let wide_mtx = MetricsAccel::new(&wide_font, Tag::new(b"HMTX"));
        assert_eq!(
            compute_nlm(&wide_plan, &wide_mtx, &wide_plan.var.metrics.hmtx, true),
            nlm_reference(&wide_plan, &wide_mtx, &wide_plan.var.metrics.hmtx, true)
        );
    }
}
