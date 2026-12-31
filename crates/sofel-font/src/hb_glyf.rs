//! HarfBuzz's gvar phantom-point path for glyf metrics (ADR 0027).

use alloc::{boxed::Box, vec, vec::Vec};
use sofel_geom::float::{hb_clamp_to_i32, hb_roundf32, i32_to_f32};
use sofel_read::{GlyphId, glyf};
use sofel_simd::point_bounds;

use crate::glyf_data::Glyph as HbGlyphData;
use crate::glyf_points::GlyfPoints;
use crate::var::StoreCacheEntry;
use crate::var::gvar::{GvarCacheEntry, HbScratch};
use crate::{Font, GlyphExtents, var::Instance};

const MAX_DEPTH: usize = 64;
const USE_MY_METRICS: u16 = glyf::USE_MY_METRICS;

const HB_CHILD_BUCKETS: usize = 512;
const HB_CHILD_WAYS: usize = 2;
const HB_CHILD_PT_ARENA_CAP: usize = 16_384;

#[derive(Clone, Copy, Debug)]
struct HbChildSlot {
    pt_offset: u64,
    glyph: u32,
    budget_cost: u32,
    pp1_x: f32,
    n_points: u16,
    has_pp1: bool,
}

impl HbChildSlot {
    const EMPTY: Self = Self {
        pt_offset: u64::MAX,
        glyph: 0,
        budget_cost: 0,
        pp1_x: 0.0,
        n_points: 0,
        has_pp1: false,
    };
}

#[derive(Clone, Debug)]
struct HbChildCache {
    font_serial: u64,
    coords_inline: [i32; 16],
    coords_len: u8,
    coords_extra: Vec<i32>,
    pt_head: u64,
    slots: Box<[[HbChildSlot; HB_CHILD_WAYS]]>,
    points: Box<[[f32; 2]]>,
}

struct HbChildHit<'a> {
    points: &'a [[f32; 2]],
    pp1_x: Option<f32>,
    budget_cost: u32,
}

impl HbChildCache {
    #[cold]
    fn new() -> Box<Self> {
        Box::new(Self {
            font_serial: 0,
            coords_inline: [0; 16],
            coords_len: 0,
            coords_extra: Vec::new(),
            pt_head: 0,
            slots: vec![[HbChildSlot::EMPTY; HB_CHILD_WAYS]; HB_CHILD_BUCKETS].into_boxed_slice(),
            points: vec![[0.0; 2]; HB_CHILD_PT_ARENA_CAP].into_boxed_slice(),
        })
    }

    #[inline]
    fn bucket(glyph: u32) -> usize {
        let mixed = (glyph.wrapping_mul(0x9E37_79B1) >> 23) & 0x1ff;
        usize::try_from(mixed).unwrap_or(0)
    }

    #[inline]
    fn invalidate(&mut self) {
        if self.pt_head > u64::MAX / 2 {
            self.slots.fill([HbChildSlot::EMPTY; HB_CHILD_WAYS]);
            self.pt_head = 0;
        } else {
            self.pt_head = self.pt_head.wrapping_add(
                u64::try_from(HB_CHILD_PT_ARENA_CAP)
                    .unwrap_or(0)
                    .wrapping_add(1),
            );
        }
    }

    #[inline]
    fn coords_match(&self, coords: &[i32]) -> bool {
        if self.coords_len <= 16 {
            self.coords_inline.get(..usize::from(self.coords_len)) == Some(coords)
        } else {
            self.coords_extra.as_slice() == coords
        }
    }

    fn prepare_context(&mut self, font_serial: u64, coords: &[i32]) {
        if self.font_serial == font_serial && self.coords_match(coords) {
            return;
        }
        self.font_serial = font_serial;
        if let Ok(len) = u8::try_from(coords.len())
            && len <= 16
        {
            self.coords_len = len;
            if let Some(dst) = self.coords_inline.get_mut(..usize::from(len)) {
                dst.copy_from_slice(coords);
            }
            self.coords_extra.clear();
        } else {
            self.coords_len = u8::MAX;
            self.coords_extra.clear();
            self.coords_extra.extend_from_slice(coords);
        }
        self.invalidate();
    }

    #[inline]
    fn is_valid_offset(&self, offset: u64) -> bool {
        self.pt_head
            .checked_sub(offset)
            .is_some_and(|age| age <= u64::try_from(HB_CHILD_PT_ARENA_CAP).unwrap_or(0))
    }

    #[inline]
    fn lookup(&self, glyph: u32, need_metrics: bool) -> Option<HbChildHit<'_>> {
        let bucket = self.slots.get(Self::bucket(glyph))?;
        for slot in bucket {
            if slot.glyph == glyph
                && self.is_valid_offset(slot.pt_offset)
                && (!need_metrics || slot.has_pp1)
            {
                let mask = u64::try_from(HB_CHILD_PT_ARENA_CAP).ok()?.saturating_sub(1);
                let start = usize::try_from(slot.pt_offset & mask).ok()?;
                let end = start.checked_add(usize::from(slot.n_points))?;
                let points = self.points.get(start..end)?;
                return Some(HbChildHit {
                    points,
                    pp1_x: slot.has_pp1.then_some(slot.pp1_x),
                    budget_cost: slot.budget_cost,
                });
            }
        }
        None
    }

    fn insert(&mut self, glyph: u32, pts: &[[f32; 2]], pp1_x: Option<f32>, budget_cost: u32) {
        let n = pts.len();
        let Ok(n_points) = u16::try_from(n) else {
            return;
        };
        if n > HB_CHILD_PT_ARENA_CAP {
            return;
        }
        if self.pt_head > u64::MAX / 2 {
            self.slots.fill([HbChildSlot::EMPTY; HB_CHILD_WAYS]);
            self.pt_head = 0;
        }
        let cap_u64 = u64::try_from(HB_CHILD_PT_ARENA_CAP).unwrap_or(0);
        let mask = cap_u64.saturating_sub(1);
        let mut ring_pos = usize::try_from(self.pt_head & mask).unwrap_or(0);
        if ring_pos.saturating_add(n) > HB_CHILD_PT_ARENA_CAP {
            let skip = u64::try_from(HB_CHILD_PT_ARENA_CAP.saturating_sub(ring_pos)).unwrap_or(0);
            self.pt_head = self.pt_head.wrapping_add(skip);
            ring_pos = 0;
        }
        let Some(dst) = self.points.get_mut(ring_pos..ring_pos.saturating_add(n)) else {
            return;
        };
        dst.copy_from_slice(pts);
        let entry_offset = self.pt_head;
        self.pt_head = self.pt_head.wrapping_add(u64::try_from(n).unwrap_or(0));

        let head_now = self.pt_head;
        let Some(bucket) = self.slots.get_mut(Self::bucket(glyph)) else {
            return;
        };
        let is_valid = |offset: u64| {
            head_now
                .checked_sub(offset)
                .is_some_and(|age| age <= cap_u64)
        };
        let [s0, s1] = bucket;
        let target = if s0.glyph == glyph && s0.pt_offset != u64::MAX {
            s0
        } else if s1.glyph == glyph && s1.pt_offset != u64::MAX {
            s1
        } else if !is_valid(s0.pt_offset) {
            s0
        } else if !is_valid(s1.pt_offset) || s1.pt_offset <= s0.pt_offset {
            s1
        } else {
            s0
        };
        *target = HbChildSlot {
            pt_offset: entry_offset,
            glyph,
            budget_cost,
            pp1_x: pp1_x.unwrap_or(0.0),
            n_points,
            has_pp1: pp1_x.is_some(),
        };
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct HbScratchCache {
    pub(crate) hvar: StoreCacheEntry<i32, f32>,
    pub(crate) vvar: StoreCacheEntry<i32, f32>,
    pub(crate) gvar: GvarCacheEntry<i32, f32>,
}

/// Reused point and gvar buffers for glyph metric queries.
#[derive(Clone, Debug, Default)]
pub struct GlyphScratch {
    /// The points of the glyphs read so far.
    outline: Vec<[f32; 2]>,
    simple: GlyfPoints,
    /// The components of the composite glyphs being read, the innermost
    /// last, and where gvar puts each.
    components: Vec<glyf::Component>,
    positions: Vec<[f32; 2]>,
    gvar: HbScratch,
    pub(crate) cache: HbScratchCache,
    child_cache: Option<Box<HbChildCache>>,
    stack: Vec<u32>,
}

impl GlyphScratch {
    /// Forgets pointer-keyed variation caches while retaining allocated buffer capacity.
    pub fn clear(&mut self) {
        self.outline.clear();
        self.components.clear();
        self.positions.clear();
        self.stack.clear();
        self.cache.hvar.key.active = false;
        self.cache.vvar.key.active = false;
        self.cache.gvar.key.active = false;
        if let Some(cache) = self.child_cache.as_deref_mut() {
            cache.invalidate();
        }
    }
}

pub(crate) fn phantoms(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scratch: &mut GlyphScratch,
) -> Option<[[f32; 2]; 4]> {
    let mut budget = 1 << 24;
    phantoms_at(instance, glyph, scratch, &mut budget)
}

pub(crate) fn extents(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scratch: &mut GlyphScratch,
) -> Option<GlyphExtents> {
    let rect = control_box(instance, glyph, scratch)?;
    let (min_x, max_x, min_y, max_y) = (rect.x_min, rect.x_max, rect.y_min, rect.y_max);
    let x_min = hb_roundf32(min_x);
    let x_max = hb_roundf32(max_x);
    let y_min = hb_roundf32(min_y);
    let y_max = hb_roundf32(max_y);
    Some(GlyphExtents {
        x_bearing: hb_clamp_to_i32(x_min),
        y_bearing: hb_clamp_to_i32(y_max),
        width: hb_clamp_to_i32(x_max - x_min),
        height: hb_clamp_to_i32(y_min - y_max),
    })
}

/// The unrounded control box used when HarfBuzz draws a glyf layer for COLR.
pub(crate) fn control_box(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scratch: &mut GlyphScratch,
) -> Option<sofel_geom::Rect> {
    if !instance.location().hb_nonzero() {
        return simple_control_box(instance.font(), glyph, scratch);
    }
    if let Some(cache) = scratch.child_cache.as_deref_mut() {
        cache.prepare_context(
            instance.font().serial(),
            instance.location().coords_normalized(),
        );
    }
    let mut budget = 1 << 24;
    scratch.outline.clear();
    scratch.components.clear();
    scratch.positions.clear();
    let mut gvar_cache = core::mem::take(&mut scratch.cache.gvar);
    let resolved = instance.resolve_hb_gvar(Some(&mut gvar_cache));
    let phantoms = outline_at(
        instance,
        glyph,
        resolved.as_ref(),
        scratch,
        &mut budget,
        true,
    );
    scratch.cache.gvar = gvar_cache;
    let [shift, _] = phantoms?[0];
    let Some((&first, points)) = scratch.outline.split_first() else {
        return Some(sofel_geom::Rect::default());
    };
    // The order of points stays when all move alike.
    let [min_x, min_y, max_x, max_y] = point_bounds(first, points);
    let (min_x, max_x) = (min_x - shift, max_x - shift);
    if min_x >= max_x || min_y >= max_y {
        return Some(sofel_geom::Rect::default());
    }
    Some(sofel_geom::Rect {
        x_min: min_x,
        y_min: min_y,
        x_max: max_x,
        y_max: max_y,
    })
}

fn simple_control_box(
    font: &Font<'_>,
    glyph: GlyphId,
    scratch: &mut GlyphScratch,
) -> Option<sofel_geom::Rect> {
    let glyf = font.hb_glyf?;
    if glyph.0 >= glyf.num_glyphs() {
        return None;
    }
    let data = glyf.glyph(glyph);
    if data.contours == 0 {
        return Some(sofel_geom::Rect::default());
    }
    if data.contours < 0 {
        return None;
    }
    let parsed = glyf::Glyph::new(data.bytes).ok()?;
    let header = parsed.simple_header().ok()?;
    scratch.simple.read(&header)?;
    let Some([min_x, min_y, max_x, max_y]) = scratch.simple.bounds() else {
        return Some(sofel_geom::Rect::default());
    };
    let shift =
        i32_to_f32(i32::from(data.x_min).saturating_sub(i32::from(font.metrics.bearing(glyph))));
    let (min_x, max_x) = (i32_to_f32(min_x) - shift, i32_to_f32(max_x) - shift);
    let (min_y, max_y) = (i32_to_f32(min_y), i32_to_f32(max_y));
    if min_x >= max_x || min_y >= max_y {
        return Some(sofel_geom::Rect::default());
    }
    Some(sofel_geom::Rect {
        x_min: min_x,
        y_min: min_y,
        x_max: max_x,
        y_max: max_y,
    })
}

/// The phantom points before gvar.
fn design_phantoms(font: &Font<'_>, glyph: GlyphId, data: &HbGlyphData<'_>) -> [[f32; 2]; 4] {
    let left = f32::from(data.x_min) - f32::from(font.metrics.bearing(glyph));
    let right = left + f32::from(font.metrics.advance(glyph, font.hb_units_per_em() / 2));
    let top = f32::from(data.y_max) + f32::from(font.vmetrics.bearing(glyph));
    let bottom = top - f32::from(font.vmetrics.advance(glyph, font.hb_units_per_em()));
    [[left, 0.0], [right, 0.0], [0.0, top], [0.0, bottom]]
}

/// Appends the points of `glyph` to `scratch.outline` and gives its phantom
/// points. After `None` the scratch holds a part of the outline.
fn outline_at(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    gvar: Option<&crate::var::gvar::ResolvedHbGvar<'_>>,
    scratch: &mut GlyphScratch,
    budget: &mut i64,
    need_metrics: bool,
) -> Option<[[f32; 2]; 4]> {
    if scratch.stack.len() > MAX_DEPTH || scratch.stack.contains(&glyph.0) || *budget < 16 {
        return None;
    }
    let font = instance.font();
    let glyf = font.hb_glyf?;
    if glyph.0 >= glyf.num_glyphs() {
        return None;
    }
    let budget_before = *budget;
    *budget = budget.saturating_sub(16);
    let data = glyf.glyph(glyph);
    // `outline_at` only feeds `control_box`, which reads `pp1.x` (`design[0][0]`)
    // and never interpolates phantom points into outline contours.
    let left = if need_metrics {
        f32::from(data.x_min) - f32::from(font.metrics.bearing(glyph))
    } else {
        0.0
    };
    let design = [[left, 0.0], [0.0; 2], [0.0; 2], [0.0; 2]];
    let start = scratch.outline.len();
    if data.contours > 0 {
        let parsed = glyf::Glyph::new(data.bytes).ok()?;
        let header = parsed.simple_header().ok()?;
        let count = header.num_points();
        scratch.simple.read(&header)?;
        let end = start.checked_add(count)?;
        scratch
            .simple
            .extend_f32_with_phantoms(&mut scratch.outline, &design)?;
        if scratch.outline.len() != end.checked_add(4)? {
            return None;
        }
        if let Some(resolved) = gvar {
            Instance::hb_gvar_points_resolved(
                resolved,
                glyph.0,
                scratch.outline.get_mut(start..)?,
                || header.end_points().map(usize::from),
                &mut scratch.gvar,
                false,
                budget,
            )
            .ok()?;
        }
        let phantoms: [[f32; 2]; 4] = scratch.outline.get(end..)?.try_into().ok()?;
        scratch.outline.truncate(end);
        if !scratch.stack.is_empty()
            && let Some(pts) = scratch.outline.get(start..end)
            && let Ok(cost) = u32::try_from(budget_before.saturating_sub(*budget))
        {
            let cache = scratch.child_cache.get_or_insert_with(|| {
                let mut cache = HbChildCache::new();
                cache.prepare_context(font.serial(), instance.location().coords_normalized());
                cache
            });
            cache.insert(glyph.0, pts, need_metrics.then_some(phantoms[0][0]), cost);
        }
        return Some(phantoms);
    }
    scratch.stack.push(glyph.0);
    let result = pushed_composite_at(instance, glyph, gvar, data, design, start, scratch, budget);
    scratch.stack.pop();
    result
}

#[allow(clippy::too_many_arguments)]
fn pushed_composite_at(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    gvar: Option<&crate::var::gvar::ResolvedHbGvar<'_>>,
    data: HbGlyphData<'_>,
    design: [[f32; 2]; 4],
    start: usize,
    scratch: &mut GlyphScratch,
    budget: &mut i64,
) -> Option<[[f32; 2]; 4]> {
    let font = instance.font();
    let glyf = font.hb_glyf?;
    let first = scratch.components.len();
    if data.contours < 0 {
        let parsed = glyf::Glyph::new(data.bytes).ok()?;
        for component in parsed.components(glyf.extended()) {
            let component = component.ok()?;
            scratch.components.push(component);
            scratch.outline.push(if component.args_are_xy() {
                [i32_to_f32(component.arg1), i32_to_f32(component.arg2)]
            } else {
                [0.0; 2]
            });
        }
    }
    let last = scratch.components.len();
    let count = last.checked_sub(first)?;
    scratch.outline.extend_from_slice(&design);
    // Each component is a contour of its own.
    if let Some(resolved) = gvar {
        Instance::hb_gvar_points_resolved(
            resolved,
            glyph.0,
            scratch.outline.get_mut(start..)?,
            || 0..count,
            &mut scratch.gvar,
            false,
            budget,
        )
        .ok()?;
    }
    let end = start.checked_add(count)?;
    let mut phantoms: [[f32; 2]; 4] = scratch.outline.get(end..)?.try_into().ok()?;
    scratch
        .positions
        .extend_from_slice(scratch.outline.get(start..end)?);
    scratch.outline.truncate(start);
    for index in first..last {
        let component = *scratch.components.get(index)?;
        let [dx, dy] = *scratch.positions.get(index)?;
        if scratch.stack.contains(&component.glyph.0) {
            continue;
        }
        let child_at = scratch.outline.len();
        let child_need_metrics = component.flags & USE_MY_METRICS != 0;
        let mut hit = false;
        if scratch.stack.len() <= MAX_DEPTH
            && let Some(cache) = scratch.child_cache.as_deref()
            && let Some(child_hit) = cache.lookup(component.glyph.0, child_need_metrics)
            && *budget >= i64::from(child_hit.budget_cost)
        {
            *budget = budget.saturating_sub(i64::from(child_hit.budget_cost));
            scratch.outline.extend_from_slice(child_hit.points);
            if let Some(pp1_x) = child_hit.pp1_x {
                phantoms[0][0] = pp1_x;
            }
            hit = true;
        }
        if !hit {
            let child_phantoms = outline_at(
                instance,
                component.glyph,
                gvar,
                scratch,
                budget,
                child_need_metrics,
            )?;
            if child_need_metrics {
                phantoms = child_phantoms;
            }
        }
        let (parents, child) = scratch
            .outline
            .get_mut(start..)?
            .split_at_mut_checked(child_at.checked_sub(start)?)?;
        if !component.has_scale() {
            if dx != 0.0 || dy != 0.0 {
                for point in &mut *child {
                    point[0] += dx;
                    point[1] += dy;
                }
            }
        } else {
            let xx = f32::from(component.xx) / 16384.0;
            let yx = f32::from(component.yx) / 16384.0;
            let xy = f32::from(component.xy) / 16384.0;
            let yy = f32::from(component.yy) / 16384.0;
            let scaled_offset = component.flags
                & (glyf::SCALED_COMPONENT_OFFSET | glyf::UNSCALED_COMPONENT_OFFSET)
                == glyf::SCALED_COMPONENT_OFFSET;
            if scaled_offset {
                for point in &mut *child {
                    let [x, y] = [point[0] + dx, point[1] + dy];
                    *point = [x * xx + y * xy, x * yx + y * yy];
                }
            } else {
                for point in &mut *child {
                    let [x, y] = *point;
                    *point = [x * xx + y * xy + dx, x * yx + y * yy + dy];
                }
            }
        }
        if !component.args_are_xy() {
            let parent = usize::try_from(component.arg1)
                .ok()
                .and_then(|i| parents.get(i))
                .copied();
            let anchor = usize::try_from(component.arg2)
                .ok()
                .and_then(|i| child.get(i))
                .copied();
            if let (Some(parent), Some(anchor)) = (parent, anchor) {
                let dx = parent[0] - anchor[0];
                let dy = parent[1] - anchor[1];
                for point in child {
                    point[0] += dx;
                    point[1] += dy;
                }
            }
        }
    }
    scratch.components.truncate(first);
    scratch.positions.truncate(first);
    Some(phantoms)
}

fn phantoms_at(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scratch: &mut GlyphScratch,
    budget: &mut i64,
) -> Option<[[f32; 2]; 4]> {
    if scratch.stack.len() > MAX_DEPTH || scratch.stack.contains(&glyph.0) || *budget < 16 {
        return None;
    }
    *budget = budget.saturating_sub(16);
    let font = instance.font();
    let glyf = font.hb_glyf?;
    if glyph.0 >= glyf.num_glyphs() {
        return None;
    }
    let data = glyf.glyph(glyph);
    let mut components = Vec::new();
    let count = if data.contours > 0 {
        let parsed = glyf::Glyph::new(data.bytes).ok()?;
        usize::try_from(parsed.simple().ok()?.num_points()).ok()?
    } else if data.contours < 0 {
        components.extend(glyf.components(&data));
        components.len()
    } else {
        0
    };
    scratch.outline.clear();
    scratch.outline.resize(count, [0.0; 2]);
    scratch.outline.extend(design_phantoms(font, glyph, &data));
    // Each component is a contour of its own; a simple glyph's contours do
    // not matter to its phantom points.
    let simple = data.contours > 0;
    instance
        .hb_gvar_points(
            glyph.0,
            &mut scratch.outline,
            || 0..count,
            &mut scratch.gvar,
            &mut scratch.cache.gvar,
            simple,
            budget,
        )
        .ok()?;
    let mut phantoms = scratch.outline.get(count..)?.try_into().ok()?;
    if data.contours < 0 {
        scratch.stack.push(glyph.0);
        // Earlier USE_MY_METRICS components are overwritten by the last one.
        let selected = components.into_iter().rev().find(|(flags, component)| {
            flags & USE_MY_METRICS != 0 && !scratch.stack.contains(component)
        });
        let child = selected
            .map(|(_, component)| phantoms_at(instance, GlyphId(component), scratch, budget));
        scratch.stack.pop();
        if let Some(child) = child {
            phantoms = child?;
        }
    }
    Some(phantoms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
    fn adr0430_i4_simple_glyf_control_box_avoids_scratch_alloc_and_handles_boundaries() {
        use alloc::vec;
        fn sfnt(tables: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
            let mut list: Vec<(&[u8; 4], &[u8])> = tables.to_vec();
            list.sort_by_key(|(t, _)| *t);
            let n = u16::try_from(list.len()).unwrap();
            let mut out = vec![0, 1, 0, 0];
            out.extend_from_slice(&n.to_be_bytes());
            let mut entry = 1u16;
            let mut selector = 0u16;
            while usize::from(entry * 2) <= usize::from(n) {
                entry *= 2;
                selector += 1;
            }
            let search = entry * 16;
            out.extend_from_slice(&search.to_be_bytes());
            out.extend_from_slice(&selector.to_be_bytes());
            out.extend_from_slice(&(n * 16 - search).to_be_bytes());
            let mut offset = 12 + usize::from(n) * 16;
            for (tag, data) in &list {
                out.extend_from_slice(*tag);
                out.extend_from_slice(&0u32.to_be_bytes());
                out.extend_from_slice(&u32::try_from(offset).unwrap().to_be_bytes());
                out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_be_bytes());
                offset += (data.len() + 3) & !3;
            }
            for (_, data) in &list {
                out.extend_from_slice(data);
                while out.len() % 4 != 0 {
                    out.push(0);
                }
            }
            out
        }

        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        head[50..52].copy_from_slice(&1i16.to_be_bytes()); // long loca
        let mut maxp = [0u8; 32];
        maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&6u16.to_be_bytes()); // 6 glyphs
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&6u16.to_be_bytes()); // 6 hMetrics
        // hmtx: advance 500, lsb = [10, 20, 0, 0, 0, 250]
        let mut hmtx = Vec::new();
        for lsb in [10i16, 20, 0, 0, 0, 250] {
            hmtx.extend_from_slice(&500u16.to_be_bytes());
            hmtx.extend_from_slice(&lsb.to_be_bytes());
        }

        // g0: empty
        // g1: simple triangle (x: 50..250, y: -10..300), lsb = 20 -> shifted x: 20..220
        let g1 = vec![
            0, 1, // contours = 1
            0, 50, 0xFF, 0xF6, 0, 250, 1, 44, // xMin=50, yMin=-10, xMax=250, yMax=300
            0, 2, // endPtsOfContours[0] = 2
            0, 0, // instructionLength = 0
            1, 1, 1, // flags (on curve)
            50, 200, 0, // dx: 50, +200, -50
            0xFF, 0xF6, 0, 310, // wait: simple flags; unused by fast path
        ];
        // Build valid g1: 3 points (50, -10), (250, -10), (150, 300)
        let mut g1_valid = vec![
            0, 1, // contours = 1
            0, 50, 0xFF, 0xF6, 0, 250, 1, 44, // xMin=50, yMin=-10, xMax=250, yMax=300
            0, 2, // endPtsOfContours[0] = 2
            0, 0, // instructionLength = 0
            0x01, 0x11, 0x01, // flags: p0 on, p1 x=short+pos y=same, p2 on
            0x32, 0xC8, // dx: 50 (i16 -> wait, flag bit 1 = 0 means i16)
        ];
        // Easier: use X_SHORT=2, X_SAME_OR_POSITIVE=16, Y_SHORT=4, Y_SAME_OR_POSITIVE=32
        let _ = (g1, &mut g1_valid);
        let g1_clean = vec![
            0, 1, 0, 50, 0xFF, 0xF6, 0, 250, 1, 44, // header
            0, 2, // endPts = [2]
            0, 0, // instrLen = 0
            0x01, 0x01, 0x01, // flags: all i16 dx/dy
            0, 50, 0, 200, 0xFF, 0x9C, // dx: +50, +200, -100 -> 50, 250, 150
            0xFF, 0xF6, 0, 0, 1, 54, // dy: -10, +0, +310 -> -10, -10, 300
        ];
        // g2: degenerate simple (xMin == xMax)
        let g2 = vec![
            0, 1, 0, 100, 0, 0, 0, 100, 0, 50, 0, 0, 0, 0, 0x01, 0, 100, 0, 0,
        ];
        // g3: composite (contours = -1)
        let g3 = vec![0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0];
        // g4: truncated simple header (contours = 2, only 10 bytes)
        let g4 = vec![0, 2, 0, 0, 0, 0, 0, 10, 0, 10];
        // g5: simple glyph whose glyf header (9, 250, 750, 750) differs from decoded points (250..750, 250..750)
        let g5 = vec![
            0, 1, 0, 9, 0, 250, 2, 238, 2,
            238, // header: xMin=9, yMin=250, xMax=750, yMax=750
            0, 2, // endPts = [2]
            0, 0, // instrLen = 0
            0x01, 0x01, 0x01, // flags: all i16 dx/dy
            0, 250, 1, 244, 0, 0, // dx: 250, +500 (750), +0 (750)
            0, 250, 1, 244, 0xFE, 0x0C, // dy: 250, +500 (750), -500 (250)
        ];

        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        for g in [&[][..], &g1_clean[..], &g2[..], &g3[..], &g4[..], &g5[..]] {
            loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
            glyf.extend_from_slice(g);
        }
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

        let bytes = sfnt(&[
            (b"head", &head),
            (b"maxp", &maxp),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"loca", &loca),
            (b"glyf", &glyf),
        ]);
        let font = Font::new(&bytes, 0).unwrap();
        let inst = font.default_instance();
        let mut scratch = GlyphScratch::default();

        assert_eq!(
            inst.varied_glyf_control_box(GlyphId(0), &mut scratch),
            Some(sofel_geom::Rect::default())
        );
        assert_eq!(
            inst.varied_glyf_control_box(GlyphId(1), &mut scratch),
            Some(sofel_geom::Rect {
                x_min: 20.0,
                y_min: -10.0,
                x_max: 220.0,
                y_max: 300.0,
            })
        );
        assert_eq!(
            inst.varied_glyf_control_box(GlyphId(2), &mut scratch),
            Some(sofel_geom::Rect::default())
        );
        // Composite and truncated simple fall back to None (outlines.load).
        assert_eq!(inst.varied_glyf_control_box(GlyphId(3), &mut scratch), None);
        assert_eq!(inst.varied_glyf_control_box(GlyphId(4), &mut scratch), None);
        // Header/point mismatch uses decoded points shifted by (lsb - header.xMin) = (250 - 9) = +241.
        assert_eq!(
            inst.varied_glyf_control_box(GlyphId(5), &mut scratch),
            Some(sofel_geom::Rect {
                x_min: 491.0,
                y_min: 250.0,
                x_max: 991.0,
                y_max: 750.0,
            })
        );
        assert_eq!(inst.varied_glyf_control_box(GlyphId(6), &mut scratch), None);

        // No point/component Vec allocations occurred on GlyphScratch.
        assert_eq!(scratch.outline.capacity(), 0);
        assert_eq!(scratch.components.capacity(), 0);
        assert_eq!(scratch.positions.capacity(), 0);
        assert!(scratch.child_cache.is_none());
    }

    #[test]
    #[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
    fn adr0450_i4_hb_child_cache_warm_zero_alloc_and_budget() {
        assert_eq!(core::mem::size_of::<HbChildSlot>(), 24);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(core::mem::size_of::<HbChildCache>(), 144);
        assert!(core::mem::size_of::<HbChildCache>() <= 144);
        assert_eq!(HB_CHILD_BUCKETS, 512);
        assert_eq!(HB_CHILD_WAYS, 2);
        assert_eq!(HB_CHILD_PT_ARENA_CAP, 16_384);

        let mut cache = HbChildCache::new();
        cache.prepare_context(1, &[0x2000]);
        let slots_ptr = cache.slots.as_ptr();
        let pts_ptr = cache.points.as_ptr();

        // Populate 3 distinct glyphs into the same bucket (2-way eviction) and wrap the 16,384 arena.
        let pts_a = [[1.0f32, 2.0f32]; 6000];
        let pts_b = [[3.0f32, 4.0f32]; 6000];
        let pts_c = [[5.0f32, 6.0f32]; 6002];
        cache.insert(1, &pts_a, None, 16);
        // Find two other glyph ids that map to the same bucket as glyph 1.
        let b1 = HbChildCache::bucket(1);
        let mut same_bucket = Vec::new();
        for g in 2..10_000u32 {
            if HbChildCache::bucket(g) == b1 {
                same_bucket.push(g);
                if same_bucket.len() == 2 {
                    break;
                }
            }
        }
        assert_eq!(same_bucket.len(), 2);
        let g_b = *same_bucket.first().unwrap();
        let g_c = *same_bucket.get(1).unwrap();
        cache.insert(g_b, &pts_b, Some(42.0), 32);
        // Both glyph 1 and g_b fit in 2 ways.
        assert!(cache.lookup(1, false).is_some());
        assert!(cache.lookup(1, true).is_none());
        assert_eq!(cache.lookup(g_b, true).unwrap().pp1_x, Some(42.0));

        // 3rd entry evicts oldest (glyph 1) and wraps arena (6000 + 6000 + 6002 > 16384).
        cache.insert(g_c, &pts_c, Some(7.5), 48);
        assert!(cache.lookup(1, false).is_none());
        assert!(cache.lookup(g_b, true).is_none());
        let hit_c = cache.lookup(g_c, true).unwrap();
        assert_eq!(hit_c.pp1_x, Some(7.5));
        assert_eq!(hit_c.budget_cost, 48);

        // Context switch (location or font) invalidates in O(1) without reallocating backing buffers.
        cache.prepare_context(1, &[0x4000]);
        assert!(cache.lookup(g_c, false).is_none());
        assert_eq!(cache.slots.as_ptr(), slots_ptr);
        assert_eq!(cache.points.as_ptr(), pts_ptr);
    }
}
