//! Type 2 charstrings as HarfBuzz's subsetter reads and writes them: the
//! charstring interpreter without path construction
//! (`src/hb-cff-interp-common.hh`, `src/hb-cff-interp-cs-common.hh`,
//! `src/hb-cff1-interp-cs.hh`), the number encoder (`str_encoder_t` of
//! `src/hb-subset-cff-common.hh`), and the three operator sets the
//! subsetter runs it with: subroutine subsetting
//! (`cff1_cs_opset_subr_subset_t`), desubroutinizing
//! (`cff1_cs_opset_flatten_t`, both in `src/hb-subset-cff1.cc`) and the
//! `seac` search (`cff1_cs_opset_seac_t`, `src/hb-ot-cff1-table.cc`).
//!
//! Numbers are `f64`, as HarfBuzz's `number_t`; any error fails the whole
//! interpretation, as in HarfBuzz.

use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;

use sofel_font::read::cff::hb::HbIndex;

use crate::bits::BitSet;

/// `HB_CFF_MAX_OPS`.
const MAX_OPS: u32 = 200_000;
/// `kMaxCallLimit`.
const MAX_CALLS: usize = 10;
/// The argument stack limit.
const MAX_ARGS: usize = 513;
/// Upper bound on initial `Parsed::values` reservation so malformed
/// overlapping INDEX entries cannot trigger unbounded preallocation.
const MAX_INITIAL_RESERVE: usize = 4096;

pub(crate) const HSTEM: u32 = 1;
pub(crate) const VSTEM: u32 = 3;
pub(crate) const VMOVETO: u32 = 4;
pub(crate) const CALLSUBR: u32 = 10;
pub(crate) const RETURN: u32 = 11;
pub(crate) const ENDCHAR: u32 = 14;
/// `endchar` as a byte: the charstring of a glyph not kept.
pub(crate) const ENDCHAR_BYTE: u8 = 14;
pub(crate) const HSTEMHM: u32 = 18;
pub(crate) const HINTMASK: u32 = 19;
pub(crate) const CNTRMASK: u32 = 20;
pub(crate) const RMOVETO: u32 = 21;
pub(crate) const HMOVETO: u32 = 22;
pub(crate) const VSTEMHM: u32 = 23;
pub(crate) const SHORTINT: u32 = 28;
pub(crate) const CALLGSUBR: u32 = 29;
pub(crate) const FIXEDCS: u32 = 255;
pub(crate) const DOTSECTION: u32 = 256;
/// `OpCode_Invalid`.
const INVALID: u32 = 0xFFFF;

/// Which program a call context runs (`cs_type_t`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    CharString,
    Global,
    Local,
}

/// A program and the position in it (`call_context_t` with its
/// `byte_str_ref_t`); an offset past the end is the error state.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ctx<'a> {
    bytes: &'a [u8],
    off: usize,
    pub kind: Kind,
    pub subr_num: u32,
}

/// The bias of a subroutine INDEX with `count` entries.
pub(crate) fn bias(count: u32) -> i32 {
    if count < 1240 {
        107
    } else if count < 33900 {
        1131
    } else {
        32768
    }
}

/// `number_t::to_int`: truncated toward zero, saturated outside `int`.
pub(crate) fn to_int(v: f64) -> i32 {
    if v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX) {
        // In range, checked above; `as` truncates toward zero.
        #[allow(clippy::cast_possible_truncation)]
        let i = v as i32;
        i
    } else if v < 0.0 {
        i32::MIN
    } else if v > 0.0 {
        i32::MAX
    } else {
        0
    }
}

/// `number_t::to_int (int *)`: `None` outside the `int` range.
fn checked_int(v: f64) -> Option<i32> {
    (v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX)).then(|| to_int(v))
}

/// HarfBuzz's charstring interpreter state (`cff1_cs_interp_env_t`).
#[derive(Clone, Debug)]
pub(crate) struct Env<'a> {
    pub ctx: Ctx<'a>,
    pub calls: Vec<Ctx<'a>>,
    call_error: bool,
    pub args: Vec<f64>,
    arg_error: bool,
    endchar: bool,
    seen_moveto: bool,
    seen_hintmask: bool,
    hstem_count: u32,
    vstem_count: u32,
    pub hintmask_size: u32,
    gsubrs: HbIndex<'a>,
    lsubrs: HbIndex<'a>,
    processed_width: bool,
    pub has_width: bool,
    pub arg_start: usize,
    pub width: f64,
}

impl<'a> Env<'a> {
    /// An interpreter for `charstring` with the global and local
    /// subroutines `gsubrs` and `lsubrs`.
    pub fn new(charstring: &'a [u8], gsubrs: HbIndex<'a>, lsubrs: HbIndex<'a>) -> Env<'a> {
        Env {
            args: Vec::with_capacity(48),
            ..Env::new_in(charstring, gsubrs, lsubrs)
        }
    }

    /// [`Env::new`] without storage.
    fn new_in(charstring: &'a [u8], gsubrs: HbIndex<'a>, lsubrs: HbIndex<'a>) -> Env<'a> {
        Env {
            ctx: Ctx {
                bytes: charstring,
                off: 0,
                kind: Kind::CharString,
                subr_num: 0,
            },
            calls: Vec::new(),
            call_error: false,
            args: Vec::new(),
            arg_error: false,
            endchar: false,
            seen_moveto: true,
            seen_hintmask: false,
            hstem_count: 0,
            vstem_count: 0,
            hintmask_size: 0,
            gsubrs,
            lsubrs,
            processed_width: false,
            has_width: false,
            arg_start: 0,
            width: 0.0,
        }
    }

    /// Runs `charstring` next, with the storage of the last program.
    pub fn restart(&mut self, charstring: &'a [u8], lsubrs: HbIndex<'a>) {
        let (mut calls, mut args) = (
            core::mem::take(&mut self.calls),
            core::mem::take(&mut self.args),
        );
        calls.clear();
        args.clear();
        *self = Env {
            calls,
            args,
            ..Env::new_in(charstring, self.gsubrs, lsubrs)
        };
    }

    pub fn offset(&self) -> usize {
        self.ctx.off
    }

    pub fn in_error(&self) -> bool {
        self.call_error || self.arg_error || self.ctx.off > self.ctx.bytes.len()
    }

    pub fn set_error(&mut self) {
        self.ctx.off = self.ctx.bytes.len().saturating_add(1);
    }

    fn avail(&self, n: usize) -> bool {
        self.ctx.off.saturating_add(n) <= self.ctx.bytes.len()
    }

    fn inc(&mut self, n: usize) {
        self.ctx.off = self.ctx.off.saturating_add(n);
    }

    /// `str_ref[i]`: in error past the end.
    pub fn byte(&mut self, i: usize) -> u8 {
        if let Some(&b) = self.ctx.bytes.get(self.ctx.off.saturating_add(i)) {
            b
        } else {
            self.set_error();
            0
        }
    }

    fn fetch_op(&mut self) -> u32 {
        let Some(&b) = self.ctx.bytes.get(self.ctx.off) else {
            return INVALID;
        };
        self.inc(1);
        if b != 12 {
            return u32::from(b);
        }
        let Some(&e) = self.ctx.bytes.get(self.ctx.off) else {
            return INVALID;
        };
        self.inc(1);
        u32::from(e).saturating_add(256)
    }

    fn push(&mut self, v: f64) {
        if self.args.len() < MAX_ARGS {
            self.args.push(v);
        } else {
            self.arg_error = true;
        }
    }

    fn pop(&mut self) -> f64 {
        self.args.pop().unwrap_or_else(|| {
            self.arg_error = true;
            0.0
        })
    }

    fn pop_int(&mut self) -> i32 {
        let v = self.pop();
        checked_int(v).unwrap_or_else(|| {
            self.arg_error = true;
            0
        })
    }

    /// `interp_env_t::clear_args`.
    fn clear_args_base(&mut self) {
        self.args.clear();
    }

    /// `cff1_cs_interp_env_t::clear_args`: also forgets the width
    /// argument.
    pub fn clear_args(&mut self) {
        self.arg_start = 0;
        self.args.clear();
    }

    /// `pop_n_args`.
    fn pop_n_args(&mut self, n: usize) {
        if self.args.len() >= n {
            self.args.truncate(self.args.len().saturating_sub(n));
        } else {
            self.arg_error = true;
        }
    }

    fn call_subr(&mut self, kind: Kind) {
        let subrs = if kind == Kind::Local {
            self.lsubrs
        } else {
            self.gsubrs
        };
        let n = i64::from(self.pop_int()).saturating_add(i64::from(bias(subrs.len())));
        let num = u32::try_from(n).ok().filter(|&n| n < subrs.len());
        let Some(num) = num.filter(|_| self.calls.len() < MAX_CALLS) else {
            self.set_error();
            return;
        };
        self.calls.push(self.ctx);
        self.ctx = Ctx {
            bytes: subrs.get(num).unwrap_or(&[]),
            off: 0,
            kind,
            subr_num: num,
        };
    }

    fn return_from_subr(&mut self) {
        // HarfBuzz marks the returning program in error when it is, and
        // then replaces it with the caller's.
        match self.calls.pop() {
            Some(c) => self.ctx = c,
            None => {
                self.call_error = true;
                self.ctx = Ctx {
                    bytes: &[],
                    off: 0,
                    kind: Kind::CharString,
                    subr_num: 0,
                };
            }
        }
    }

    fn determine_hintmask_size(&mut self) {
        if !self.seen_hintmask {
            let n = u32::try_from(self.args.len() / 2).unwrap_or(u32::MAX);
            self.vstem_count = self.vstem_count.saturating_add(n);
            self.hintmask_size = self
                .hstem_count
                .saturating_add(self.vstem_count)
                .saturating_add(7)
                >> 3;
            self.seen_hintmask = true;
        }
    }

    fn set_width(&mut self, has_width: bool) {
        if !self.processed_width && !self.args.is_empty() && has_width {
            self.width = self.args.first().copied().unwrap_or(0.0);
            self.has_width = true;
            self.arg_start = 1;
        }
        self.processed_width = true;
    }

    /// `opset_t::process_op`: numbers are pushed, other operators clear
    /// the arguments.
    fn process_number(&mut self, op: u32) {
        match op {
            SHORTINT => {
                let v = u16::from_be_bytes([self.byte(0), self.byte(1)]);
                self.push(f64::from(i16::from_ne_bytes(v.to_ne_bytes())));
                self.inc(2);
            }
            247..=250 => {
                let b = i32::from(self.byte(0));
                let v = i32::try_from(op.saturating_sub(247))
                    .unwrap_or(0)
                    .saturating_mul(256)
                    .saturating_add(b)
                    .saturating_add(108);
                self.push(f64::from(v));
                self.inc(1);
            }
            251..=254 => {
                let b = i32::from(self.byte(0));
                let v = 0i32
                    .saturating_sub(i32::try_from(op.saturating_sub(251)).unwrap_or(0))
                    .saturating_mul(256)
                    .saturating_sub(b)
                    .saturating_sub(108);
                self.push(f64::from(v));
                self.inc(1);
            }
            32..=246 => {
                self.push(f64::from(
                    i32::try_from(op).unwrap_or(0).saturating_sub(139),
                ));
            }
            _ => self.clear_args_base(),
        }
    }

    /// `push_fixed_from_substr`: nothing happens when fewer than 4 bytes
    /// remain.
    fn push_fixed(&mut self) {
        if !self.avail(4) {
            return;
        }
        let v = u32::from_be_bytes([self.byte(0), self.byte(1), self.byte(2), self.byte(3)]);
        self.push(f64::from(i32::from_ne_bytes(v.to_ne_bytes())) / 65536.0);
        self.inc(4);
    }
}

/// `cff1_cs_opset_t::check_width`.
fn check_width(op: u32, env: &mut Env<'_>) {
    if env.processed_width {
        return;
    }
    let n = env.args.len();
    let has_width = match op {
        ENDCHAR | HSTEM | HSTEMHM | VSTEM | VSTEMHM | HINTMASK | CNTRMASK => n & 1 != 0,
        HMOVETO | VMOVETO => n > 1,
        RMOVETO => n > 2,
        _ => return,
    };
    env.set_width(has_width);
}

/// An operator set: the hooks HarfBuzz's subclasses of `cs_opset_t`
/// override.
pub(crate) trait Ops<'a> {
    /// `process_op` of the operator set.
    fn process_op(&mut self, op: u32, env: &mut Env<'a>) {
        cff1_process_op(self, op, env);
    }

    fn flush_args_and_op(&mut self, op: u32, env: &mut Env<'a>) {
        self.flush_args(env);
        self.flush_op(op, env);
    }

    fn flush_args(&mut self, env: &mut Env<'a>) {
        env.pop_n_args(env.args.len());
        env.clear_args();
    }

    fn flush_op(&mut self, _op: u32, _env: &mut Env<'a>) {}

    fn flush_hintmask(&mut self, op: u32, env: &mut Env<'a>) {
        self.flush_args_and_op(op, env);
    }

    fn process_seac(&mut self, _env: &mut Env<'a>) {}
}

/// `cff1_cs_opset_t::process_op`.
pub(crate) fn cff1_process_op<'a, O: Ops<'a> + ?Sized>(o: &mut O, op: u32, env: &mut Env<'a>) {
    match op {
        DOTSECTION => o.flush_op(op, env),
        ENDCHAR => {
            check_width(op, env);
            if env.args.len() >= 4 {
                o.process_seac(env);
            }
            o.flush_args_and_op(op, env);
            env.endchar = true;
        }
        _ => cs_process_op(o, op, env),
    }
}

/// `cs_opset_t::process_op` with the null path procedures.
fn cs_process_op<'a, O: Ops<'a> + ?Sized>(o: &mut O, op: u32, env: &mut Env<'a>) {
    match op {
        RETURN => env.return_from_subr(),
        FIXEDCS => env.push_fixed(),
        CALLSUBR => env.call_subr(Kind::Local),
        CALLGSUBR => env.call_subr(Kind::Global),
        HSTEM | HSTEMHM => {
            check_width(op, env);
            let n = u32::try_from(env.args.len() / 2).unwrap_or(u32::MAX);
            env.hstem_count = env.hstem_count.saturating_add(n);
            o.flush_args_and_op(op, env);
        }
        VSTEM | VSTEMHM => {
            check_width(op, env);
            let n = u32::try_from(env.args.len() / 2).unwrap_or(u32::MAX);
            env.vstem_count = env.vstem_count.saturating_add(n);
            o.flush_args_and_op(op, env);
        }
        HINTMASK | CNTRMASK => {
            check_width(op, env);
            env.determine_hintmask_size();
            let size = env.hintmask_size as usize;
            if env.avail(size) {
                o.flush_hintmask(op, env);
                env.inc(size);
            }
        }
        RMOVETO | HMOVETO | VMOVETO => {
            check_width(op, env);
            if !env.seen_moveto {
                env.determine_hintmask_size();
                env.seen_moveto = true;
            }
            o.flush_args_and_op(op, env);
        }
        // rlineto hlineto vlineto rrcurveto, rcurveline rlinecurve
        // vvcurveto hhcurveto, vhcurveto hvcurveto, hflex flex hflex1 flex1
        5..=8 | 24..=27 | 30 | 31 | 290..=293 => o.flush_args_and_op(op, env),
        _ => env.process_number(op),
    }
}

/// `cs_interpreter_t::interpret`: runs until `endchar`; false on any
/// error and after [`MAX_OPS`] operators.
pub(crate) fn interpret<'a, O: Ops<'a>>(env: &mut Env<'a>, o: &mut O) -> bool {
    env.endchar = false;
    let mut left = MAX_OPS;
    loop {
        let op = env.fetch_op();
        o.process_op(op, env);
        left = left.saturating_sub(1);
        if env.in_error() || left == 0 {
            env.set_error();
            return false;
        }
        if env.endchar {
            return true;
        }
    }
}

/// What the bytes that start an operator or number are to
/// [`SubrSubset::run`]: the length of a number, [`PATH`], [`MOVETO`], or 0
/// for the rest.
const CLASS: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut b = 0u8;
    loop {
        // In range: a byte indexes 256 entries.
        #[allow(clippy::indexing_slicing)]
        {
            t[b as usize] = match b {
                5..=8 | 24..=27 | 30 | 31 => PATH,
                4 | 21 | 22 => MOVETO,
                28 => 3,
                32..=246 => 1,
                247..=254 => 2,
                255 => 5,
                _ => 0,
            };
        }
        if b == u8::MAX {
            break t;
        }
        b = b.wrapping_add(1);
    }
};
const PATH: u8 = 0x10;
const MOVETO: u8 = 0x20;

/// The number at the start of `b` (see [`Env::process_number`]), and its
/// length.
fn number(b: &[u8]) -> Option<(f64, usize)> {
    Some(match *b {
        [28, a, b, ..] => (f64::from(i16::from_be_bytes([a, b])), 3),
        [op @ 32..=246, ..] => (f64::from(i32::from(op).saturating_sub(139)), 1),
        [op @ 247..=250, b, ..] => {
            let v = u16::from_be_bytes([op.wrapping_sub(247), b]);
            (f64::from(v) + 108.0, 2)
        }
        [op @ 251..=254, b, ..] => {
            let v = u16::from_be_bytes([op.wrapping_sub(251), b]);
            (-f64::from(v) - 108.0, 2)
        }
        [255, a, b, c, d, ..] => (f64::from(i32::from_be_bytes([a, b, c, d])) / 65536.0, 5),
        _ => return None,
    })
}

/// [`interpret`] for [`SubrSubset`], which runs numbers and path operators
/// in one go.
pub(crate) fn parse<'a, P: SubrTarget>(env: &mut Env<'a>, ss: &mut SubrSubset<'_, P>) -> bool {
    env.endchar = false;
    let mut left = MAX_OPS;
    loop {
        left = ss.run(env, left);
        let op = env.fetch_op();
        ss.process_op(op, env);
        left = left.saturating_sub(1);
        if env.in_error() || left == 0 || ss.current_overflow() {
            env.set_error();
            return false;
        }
        if env.endchar {
            return true;
        }
    }
}

/// Byte length of [`encode_int`] for `v` (`1..=3`).
#[inline]
pub(crate) fn int_len(v: i32) -> usize {
    if (-107..=107).contains(&v) {
        1
    } else if (-1131..=1131).contains(&v) {
        2
    } else {
        3
    }
}

/// `str_encoder_t::encode_int`.
#[inline]
pub(crate) fn encode_int(out: &mut Vec<u8>, v: i32) {
    let byte = |x: i32| u8::try_from(x & 0xFF).unwrap_or(0);
    if (-1131..=1131).contains(&v) {
        if (-107..=107).contains(&v) {
            out.push(byte(v.saturating_add(139)));
        } else if v > 0 {
            let w = v.saturating_sub(108);
            out.extend_from_slice(&[byte((w >> 8).saturating_add(247)), byte(w)]);
        } else {
            let w = v.saturating_neg().saturating_sub(108);
            out.extend_from_slice(&[byte((w >> 8).saturating_add(251)), byte(w)]);
        }
    } else {
        let w = v.clamp(-32768, 32767);
        out.extend_from_slice(&[28, byte(w >> 8), byte(w)]);
    }
}

/// The bytes of [`encode_int`], and their number (`1..=3`).
pub(crate) fn int_bytes(v: i32) -> ([u8; 3], usize) {
    let byte = |x: i32| u8::try_from(x & 0xFF).unwrap_or(0);
    if (-1131..=1131).contains(&v) {
        if (-107..=107).contains(&v) {
            ([byte(v.saturating_add(139)), 0, 0], 1)
        } else if v > 0 {
            let w = v.saturating_sub(108);
            ([byte((w >> 8).saturating_add(247)), byte(w), 0], 2)
        } else {
            let w = v.saturating_neg().saturating_sub(108);
            ([byte((w >> 8).saturating_add(251)), byte(w), 0], 2)
        }
    } else {
        let w = v.clamp(-32768, 32767);
        ([28, byte(w >> 8), byte(w)], 3)
    }
}

/// `number_t::in_int_range`.
fn in_int_range(v: f64) -> bool {
    // In the i16 range, checked first; `as` truncates toward zero.
    #[allow(clippy::cast_possible_truncation)]
    let t = v as i16;
    (-32768.0..=32767.0).contains(&v) && f64::from(t) == v
}

/// Encodes `v` as an integer or 16.16 fixed-point number into a 5-byte
/// stack buffer and returns `(bytes, len)`.
pub(crate) fn num_cs_bytes(v: f64) -> ([u8; 5], usize) {
    if in_int_range(v) {
        let (bytes, len) = int_bytes(to_int(v));
        ([bytes[0], bytes[1], bytes[2], 0, 0], len)
    } else {
        let f = (v * 65536.0).clamp(f64::from(i32::MIN), f64::from(i32::MAX));
        // Clamped to the i32 range; `as` truncates toward zero.
        #[allow(clippy::cast_possible_truncation)]
        let f = f as i32;
        let b = f.to_be_bytes();
        ([255, b[0], b[1], b[2], b[3]], 5)
    }
}

/// `str_encoder_t::encode_num_cs`: an integer form, or a 16.16 number.
pub(crate) fn encode_num_cs(out: &mut Vec<u8>, v: f64) {
    let (bytes, len) = num_cs_bytes(v);
    out.extend_from_slice(bytes.get(..len).unwrap_or(&[]));
}

/// `str_encoder_t::encode_op`.
pub(crate) fn encode_op(out: &mut Vec<u8>, op: u32) {
    let low = u8::try_from(op & 0xFF).unwrap_or(0);
    if op >= 256 {
        out.extend([12, low]);
    } else {
        out.push(low);
    }
}

/// `cff1_cs_opset_flatten_t`: the program with subroutines inlined,
/// numbers re-encoded, and hints dropped with `drop_hints`.
pub(crate) struct Flatten<'o> {
    pub out: &'o mut Vec<u8>,
    pub drop_hints: bool,
}

impl<'a> Ops<'a> for Flatten<'_> {
    fn flush_args_and_op(&mut self, op: u32, env: &mut Env<'a>) {
        if env.arg_start > 0 {
            encode_num_cs(self.out, env.width);
        }
        let hint = matches!(
            op,
            HSTEM | HSTEMHM | VSTEM | VSTEMHM | HINTMASK | CNTRMASK | DOTSECTION
        );
        if hint && self.drop_hints {
            env.clear_args();
            return;
        }
        self.flush_args(env);
        self.flush_op(op, env);
    }

    fn flush_args(&mut self, env: &mut Env<'a>) {
        for &v in env.args.get(env.arg_start..).unwrap_or(&[]) {
            encode_num_cs(self.out, v);
        }
        env.pop_n_args(env.args.len());
        env.clear_args();
    }

    fn flush_op(&mut self, op: u32, _env: &mut Env<'a>) {
        encode_op(self.out, op);
    }

    fn flush_hintmask(&mut self, op: u32, env: &mut Env<'a>) {
        self.flush_args_and_op(op, env);
        if !self.drop_hints {
            for i in 0..env.hintmask_size as usize {
                let b = env.byte(i);
                self.out.push(b);
            }
        }
    }
}

/// `cff1_cs_opset_seac_t`: the Standard encoding codes of `seac`'s base
/// and accent.
#[derive(Default)]
pub(crate) struct Seac {
    pub codes: Option<(u32, u32)>,
}

impl<'a> Ops<'a> for Seac {
    fn process_seac(&mut self, env: &mut Env<'a>) {
        let n = env.args.len();
        let at = |i: usize| env.args.get(i).copied().unwrap_or(0.0);
        let code = |v: f64| u32::from_ne_bytes(to_int(v).to_ne_bytes());
        self.codes = Some((code(at(n.saturating_sub(2))), code(at(n.saturating_sub(1)))));
    }
}

/// One token of a parsed program (`parsed_cs_op_t`): an operator, or a
/// run of numbers and path operators, with its bytes `start..end` in the
/// program.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tok {
    pub start: u32,
    pub end: u32,
    pub subr_num: u32,
    pub op: u16,
    pub hinting: bool,
}

const _: () = assert!(core::mem::size_of::<Tok>() == 16);

const INVALID_U16: u16 = 0xFFFF;
const RMOVETO_U16: u16 = 21;

/// A parsed program (`parsed_cs_str_t`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Parsed {
    pub values: Vec<Tok>,
    pub parsed: bool,
    pub hint_dropped: bool,
    /// The width, to be written first when hints are dropped.
    pub prefix: Option<f64>,
    pub has_calls: bool,
    /// Set when a byte offset or operator overflows `Tok` widths (`u32` / `u16`).
    pub overflow: bool,
    op_start: usize,
    /// Where the last token added starts, when it is a number.
    number_start: Option<usize>,
}

impl Parsed {
    /// Reserves initial `values` capacity from `byte_len` so parsing avoids
    /// incremental `grow_one` reallocations.
    pub(crate) fn reserve_for(&mut self, byte_len: usize) {
        if !self.parsed && self.values.capacity() == 0 && byte_len > 0 {
            // Few of the bytes are calls or hints.
            self.values
                .reserve((byte_len >> 4).clamp(4, MAX_INITIAL_RESERVE));
        }
    }

    /// Forgets the program but keeps the storage.
    pub(crate) fn restart(&mut self) {
        let mut values = core::mem::take(&mut self.values);
        values.clear();
        *self = Parsed {
            values,
            ..Parsed::default()
        };
    }

    /// Adds the operator or number that ends at `end`. Only calls, hints
    /// and `return` have a token of their own: nothing tells the others
    /// apart later, so those that follow each other share one, whose
    /// operator says whether there is a moveto among them.
    fn add_op(&mut self, op: u32, end: usize, subr_num: u32) {
        match op {
            CALLSUBR | CALLGSUBR | RETURN | HSTEM | VSTEM | HSTEMHM | VSTEMHM | HINTMASK
            | CNTRMASK | DOTSECTION => {}
            _ => {
                let number = op == SHORTINT || op == FIXEDCS || (32..=254).contains(&op);
                let moveto = matches!(op, RMOVETO | HMOVETO | VMOVETO);
                self.add_run(end, number.then_some(self.op_start), moveto);
                return;
            }
        }
        if self.parsed {
            return;
        }
        let (Ok(op16), Ok(start32), Ok(end32)) = (
            u16::try_from(op),
            u32::try_from(self.op_start),
            u32::try_from(end),
        ) else {
            self.overflow = true;
            return;
        };
        self.values.push(Tok {
            start: start32,
            end: end32,
            subr_num,
            op: op16,
            hinting: false,
        });
        self.op_start = end;
        self.number_start = None;
    }

    /// Adds the numbers and path operators up to `end`; the last of them
    /// is the number at `number_start`, if any.
    fn add_run(&mut self, end: usize, number_start: Option<usize>, moveto: bool) {
        if self.parsed {
            return;
        }
        let Ok(end32) = u32::try_from(end) else {
            self.overflow = true;
            return;
        };
        match self.values.last_mut() {
            Some(t) if t.op == INVALID_U16 || t.op == RMOVETO_U16 => {
                t.end = end32;
                if moveto {
                    t.op = RMOVETO_U16;
                }
            }
            _ => {
                let Ok(start32) = u32::try_from(self.op_start) else {
                    self.overflow = true;
                    return;
                };
                self.values.push(Tok {
                    op: if moveto { RMOVETO_U16 } else { INVALID_U16 },
                    start: start32,
                    end: end32,
                    hinting: false,
                    subr_num: 0,
                });
            }
        }
        self.op_start = end;
        self.number_start = number_start;
    }

    fn has_immediate_subr_number(&self) -> bool {
        self.parsed || self.number_start.is_some()
    }

    fn add_call_op(&mut self, op: u32, end: usize, subr_num: u32) {
        if self.parsed {
            return;
        }
        self.has_calls = true;
        // The number is written anew, so its token goes.
        if let (Some(at), Some(t)) = (self.number_start, self.values.last_mut()) {
            let Ok(at32) = u32::try_from(at) else {
                self.overflow = true;
                return;
            };
            t.end = at32;
            if t.start == at32 {
                self.values.pop();
            }
        }
        self.add_op(op, end, subr_num);
    }

    /// `compact`: joins each run of adjacent tokens that are not calls,
    /// have the same hint mark and span at most 255 bytes into one token
    /// (with an invalid operator). The encoded program is the same.
    pub fn compact(&mut self) {
        let is_call = |t: &Tok| u32::from(t.op) == CALLSUBR || u32::from(t.op) == CALLGSUBR;
        let len = self.values.len();
        let mut write = 0usize;
        for read in 0..len {
            let Some(t) = self.values.get(read).copied() else {
                break;
            };
            if let Some(prev_idx) = write.checked_sub(1)
                && let Some(j) = self.values.get_mut(prev_idx)
                && !is_call(j)
                && !is_call(&t)
                && j.hinting == t.hinting
                && j.end == t.start
                && t.end.saturating_sub(j.start) <= 255
            {
                j.end = t.end;
                j.op = INVALID_U16;
                continue;
            }
            if write != read
                && let Some(dst) = self.values.get_mut(write)
            {
                *dst = t;
            }
            write = write.saturating_add(1);
        }
        self.values.truncate(write);
    }

    /// `at_end`: whether token `pos` is the last before `return`.
    pub fn at_end(&self, pos: usize) -> bool {
        let next = pos.saturating_add(1);
        next >= self.values.len()
            || self
                .values
                .get(next)
                .is_some_and(|t| u32::from(t.op) == RETURN)
    }
}

/// Subroutine indices below the INDEX count are dense in a `BitSet`. Outlying
/// references go into `extra` so malformed inputs keep their exact behavior.
/// A zero limit uses only `extra`.
pub(crate) struct SubrClosure {
    pub(crate) limit: usize,
    pub(crate) marked: BitSet,
    pub(crate) extra: BTreeSet<u32>,
}

impl SubrClosure {
    pub(crate) fn new(limit: usize) -> Self {
        Self {
            limit,
            marked: BitSet::new(),
            extra: BTreeSet::new(),
        }
    }

    pub(crate) fn insert(&mut self, subr: u32) -> bool {
        if (subr as usize) < self.limit {
            if self.marked.capacity() == 0 {
                self.marked.reserve_bits(self.limit);
            }
            self.marked.insert(subr)
        } else {
            self.extra.insert(subr)
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.marked.iter().chain(self.extra.iter().copied())
    }

    pub(crate) fn len(&self) -> usize {
        usize::try_from(self.marked.len())
            .unwrap_or(0)
            .saturating_add(self.extra.len())
    }
}

/// On-demand subroutine slot storage for unprepared subsetting, avoiding
/// `Parsed` allocation for uncalled subroutines.
pub(crate) struct SparseSubrs {
    len: usize,
    slots: Vec<u32>,
    items: Vec<Parsed>,
}

impl SparseSubrs {
    pub(crate) fn new(len: usize) -> Self {
        Self {
            len,
            slots: Vec::new(),
            items: Vec::new(),
        }
    }

    /// The subroutines used, by number.
    #[cfg(test)]
    pub(crate) fn iter(&self) -> impl Iterator<Item = (u32, &Parsed)> + '_ {
        (0u32..)
            .zip(&self.slots)
            .filter_map(|(num, &idx)| Some((num, self.items.get(idx as usize)?)))
    }

    pub(crate) fn get(&self, num: u32) -> Option<&Parsed> {
        self.slots
            .get(num as usize)
            .copied()
            .filter(|&idx| idx != u32::MAX)
            .and_then(|idx| self.items.get(idx as usize))
    }

    pub(crate) fn get_mut(&mut self, num: u32) -> Option<&mut Parsed> {
        self.slots
            .get(num as usize)
            .copied()
            .filter(|&idx| idx != u32::MAX)
            .and_then(|idx| self.items.get_mut(idx as usize))
    }

    pub(crate) fn get_mut_or_insert(&mut self, num: u32) -> Option<&mut Parsed> {
        let idx_u = num as usize;
        if idx_u >= self.len {
            return None;
        }
        if self.slots.is_empty() {
            self.slots = vec![u32::MAX; self.len];
        }
        let slot = self.slots.get_mut(idx_u)?;
        if *slot == u32::MAX {
            if self.items.capacity() == 0 {
                self.items.reserve(self.len.min(64));
            }
            let new_idx = u32::try_from(self.items.len()).ok()?;
            self.items.push(Parsed::default());
            *slot = new_idx;
        }
        self.items.get_mut(*slot as usize)
    }
}

/// Mutable subroutine bank passed into [`Programs`].
pub(crate) enum SubrMut<'p> {
    Dense(&'p mut [Parsed]),
    Sparse(&'p mut SparseSubrs),
}

impl SubrMut<'_> {
    fn get_mut(&mut self, num: u32) -> Option<&mut Parsed> {
        match self {
            SubrMut::Dense(slice) => slice.get_mut(num as usize),
            SubrMut::Sparse(sparse) => sparse.get_mut(num),
        }
    }

    fn get_mut_or_insert(&mut self, num: u32) -> Option<&mut Parsed> {
        match self {
            SubrMut::Dense(slice) => slice.get_mut(num as usize),
            SubrMut::Sparse(sparse) => sparse.get_mut_or_insert(num),
        }
    }
}

/// The parsed charstrings and subroutines of one Font DICT's view: the
/// program a context names.
pub(crate) struct Programs<'p> {
    pub charstring: &'p mut Parsed,
    pub gsubrs: SubrMut<'p>,
    pub lsubrs: SubrMut<'p>,
}

impl Programs<'_> {
    pub fn get(&mut self, kind: Kind, num: u32) -> Option<&mut Parsed> {
        match kind {
            Kind::CharString => Some(&mut *self.charstring),
            Kind::Global => self.gsubrs.get_mut(num),
            Kind::Local => self.lsubrs.get_mut(num),
        }
    }

    fn get_or_insert(&mut self, kind: Kind, num: u32) -> Option<&mut Parsed> {
        match kind {
            Kind::CharString => Some(&mut *self.charstring),
            Kind::Global => self.gsubrs.get_mut_or_insert(num),
            Kind::Local => self.lsubrs.get_mut_or_insert(num),
        }
    }
}

/// One step of a non-cached charstring or subroutine program referencing the
/// original byte slice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DirectStep {
    Copy(u32, u32),
    LocalCall {
        num: u32,
        op_start: u32,
        op_end: u32,
    },
    GlobalCall {
        num: u32,
        op_start: u32,
        op_end: u32,
    },
}

/// Metadata for a parsed program without intermediate byte copies.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DirectProg {
    pub prefix: ([u8; 5], u8),
    /// When `steps_end == u32::MAX`, `steps_start` is the plain byte length
    /// `0..steps_start` of the source program.
    pub steps_start: u32,
    pub steps_end: u32,
    pub max_len: u32,
}

const ACTIVE_SUBR_BIT: u32 = 0x8000_0000;

#[derive(Clone, Copy)]
enum DirectSlot {
    Unvisited,
    Active(usize),
    Parsed,
}

const SUMMARY_SKIP_SAFE: u8 = 1 << 0;
const SUMMARY_CLEARS_ARGS: u8 = 1 << 1;
const SUMMARY_CALLS_LOCAL: u8 = 1 << 2;
const SUMMARY_HAS_STEM_OR_HINT: u8 = 1 << 3;

/// Compact execution summary recorded when a subroutine is first parsed in
/// [`parse_direct`], allowing pure repeated calls to skip re-parsing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SubrSummary {
    pub op_count: u32,
    pub max_pre_clear_args: u16,
    pub max_rel_depth: u8,
    pub flags: u8,
}

impl SubrSummary {
    #[inline]
    pub(crate) fn is_skip_safe(self) -> bool {
        self.flags & SUMMARY_SKIP_SAFE != 0
    }
}

/// On-demand direct-step subroutine storage for `!drop_hints` unprepared
/// subsetting, bypassing `Parsed::values: Vec<Tok>`.
pub(crate) struct DirectSubrs {
    len: usize,
    slots: Vec<u32>,
    programs: Vec<DirectProg>,
    summaries: Vec<SubrSummary>,
    steps: Vec<DirectStep>,
}

impl DirectSubrs {
    pub(crate) fn new(len: usize) -> Self {
        Self {
            len,
            slots: Vec::new(),
            programs: Vec::new(),
            summaries: Vec::new(),
            steps: Vec::new(),
        }
    }

    pub(crate) fn get(&self, num: u32) -> Option<DirectProg> {
        let slot = self.slots.get(num as usize).copied()?;
        if slot == u32::MAX || slot & ACTIVE_SUBR_BIT != 0 {
            return None;
        }
        self.programs.get(slot as usize).copied()
    }

    #[cfg(test)]
    pub(crate) fn summary(&self, num: u32) -> Option<SubrSummary> {
        let slot = self.slots.get(num as usize).copied()?;
        if slot == u32::MAX || slot & ACTIVE_SUBR_BIT != 0 {
            return None;
        }
        self.summaries.get(slot as usize).copied()
    }

    pub(crate) fn steps_slice(&self, prog: DirectProg) -> &[DirectStep] {
        if prog.steps_end == u32::MAX {
            return &[];
        }
        self.steps
            .get(prog.steps_start as usize..prog.steps_end as usize)
            .unwrap_or(&[])
    }

    fn slot_state_and_summary(&self, num: u32) -> Option<(DirectSlot, Option<SubrSummary>)> {
        let idx = num as usize;
        if idx >= self.len {
            return None;
        }
        let Some(&slot) = self.slots.get(idx) else {
            return Some((DirectSlot::Unvisited, None));
        };
        if slot == u32::MAX {
            Some((DirectSlot::Unvisited, None))
        } else if slot & ACTIVE_SUBR_BIT != 0 {
            Some((DirectSlot::Active((slot & !ACTIVE_SUBR_BIT) as usize), None))
        } else {
            Some((
                DirectSlot::Parsed,
                self.summaries.get(slot as usize).copied(),
            ))
        }
    }

    #[cfg(test)]
    fn slot_state(&self, num: u32) -> Option<DirectSlot> {
        self.slot_state_and_summary(num).map(|(s, _)| s)
    }

    fn mark_active(&mut self, num: u32, frame_idx: usize) -> bool {
        let idx = num as usize;
        if idx >= self.len {
            return false;
        }
        if self.slots.is_empty() {
            self.slots = vec![u32::MAX; self.len];
        }
        let Ok(f32) = u32::try_from(frame_idx) else {
            return false;
        };
        if f32 & ACTIVE_SUBR_BIT != 0 {
            return false;
        }
        let Some(slot) = self.slots.get_mut(idx) else {
            return false;
        };
        *slot = ACTIVE_SUBR_BIT | f32;
        true
    }

    #[cfg(test)]
    fn commit(&mut self, num: u32, prog: DirectProg, frame_steps: &[DirectStep]) -> bool {
        self.commit_with_summary(num, prog, frame_steps, SubrSummary::default())
    }

    fn commit_with_summary(
        &mut self,
        num: u32,
        prog: DirectProg,
        frame_steps: &[DirectStep],
        summary: SubrSummary,
    ) -> bool {
        let Some(slot) = self.slots.get_mut(num as usize) else {
            return false;
        };
        if self.programs.capacity() == 0 {
            let cap = self.len.min(64);
            self.programs.reserve(cap);
            self.summaries.reserve(cap);
        }
        let Ok(prog_idx) = u32::try_from(self.programs.len()) else {
            return false;
        };
        if prog_idx & ACTIVE_SUBR_BIT != 0 {
            return false;
        }
        let mut final_prog = prog;
        if prog.steps_end != u32::MAX {
            if self.steps.capacity() == 0 {
                self.steps.reserve(self.len.min(64).saturating_mul(4));
            }
            let Ok(start) = u32::try_from(self.steps.len()) else {
                return false;
            };
            self.steps.extend_from_slice(frame_steps);
            let Ok(end) = u32::try_from(self.steps.len()) else {
                return false;
            };
            if end == u32::MAX {
                return false;
            }
            final_prog.steps_start = start;
            final_prog.steps_end = end;
        }
        self.programs.push(final_prog);
        self.summaries.push(summary);
        *slot = prog_idx;
        true
    }
}

#[derive(Default)]
pub(crate) struct DirectEmit {
    span_start: u32,
    op_end: u32,
    number_start: Option<u32>,
    steps_start: u32,
    max_len: u32,
    has_calls: bool,
    started: bool,
    overflow: bool,
}

impl DirectEmit {
    fn with_steps_start(steps_start: usize) -> Option<Self> {
        let start32 = u32::try_from(steps_start).ok()?;
        Some(Self {
            steps_start: start32,
            ..Self::default()
        })
    }

    fn add_run(&mut self, end: usize, number_start: Option<usize>) -> bool {
        let Ok(end32) = u32::try_from(end) else {
            self.overflow = true;
            return true;
        };
        let ns32 = match number_start {
            Some(ns) => match u32::try_from(ns) {
                Ok(v) => Some(v),
                Err(_) => {
                    self.overflow = true;
                    return true;
                }
            },
            None => None,
        };
        self.op_end = end32;
        self.number_start = ns32;
        self.started = true;
        false
    }

    fn add_op(&mut self, op: u32, end: usize) -> bool {
        let is_number = op == SHORTINT || op == FIXEDCS || (32..=254).contains(&op);
        let number_start = is_number.then_some(self.op_end as usize);
        self.add_run(end, number_start)
    }

    fn add_call_op(
        &mut self,
        op: u32,
        end: usize,
        subr_num: u32,
        steps: &mut Vec<DirectStep>,
    ) -> bool {
        let Ok(end32) = u32::try_from(end) else {
            self.overflow = true;
            return true;
        };
        if steps.len() >= u32::MAX as usize {
            self.overflow = true;
            return true;
        }
        let call_op_start = self.op_end;
        let copy_end = self.number_start.unwrap_or(call_op_start);
        if copy_end > self.span_start {
            steps.push(DirectStep::Copy(self.span_start, copy_end));
            self.max_len = self
                .max_len
                .saturating_add(copy_end.saturating_sub(self.span_start));
        }
        let step = if op == CALLSUBR {
            DirectStep::LocalCall {
                num: subr_num,
                op_start: call_op_start,
                op_end: end32,
            }
        } else {
            DirectStep::GlobalCall {
                num: subr_num,
                op_start: call_op_start,
                op_end: end32,
            }
        };
        steps.push(step);
        self.max_len = self
            .max_len
            .saturating_add(end32.saturating_sub(call_op_start))
            .saturating_add(3);
        self.span_start = end32;
        self.op_end = end32;
        self.number_start = None;
        self.has_calls = true;
        self.started = true;
        false
    }

    fn finish(mut self, steps: &mut Vec<DirectStep>) -> Option<DirectProg> {
        if !self.has_calls {
            return Some(DirectProg {
                prefix: ([0; 5], 0),
                steps_start: self.op_end,
                steps_end: u32::MAX,
                max_len: self.op_end,
            });
        }
        if self.op_end > self.span_start {
            steps.push(DirectStep::Copy(self.span_start, self.op_end));
            self.max_len = self
                .max_len
                .saturating_add(self.op_end.saturating_sub(self.span_start));
        }
        let steps_end = u32::try_from(steps.len()).ok()?;
        if steps_end == u32::MAX {
            return None;
        }
        Some(DirectProg {
            prefix: ([0; 5], 0),
            steps_start: self.steps_start,
            steps_end,
            max_len: self.max_len,
        })
    }
}

enum ActiveFrame {
    Parsed,
    Recording {
        kind: Kind,
        num: u32,
        emit: DirectEmit,
    },
}

#[derive(Clone, Copy, Default)]
struct FrameSummaryState {
    entry_ops: u32,
    entry_depth: u8,
    max_depth: u8,
    has_stem_or_hint: bool,
    calls_local: bool,
    clears_args: bool,
    cur_args: u16,
    max_pre_clear_args: u16,
}

/// Reusable call-stack scratch for [`DirectPrograms`] and [`parse_direct`] across glyphs.
#[derive(Default)]
pub(crate) struct DirectScratch {
    frames: Vec<ActiveFrame>,
    meta: Vec<FrameSummaryState>,
    steps: Vec<DirectStep>,
}

impl DirectScratch {
    pub(crate) fn restart(&mut self) {
        self.frames.clear();
        self.meta.clear();
        self.steps.clear();
    }
}

/// Byte classification for [`parse_direct`]'s branchless fast scan:
/// `0` = slow/special opcode, bits `0..3` = byte length (`1..=5`),
/// bit `3` (`0x08`) = clears operand stack (`PATH` or `MOVETO`).
const FAST_CLASS: [u8; 256] = {
    let mut t = [0u8; 256];
    let mut b = 0u8;
    loop {
        // In range: a byte indexes 256 entries.
        #[allow(clippy::indexing_slicing)]
        {
            t[b as usize] = match b {
                4..=8 | 21 | 22 | 24..=27 | 30 | 31 => 1 | 0x08,
                28 => 3,
                32..=246 => 1,
                247..=254 => 2,
                255 => 5,
                _ => 0,
            };
        }
        if b == u8::MAX {
            break t;
        }
        b = b.wrapping_add(1);
    }
};

#[inline]
fn number_int(b: &[u8]) -> Option<i32> {
    Some(match *b {
        [op @ 32..=246] => i32::from(op).wrapping_sub(139),
        [op @ 247..=250, b1] => {
            i32::from(u16::from_be_bytes([op.wrapping_sub(247), b1])).wrapping_add(108)
        }
        [op @ 251..=254, b1] => i32::from(u16::from_be_bytes([op.wrapping_sub(251), b1]))
            .wrapping_neg()
            .wrapping_sub(108),
        [28, a, b1] => i32::from(i16::from_be_bytes([a, b1])),
        [255, a, b1, c, d] => {
            let v = f64::from(i32::from_be_bytes([a, b1, c, d])) / 65536.0;
            checked_int(v)?
        }
        _ => return None,
    })
}

/// Fused `!drop_hints` unprepared CFF1 charstring parser and subroutine closure
/// collector, avoiding `f64` argument conversions and skipping pure already-parsed
/// subroutines via [`SubrSummary`].
pub(crate) fn parse_direct<'a>(
    env: &mut Env<'a>,
    cs_steps: &mut Vec<DirectStep>,
    gsubrs: &mut DirectSubrs,
    lsubrs: &mut DirectSubrs,
    gclosure: &mut SubrClosure,
    lclosure: &mut SubrClosure,
    scratch: &mut DirectScratch,
) -> Option<DirectProg> {
    scratch.restart();
    let mut cs_emit = DirectEmit::with_steps_start(cs_steps.len())?;
    let mut bytes = env.ctx.bytes;
    let mut off = 0usize;
    let mut arg_count = 0usize;
    let mut pending = 0usize;
    let mut last_raw = usize::MAX;
    let mut left = MAX_OPS;
    let mut ops_executed = 0u32;

    let flush_meta_clear = |meta: &mut [FrameSummaryState], pend: usize, stem_or_hint: bool| {
        if let Some(m) = meta.last_mut() {
            if !m.clears_args {
                let p16 = u16::try_from(pend).unwrap_or(u16::MAX);
                m.max_pre_clear_args = m.max_pre_clear_args.max(m.cur_args.saturating_add(p16));
            }
            m.clears_args = true;
            m.cur_args = 0;
            if stem_or_hint {
                m.has_stem_or_hint = true;
            }
        }
    };

    loop {
        if left >= 2 && off.saturating_add(4) < bytes.len() {
            let room = MAX_ARGS.saturating_sub(arg_count).saturating_sub(pending);
            if room >= 2 {
                let max_bytes = room
                    .saturating_sub(1)
                    .min((left as usize).saturating_sub(1));
                let chunk_end = bytes
                    .len()
                    .saturating_sub(4)
                    .min(off.saturating_add(max_bytes));
                let chunk = bytes.get(..chunk_end).unwrap_or(&[]);
                let mut ops = 0u32;
                let mut first_peak = pending;
                let mut cleared = false;
                while let Some(&b) = chunk.get(off) {
                    let code = FAST_CLASS.get(usize::from(b)).copied().unwrap_or(0);
                    if code == 0 {
                        break;
                    }
                    let step = usize::from(code & 7);
                    let is_op = (code & 8) != 0;
                    let next = off.saturating_add(step);
                    let next_pending = if is_op { 0 } else { pending.saturating_add(1) };
                    if !cleared {
                        first_peak = first_peak.max(next_pending);
                    }
                    cleared |= is_op;
                    last_raw = if is_op { usize::MAX } else { off };
                    pending = next_pending;
                    off = next;
                    ops = ops.saturating_add(1);
                }
                left = left.saturating_sub(ops);
                ops_executed = ops_executed.saturating_add(ops);
                if cleared {
                    arg_count = 0;
                    if let Some(m) = scratch.meta.last_mut() {
                        if !m.clears_args {
                            let fp16 = u16::try_from(first_peak).unwrap_or(u16::MAX);
                            m.max_pre_clear_args =
                                m.max_pre_clear_args.max(m.cur_args.saturating_add(fp16));
                        }
                        m.clears_args = true;
                        m.cur_args = 0;
                    }
                }
            }
        }

        if left == 0 {
            return None;
        }
        let &b = bytes.get(off)?;

        if b >= 32 {
            let class = CLASS.get(usize::from(b)).copied().unwrap_or(0);
            let end = off.saturating_add(usize::from(class));
            if u32::from(b) == FIXEDCS && end > bytes.len() {
                // `Env::push_fixed`: fewer than 4 trailing bytes is a no-op except `op_end`/`number_start`.
                last_raw = off;
                off = off.saturating_add(1);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
                continue;
            }
            if end > bytes.len() {
                return None;
            }
            if arg_count.saturating_add(pending) >= MAX_ARGS {
                return None;
            }
            last_raw = off;
            off = end;
            pending = pending.saturating_add(1);
            left = left.saturating_sub(1);
            ops_executed = ops_executed.saturating_add(1);
            continue;
        }

        match b {
            4..=8 | 21 | 22 | 24..=27 | 30 | 31 => {
                flush_meta_clear(&mut scratch.meta, pending, false);
                arg_count = 0;
                pending = 0;
                last_raw = usize::MAX;
                off = off.saturating_add(1);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
            }
            28 => {
                let end = off.saturating_add(3);
                if end > bytes.len() || arg_count.saturating_add(pending) >= MAX_ARGS {
                    return None;
                }
                last_raw = off;
                off = end;
                pending = pending.saturating_add(1);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
            }
            1 | 18 | 3 | 23 => {
                let total = arg_count.saturating_add(pending);
                let stems = u32::try_from(total / 2).unwrap_or(u32::MAX);
                if b == 1 || b == 18 {
                    env.hstem_count = env.hstem_count.saturating_add(stems);
                } else {
                    env.vstem_count = env.vstem_count.saturating_add(stems);
                }
                flush_meta_clear(&mut scratch.meta, pending, true);
                arg_count = 0;
                pending = 0;
                last_raw = usize::MAX;
                off = off.saturating_add(1);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
            }
            19 | 20 => {
                let total = arg_count.saturating_add(pending);
                if !env.seen_hintmask {
                    let add_v = u32::try_from(total / 2).unwrap_or(u32::MAX);
                    env.vstem_count = env.vstem_count.saturating_add(add_v);
                    env.hintmask_size = env
                        .hstem_count
                        .saturating_add(env.vstem_count)
                        .saturating_add(7)
                        >> 3;
                    env.seen_hintmask = true;
                }
                let next_off = off
                    .saturating_add(1)
                    .saturating_add(env.hintmask_size as usize);
                if next_off > bytes.len() {
                    return None;
                }
                flush_meta_clear(&mut scratch.meta, pending, true);
                arg_count = 0;
                pending = 0;
                last_raw = usize::MAX;
                off = next_off;
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
            }
            14 => {
                // ENDCHAR
                let end = off.saturating_add(1);
                left = left.saturating_sub(1);
                if left == 0 {
                    return None;
                }
                let end32 = u32::try_from(end).ok()?;
                if scratch.frames.len() != env.calls.len() {
                    return None;
                }
                if let Some(top) = scratch.frames.last_mut() {
                    if let ActiveFrame::Recording { emit, .. } = top {
                        emit.op_end = end32;
                        emit.number_start = None;
                        emit.started = true;
                    }
                } else {
                    cs_emit.op_end = end32;
                    cs_emit.number_start = None;
                    cs_emit.started = true;
                }
                while let Some(frame) = scratch.frames.pop() {
                    let _ = scratch.meta.pop();
                    if let ActiveFrame::Recording { kind, num, emit } = frame {
                        let steps_start = emit.steps_start as usize;
                        let prog = emit.finish(&mut scratch.steps)?;
                        let frame_steps = scratch.steps.get(steps_start..).unwrap_or(&[]);
                        let ok = match kind {
                            Kind::Global => gsubrs.commit_with_summary(
                                num,
                                prog,
                                frame_steps,
                                SubrSummary::default(),
                            ),
                            Kind::Local => lsubrs.commit_with_summary(
                                num,
                                prog,
                                frame_steps,
                                SubrSummary::default(),
                            ),
                            Kind::CharString => false,
                        };
                        scratch.steps.truncate(steps_start);
                        if !ok {
                            return None;
                        }
                    }
                }
                return cs_emit.finish(cs_steps);
            }
            10 | 29 => {
                // CALLSUBR (10) / CALLGSUBR (29)
                let is_local = b == 10;
                let call_op = u32::from(b);
                let is_parsed_frame = matches!(scratch.frames.last(), Some(ActiveFrame::Parsed));
                if !is_parsed_frame && last_raw == usize::MAX {
                    return None;
                }
                if pending == 0 || last_raw == usize::MAX {
                    return None;
                }
                let subr_slice = bytes.get(last_raw..off)?;
                let subr_int = number_int(subr_slice)?;
                let net = pending.saturating_sub(1);
                if let Some(m) = scratch.meta.last_mut() {
                    let push16 = u16::try_from(pending).unwrap_or(u16::MAX);
                    if !m.clears_args {
                        m.max_pre_clear_args =
                            m.max_pre_clear_args.max(m.cur_args.saturating_add(push16));
                    }
                    let net16 = u16::try_from(net).unwrap_or(u16::MAX);
                    m.cur_args = m.cur_args.saturating_add(net16);
                    if is_local {
                        m.calls_local = true;
                    }
                }
                arg_count = arg_count.saturating_add(net);
                pending = 0;

                let subrs_idx = if is_local { env.lsubrs } else { env.gsubrs };
                let biased = i64::from(subr_int).saturating_add(i64::from(bias(subrs_idx.len())));
                let subr_num = u32::try_from(biased)
                    .ok()
                    .filter(|&n| n < subrs_idx.len() && env.calls.len() < MAX_CALLS)?;

                let call_end = off.saturating_add(1);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
                if left == 0 {
                    return None;
                }

                if !is_parsed_frame {
                    let off32 = u32::try_from(off).ok()?;
                    let ns32 = u32::try_from(last_raw).ok()?;
                    let (emit, steps) = match scratch.frames.last_mut() {
                        None => (&mut cs_emit, &mut *cs_steps),
                        Some(ActiveFrame::Recording { emit, .. }) => (emit, &mut scratch.steps),
                        Some(ActiveFrame::Parsed) => return None,
                    };
                    emit.op_end = off32;
                    emit.number_start = Some(ns32);
                    if emit.add_call_op(call_op, call_end, subr_num, steps) {
                        return None;
                    }
                }
                if is_local {
                    lclosure.insert(subr_num);
                } else {
                    gclosure.insert(subr_num);
                }
                last_raw = usize::MAX;

                let state_summary = if is_local {
                    lsubrs.slot_state_and_summary(subr_num)
                } else {
                    gsubrs.slot_state_and_summary(subr_num)
                };
                let (state, summary_opt) = state_summary?;

                match state {
                    DirectSlot::Parsed => {
                        if let Some(sum) = summary_opt
                            && sum.is_skip_safe()
                            && left > sum.op_count
                            && env
                                .calls
                                .len()
                                .saturating_add(usize::from(sum.max_rel_depth))
                                <= MAX_CALLS
                            && arg_count.saturating_add(usize::from(sum.max_pre_clear_args))
                                <= MAX_ARGS
                        {
                            left = left.saturating_sub(sum.op_count);
                            ops_executed = ops_executed.saturating_add(sum.op_count);
                            arg_count = 0;
                            if let Some(m) = scratch.meta.last_mut() {
                                if !m.clears_args {
                                    m.max_pre_clear_args = m
                                        .max_pre_clear_args
                                        .max(m.cur_args.saturating_add(sum.max_pre_clear_args));
                                }
                                m.clears_args = true;
                                m.cur_args = 0;
                                let reached = u8::try_from(env.calls.len())
                                    .unwrap_or(u8::MAX)
                                    .saturating_add(sum.max_rel_depth);
                                m.max_depth = m.max_depth.max(reached);
                                if is_local || (sum.flags & SUMMARY_CALLS_LOCAL != 0) {
                                    m.calls_local = true;
                                }
                            }
                            off = call_end;
                            continue;
                        }
                        let next_bytes = subrs_idx.get(subr_num).unwrap_or(&[]);
                        env.calls.push(Ctx {
                            bytes,
                            off: call_end,
                            kind: if is_local { Kind::Local } else { Kind::Global },
                            subr_num,
                        });
                        let depth = u8::try_from(env.calls.len()).unwrap_or(u8::MAX);
                        if let Some(m) = scratch.meta.last_mut() {
                            m.max_depth = m.max_depth.max(depth);
                        }
                        scratch.frames.push(ActiveFrame::Parsed);
                        scratch.meta.push(FrameSummaryState {
                            entry_ops: ops_executed,
                            entry_depth: depth,
                            max_depth: depth,
                            calls_local: is_local,
                            ..FrameSummaryState::default()
                        });
                        bytes = next_bytes;
                        off = 0;
                    }
                    DirectSlot::Active(frame_idx) => {
                        let active_started = match scratch.frames.get(frame_idx) {
                            Some(ActiveFrame::Recording { emit, .. }) => {
                                emit.started || emit.overflow
                            }
                            _ => true,
                        };
                        if active_started {
                            return None;
                        }
                        // Unstarted frame cannot legitimately occur after `has_immediate_subr_number`,
                        // but preserve `DirectPrograms` parity if encountered.
                        return None;
                    }
                    DirectSlot::Unvisited => {
                        let frame_idx = scratch.frames.len();
                        let emit = DirectEmit::with_steps_start(scratch.steps.len())?;
                        let kind = if is_local { Kind::Local } else { Kind::Global };
                        let ok = if is_local {
                            lsubrs.mark_active(subr_num, frame_idx)
                        } else {
                            gsubrs.mark_active(subr_num, frame_idx)
                        };
                        if !ok {
                            return None;
                        }
                        let next_bytes = subrs_idx.get(subr_num).unwrap_or(&[]);
                        env.calls.push(Ctx {
                            bytes,
                            off: call_end,
                            kind,
                            subr_num,
                        });
                        let depth = u8::try_from(env.calls.len()).unwrap_or(u8::MAX);
                        if let Some(m) = scratch.meta.last_mut() {
                            m.max_depth = m.max_depth.max(depth);
                        }
                        scratch.frames.push(ActiveFrame::Recording {
                            kind,
                            num: subr_num,
                            emit,
                        });
                        scratch.meta.push(FrameSummaryState {
                            entry_ops: ops_executed,
                            entry_depth: depth,
                            max_depth: depth,
                            calls_local: is_local,
                            ..FrameSummaryState::default()
                        });
                        bytes = next_bytes;
                        off = 0;
                    }
                }
            }
            11 => {
                // RETURN
                let end = off.saturating_add(1);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
                if left == 0 {
                    return None;
                }
                let caller = env.calls.pop()?;
                let frame = scratch.frames.pop()?;
                let mut child_meta = scratch.meta.pop()?;
                let pend16 = u16::try_from(pending).unwrap_or(u16::MAX);
                if !child_meta.clears_args {
                    child_meta.max_pre_clear_args = child_meta
                        .max_pre_clear_args
                        .max(child_meta.cur_args.saturating_add(pend16));
                }
                child_meta.cur_args = child_meta.cur_args.saturating_add(pend16);
                arg_count = arg_count.saturating_add(pending);
                pending = 0;
                last_raw = usize::MAX;

                if let ActiveFrame::Recording {
                    kind,
                    num,
                    mut emit,
                } = frame
                {
                    if emit.add_op(RETURN, end) {
                        return None;
                    }
                    let steps_start = emit.steps_start as usize;
                    let prog = emit.finish(&mut scratch.steps)?;
                    let frame_steps = scratch.steps.get(steps_start..).unwrap_or(&[]);
                    let mut flags = 0u8;
                    if child_meta.clears_args {
                        flags |= SUMMARY_CLEARS_ARGS;
                    }
                    if child_meta.calls_local {
                        flags |= SUMMARY_CALLS_LOCAL;
                    }
                    if child_meta.has_stem_or_hint {
                        flags |= SUMMARY_HAS_STEM_OR_HINT;
                    }
                    let skip_safe = !child_meta.has_stem_or_hint
                        && child_meta.clears_args
                        && child_meta.cur_args == 0
                        && (kind == Kind::Local || !child_meta.calls_local);
                    if skip_safe {
                        flags |= SUMMARY_SKIP_SAFE;
                    }
                    let summary = SubrSummary {
                        op_count: ops_executed.saturating_sub(child_meta.entry_ops),
                        max_pre_clear_args: child_meta.max_pre_clear_args,
                        max_rel_depth: child_meta
                            .max_depth
                            .saturating_sub(child_meta.entry_depth)
                            .saturating_add(1),
                        flags,
                    };
                    let ok = match kind {
                        Kind::Global => gsubrs.commit_with_summary(num, prog, frame_steps, summary),
                        Kind::Local => lsubrs.commit_with_summary(num, prog, frame_steps, summary),
                        Kind::CharString => false,
                    };
                    scratch.steps.truncate(steps_start);
                    if !ok {
                        return None;
                    }
                }

                if let Some(parent) = scratch.meta.last_mut() {
                    parent.max_depth = parent.max_depth.max(child_meta.max_depth);
                    parent.has_stem_or_hint |= child_meta.has_stem_or_hint;
                    parent.calls_local |= child_meta.calls_local;
                    if !parent.clears_args {
                        parent.max_pre_clear_args = parent.max_pre_clear_args.max(
                            parent
                                .cur_args
                                .saturating_add(child_meta.max_pre_clear_args),
                        );
                    }
                    if child_meta.clears_args {
                        parent.clears_args = true;
                        parent.cur_args = child_meta.cur_args;
                    } else {
                        parent.cur_args = parent.cur_args.saturating_add(child_meta.cur_args);
                    }
                }

                bytes = caller.bytes;
                off = caller.off;
            }
            12 => {
                // 2-byte escape operator
                let &op2 = bytes.get(off.saturating_add(1))?;
                if op2 == 0 {
                    // dotsection: preserves operand stack
                    if let Some(m) = scratch.meta.last_mut() {
                        let p16 = u16::try_from(pending).unwrap_or(u16::MAX);
                        m.cur_args = m.cur_args.saturating_add(p16);
                        if !m.clears_args {
                            m.max_pre_clear_args = m.max_pre_clear_args.max(m.cur_args);
                        }
                    }
                    arg_count = arg_count.saturating_add(pending);
                } else {
                    // hflex/flex/hflex1/flex1 or unknown 12 xx: clears operand stack
                    flush_meta_clear(&mut scratch.meta, pending, false);
                    arg_count = 0;
                }
                pending = 0;
                last_raw = usize::MAX;
                off = off.saturating_add(2);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
            }
            _ => {
                // Unknown single-byte opcode (0, 2, 9, 13, 15, 16, 17): clears args.
                flush_meta_clear(&mut scratch.meta, pending, false);
                arg_count = 0;
                pending = 0;
                last_raw = usize::MAX;
                off = off.saturating_add(1);
                left = left.saturating_sub(1);
                ops_executed = ops_executed.saturating_add(1);
            }
        }
    }
}

/// Target abstraction allowing [`SubrSubset`] and [`parse`] to drive either
/// [`Programs`] (`Vec<Tok>`) or [`DirectPrograms`] (zero-`Tok` direct steps).
pub(crate) trait SubrTarget {
    fn add_run(
        &mut self,
        cur: (Kind, u32),
        end: usize,
        number_start: Option<usize>,
        moveto: bool,
    ) -> bool;
    fn add_op(&mut self, cur: (Kind, u32), op: u32, end: usize) -> bool;
    fn has_immediate_subr_number(&mut self, cur: (Kind, u32)) -> bool;
    fn add_call_op(&mut self, cur: (Kind, u32), op: u32, end: usize, subr_num: u32) -> bool;
    fn on_return(&mut self, cur: (Kind, u32), end: usize) -> bool;
    fn on_endchar(&mut self, cur: (Kind, u32), end: usize);
    fn enter_subr(&mut self, kind: Kind, num: u32, byte_len: usize) -> bool;
    fn leave_subr(&mut self, kind: Kind, num: u32) -> bool;
    fn set_charstring_prefix(&mut self, _width: f64) {}
    fn complete(&mut self, cur: (Kind, u32), calls: &[Ctx<'_>]) -> bool;
    fn current_overflow(&mut self, cur: (Kind, u32)) -> bool;
}

impl SubrTarget for Programs<'_> {
    fn add_run(
        &mut self,
        cur: (Kind, u32),
        end: usize,
        number_start: Option<usize>,
        moveto: bool,
    ) -> bool {
        let Some(p) = self.get(cur.0, cur.1) else {
            return false;
        };
        p.add_run(end, number_start, moveto);
        p.overflow
    }

    fn add_op(&mut self, cur: (Kind, u32), op: u32, end: usize) -> bool {
        let Some(p) = self.get(cur.0, cur.1) else {
            return false;
        };
        p.add_op(op, end, 0);
        p.overflow
    }

    fn has_immediate_subr_number(&mut self, cur: (Kind, u32)) -> bool {
        self.get(cur.0, cur.1)
            .is_some_and(|p| p.has_immediate_subr_number())
    }

    fn add_call_op(&mut self, cur: (Kind, u32), op: u32, end: usize, subr_num: u32) -> bool {
        let Some(p) = self.get(cur.0, cur.1) else {
            return false;
        };
        p.add_call_op(op, end, subr_num);
        p.overflow
    }

    fn on_return(&mut self, cur: (Kind, u32), end: usize) -> bool {
        let Some(p) = self.get(cur.0, cur.1) else {
            return false;
        };
        p.add_op(RETURN, end, 0);
        p.parsed = true;
        p.overflow
    }

    fn on_endchar(&mut self, cur: (Kind, u32), end: usize) {
        if let Some(p) = self.get(cur.0, cur.1) {
            p.add_op(ENDCHAR, end, 0);
            p.parsed = true;
        }
    }

    fn enter_subr(&mut self, kind: Kind, num: u32, byte_len: usize) -> bool {
        let Some(p) = self.get_or_insert(kind, num) else {
            return false;
        };
        if (!p.parsed && !p.values.is_empty()) || p.overflow {
            return false;
        }
        if !p.parsed {
            p.reserve_for(byte_len);
        }
        true
    }

    fn leave_subr(&mut self, kind: Kind, num: u32) -> bool {
        self.get(kind, num).is_some_and(|p| !p.overflow)
    }

    fn set_charstring_prefix(&mut self, width: f64) {
        self.charstring.prefix = Some(width);
    }

    fn complete(&mut self, cur: (Kind, u32), calls: &[Ctx<'_>]) -> bool {
        if let Some(p) = self.get(cur.0, cur.1) {
            p.parsed = true;
        }
        for c in calls {
            match self.get(c.kind, c.subr_num) {
                Some(p) => p.parsed = true,
                None => return false,
            }
        }
        true
    }

    fn current_overflow(&mut self, cur: (Kind, u32)) -> bool {
        self.get(cur.0, cur.1).is_some_and(|p| p.overflow)
    }
}

/// Zero-`Tok` direct-step target for `!drop_hints` unprepared CFF1 subsetting.
#[cfg(test)]
pub(crate) struct DirectPrograms<'p> {
    pub cs_prog: Option<DirectProg>,
    cs_emit: DirectEmit,
    cs_steps: &'p mut Vec<DirectStep>,
    gsubrs: &'p mut DirectSubrs,
    lsubrs: &'p mut DirectSubrs,
    scratch: &'p mut DirectScratch,
}

#[cfg(test)]
impl<'p> DirectPrograms<'p> {
    pub(crate) fn new(
        cs_steps: &'p mut Vec<DirectStep>,
        gsubrs: &'p mut DirectSubrs,
        lsubrs: &'p mut DirectSubrs,
        scratch: &'p mut DirectScratch,
    ) -> Option<Self> {
        scratch.restart();
        let cs_emit = DirectEmit::with_steps_start(cs_steps.len())?;
        Some(Self {
            cs_prog: None,
            cs_emit,
            cs_steps,
            gsubrs,
            lsubrs,
            scratch,
        })
    }

    fn commit_subr(&mut self, kind: Kind, num: u32, emit: DirectEmit) -> bool {
        let steps_start = emit.steps_start as usize;
        let Some(prog) = emit.finish(&mut self.scratch.steps) else {
            return false;
        };
        let frame_steps = self.scratch.steps.get(steps_start..).unwrap_or(&[]);
        let ok = match kind {
            Kind::Global => self.gsubrs.commit(num, prog, frame_steps),
            Kind::Local => self.lsubrs.commit(num, prog, frame_steps),
            Kind::CharString => false,
        };
        self.scratch.steps.truncate(steps_start);
        ok
    }
}

#[cfg(test)]
impl SubrTarget for DirectPrograms<'_> {
    fn add_run(
        &mut self,
        _cur: (Kind, u32),
        end: usize,
        number_start: Option<usize>,
        _moveto: bool,
    ) -> bool {
        match self.scratch.frames.last_mut() {
            None => self.cs_emit.add_run(end, number_start),
            Some(ActiveFrame::Parsed) => false,
            Some(ActiveFrame::Recording { emit, .. }) => emit.add_run(end, number_start),
        }
    }

    fn add_op(&mut self, _cur: (Kind, u32), op: u32, end: usize) -> bool {
        match self.scratch.frames.last_mut() {
            None => self.cs_emit.add_op(op, end),
            Some(ActiveFrame::Parsed) => false,
            Some(ActiveFrame::Recording { emit, .. }) => emit.add_op(op, end),
        }
    }

    fn has_immediate_subr_number(&mut self, _cur: (Kind, u32)) -> bool {
        match self.scratch.frames.last() {
            None => self.cs_emit.number_start.is_some(),
            Some(ActiveFrame::Parsed) => true,
            Some(ActiveFrame::Recording { emit, .. }) => emit.number_start.is_some(),
        }
    }

    fn add_call_op(&mut self, _cur: (Kind, u32), op: u32, end: usize, subr_num: u32) -> bool {
        match self.scratch.frames.last_mut() {
            None => self.cs_emit.add_call_op(op, end, subr_num, self.cs_steps),
            Some(ActiveFrame::Parsed) => false,
            Some(ActiveFrame::Recording { emit, .. }) => {
                emit.add_call_op(op, end, subr_num, &mut self.scratch.steps)
            }
        }
    }

    fn on_return(&mut self, _cur: (Kind, u32), end: usize) -> bool {
        let Some(top) = self.scratch.frames.pop() else {
            return self.cs_emit.add_op(RETURN, end);
        };
        match top {
            ActiveFrame::Parsed => false,
            ActiveFrame::Recording {
                kind,
                num,
                mut emit,
            } => {
                if emit.add_op(RETURN, end) {
                    return true;
                }
                !self.commit_subr(kind, num, emit)
            }
        }
    }

    fn on_endchar(&mut self, _cur: (Kind, u32), end: usize) {
        match self.scratch.frames.last_mut() {
            None => {
                let _ = self.cs_emit.add_op(ENDCHAR, end);
            }
            Some(ActiveFrame::Parsed) => {}
            Some(ActiveFrame::Recording { emit, .. }) => {
                let _ = emit.add_op(ENDCHAR, end);
            }
        }
    }

    fn enter_subr(&mut self, kind: Kind, num: u32, _byte_len: usize) -> bool {
        let state = match kind {
            Kind::Global => self.gsubrs.slot_state(num),
            Kind::Local => self.lsubrs.slot_state(num),
            Kind::CharString => return false,
        };
        let Some(state) = state else {
            return false;
        };
        match state {
            DirectSlot::Parsed => {
                self.scratch.frames.push(ActiveFrame::Parsed);
                true
            }
            DirectSlot::Active(frame_idx) => {
                // Reject re-entering a frame that already started recording (recursive call).
                let active_started = match self.scratch.frames.get(frame_idx) {
                    Some(ActiveFrame::Recording { emit, .. }) => emit.started || emit.overflow,
                    _ => true,
                };
                !active_started
            }
            DirectSlot::Unvisited => {
                let frame_idx = self.scratch.frames.len();
                let Some(emit) = DirectEmit::with_steps_start(self.scratch.steps.len()) else {
                    return false;
                };
                let ok = match kind {
                    Kind::Global => self.gsubrs.mark_active(num, frame_idx),
                    Kind::Local => self.lsubrs.mark_active(num, frame_idx),
                    Kind::CharString => false,
                };
                if !ok {
                    return false;
                }
                self.scratch
                    .frames
                    .push(ActiveFrame::Recording { kind, num, emit });
                true
            }
        }
    }

    fn leave_subr(&mut self, _kind: Kind, _num: u32) -> bool {
        match self.scratch.frames.last() {
            None => !self.cs_emit.overflow,
            Some(ActiveFrame::Parsed) => true,
            Some(ActiveFrame::Recording { emit, .. }) => !emit.overflow,
        }
    }

    fn complete(&mut self, _cur: (Kind, u32), calls: &[Ctx<'_>]) -> bool {
        if self.scratch.frames.len() != calls.len() {
            return false;
        }
        while let Some(frame) = self.scratch.frames.pop() {
            if let ActiveFrame::Recording { kind, num, emit } = frame
                && !self.commit_subr(kind, num, emit)
            {
                return false;
            }
        }
        let cs_emit = core::mem::take(&mut self.cs_emit);
        let Some(prog) = cs_emit.finish(self.cs_steps) else {
            return false;
        };
        self.cs_prog = Some(prog);
        true
    }

    fn current_overflow(&mut self, _cur: (Kind, u32)) -> bool {
        match self.scratch.frames.last() {
            None => self.cs_emit.overflow,
            Some(ActiveFrame::Parsed) => false,
            Some(ActiveFrame::Recording { emit, .. }) => emit.overflow,
        }
    }
}

/// `cff1_cs_opset_subr_subset_t` with `subr_subset_param_t`: parses the
/// programs it runs and collects the subroutine closures.
pub(crate) struct SubrSubset<'c, P: SubrTarget> {
    pub programs: P,
    pub global_closure: Option<&'c mut SubrClosure>,
    pub local_closure: Option<&'c mut SubrClosure>,
    /// The program being parsed (`current_parsed_str`).
    pub current: (Kind, u32),
}

fn resolve_width_slice(env: &mut Env<'_>, slice: &[u8], has_width: bool) {
    if !env.processed_width {
        if has_width {
            let w = env
                .args
                .first()
                .copied()
                .or_else(|| number(slice).map(|(v, _)| v))
                .unwrap_or(0.0);
            env.width = w;
            env.has_width = true;
            env.arg_start = 1;
        }
        env.processed_width = true;
    }
}

impl<P: SubrTarget> SubrSubset<'_, P> {
    fn current_overflow(&mut self) -> bool {
        self.programs.current_overflow(self.current)
    }

    /// `set_current_str`.
    fn set_current(&mut self, env: &mut Env<'_>, calling: bool) {
        if env.in_error() {
            return;
        }
        let (kind, num) = (env.ctx.kind, env.ctx.subr_num);
        let ok = if calling {
            self.programs.enter_subr(kind, num, env.ctx.bytes.len())
        } else {
            self.programs.leave_subr(kind, num)
        };
        if ok {
            self.current = (kind, num);
        } else {
            env.set_error();
        }
    }

    fn call(&mut self, op: u32, kind: Kind, env: &mut Env<'_>) {
        let end = env.offset();
        if !self.programs.has_immediate_subr_number(self.current) {
            env.set_error();
            return;
        }
        env.call_subr(kind);
        if env.in_error() {
            return;
        }
        let num = env.ctx.subr_num;
        if self.programs.add_call_op(self.current, op, end, num) {
            env.set_error();
            return;
        }
        if kind == Kind::Local {
            if let Some(c) = self.local_closure.as_deref_mut() {
                c.insert(num);
            }
        } else if let Some(c) = self.global_closure.as_deref_mut() {
            c.insert(num);
        }
        self.set_current(env, true);
    }

    /// Runs the numbers and path operators at the current position, whose
    /// only effect is on the argument stack, up to the first operator that
    /// does more, needs a check, or would be the last of the `left`
    /// allowed. Returns the operators then left.
    fn run(&mut self, env: &mut Env<'_>, mut left: u32) -> u32 {
        let bytes = env.ctx.bytes;
        let mut off = env.ctx.off;
        // The numbers since the last operator are read at the end: most are
        // dropped by the next operator.
        let mut numbers = off;
        let mut pending = 0usize;
        let mut room = MAX_ARGS.saturating_sub(env.args.len());
        let mut last = None;
        let mut moveto = false;
        while left >= 2 {
            let Some(&b) = bytes.get(off) else { break };
            let class = CLASS.get(usize::from(b)).copied().unwrap_or(0);
            if (1..PATH).contains(&class) {
                let end = off.saturating_add(usize::from(class));
                if end > bytes.len() || pending == room {
                    break;
                }
                last = Some(off);
                off = end;
                pending = pending.saturating_add(1);
            } else if class == PATH {
                env.clear_args();
                room = MAX_ARGS;
                off = off.saturating_add(1);
                numbers = off;
                pending = 0;
                last = None;
            } else if class == MOVETO && (env.processed_width || env.seen_moveto) {
                if !env.processed_width {
                    let total = env.args.len().saturating_add(pending);
                    let has_width = if u32::from(b) == RMOVETO {
                        total > 2
                    } else {
                        total > 1
                    };
                    let slice = bytes.get(numbers..off).unwrap_or(&[]);
                    resolve_width_slice(env, slice, has_width);
                }
                moveto = true;
                env.clear_args();
                room = MAX_ARGS;
                off = off.saturating_add(1);
                numbers = off;
                pending = 0;
                last = None;
            } else {
                break;
            }
            left = left.saturating_sub(1);
        }
        if off == env.ctx.off {
            return left;
        }
        if pending > 0 {
            let slice = bytes.get(numbers..off).unwrap_or(&[]);
            let handled = if left >= 2 {
                match bytes.get(off).copied() {
                    Some(op @ (1 | 3 | 18 | 23)) => {
                        let total = env.args.len().saturating_add(pending);
                        resolve_width_slice(env, slice, total & 1 != 0);
                        let stems = u32::try_from(total / 2).unwrap_or(u32::MAX);
                        if op == 1 || op == 18 {
                            env.hstem_count = env.hstem_count.saturating_add(stems);
                        } else {
                            env.vstem_count = env.vstem_count.saturating_add(stems);
                        }
                        env.clear_args();
                        true
                    }
                    Some(19 | 20) => {
                        let total = env.args.len().saturating_add(pending);
                        let new_vstems = if !env.seen_hintmask {
                            env.vstem_count
                                .saturating_add(u32::try_from(total / 2).unwrap_or(u32::MAX))
                        } else {
                            env.vstem_count
                        };
                        let mask_size = if !env.seen_hintmask {
                            (env.hstem_count.saturating_add(new_vstems).saturating_add(7) >> 3)
                                as usize
                        } else {
                            env.hintmask_size as usize
                        };
                        if off.saturating_add(1).saturating_add(mask_size) <= bytes.len() {
                            resolve_width_slice(env, slice, total & 1 != 0);
                            if !env.seen_hintmask {
                                env.vstem_count = new_vstems;
                                env.hintmask_size = u32::try_from(mask_size).unwrap_or(u32::MAX);
                                env.seen_hintmask = true;
                            }
                            env.clear_args();
                            true
                        } else {
                            false
                        }
                    }
                    Some(14) => {
                        let total = env.args.len().saturating_add(pending);
                        resolve_width_slice(env, slice, total & 1 != 0);
                        env.clear_args();
                        true
                    }
                    Some(12) if matches!(bytes.get(off.saturating_add(1)), Some(34..=37)) => {
                        env.clear_args();
                        true
                    }
                    _ => false,
                }
            } else {
                false
            };
            if !handled {
                let mut rest = slice;
                while let Some((v, len)) = number(rest) {
                    env.args.push(v);
                    rest = rest.get(len..).unwrap_or(&[]);
                }
            }
        }
        env.ctx.off = off;
        if self.programs.add_run(self.current, off, last, moveto) {
            env.set_error();
        }
        left
    }

    /// `complete_parsed_str` (`cff1_subr_subsetter_t`).
    pub fn complete(&mut self, env: &mut Env<'_>) {
        if env.has_width {
            self.programs.set_charstring_prefix(env.width);
        }
        if !self.programs.complete(self.current, &env.calls) {
            env.set_error();
        }
    }
}

impl<'a, P: SubrTarget> Ops<'a> for SubrSubset<'_, P> {
    fn process_op(&mut self, op: u32, env: &mut Env<'a>) {
        match op {
            RETURN => {
                let end = env.offset();
                if self.programs.on_return(self.current, end) {
                    env.set_error();
                }
                env.return_from_subr();
                self.set_current(env, false);
            }
            ENDCHAR => {
                let end = env.offset();
                self.programs.on_endchar(self.current, end);
                cff1_process_op(self, op, env);
            }
            CALLSUBR => self.call(op, Kind::Local, env),
            CALLGSUBR => self.call(op, Kind::Global, env),
            _ => {
                cff1_process_op(self, op, env);
                let end = env.offset();
                if self.programs.add_op(self.current, op, end) {
                    env.set_error();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )]

    use super::*;
    use alloc::vec;
    use sofel_font::read::cff::{Version, hb::Sanitizer};

    fn tok(op: u32, start: usize, end: usize, hinting: bool, subr_num: u32) -> Tok {
        Tok {
            op: u16::try_from(op).unwrap(),
            start: u32::try_from(start).unwrap(),
            end: u32::try_from(end).unwrap(),
            hinting,
            subr_num,
        }
    }

    fn compact_reference(values: &[Tok]) -> Vec<Tok> {
        let is_call = |t: &Tok| u32::from(t.op) == CALLSUBR || u32::from(t.op) == CALLGSUBR;
        let mut out: Vec<Tok> = Vec::with_capacity(values.len());
        for &t in values {
            match out.last_mut() {
                Some(j)
                    if !is_call(j)
                        && !is_call(&t)
                        && j.hinting == t.hinting
                        && j.end == t.start
                        && t.end.saturating_sub(j.start) <= 255 =>
                {
                    j.end = t.end;
                    j.op = INVALID_U16;
                }
                _ => out.push(t),
            }
        }
        out
    }

    fn assert_toks_eq(actual: &[Tok], expected: &[Tok]) {
        assert_eq!(actual.len(), expected.len());
        for (a, e) in actual.iter().zip(expected) {
            assert_eq!(
                (a.op, a.start, a.end, a.hinting, a.subr_num),
                (e.op, e.start, e.end, e.hinting, e.subr_num)
            );
        }
    }

    #[test]
    fn adr0249_i2_parsed_compact_in_place_matches_and_zero_alloc() {
        let cases: Vec<Vec<Tok>> = vec![
            // Empty.
            vec![],
            // Single token.
            vec![tok(ENDCHAR, 0, 1, false, 0)],
            // All non-calls within 255 bytes -> compacted into 1 token (tail dropped).
            vec![
                tok(139, 0, 1, false, 0),
                tok(140, 1, 2, false, 0),
                tok(RMOVETO, 2, 3, false, 0),
                tok(ENDCHAR, 3, 4, false, 0),
            ],
            // Head call followed by mergeable tail.
            vec![
                tok(CALLSUBR, 0, 2, false, 3),
                tok(139, 2, 3, false, 0),
                tok(140, 3, 4, false, 0),
                tok(ENDCHAR, 4, 5, false, 0),
            ],
            // Mergeable head followed by trailing call.
            vec![
                tok(139, 0, 1, false, 0),
                tok(140, 1, 2, false, 0),
                tok(CALLGSUBR, 2, 4, false, 7),
            ],
            // Alternating calls and non-calls.
            vec![
                tok(139, 0, 1, false, 0),
                tok(CALLSUBR, 1, 3, false, 1),
                tok(140, 3, 4, false, 0),
                tok(CALLGSUBR, 4, 6, false, 2),
                tok(ENDCHAR, 6, 7, false, 0),
            ],
            // Alternating hinting flags and all-hint runs.
            vec![
                tok(139, 0, 1, true, 0),
                tok(140, 1, 2, true, 0),
                tok(HSTEM, 2, 3, true, 0),
                tok(141, 3, 4, false, 0),
                tok(142, 4, 5, false, 0),
                tok(HINTMASK, 5, 7, true, 0),
                tok(ENDCHAR, 7, 8, false, 0),
            ],
            // Exact 255-byte merge boundary vs 256-byte split, plus a non-contiguous gap.
            vec![
                tok(139, 0, 100, false, 0),
                tok(140, 100, 255, false, 0),
                tok(141, 255, 256, false, 0),
                tok(142, 256, 300, false, 0),
                tok(143, 305, 310, false, 0),
            ],
        ];
        for values in cases {
            let expected = compact_reference(&values);
            let mut p = Parsed {
                values,
                ..Parsed::default()
            };
            let before_ptr = p.values.as_ptr();
            let before_cap = p.values.capacity();
            p.compact();
            assert_toks_eq(&p.values, &expected);
            if before_cap > 0 {
                assert_eq!(p.values.as_ptr(), before_ptr, "compact reallocated Vec");
                assert_eq!(p.values.capacity(), before_cap);
            }
        }
    }

    /// An INDEX of `items` with offsets of two bytes.
    fn index(items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = u16::try_from(items.len()).unwrap().to_be_bytes().to_vec();
        if items.is_empty() {
            return out;
        }
        out.push(2);
        let mut at = 1u16;
        out.extend(at.to_be_bytes());
        for i in items {
            at += u16::try_from(i.len()).unwrap();
            out.extend(at.to_be_bytes());
        }
        items.iter().for_each(|i| out.extend(i));
        out
    }

    /// Running numbers and path operators together changes nothing.
    #[test]
    fn adr0404_i1_parse_is_interpret() {
        let mut state = 1u32;
        let mut rand = move |n: u32| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state % n
        };
        let mut program = |len: u32| {
            let mut out = Vec::new();
            for _ in 0..rand(len) {
                match rand(24) {
                    0..=9 => out.push(32 + u8::try_from(rand(215)).unwrap()),
                    10 => out.extend([28, 0, u8::try_from(rand(256)).unwrap()]),
                    11 => out.extend([247 + u8::try_from(rand(8)).unwrap(), 9]),
                    12 => out.extend([255, 0, 3, 128, 0]),
                    13 => out.push(255),
                    14..=16 => out.push(u8::try_from(rand(32)).unwrap()),
                    17 => out.extend([139 - 107 + u8::try_from(rand(5)).unwrap(), 10]),
                    18 => out.extend([139 - 107 + u8::try_from(rand(5)).unwrap(), 29]),
                    19 => out.push(21),
                    20 => out.extend([12, u8::try_from(rand(40)).unwrap()]),
                    _ => out.push(8),
                }
            }
            if rand(8) != 0 {
                out.push(if rand(2) == 0 { 11 } else { 14 });
            }
            if rand(200) == 0 {
                out.splice(0..0, vec![140; 514]);
            }
            out
        };
        let mut good = 0;
        for _ in 0..3_000 {
            let g: Vec<Vec<u8>> = (0..4).map(|_| program(12)).collect();
            let l: Vec<Vec<u8>> = (0..4).map(|_| program(12)).collect();
            let (g, l, main) = (index(&g), index(&l), program(30));
            let read = |d| {
                let mut sc = Sanitizer::new(1 << 16);
                HbIndex::sanitize(d, 0, Version::Cff, &mut sc).unwrap()
            };
            let (g, l) = (read(&g), read(&l));
            let run = |fast: bool| {
                let mut cs = Parsed::default();
                let (mut gs, mut ls) = (SparseSubrs::new(4), SparseSubrs::new(4));
                let (mut gc, mut lc) = (SubrClosure::new(4), SubrClosure::new(4));
                let mut env = Env::new(&main, g, l);
                let mut ss = SubrSubset {
                    programs: Programs {
                        charstring: &mut cs,
                        gsubrs: SubrMut::Sparse(&mut gs),
                        lsubrs: SubrMut::Sparse(&mut ls),
                    },
                    global_closure: Some(&mut gc),
                    local_closure: Some(&mut lc),
                    current: (Kind::CharString, 0),
                };
                let ok = if fast {
                    parse(&mut env, &mut ss)
                } else {
                    interpret(&mut env, &mut ss)
                };
                if ok {
                    ss.complete(&mut env);
                }
                let subrs = |s: &SparseSubrs| alloc::format!("{:?}", s.iter().collect::<Vec<_>>());
                let (g, l) = (subrs(&gs), subrs(&ls));
                let closures = (gc.iter().collect::<Vec<_>>(), lc.iter().collect::<Vec<_>>());
                (ok, alloc::format!("{cs:?}"), g, l, closures)
            };
            let (a, b) = (run(true), run(false));
            assert_eq!(a.0, b.0, "{main:?}");
            if a.0 {
                assert_eq!(a, b, "{main:?}");
                good += 1;
            }
        }
        assert!(good > 100, "{good}");
    }

    #[test]
    fn adr0424_i2_tok_size_and_u32_overflow_fallback() {
        assert_eq!(core::mem::size_of::<Tok>(), 16);

        let mut p = Parsed::default();
        p.add_op(RMOVETO, usize::from(u16::MAX), 0);
        // u32::MAX exact boundary fits.
        p.op_start = usize::try_from(u32::MAX).unwrap();
        p.add_op(ENDCHAR, usize::try_from(u32::MAX).unwrap(), 0);
        assert!(!p.overflow);

        // Non-special operators > u16::MAX are folded as INVALID_U16 runs without truncation.
        let mut p_op = Parsed::default();
        p_op.add_op(u32::from(u16::MAX) + 1, 1, 0);
        assert!(!p_op.overflow);
        assert_eq!(p_op.values.len(), 1);
        assert_eq!(p_op.values[0].op, INVALID_U16);

        #[cfg(target_pointer_width = "64")]
        {
            let over = usize::try_from(u32::MAX).unwrap() + 1;
            let mut p_over = Parsed::default();
            p_over.add_run(over, None, false);
            assert!(p_over.overflow);
            assert!(p_over.values.is_empty());

            let mut p_op_over = Parsed::default();
            p_op_over.add_op(CALLSUBR, over, 0);
            assert!(p_op_over.overflow);
            assert!(p_op_over.values.is_empty());

            let mut p_call_over = Parsed {
                number_start: Some(over),
                ..Parsed::default()
            };
            p_call_over.values.push(Tok {
                start: 0,
                end: 1,
                subr_num: 0,
                op: INVALID_U16,
                hinting: false,
            });
            p_call_over.add_call_op(CALLSUBR, over, 0);
            assert!(p_call_over.overflow);

            // SubrSubset propagates overflow as parse failure rather than truncating.
            let mut cs_over = Parsed {
                op_start: over,
                ..Parsed::default()
            };
            let (mut gs, mut ls) = (SparseSubrs::new(0), SparseSubrs::new(0));
            let empty = HbIndex::null();
            let main = [ENDCHAR_BYTE];
            let mut env = Env::new(&main, empty, empty);
            let mut ss = SubrSubset {
                programs: Programs {
                    charstring: &mut cs_over,
                    gsubrs: SubrMut::Sparse(&mut gs),
                    lsubrs: SubrMut::Sparse(&mut ls),
                },
                global_closure: None,
                local_closure: None,
                current: (Kind::CharString, 0),
            };
            assert!(!parse(&mut env, &mut ss));
        }
    }

    #[test]
    fn adr0424_i5_run_fast_paths_preserve_width_and_subr_args() {
        let g = index(&[
            // g0: leaves 2 args on stack, checks width on hstem inside subr, returns
            vec![139, 140, 1, 11],
            // g1: leaves arg for nested subr call, returns
            vec![139 - 107, 10, 11],
        ]);
        let l = index(&[
            // l0: consumes width+dx+dy rmoveto, returns
            vec![200, 149, 149, 21, 11],
            // l1: endchar directly inside subr
            vec![14],
        ]);
        let mut sc = Sanitizer::new(1 << 16);
        let g_idx = HbIndex::sanitize(&g, 0, Version::Cff, &mut sc).unwrap();
        let l_idx = HbIndex::sanitize(&l, 0, Version::Cff, &mut sc).unwrap();

        let mut max_args_ok = vec![140u8; MAX_ARGS];
        max_args_ok.push(ENDCHAR_BYTE);
        let mut max_args_over = vec![140u8; MAX_ARGS + 1];
        max_args_over.push(ENDCHAR_BYTE);
        let mut hstem_many = Vec::new();
        hstem_many.push(200); // width
        for _ in 0..20 {
            hstem_many.extend([149, 150]);
        }
        hstem_many.extend([1, 139, 139, 21, 14]);
        let mut hflex_prog = vec![200, 139, 139, 21]; // width + rmoveto
        hflex_prog.extend([140; 13]);
        hflex_prog.extend([12, 35, 14]); // flex

        let cases: Vec<Vec<u8>> = vec![
            vec![],                                              // empty (fails)
            vec![14],                                            // endchar only
            vec![200, 14],                                       // width + endchar
            vec![200, 149, 22, 14],                              // width + hmoveto
            vec![149, 22, 14],                                   // no-width hmoveto
            vec![200, 149, 4, 14],                               // width + vmoveto
            vec![200, 149, 150, 21, 14],                         // width + rmoveto
            vec![149, 150, 21, 14],                              // no-width rmoveto
            hstem_many,                                          // width + many hstem args
            vec![200, 149, 150, 18, 19, 0x80, 139, 139, 21, 14], // hstemhm + hintmask
            vec![149, 150, 18, 19],                              // truncated hintmask (not avail)
            hflex_prog,                                          // flex (12 35)
            vec![139, 140, 139 - 107, 29, 14],                   // extra args + CALLGSUBR
            vec![200, 149, 149, 139 - 107, 10, 14],              // extra args + CALLSUBR l0
            vec![139 - 107 + 1, 29, 14],                         // nested g1 -> l0
            max_args_ok,
            max_args_over,
        ];

        for main in cases {
            let run = |fast: bool| {
                let mut cs = Parsed::default();
                let (mut gs, mut ls) = (SparseSubrs::new(4), SparseSubrs::new(4));
                let (mut gc, mut lc) = (SubrClosure::new(4), SubrClosure::new(4));
                let mut env = Env::new(&main, g_idx, l_idx);
                let mut ss = SubrSubset {
                    programs: Programs {
                        charstring: &mut cs,
                        gsubrs: SubrMut::Sparse(&mut gs),
                        lsubrs: SubrMut::Sparse(&mut ls),
                    },
                    global_closure: Some(&mut gc),
                    local_closure: Some(&mut lc),
                    current: (Kind::CharString, 0),
                };
                let ok = if fast {
                    parse(&mut env, &mut ss)
                } else {
                    interpret(&mut env, &mut ss)
                };
                if ok {
                    ss.complete(&mut env);
                }
                let subrs = |s: &SparseSubrs| alloc::format!("{:?}", s.iter().collect::<Vec<_>>());
                (
                    ok,
                    alloc::format!("{cs:?}"),
                    subrs(&gs),
                    subrs(&ls),
                    gc.iter().collect::<Vec<_>>(),
                    lc.iter().collect::<Vec<_>>(),
                )
            };
            let (a, b) = (run(true), run(false));
            assert_eq!(a.0, b.0, "{main:?}");
            if a.0 {
                assert_eq!(a, b, "{main:?}");
            }
        }
    }

    #[test]
    fn adr0429_i1_i2_direct_scan_parity_and_return_overflow() {
        let g = index(&[
            // g0: leaves 2 args, calls l0, returns
            vec![139, 140, 139 - 107, 10, 11],
            // g1: hintmask inside subr (mask byte 10 looks like CALLSUBR!) + path + return
            vec![149, 150, 1, 19, 10, 140, 140, 5, 11],
            // g2: recursive call to g2 -> must fail
            vec![139 - 107 + 2, 29, 11],
            // g3: mutual recursion g3 -> g4 -> g3 -> must fail
            vec![139 - 107 + 4, 29, 11],
            // g4: calls g3
            vec![139 - 107 + 3, 29, 11],
            // g5: subr ending directly with endchar
            vec![140, 140, 21, 14],
        ]);
        let l = index(&[
            // l0: cntrmask (mask byte 29 looks like CALLGSUBR!) + rmoveto + return
            vec![149, 150, 3, 20, 29, 140, 140, 21, 11],
            // l1: direct path + return
            vec![142, 143, 5, 11],
        ]);
        let mut sc = Sanitizer::new(1 << 16);
        let g_idx = HbIndex::sanitize(&g, 0, Version::Cff, &mut sc).unwrap();
        let l_idx = HbIndex::sanitize(&l, 0, Version::Cff, &mut sc).unwrap();

        let cases: Vec<Vec<u8>> = vec![
            vec![],                                                // empty (fail)
            vec![14],                                              // plain endchar
            vec![200, 149, 150, 1, 19, 10, 139 - 107, 10, 14],     // hintmask + call l0
            vec![200, 149, 150, 1, 20, 29, 139 - 107 + 1, 29, 14], // cntrmask + call g1
            vec![139 - 107, 29, 139 - 107 + 1, 10, 14],            // g0 -> l0 & l1
            vec![139 - 107 + 5, 29, 14],                           // g5 ends in endchar
            vec![149, 150, 1, 19],                                 // truncated hintmask (fail)
            vec![10, 14],                // missing immediate subr num (fail)
            vec![140, 140, 5, 10, 14],   // PATH before CALLSUBR (fail)
            vec![139 - 107 + 2, 29, 14], // direct self recursion g2 (fail)
            vec![139 - 107 + 3, 29, 14], // mutual recursion g3 -> g4 -> g3 (fail)
            vec![139 - 107 + 9, 29, 14], // OOB subr (fail)
        ];

        let tok_steps = |p: &Parsed| -> Vec<DirectStep> {
            let mut out = Vec::new();
            let mut s = 0u32;
            let mut e = 0u32;
            for &t in &p.values {
                let op = u32::from(t.op);
                if op == CALLSUBR || op == CALLGSUBR {
                    if e > s {
                        out.push(DirectStep::Copy(s, e));
                    }
                    out.push(if op == CALLSUBR {
                        DirectStep::LocalCall {
                            num: t.subr_num,
                            op_start: t.start,
                            op_end: t.end,
                        }
                    } else {
                        DirectStep::GlobalCall {
                            num: t.subr_num,
                            op_start: t.start,
                            op_end: t.end,
                        }
                    });
                    s = 0;
                    e = 0;
                } else if e > s && t.start == e {
                    e = t.end;
                } else {
                    if e > s {
                        out.push(DirectStep::Copy(s, e));
                    }
                    s = t.start;
                    e = t.end;
                }
            }
            if e > s {
                out.push(DirectStep::Copy(s, e));
            }
            out
        };

        for main in cases {
            // 1. Existing Parsed + interpret reference.
            let mut cs_ref = Parsed::default();
            let (mut gs_ref, mut ls_ref) = (SparseSubrs::new(6), SparseSubrs::new(2));
            let (mut gc_ref, mut lc_ref) = (SubrClosure::new(6), SubrClosure::new(2));
            let mut env_ref = Env::new(&main, g_idx, l_idx);
            let mut ss_ref = SubrSubset {
                programs: Programs {
                    charstring: &mut cs_ref,
                    gsubrs: SubrMut::Sparse(&mut gs_ref),
                    lsubrs: SubrMut::Sparse(&mut ls_ref),
                },
                global_closure: Some(&mut gc_ref),
                local_closure: Some(&mut lc_ref),
                current: (Kind::CharString, 0),
            };
            let ok_interp = interpret(&mut env_ref, &mut ss_ref);
            if ok_interp {
                ss_ref.complete(&mut env_ref);
            }

            // 2. DirectPrograms zero-Tok scan (twice per subr to also cover already-parsed subrs).
            let mut cs_steps = Vec::new();
            let (mut gs_dir, mut ls_dir) = (DirectSubrs::new(6), DirectSubrs::new(2));
            let (mut gc_dir, mut lc_dir) = (SubrClosure::new(6), SubrClosure::new(2));
            let mut scratch = DirectScratch::default();
            let mut env_dir = Env::new(&main, g_idx, l_idx);
            let programs =
                DirectPrograms::new(&mut cs_steps, &mut gs_dir, &mut ls_dir, &mut scratch).unwrap();
            let mut ss_dir = SubrSubset {
                programs,
                global_closure: Some(&mut gc_dir),
                local_closure: Some(&mut lc_dir),
                current: (Kind::CharString, 0),
            };
            let ok_dir = parse(&mut env_dir, &mut ss_dir);
            if ok_dir {
                ss_dir.complete(&mut env_dir);
            }

            assert_eq!(ok_dir, ok_interp, "{main:?}");
            if ok_dir {
                let cs_prog = ss_dir.programs.cs_prog.unwrap();
                let dir_cs_steps = if cs_prog.steps_end == u32::MAX {
                    vec![DirectStep::Copy(0, cs_prog.steps_start)]
                } else {
                    cs_steps[cs_prog.steps_start as usize..cs_prog.steps_end as usize].to_vec()
                };
                assert_eq!(dir_cs_steps, tok_steps(&cs_ref), "{main:?}");
                assert_eq!(
                    gc_dir.iter().collect::<Vec<_>>(),
                    gc_ref.iter().collect::<Vec<_>>(),
                    "{main:?}"
                );
                assert_eq!(
                    lc_dir.iter().collect::<Vec<_>>(),
                    lc_ref.iter().collect::<Vec<_>>(),
                    "{main:?}"
                );
                for (num, p) in gs_ref.iter() {
                    let dp = gs_dir.get(num).unwrap();
                    let d_steps = if dp.steps_end == u32::MAX {
                        vec![DirectStep::Copy(0, dp.steps_start)]
                    } else {
                        gs_dir.steps_slice(dp).to_vec()
                    };
                    assert_eq!(d_steps, tok_steps(p), "gsubr {num} in {main:?}");
                }
                for (num, p) in ls_ref.iter() {
                    let dp = ls_dir.get(num).unwrap();
                    let d_steps = if dp.steps_end == u32::MAX {
                        vec![DirectStep::Copy(0, dp.steps_start)]
                    } else {
                        ls_dir.steps_slice(dp).to_vec()
                    };
                    assert_eq!(d_steps, tok_steps(p), "lsubr {num} in {main:?}");
                }
            }
        }

        // 3. Re-running already-parsed subroutines produces identical results.
        let mut cs_steps = Vec::new();
        let (mut gs_dir, mut ls_dir) = (DirectSubrs::new(6), DirectSubrs::new(2));
        let (mut gc_dir, mut lc_dir) = (SubrClosure::new(6), SubrClosure::new(2));
        let mut scratch = DirectScratch::default();
        let repeated = [139 - 107, 29, 14];
        for _ in 0..2 {
            cs_steps.clear();
            let mut env_dir = Env::new(&repeated, g_idx, l_idx);
            let programs =
                DirectPrograms::new(&mut cs_steps, &mut gs_dir, &mut ls_dir, &mut scratch).unwrap();
            let mut ss_dir = SubrSubset {
                programs,
                global_closure: Some(&mut gc_dir),
                local_closure: Some(&mut lc_dir),
                current: (Kind::CharString, 0),
            };
            assert!(parse(&mut env_dir, &mut ss_dir));
            ss_dir.complete(&mut env_dir);
            assert!(ss_dir.programs.cs_prog.is_some());
        }
        assert!(gs_dir.get(0).is_some());
        assert!(ls_dir.get(0).is_some());
        assert!(ls_dir.get(1).is_none());

        // 4. u32::MAX overflow on RETURN and DirectEmit bounds.
        #[cfg(target_pointer_width = "64")]
        {
            let over = usize::try_from(u32::MAX).unwrap() + 1;
            assert!(DirectEmit::with_steps_start(over).is_none());

            let mut emit = DirectEmit::default();
            assert!(!emit.add_op(RETURN, usize::try_from(u32::MAX).unwrap()));
            assert!(!emit.overflow);
            assert!(emit.add_op(RETURN, over));
            assert!(emit.overflow);

            let mut steps = Vec::new();
            let mut emit_call = DirectEmit::default();
            assert!(emit_call.add_call_op(CALLSUBR, over, 0, &mut steps));
            assert!(emit_call.overflow);

            let mut cs_steps = Vec::new();
            let (mut gs, mut ls) = (DirectSubrs::new(1), DirectSubrs::new(1));
            let mut scratch = DirectScratch::default();
            let mut progs =
                DirectPrograms::new(&mut cs_steps, &mut gs, &mut ls, &mut scratch).unwrap();
            assert!(progs.enter_subr(Kind::Local, 0, 1));
            assert!(progs.on_return((Kind::Local, 0), over));
        }
    }

    #[test]
    fn adr0445_i1_parse_direct_matches_reference_and_boundaries() {
        let g = index(&[
            // g0: pure path subr
            vec![140, 140, 5, 11],
            // g1: hintmask inside subr (mask byte 10 looks like CALLSUBR) + return
            vec![149, 150, 1, 19, 10, 140, 140, 5, 11],
            // g2: recursive call to g2 -> must fail
            vec![139 - 107 + 2, 29, 11],
            // g3: endchar inside subr
            vec![140, 140, 21, 14],
            // g4: 12 xx (hflex + dotsection) + return
            vec![
                139, 139, 12, 0, 140, 140, 140, 140, 140, 140, 140, 12, 34, 11,
            ],
            // g5: leaves 3 numbers on stack and returns
            vec![140, 141, 142, 11],
        ]);
        let l = index(&[
            // l0: calls g0 then rlineto + return
            vec![139 - 107, 29, 142, 143, 5, 11],
            // l1: cntrmask + rmoveto + return
            vec![149, 150, 3, 20, 29, 140, 140, 21, 11],
        ]);
        let mut sc = Sanitizer::new(1 << 20);
        let g_idx = HbIndex::sanitize(&g, 0, Version::Cff, &mut sc).unwrap();
        let l_idx = HbIndex::sanitize(&l, 0, Version::Cff, &mut sc).unwrap();

        // > 512 bytes long chunk (> 1 chunk boundary) ending with endchar.
        let mut long_ok = vec![200, 149, 150, 1, 21];
        for _ in 0..200 {
            long_ok.extend_from_slice(&[140, 141, 5]);
        }
        long_ok.push(14);

        // Exactly 513 numbers followed by rlineto (valid) vs 514 numbers (MAX_ARGS overflow -> fail).
        let mut exact_513 = vec![140u8; 513];
        exact_513.push(5);
        exact_513.push(14);
        let mut over_514 = vec![140u8; 514];
        over_514.push(5);
        over_514.push(14);

        // > 200_000 ops -> fail.
        let mut over_ops = vec![140u8; 500];
        over_ops.push(5);
        let mut big_ops = Vec::with_capacity(200_200);
        while big_ops.len() < 200_005 {
            big_ops.extend_from_slice(&over_ops);
        }
        big_ops.push(14);

        // Tail 4-byte boundary cases: truncated 28, truncated 247, short 255 (<4 bytes).
        let cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![14],
            vec![139 - 107, 29, 139 - 107, 10, 14],
            vec![139 - 107 + 1, 29, 139 - 107 + 1, 10, 14],
            vec![139 - 107 + 3, 29, 14],
            vec![139 - 107 + 4, 29, 14],
            vec![139 - 107 + 5, 29, 140, 5, 14],
            vec![139 - 107 + 2, 29, 14],
            vec![10, 14],
            vec![140, 5, 10, 14],
            vec![140, 28],
            vec![140, 247],
            vec![255, 0, 1, 14],
            vec![140, 140, 255, 0, 0, 1, 0, 5, 14],
            vec![11, 14],
            long_ok,
            exact_513,
            over_514,
            big_ops,
        ];

        for main in cases {
            let mut cs_ref = Vec::new();
            let (mut gs_ref, mut ls_ref) = (DirectSubrs::new(6), DirectSubrs::new(2));
            let (mut gc_ref, mut lc_ref) = (SubrClosure::new(6), SubrClosure::new(2));
            let mut scratch_ref = DirectScratch::default();
            let mut env_ref = Env::new(&main, g_idx, l_idx);
            let programs =
                DirectPrograms::new(&mut cs_ref, &mut gs_ref, &mut ls_ref, &mut scratch_ref)
                    .unwrap();
            let mut ss_ref = SubrSubset {
                programs,
                global_closure: Some(&mut gc_ref),
                local_closure: Some(&mut lc_ref),
                current: (Kind::CharString, 0),
            };
            let ok_ref = parse(&mut env_ref, &mut ss_ref) && {
                ss_ref.complete(&mut env_ref);
                !env_ref.in_error()
            };
            let prog_ref = if ok_ref {
                ss_ref.programs.cs_prog
            } else {
                None
            };

            let mut cs_fast = Vec::new();
            let (mut gs_fast, mut ls_fast) = (DirectSubrs::new(6), DirectSubrs::new(2));
            let (mut gc_fast, mut lc_fast) = (SubrClosure::new(6), SubrClosure::new(2));
            let mut scratch_fast = DirectScratch::default();
            let mut env_fast = Env::new(&main, g_idx, l_idx);
            let prog_fast = parse_direct(
                &mut env_fast,
                &mut cs_fast,
                &mut gs_fast,
                &mut ls_fast,
                &mut gc_fast,
                &mut lc_fast,
                &mut scratch_fast,
            );

            assert_eq!(
                prog_fast.is_some(),
                prog_ref.is_some(),
                "len={}",
                main.len()
            );
            if let (Some(pf), Some(pr)) = (prog_fast, prog_ref) {
                let sf = if pf.steps_end == u32::MAX {
                    vec![DirectStep::Copy(0, pf.steps_start)]
                } else {
                    cs_fast[pf.steps_start as usize..pf.steps_end as usize].to_vec()
                };
                let sr = if pr.steps_end == u32::MAX {
                    vec![DirectStep::Copy(0, pr.steps_start)]
                } else {
                    cs_ref[pr.steps_start as usize..pr.steps_end as usize].to_vec()
                };
                assert_eq!(sf, sr);
                assert_eq!(
                    gc_fast.iter().collect::<Vec<_>>(),
                    gc_ref.iter().collect::<Vec<_>>()
                );
                assert_eq!(
                    lc_fast.iter().collect::<Vec<_>>(),
                    lc_ref.iter().collect::<Vec<_>>()
                );
            }
        }
    }

    #[test]
    fn adr0445_i2_subr_summary_skip_and_fallback_parity() {
        // g0: pure global (clears args, returns empty)
        // g1: global calling local l0 -> must NOT be skip_safe across FDs
        // g2..g11: depth-10 chain of pure global calls
        let mut g_items: Vec<Vec<u8>> = vec![vec![140, 140, 5, 11], vec![139 - 107, 10, 11]];
        for i in 2..11usize {
            g_items.push(vec![u8::try_from(139 - 107 + i + 1).unwrap(), 29, 11]);
        }
        g_items.push(vec![140, 140, 5, 11]); // g11: leaf (depth +1)
        let g = index(&g_items);
        let l0 = index(&[vec![141, 142, 5, 11]]);
        let l1 = index(&[vec![143, 144, 5, 11], vec![145, 146, 5, 11]]);
        // l2: pushes 10 numbers before rlineto (max_pre_clear_args = 10)
        let mut l2_big = vec![140u8; 10];
        l2_big.extend_from_slice(&[5, 11]);
        let l2 = index(&[l2_big]);

        let mut sc = Sanitizer::new(1 << 16);
        let g_idx = HbIndex::sanitize(&g, 0, Version::Cff, &mut sc).unwrap();
        let l0_idx = HbIndex::sanitize(&l0, 0, Version::Cff, &mut sc).unwrap();
        let l1_idx = HbIndex::sanitize(&l1, 0, Version::Cff, &mut sc).unwrap();
        let l2_idx = HbIndex::sanitize(&l2, 0, Version::Cff, &mut sc).unwrap();

        let (mut gs, mut ls0) = (DirectSubrs::new(g_items.len()), DirectSubrs::new(1));
        let mut ls1 = DirectSubrs::new(2);
        let mut ls2 = DirectSubrs::new(1);
        let (mut gc, mut lc0) = (SubrClosure::new(g_items.len()), SubrClosure::new(1));
        let mut lc1 = SubrClosure::new(2);
        let mut lc2 = SubrClosure::new(1);
        let mut cs_steps = Vec::new();
        let mut scratch = DirectScratch::default();

        // First parse g0 and g1 under fd0 -> populates g0 (skip_safe) and g1 (calls_local).
        let main0 = vec![139 - 107, 29, 139 - 107 + 1, 29, 14];
        let mut env = Env::new(&main0, g_idx, l0_idx);
        assert!(
            parse_direct(
                &mut env,
                &mut cs_steps,
                &mut gs,
                &mut ls0,
                &mut gc,
                &mut lc0,
                &mut scratch,
            )
            .is_some()
        );
        assert!(gs.summary(0).unwrap().is_skip_safe());
        assert!(!gs.summary(1).unwrap().is_skip_safe());

        // Second parse g1 under fd1 -> must still walk g1 and add l1[0] to lc1!
        let main1 = vec![139 - 107 + 1, 29, 14];
        env.restart(&main1, l1_idx);
        assert!(
            parse_direct(
                &mut env,
                &mut cs_steps,
                &mut gs,
                &mut ls1,
                &mut gc,
                &mut lc1,
                &mut scratch,
            )
            .is_some()
        );
        assert_eq!(lc1.iter().collect::<Vec<_>>(), vec![0]);

        // Depth boundary: g2 has max_rel_depth = 10 -> calling from root (depth 0) succeeds,
        // calling from depth 1 (via l1[1] -> g2) exceeds MAX_CALLS=10 and must fail.
        let main_depth_ok = vec![139 - 107 + 2, 29, 14];
        env.restart(&main_depth_ok, l1_idx);
        assert!(
            parse_direct(
                &mut env,
                &mut cs_steps,
                &mut gs,
                &mut ls1,
                &mut gc,
                &mut lc1,
                &mut scratch,
            )
            .is_some()
        );
        assert!(gs.summary(2).unwrap().is_skip_safe());
        assert_eq!(gs.summary(2).unwrap().max_rel_depth, 10);

        let l_depth = index(&[vec![139 - 107 + 2, 29, 11]]);
        let l_depth_idx = HbIndex::sanitize(&l_depth, 0, Version::Cff, &mut sc).unwrap();
        let mut ls_depth = DirectSubrs::new(1);
        let mut lc_depth = SubrClosure::new(1);
        let main_depth_fail = vec![139 - 107, 10, 14];
        env.restart(&main_depth_fail, l_depth_idx);
        assert!(
            parse_direct(
                &mut env,
                &mut cs_steps,
                &mut gs,
                &mut ls_depth,
                &mut gc,
                &mut lc_depth,
                &mut scratch,
            )
            .is_none()
        );

        // Pre-clear args overflow: prime l2[0] (max_pre_clear_args = 10), then call with 504 args on stack (504+10 = 514 > 513).
        let prime_l2 = vec![139 - 107, 10, 14];
        env.restart(&prime_l2, l2_idx);
        assert!(
            parse_direct(
                &mut env,
                &mut cs_steps,
                &mut gs,
                &mut ls2,
                &mut gc,
                &mut lc2,
                &mut scratch,
            )
            .is_some()
        );
        assert!(ls2.summary(0).unwrap().is_skip_safe());
        assert_eq!(ls2.summary(0).unwrap().max_pre_clear_args, 10);

        let mut caller_504 = vec![140u8; 504];
        caller_504.extend_from_slice(&[139 - 107, 10, 14]);
        env.restart(&caller_504, l2_idx);
        assert!(
            parse_direct(
                &mut env,
                &mut cs_steps,
                &mut gs,
                &mut ls2,
                &mut gc,
                &mut lc2,
                &mut scratch,
            )
            .is_none()
        );
    }
}
