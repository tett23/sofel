//! HarfBuzz's gvar phantom-point path for glyf metrics (ADR 0027).

use alloc::vec::Vec;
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
    let mut budget = 1 << 24;
    scratch.outline.clear();
    scratch.components.clear();
    scratch.positions.clear();
    let [shift, _] = outline_at(instance, glyph, scratch, &mut budget)?[0];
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
    scratch: &mut GlyphScratch,
    budget: &mut i64,
) -> Option<[[f32; 2]; 4]> {
    if scratch.stack.len() > MAX_DEPTH || scratch.stack.contains(&glyph.0) || *budget < 16 {
        return None;
    }
    *budget = budget.saturating_sub(16);
    scratch.stack.push(glyph.0);
    let result = pushed_outline_at(instance, glyph, scratch, budget);
    scratch.stack.pop();
    result
}

fn pushed_outline_at(
    instance: Instance<'_, '_, '_, '_>,
    glyph: GlyphId,
    scratch: &mut GlyphScratch,
    budget: &mut i64,
) -> Option<[[f32; 2]; 4]> {
    let font = instance.font();
    let glyf = font.hb_glyf?;
    if glyph.0 >= glyf.num_glyphs() {
        return None;
    }
    let data = glyf.glyph(glyph);
    let design = design_phantoms(font, glyph, &data);
    let start = scratch.outline.len();
    let first = scratch.components.len();
    if data.contours > 0 {
        let parsed = glyf::Glyph::new(data.bytes).ok()?;
        let header = parsed.simple_header().ok()?;
        let count = header.num_points();
        scratch.simple.read(&header)?;
        let end = start.checked_add(count)?;
        scratch.outline.extend(
            scratch
                .simple
                .points()
                .map(|(x, y)| [i32_to_f32(x), i32_to_f32(y)]),
        );
        if scratch.outline.len() != end {
            return None;
        }
        scratch.outline.extend(design);
        instance
            .hb_gvar_points(
                glyph.0,
                scratch.outline.get_mut(start..)?,
                || header.end_points().map(usize::from),
                &mut scratch.gvar,
                &mut scratch.cache.gvar,
                false,
                budget,
            )
            .ok()?;
        let phantoms = scratch.outline.get(end..)?.try_into().ok()?;
        scratch.outline.truncate(end);
        return Some(phantoms);
    }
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
    scratch.outline.extend(design);
    // Each component is a contour of its own.
    instance
        .hb_gvar_points(
            glyph.0,
            scratch.outline.get_mut(start..)?,
            || 0..count,
            &mut scratch.gvar,
            &mut scratch.cache.gvar,
            false,
            budget,
        )
        .ok()?;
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
        let child_phantoms = outline_at(instance, component.glyph, scratch, budget)?;
        if component.flags & USE_MY_METRICS != 0 {
            phantoms = child_phantoms;
        }
        let xx = f32::from(component.xx) / 16384.0;
        let yx = f32::from(component.yx) / 16384.0;
        let xy = f32::from(component.xy) / 16384.0;
        let yy = f32::from(component.yy) / 16384.0;
        let scaled_offset = component.flags
            & (glyf::SCALED_COMPONENT_OFFSET | glyf::UNSCALED_COMPONENT_OFFSET)
            == glyf::SCALED_COMPONENT_OFFSET;
        let (parents, child) = scratch
            .outline
            .get_mut(start..)?
            .split_at_mut_checked(child_at.checked_sub(start)?)?;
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
