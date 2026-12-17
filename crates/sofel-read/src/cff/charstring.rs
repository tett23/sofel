//! Type 2 charstrings: the lexer, and FreeType's charstring decoder with
//! and without hinting.
//!
//! The decoder is a port of FreeType 2.15.0's Adobe engine
//! (`cf2_interpT2CharString` in `src/psaux/psintrp.c`, `cf2_glyphpath_*`
//! in `src/psaux/pshints.c`, `src/psaux/psstack.c`). Stem darkening is
//! selected by the caller's [`super::Hinting`]. It keeps the operand stack with
//! its number types, the subroutine stack, the width, the stem hints and
//! hint masks (without hinting they still decide errors and which
//! zero-length lines are kept), flex, seac, the arithmetic operators,
//! CFF2 `blend` and `vsindex`, and the glyph path, which drops
//! zero-length lines and maps points to device space through the hint
//! maps and blue zones of [`super::Hinting`] ([`decode_hinted`], sofel
//! ADR 0064).
//! Copyright 2007-2014 Adobe Systems Incorporated, and Copyright (C)
//! 1996-2026 by David Turner, Robert Wilhelm, and Werner Lemberg. Used
//! under the FreeType License (FTL) with the Adobe patent license; see
//! THIRD_PARTY_NOTICES.md.

use super::dict::BlendWeights;
pub use super::hint::HintMapSnapshot;
use super::hint::{self, HintMap, HintMask, Hinting, MAX_EDGES, StemHint, Stems};
use super::{Charset, Index, STANDARD_ENCODING, Version, ft};
use crate::be;

/// One token of a charstring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharStringToken {
    /// An integer (bytes 28 and 32 to 254).
    Integer(i32),
    /// A 16.16 number (byte 255).
    Fixed(i32),
    /// An operator: the byte for one-byte operators, `0x0C00 | b` for
    /// the two-byte operators `12 b`.
    Operator(u16),
}

/// The tokens of a charstring. The bytes after `hintmask` and `cntrmask`
/// depend on the stem count, which the lexer does not know: the caller
/// skips them with [`CharStringTokens::skip`].
#[derive(Clone, Debug)]
pub struct CharStringTokens<'a> {
    data: &'a [u8],
    pos: usize,
    version: Version,
}

impl<'a> CharStringTokens<'a> {
    /// The tokens of `data`, a charstring of `version`.
    pub fn new(data: &'a [u8], version: Version) -> CharStringTokens<'a> {
        CharStringTokens {
            data,
            pos: 0,
            version,
        }
    }

    /// The version.
    pub fn version(&self) -> Version {
        self.version
    }

    /// The position of the next token.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Whether every byte has been read.
    #[inline]
    pub fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    /// Skips `n` bytes. `None`, without moving, when fewer are left.
    #[inline]
    pub fn skip(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = be::slice_at(self.data, self.pos, n)?;
        self.pos = self.pos.saturating_add(n);
        Some(s)
    }

    /// The next token, or `Err` with its position when it is cut by the
    /// end of the data. `None` at the end.
    #[inline]
    pub fn next_token(&mut self) -> Option<Result<CharStringToken, usize>> {
        let at = self.pos;
        let tail = self.data.get(at..)?;
        let (&b, rest) = tail.split_first()?;
        let (token, len) = match b {
            32..=246 => (CharStringToken::Integer(i32::from(b).wrapping_sub(139)), 1),
            247..=250 => match rest.first() {
                Some(&x) => (
                    CharStringToken::Integer(
                        i32::from(b)
                            .wrapping_sub(247)
                            .wrapping_mul(256)
                            .wrapping_add(i32::from(x))
                            .wrapping_add(108),
                    ),
                    2,
                ),
                None => return Some(Err(at)),
            },
            251..=254 => match rest.first() {
                Some(&x) => (
                    CharStringToken::Integer(
                        i32::from(b)
                            .wrapping_sub(251)
                            .wrapping_mul(-256)
                            .wrapping_sub(i32::from(x))
                            .wrapping_sub(108),
                    ),
                    2,
                ),
                None => return Some(Err(at)),
            },
            28 => match rest.first_chunk::<2>() {
                Some(&[x, y]) => (
                    CharStringToken::Integer(i32::from(i16::from_be_bytes([x, y]))),
                    3,
                ),
                None => return Some(Err(at)),
            },
            255 => match rest.first_chunk::<4>() {
                Some(&bytes) => (CharStringToken::Fixed(i32::from_be_bytes(bytes)), 5),
                None => return Some(Err(at)),
            },
            12 => match rest.first() {
                Some(&x) => (CharStringToken::Operator(0x0C00 | u16::from(x)), 2),
                None => return Some(Err(at)),
            },
            _ => (CharStringToken::Operator(u16::from(b)), 1),
        };
        self.pos = at.wrapping_add(len);
        Some(Ok(token))
    }
}

/// Why a charstring cannot be decoded. FreeType fails the glyph for
/// each of them (with codes ADR 0021 does not compare).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharStringErrorKind {
    /// More operands than the stack holds.
    StackOverflow,
    /// An operator without the operands it needs, or an operand read
    /// beyond the stack.
    StackUnderflow,
    /// A 16.16 number where an integer is needed (`cf2_stack_popInt`).
    TypeMismatch,
    /// A number, an operator or mask bytes cut by the end of the data.
    Truncated,
    /// A subroutine number outside its INDEX.
    SubroutineOutOfRange,
    /// Subroutines nested deeper than 16.
    SubroutineTooDeep,
    /// `return` outside a subroutine.
    ReturnOutsideSubroutine,
    /// More than 96 stem hints.
    TooManyHints,
    /// `seac` inside a `seac` component.
    NestedSeac,
    /// A `seac` code with no glyph in the standard encoding and charset.
    SeacComponentMissing,
    /// CFF2 `vsindex` after `blend`.
    VsindexAfterBlend,
    /// CFF2 `vsindex` outside the Variation Store, or a blend vector that
    /// cannot be built.
    VsindexOutOfRange,
    /// CFF2 `blend` in a font without a Variation Store.
    BlendWithoutStore,
    /// More than 20,000,000 operators.
    InstructionLimit,
    /// The sink refused more of the outline ([`PathSink::failed`]): FreeType's
    /// glyph loader holds no more points or contours (root ADR 0179).
    OutlineLimit,
}

/// A decoding error and where it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CharStringError {
    /// What failed.
    pub kind: CharStringErrorKind,
    /// The position in the charstring or subroutine being run.
    pub position: usize,
    /// The subroutine depth there: 0 for the glyph's charstring.
    pub depth: u8,
}

/// Where the decoder sends the outline: FreeType's builder callbacks
/// (`cf2_builder_moveTo`, `lineTo` and `cubeTo`), with points in
/// FreeType's device space (16.16 times the decoder's scale).
pub trait PathSink {
    /// Whether the decoder needs to accumulate glyph path geometry and
    /// contour winding momentum. Validation-only sinks such as
    /// [`NullSink`] set this to `false` so geometry calculations and
    /// sink callbacks are omitted at compile time (ADR 0252).
    const COLLECT_GEOMETRY: bool = true;

    /// A new contour starts; the open one, if any, is closed.
    fn move_to(&mut self);
    /// A line from `from` (the current point) to `to`.
    fn line_to(&mut self, from: (i32, i32), to: (i32, i32));
    /// A cubic curve from `from` (the current point).
    fn cubic_to(&mut self, from: (i32, i32), c1: (i32, i32), c2: (i32, i32), to: (i32, i32));
    /// Whether the sink refused part of the outline. The decoder then stops
    /// before the next operator or operand with
    /// [`CharStringErrorKind::OutlineLimit`], as `cf2_interpT2CharString`
    /// checks its error once per loop (root ADR 0179).
    fn failed(&self) -> bool {
        false
    }
}

/// A sink that drops everything (for validation).
#[derive(Clone, Copy, Debug, Default)]
pub struct NullSink;

impl PathSink for NullSink {
    const COLLECT_GEOMETRY: bool = false;
    fn move_to(&mut self) {}
    fn line_to(&mut self, _: (i32, i32), _: (i32, i32)) {}
    fn cubic_to(&mut self, _: (i32, i32), _: (i32, i32), _: (i32, i32), _: (i32, i32)) {}
}

/// What the decoder needs besides the charstring: FreeType's decoder
/// fields for one glyph.
#[derive(Clone, Copy)]
pub struct Context<'a> {
    /// CFF or CFF2.
    pub version: Version,
    /// The CharStrings INDEX, for `seac` components.
    pub char_strings: Index<'a>,
    /// The charset, for `seac` components (CFF).
    pub charset: Option<Charset<'a>>,
    /// The Global Subrs INDEX.
    pub global_subrs: Index<'a>,
    /// [`Index::ft_offsets_sorted`] of the Global Subrs INDEX.
    pub global_subrs_sorted: bool,
    /// The Local Subrs INDEX of the glyph's Private DICT (empty if none).
    pub local_subrs: Index<'a>,
    /// [`Index::ft_offsets_sorted`] of the Local Subrs INDEX.
    pub local_subrs_sorted: bool,
    /// `CharstringType` of the Top DICT: 1 makes the subroutine bias 0.
    pub charstring_type: i32,
    /// `defaultWidthX`.
    pub default_width_x: i64,
    /// `nominalWidthX`.
    pub nominal_width_x: i64,
    /// The operand stack size of CFF2 (`maxstack`); CFF uses 48.
    pub max_stack: u32,
    /// Whether the Variation Store has ItemVariationData (FreeType's
    /// `hasVariations`); `blend` fails without.
    pub has_variations: bool,
    /// `vsindex` of the Private DICT.
    pub vsindex: u32,
    /// The weights of `blend`.
    pub blend: &'a dyn BlendWeights,
    /// The first state of `random`.
    pub random_seed: u32,
    /// The scale from character space to device space (`0x400` for
    /// FreeType without hinting).
    pub scale: i32,
}

impl core::fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Context")
            .field("version", &self.version)
            .field("max_stack", &self.max_stack)
            .finish_non_exhaustive()
    }
}

/// The largest operand stack (CFF2 `maxstack`).
pub const MAX_STACK: usize = 513;
/// FreeType's `CF2_MAX_SUBR`.
pub(super) const MAX_SUBR: usize = 16;
/// `CF2_MAX_HINTS`.
pub(super) const MAX_HINTS: usize = hint::MAX_HINTS;
/// `CF2_STORAGE_SIZE`.
pub(super) const STORAGE_SIZE: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Number {
    Int(i32),
    Fixed(i32),
}

impl Number {
    fn real(self) -> i32 {
        match self {
            Number::Int(i) => int_to_fixed(i),
            Number::Fixed(f) => f,
        }
    }
}

fn int_to_fixed(i: i32) -> i32 {
    (i.cast_unsigned() << 16).cast_signed()
}

fn add(a: i32, b: i32) -> i32 {
    a.wrapping_add(b)
}

fn sub(a: i32, b: i32) -> i32 {
    a.wrapping_sub(b)
}

fn mul_fix(a: i32, b: i32) -> i32 {
    ft::to_i32(ft::mul_fix(i64::from(a), i64::from(b)))
}

/// The work area of the decoder: the operand stack, the subroutine
/// stack, the storage and the glyph path. The caller owns it and may
/// reuse it; each decode resets it. The stems and hint maps of hinting
/// are in [`HintWork`], which only [`decode_hinted`] needs.
#[derive(Clone, Debug)]
pub struct Work {
    stack: [Number; MAX_STACK],
    len: usize,
    storage: [i32; STORAGE_SIZE],
    stem_count: usize,
    winding_momentum: i32,
    path: GlyphPath,
    random: u32,
    used_blend: bool,
    vsindex: u32,
    unknown: Option<(usize, u16)>,
    implicit_end: bool,
    ran_random: bool,
}

impl Work {
    /// Whether the last decode ran `random` (ADR 0082).
    pub fn ran_random(&self) -> bool {
        self.ran_random
    }

    /// Number of horizontal and vertical stems seen in the last decode.
    pub fn hint_stem_count(&self) -> usize {
        self.stem_count
    }

    /// FreeType's accumulated contour winding momentum for the last decode.
    pub fn winding_momentum(&self) -> i32 {
        self.winding_momentum
    }

    /// The first operator of the last decode that is reserved or belongs
    /// to the other version, with its position.
    pub fn unknown_operator(&self) -> Option<(usize, u16)> {
        self.unknown
    }

    /// Whether the last decoded CFF charstring ended without `endchar`.
    pub fn ended_without_endchar(&self) -> bool {
        self.implicit_end
    }
}

impl Default for Work {
    fn default() -> Work {
        Work {
            stack: [Number::Int(0); MAX_STACK],
            len: 0,
            storage: [0; STORAGE_SIZE],
            stem_count: 0,
            winding_momentum: 0,
            path: GlyphPath::default(),
            random: 0,
            used_blend: false,
            vsindex: 0,
            unknown: None,
            implicit_end: false,
            ran_random: false,
        }
    }
}

/// The stem hints and the hint mask of one charstring: the horizontal
/// stems (the first `S`; more fail when a map is built), the counts, and
/// `hintMask`. Without hinting `S` is 0 and only the counts are kept.
#[derive(Clone, Copy, Debug)]
struct HintState<const S: usize> {
    h_stems: usize,
    v_stems: usize,
    h: [StemHint; S],
    mask: HintMask,
}

impl<const S: usize> Default for HintState<S> {
    fn default() -> HintState<S> {
        HintState {
            h_stems: 0,
            v_stems: 0,
            h: [StemHint::default(); S],
            mask: HintMask::default(),
        }
    }
}

impl<const S: usize> HintState<S> {
    fn total(&self) -> usize {
        self.h_stems.saturating_add(self.v_stems)
    }
}

/// The hint counts and mask validity FreeType keeps without hinting,
/// for the interval check of `random` (ADR 0082): they decide errors and
/// whether a zero-length line starts a new hint map. The decoder keeps
/// [`HintState`].
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hints {
    pub(super) h_stems: usize,
    pub(super) v_stems: usize,
    pub(super) mask_valid: bool,
    pub(super) mask_new: bool,
    mask_bits: usize,
    pub(super) initial_map_valid: bool,
}

impl Hints {
    pub(super) fn total(&self) -> usize {
        self.h_stems.saturating_add(self.v_stems)
    }

    /// `cf2_hintmask_setCounts`.
    pub(super) fn set_counts(&mut self, bits: usize) -> Result<(), CharStringErrorKind> {
        if bits > MAX_HINTS {
            return Err(CharStringErrorKind::TooManyHints);
        }
        self.mask_bits = bits;
        self.mask_valid = true;
        self.mask_new = true;
        Ok(())
    }

    /// `cf2_hintmap_build` for the glyph path's hint map; returns whether
    /// the map became valid.
    pub(super) fn build(&mut self) -> Result<bool, CharStringErrorKind> {
        if !self.initial_map_valid {
            if self.total() > MAX_HINTS {
                return Err(CharStringErrorKind::TooManyHints);
            }
            self.initial_map_valid = true;
        }
        if !self.mask_valid {
            self.set_counts(self.total())?;
        }
        if self.h_stems > self.mask_bits {
            return Ok(false);
        }
        self.mask_new = false;
        Ok(true)
    }
}

/// The glyph path's hint maps: the current one, the one in force at the
/// start of the contour, and the initial one of the captured hints.
#[derive(Clone, Copy, Debug)]
struct Maps<const N: usize> {
    map: HintMap<N>,
    first: HintMap<N>,
    initial: HintMap<N>,
}

impl<const N: usize> Maps<N> {
    fn new(scale: i32) -> Maps<N> {
        Maps {
            map: HintMap::new(scale),
            first: HintMap::new(scale),
            initial: HintMap::new(scale),
        }
    }

    fn reset(&mut self, scale: i32) {
        self.map.reset(scale);
        self.first.reset(scale);
        self.initial.reset(scale);
    }
}

/// The stems and hint maps of hinting (FreeType's `hStemHintArray` and
/// the glyph path's three hint maps), for [`decode_hinted`]. It is large
/// (about 14 KB); the caller keeps it, as [`Work`], and may reuse it.
#[derive(Clone, Debug)]
pub struct HintWork {
    hints: HintState<MAX_HINTS>,
    maps: Maps<MAX_EDGES>,
}

impl Default for HintWork {
    fn default() -> HintWork {
        HintWork {
            hints: HintState::default(),
            maps: Maps::new(0),
        }
    }
}

/// Which hint map maps a point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Which {
    Current,
    First,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Elem {
    #[default]
    Line,
    Cube,
}

/// `CF2_GlyphPathRec`; the hint maps are in [`Maps`].
#[derive(Clone, Copy, Debug, Default)]
struct GlyphPath {
    move_pending: bool,
    open: bool,
    closing: bool,
    queued: bool,
    origin_y: i32,
    current: (i32, i32),
    start: (i32, i32),
    current_ds: (i32, i32),
    prev: Elem,
    prev_p: [(i32, i32); 4],
    start0: (i32, i32),
    start1: (i32, i32),
}

/// One un-darkened path operation captured during the first pass of a
/// darkened charstring decode for single-pass reverse-winding replay (ADR 0254).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RecordedPathOp {
    /// Start a new contour at `(x, y)` under `map_id`.
    MoveTo {
        /// Character-space x coordinate.
        x: i32,
        /// Character-space y coordinate.
        y: i32,
        /// Snapshot index returned by [`DarkeningRecorder::record_map`].
        map_id: u32,
    },
    /// Straight segment to `(x, y)`, switching to `map_id` afterwards.
    LineTo {
        /// Character-space target x coordinate.
        x: i32,
        /// Character-space target y coordinate.
        y: i32,
        /// Snapshot index active after this segment.
        map_id: u32,
    },
    /// Cubic Bézier segment to `to`, switching to `map_id` afterwards.
    CurveTo {
        /// First control point in character space.
        c1: (i32, i32),
        /// Second control point in character space.
        c2: (i32, i32),
        /// End point in character space.
        to: (i32, i32),
        /// Snapshot index active after this segment.
        map_id: u32,
    },
    /// Close the currently open contour.
    CloseOpenPath,
}

/// Sink for capturing hint map snapshots and path operations during
/// [`decode_hinted_recorded`] (ADR 0254).
pub trait DarkeningRecorder {
    /// Store `map` (or deduplicate against previous snapshots) and return its id.
    fn record_map(&mut self, map: &HintMapSnapshot) -> u32;
    /// Append one path operation.
    fn record_op(&mut self, op: RecordedPathOp);
}

trait Recorder {
    const RECORDING: bool;
    fn record_map(&mut self, map: &HintMapSnapshot) -> u32;
    fn record_op(&mut self, op: RecordedPathOp);
}

struct NoRecorder;

impl Recorder for NoRecorder {
    const RECORDING: bool = false;
    #[inline]
    fn record_map(&mut self, _: &HintMapSnapshot) -> u32 {
        0
    }
    #[inline]
    fn record_op(&mut self, _: RecordedPathOp) {}
}

struct BorrowedRecorder<'a, R: DarkeningRecorder + ?Sized>(&'a mut R);

impl<R: DarkeningRecorder + ?Sized> Recorder for BorrowedRecorder<'_, R> {
    const RECORDING: bool = true;
    #[inline]
    fn record_map(&mut self, map: &HintMapSnapshot) -> u32 {
        self.0.record_map(map)
    }
    #[inline]
    fn record_op(&mut self, op: RecordedPathOp) {
        self.0.record_op(op);
    }
}

struct Run<'s, 'c, P: PathSink + ?Sized, R: Recorder, const S: usize, const N: usize> {
    ctx: &'s Context<'c>,
    hinting: Option<&'s Hinting>,
    work: &'s mut Work,
    hints: &'s mut HintState<S>,
    maps: &'s mut Maps<N>,
    sink: &'s mut P,
    recorder: R,
    current_map_id: Option<u32>,
    max_stack: usize,
}

type Step<T> = Result<T, CharStringErrorKind>;

fn add_winding_momentum(winding_momentum: &mut i32, from: (i32, i32), to: (i32, i32)) {
    let dx = to.0.wrapping_sub(from.0);
    let dy = to.1.wrapping_sub(from.1);
    let term_x = (from.0 >> 16).wrapping_mul(dy >> 16);
    let term_y = (from.1 >> 16).wrapping_mul(dx >> 16);
    *winding_momentum = winding_momentum.wrapping_add(term_x.wrapping_sub(term_y));
}

/// `cf2_glyphpath_computeOffset` and its winding momentum.
fn darkening_offset(
    hinting: Option<&Hinting>,
    winding_momentum: &mut i32,
    from: (i32, i32),
    to: (i32, i32),
) -> (i32, i32) {
    let Some(&hinting) = hinting else {
        return (0, 0);
    };
    let (x, y) = hinting.darkening();
    if x == 0 && y == 0 {
        return (0, 0);
    }
    add_winding_momentum(winding_momentum, from, to);
    let mut dx = to.0.wrapping_sub(from.0);
    let mut dy = to.1.wrapping_sub(from.1);
    if hinting.reverse_winding() {
        dx = dx.wrapping_neg();
        dy = dy.wrapping_neg();
    }
    let mx = |factor: i32| mul_fix(factor, x);
    let my = |factor: i32| mul_fix(factor, y);
    if dx >= 0 {
        if dy >= 0 {
            if dx > dy.wrapping_mul(2) {
                (0, 0)
            } else if dy > dx.wrapping_mul(2) {
                (x, y)
            } else {
                (mx(45875), my(19661))
            }
        } else if dx > dy.wrapping_neg().wrapping_mul(2) {
            (0, 0)
        } else if dy.wrapping_neg() > dx.wrapping_mul(2) {
            (x.wrapping_neg(), y)
        } else {
            (mx(-45874), my(19661))
        }
    } else if dy >= 0 {
        if dx.wrapping_neg() > dy.wrapping_mul(2) {
            (0, y.wrapping_mul(2))
        } else if dy > dx.wrapping_neg().wrapping_mul(2) {
            (x, y)
        } else {
            (mx(45875), my(111411))
        }
    } else if dx.wrapping_neg() > dy.wrapping_neg().wrapping_mul(2) {
        (0, y.wrapping_mul(2))
    } else if dy.wrapping_neg() > dx.wrapping_neg().wrapping_mul(2) {
        (x.wrapping_neg(), y)
    } else {
        (mx(-45874), my(111411))
    }
}

fn offset_point(point: (i32, i32), offset: (i32, i32)) -> (i32, i32) {
    (
        point.0.wrapping_add(offset.0),
        point.1.wrapping_add(offset.1),
    )
}

/// `cf2_glyphpath_computeIntersection` for two offset segments.
fn darkening_intersection(
    hinting: Option<&Hinting>,
    u1: (i32, i32),
    u2: (i32, i32),
    v1: (i32, i32),
    v2: (i32, i32),
) -> Option<(i32, i32)> {
    let scale = |a: i32, b: i32| a.wrapping_sub(b).wrapping_add(16) >> 5;
    let u = (scale(u2.0, u1.0), scale(u2.1, u1.1));
    let v = (scale(v2.0, v1.0), scale(v2.1, v1.1));
    let w = (scale(v1.0, u1.0), scale(v1.1, u1.1));
    let perp = |a: (i32, i32), b: (i32, i32)| mul_fix(a.0, b.1).wrapping_sub(mul_fix(a.1, b.0));
    let denominator = perp(u, v);
    if denominator == 0 {
        return None;
    }
    let factor = ft::to_i32(ft::div_fix(i64::from(perp(w, v)), i64::from(denominator)));
    let mut result = (
        u1.0.wrapping_add(mul_fix(factor, u2.0.wrapping_sub(u1.0))),
        u1.1.wrapping_add(mul_fix(factor, u2.1.wrapping_sub(u1.1))),
    );
    let snap = 6554;
    for (a, b) in [(u1, u2), (v1, v2)] {
        if a.0 == b.0 && result.0.wrapping_sub(a.0).wrapping_abs() < snap {
            result.0 = a.0;
        }
        if a.1 == b.1 && result.1.wrapping_sub(a.1).wrapping_abs() < snap {
            result.1 = a.1;
        }
    }
    let (darken_x, darken_y) = hinting.map_or((0, 0), Hinting::darkening);
    let limit = darken_x
        .wrapping_abs()
        .max(darken_y.wrapping_abs())
        .wrapping_mul(2);
    let middle = (u2.0.wrapping_add(v1.0) / 2, u2.1.wrapping_add(v1.1) / 2);
    if result.0.wrapping_sub(middle.0).wrapping_abs() > limit
        || result.1.wrapping_sub(middle.1).wrapping_abs() > limit
    {
        return None;
    }
    Some(result)
}

#[allow(clippy::too_many_arguments)]
fn push_prev_segment<P: PathSink + ?Sized>(
    path: &mut GlyphPath,
    hinting: Option<&Hinting>,
    scale_x: i32,
    map_cur: &dyn Fn(i32) -> i32,
    map_first: &dyn Fn(i32) -> i32,
    sink: &mut P,
    next0: &mut (i32, i32),
    next1: (i32, i32),
    close: bool,
) {
    let prev = *path;
    let (u1, u2) = if prev.prev == Elem::Line {
        (prev.prev_p[0], prev.prev_p[1])
    } else {
        (prev.prev_p[2], prev.prev_p[3])
    };
    let intersection = (u2 != *next0)
        .then(|| darkening_intersection(hinting, u1, u2, *next0, next1))
        .flatten();
    if let Some(point) = intersection {
        let end = if prev.prev == Elem::Line { 1 } else { 3 };
        if let Some(slot) = path.prev_p.get_mut(end) {
            *slot = point;
        }
    }
    let ds = |which: Which, p: (i32, i32)| {
        let y = match which {
            Which::Current => map_cur(p.1),
            Which::First => map_first(p.1),
        };
        (mul_fix(scale_x, p.0), y)
    };
    let p = *path;
    let end_map = if close { Which::First } else { Which::Current };
    match p.prev {
        Elem::Line => {
            let pt1 = ds(end_map, p.prev_p[1]);
            if pt1 != p.current_ds {
                sink.line_to(p.current_ds, pt1);
                path.current_ds = pt1;
            }
        }
        Elem::Cube => {
            let (a, b, c) = (
                ds(Which::Current, p.prev_p[1]),
                ds(Which::Current, p.prev_p[2]),
                ds(Which::Current, p.prev_p[3]),
            );
            sink.cubic_to(p.current_ds, a, b, c);
            path.current_ds = c;
        }
    }
    if intersection.is_none() || close {
        let pt1 = ds(end_map, *next0);
        let cur = path.current_ds;
        if pt1 != cur {
            sink.line_to(cur, pt1);
            path.current_ds = pt1;
        }
    }
    if let Some(point) = intersection {
        *next0 = point;
    }
}

impl<P: PathSink + ?Sized, R: Recorder, const S: usize, const N: usize> Run<'_, '_, P, R, S, N> {
    fn add_winding_momentum(&mut self, from: (i32, i32), to: (i32, i32)) {
        add_winding_momentum(&mut self.work.winding_momentum, from, to);
    }

    /// `cf2_glyphpath_computeOffset` and its winding momentum.
    fn darkening_offset(&mut self, from: (i32, i32), to: (i32, i32)) -> (i32, i32) {
        darkening_offset(self.hinting, &mut self.work.winding_momentum, from, to)
    }

    fn offset_point(point: (i32, i32), offset: (i32, i32)) -> (i32, i32) {
        offset_point(point, offset)
    }

    fn current_map_id(&mut self) -> u32 {
        if let Some(id) = self.current_map_id {
            return id;
        }
        let snap = self.maps.map.to_snapshot();
        let id = self.recorder.record_map(&snap);
        self.current_map_id = Some(id);
        id
    }

    fn scales(&self) -> (i32, i32) {
        self.hinting
            .map_or((self.ctx.scale, self.ctx.scale), |h| h.scales())
    }

    /// `cf2_glyphpath_hintPoint`: x scaled, y through a hint map (only
    /// scaled without hinting, where the maps stay empty).
    fn ds(&self, which: Which, p: (i32, i32)) -> (i32, i32) {
        let map = match which {
            Which::Current => &self.maps.map,
            Which::First => &self.maps.first,
        };
        (mul_fix(self.scales().0, p.0), map.map(p.1))
    }

    /// `cf2_hintmap_build` of the glyph path's current map.
    fn build_map(&mut self) -> Step<()> {
        let mut stems = Stems {
            h: &mut self.hints.h,
            h_count: self.hints.h_stems,
            v_count: self.hints.v_stems,
            blues: self.hinting.map(Hinting::blues),
            darken_y: self.hinting.map_or(0, |hinting| hinting.darkening().1),
        };
        hint::build(
            &mut self.maps.map,
            &mut self.maps.initial,
            &mut stems,
            &mut self.hints.mask,
            self.work.path.origin_y,
        )
        .map_err(|_| CharStringErrorKind::TooManyHints)?;
        self.current_map_id = None;
        Ok(())
    }

    /// Stem-count and mask validation for `COLLECT_GEOMETRY == false` without
    /// constructing `HintMap`s or touching `StemHint`s.
    fn build_map_no_geom(&mut self) -> Step<()> {
        if !self.maps.initial.valid {
            if self.hints.total() > MAX_HINTS {
                return Err(CharStringErrorKind::TooManyHints);
            }
            self.maps.initial.valid = true;
        }
        if !self.hints.mask.valid {
            self.hints
                .mask
                .set_counts(self.hints.total())
                .map_err(|_| CharStringErrorKind::TooManyHints)?;
        }
        self.maps.map.valid = true;
        self.hints.mask.new = false;
        Ok(())
    }

    /// `cntrmask`: a counter map built only to place and lock its stems.
    fn counter_mask(&mut self, bytes: &[u8]) -> Step<()> {
        if !P::COLLECT_GEOMETRY {
            if self.hints.total() > MAX_HINTS {
                return Err(CharStringErrorKind::TooManyHints);
            }
            self.maps.initial.valid = true;
            return Ok(());
        }
        let scale_y = self.scales().1;
        let mut mask = HintMask::default();
        mask.read(self.hints.total(), bytes)
            .map_err(|_| CharStringErrorKind::TooManyHints)?;
        let mut map = HintMap::<N>::new(scale_y);
        let mut stems = Stems {
            h: &mut self.hints.h,
            h_count: self.hints.h_stems,
            v_count: self.hints.v_stems,
            blues: self.hinting.map(Hinting::blues),
            darken_y: self.hinting.map_or(0, |hinting| hinting.darkening().1),
        };
        hint::build(&mut map, &mut self.maps.initial, &mut stems, &mut mask, 0)
            .map_err(|_| CharStringErrorKind::TooManyHints)
    }

    /// `cf2_glyphpath_moveTo`.
    fn move_to(&mut self, x: i32, y: i32) -> Step<()> {
        if !P::COLLECT_GEOMETRY {
            if !self.maps.map.valid || self.hints.mask.new {
                self.build_map_no_geom()?;
            }
            return Ok(());
        }
        self.close_open_path()?;
        let p = &mut self.work.path;
        p.current = (x, y);
        p.start = (x, y);
        p.move_pending = true;
        if !self.maps.map.valid || self.hints.mask.new {
            self.build_map()?;
        }
        if self.hinting.is_some() {
            self.maps.first = self.maps.map;
        }
        if R::RECORDING {
            let map_id = self.current_map_id();
            self.recorder.record_op(RecordedPathOp::MoveTo { x, y, map_id });
        }
        Ok(())
    }

    /// `cf2_glyphpath_pushMove`.
    fn push_move(&mut self, start: (i32, i32)) -> Step<()> {
        if !self.maps.map.valid {
            let s = self.work.path.start;
            self.move_to(s.0, s.1)?;
        }
        let pt = self.ds(Which::Current, start);
        self.sink.move_to();
        self.work.path.current_ds = pt;
        self.work.path.start0 = start;
        Ok(())
    }

    /// `cf2_glyphpath_pushPrevElem`: intersect offset segments where they
    /// meet, and map a closing segment with the contour's first hint map.
    fn push_prev(&mut self, next0: &mut (i32, i32), next1: (i32, i32), close: bool) {
        let scale_x = self.scales().0;
        let map_cur = |y| self.maps.map.map(y);
        let map_first = |y| self.maps.first.map(y);
        push_prev_segment(
            &mut self.work.path,
            self.hinting,
            scale_x,
            &map_cur,
            &map_first,
            self.sink,
            next0,
            next1,
            close,
        );
    }

    /// `cf2_glyphpath_lineTo`.
    fn line_to(&mut self, x: i32, y: i32) -> Step<()> {
        if !P::COLLECT_GEOMETRY {
            let new_map = self.hints.mask.new;
            if self.work.path.current == (x, y) && !new_map {
                return Ok(());
            }
            if !self.maps.map.valid || new_map {
                self.build_map_no_geom()?;
            }
            self.work.path.current = (x, y);
            return Ok(());
        }
        let new_map = self.hints.mask.new && !self.work.path.closing;
        if self.work.path.current == (x, y) && !new_map {
            return Ok(());
        }
        let p0 = self.work.path.current;
        let p1 = (x, y);
        let offset = self.darkening_offset(p0, p1);
        let mut q0 = Self::offset_point(p0, offset);
        let q1 = Self::offset_point(p1, offset);
        if self.work.path.move_pending {
            self.push_move(q0)?;
            let p = &mut self.work.path;
            p.move_pending = false;
            p.open = true;
            p.start1 = q1;
        }
        if self.work.path.queued {
            self.push_prev(&mut q0, q1, false);
        }
        let p = &mut self.work.path;
        p.queued = true;
        p.prev = Elem::Line;
        p.prev_p[0] = q0;
        p.prev_p[1] = q1;
        if new_map {
            self.build_map()?;
        }
        self.work.path.current = (x, y);
        if R::RECORDING && !self.work.path.closing {
            let map_id = self.current_map_id();
            self.recorder.record_op(RecordedPathOp::LineTo { x, y, map_id });
        }
        Ok(())
    }

    /// `cf2_glyphpath_curveTo`.
    fn curve_to(&mut self, c1: (i32, i32), c2: (i32, i32), to: (i32, i32)) -> Step<()> {
        if !P::COLLECT_GEOMETRY {
            if !self.maps.map.valid || self.hints.mask.new {
                self.build_map_no_geom()?;
            }
            self.work.path.current = to;
            return Ok(());
        }
        let p0 = self.work.path.current;
        let first = self.darkening_offset(p0, c1);
        let last = self.darkening_offset(c2, to);
        if self.hinting.is_some_and(Hinting::is_darkened) {
            self.add_winding_momentum(c1, c2);
        }
        let mut q0 = Self::offset_point(p0, first);
        let q1 = Self::offset_point(c1, first);
        let q2 = Self::offset_point(c2, last);
        let q3 = Self::offset_point(to, last);
        if self.work.path.move_pending {
            self.push_move(q0)?;
            let p = &mut self.work.path;
            p.move_pending = false;
            p.open = true;
            p.start1 = q1;
        }
        if self.work.path.queued {
            self.push_prev(&mut q0, q1, false);
        }
        let p = &mut self.work.path;
        p.queued = true;
        p.prev = Elem::Cube;
        p.prev_p = [q0, q1, q2, q3];
        if self.hints.mask.new {
            self.build_map()?;
        }
        self.work.path.current = to;
        if R::RECORDING {
            let map_id = self.current_map_id();
            self.recorder
                .record_op(RecordedPathOp::CurveTo { c1, c2, to, map_id });
        }
        Ok(())
    }

    /// `cf2_glyphpath_closeOpenPath`.
    fn close_open_path(&mut self) -> Step<()> {
        if !P::COLLECT_GEOMETRY {
            return Ok(());
        }
        if self.work.path.open {
            self.work.path.closing = true;
            let s = self.work.path.start;
            self.line_to(s.0, s.1)?;
            if self.work.path.queued {
                let mut s0 = self.work.path.start0;
                let s1 = self.work.path.start1;
                self.push_prev(&mut s0, s1, true);
            }
            let p = &mut self.work.path;
            p.move_pending = true;
            p.open = false;
            p.closing = false;
            p.queued = false;
            if R::RECORDING {
                self.recorder.record_op(RecordedPathOp::CloseOpenPath);
            }
        }
        Ok(())
    }

    // The operand stack (`psstack.c`).

    #[inline]
    fn push(&mut self, n: Number) -> Step<()> {
        if self.work.len >= self.max_stack {
            return Err(CharStringErrorKind::StackOverflow);
        }
        if let Some(slot) = self.work.stack.get_mut(self.work.len) {
            *slot = n;
        }
        self.work.len = self.work.len.saturating_add(1);
        Ok(())
    }

    fn pop_int(&mut self) -> Step<i32> {
        let top = self
            .work
            .len
            .checked_sub(1)
            .ok_or(CharStringErrorKind::StackUnderflow)?;
        match self.work.stack.get(top) {
            Some(Number::Int(i)) => {
                let i = *i;
                self.work.len = top;
                Ok(i)
            }
            _ => Err(CharStringErrorKind::TypeMismatch),
        }
    }

    fn pop_fixed(&mut self) -> Step<i32> {
        let top = self
            .work
            .len
            .checked_sub(1)
            .ok_or(CharStringErrorKind::StackUnderflow)?;
        self.work.len = top;
        Ok(self.work.stack.get(top).map_or(0, |n| n.real()))
    }

    fn get(&self, i: usize) -> Step<i32> {
        if i >= self.work.len {
            return Err(CharStringErrorKind::StackUnderflow);
        }
        Ok(self.work.stack.get(i).map_or(0, |n| n.real()))
    }

    fn set(&mut self, i: usize, v: i32) -> Step<()> {
        if i >= self.work.len {
            return Err(CharStringErrorKind::StackUnderflow);
        }
        if let Some(slot) = self.work.stack.get_mut(i) {
            *slot = Number::Fixed(v);
        }
        Ok(())
    }

    fn count(&self) -> usize {
        self.work.len
    }

    fn clear(&mut self) {
        self.work.len = 0;
    }

    /// `cf2_stack_roll`.
    fn roll(&mut self, count: i32, shift: i32) -> Step<()> {
        if count < 2 {
            return Ok(());
        }
        let n = usize::try_from(count).unwrap_or(usize::MAX);
        if n > self.work.len {
            return Err(CharStringErrorKind::StackOverflow);
        }
        let offset = self.work.len.saturating_sub(n);
        let shift = if shift < 0 {
            shift
                .unsigned_abs()
                .checked_rem(count.unsigned_abs())
                .unwrap_or(0)
                .cast_signed()
                .wrapping_neg()
        } else {
            shift.checked_rem(count).unwrap_or(0)
        };
        if shift == 0 {
            return Ok(());
        }
        let slice = self
            .work
            .stack
            .get_mut(offset..offset.saturating_add(n))
            .ok_or(CharStringErrorKind::StackOverflow)?;
        let k = if shift > 0 {
            usize::try_from(shift).unwrap_or(0)
        } else {
            n.saturating_sub(usize::try_from(shift.unsigned_abs()).unwrap_or(0))
        };
        slice.rotate_right(k.checked_rem(n).unwrap_or(0));
        Ok(())
    }

    /// `cf2_doStems`.
    fn stems(&mut self, horizontal: bool, have_width: &mut bool, width: &mut i32) -> Step<()> {
        let count = self.count();
        let has_width = count & 1 == 1;
        if has_width && !*have_width {
            *width = add(
                self.get(0)?,
                int_to_fixed(ft::to_i32(self.ctx.nominal_width_x)),
            );
        }
        let pairs = count.saturating_sub(usize::from(has_width)) / 2;
        if horizontal {
            if !P::COLLECT_GEOMETRY {
                self.hints.h_stems = self.hints.h_stems.saturating_add(pairs);
            } else {
                let mut position = 0i32;
                for k in 0..pairs {
                    let i = usize::from(has_width).saturating_add(k.saturating_mul(2));
                    let min = add(position, self.get(i)?);
                    let max = add(min, self.get(i.saturating_add(1))?);
                    position = max;
                    let n = self.hints.h_stems;
                    if let Some(slot) = self.hints.h.get_mut(n) {
                        *slot = StemHint::new(min, max);
                    }
                    self.hints.h_stems = n.saturating_add(1);
                }
            }
        } else {
            self.hints.v_stems = self.hints.v_stems.saturating_add(pairs);
        }
        self.clear();
        *have_width = true;
        Ok(())
    }

    /// `cf2_doFlex`.
    fn flex(
        &mut self,
        cur: &mut (i32, i32),
        read: &[bool; 12],
        conditional_last: bool,
    ) -> Step<()> {
        if !P::COLLECT_GEOMETRY {
            let needed = if conditional_last {
                11
            } else {
                read.iter().filter(|&&b| b).count()
            };
            if self.count() < needed {
                return Err(CharStringErrorKind::StackUnderflow);
            }
            if !self.maps.map.valid || self.hints.mask.new {
                self.build_map_no_geom()?;
            }
            self.clear();
            return Ok(());
        }
        let mut vals = [0i32; 14];
        vals[0] = cur.0;
        vals[1] = cur.1;
        let mut idx = 0usize;
        let is_h = !read[9];
        let top = if is_h { 9 } else { 10 };
        for i in 0..top {
            let mut v = vals.get(i).copied().unwrap_or(0);
            if read.get(i).copied().unwrap_or(false) {
                v = add(v, self.get(idx)?);
                idx = idx.saturating_add(1);
            }
            if let Some(slot) = vals.get_mut(i.saturating_add(2)) {
                *slot = v;
            }
        }
        if is_h {
            vals[11] = cur.1;
        }
        if conditional_last {
            let last_is_x = abs32(sub(vals[10], cur.0)) > abs32(sub(vals[11], cur.1));
            let last = self.get(idx)?;
            if last_is_x {
                vals[12] = add(vals[10], last);
                vals[13] = cur.1;
            } else {
                vals[12] = cur.0;
                vals[13] = add(vals[11], last);
            }
        } else {
            vals[12] = if read[10] {
                let v = add(vals[10], self.get(idx)?);
                idx = idx.saturating_add(1);
                v
            } else {
                cur.0
            };
            vals[13] = if read[11] {
                add(vals[11], self.get(idx)?)
            } else {
                cur.1
            };
        }
        for j in 0..2usize {
            let b = j.saturating_mul(6);
            let v = |k: usize| vals.get(b.saturating_add(k)).copied().unwrap_or(0);
            self.curve_to((v(2), v(3)), (v(4), v(5)), (v(6), v(7)))?;
        }
        self.clear();
        *cur = (vals[12], vals[13]);
        Ok(())
    }

    /// `cf2_doBlend`.
    fn blend(&mut self, n: u32) -> Step<()> {
        let vsindex = self.work.vsindex;
        let regions = self
            .ctx
            .blend
            .regions(vsindex)
            .ok_or(CharStringErrorKind::VsindexOutOfRange)?;
        let len_bv = usize::try_from(regions)
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        let count = self.count();
        let n = usize::try_from(n).unwrap_or(usize::MAX);
        if n > count.checked_div(len_bv).unwrap_or(0) {
            return Err(CharStringErrorKind::StackUnderflow);
        }
        let operands = n.saturating_mul(len_bv);
        let base = count.saturating_sub(operands);
        let mut delta = base.saturating_add(n);
        for i in 0..n {
            let mut sum = self.get(base.saturating_add(i))?;
            for k in 0..regions {
                let w = self.ctx.blend.weight(vsindex, k);
                sum = add(sum, mul_fix(w, self.get(delta)?));
                delta = delta.saturating_add(1);
            }
            self.set(base.saturating_add(i), sum)?;
        }
        self.work.len = count.saturating_sub(operands.saturating_sub(n));
        Ok(())
    }
}

fn abs32(v: i32) -> i32 {
    if v < 0 { v.wrapping_neg() } else { v }
}

/// What a successful decode found besides the outline.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Decoded {
    /// The width, 16.16 (the advance when the font has no `hmtx`):
    /// `defaultWidthX`, or the width operand plus `nominalWidthX`. Always
    /// `defaultWidthX` in CFF2.
    pub width: i32,
}

/// Decodes `charstring` (a glyph of the font `ctx` describes) as
/// FreeType's Adobe engine does without hinting, sending the outline to
/// `sink`. `work` is reset first. On an error, what was sent stays sent.
pub fn decode<P: PathSink + ?Sized>(
    charstring: &[u8],
    ctx: &Context<'_>,
    work: &mut Work,
    sink: &mut P,
) -> Result<Decoded, CharStringError> {
    let mut hints = HintState::<0>::default();
    let mut maps = Maps::<0>::new(ctx.scale);
    run_decode(
        charstring,
        ctx,
        None,
        work,
        &mut hints,
        &mut maps,
        sink,
        NoRecorder,
    )
}

/// Decodes `charstring` as [`decode`] does, hinted as FreeType's Adobe
/// engine hints with `hinting` (sofel ADR 0064): y goes through the hint
/// maps built from the horizontal stems, the hint masks and the blue
/// zones; x is only scaled. The scales of `hinting` replace
/// [`Context::scale`]. `hint_work` holds the stems and the hint maps.
pub fn decode_hinted<P: PathSink + ?Sized>(
    charstring: &[u8],
    ctx: &Context<'_>,
    hinting: &Hinting,
    work: &mut Work,
    hint_work: &mut HintWork,
    sink: &mut P,
) -> Result<Decoded, CharStringError> {
    let HintWork { hints, maps } = hint_work;
    run_decode(
        charstring,
        ctx,
        Some(hinting),
        work,
        hints,
        maps,
        sink,
        NoRecorder,
    )
}

/// Decodes `charstring` with `hinting` while recording the un-darkened path
/// operations and hint map snapshots into `recorder` so negative-momentum
/// stem darkening can replay without re-decoding the charstring (ADR 0254).
pub fn decode_hinted_recorded<P: PathSink + ?Sized, R: DarkeningRecorder + ?Sized>(
    charstring: &[u8],
    ctx: &Context<'_>,
    hinting: &Hinting,
    work: &mut Work,
    hint_work: &mut HintWork,
    sink: &mut P,
    recorder: &mut R,
) -> Result<Decoded, CharStringError> {
    let HintWork { hints, maps } = hint_work;
    run_decode(
        charstring,
        ctx,
        Some(hinting),
        work,
        hints,
        maps,
        sink,
        BorrowedRecorder(recorder),
    )
}

/// Replays operations recorded by [`decode_hinted_recorded`] with `hinting`
/// (typically with `reverse_winding` flipped), applying stem darkening and
/// hint-map coordinate mapping directly to `sink` (ADR 0254).
pub fn replay_darkened_ops<P: PathSink + ?Sized>(
    ops: &[RecordedPathOp],
    maps: &[HintMapSnapshot],
    hinting: &Hinting,
    sink: &mut P,
) -> Result<(), CharStringErrorKind> {
    let scale_x = hinting.scales().0;
    let mut path = GlyphPath {
        move_pending: true,
        ..GlyphPath::default()
    };
    let mut cur_map: Option<&HintMapSnapshot> = None;
    let mut first_map: Option<&HintMapSnapshot> = None;
    let mut dummy_momentum = 0i32;

    let map_or_default = |m: Option<&HintMapSnapshot>, cs: i32| m.map_or(0, |snap| snap.map(cs));

    let push_move = |path: &mut GlyphPath,
                     sink: &mut P,
                     cur_map: Option<&HintMapSnapshot>,
                     start: (i32, i32)| {
        let pt = (mul_fix(scale_x, start.0), map_or_default(cur_map, start.1));
        sink.move_to();
        path.current_ds = pt;
        path.start0 = start;
    };

    let apply_line = |path: &mut GlyphPath,
                      sink: &mut P,
                      cur_map: Option<&HintMapSnapshot>,
                      first_map: Option<&HintMapSnapshot>,
                      dummy_momentum: &mut i32,
                      x: i32,
                      y: i32| {
        let p0 = path.current;
        let p1 = (x, y);
        let offset = darkening_offset(Some(hinting), dummy_momentum, p0, p1);
        let mut q0 = offset_point(p0, offset);
        let q1 = offset_point(p1, offset);
        if path.move_pending {
            push_move(path, sink, cur_map, q0);
            path.move_pending = false;
            path.open = true;
            path.start1 = q1;
        }
        if path.queued {
            let mc = |cs| map_or_default(cur_map, cs);
            let mf = |cs| map_or_default(first_map, cs);
            push_prev_segment(
                path,
                Some(hinting),
                scale_x,
                &mc,
                &mf,
                sink,
                &mut q0,
                q1,
                false,
            );
        }
        path.queued = true;
        path.prev = Elem::Line;
        path.prev_p[0] = q0;
        path.prev_p[1] = q1;
        path.current = (x, y);
    };

    for &op in ops {
        if sink.failed() {
            return Err(CharStringErrorKind::OutlineLimit);
        }
        match op {
            RecordedPathOp::MoveTo { x, y, map_id } => {
                let map = maps
                    .get(usize::try_from(map_id).unwrap_or(usize::MAX))
                    .ok_or(CharStringErrorKind::Truncated)?;
                path.current = (x, y);
                path.start = (x, y);
                path.move_pending = true;
                cur_map = Some(map);
                first_map = Some(map);
            }
            RecordedPathOp::LineTo { x, y, map_id } => {
                let next_map = maps
                    .get(usize::try_from(map_id).unwrap_or(usize::MAX))
                    .ok_or(CharStringErrorKind::Truncated)?;
                apply_line(
                    &mut path,
                    sink,
                    cur_map,
                    first_map,
                    &mut dummy_momentum,
                    x,
                    y,
                );
                cur_map = Some(next_map);
            }
            RecordedPathOp::CurveTo { c1, c2, to, map_id } => {
                let next_map = maps
                    .get(usize::try_from(map_id).unwrap_or(usize::MAX))
                    .ok_or(CharStringErrorKind::Truncated)?;
                let p0 = path.current;
                let first = darkening_offset(Some(hinting), &mut dummy_momentum, p0, c1);
                let last = darkening_offset(Some(hinting), &mut dummy_momentum, c2, to);
                let mut q0 = offset_point(p0, first);
                let q1 = offset_point(c1, first);
                let q2 = offset_point(c2, last);
                let q3 = offset_point(to, last);
                if path.move_pending {
                    push_move(&mut path, sink, cur_map, q0);
                    path.move_pending = false;
                    path.open = true;
                    path.start1 = q1;
                }
                if path.queued {
                    let mc = |cs| map_or_default(cur_map, cs);
                    let mf = |cs| map_or_default(first_map, cs);
                    push_prev_segment(
                        &mut path,
                        Some(hinting),
                        scale_x,
                        &mc,
                        &mf,
                        sink,
                        &mut q0,
                        q1,
                        false,
                    );
                }
                path.queued = true;
                path.prev = Elem::Cube;
                path.prev_p = [q0, q1, q2, q3];
                cur_map = Some(next_map);
                path.current = to;
            }
            RecordedPathOp::CloseOpenPath => {
                if path.open {
                    path.closing = true;
                    let s = path.start;
                    if path.current != s {
                        apply_line(
                            &mut path,
                            sink,
                            cur_map,
                            first_map,
                            &mut dummy_momentum,
                            s.0,
                            s.1,
                        );
                    }
                    if path.queued {
                        let mut s0 = path.start0;
                        let s1 = path.start1;
                        let mc = |cs| map_or_default(cur_map, cs);
                        let mf = |cs| map_or_default(first_map, cs);
                        push_prev_segment(
                            &mut path,
                            Some(hinting),
                            scale_x,
                            &mc,
                            &mf,
                            sink,
                            &mut s0,
                            s1,
                            true,
                        );
                    }
                    path.move_pending = true;
                    path.open = false;
                    path.closing = false;
                    path.queued = false;
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_decode<P: PathSink + ?Sized, R: Recorder, const S: usize, const N: usize>(
    charstring: &[u8],
    ctx: &Context<'_>,
    hinting: Option<&Hinting>,
    work: &mut Work,
    hints: &mut HintState<S>,
    maps: &mut Maps<N>,
    sink: &mut P,
    recorder: R,
) -> Result<Decoded, CharStringError> {
    work.random = ctx.random_seed;
    work.winding_momentum = 0;
    work.used_blend = false;
    work.vsindex = ctx.vsindex;
    work.unknown = None;
    work.implicit_end = false;
    work.ran_random = false;
    let max_stack = match ctx.version {
        Version::Cff => 48,
        Version::Cff2 => usize::try_from(ctx.max_stack).unwrap_or(MAX_STACK),
    }
    .min(MAX_STACK);
    let mut run = Run {
        ctx,
        hinting,
        work,
        hints,
        maps,
        sink,
        recorder,
        current_map_id: None,
        max_stack,
    };
    let mut width = int_to_fixed(ft::to_i32(ctx.default_width_x));
    let result = interpret(&mut run, charstring, false, (0, 0), &mut width);
    run.work.stem_count = run.hints.total();
    result?;
    Ok(Decoded { width })
}

#[derive(Clone, Copy)]
struct Frame<'a> {
    data: &'a [u8],
    pos: usize,
}

// FreeType's decoder buffer has no error pointer. Its readByte returns
// zero past the end, so a truncated number or escape is zero-padded.
#[inline]
fn next_ft_token_slice(data: &[u8], pos: &mut usize) -> CharStringToken {
    let at = *pos;
    let Some(tail) = data.get(at..) else {
        return CharStringToken::Operator(14);
    };
    let Some((&b, rest)) = tail.split_first() else {
        return CharStringToken::Operator(14);
    };
    match b {
        32..=246 => {
            *pos = at.wrapping_add(1);
            CharStringToken::Integer(i32::from(b).wrapping_sub(139))
        }
        247..=250 => {
            if let Some(&x) = rest.first() {
                *pos = at.wrapping_add(2);
                CharStringToken::Integer(
                    i32::from(b)
                        .wrapping_sub(247)
                        .wrapping_mul(256)
                        .wrapping_add(i32::from(x))
                        .wrapping_add(108),
                )
            } else {
                *pos = data.len();
                CharStringToken::Integer(
                    i32::from(b)
                        .wrapping_sub(247)
                        .wrapping_mul(256)
                        .wrapping_add(108),
                )
            }
        }
        251..=254 => {
            if let Some(&x) = rest.first() {
                *pos = at.wrapping_add(2);
                CharStringToken::Integer(
                    i32::from(b)
                        .wrapping_sub(251)
                        .wrapping_mul(-256)
                        .wrapping_sub(i32::from(x))
                        .wrapping_sub(108),
                )
            } else {
                *pos = data.len();
                CharStringToken::Integer(
                    i32::from(b)
                        .wrapping_sub(251)
                        .wrapping_mul(-256)
                        .wrapping_sub(108),
                )
            }
        }
        28 => {
            if let Some(&[x, y]) = rest.first_chunk::<2>() {
                *pos = at.wrapping_add(3);
                CharStringToken::Integer(i32::from(i16::from_be_bytes([x, y])))
            } else {
                let mut padded = [0u8; 2];
                for (dst, src) in padded.iter_mut().zip(rest) {
                    *dst = *src;
                }
                *pos = data.len();
                CharStringToken::Integer(i32::from(i16::from_be_bytes(padded)))
            }
        }
        255 => {
            if let Some(&bytes) = rest.first_chunk::<4>() {
                *pos = at.wrapping_add(5);
                CharStringToken::Fixed(i32::from_be_bytes(bytes))
            } else {
                let mut padded = [0u8; 4];
                for (dst, src) in padded.iter_mut().zip(rest) {
                    *dst = *src;
                }
                *pos = data.len();
                CharStringToken::Fixed(i32::from_be_bytes(padded))
            }
        }
        12 => {
            if let Some(&x) = rest.first() {
                *pos = at.wrapping_add(2);
                CharStringToken::Operator(0x0C00 | u16::from(x))
            } else {
                *pos = data.len();
                CharStringToken::Operator(0x0C00)
            }
        }
        _ => {
            *pos = at.wrapping_add(1);
            CharStringToken::Operator(u16::from(b))
        }
    }
}

/// `cf2_interpT2CharString`.
fn interpret<P: PathSink + ?Sized, R: Recorder, const S: usize, const N: usize>(
    r: &mut Run<'_, '_, P, R, S, N>,
    charstring: &[u8],
    doing_seac: bool,
    origin: (i32, i32),
    width: &mut i32,
) -> Result<(), CharStringError> {
    // Fresh per call: stack, storage, hints and glyph path.
    r.work.len = 0;
    r.work.storage = [0; STORAGE_SIZE];
    *r.hints = HintState::default();
    if P::COLLECT_GEOMETRY {
        r.work.path = GlyphPath {
            move_pending: true,
            origin_y: origin.1,
            ..GlyphPath::default()
        };
        let scale_y = r.scales().1;
        r.maps.reset(scale_y);
        r.current_map_id = None;
    } else {
        r.work.path.current = (0, 0);
        r.maps.map.valid = false;
        r.maps.initial.valid = false;
    }
    let cff2 = r.ctx.version == Version::Cff2;
    let mut have_width = cff2;
    let mut cur = origin;
    let mut frames: [Frame<'_>; MAX_SUBR + 1] = [Frame { data: &[], pos: 0 }; MAX_SUBR + 1];
    let mut data = charstring;
    let mut pos = 0usize;
    let mut depth = 0usize;
    let mut limit: u32 = 20_000_000;
    let mut seac: Option<(i32, i32, i32, i32)> = None;
    let mut op_at = 0usize;
    let result = (|| -> Step<()> {
        loop {
            if P::COLLECT_GEOMETRY && r.sink.failed() {
                return Err(CharStringErrorKind::OutlineLimit);
            }
            op_at = pos;
            let op: u16 = if pos >= data.len() {
                if depth > 0 {
                    11
                } else {
                    if !cff2 && !doing_seac {
                        r.work.implicit_end = true;
                    }
                    14
                }
            } else {
                match next_ft_token_slice(data, &mut pos) {
                    CharStringToken::Integer(v) => {
                        count_down(&mut limit)?;
                        r.push(Number::Int(v))?;
                        continue;
                    }
                    CharStringToken::Fixed(v) => {
                        count_down(&mut limit)?;
                        r.push(Number::Fixed(v))?;
                        continue;
                    }
                    CharStringToken::Operator(o) => {
                        if r.work.unknown.is_none() && !known(o, cff2) {
                            r.work.unknown = Some((op_at, o));
                        }
                        if cff2 && (o == 11 || o == 14) { 0 } else { o }
                    }
                }
            };
            count_down(&mut limit)?;
            let mut clear = true;
            match op {
                // vsindex
                15 if cff2 => {
                    if r.work.used_blend {
                        return Err(CharStringErrorKind::VsindexAfterBlend);
                    }
                    let v = r.pop_int()?;
                    if v >= 0 {
                        r.work.vsindex = v.cast_unsigned();
                    }
                }
                // blend
                16 if cff2 => {
                    if !r.ctx.has_variations {
                        return Err(CharStringErrorKind::BlendWithoutStore);
                    }
                    r.ctx
                        .blend
                        .regions(r.work.vsindex)
                        .ok_or(CharStringErrorKind::VsindexOutOfRange)?;
                    let n = r.pop_int()?.cast_unsigned();
                    r.blend(n)?;
                    r.work.used_blend = true;
                    clear = false;
                }
                // hstem, hstemhm, vstem, vstemhm
                1 | 18 | 3 | 23 => {
                    if !r.hints.mask.valid {
                        r.stems(op == 1 || op == 18, &mut have_width, width)?;
                    }
                }
                // vmoveto
                4 => {
                    if r.count() > 1 && !have_width {
                        *width = add(r.get(0)?, int_to_fixed(ft::to_i32(r.ctx.nominal_width_x)));
                    }
                    have_width = true;
                    if P::COLLECT_GEOMETRY {
                        cur.1 = add(cur.1, r.pop_fixed()?);
                    } else {
                        r.pop_fixed()?;
                    }
                    r.move_to(cur.0, cur.1)?;
                }
                // rlineto
                5 => {
                    let n = r.count();
                    if !P::COLLECT_GEOMETRY && r.maps.map.valid {
                        if !n.is_multiple_of(2) {
                            return Err(CharStringErrorKind::StackUnderflow);
                        }
                    } else {
                        let mut i = 0usize;
                        while i < n {
                            cur.0 = add(cur.0, r.get(i)?);
                            cur.1 = add(cur.1, r.get(i.saturating_add(1))?);
                            r.line_to(cur.0, cur.1)?;
                            i = i.saturating_add(2);
                        }
                    }
                }
                // hlineto, vlineto
                6 | 7 => {
                    if P::COLLECT_GEOMETRY || !r.maps.map.valid {
                        let mut is_x = op == 6;
                        for i in 0..r.count() {
                            let v = r.get(i)?;
                            if is_x {
                                cur.0 = add(cur.0, v);
                            } else {
                                cur.1 = add(cur.1, v);
                            }
                            is_x = !is_x;
                            r.line_to(cur.0, cur.1)?;
                        }
                    }
                }
                // rrcurveto, rcurveline
                8 | 24 => {
                    let n = r.count();
                    if !P::COLLECT_GEOMETRY && r.maps.map.valid {
                        if op == 24 && n % 6 < 2 {
                            return Err(CharStringErrorKind::StackUnderflow);
                        }
                    } else {
                        let mut i = 0usize;
                        while i.saturating_add(6) <= n {
                            curve6(r, &mut cur, i)?;
                            i = i.saturating_add(6);
                        }
                        if op == 24 {
                            cur.0 = add(cur.0, r.get(i)?);
                            cur.1 = add(cur.1, r.get(i.saturating_add(1))?);
                            r.line_to(cur.0, cur.1)?;
                        }
                    }
                }
                // callsubr, callgsubr
                10 | 29 => {
                    if depth >= MAX_SUBR {
                        return Err(CharStringErrorKind::SubroutineTooDeep);
                    }
                    let n = r.pop_int()?;
                    let (index, sorted) = if op == 29 {
                        (r.ctx.global_subrs, r.ctx.global_subrs_sorted)
                    } else {
                        (r.ctx.local_subrs, r.ctx.local_subrs_sorted)
                    };
                    let bias = if r.ctx.charstring_type == 1 {
                        0
                    } else {
                        super::subr_bias(index.len())
                    };
                    let i = n.wrapping_add(bias).cast_unsigned();
                    let subr_data = index
                        .ft_pointer(i, sorted)
                        .ok_or(CharStringErrorKind::SubroutineOutOfRange)?;
                    if let Some(f) = frames.get_mut(depth) {
                        *f = Frame { data, pos };
                    }
                    depth = depth.saturating_add(1);
                    data = subr_data;
                    pos = 0;
                    clear = false;
                }
                // return
                11 => {
                    if depth < 1 {
                        return Err(CharStringErrorKind::ReturnOutsideSubroutine);
                    }
                    depth = depth.saturating_sub(1);
                    let f = frames
                        .get(depth)
                        .copied()
                        .unwrap_or(Frame { data: &[], pos: 0 });
                    data = f.data;
                    pos = f.pos;
                    clear = false;
                }
                // endchar
                14 => {
                    let n = r.count();
                    if (n == 1 || n == 5) && !have_width {
                        *width = add(r.get(0)?, int_to_fixed(ft::to_i32(r.ctx.nominal_width_x)));
                    }
                    if P::COLLECT_GEOMETRY {
                        r.close_open_path()?;
                    }
                    if !cff2 && r.count() > 1 {
                        if doing_seac {
                            return Err(CharStringErrorKind::NestedSeac);
                        }
                        let achar = r.pop_int()?;
                        let bchar = r.pop_int()?;
                        let y = r.pop_fixed()?;
                        let x = r.pop_fixed()?;
                        seac = Some((x, y, bchar, achar));
                    }
                    return Ok(());
                }
                // hintmask, cntrmask
                19 | 20 => {
                    if !(r.count() > 1 && r.hints.mask.valid) {
                        r.stems(false, &mut have_width, width)?;
                        let bits = r.hints.total();
                        if bits > MAX_HINTS {
                            return Err(CharStringErrorKind::TooManyHints);
                        }
                        let bytes = bits.saturating_add(7) / 8;
                        let mask =
                            be::slice_at(data, pos, bytes).ok_or(CharStringErrorKind::Truncated)?;
                        pos = pos.saturating_add(bytes);
                        if op == 19 {
                            if P::COLLECT_GEOMETRY {
                                r.hints
                                    .mask
                                    .read(bits, mask)
                                    .map_err(|_| CharStringErrorKind::TooManyHints)?;
                            } else {
                                r.hints
                                    .mask
                                    .set_counts(bits)
                                    .map_err(|_| CharStringErrorKind::TooManyHints)?;
                            }
                        } else {
                            // The counter mask builds a map that is
                            // dropped: only the stem positions it locks,
                            // the initial map and its errors remain.
                            r.counter_mask(mask)?;
                        }
                    }
                }
                // rmoveto
                21 => {
                    if r.count() > 2 && !have_width {
                        *width = add(r.get(0)?, int_to_fixed(ft::to_i32(r.ctx.nominal_width_x)));
                    }
                    have_width = true;
                    if P::COLLECT_GEOMETRY {
                        cur.1 = add(cur.1, r.pop_fixed()?);
                        cur.0 = add(cur.0, r.pop_fixed()?);
                    } else {
                        r.pop_fixed()?;
                        r.pop_fixed()?;
                    }
                    r.move_to(cur.0, cur.1)?;
                }
                // hmoveto
                22 => {
                    if r.count() > 1 && !have_width {
                        *width = add(r.get(0)?, int_to_fixed(ft::to_i32(r.ctx.nominal_width_x)));
                    }
                    have_width = true;
                    if P::COLLECT_GEOMETRY {
                        cur.0 = add(cur.0, r.pop_fixed()?);
                    } else {
                        r.pop_fixed()?;
                    }
                    r.move_to(cur.0, cur.1)?;
                }
                // rlinecurve
                25 => {
                    let n = r.count();
                    if !P::COLLECT_GEOMETRY && r.maps.map.valid {
                        if n > 0 && (n < 6 || !n.is_multiple_of(2)) {
                            return Err(CharStringErrorKind::StackUnderflow);
                        }
                    } else {
                        let mut i = 0usize;
                        while i.saturating_add(6) < n {
                            cur.0 = add(cur.0, r.get(i)?);
                            cur.1 = add(cur.1, r.get(i.saturating_add(1))?);
                            r.line_to(cur.0, cur.1)?;
                            i = i.saturating_add(2);
                        }
                        while i < n {
                            curve6(r, &mut cur, i)?;
                            i = i.saturating_add(6);
                        }
                    }
                }
                // vvcurveto, hhcurveto
                26 | 27 => {
                    let n1 = r.count();
                    if !P::COLLECT_GEOMETRY && r.maps.map.valid {
                        if n1 == 1 {
                            return Err(CharStringErrorKind::StackUnderflow);
                        }
                    } else {
                        let n = n1 & !2usize;
                        let mut i = n1.saturating_sub(n);
                        let vertical = op == 26;
                        while i < n {
                            let (mut x1, mut y1) = cur;
                            if (n.saturating_sub(i)) & 1 == 1 {
                                if vertical {
                                    x1 = add(r.get(i)?, cur.0);
                                } else {
                                    y1 = add(r.get(i)?, cur.1);
                                }
                                i = i.saturating_add(1);
                            }
                            let g = |k: usize| r.get(i.saturating_add(k));
                            let (c1, c2, to) = if vertical {
                                let y1 = add(g(0)?, cur.1);
                                let x2 = add(g(1)?, x1);
                                let y2 = add(g(2)?, y1);
                                ((x1, y1), (x2, y2), (x2, add(g(3)?, y2)))
                            } else {
                                let x1 = add(g(0)?, cur.0);
                                let x2 = add(g(1)?, x1);
                                let y2 = add(g(2)?, y1);
                                ((x1, y1), (x2, y2), (add(g(3)?, x2), y2))
                            };
                            r.curve_to(c1, c2, to)?;
                            cur = to;
                            i = i.saturating_add(4);
                        }
                    }
                }
                // vhcurveto, hvcurveto
                30 | 31 => {
                    let n1 = r.count();
                    if !P::COLLECT_GEOMETRY && r.maps.map.valid {
                        if n1 == 1 {
                            return Err(CharStringErrorKind::StackUnderflow);
                        }
                    } else {
                        let n = n1 & !2usize;
                        let mut i = n1.saturating_sub(n);
                        let mut alternate = op == 31;
                        while i < n {
                            let g = |k: usize| r.get(i.saturating_add(k));
                            let last = n.saturating_sub(i) == 5;
                            let (c1, c2, to);
                            if alternate {
                                let x1 = add(g(0)?, cur.0);
                                let y1 = cur.1;
                                let x2 = add(g(1)?, x1);
                                let y2 = add(g(2)?, y1);
                                let y3 = add(g(3)?, y2);
                                let x3 = if last { add(g(4)?, x2) } else { x2 };
                                (c1, c2, to) = ((x1, y1), (x2, y2), (x3, y3));
                            } else {
                                let x1 = cur.0;
                                let y1 = add(g(0)?, cur.1);
                                let x2 = add(g(1)?, x1);
                                let y2 = add(g(2)?, y1);
                                let x3 = add(g(3)?, x2);
                                let y3 = if last { add(g(4)?, y2) } else { y2 };
                                (c1, c2, to) = ((x1, y1), (x2, y2), (x3, y3));
                            }
                            if last {
                                i = i.saturating_add(1);
                            }
                            alternate = !alternate;
                            r.curve_to(c1, c2, to)?;
                            cur = to;
                            i = i.saturating_add(4);
                        }
                    }
                }
                o if o >= 0x0C00 => {
                    clear = escape(r, o & 0xFF, &mut cur, cff2)?;
                }
                // Reserved and Type 1 operators, and in CFF vsindex and
                // blend: the stack is cleared.
                _ => {}
            }
            if clear {
                r.clear();
            }
        }
    })();
    let at = op_at;
    let err = |kind| CharStringError {
        kind,
        position: at,
        depth: u8::try_from(depth).unwrap_or(u8::MAX),
    };
    result.map_err(err)?;
    if let Some((x, y, bchar, achar)) = seac {
        let accent = seac_component(r.ctx, achar).map_err(err)?;
        let mut dummy = 0;
        interpret(r, accent, true, (x, y), &mut dummy)?;
        let base = seac_component(r.ctx, bchar).map_err(err)?;
        interpret(r, base, true, (0, 0), &mut dummy)?;
    }
    Ok(())
}

fn count_down(limit: &mut u32) -> Step<()> {
    *limit = limit.saturating_sub(1);
    if *limit == 0 {
        return Err(CharStringErrorKind::InstructionLimit);
    }
    Ok(())
}

fn curve6<P: PathSink + ?Sized, R: Recorder, const S: usize, const N: usize>(
    r: &mut Run<'_, '_, P, R, S, N>,
    cur: &mut (i32, i32),
    i: usize,
) -> Step<()> {
    if !P::COLLECT_GEOMETRY {
        let _ = r.get(i.saturating_add(5))?;
        return r.curve_to((0, 0), (0, 0), (0, 0));
    }
    let g = |k: usize| r.get(i.saturating_add(k));
    let x1 = add(g(0)?, cur.0);
    let y1 = add(g(1)?, cur.1);
    let x2 = add(g(2)?, x1);
    let y2 = add(g(3)?, y1);
    let x3 = add(g(4)?, x2);
    let y3 = add(g(5)?, y2);
    r.curve_to((x1, y1), (x2, y2), (x3, y3))?;
    *cur = (x3, y3);
    Ok(())
}

/// `cff_lookup_glyph_by_stdcharcode` and `cff_get_glyph_data`.
fn seac_component<'a>(ctx: &Context<'a>, code: i32) -> Step<&'a [u8]> {
    let missing = CharStringErrorKind::SeacComponentMissing;
    let charset = ctx.charset.ok_or(missing)?;
    let code = usize::try_from(code).map_err(|_| missing)?;
    let sid = *STANDARD_ENCODING.get(code).ok_or(missing)?;
    let glyph = charset.glyph(sid).ok_or(missing)?;
    ctx.char_strings.ft_element(glyph).ok_or(missing)
}

const HFLEX: [bool; 12] = [
    true, false, true, true, true, false, true, false, true, false, true, false,
];
const FLEX: [bool; 12] = [true; 12];
const HFLEX1: [bool; 12] = [
    true, true, true, true, true, false, true, false, true, true, true, false,
];
const FLEX1: [bool; 12] = [
    true, true, true, true, true, true, true, true, true, true, false, false,
];

/// The two-byte operators; returns whether the stack is cleared.
fn escape<P: PathSink + ?Sized, R: Recorder, const S: usize, const N: usize>(
    r: &mut Run<'_, '_, P, R, S, N>,
    op2: u16,
    cur: &mut (i32, i32),
    cff2: bool,
) -> Step<bool> {
    match op2 {
        34 => {
            r.flex(cur, &HFLEX, false)?;
            return Ok(false);
        }
        35 => {
            r.flex(cur, &FLEX, false)?;
            return Ok(true);
        }
        36 => {
            r.flex(cur, &HFLEX1, false)?;
            return Ok(false);
        }
        37 => {
            r.flex(cur, &FLEX1, true)?;
            return Ok(false);
        }
        8 | 13 | 19 | 25 | 31 | 32 => return Ok(true),
        _ => {}
    }
    if cff2 || op2 >= 38 {
        return Ok(true);
    }
    match op2 {
        // and, or
        3 | 4 => {
            let b = r.pop_fixed()?;
            let a = r.pop_fixed()?;
            let v = if op2 == 3 {
                a != 0 && b != 0
            } else {
                a != 0 || b != 0
            };
            r.push(Number::Int(i32::from(v)))?;
        }
        // not
        5 => {
            let a = r.pop_fixed()?;
            r.push(Number::Int(i32::from(a == 0)))?;
        }
        // abs
        9 => {
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(if a == i32::MIN {
                i32::MAX
            } else {
                a.abs()
            }))?;
        }
        // add, sub
        10 | 11 => {
            let b = r.pop_fixed()?;
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(if op2 == 10 { add(a, b) } else { sub(a, b) }))?;
        }
        // div
        12 => {
            let b = r.pop_fixed()?;
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(ft::to_i32(ft::div_fix(
                i64::from(a),
                i64::from(b),
            ))))?;
        }
        // neg
        14 => {
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(if a == i32::MIN {
                i32::MAX
            } else {
                a.wrapping_neg()
            }))?;
        }
        // eq
        15 => {
            let b = r.pop_fixed()?;
            let a = r.pop_fixed()?;
            r.push(Number::Int(i32::from(a == b)))?;
        }
        // drop
        18 => {
            r.pop_fixed()?;
        }
        // put
        20 => {
            let i = r.pop_int()?;
            let v = r.pop_fixed()?;
            if let Some(slot) = usize::try_from(i.cast_unsigned())
                .ok()
                .and_then(|i| r.work.storage.get_mut(i))
            {
                *slot = v;
            }
        }
        // get
        21 => {
            let i = r.pop_int()?;
            if let Some(v) = usize::try_from(i.cast_unsigned())
                .ok()
                .and_then(|i| r.work.storage.get(i))
                .copied()
            {
                r.push(Number::Fixed(v))?;
            }
        }
        // ifelse
        22 => {
            let c2 = r.pop_fixed()?;
            let c1 = r.pop_fixed()?;
            let b = r.pop_fixed()?;
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(if c1 <= c2 { a } else { b }))?;
        }
        // random
        23 => {
            let v = ((r.work.random & 0xFFFF).saturating_add(1)).cast_signed();
            r.work.random = random_next(r.work.random);
            r.work.ran_random = true;
            r.push(Number::Fixed(v))?;
        }
        // mul
        24 => {
            let b = r.pop_fixed()?;
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(mul_fix(a, b)))?;
        }
        // sqrt
        26 => {
            let a = r.pop_fixed()?;
            let v = if a > 0 {
                ft::sqrt_fixed(a.cast_unsigned()).cast_signed()
            } else {
                0
            };
            r.push(Number::Fixed(v))?;
        }
        // dup
        27 => {
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(a))?;
            r.push(Number::Fixed(a))?;
        }
        // exch
        28 => {
            let b = r.pop_fixed()?;
            let a = r.pop_fixed()?;
            r.push(Number::Fixed(b))?;
            r.push(Number::Fixed(a))?;
        }
        // index
        29 => {
            let i = r.pop_int()?;
            let size = r.count();
            if size > 0 {
                let k = if i < 0 {
                    size.saturating_sub(1)
                } else {
                    let i = usize::try_from(i).unwrap_or(usize::MAX);
                    if i >= size {
                        0
                    } else {
                        size.saturating_sub(1).saturating_sub(i)
                    }
                };
                let v = r.get(k)?;
                r.push(Number::Fixed(v))?;
            }
        }
        // roll
        30 => {
            let shift = r.pop_int()?;
            let count = r.pop_int()?;
            r.roll(count, shift)?;
        }
        // dotsection and the Type 1 operators.
        _ => return Ok(true),
    }
    Ok(false)
}

/// Whether `op` is a Type 2 operator of the version (CFF or CFF2).
fn known(op: u16, cff2: bool) -> bool {
    if op >= 0x0C00 {
        let e = op & 0xFF;
        return matches!(e, 34..=37)
            || (!cff2
                && matches!(
                    e,
                    0 | 3 | 4 | 5 | 9 | 10 | 11 | 12 | 14 | 15 | 18 | 20..=24 | 26..=30
                ));
    }
    match op {
        1 | 3..=8 | 10 | 18..=27 | 29..=31 => true,
        11 | 14 => !cff2,
        15 | 16 => cff2,
        _ => false,
    }
}

/// FreeType's `cff_random`: a 32-bit xorshift.
pub fn random_next(r: u32) -> u32 {
    let r = r ^ (r << 13);
    let r = r ^ (r >> 17);
    r ^ (r << 5)
}
