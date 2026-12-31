//! `COLR` version 1: HarfBuzz's `COLR::paint_glyph` and the `paint_glyph`
//! of each paint format (`src/OT/Color/COLR/COLR.hh`), the transforms of
//! `src/hb-paint.hh`, the cycle detection of `src/hb-decycler.hh` and the
//! boundedness check of `src/hb-paint-bounded.hh`.
//!
//! Variable paint fields use HarfBuzz variation-store arithmetic.

use alloc::vec::Vec;

use sofel_outline::font::geom::{
    Brush, ColorLine, ColorStop, CompositeMode, Extend, Image, Painter, PointF, Rect, Transform,
};
use sofel_outline::font::read::colr::{self, Colr, Paint};
use sofel_outline::font::read::delta_set_index_map::DeltaSetIndexMap;
use sofel_outline::font::read::{F2Dot14, Fixed};
use sofel_outline::font::var::{HbF32, Instance, StoreKind};

use crate::paint::{Sink, direct};
use crate::palette::Colors;

/// `HB_MAX_NESTING_LEVEL`.
pub const MAX_NESTING_LEVEL: i32 = 64;
/// `HB_MAX_GRAPH_EDGE_COUNT`.
pub const MAX_GRAPH_EDGE_COUNT: i32 = 16384;
/// `HB_BUDGET_GLYPH`: the work allowed per glyph.
pub const BUDGET_GLYPH: i64 = 1 << 24;
/// `HB_BUDGET_16`: the cost of one color stop.
const BUDGET_STOP: i64 = 16;

/// HarfBuzz's `HB_PI`.
const PI: f32 = core::f32::consts::PI;

/// `(float) v`.
fn i32_f32(v: i32) -> f32 {
    // Rounds to nearest, as C's conversion does.
    #[allow(clippy::cast_precision_loss)]
    let f = v as f32;
    f
}

/// `F2DOT14::to_float`.
fn f2(v: F2Dot14, delta: f32) -> f32 {
    (f32::from(v.0) + delta) / 16384.0
}

/// `F16DOT16::to_float`.
fn fixed(v: Fixed, delta: f32) -> f32 {
    (i32_f32(v.0) + delta) / 65536.0
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TapeStop {
    offset: F2Dot14,
    alpha: F2Dot14,
    palette_index: u16,
    var_index_base: Option<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    Enter {
        skip_to: u32,
    },
    /// A transform without variations, computed when the tape was made.
    Push(Transform),
    PushTransform(colr::Affine),
    PushTranslate {
        dx: i16,
        dy: i16,
        var_index_base: Option<u32>,
    },
    PushScale {
        sx: F2Dot14,
        sy: F2Dot14,
        center: Option<(i16, i16)>,
        uniform: bool,
        var_index_base: Option<u32>,
    },
    PushRotate {
        angle: F2Dot14,
        center: Option<(i16, i16)>,
        var_index_base: Option<u32>,
    },
    PushSkew {
        ax: F2Dot14,
        ay: F2Dot14,
        center: Option<(i16, i16)>,
        var_index_base: Option<u32>,
    },
    PopTransform,
    PushClipGlyph(u32),
    PushClipRect(colr::ClipBox),
    PopClip,
    FillSolid {
        palette_index: u16,
        alpha: F2Dot14,
        var_index_base: Option<u32>,
    },
    FillGlyphSolid {
        glyph: u32,
        palette_index: u16,
        alpha: F2Dot14,
        var_index_base: Option<u32>,
    },
    FillLinear {
        stops_start: u32,
        stops_len: u32,
        extend: Extend,
        points: [i16; 6],
        var_index_base: Option<u32>,
    },
    FillRadial {
        stops_start: u32,
        stops_len: u32,
        extend: Extend,
        c0: (i16, i16),
        r0: u16,
        c1: (i16, i16),
        r1: u16,
        var_index_base: Option<u32>,
    },
    FillSweep {
        stops_start: u32,
        stops_len: u32,
        extend: Extend,
        center: (i16, i16),
        start_angle: F2Dot14,
        end_angle: F2Dot14,
        var_index_base: Option<u32>,
    },
    PushGroup(CompositeMode),
    PopGroup(CompositeMode),
    BeginColrGlyph {
        glyph: u32,
        skip_to: u32,
    },
    EndColrGlyph,
}

pub(crate) const V1_TAPE_WAYS: usize = 4;
pub(crate) const V1_TAPE_SETS: usize = 128;
pub(crate) const V1_TAPE_SLOTS: usize = V1_TAPE_WAYS * V1_TAPE_SETS;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct TapeSlot {
    colr_ptr: usize,
    colr_len: usize,
    glyph: u32,
    ops_start: u32,
    ops_len: u32,
    stops_start: u32,
    stops_len: u32,
    clip_box: Option<colr::ClipBox>,
    bounded: bool,
    valid: bool,
}

#[derive(Clone, Default, Debug)]
pub(crate) struct V1TapeCache {
    slots: Vec<TapeSlot>,
    next_slot: usize,
    ops: Vec<Op>,
    tape_stops: Vec<TapeStop>,
}

impl V1TapeCache {
    pub(crate) fn clear(&mut self) {
        for slot in &mut self.slots {
            slot.valid = false;
        }
        self.next_slot = 0;
        self.ops.clear();
        self.tape_stops.clear();
    }

    #[inline(always)]
    fn set_base(colr_ptr: usize, glyph: u32) -> usize {
        let h = (colr_ptr >> 4).wrapping_add((glyph as usize).wrapping_mul(0x9e37_79b9));
        (h & (V1_TAPE_SETS - 1)).saturating_mul(V1_TAPE_WAYS)
    }

    #[inline]
    fn find(&self, colr_ptr: usize, colr_len: usize, glyph: u32) -> Option<TapeSlot> {
        if self.slots.len() < V1_TAPE_SLOTS {
            return None;
        }
        let base = Self::set_base(colr_ptr, glyph);
        self.slots
            .get(base..base.saturating_add(V1_TAPE_WAYS))?
            .iter()
            .find(|s| {
                s.valid && s.colr_ptr == colr_ptr && s.colr_len == colr_len && s.glyph == glyph
            })
            .copied()
    }

    fn insert(&mut self, slot: TapeSlot) {
        if self.slots.len() < V1_TAPE_SLOTS {
            self.slots.resize(V1_TAPE_SLOTS, TapeSlot::default());
        }
        let base = Self::set_base(slot.colr_ptr, slot.glyph);
        if let Some(way) = self
            .slots
            .get(base..base.saturating_add(V1_TAPE_WAYS))
            .and_then(|set| set.iter().position(|s| !s.valid))
        {
            if let Some(dst) = self.slots.get_mut(base.saturating_add(way)) {
                *dst = slot;
            }
            return;
        }
        let way = self.next_slot % V1_TAPE_WAYS;
        self.next_slot = self.next_slot.wrapping_add(1);
        if let Some(dst) = self.slots.get_mut(base.saturating_add(way)) {
            *dst = slot;
        }
    }
}

/// The work memory of the walk: the decyclers, color stops, and compiled tape cache.
#[derive(Clone, Default, Debug)]
pub(crate) struct V1Stacks {
    glyphs: Vec<u32>,
    layers: Vec<u32>,
    stops: Vec<ColorStop>,
    bounded_groups: Vec<bool>,
    tape: V1TapeCache,
}

impl V1Stacks {
    pub(crate) fn clear(&mut self) {
        self.tape.clear();
    }

    pub(crate) fn has_tape(&self, colr_ptr: usize, colr_len: usize, glyph: u32) -> bool {
        self.tape.find(colr_ptr, colr_len, glyph).is_some()
    }
}

/// `hb_decycler_t` over a stack of the values being visited: a new
/// node's value is a cycle when it equals the value of the node at half
/// its depth (the tortoise).
fn visit(stack: &mut [u32], value: u32) -> bool {
    let k = stack.len().saturating_sub(1);
    if let Some(last) = stack.last_mut() {
        *last = value;
    }
    if k == 0 {
        return true;
    }
    stack.get(k / 2).is_none_or(|&t| t != value)
}

/// The transform an operation pushes, with the deltas `eval` gives.
#[inline(always)]
fn transform_of(op: &Op, eval: impl Fn(Option<u32>, u16) -> f32) -> Option<Transform> {
    Some(positive_zero(match *op {
        Op::Push(t) => t,
        Op::PushTransform(a) => Transform {
            xx: fixed(a.xx, eval(a.var_index_base, 0)),
            yx: fixed(a.yx, eval(a.var_index_base, 1)),
            xy: fixed(a.xy, eval(a.var_index_base, 2)),
            yy: fixed(a.yy, eval(a.var_index_base, 3)),
            dx: fixed(a.dx, eval(a.var_index_base, 4)),
            dy: fixed(a.dy, eval(a.var_index_base, 5)),
        },
        Op::PushTranslate {
            dx,
            dy,
            var_index_base,
        } => Transform::translate(
            f32::from(dx) + eval(var_index_base, 0),
            f32::from(dy) + eval(var_index_base, 1),
        ),
        Op::PushScale {
            sx,
            sy,
            center,
            uniform,
            var_index_base,
        } => {
            let y_index = u16::from(!uniform);
            let sx = f2(sx, eval(var_index_base, 0));
            let sy = f2(sy, eval(var_index_base, y_index));
            match center {
                None => Transform::scale(sx, sy),
                Some((cx, cy)) => Transform::scale_around(
                    sx,
                    sy,
                    f32::from(cx) + eval(var_index_base, y_index.saturating_add(1)),
                    f32::from(cy) + eval(var_index_base, y_index.saturating_add(2)),
                ),
            }
        }
        Op::PushRotate {
            angle,
            center,
            var_index_base,
        } => {
            let a = f2(angle, eval(var_index_base, 0)) * PI;
            match center {
                None => Transform::rotate(a),
                Some((cx, cy)) => Transform::rotate_around(
                    a,
                    f32::from(cx) + eval(var_index_base, 1),
                    f32::from(cy) + eval(var_index_base, 2),
                ),
            }
        }
        Op::PushSkew {
            ax,
            ay,
            center,
            var_index_base,
        } => {
            let sx = -f2(ax, eval(var_index_base, 0)) * PI;
            let sy = f2(ay, eval(var_index_base, 1)) * PI;
            match center {
                None => Transform::skew(sx, sy),
                Some((cx, cy)) => Transform::skew_around(
                    sx,
                    sy,
                    f32::from(cx) + eval(var_index_base, 2),
                    f32::from(cy) + eval(var_index_base, 3),
                ),
            }
        }
        _ => return None,
    }))
}

/// `hb_paint_funcs_t::push_transform`: -0 translations become 0.
#[inline(always)]
fn push(sink: &mut impl Painter, t: Transform) {
    sink.push_transform(positive_zero(t));
}

#[inline(always)]
fn positive_zero(mut t: Transform) -> Transform {
    if t.dx == 0.0 {
        t.dx = 0.0;
    }
    if t.dy == 0.0 {
        t.dy = 0.0;
    }
    t
}

pub(crate) struct DeltaEval<'f, 'd, 'l, 's> {
    instance: Instance<'f, 'd, 'l, 's>,
    map: Option<DeltaSetIndexMap<'d>>,
    active: bool,
}

impl<'f, 'd, 'l, 's> DeltaEval<'f, 'd, 'l, 's> {
    #[inline(always)]
    fn eval(&self, base: Option<u32>, offset: u16) -> f32 {
        if !self.active {
            return 0.0;
        }
        let Some(index) = base.and_then(|v| v.checked_add(u32::from(offset))) else {
            return 0.0;
        };
        if index == u32::MAX {
            return 0.0;
        }
        let index = self.map.map_or(index, |map| map.map(index));
        let [a, b, c, d] = index.to_be_bytes();
        self.instance
            .item_delta::<HbF32>(
                StoreKind::Colr,
                u16::from_be_bytes([a, b]),
                u16::from_be_bytes([c, d]),
            )
            .unwrap_or(0.0)
    }
}

#[inline]
pub(crate) fn deltas<'f, 'd, 'l, 's>(
    instance: Instance<'f, 'd, 'l, 's>,
    colr: &Colr<'d>,
) -> DeltaEval<'f, 'd, 'l, 's> {
    let active = instance.location().hb_nonzero();
    let map = if active {
        colr.var_index_map().ok().flatten()
    } else {
        None
    };
    DeltaEval {
        instance,
        map,
        active,
    }
}

#[inline]
pub(crate) fn clip_edges(b: &colr::ClipBox, delta: &DeltaEval<'_, '_, '_, '_>) -> [i32; 4] {
    use sofel_outline::font::geom::float::{ceilf, floorf};
    if !delta.active || b.var_index_base.is_none() {
        return [b.x_min, b.y_min, b.x_max, b.y_max].map(i32::from);
    }
    #[allow(clippy::cast_possible_truncation)]
    let edge = |v: i16, adjustment: f32| i32::from(v).saturating_add(adjustment as i32);
    [
        edge(b.x_min, floorf(delta.eval(b.var_index_base, 0))),
        edge(b.y_min, floorf(delta.eval(b.var_index_base, 1))),
        edge(b.x_max, ceilf(delta.eval(b.var_index_base, 2))),
        edge(b.y_max, ceilf(delta.eval(b.var_index_base, 3))),
    ]
}

#[inline]
fn clip_rect(b: &colr::ClipBox, delta: &DeltaEval<'_, '_, '_, '_>) -> Rect {
    let [x_min, y_min, x_max, y_max] = clip_edges(b, delta).map(i32_f32);
    Rect {
        x_min,
        y_min,
        x_max,
        y_max,
    }
}

const TAPE_ARENA_OPS_LIMIT: usize = 65536;
const TAPE_ARENA_STOPS_LIMIT: usize = 32768;
const COMPILE_SAFETY_OPS_LIMIT: usize = 65536;

struct Compiler<'c, 'a> {
    colr: &'c Colr<'a>,
    depth_left: i32,
    min_edges: i32,
    colr_glyph_depth: u32,
    glyphs: &'c mut Vec<u32>,
    layers: &'c mut Vec<u32>,
    ops: &'c mut Vec<Op>,
    ops_base: usize,
    tape_stops: &'c mut Vec<TapeStop>,
    stops_base: usize,
}

impl<'c, 'a> Compiler<'c, 'a> {
    fn push_line(&mut self, line: Option<colr::ColorLine<'a>>) -> (u32, u32, Extend) {
        let start = self.tape_stops.len().saturating_sub(self.stops_base);
        let Some(line) = line else {
            return (0, 0, Extend::Pad);
        };
        let n = line.len();
        self.tape_stops
            .extend((0..n).filter_map(|i| line.stop(i)).map(|s| TapeStop {
                offset: s.offset,
                alpha: s.alpha,
                palette_index: s.palette_index,
                var_index_base: s.var_index_base,
            }));
        let len = self
            .tape_stops
            .len()
            .saturating_sub(self.stops_base)
            .saturating_sub(start);
        let extend = match line.extend {
            1 => Extend::Repeat,
            2 => Extend::Reflect,
            _ => Extend::Pad,
        };
        (
            u32::try_from(start).unwrap_or(u32::MAX),
            u32::try_from(len).unwrap_or(u32::MAX),
            extend,
        )
    }

    /// Adds a transform, computed now when it does not vary.
    fn push_transform(&mut self, op: Op) {
        let varies = match op {
            Op::PushTransform(a) => a.var_index_base.is_some(),
            Op::PushTranslate { var_index_base, .. }
            | Op::PushScale { var_index_base, .. }
            | Op::PushRotate { var_index_base, .. }
            | Op::PushSkew { var_index_base, .. } => var_index_base.is_some(),
            _ => true,
        };
        let fixed = if varies {
            None
        } else {
            transform_of(&op, |_, _| 0.0)
        };
        self.ops.push(fixed.map_or(op, Op::Push));
    }

    fn compile_recurse(&mut self, offset: Option<usize>) -> Result<(), ()> {
        if self.depth_left <= 0 || self.min_edges >= MAX_GRAPH_EDGE_COUNT {
            return Ok(());
        }
        if self.colr_glyph_depth > 0
            && self.ops.len().saturating_sub(self.ops_base) > COMPILE_SAFETY_OPS_LIMIT
        {
            return Err(());
        }
        let enter_idx = self.ops.len().saturating_sub(self.ops_base);
        self.ops.push(Op::Enter { skip_to: 0 });
        self.depth_left = self.depth_left.saturating_sub(1);
        if self.colr_glyph_depth == 0 {
            self.min_edges = self.min_edges.saturating_add(1);
        }
        if let Some(o) = offset {
            self.compile_node(o)?;
        }
        self.depth_left = self.depth_left.saturating_add(1);
        let skip_to =
            u32::try_from(self.ops.len().saturating_sub(self.ops_base)).map_err(|_| ())?;
        if let Some(Op::Enter { skip_to: target }) =
            self.ops.get_mut(self.ops_base.saturating_add(enter_idx))
        {
            *target = skip_to;
        }
        Ok(())
    }

    fn compile_node(&mut self, offset: usize) -> Result<(), ()> {
        let Some(paint) = self.colr.paint(offset) else {
            return Ok(());
        };
        match paint {
            Paint::ColrLayers {
                num_layers,
                first_layer,
            } => {
                self.layers.push(0);
                let end = first_layer.saturating_add(u32::from(num_layers));
                for i in first_layer..end {
                    if !visit(self.layers, i) {
                        break;
                    }
                    let p = usize::try_from(i)
                        .ok()
                        .and_then(|idx| self.colr.layer_paint(idx));
                    self.compile_recurse(p)?;
                }
                self.layers.pop();
            }
            Paint::Solid {
                palette_index,
                alpha,
                var_index_base,
            } => {
                self.ops.push(Op::FillSolid {
                    palette_index,
                    alpha,
                    var_index_base,
                });
            }
            Paint::LinearGradient {
                color_line,
                points,
                var_index_base,
            } => {
                let (stops_start, stops_len, extend) = self.push_line(color_line);
                self.ops.push(Op::FillLinear {
                    stops_start,
                    stops_len,
                    extend,
                    points,
                    var_index_base,
                });
            }
            Paint::RadialGradient {
                color_line,
                c0,
                r0,
                c1,
                r1,
                var_index_base,
            } => {
                let (stops_start, stops_len, extend) = self.push_line(color_line);
                self.ops.push(Op::FillRadial {
                    stops_start,
                    stops_len,
                    extend,
                    c0,
                    r0,
                    c1,
                    r1,
                    var_index_base,
                });
            }
            Paint::SweepGradient {
                color_line,
                center,
                start_angle,
                end_angle,
                var_index_base,
            } => {
                let (stops_start, stops_len, extend) = self.push_line(color_line);
                self.ops.push(Op::FillSweep {
                    stops_start,
                    stops_len,
                    extend,
                    center,
                    start_angle,
                    end_angle,
                    var_index_base,
                });
            }
            Paint::Glyph { paint, glyph } => {
                let solid = paint.and_then(|o| match self.colr.paint(o) {
                    Some(Paint::Solid {
                        palette_index,
                        alpha,
                        var_index_base,
                    }) => Some((palette_index, alpha, var_index_base)),
                    _ => None,
                });
                if self.depth_left > 0
                    && self.min_edges < MAX_GRAPH_EDGE_COUNT
                    && let Some((palette_index, alpha, var_index_base)) = solid
                {
                    if self.colr_glyph_depth == 0 {
                        self.min_edges = self.min_edges.saturating_add(1);
                    }
                    self.ops.push(Op::FillGlyphSolid {
                        glyph,
                        palette_index,
                        alpha,
                        var_index_base,
                    });
                    return Ok(());
                }
                self.ops.push(Op::PushClipGlyph(glyph));
                self.compile_recurse(paint)?;
                self.ops.push(Op::PopClip);
            }
            Paint::ColrGlyph { glyph } => {
                let glyph = u32::from(glyph);
                self.glyphs.push(0);
                if visit(self.glyphs, glyph) {
                    let begin_idx = self.ops.len().saturating_sub(self.ops_base);
                    self.ops.push(Op::BeginColrGlyph { glyph, skip_to: 0 });
                    self.colr_glyph_depth = self.colr_glyph_depth.saturating_add(1);
                    let paint = self.colr.base_glyph_paint(glyph);
                    let clip = self.colr.clip_box(glyph);
                    if let Some(b) = clip {
                        self.ops.push(Op::PushClipRect(b));
                    }
                    if paint.is_some() {
                        self.compile_recurse(paint)?;
                    }
                    if clip.is_some() {
                        self.ops.push(Op::PopClip);
                    }
                    self.ops.push(Op::EndColrGlyph);
                    self.colr_glyph_depth = self.colr_glyph_depth.saturating_sub(1);
                    let skip_to = u32::try_from(self.ops.len().saturating_sub(self.ops_base))
                        .map_err(|_| ())?;
                    if let Some(Op::BeginColrGlyph {
                        skip_to: target, ..
                    }) = self.ops.get_mut(self.ops_base.saturating_add(begin_idx))
                    {
                        *target = skip_to;
                    }
                }
                self.glyphs.pop();
            }
            Paint::Transform { paint, transform } => {
                let a = transform.unwrap_or(colr::Affine {
                    xx: Fixed(0),
                    yx: Fixed(0),
                    xy: Fixed(0),
                    yy: Fixed(0),
                    dx: Fixed(0),
                    dy: Fixed(0),
                    var_index_base: None,
                });
                self.push_transform(Op::PushTransform(a));
                self.compile_recurse(paint)?;
                self.ops.push(Op::PopTransform);
            }
            Paint::Translate {
                paint,
                delta,
                var_index_base,
            } => {
                self.push_transform(Op::PushTranslate {
                    dx: delta.0,
                    dy: delta.1,
                    var_index_base,
                });
                self.compile_recurse(paint)?;
                self.ops.push(Op::PopTransform);
            }
            Paint::Scale {
                paint,
                scale,
                center,
                var_index_base,
            } => {
                let uniform = matches!(self.colr.paint_format(offset), Some(20..=23));
                self.push_transform(Op::PushScale {
                    sx: scale.0,
                    sy: scale.1,
                    center,
                    uniform,
                    var_index_base,
                });
                self.compile_recurse(paint)?;
                self.ops.push(Op::PopTransform);
            }
            Paint::Rotate {
                paint,
                angle,
                center,
                var_index_base,
            } => {
                self.push_transform(Op::PushRotate {
                    angle,
                    center,
                    var_index_base,
                });
                self.compile_recurse(paint)?;
                self.ops.push(Op::PopTransform);
            }
            Paint::Skew {
                paint,
                angles,
                center,
                var_index_base,
            } => {
                self.push_transform(Op::PushSkew {
                    ax: angles.0,
                    ay: angles.1,
                    center,
                    var_index_base,
                });
                self.compile_recurse(paint)?;
                self.ops.push(Op::PopTransform);
            }
            Paint::Composite {
                source,
                mode,
                backdrop,
            } => {
                let mode = CompositeMode::from_u8(mode).unwrap_or(CompositeMode::Clear);
                self.ops.push(Op::PushGroup(CompositeMode::SrcOver));
                self.compile_recurse(backdrop)?;
                self.ops.push(Op::PushGroup(mode));
                self.compile_recurse(source)?;
                self.ops.push(Op::PopGroup(mode));
                self.ops.push(Op::PopGroup(CompositeMode::SrcOver));
            }
        }
        Ok(())
    }
}

fn tape_is_bounded(ops: &[Op], groups: &mut Vec<bool>) -> bool {
    let mut bounded = true;
    let mut clips = 0u32;
    let mut edge_count = MAX_GRAPH_EDGE_COUNT;
    groups.clear();
    let mut pc = 0usize;
    while let Some(&op) = ops.get(pc) {
        match op {
            Op::Enter { skip_to } => {
                if edge_count <= 0 {
                    pc = skip_to as usize;
                    continue;
                }
                edge_count = edge_count.saturating_sub(1);
            }
            Op::PushClipGlyph(_) | Op::PushClipRect(_) => {
                clips = clips.saturating_add(1);
            }
            Op::PopClip => {
                clips = clips.saturating_sub(1);
            }
            Op::FillSolid { .. }
            | Op::FillLinear { .. }
            | Op::FillRadial { .. }
            | Op::FillSweep { .. } => {
                if clips == 0 {
                    bounded = false;
                }
            }
            Op::FillGlyphSolid { .. } => {
                if edge_count > 0 {
                    edge_count = edge_count.saturating_sub(1);
                }
            }
            Op::PushGroup(_) => {
                groups.push(bounded);
                bounded = true;
            }
            Op::PopGroup(mode) => {
                let src = bounded;
                bounded = groups.pop().unwrap_or(true);
                use CompositeMode::*;
                match mode {
                    Clear => bounded = true,
                    Src | SrcOut => bounded = src,
                    Dest | DestOut => {}
                    SrcIn | DestIn => bounded = bounded && src,
                    _ => bounded = bounded || src,
                }
            }
            Op::Push(_)
            | Op::PushTransform(_)
            | Op::PushTranslate { .. }
            | Op::PushScale { .. }
            | Op::PushRotate { .. }
            | Op::PushSkew { .. }
            | Op::PopTransform
            | Op::BeginColrGlyph { .. }
            | Op::EndColrGlyph => {}
        }
        pc = pc.saturating_add(1);
    }
    bounded
}

#[allow(clippy::too_many_arguments)]
fn execute_tape<'a, const HAVE_COLORS: bool, const HAS_DELTAS: bool, S: Sink<'a>>(
    ops: &[Op],
    tape_stops: &[TapeStop],
    colors: &Colors<'a>,
    delta: &DeltaEval<'_, '_, '_, '_>,
    spend: bool,
    stops_buf: &mut Vec<ColorStop>,
    sink: &mut S,
) {
    let mut edge_count = MAX_GRAPH_EDGE_COUNT;
    let mut budget = BUDGET_GLYPH;
    let mut pc = 0usize;
    let eval = |base: Option<u32>, offset: u16| {
        if HAS_DELTAS {
            delta.eval(base, offset)
        } else {
            0.0
        }
    };
    let solid_color = |palette_index: u16, alpha: F2Dot14, var_index_base: Option<u32>| {
        if HAVE_COLORS {
            if !HAS_DELTAS && alpha.0 == 0x4000 {
                colors.solid_opaque(palette_index)
            } else {
                colors.solid(palette_index, f2(alpha, eval(var_index_base, 0)))
            }
        } else {
            Default::default()
        }
    };
    let point = |base: Option<u32>, index: u16, x: i16, y: i16| {
        PointF::new(
            f32::from(x) + eval(base, index),
            f32::from(y) + eval(base, index.saturating_add(1)),
        )
    };
    let fill_stops =
        |stops_start: u32, stops_len: u32, stops_buf: &mut Vec<ColorStop>, budget: &mut i64| {
            stops_buf.clear();
            let start = stops_start as usize;
            let end = start.saturating_add(stops_len as usize);
            if let Some(slice) = tape_stops.get(start..end) {
                stops_buf.extend(slice.iter().map(|s| ColorStop {
                    offset: f2(s.offset, eval(s.var_index_base, 0)),
                    color: if !HAS_DELTAS && s.alpha.0 == 0x4000 {
                        colors.solid_opaque(s.palette_index)
                    } else {
                        colors.solid(s.palette_index, f2(s.alpha, eval(s.var_index_base, 1)))
                    },
                }));
            }
            if spend {
                let cost = BUDGET_STOP.saturating_mul(i64::from(stops_len));
                *budget = budget.saturating_sub(cost);
            }
        };
    while let Some(op) = ops.get(pc) {
        match *op {
            Op::Enter { skip_to } => {
                if edge_count <= 0 || budget < 0 {
                    pc = skip_to as usize;
                    continue;
                }
                edge_count = edge_count.saturating_sub(1);
            }
            Op::Push(t) => sink.push_transform(t),
            Op::PushTransform(_)
            | Op::PushTranslate { .. }
            | Op::PushScale { .. }
            | Op::PushRotate { .. }
            | Op::PushSkew { .. } => {
                if let Some(t) = transform_of(op, eval) {
                    sink.push_transform(t);
                }
            }
            Op::PopTransform => sink.pop_transform(),
            Op::PushClipGlyph(glyph) => sink.push_clip_glyph(glyph),
            Op::PushClipRect(b) => {
                let rect = if HAS_DELTAS {
                    clip_rect(&b, delta)
                } else {
                    Rect {
                        x_min: i32_f32(i32::from(b.x_min)),
                        y_min: i32_f32(i32::from(b.y_min)),
                        x_max: i32_f32(i32::from(b.x_max)),
                        y_max: i32_f32(i32::from(b.y_max)),
                    }
                };
                sink.push_clip_rectangle(rect);
            }
            Op::PopClip => sink.pop_clip(),
            Op::FillSolid {
                palette_index,
                alpha,
                var_index_base,
            } => {
                let s = solid_color(palette_index, alpha, var_index_base);
                sink.fill(&Brush::Solid(s));
            }
            Op::FillGlyphSolid {
                glyph,
                palette_index,
                alpha,
                var_index_base,
            } => {
                if edge_count > 0 {
                    edge_count = edge_count.saturating_sub(1);
                    let s = solid_color(palette_index, alpha, var_index_base);
                    sink.fill_glyph(glyph, &s);
                } else {
                    sink.push_clip_glyph(glyph);
                    sink.pop_clip();
                }
            }
            Op::FillLinear {
                stops_start,
                stops_len,
                extend,
                points: [x0, y0, x1, y1, x2, y2],
                var_index_base,
            } => {
                let stops: &[ColorStop] = if HAVE_COLORS {
                    fill_stops(stops_start, stops_len, stops_buf, &mut budget);
                    stops_buf
                } else {
                    if spend {
                        budget =
                            budget.saturating_sub(BUDGET_STOP.saturating_mul(i64::from(stops_len)));
                    }
                    &[]
                };
                sink.fill(&Brush::Linear {
                    line: ColorLine { stops, extend },
                    p0: point(var_index_base, 0, x0, y0),
                    p1: point(var_index_base, 2, x1, y1),
                    p2: point(var_index_base, 4, x2, y2),
                });
            }
            Op::FillRadial {
                stops_start,
                stops_len,
                extend,
                c0,
                r0,
                c1,
                r1,
                var_index_base,
            } => {
                let stops: &[ColorStop] = if HAVE_COLORS {
                    fill_stops(stops_start, stops_len, stops_buf, &mut budget);
                    stops_buf
                } else {
                    if spend {
                        budget =
                            budget.saturating_sub(BUDGET_STOP.saturating_mul(i64::from(stops_len)));
                    }
                    &[]
                };
                sink.fill(&Brush::Radial {
                    line: ColorLine { stops, extend },
                    c0: point(var_index_base, 0, c0.0, c0.1),
                    r0: f32::from(r0) + eval(var_index_base, 2),
                    c1: point(var_index_base, 3, c1.0, c1.1),
                    r1: f32::from(r1) + eval(var_index_base, 5),
                });
            }
            Op::FillSweep {
                stops_start,
                stops_len,
                extend,
                center,
                start_angle,
                end_angle,
                var_index_base,
            } => {
                let stops: &[ColorStop] = if HAVE_COLORS {
                    fill_stops(stops_start, stops_len, stops_buf, &mut budget);
                    stops_buf
                } else {
                    if spend {
                        budget =
                            budget.saturating_sub(BUDGET_STOP.saturating_mul(i64::from(stops_len)));
                    }
                    &[]
                };
                sink.fill(&Brush::Sweep {
                    line: ColorLine { stops, extend },
                    center: point(var_index_base, 0, center.0, center.1),
                    start: (f2(start_angle, eval(var_index_base, 2)) + 1.0) * PI,
                    end: (f2(end_angle, eval(var_index_base, 3)) + 1.0) * PI,
                });
            }
            Op::PushGroup(mode) => sink.push_group(mode),
            Op::PopGroup(mode) => sink.pop_group(mode),
            Op::BeginColrGlyph { glyph, skip_to } => {
                if sink.color_glyph(glyph) {
                    pc = skip_to as usize;
                    continue;
                }
            }
            Op::EndColrGlyph => {}
        }
        pc = pc.saturating_add(1);
    }
}

struct DirectCtx<'c, 'a, 'f, 'l, 's> {
    colr: &'c Colr<'a>,
    delta: &'c DeltaEval<'f, 'a, 'l, 's>,
    colors: Option<&'c Colors<'a>>,
    depth_left: i32,
    edge_count: i32,
    budget: i64,
    spend: bool,
    glyphs: &'c mut Vec<u32>,
    layers: &'c mut Vec<u32>,
    stops: &'c mut Vec<ColorStop>,
}

impl<'a> DirectCtx<'_, 'a, '_, '_, '_> {
    fn recurse(&mut self, offset: Option<usize>, sink: &mut impl Painter) {
        if self.depth_left <= 0 || self.edge_count <= 0 || self.budget < 0 {
            return;
        }
        self.depth_left = self.depth_left.saturating_sub(1);
        self.edge_count = self.edge_count.saturating_sub(1);
        if let Some(o) = offset {
            self.dispatch(o, sink);
        }
        self.depth_left = self.depth_left.saturating_add(1);
    }

    fn line(&mut self, line: Option<colr::ColorLine<'a>>) -> Extend {
        self.stops.clear();
        let Some(line) = line else {
            return Extend::Pad;
        };
        let n = line.len();
        if let Some(colors) = self.colors {
            self.stops
                .extend((0..n).filter_map(|i| line.stop(i)).map(|s| ColorStop {
                    offset: f2(s.offset, self.delta.eval(s.var_index_base, 0)),
                    color: colors.solid(
                        s.palette_index,
                        f2(s.alpha, self.delta.eval(s.var_index_base, 1)),
                    ),
                }));
        }
        if self.spend {
            let cost = BUDGET_STOP.saturating_mul(i64::try_from(n).unwrap_or(i64::MAX));
            self.budget = self.budget.saturating_sub(cost);
        }
        match line.extend {
            1 => Extend::Repeat,
            2 => Extend::Reflect,
            _ => Extend::Pad,
        }
    }

    fn dispatch(&mut self, offset: usize, sink: &mut impl Painter) {
        let Some(paint) = self.colr.paint(offset) else {
            return;
        };
        let delta = self.delta;
        let point = |base, index, x: i16, y: i16| {
            PointF::new(
                f32::from(x) + delta.eval(base, index),
                f32::from(y) + delta.eval(base, index.saturating_add(1)),
            )
        };
        match paint {
            Paint::ColrLayers {
                num_layers,
                first_layer,
            } => {
                self.layers.push(0);
                let end = first_layer.saturating_add(u32::from(num_layers));
                for i in first_layer..end {
                    if !visit(self.layers, i) {
                        break;
                    }
                    let p = usize::try_from(i)
                        .ok()
                        .and_then(|i| self.colr.layer_paint(i));
                    self.recurse(p, sink);
                }
                self.layers.pop();
            }
            Paint::Solid {
                palette_index,
                alpha,
                var_index_base,
            } => {
                let s = self.colors.map_or_else(Default::default, |c| {
                    c.solid(palette_index, f2(alpha, delta.eval(var_index_base, 0)))
                });
                sink.fill(&Brush::Solid(s));
            }
            Paint::LinearGradient {
                color_line,
                points: [x0, y0, x1, y1, x2, y2],
                var_index_base,
            } => {
                let extend = self.line(color_line);
                sink.fill(&Brush::Linear {
                    line: ColorLine {
                        stops: self.stops,
                        extend,
                    },
                    p0: point(var_index_base, 0, x0, y0),
                    p1: point(var_index_base, 2, x1, y1),
                    p2: point(var_index_base, 4, x2, y2),
                });
            }
            Paint::RadialGradient {
                color_line,
                c0,
                r0,
                c1,
                r1,
                var_index_base,
            } => {
                let extend = self.line(color_line);
                sink.fill(&Brush::Radial {
                    line: ColorLine {
                        stops: self.stops,
                        extend,
                    },
                    c0: point(var_index_base, 0, c0.0, c0.1),
                    r0: f32::from(r0) + delta.eval(var_index_base, 2),
                    c1: point(var_index_base, 3, c1.0, c1.1),
                    r1: f32::from(r1) + delta.eval(var_index_base, 5),
                });
            }
            Paint::SweepGradient {
                color_line,
                center,
                start_angle,
                end_angle,
                var_index_base,
            } => {
                let extend = self.line(color_line);
                sink.fill(&Brush::Sweep {
                    line: ColorLine {
                        stops: self.stops,
                        extend,
                    },
                    center: point(var_index_base, 0, center.0, center.1),
                    start: (f2(start_angle, delta.eval(var_index_base, 2)) + 1.0) * PI,
                    end: (f2(end_angle, delta.eval(var_index_base, 3)) + 1.0) * PI,
                });
            }
            Paint::Glyph { paint, glyph } => {
                let solid = paint.and_then(|o| match self.colr.paint(o) {
                    Some(Paint::Solid {
                        palette_index,
                        alpha,
                        var_index_base,
                    }) => Some(self.colors.map_or_else(Default::default, |c| {
                        c.solid(palette_index, f2(alpha, delta.eval(var_index_base, 0)))
                    })),
                    _ => None,
                });
                if self.depth_left > 0
                    && self.edge_count > 0
                    && let Some(s) = solid
                {
                    self.edge_count = self.edge_count.saturating_sub(1);
                    sink.fill_glyph(glyph, &s);
                    return;
                }
                sink.push_clip_glyph(glyph);
                self.recurse(paint, sink);
                sink.pop_clip();
            }
            Paint::ColrGlyph { glyph } => {
                let glyph = u32::from(glyph);
                self.glyphs.push(0);
                if visit(self.glyphs, glyph) && !sink.color_glyph(glyph) {
                    let paint = self.colr.base_glyph_paint(glyph);
                    let clip = self.colr.clip_box(glyph);
                    if let Some(b) = &clip {
                        sink.push_clip_rectangle(clip_rect(b, self.delta));
                    }
                    if paint.is_some() {
                        self.recurse(paint, sink);
                    }
                    if clip.is_some() {
                        sink.pop_clip();
                    }
                }
                self.glyphs.pop();
            }
            Paint::Transform { paint, transform } => {
                let t = transform.map_or(Transform::scale(0.0, 0.0), |a| Transform {
                    xx: fixed(a.xx, delta.eval(a.var_index_base, 0)),
                    yx: fixed(a.yx, delta.eval(a.var_index_base, 1)),
                    xy: fixed(a.xy, delta.eval(a.var_index_base, 2)),
                    yy: fixed(a.yy, delta.eval(a.var_index_base, 3)),
                    dx: fixed(a.dx, delta.eval(a.var_index_base, 4)),
                    dy: fixed(a.dy, delta.eval(a.var_index_base, 5)),
                });
                push(sink, t);
                self.recurse(paint, sink);
                sink.pop_transform();
            }
            Paint::Translate {
                paint,
                delta: shift,
                var_index_base,
            } => {
                push(
                    sink,
                    Transform::translate(
                        f32::from(shift.0) + delta.eval(var_index_base, 0),
                        f32::from(shift.1) + delta.eval(var_index_base, 1),
                    ),
                );
                self.recurse(paint, sink);
                sink.pop_transform();
            }
            Paint::Scale {
                paint,
                scale,
                center,
                var_index_base,
            } => {
                let uniform = matches!(self.colr.paint_format(offset), Some(20..=23));
                let y_index = u16::from(!uniform);
                let (sx, sy) = (
                    f2(scale.0, delta.eval(var_index_base, 0)),
                    f2(scale.1, delta.eval(var_index_base, y_index)),
                );
                let t = match center {
                    None => Transform::scale(sx, sy),
                    Some((cx, cy)) => Transform::scale_around(
                        sx,
                        sy,
                        f32::from(cx) + delta.eval(var_index_base, y_index.saturating_add(1)),
                        f32::from(cy) + delta.eval(var_index_base, y_index.saturating_add(2)),
                    ),
                };
                push(sink, t);
                self.recurse(paint, sink);
                sink.pop_transform();
            }
            Paint::Rotate {
                paint,
                angle,
                center,
                var_index_base,
            } => {
                let a = f2(angle, delta.eval(var_index_base, 0)) * PI;
                let t = match center {
                    None => Transform::rotate(a),
                    Some((cx, cy)) => Transform::rotate_around(
                        a,
                        f32::from(cx) + delta.eval(var_index_base, 1),
                        f32::from(cy) + delta.eval(var_index_base, 2),
                    ),
                };
                push(sink, t);
                self.recurse(paint, sink);
                sink.pop_transform();
            }
            Paint::Skew {
                paint,
                angles,
                center,
                var_index_base,
            } => {
                let (sx, sy) = (
                    -f2(angles.0, delta.eval(var_index_base, 0)) * PI,
                    f2(angles.1, delta.eval(var_index_base, 1)) * PI,
                );
                let t = match center {
                    None => Transform::skew(sx, sy),
                    Some((cx, cy)) => Transform::skew_around(
                        sx,
                        sy,
                        f32::from(cx) + delta.eval(var_index_base, 2),
                        f32::from(cy) + delta.eval(var_index_base, 3),
                    ),
                };
                push(sink, t);
                self.recurse(paint, sink);
                sink.pop_transform();
            }
            Paint::Composite {
                source,
                mode,
                backdrop,
            } => {
                let mode = CompositeMode::from_u8(mode).unwrap_or(CompositeMode::Clear);
                sink.push_group(CompositeMode::SrcOver);
                self.recurse(backdrop, sink);
                sink.push_group(mode);
                self.recurse(source, sink);
                sink.pop_group(mode);
                sink.pop_group(CompositeMode::SrcOver);
            }
        }
    }
}

#[derive(Default)]
struct Bounded {
    bounded: bool,
    clips: u32,
    groups: Vec<bool>,
}

impl Bounded {
    fn paint(&mut self) {
        if self.clips == 0 {
            self.bounded = false;
        }
    }
}

impl Painter for Bounded {
    fn push_transform(&mut self, _t: Transform) {}
    fn pop_transform(&mut self) {}
    fn push_clip_glyph(&mut self, _glyph: u32) {
        self.clips = self.clips.saturating_add(1);
    }
    fn push_clip_rectangle(&mut self, _r: Rect) {
        self.clips = self.clips.saturating_add(1);
    }
    fn pop_clip(&mut self) {
        self.clips = self.clips.saturating_sub(1);
    }
    fn fill(&mut self, _brush: &Brush<'_>) {
        self.paint();
    }
    fn image(&mut self, _image: &Image<'_>) -> bool {
        self.paint();
        true
    }
    fn push_group(&mut self, _mode: CompositeMode) {
        self.groups.push(self.bounded);
        self.bounded = true;
    }
    fn pop_group(&mut self, mode: CompositeMode) {
        let src = self.bounded;
        self.bounded = self.groups.pop().unwrap_or(true);
        use CompositeMode::*;
        match mode {
            Clear => self.bounded = true,
            Src | SrcOut => self.bounded = src,
            Dest | DestOut => {}
            SrcIn | DestIn => self.bounded = self.bounded && src,
            _ => self.bounded = self.bounded || src,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn walk<'a>(
    delta: &DeltaEval<'_, 'a, '_, '_>,
    colr: &Colr<'a>,
    colors: Option<&Colors<'a>>,
    glyph: u32,
    paint: usize,
    spend: bool,
    glyphs: &mut Vec<u32>,
    layers: &mut Vec<u32>,
    stops: &mut Vec<ColorStop>,
    sink: &mut impl Painter,
) {
    glyphs.clear();
    layers.clear();
    glyphs.push(0);
    visit(glyphs, glyph);
    let mut ctx = DirectCtx {
        delta,
        colr,
        colors,
        depth_left: MAX_NESTING_LEVEL,
        edge_count: MAX_GRAPH_EDGE_COUNT,
        budget: BUDGET_GLYPH,
        spend,
        glyphs,
        layers,
        stops,
    };
    ctx.recurse(Some(paint), sink);
}

/// Paints the version 1 paint of `glyph` (HarfBuzz's `COLR::paint_glyph`
/// with `clip` true, without the root scale): within the clip box, or,
/// without one, only when everything painted is inside a clip. `false`
/// when the glyph has no version 1 paint. With `spend`, color stops cost
/// work as when HarfBuzz's receiver fetches them.
pub(crate) fn paint<'a>(
    instance: Instance<'_, 'a, '_, '_>,
    colr: &Colr<'a>,
    glyph: u32,
    colors: Option<&Colors<'a>>,
    s: &mut V1Stacks,
    spend: bool,
    sink: &mut impl Sink<'a>,
) -> bool {
    let colr_ptr = colr.data().as_ptr().addr();
    let colr_len = colr.data().len();
    let slot = if let Some(hit) = s.tape.find(colr_ptr, colr_len, glyph) {
        hit
    } else {
        let Some(paint_off) = colr.base_glyph_paint(glyph) else {
            return false;
        };
        if s.tape.ops.len() >= TAPE_ARENA_OPS_LIMIT
            || s.tape.tape_stops.len() >= TAPE_ARENA_STOPS_LIMIT
        {
            s.tape.clear();
        }
        let ops_base = s.tape.ops.len();
        let stops_base = s.tape.tape_stops.len();
        s.glyphs.clear();
        s.layers.clear();
        s.glyphs.push(0);
        visit(&mut s.glyphs, glyph);
        let compiled = {
            let mut compiler = Compiler {
                colr,
                depth_left: MAX_NESTING_LEVEL,
                min_edges: 0,
                colr_glyph_depth: 0,
                glyphs: &mut s.glyphs,
                layers: &mut s.layers,
                ops: &mut s.tape.ops,
                ops_base,
                tape_stops: &mut s.tape.tape_stops,
                stops_base,
            };
            compiler.compile_recurse(Some(paint_off))
        };
        if compiled.is_err() {
            s.tape.ops.truncate(ops_base);
            s.tape.tape_stops.truncate(stops_base);
            let delta = deltas(instance, colr);
            let clip = colr.clip_box(glyph);
            let bounded = clip.is_some() || {
                let mut b = Bounded {
                    bounded: true,
                    ..Bounded::default()
                };
                let mut bg = Vec::new();
                let mut bl = Vec::new();
                walk(
                    &delta,
                    colr,
                    colors,
                    glyph,
                    paint_off,
                    false,
                    &mut bg,
                    &mut bl,
                    &mut s.stops,
                    &mut direct(&mut b),
                );
                b.bounded
            };
            if let Some(b) = &clip {
                sink.push_clip_rectangle(clip_rect(b, &delta));
            }
            if bounded {
                walk(
                    &delta,
                    colr,
                    colors,
                    glyph,
                    paint_off,
                    spend,
                    &mut s.glyphs,
                    &mut s.layers,
                    &mut s.stops,
                    sink,
                );
            }
            if clip.is_some() {
                sink.pop_clip();
            }
            return true;
        }
        let ops_len = s.tape.ops.len().saturating_sub(ops_base);
        let stops_len = s.tape.tape_stops.len().saturating_sub(stops_base);
        let clip_box = colr.clip_box(glyph);
        let bounded = clip_box.is_some()
            || tape_is_bounded(
                s.tape
                    .ops
                    .get(ops_base..ops_base.saturating_add(ops_len))
                    .unwrap_or_default(),
                &mut s.bounded_groups,
            );
        let Ok(ops_start_u32) = u32::try_from(ops_base) else {
            return false;
        };
        let Ok(ops_len_u32) = u32::try_from(ops_len) else {
            return false;
        };
        let Ok(stops_start_u32) = u32::try_from(stops_base) else {
            return false;
        };
        let Ok(stops_len_u32) = u32::try_from(stops_len) else {
            return false;
        };
        let new_slot = TapeSlot {
            colr_ptr,
            colr_len,
            glyph,
            ops_start: ops_start_u32,
            ops_len: ops_len_u32,
            stops_start: stops_start_u32,
            stops_len: stops_len_u32,
            clip_box,
            bounded,
            valid: true,
        };
        s.tape.insert(new_slot);
        new_slot
    };

    let delta = deltas(instance, colr);
    if let Some(b) = &slot.clip_box {
        sink.push_clip_rectangle(clip_rect(b, &delta));
    }
    if slot.bounded {
        let ops_start = slot.ops_start as usize;
        let ops_end = ops_start.saturating_add(slot.ops_len as usize);
        let stops_start = slot.stops_start as usize;
        let stops_end = stops_start.saturating_add(slot.stops_len as usize);
        let ops = s.tape.ops.get(ops_start..ops_end).unwrap_or_default();
        let stops = s
            .tape
            .tape_stops
            .get(stops_start..stops_end)
            .unwrap_or_default();
        match (colors, delta.active) {
            (Some(c), false) => {
                execute_tape::<true, false, _>(ops, stops, c, &delta, spend, &mut s.stops, sink)
            }
            (Some(c), true) => {
                execute_tape::<true, true, _>(ops, stops, c, &delta, spend, &mut s.stops, sink)
            }
            (None, false) => execute_tape::<false, false, _>(
                ops,
                stops,
                &Colors::EMPTY,
                &delta,
                spend,
                &mut s.stops,
                sink,
            ),
            (None, true) => execute_tape::<false, true, _>(
                ops,
                stops,
                &Colors::EMPTY,
                &delta,
                spend,
                &mut s.stops,
                sink,
            ),
        }
    }
    if slot.clip_box.is_some() {
        sink.pop_clip();
    }
    true
}

#[cfg(test)]
#[allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]
mod tests {
    use super::*;
    use alloc::vec;
    use sofel_outline::font::Font;

    fn sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut list: Vec<(&[u8; 4], Vec<u8>)> =
            tables.iter().map(|(t, d)| (*t, d.clone())).collect();
        list.sort_by_key(|(t, _)| *t);
        let n = list.len();
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(n as u16).to_be_bytes());
        let mut entry = 1u16;
        let mut selector = 0u16;
        while usize::from(entry * 2) <= n {
            entry *= 2;
            selector += 1;
        }
        let search_range = entry * 16;
        out.extend_from_slice(&search_range.to_be_bytes());
        out.extend_from_slice(&selector.to_be_bytes());
        out.extend_from_slice(&((n as u16) * 16 - search_range).to_be_bytes());
        let mut off = 12 + n * 16;
        for (tag, data) in &list {
            out.extend_from_slice(*tag);
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&(off as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            off += (data.len() + 3) & !3;
        }
        for (_, data) in &list {
            out.extend_from_slice(data);
            while !out.len().is_multiple_of(4) {
                out.push(0);
            }
        }
        out
    }

    fn base_tables(num_glyphs: u16) -> Vec<(&'static [u8; 4], Vec<u8>)> {
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut maxp = vec![0, 0, 0x50, 0, 0, 0];
        maxp[4..6].copy_from_slice(&num_glyphs.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&num_glyphs.to_be_bytes());
        let hmtx = vec![0u8; usize::from(num_glyphs) * 4];
        vec![
            (b"head", head),
            (b"maxp", maxp),
            (b"hhea", hhea),
            (b"hmtx", hmtx),
        ]
    }

    fn build_colr_v1(
        paints: &[Vec<u8>],
        base_paints: &[(u16, usize)],
        layer_paints: &[usize],
        clips: &[(u16, u16, Vec<u8>)],
        var_store: Option<&[u8]>,
    ) -> Vec<u8> {
        let bgl_at = 34usize;
        let bgl_len = 4 + 6 * base_paints.len();
        let ll_at = bgl_at + bgl_len;
        let ll_len = 4 + 4 * layer_paints.len();
        let clip_at = ll_at + ll_len;
        let clip_len = 5 + 7 * clips.len();
        let boxes_len: usize = clips.iter().map(|c| c.2.len()).sum();
        let paints_at = clip_at + clip_len + boxes_len;
        let mut paint_offsets = Vec::new();
        let mut at = paints_at;
        for p in paints {
            paint_offsets.push(at);
            at += p.len();
        }
        let store_at = if var_store.is_some() { at } else { 0 };
        let mut colr = Vec::new();
        colr.extend_from_slice(&1u16.to_be_bytes()); // version
        colr.extend_from_slice(&0u16.to_be_bytes()); // numBaseGlyphRecords
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes()); // numLayerRecords
        colr.extend_from_slice(&(bgl_at as u32).to_be_bytes());
        colr.extend_from_slice(
            &(if layer_paints.is_empty() {
                0
            } else {
                ll_at as u32
            })
            .to_be_bytes(),
        );
        colr.extend_from_slice(&(if clips.is_empty() { 0 } else { clip_at as u32 }).to_be_bytes());
        colr.extend_from_slice(&0u32.to_be_bytes()); // varIndexMap
        colr.extend_from_slice(&(store_at as u32).to_be_bytes());
        colr.extend_from_slice(&(base_paints.len() as u32).to_be_bytes());
        for (g, p) in base_paints {
            colr.extend_from_slice(&g.to_be_bytes());
            colr.extend_from_slice(&((paint_offsets[*p] - bgl_at) as u32).to_be_bytes());
        }
        colr.extend_from_slice(&(layer_paints.len() as u32).to_be_bytes());
        for p in layer_paints {
            colr.extend_from_slice(&((paint_offsets[*p] - ll_at) as u32).to_be_bytes());
        }
        colr.push(1);
        colr.extend_from_slice(&(clips.len() as u32).to_be_bytes());
        let mut box_at = clip_len;
        for (_, _, bx) in clips {
            let _ = bx;
        }
        for (s, e, bx) in clips {
            colr.extend_from_slice(&s.to_be_bytes());
            colr.extend_from_slice(&e.to_be_bytes());
            colr.extend_from_slice(&(box_at as u32).to_be_bytes()[1..]);
            box_at += bx.len();
        }
        for (_, _, bx) in clips {
            colr.extend_from_slice(bx);
        }
        for p in paints {
            colr.extend_from_slice(p);
        }
        if let Some(vs) = var_store {
            colr.extend_from_slice(vs);
        }
        colr
    }

    fn build_cpal() -> Vec<u8> {
        vec![
            0, 0, 0, 2, 0, 1, 0, 2, 0, 0, 0, 14, 0, 0, 10, 20, 220, 255, 200, 120, 30, 255,
        ]
    }

    fn build_fvar() -> Vec<u8> {
        // 1 axis 'wght' min=100, def=400, max=900
        let mut fvar = Vec::new();
        fvar.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        fvar.extend_from_slice(&16u16.to_be_bytes()); // axesArrayOffset
        fvar.extend_from_slice(&2u16.to_be_bytes());
        fvar.extend_from_slice(&1u16.to_be_bytes()); // axisCount
        fvar.extend_from_slice(&20u16.to_be_bytes()); // axisSize
        fvar.extend_from_slice(&0u16.to_be_bytes()); // instanceCount
        fvar.extend_from_slice(&0u16.to_be_bytes());
        fvar.extend_from_slice(b"wght");
        fvar.extend_from_slice(&(100i32 << 16).to_be_bytes());
        fvar.extend_from_slice(&(400i32 << 16).to_be_bytes());
        fvar.extend_from_slice(&(900i32 << 16).to_be_bytes());
        fvar.extend_from_slice(&0u16.to_be_bytes());
        fvar.extend_from_slice(&256u16.to_be_bytes());
        fvar
    }

    fn build_item_var_store() -> Vec<u8> {
        // Format 1, 1 region (peak 1.0, start 0.0, end 1.0), 1 ItemVariationData with delta +100
        let mut ivs = Vec::new();
        ivs.extend_from_slice(&1u16.to_be_bytes()); // format
        ivs.extend_from_slice(&12u32.to_be_bytes()); // variationRegionListOffset
        ivs.extend_from_slice(&1u16.to_be_bytes()); // itemVariationDataCount
        ivs.extend_from_slice(&24u32.to_be_bytes()); // itemVariationDataOffset[0]
        // RegionList at 12: axisCount=1, regionCount=1, start=0, peak=0x4000, end=0x4000
        ivs.extend_from_slice(&1u16.to_be_bytes());
        ivs.extend_from_slice(&1u16.to_be_bytes());
        ivs.extend_from_slice(&0i16.to_be_bytes());
        ivs.extend_from_slice(&0x4000i16.to_be_bytes());
        ivs.extend_from_slice(&0x4000i16.to_be_bytes());
        // ItemVariationData at 24: itemCount=2, wordDeltaCount=1, regionIndexCount=1, regionIndex=0
        ivs.extend_from_slice(&2u16.to_be_bytes());
        ivs.extend_from_slice(&1u16.to_be_bytes());
        ivs.extend_from_slice(&1u16.to_be_bytes());
        ivs.extend_from_slice(&0u16.to_be_bytes());
        ivs.extend_from_slice(&100i16.to_be_bytes()); // item 0: +100
        ivs.extend_from_slice(&(-50i16).to_be_bytes()); // item 1: -50
        ivs
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Cmd {
        PushTransform([u32; 6]),
        PopTransform,
        PushClipGlyph(u32),
        PushClipRect([u32; 4]),
        PopClip,
        FillSolid(u8, u8, u8, u8),
        FillGrad(usize, usize),
        FillGlyph(u32, u8, u8, u8, u8),
        PushGroup(CompositeMode),
        PopGroup(CompositeMode),
        ColrGlyph(u32, bool),
    }

    struct LogPainter {
        cmds: Vec<Cmd>,
        override_glyph: Option<u32>,
    }

    impl Painter for LogPainter {
        fn push_transform(&mut self, t: Transform) {
            self.cmds.push(Cmd::PushTransform([
                t.xx.to_bits(),
                t.yx.to_bits(),
                t.xy.to_bits(),
                t.yy.to_bits(),
                t.dx.to_bits(),
                t.dy.to_bits(),
            ]));
        }
        fn pop_transform(&mut self) {
            self.cmds.push(Cmd::PopTransform);
        }
        fn push_clip_glyph(&mut self, glyph: u32) {
            self.cmds.push(Cmd::PushClipGlyph(glyph));
        }
        fn push_clip_rectangle(&mut self, r: Rect) {
            self.cmds.push(Cmd::PushClipRect([
                r.x_min.to_bits(),
                r.y_min.to_bits(),
                r.x_max.to_bits(),
                r.y_max.to_bits(),
            ]));
        }
        fn pop_clip(&mut self) {
            self.cmds.push(Cmd::PopClip);
        }
        fn fill(&mut self, brush: &Brush<'_>) {
            match brush {
                Brush::Solid(s) => {
                    let c = s.color;
                    self.cmds.push(Cmd::FillSolid(c.r, c.g, c.b, c.a));
                }
                Brush::Linear { line, .. }
                | Brush::Radial { line, .. }
                | Brush::Sweep { line, .. } => {
                    self.cmds
                        .push(Cmd::FillGrad(line.stops.len(), line.extend as usize));
                }
            }
        }
        fn fill_glyph(&mut self, glyph: u32, s: &sofel_outline::font::geom::Solid) {
            let c = s.color;
            self.cmds.push(Cmd::FillGlyph(glyph, c.r, c.g, c.b, c.a));
        }
        fn image(&mut self, _image: &Image<'_>) -> bool {
            false
        }
        fn push_group(&mut self, mode: CompositeMode) {
            self.cmds.push(Cmd::PushGroup(mode));
        }
        fn pop_group(&mut self, mode: CompositeMode) {
            self.cmds.push(Cmd::PopGroup(mode));
        }
        fn color_glyph(&mut self, glyph: u32) -> bool {
            let handled = self.override_glyph == Some(glyph);
            self.cmds.push(Cmd::ColrGlyph(glyph, handled));
            handled
        }
    }

    fn reference_paint<'a>(
        instance: Instance<'_, 'a, '_, '_>,
        colr: &Colr<'a>,
        glyph: u32,
        colors: &Colors<'a>,
        spend: bool,
        sink: &mut impl Sink<'a>,
    ) -> bool {
        let Some(paint) = colr.base_glyph_paint(glyph) else {
            return false;
        };
        let delta = deltas(instance, colr);
        let clip = colr.clip_box(glyph);
        let mut bg = Vec::new();
        let mut bl = Vec::new();
        let mut bs = Vec::new();
        let bounded = clip.is_some() || {
            let mut b = Bounded {
                bounded: true,
                ..Bounded::default()
            };
            walk(
                &delta,
                colr,
                Some(colors),
                glyph,
                paint,
                false,
                &mut bg,
                &mut bl,
                &mut bs,
                &mut direct(&mut b),
            );
            b.bounded
        };
        if let Some(b) = &clip {
            sink.push_clip_rectangle(clip_rect(b, &delta));
        }
        if bounded {
            bg.clear();
            bl.clear();
            bs.clear();
            walk(
                &delta,
                colr,
                Some(colors),
                glyph,
                paint,
                spend,
                &mut bg,
                &mut bl,
                &mut bs,
                sink,
            );
        }
        if clip.is_some() {
            sink.pop_clip();
        }
        true
    }

    fn child_after(mut parent: Vec<u8>, child: Vec<u8>) -> Vec<u8> {
        let n = parent.len() as u32;
        parent[1..4].copy_from_slice(&n.to_be_bytes()[1..]);
        parent.extend(child);
        parent
    }

    #[test]
    fn adr0253_i1_i3_v1_tape_matches_direct_walk_on_cycles_and_vars() {
        // Glyph 1: PaintVarTranslate(dx=10, dy=20, var_index_base=0) -> PaintGlyph(0) -> PaintSolid(0, 1.0) + ClipBoxFormat2
        let mut p_var_tr = vec![15u8, 0, 0, 0, 0, 10, 0, 20, 0, 0, 0, 0];
        let p_glyph_solid = child_after(vec![10u8, 0, 0, 0, 0, 0], vec![2u8, 0, 0, 0x40, 0x00]);
        p_var_tr = child_after(p_var_tr, p_glyph_solid.clone());
        let clip_v2 = vec![2u8, 0, 0, 0, 0, 1, 244, 1, 244, 0, 0, 0, 0];

        // Glyph 2: PaintColrGlyph(1) + PaintColrGlyph(3) inside PaintColrLayers (where 3 is cyclic)
        // PaintColrLayers(2, first_layer=0), layer 0 = PaintColrGlyph(1), layer 1 = PaintColrGlyph(3)
        let p_layers = vec![1u8, 2, 0, 0, 0, 0];
        let p_colr_1 = vec![11u8, 0, 1];
        let p_colr_3 = vec![11u8, 0, 3];

        // Glyph 3: mutual cycle with 4: PaintTranslate -> PaintColrGlyph(4)
        let p_g3 = child_after(vec![14u8, 0, 0, 0, 0, 5, 0, 6], vec![11u8, 0, 4]);
        let p_g4 = child_after(vec![14u8, 0, 0, 0, 0, 7, 0, 8], vec![11u8, 0, 3]);

        // Glyph 5: depth > 64 (35 nested PaintColrGlyph? Use 68 PaintTranslate chain!)
        let mut p_deep = p_glyph_solid;
        for _ in 0..68 {
            p_deep = child_after(vec![14u8, 0, 0, 0, 0, 1, 0, 0], p_deep);
        }

        // Glyph 6: unbounded PaintSolid without ClipBox
        let p_unbounded = vec![2u8, 0, 0, 0x40, 0x00];

        // Glyph 7: budget exhaustion when spend = true (17 layers of 65535 stops)
        // PaintComposite(mode=SrcOver, source=PaintTranslate->Solid, backdrop=PaintColrLayers(17x linear))
        // PaintLinearGradient format 4: u8(4) + u24(colorLineOffset=16) + 6*i16(points) -> 16 bytes
        // ColorLine: u8(extend=0) + u16(numStops=65535) + 65535 * (F2Dot14, u16, F2Dot14)
        let mut p_big_grad = vec![4u8, 0, 0, 16, 0, 0, 0, 100, 0, 0, 0, 0, 0, 100, 0, 0];
        p_big_grad.push(0); // extend = Pad
        p_big_grad.extend_from_slice(&65535u16.to_be_bytes());
        p_big_grad.resize(p_big_grad.len() + 65535 * 6, 0);
        let p_budget_layers = vec![1u8, 17, 0, 0, 0, 2]; // 17 layers starting at layer index 2
        let p_source = child_after(vec![14u8, 0, 0, 0, 0, 2, 0, 3], vec![2u8, 0, 0, 0x40, 0x00]);
        // PaintComposite format 32: u8(32) + u24(source=0) + u8(mode=3 SrcOver) + u24(backdrop=0)
        // Lay out: [PaintComposite (8 bytes), p_source, p_budget_layers]
        let mut p_composite_budget = vec![32u8, 0, 0, 8, 3, 0, 0, (8 + p_source.len()) as u8];
        p_composite_budget.extend(p_source);
        p_composite_budget.extend(p_budget_layers);

        let mut layer_paints = vec![2, 3];
        layer_paints.extend(core::iter::repeat_n(9, 17));
        let colr_bytes = build_colr_v1(
            &[
                p_var_tr,
                p_layers,
                p_colr_1,
                p_colr_3,
                p_g3,
                p_g4,
                p_deep,
                p_unbounded,
                p_composite_budget,
                p_big_grad,
            ],
            &[(1, 0), (2, 1), (3, 4), (4, 5), (5, 6), (6, 7), (7, 8)],
            &layer_paints,
            &[(1, 1, clip_v2)],
            Some(&build_item_var_store()),
        );
        let mut tables = base_tables(9);
        tables.push((b"COLR", colr_bytes));
        tables.push((b"CPAL", build_cpal()));
        tables.push((b"fvar", build_fvar()));
        let bytes = sfnt(&tables);
        let font = Font::new(&bytes, 0).unwrap();
        let colr = Colr::new(font.table(colr::TAG).unwrap()).unwrap();
        let options = crate::PaintOptions::default();
        let colors = Colors::new(&font, &options);
        let mut scratch = V1Stacks::default();

        // Test both default location and varied location (wght = 900 -> scalar 1.0)
        let loc_varied = sofel_outline::font::var::Location::new(
            &font,
            None,
            &[sofel_outline::font::var::Variation {
                tag: sofel_outline::font::read::Tag::new(b"wght"),
                value: 900.0,
            }],
        );
        for use_varied in [false, true] {
            let inst = if use_varied {
                font.instance(&loc_varied)
            } else {
                font.default_instance()
            };
            for spend in [false, true] {
                for override_glyph in [None, Some(1)] {
                    for g in [1u32, 2, 3, 4, 5, 6] {
                        let mut p_ref = LogPainter {
                            cmds: Vec::new(),
                            override_glyph,
                        };
                        let mut p_new = LogPainter {
                            cmds: Vec::new(),
                            override_glyph,
                        };
                        let ok_ref = reference_paint(
                            inst,
                            &colr,
                            g,
                            &colors,
                            spend,
                            &mut direct(&mut p_ref),
                        );
                        // Call twice to exercise both compile miss and tape cache hit!
                        let ok_new1 = paint(
                            inst,
                            &colr,
                            g,
                            Some(&colors),
                            &mut scratch,
                            spend,
                            &mut direct(&mut p_new),
                        );
                        assert_eq!(
                            ok_ref, ok_new1,
                            "g={g} spend={spend} override={override_glyph:?}"
                        );
                        assert_eq!(
                            p_ref.cmds, p_new.cmds,
                            "miss g={g} spend={spend} override={override_glyph:?}"
                        );

                        let mut p_hit = LogPainter {
                            cmds: Vec::new(),
                            override_glyph,
                        };
                        let ok_new2 = paint(
                            inst,
                            &colr,
                            g,
                            Some(&colors),
                            &mut scratch,
                            spend,
                            &mut direct(&mut p_hit),
                        );
                        assert_eq!(ok_ref, ok_new2);
                        assert_eq!(
                            p_ref.cmds, p_hit.cmds,
                            "hit g={g} spend={spend} override={override_glyph:?}"
                        );
                    }
                }
            }
        }
        // Verify budget < 0 exhaustion once with spend=true at default location.
        {
            let inst = font.default_instance();
            let mut p_ref = LogPainter {
                cmds: Vec::new(),
                override_glyph: None,
            };
            let mut p_new = LogPainter {
                cmds: Vec::new(),
                override_glyph: None,
            };
            let mut p_hit = LogPainter {
                cmds: Vec::new(),
                override_glyph: None,
            };
            assert!(reference_paint(
                inst,
                &colr,
                7,
                &colors,
                true,
                &mut direct(&mut p_ref)
            ));
            assert!(paint(
                inst,
                &colr,
                7,
                Some(&colors),
                &mut scratch,
                true,
                &mut direct(&mut p_new)
            ));
            assert!(paint(
                inst,
                &colr,
                7,
                Some(&colors),
                &mut scratch,
                true,
                &mut direct(&mut p_hit)
            ));
            assert_eq!(p_ref.cmds, p_new.cmds);
            assert_eq!(p_ref.cmds, p_hit.cmds);
        }
    }

    #[test]
    fn adr0401_i3_precomputed_colrv1_matches_direct_walk() {
        // Mix fixed and variable transforms and clip boxes inside one paint tree,
        // along with alpha == 1.0 and alpha < 1.0 solids.
        // Leaf: PaintSolid(0, alpha=1.0)
        let leaf_full = vec![2u8, 0, 0, 0x40, 0x00];
        // Leaf: PaintSolid(1, alpha=0.5)
        let leaf_half = vec![2u8, 0, 1, 0x20, 0x00];
        let g_full = child_after(vec![10u8, 0, 0, 0, 0, 1], leaf_full);
        let g_half = child_after(vec![10u8, 0, 0, 0, 0, 1], leaf_half);

        // Fixed PaintSkewAroundCenter (format 30): format(1) + paint(3) + ax(2) + ay(2) + cx(2) + cy(2)
        let fixed_skew = child_after(vec![30u8, 0, 0, 0, 0x08, 0, 0x04, 0, 0, 50, 0, 60], g_full);
        // Variable PaintSkew (format 29): format(1) + paint(3) + ax(2) + ay(2) + varIndexBase(4)
        let var_skew = child_after(vec![29u8, 0, 0, 0, 0x04, 0, 0x02, 0, 0, 0, 0, 0], g_half);
        // Fixed PaintRotateAroundCenter (format 26): format(1) + paint(3) + angle(2) + cx(2) + cy(2)
        let fixed_rotate = child_after(vec![26u8, 0, 0, 0, 0x10, 0, 0, 25, 0, 35], fixed_skew);
        // Variable PaintRotate (format 25): format(1) + paint(3) + angle(2) + varIndexBase(4)
        let var_rotate = child_after(vec![25u8, 0, 0, 0, 0x08, 0, 0, 0, 0, 0], var_skew);
        // Fixed PaintScaleUniform (format 20): format(1) + paint(3) + scale(2)
        let fixed_scale = child_after(vec![20u8, 0, 0, 0, 0x20, 0], fixed_rotate);
        // Variable PaintScaleAroundCenter (format 19): format(1) + paint(3) + sx(2) + sy(2) + cx(2) + cy(2) + var(4)
        let var_scale = child_after(
            vec![19u8, 0, 0, 0, 0x30, 0, 0x20, 0, 0, 10, 0, 20, 0, 0, 0, 0],
            var_rotate,
        );
        // Fixed PaintTranslate (format 14): format(1) + paint(3) + dx(2) + dy(2)
        let fixed_tr = child_after(vec![14u8, 0, 0, 0, 0, 15, 0, 25], fixed_scale);
        // Variable PaintTranslate (format 15): format(1) + paint(3) + dx(2) + dy(2) + var(4)
        let var_tr = child_after(vec![15u8, 0, 0, 0, 0, 5, 0, 10, 0, 0, 0, 0], var_scale);

        // Fixed PaintTransform (format 12): u8(12) + u24(7) + u24(7 + child.len()) + child + Affine2x3(24)
        let fixed_affine = {
            let mut b = vec![12u8, 0, 0, 7];
            let aff_off = (7 + fixed_tr.len()) as u32;
            b.extend_from_slice(&aff_off.to_be_bytes()[1..]);
            b.extend_from_slice(&fixed_tr);
            for v in [0x0001_0000i32, 0, 0, 0x0001_0000, 12 << 16, -8 << 16] {
                b.extend_from_slice(&v.to_be_bytes());
            }
            b
        };
        // Variable PaintVarTransform (format 13): u8(13) + u24(7) + u24(7 + child.len()) + child + VarAffine2x3(28)
        let var_affine = {
            let mut b = vec![13u8, 0, 0, 7];
            let aff_off = (7 + var_tr.len()) as u32;
            b.extend_from_slice(&aff_off.to_be_bytes()[1..]);
            b.extend_from_slice(&var_tr);
            for v in [0x0001_0000i32, 0, 0, 0x0001_0000, 4 << 16, 6 << 16] {
                b.extend_from_slice(&v.to_be_bytes());
            }
            b.extend_from_slice(&0u32.to_be_bytes());
            b
        };

        // Glyph 1: PaintColrLayers of layer 0 (fixed_affine) and layer 1 (var_affine) with fixed ClipBox.
        let p_mixed = vec![1u8, 2, 0, 0, 0, 0];
        // Glyph 2: PaintColrGlyph(1) with variable ClipBox format 2.
        let p_ref_clip = vec![11u8, 0, 1];

        let clip_v1 = vec![1u8, 0, 0, 0, 0, 2, 0, 2, 0];
        let clip_v2 = vec![2u8, 0, 10, 0, 10, 2, 0, 2, 0, 0, 0, 0, 0];

        let colr_bytes = build_colr_v1(
            &[fixed_affine, var_affine, p_mixed, p_ref_clip],
            &[(1, 2), (2, 3)],
            &[0, 1],
            &[(1, 1, clip_v1), (2, 2, clip_v2)],
            Some(&build_item_var_store()),
        );
        let mut tables = base_tables(4);
        tables.push((b"COLR", colr_bytes));
        tables.push((b"CPAL", build_cpal()));
        tables.push((b"fvar", build_fvar()));
        let bytes = sfnt(&tables);
        let font = Font::new(&bytes, 0).unwrap();
        let colr = Colr::new(font.table(colr::TAG).unwrap()).unwrap();
        let options = crate::PaintOptions::default();
        let colors = Colors::new(&font, &options);
        let mut scratch = V1Stacks::default();

        let loc_varied = sofel_outline::font::var::Location::new(
            &font,
            None,
            &[sofel_outline::font::var::Variation {
                tag: sofel_outline::font::read::Tag::new(b"wght"),
                value: 900.0,
            }],
        );
        for use_varied in [false, true] {
            let inst = if use_varied {
                font.instance(&loc_varied)
            } else {
                font.default_instance()
            };
            for g in [1u32, 2] {
                let mut p_ref = LogPainter {
                    cmds: Vec::new(),
                    override_glyph: None,
                };
                let mut p_miss = LogPainter {
                    cmds: Vec::new(),
                    override_glyph: None,
                };
                let mut p_hit = LogPainter {
                    cmds: Vec::new(),
                    override_glyph: None,
                };
                assert!(reference_paint(
                    inst,
                    &colr,
                    g,
                    &colors,
                    true,
                    &mut direct(&mut p_ref)
                ));
                assert!(paint(
                    inst,
                    &colr,
                    g,
                    Some(&colors),
                    &mut scratch,
                    true,
                    &mut direct(&mut p_miss)
                ));
                assert!(paint(
                    inst,
                    &colr,
                    g,
                    Some(&colors),
                    &mut scratch,
                    true,
                    &mut direct(&mut p_hit)
                ));
                assert_eq!(p_ref.cmds, p_miss.cmds, "miss varied={use_varied} g={g}");
                assert_eq!(p_ref.cmds, p_hit.cmds, "hit varied={use_varied} g={g}");
            }
        }
    }

    #[test]
    fn adr0439_i5_v1_tape_opaque_and_delta_parity() {
        // Build a COLRv1 table with solid opaque, semi-transparent, and fill_glyph.
        let solid_0 = vec![2, 0, 0, 0x40, 0x00];
        let solid_1 = vec![2, 0, 1, 0x20, 0x00];
        let glyph_opaque = {
            let mut g = vec![10, 0, 0, 6, 0, 1];
            g.extend_from_slice(&solid_0);
            g
        };
        let glyph_semi = {
            let mut g = vec![10, 0, 0, 6, 0, 2];
            g.extend_from_slice(&solid_1);
            g
        };
        let layers = vec![1, 2, 0, 0, 0, 0];
        let colr_bytes = build_colr_v1(
            &[glyph_opaque, glyph_semi, layers],
            &[(1, 2)],
            &[0, 1],
            &[],
            None,
        );
        let mut tables = base_tables(4);
        tables.push((b"COLR", colr_bytes));
        tables.push((b"CPAL", build_cpal()));
        let bytes = sfnt(&tables);
        let font = Font::new(&bytes, 0).unwrap();
        let colr = Colr::new(font.table(colr::TAG).unwrap()).unwrap();
        let options = crate::PaintOptions::default();
        let colors = Colors::new(&font, &options);
        let mut scratch = V1Stacks::default();
        let inst = font.default_instance();

        let mut p_ref = LogPainter {
            cmds: Vec::new(),
            override_glyph: None,
        };
        let mut p_miss = LogPainter {
            cmds: Vec::new(),
            override_glyph: None,
        };
        let mut p_hit = LogPainter {
            cmds: Vec::new(),
            override_glyph: None,
        };
        assert!(reference_paint(
            inst,
            &colr,
            1,
            &colors,
            true,
            &mut direct(&mut p_ref)
        ));
        assert!(paint(
            inst,
            &colr,
            1,
            Some(&colors),
            &mut scratch,
            true,
            &mut direct(&mut p_miss)
        ));
        assert!(paint(
            inst,
            &colr,
            1,
            Some(&colors),
            &mut scratch,
            true,
            &mut direct(&mut p_hit)
        ));
        assert_eq!(p_ref.cmds, p_miss.cmds);
        assert_eq!(p_ref.cmds, p_hit.cmds);
    }
}
