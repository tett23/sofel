//! A short interpreter for well-formed Type 2 charstrings.
//!
//! FreeType's Adobe engine ([`super::charstring`]) and HarfBuzz read the
//! charstrings that fonts really have the same way and differ in what they
//! make of odd ones. [`Program::run`] reads only charstrings on which they
//! agree: exact operand counts, stems before the first path, no `seac`, no
//! arithmetic. For anything else, and for every error and limit, it stops
//! with `None`, and the caller starts again with the engine's own
//! interpreter, which decides what happens. The sink must therefore not
//! let anything out before the run is over.

#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]
// Operands are counted before they are read, and the stack index is masked.

use super::index::Index;
use crate::be::to_usize;

/// The operand stack. A charstring that needs more is not plain.
pub const STACK: usize = 512;
/// The most nested subroutine calls any engine allows.
const CALLS: usize = 16;
/// `CF2_MAX_HINTS`.
const MAX_HINTS: usize = 96;

/// The numbers of one engine, in 16.16 units.
pub trait Value: Copy + Default + PartialEq {
    /// The weight of one region in `blend`.
    type Weight: Copy;
    /// Whether runs of operands of one byte are read eight at a time. This
    /// is faster where little else is done with the path.
    const RUNS: bool;
    /// An integer operand.
    fn integer(value: i32) -> Self;
    /// A 16.16 operand.
    fn fixed(value: i32) -> Self;
    /// The integer of [`Value::integer`].
    fn to_integer(self) -> i32;
    /// The sum.
    fn plus(self, other: Self) -> Self;
    /// `self` with its `deltas` for each region.
    fn blended(self, weights: &[Self::Weight], deltas: &[Self]) -> Self;
}

/// FreeType's 16.16 numbers.
impl Value for i32 {
    type Weight = i32;
    const RUNS: bool = false;
    #[inline]
    fn integer(value: i32) -> i32 {
        value << 16
    }
    #[inline]
    fn fixed(value: i32) -> i32 {
        value
    }
    #[inline]
    fn to_integer(self) -> i32 {
        self >> 16
    }
    #[inline]
    fn plus(self, other: i32) -> i32 {
        self.wrapping_add(other)
    }
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    fn blended(self, weights: &[i32], deltas: &[i32]) -> i32 {
        let mut sum = self;
        for (&weight, &delta) in weights.iter().zip(deltas) {
            let product = i64::from(weight) * i64::from(delta);
            sum = sum.wrapping_add(((product + 0x8000 + (product >> 63)) >> 16) as i32);
        }
        sum
    }
}

/// HarfBuzz's `double` where nothing varies: exact in 16.16.
impl Value for i64 {
    type Weight = f32;
    const RUNS: bool = true;
    #[inline]
    fn integer(value: i32) -> i64 {
        i64::from(value) << 16
    }
    #[inline]
    fn fixed(value: i32) -> i64 {
        i64::from(value)
    }
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    fn to_integer(self) -> i32 {
        (self >> 16) as i32
    }
    #[inline]
    fn plus(self, other: i64) -> i64 {
        self.wrapping_add(other)
    }
    #[inline]
    fn blended(self, _: &[f32], _: &[i64]) -> i64 {
        self
    }
}

/// HarfBuzz's `double`, times 65536.
impl Value for f64 {
    type Weight = f32;
    const RUNS: bool = true;
    #[inline]
    fn integer(value: i32) -> f64 {
        f64::from(value) * 65_536.0
    }
    #[inline]
    fn fixed(value: i32) -> f64 {
        f64::from(value)
    }
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    fn to_integer(self) -> i32 {
        (self / 65_536.0) as i32
    }
    #[inline]
    fn plus(self, other: f64) -> f64 {
        self + other
    }
    #[inline]
    fn blended(self, weights: &[f32], deltas: &[f64]) -> f64 {
        let mut sum = self;
        for (&weight, &delta) in weights.iter().zip(deltas) {
            sum += f64::from(weight) * delta;
        }
        sum
    }
}

/// Receives the path. Points are in 16.16 units.
pub trait Sink<V> {
    /// `rmoveto` and the like: the contour so far is over.
    fn move_to(&mut self, x: V, y: V);
    /// A line from the current point.
    fn line_to(&mut self, x: V, y: V);
    /// A curve from the current point: x and y of the two control points
    /// and the end.
    fn curve_to(&mut self, points: [V; 6]);
    /// A horizontal line from the current point to `(x, y)`.
    #[inline]
    fn h_line_to(&mut self, x: V, y: V) {
        self.line_to(x, y);
    }
    /// A vertical line from the current point to `(x, y)`.
    #[inline]
    fn v_line_to(&mut self, x: V, y: V) {
        self.line_to(x, y);
    }
}

/// The columns of `blend` for one `vsindex`.
#[derive(Clone, Copy, Debug)]
pub struct Columns<'w, W> {
    /// The number of regions.
    pub regions: usize,
    /// Their weights, or nothing if all are zero.
    pub weights: &'w [W],
}

/// Gives the columns of each `vsindex`.
pub trait Blend<W> {
    /// The columns of `vsindex`; `None` if the engine rejects it.
    fn columns(&self, vsindex: u32) -> Option<Columns<'_, W>>;
}

/// For a font without a Variation Store.
impl<W> Blend<W> for () {
    fn columns(&self, _: u32) -> Option<Columns<'_, W>> {
        None
    }
}

/// The objects of an INDEX whose offsets are in order.
#[derive(Clone, Copy, Debug)]
pub struct Objects<'a> {
    /// From four bytes before the end of the first offset.
    offsets: &'a [u8],
    objects: &'a [u8],
    off_size: u8,
    mask: u32,
    count: u32,
    bias: i32,
}

impl<'a> Objects<'a> {
    /// No objects.
    pub const EMPTY: Objects<'static> = Objects {
        offsets: &[],
        objects: &[],
        off_size: 0,
        mask: 0,
        count: 0,
        bias: 107,
    };

    /// The INDEX in `data` with `count` offsets less one of `off_size`
    /// bytes that start at `offsets_at`. `None` if the object data is
    /// not inside `data`.
    pub(crate) fn new(
        data: &'a [u8],
        offsets_at: usize,
        off_size: usize,
        count: u32,
    ) -> Option<Objects<'a>> {
        if count == 0 {
            return Some(Objects::EMPTY);
        }
        if !(1..=4).contains(&off_size) {
            return None;
        }
        // The count and offSize fields are before the first offset.
        let first = offsets_at.checked_add(off_size)?.checked_sub(4)?;
        let base = to_usize(count)
            .checked_add(1)?
            .checked_mul(off_size)?
            .checked_add(offsets_at)?;
        let mask = u32::MAX >> (32 - 8 * off_size);
        let mut objects = Objects {
            offsets: data.get(first..base)?,
            objects: &[],
            off_size: u8::try_from(off_size).ok()?,
            mask,
            count,
            bias: super::subr_bias(count),
        };
        let len = to_usize(objects.offset(count)?.checked_sub(1)?);
        objects.objects = data.get(base..base.checked_add(len)?)?;
        Some(objects)
    }

    #[inline]
    fn offset(&self, i: u32) -> Option<u32> {
        let at = to_usize(i) * usize::from(self.off_size);
        let &[a, b, c, d] = self.offsets.get(at..at + 4)? else {
            return None;
        };
        Some(u32::from_be_bytes([a, b, c, d]) & self.mask)
    }

    /// Object `i`. `None` also for an offset out of order.
    #[inline(always)]
    pub fn get(&self, i: u32) -> Option<&'a [u8]> {
        if i >= self.count {
            return None;
        }
        let off_size = usize::from(self.off_size);
        let at = to_usize(i) * off_size;
        let window = self.offsets.get(at..at + off_size + 4)?;
        let a = *window.first_chunk::<4>()?;
        let b = *window.last_chunk::<4>()?;
        let start = (u32::from_be_bytes(a) & self.mask).checked_sub(1)?;
        let end = (u32::from_be_bytes(b) & self.mask).checked_sub(1)?;
        self.objects.get(to_usize(start)..to_usize(end))
    }

    /// The subroutine that `callsubr` calls with `operand`.
    #[inline(always)]
    fn subroutine(&self, operand: i32) -> Option<&'a [u8]> {
        self.get(u32::try_from(operand.wrapping_add(self.bias)).ok()?)
    }
}

impl<'a> Index<'a> {
    /// The objects for [`Program`], if the object data is in the data.
    /// FreeType corrects subroutine offsets that are not in order
    /// ([`Index::ft_offsets_sorted`]); these objects do not.
    pub fn objects(&self) -> Option<Objects<'a>> {
        Objects::new(
            self.data,
            self.offsets_at,
            usize::from(self.off_size),
            self.count,
        )
    }
}

/// A charstring with what it needs and the limits of the engine.
#[derive(Clone, Copy)]
pub struct Program<'a, 'w, W> {
    /// The charstring.
    pub charstring: &'a [u8],
    /// The Global Subrs.
    pub global_subrs: Objects<'a>,
    /// The Local Subrs.
    pub local_subrs: Objects<'a>,
    /// Whether it is a CFF2 charstring.
    pub cff2: bool,
    /// Whether the end of the data ends a CFF charstring or subroutine.
    pub implicit_end: bool,
    /// The operand stack size.
    pub max_stack: usize,
    /// The most nested subroutines.
    pub max_calls: usize,
    /// The most bytes to read, subroutines counted for each call.
    pub max_bytes: usize,
    /// The first `vsindex`.
    pub vsindex: u32,
    /// The columns of `blend`.
    pub blend: &'w dyn Blend<W>,
}

/// What a run gives besides the path.
#[derive(Clone, Copy, Debug)]
pub struct Finished<V> {
    /// The width operand, to add to `nominalWidthX`.
    pub width: Option<V>,
    /// The stems.
    pub stems: usize,
    /// Whether a CFF charstring ended without `endchar`.
    pub implicit_end: bool,
}

#[inline]
fn width_operand<V: Value>(args: &[V], operands: usize) -> Option<V> {
    if args.len() > operands {
        args.first().copied()
    } else {
        None
    }
}

/// The number of bytes before the first that is not an operand of one byte
/// (32 to 246).
#[inline]
fn small_operands(bytes: [u8; 8]) -> usize {
    const ONES: u64 = 0x0101_0101_0101_0101;
    const HIGH: u64 = 0x80 * ONES;
    let word = u64::from_le_bytes(bytes);
    let low = word & !HIGH;
    // The high bit of each byte: at least 32, at least 247.
    let from_32 = (low + (0x80 - 32) * ONES) | word;
    let from_247 = (low + (0x80 - (247 - 128)) * ONES) & word;
    let others = (!from_32 | from_247) & HIGH;
    to_usize(others.trailing_zeros()) / 8
}

impl<W: Copy> Program<'_, '_, W> {
    /// Interprets the charstring if it is plain. After `None` the sink has
    /// got a part of the path. `stack` can hold anything; a charstring that
    /// needs more is not plain.
    #[inline]
    pub fn run<V: Value<Weight = W>, S: Sink<V>, const N: usize>(
        &self,
        stack: &mut [V; N],
        sink: &mut S,
    ) -> Option<Finished<V>> {
        if self.cff2 {
            self.run_mode::<V, S, N, true>(stack, sink)
        } else {
            self.run_mode::<V, S, N, false>(stack, sink)
        }
    }

    #[inline(never)]
    #[allow(clippy::too_many_lines)]
    fn run_mode<V: Value<Weight = W>, S: Sink<V>, const N: usize, const CFF2: bool>(
        &self,
        stack: &mut [V; N],
        sink: &mut S,
    ) -> Option<Finished<V>> {
        let max_stack = self.max_stack.min(N);
        let stack = &mut stack[..max_stack];
        let max_calls = self.max_calls.min(CALLS);
        let mut calls: [&[u8]; CALLS] = [&[]; CALLS];
        let mut returns_mask = 0u16;
        let mut depth = 0usize;
        let mut data = self.charstring;
        let mut returns = false;
        let mut bytes = self.max_bytes.checked_sub(data.len())?;
        let mut len = 0usize;
        // The operands from here are integers.
        let mut integers = 0usize;
        let (mut x, mut y) = (V::default(), V::default());
        let mut width = None;
        let mut have_width = CFF2;
        let mut stems = 0usize;
        // No more stems: a path or a mask came.
        let mut stems_done = false;
        let mut implicit_end = false;
        let mut vsindex = self.vsindex;
        let mut vsindex_set = false;
        let mut columns: Option<Columns<'_, W>> = None;
        'dispatch: loop {
            let mut op = loop {
                if let Some((&b, rest)) = data.split_first() {
                    data = rest;
                    break b;
                }
                if !(returns || CFF2 || self.implicit_end) {
                    return None;
                }
                if depth == 0 {
                    if !CFF2 {
                        implicit_end = true;
                        if len > 1 {
                            return None;
                        }
                        if !have_width {
                            width = width_operand(stack.get(..len)?, 0);
                        }
                    }
                    return Some(Finished {
                        width,
                        stems,
                        implicit_end,
                    });
                }
                depth -= 1;
                let slot = depth & (CALLS - 1);
                data = calls[slot];
                returns = (returns_mask & (1u16 << slot)) != 0;
            };
            if op >= 32 {
                loop {
                    let value = if op <= 246 {
                        if V::RUNS
                            && data.len() >= 8
                            && max_stack.saturating_sub(len) >= 9
                            && let Some(&b1) = data.first()
                            && (32..=246).contains(&b1)
                        {
                            let bytes = *data.first_chunk::<8>()?;
                            let more = small_operands(bytes);
                            let slots = stack[len..].first_chunk_mut::<9>()?;
                            let [first, slots @ ..] = slots;
                            *first = V::integer(i32::from(op) - 139);
                            *slots = bytes.map(|b| V::integer(i32::from(b) - 139));
                            len += 1 + more;
                            data = data.get(more..)?;
                            let Some((&next, after)) = data.split_first() else {
                                continue 'dispatch;
                            };
                            data = after;
                            if next >= 32 {
                                op = next;
                                continue;
                            }
                            op = next;
                            break;
                        }
                        V::integer(i32::from(op) - 139)
                    } else if op != 255 {
                        let (&low, rest) = data.split_first()?;
                        data = rest;
                        let magnitude = ((i32::from(op) - 247) & 3) * 256 + i32::from(low) + 108;
                        let sign = -i32::from(op >= 251);
                        V::integer((magnitude ^ sign) - sign)
                    } else {
                        let (&number, rest) = data.split_first_chunk::<4>()?;
                        data = rest;
                        integers = len + 1;
                        V::fixed(i32::from_be_bytes(number))
                    };
                    let slot = stack.get_mut(len)?;
                    *slot = value;
                    len += 1;
                    let Some((&next, after)) = data.split_first() else {
                        continue 'dispatch;
                    };
                    data = after;
                    if next >= 32 {
                        op = next;
                        continue;
                    }
                    op = next;
                    break;
                }
            }
            let args = stack.get(..len)?;
            match op {
                // 3-byte integer operand (`28`).
                28 => {
                    let (&[a, b], rest) = data.split_first_chunk::<2>()?;
                    data = rest;
                    let slot = stack.get_mut(len)?;
                    *slot = V::integer(i32::from(i16::from_be_bytes([a, b])));
                    len += 1;
                    continue 'dispatch;
                }
                // callsubr, callgsubr
                10 | 29 => {
                    if len <= integers || depth >= max_calls {
                        return None;
                    }
                    len -= 1;
                    let operand = args[len].to_integer();
                    let objects = if op == 29 {
                        &self.global_subrs
                    } else {
                        &self.local_subrs
                    };
                    let subr = objects.subroutine(operand)?;
                    bytes = bytes.checked_sub(subr.len() + 1)?;
                    let slot = depth & (CALLS - 1);
                    calls[slot] = data;
                    if returns {
                        returns_mask |= 1u16 << slot;
                    } else {
                        returns_mask &= !(1u16 << slot);
                    }
                    depth += 1;
                    // A `return` at the end is taken with the end. If the byte
                    // was a part of something else, that is not whole now and
                    // the charstring is not plain.
                    (data, returns) = match subr.split_last() {
                        Some((&11, before)) if !CFF2 => (before, true),
                        _ => (subr, false),
                    };
                    continue;
                }
                // return
                11 if !CFF2 => {
                    depth = depth.checked_sub(1)?;
                    let slot = depth & (CALLS - 1);
                    data = calls[slot];
                    returns = (returns_mask & (1u16 << slot)) != 0;
                    continue;
                }
                // endchar
                14 if !CFF2 => {
                    if len > 1 {
                        return None;
                    }
                    if !have_width {
                        width = width_operand(args, 0);
                    }
                    break;
                }
                // rrcurveto
                8 => {
                    for &curve in args.as_chunks::<6>().0 {
                        (x, y) = relative_curve_6(curve, x, y, sink);
                    }
                }
                // vhcurveto, hvcurveto
                30 | 31 => {
                    if len & 2 != 0 || len < 4 {
                        return None;
                    }
                    let last = if len & 1 == 1 {
                        args[len - 1]
                    } else {
                        V::default()
                    };
                    let mut horizontal = op == 31;
                    let (&last_curve, head_curves) = args.as_chunks::<4>().0.split_last()?;
                    for &curve in head_curves {
                        (x, y) = hv_curve(horizontal, curve, V::default(), x, y, sink);
                        horizontal = !horizontal;
                    }
                    (x, y) = hv_curve(horizontal, last_curve, last, x, y, sink);
                }
                // vvcurveto, hhcurveto
                26 | 27 => {
                    if len & 2 != 0 || len < 4 {
                        return None;
                    }
                    let (cross, curves) = args.split_at(len & 1);
                    let mut cross = cross.first().copied().unwrap_or_default();
                    for &[a, b, c, d] in curves.as_chunks::<4>().0 {
                        if op == 26 {
                            let x1 = x.plus(cross);
                            let y1 = y.plus(a);
                            let x2 = x1.plus(b);
                            let y2 = y1.plus(c);
                            sink.curve_to([x1, y1, x2, y2, x2, y2.plus(d)]);
                            (x, y) = (x2, y2.plus(d));
                        } else {
                            let x1 = x.plus(a);
                            let y1 = y.plus(cross);
                            let x2 = x1.plus(b);
                            let y2 = y1.plus(c);
                            sink.curve_to([x1, y1, x2, y2, x2.plus(d), y2]);
                            (x, y) = (x2.plus(d), y2);
                        }
                        cross = V::default();
                    }
                }
                // hlineto
                6 => {
                    let (pairs, rem) = args.as_chunks::<2>();
                    for &[dx, dy] in pairs {
                        x = x.plus(dx);
                        sink.h_line_to(x, y);
                        y = y.plus(dy);
                        sink.v_line_to(x, y);
                    }
                    if let Some(&dx) = rem.first() {
                        x = x.plus(dx);
                        sink.h_line_to(x, y);
                    }
                }
                // vlineto
                7 => {
                    let (pairs, rem) = args.as_chunks::<2>();
                    for &[dy, dx] in pairs {
                        y = y.plus(dy);
                        sink.v_line_to(x, y);
                        x = x.plus(dx);
                        sink.h_line_to(x, y);
                    }
                    if let Some(&dy) = rem.first() {
                        y = y.plus(dy);
                        sink.v_line_to(x, y);
                    }
                }
                // rlineto
                5 => {
                    if len & 1 != 0 {
                        return None;
                    }
                    (x, y) = lines(args, x, y, sink);
                }
                // rcurveline
                24 => {
                    if len < 8 || len % 6 != 2 {
                        return None;
                    }
                    let (curves, line) = args.split_at(len - 2);
                    for &curve in curves.as_chunks::<6>().0 {
                        (x, y) = relative_curve_6(curve, x, y, sink);
                    }
                    (x, y) = lines(line, x, y, sink);
                }
                // rlinecurve
                25 => {
                    if len < 8 || len & 1 != 0 {
                        return None;
                    }
                    let (before, curve) = args.split_at(len - 6);
                    (x, y) = lines(before, x, y, sink);
                    (x, y) = relative_curve(curve, x, y, sink)?;
                }
                // rmoveto, hmoveto, vmoveto
                21 | 22 | 4 => {
                    let operands = if op == 21 { 2 } else { 1 };
                    if len < operands || stems > MAX_HINTS {
                        return None;
                    }
                    if !have_width {
                        width = width_operand(args, operands);
                        have_width = true;
                    }
                    stems_done = true;
                    let top = args[len - 1];
                    match op {
                        21 => {
                            x = x.plus(args[len - 2]);
                            y = y.plus(top);
                        }
                        22 => x = x.plus(top),
                        _ => y = y.plus(top),
                    }
                    sink.move_to(x, y);
                }
                // hstem, vstem, hstemhm, vstemhm, hintmask, cntrmask
                1 | 3 | 18 | 23 | 19 | 20 => {
                    if stems_done && (len > 1 || op != 19 && op != 20) {
                        return None;
                    }
                    if len & 1 == 1 && !have_width {
                        width = args.first().copied();
                    }
                    have_width = true;
                    stems += len / 2;
                    if stems > MAX_HINTS {
                        return None;
                    }
                    if op == 19 || op == 20 {
                        stems_done = true;
                        data = data.get(stems.div_ceil(8)..)?;
                    }
                }
                // vsindex
                15 if CFF2 => {
                    if columns.is_some() || vsindex_set || len <= integers {
                        return None;
                    }
                    vsindex = u32::try_from(args[len - 1].to_integer()).ok()?;
                    vsindex_set = true;
                }
                // blend
                16 if CFF2 => {
                    if len <= integers {
                        return None;
                    }
                    let Columns { regions, weights } = match columns {
                        Some(columns) => columns,
                        None => *columns.insert(self.blend.columns(vsindex)?),
                    };
                    let values = usize::try_from(args[len - 1].to_integer()).ok()?;
                    len -= 1;
                    let start = len.checked_sub(values.checked_mul(regions + 1)?)?;
                    if !weights.is_empty() {
                        let (values, deltas) =
                            stack.get_mut(start..len)?.split_at_mut_checked(values)?;
                        for (value, deltas) in values.iter_mut().zip(deltas.chunks_exact(regions)) {
                            *value = value.blended(weights, deltas);
                        }
                    }
                    len = start + values;
                    integers = len;
                    continue;
                }
                12 => {
                    let (&op, rest) = data.split_first()?;
                    data = rest;
                    (x, y) = flex(op, args, x, y, sink)?;
                }
                _ => return None,
            }
            len = 0;
            integers = 0;
        }
        Some(Finished {
            width,
            stems,
            implicit_end,
        })
    }
}

#[inline(always)]
fn lines<V: Value, S: Sink<V>>(args: &[V], mut x: V, mut y: V, sink: &mut S) -> (V, V) {
    for &[dx, dy] in args.as_chunks::<2>().0 {
        x = x.plus(dx);
        y = y.plus(dy);
        sink.line_to(x, y);
    }
    (x, y)
}

/// The curve of six relative operands.
#[inline(always)]
fn relative_curve_6<V: Value, S: Sink<V>>(
    [a, b, c, d, e, f]: [V; 6],
    x: V,
    y: V,
    sink: &mut S,
) -> (V, V) {
    let (x1, y1) = (x.plus(a), y.plus(b));
    let (x2, y2) = (x1.plus(c), y1.plus(d));
    let (x3, y3) = (x2.plus(e), y2.plus(f));
    sink.curve_to([x1, y1, x2, y2, x3, y3]);
    (x3, y3)
}

/// The curve of `vhcurveto` or `hvcurveto`.
#[inline(always)]
fn hv_curve<V: Value, S: Sink<V>>(
    horizontal: bool,
    [a, b, c, d]: [V; 4],
    last: V,
    x: V,
    y: V,
    sink: &mut S,
) -> (V, V) {
    if horizontal {
        let x1 = x.plus(a);
        let x2 = x1.plus(b);
        let y2 = y.plus(c);
        let end = (x2.plus(last), y2.plus(d));
        sink.curve_to([x1, y, x2, y2, end.0, end.1]);
        end
    } else {
        let y1 = y.plus(a);
        let x2 = x.plus(b);
        let y2 = y1.plus(c);
        let end = (x2.plus(d), y2.plus(last));
        sink.curve_to([x, y1, x2, y2, end.0, end.1]);
        end
    }
}

/// The curve of six relative operands. `None` for another number.
#[inline(always)]
fn relative_curve<V: Value, S: Sink<V>>(curve: &[V], x: V, y: V, sink: &mut S) -> Option<(V, V)> {
    let &[a, b, c, d, e, f] = curve else {
        return None;
    };
    Some(relative_curve_6([a, b, c, d, e, f], x, y, sink))
}

/// `hflex`, `flex` and `hflex1`; no other two-byte operator is plain.
fn flex<V: Value, S: Sink<V>>(op: u8, args: &[V], x: V, y: V, sink: &mut S) -> Option<(V, V)> {
    let zero = V::default();
    // The deltas of six points; the last y of the first and third is that
    // of the start.
    let (deltas, level) = match (op, args) {
        (34, &[a, b, c, d, e, f, g]) => ([a, zero, b, c, d, zero, e, zero, f, zero, g, zero], true),
        (35, &[a, b, c, d, e, f, g, h, i, j, k, l, _]) => {
            ([a, b, c, d, e, f, g, h, i, j, k, l], false)
        }
        (36, &[a, b, c, d, e, f, g, h, i]) => ([a, b, c, d, e, zero, f, zero, g, h, i, zero], true),
        _ => return None,
    };
    let mut points = [zero; 12];
    let (mut px, mut py) = (x, y);
    for (point, delta) in points
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(deltas.as_chunks::<2>().0)
    {
        px = px.plus(delta[0]);
        py = py.plus(delta[1]);
        point[0] = px;
        point[1] = py;
    }
    if level {
        points[11] = y;
        if op == 34 {
            points[9] = y;
        }
    }
    let [a, b, c, d, e, f, g, h, i, j, k, l] = points;
    sink.curve_to([a, b, c, d, e, f]);
    sink.curve_to([g, h, i, j, k, l]);
    Some((k, l))
}
