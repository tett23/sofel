//! CFF (`src/hb-subset-cff1.cc`, `src/hb-subset-cff-common.{hh,cc}`,
//! `src/hb-ot-cff1-table.{hh,cc}`): the subsetting plan (`cff1_subset_plan`)
//! and the serialization (`accelerator_subset_t::serialize`), in
//! HarfBuzz's object order; and the `seac` closure of the plan
//! (`_add_cff_seac_components`).

mod cff2;
mod charset;
pub(crate) mod cs;
mod cs2;
mod dict;
mod projection;
mod specialize;

pub(crate) use cff2::{
    instance_metrics, subset as subset2, supports_subroutines, uses_subroutines,
};

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;

use sofel_font::read::Tag;
use sofel_font::read::be::{u8_at, u16_at};
use sofel_font::read::cff::hb::{
    DictKind, FdSelectCounts, HbDict, HbFdSelect, HbIndex, Sanitizer, UNDEF_SID, interpret_dict,
};
use sofel_font::read::cff::{NUM_STANDARD_STRINGS, Version};
use sofel_font::{Font, HbCff1};
use sofel_write::{Errors, ObjIdx, Serializer, Whence};

use crate::error::SubsetError;
use crate::input::Flags;
use crate::plan::Plan;
use crate::set::INVALID;
use crate::tables::Tables;

use charset::CharsetCursor;
use cs::{
    Env, Flatten, Kind, Parsed, Programs, Seac, SparseSubrs, SubrClosure, SubrMut, SubrSubset,
};
use dict::{Dict, DictOp};

/// `CFF_UNDEF_CODE`.
const UNDEF_CODE: u32 = 0xFFFF_FFFF;

/// HarfBuzz's subset accelerator (`OT::cff1::accelerator_subset_t`):
/// [`HbCff1`] and what the subsetter reads besides.
struct Acc<'a> {
    hb: HbCff1<'a>,
    data: &'a [u8],
    names: &'a [u8],
    top_bytes: &'a [u8],
    top: Dict,
    offsets: HbDict,
    strings: HbIndex<'a>,
    gsubrs: HbIndex<'a>,
    fd_select: HbFdSelect<'a>,
    fd_count: u32,
    /// The Font DICTs of a CID-keyed font, with their bytes.
    font_dicts: Vec<(Dict, &'a [u8])>,
    /// Each Font DICT's Private DICT, its bytes and its local subroutines.
    privates: Vec<(Dict, &'a [u8], HbIndex<'a>)>,
}

/// The Private DICT bytes at `offset` with `size` bytes
/// (`StructAtOffsetOrNull<UnsizedByteStr>`).
pub(super) fn private_bytes<'a>(
    data: &'a [u8],
    sc: &mut Sanitizer,
    offset: i32,
    size: u32,
) -> Option<&'a [u8]> {
    let at = sc
        .struct_at(0, offset)
        .filter(|&p| sc.check_array(p, size, 1));
    match at {
        Some(p) => data
            .get(usize::try_from(p).ok()?..)?
            .get(..usize::try_from(size).ok()?),
        None if size != 0 => None,
        None => Some(&[]),
    }
}

impl<'a> Acc<'a> {
    /// `None` exactly when HarfBuzz's accelerator is not valid.
    fn new(font: &Font<'a>) -> Option<Acc<'a>> {
        let hb = HbCff1::new(font)?;
        let data = hb.data();
        let mut sc = Sanitizer::unlimited(data.len());
        let header_size = i64::from(*data.get(2)?);
        let names_index = HbIndex::sanitize(data, header_size, Version::Cff, &mut sc)?;
        let names_len = usize::try_from(names_index.size_offset()).ok()?;
        let names_at = usize::try_from(header_size).ok()?;
        let names = data.get(names_at..)?.get(..names_len)?;
        let top_index = sc
            .struct_at(names_index.position(), names_index.size_offset())
            .and_then(|p| HbIndex::sanitize(data, p, Version::Cff, &mut sc))?;
        let top_bytes = top_index.get(0)?;
        let top = dict::parse(top_bytes, dict::Kind::Top)?;
        let offsets = interpret_dict(top_bytes, DictKind::Cff1Top)?;
        let strings = sc
            .struct_at(top_index.position(), top_index.size_offset())
            .and_then(|p| HbIndex::sanitize(data, p, Version::Cff, &mut sc))?;
        let gsubrs = hb.global_subrs();
        let num_glyphs = hb.num_glyphs();
        let mut font_dicts = Vec::new();
        let mut privates = Vec::new();
        let (fd_select, fd_count) = if hb.is_cid() {
            let fd_array = sc
                .struct_at(0, offsets.fd_array)
                .and_then(|p| HbIndex::sanitize(data, p, Version::Cff, &mut sc))?;
            let counts = FdSelectCounts {
                fd_count: fd_array.len(),
                glyphs: num_glyphs,
                face_glyphs: num_glyphs,
            };
            let fd_select = sc
                .struct_at(0, offsets.fd_select)
                .and_then(|p| HbFdSelect::sanitize(data, p, Version::Cff, counts, &mut sc))?;
            for i in 0..fd_array.len() {
                let bytes = fd_array.get(i)?;
                let fd = dict::parse(bytes, dict::Kind::Font)?;
                let info = interpret_dict(bytes, DictKind::Cff1Font)?;
                let p = private_bytes(data, &mut sc, info.private_offset, info.private_size)?;
                privates.push((dict::parse(p, dict::Kind::Private)?, p, hb.local_subrs(i)));
                font_dicts.push((fd, bytes));
            }
            (fd_select, fd_array.len())
        } else {
            let p = private_bytes(data, &mut sc, offsets.private_offset, offsets.private_size)?;
            privates.push((dict::parse(p, dict::Kind::Private)?, p, hb.local_subrs(0)));
            (HbFdSelect::null(), 1)
        };
        Some(Acc {
            hb,
            data,
            names,
            top_bytes,
            top,
            offsets,
            strings,
            gsubrs,
            fd_select,
            fd_count,
            font_dicts,
            privates,
        })
    }

    fn is_cid(&self) -> bool {
        self.hb.is_cid()
    }

    fn num_glyphs(&self) -> u32 {
        self.hb.num_glyphs()
    }

    fn char_string(&self, glyph: u32) -> &'a [u8] {
        self.hb.char_string(glyph).unwrap_or(&[])
    }

    fn local_subrs(&self, fd: u32) -> HbIndex<'a> {
        self.privates
            .get(fd as usize)
            .map_or(HbIndex::null(), |p| p.2)
    }

    /// `subset_get_fd`.
    fn fd(&self, glyph: u32) -> u32 {
        if glyph < self.num_glyphs() {
            self.fd_select.fd(glyph)
        } else {
            0
        }
    }

    fn is_predef_charset(&self) -> bool {
        self.offsets.charset <= 2
    }

    fn is_predef_encoding(&self) -> bool {
        self.offsets.encoding <= 1
    }

    /// The encoding's format byte position (non-predefined encodings).
    fn encoding_at(&self) -> Option<usize> {
        if self.is_predef_encoding() || self.is_cid() {
            return None;
        }
        usize::try_from(self.offsets.encoding).ok()
    }

    /// `glyph_to_code` with a custom encoding (`Encoding::get_code`).
    fn glyph_to_code(&self, glyph: u32) -> u32 {
        if glyph >= self.num_glyphs() {
            return UNDEF_CODE;
        }
        let Some(p) = self.encoding_at() else {
            return 0;
        };
        let d = self.data;
        let format = u8_at(d, p).unwrap_or(0) & 0x7F;
        let n = u32::from(u8_at(d, p.saturating_add(1)).unwrap_or(0));
        let g = glyph.saturating_sub(1);
        match format {
            0 => {
                if g < n {
                    u8_at(d, p.saturating_add(2).saturating_add(g as usize)).map_or(0, u32::from)
                } else {
                    UNDEF_CODE
                }
            }
            1 => {
                let mut g = g;
                for i in 0..n as usize {
                    let r = p.saturating_add(2).saturating_add(i.saturating_mul(2));
                    let first = u32::from(u8_at(d, r).unwrap_or(0));
                    let n_left = u32::from(u8_at(d, r.saturating_add(1)).unwrap_or(0));
                    if g <= n_left {
                        let code = first.saturating_add(g);
                        return if code < 0x100 { code } else { UNDEF_CODE };
                    }
                    g = g.saturating_sub(n_left.saturating_add(1));
                }
                UNDEF_CODE
            }
            _ => 0,
        }
    }

    /// `Encoding::get_supplement_codes`.
    fn supplement_codes(&self, sid: u32) -> Vec<u32> {
        let Some(p) = self.encoding_at() else {
            return Vec::new();
        };
        let d = self.data;
        let format = u8_at(d, p).unwrap_or(0);
        if format & 0x80 == 0 {
            return Vec::new();
        }
        let n = usize::from(u8_at(d, p.saturating_add(1)).unwrap_or(0));
        let size = if format & 0x7F == 0 {
            n
        } else {
            n.saturating_mul(2)
        };
        let s = p.saturating_add(2).saturating_add(size);
        let count = usize::from(u8_at(d, s).unwrap_or(0));
        (0..count)
            .filter_map(|i| {
                let r = s.saturating_add(1).saturating_add(i.saturating_mul(3));
                let code = u32::from(u8_at(d, r)?);
                let glyph = u32::from(u16_at(d, r.saturating_add(1))?);
                (glyph == sid).then_some(code)
            })
            .collect()
    }
}

/// `_cff1_subrs_may_end_in_seac`.
fn subrs_may_end_in_seac(subrs: HbIndex<'_>) -> bool {
    (0..subrs.len()).any(|i| subrs.get(i).unwrap_or(&[]).contains(&cs::ENDCHAR_BYTE))
}

/// `_cff1_charstring_may_end_in_seac`.
fn charstring_may_end_in_seac(s: &[u8], subrs_may_end_in_seac: bool) -> bool {
    if subrs_may_end_in_seac && s.iter().any(|&b| b == 10 || b == 29) {
        return true;
    }
    let Some((&14, rest)) = s.split_last() else {
        return false;
    };
    let end = rest.len();
    if end == 0 {
        return false;
    }
    let at = |back: usize| end.checked_sub(back).and_then(|i| s.get(i)).copied();
    let last = at(1).unwrap_or(0);
    if (32..=246).contains(&last) {
        return true;
    }
    if at(2).is_some_and(|b| (247..=254).contains(&b)) {
        return true;
    }
    if at(3) == Some(28) || at(5) == Some(255) {
        return true;
    }
    if last == 10 || last == 29 {
        return true;
    }
    at(2) == Some(12)
}

/// The `seac` closure of the plan (`_add_cff_seac_components` with
/// `accelerator_subset_t::get_seac_components`).
pub(crate) struct SeacFinder<'a> {
    hb: HbCff1<'a>,
    subrs_may_end_in_seac: bool,
}

impl<'a> SeacFinder<'a> {
    /// `None` when the font has no CFF table HarfBuzz reads.
    pub fn new(font: &Font<'a>) -> Option<SeacFinder<'a>> {
        let hb = HbCff1::new(font)?;
        // CID-keyed fonts have no seac (`get_seac_components`), so only
        // the subroutines of name-keyed fonts matter.
        let may = !hb.is_cid()
            && (subrs_may_end_in_seac(hb.global_subrs())
                || subrs_may_end_in_seac(hb.local_subrs(0)));
        Some(SeacFinder {
            hb,
            subrs_may_end_in_seac: may,
        })
    }

    /// The base and accent glyphs of `glyph`'s `seac`.
    pub fn components(&self, glyph: u32) -> Option<(u32, u32)> {
        if glyph >= self.hb.num_glyphs() || self.hb.is_cid() {
            return None;
        }
        let s = self.hb.char_string(glyph).unwrap_or(&[]);
        if !charstring_may_end_in_seac(s, self.subrs_may_end_in_seac) {
            return None;
        }
        let mut env = Env::new(s, self.hb.global_subrs(), self.hb.local_subrs(0));
        let mut seac = Seac::default();
        if !cs::interpret(&mut env, &mut seac) {
            return None;
        }
        let (b, a) = seac.codes?;
        let base = self.hb.std_code_to_glyph(b);
        let accent = self.hb.std_code_to_glyph(a);
        (base != 0 && accent != 0).then_some((base, accent))
    }
}

/// `remap_sid_t`.
#[derive(Default)]
struct SidMap {
    map: BTreeMap<u32, u32>,
    vector: Vec<u32>,
}

impl SidMap {
    fn add(&mut self, sid: u32) -> u32 {
        if sid < NUM_STANDARD_STRINGS || sid == UNDEF_SID {
            return sid;
        }
        let k = sid.wrapping_sub(NUM_STANDARD_STRINGS);
        let next = u32::try_from(self.vector.len()).unwrap_or(u32::MAX);
        let v = *self.map.entry(k).or_insert_with(|| {
            self.vector.push(k);
            next
        });
        v.wrapping_add(NUM_STANDARD_STRINGS)
    }

    fn get(&self, sid: u32) -> u32 {
        if sid < NUM_STANDARD_STRINGS || sid == UNDEF_SID {
            return sid;
        }
        let k = sid.wrapping_sub(NUM_STANDARD_STRINGS);
        self.map
            .get(&k)
            .copied()
            .unwrap_or(INVALID)
            .wrapping_add(NUM_STANDARD_STRINGS)
    }
}

/// `range_list_t::complete`: the glyph of each `(code, glyph)` range
/// becomes its count minus one; whether any needs two bytes.
fn complete(ranges: &mut [(u32, u32)], last_glyph: u32) -> bool {
    let mut last = last_glyph;
    let mut all = 0u32;
    for r in ranges.iter_mut().rev() {
        let n_left = last.wrapping_sub(r.1).wrapping_sub(1);
        all |= n_left;
        last = r.1;
        r.1 = n_left;
    }
    all >= 0x100
}

/// `hb_inc_bimap_t` of the Font DICTs.
pub(super) struct FdMap(BTreeMap<u32, u32>);

impl FdMap {
    pub(super) fn identity(n: u32) -> FdMap {
        FdMap((0..n).map(|i| (i, i)).collect())
    }
    pub(super) fn has(&self, fd: u32) -> bool {
        self.0.contains_key(&fd)
    }
    pub(super) fn get(&self, fd: u32) -> u32 {
        self.0.get(&fd).copied().unwrap_or(INVALID)
    }
}

/// Maximum aggregate slot count across all CFF subroutine INDEXes.
const DENSE_SUBR_LIMIT: usize = 1_048_576;

fn dense_subr_budget(global: usize, locals: impl IntoIterator<Item = usize>) -> bool {
    global <= DENSE_SUBR_LIMIT
        && locals
            .into_iter()
            .try_fold(global, |total, count| {
                total.checked_add(count).filter(|&n| n <= DENSE_SUBR_LIMIT)
            })
            .is_some()
}

/// `subr_remap_t`: old subroutine numbers to new ones and the new bias.
/// When there are no dense slots the ordered map holds every old number.
#[derive(Default)]
struct Remap {
    map: Vec<u32>,
    extra: BTreeMap<u32, u32>,
    back: Vec<u32>,
    bias: i32,
}

impl Remap {
    fn new(closure: impl Iterator<Item = u32>, count: usize) -> Remap {
        let back: Vec<u32> = closure.collect();
        let mut map = if back.is_empty() {
            Vec::new()
        } else {
            vec![INVALID; count]
        };
        let mut extra = BTreeMap::new();
        for (&old, new) in back.iter().zip(0u32..) {
            if let Some(slot) = map.get_mut(old as usize) {
                *slot = new;
            } else {
                extra.insert(old, new);
            }
        }
        let bias = cs::bias(u32::try_from(back.len()).unwrap_or(u32::MAX));
        Remap {
            map,
            extra,
            back,
            bias,
        }
    }

    fn biased(&self, old: u32) -> i32 {
        let new = self
            .map
            .get(old as usize)
            .copied()
            .or_else(|| self.extra.get(&old).copied())
            .unwrap_or(INVALID);
        i32::from_ne_bytes(new.to_ne_bytes()).wrapping_sub(self.bias)
    }
}

fn closure_into_remap(closure: SubrClosure) -> Remap {
    let limit = closure.limit;
    Remap::new(closure.iter(), limit)
}

/// The plan's `(new, old)` list as HarfBuzz's subset plans walk it: from
/// new glyph 1, an old glyph for each new glyph, the new one itself for
/// the glyphs not kept.
fn old_glyphs(plan: &Plan) -> impl Iterator<Item = (u32, u32)> + '_ {
    let mut list = plan
        .glyphs
        .new_to_old
        .iter()
        .copied()
        .filter(|&(n, _)| n != 0)
        .peekable();
    (1..plan.num_output_glyphs).map(move |g| match list.peek() {
        Some(&(n, o)) if n == g => {
            list.next();
            (g, o)
        }
        _ => (g, g),
    })
}

/// Programs stored consecutively, with INDEX item sizes kept separately.
#[derive(Default)]
struct ProgramIndex {
    sizes: Vec<usize>,
    data: Vec<u8>,
}

impl ProgramIndex {
    fn new(count: usize) -> Self {
        Self {
            sizes: Vec::with_capacity(count),
            data: Vec::new(),
        }
    }

    fn with_capacity(count: usize, bytes: usize) -> Self {
        let mut data = Vec::new();
        data.reserve_exact(bytes);
        Self {
            sizes: Vec::with_capacity(count),
            data,
        }
    }

    fn reserve_data(&mut self, bytes: usize) {
        self.data.reserve_exact(bytes);
    }

    fn push_with<T>(&mut self, append: impl FnOnce(&mut Vec<u8>) -> T) -> T {
        let start = self.data.len();
        let result = append(&mut self.data);
        self.sizes.push(self.data.len().saturating_sub(start));
        result
    }

    fn push(&mut self, bytes: &[u8]) {
        self.push_with(|data| data.extend_from_slice(bytes));
    }

    fn copy_index(source: HbIndex<'_>) -> Self {
        let total_bytes: usize = (0..source.len())
            .map(|i| source.get(i).map_or(0, <[u8]>::len))
            .sum();
        let mut out = Self::with_capacity(source.len() as usize, total_bytes);
        for i in 0..source.len() {
            out.push(source.get(i).unwrap_or(&[]));
        }
        out
    }

    fn write(&self, serializer: &mut Serializer, min_offset_size: u32) -> bool {
        if !index_header(serializer, &self.sizes, min_offset_size) {
            return false;
        }
        serializer.extend(&self.data);
        !serializer.in_error()
    }
}

/// The subsetting plan (`cff1_subset_plan`).
struct CffPlan {
    num_glyphs: u32,
    drop_hints: bool,
    desubroutinize: bool,
    min_charstrings_off_size: u32,
    top_ops: Vec<DictOp>,
    top_names: [u32; dict::NAME_COUNT],
    fdselect_ranges: Vec<(u32, u32)>,
    fdmap: FdMap,
    sidmap: SidMap,
    subset_charset: bool,
    charset_format: u8,
    charset_ranges: Vec<(u32, u32)>,
    subset_encoding: bool,
    enc_format: u8,
    enc_num_codes: u32,
    enc_ranges: Vec<(u32, u32)>,
    enc_supp: Vec<(u32, u32)>,
    charstrings: ProgramIndex,
    globalsubrs: ProgramIndex,
    localsubrs: Vec<ProgramIndex>,
    /// `(old Font DICT, FontName)` of each kept Font DICT.
    fontdicts: Vec<(Option<usize>, u32)>,
}

/// `hb_plan_subset_cff_fdselect`: the kept Font DICT count, the
/// FDSelect ranges `(fd, first glyph)`, the Font DICT mapping and the
/// FDSelect format.
pub(super) struct FdPlan {
    pub count: u32,
    pub ranges: Vec<(u32, u32)>,
    pub fdmap: FdMap,
    pub format: u8,
}

/// `hb_plan_subset_cff_fdselect` for the source FDSelect `src` over
/// `src_num` glyphs and `fd_count` Font DICTs; `None` where HarfBuzz
/// fails.
pub(super) fn plan_fdselect(
    plan: &Plan,
    src: &HbFdSelect<'_>,
    src_num: u32,
    fd_count: u32,
) -> Option<FdPlan> {
    let n = plan.num_output_glyphs;
    let mut set = BTreeSet::new();
    let mut ranges = Vec::new();
    let mut prev = UNDEF_CODE;
    let list = &plan.glyphs.new_to_old;
    let mut it = 0usize;
    let cur = |i: usize| list.get(i).copied().unwrap_or((0, 0));
    let mut cached: Option<(u32, u32, u32, u32)> = None;
    let mut gid = 0u32;
    while gid < n {
        let mut item = cur(it);
        let old = if gid == item.0 {
            it = it.saturating_add(1);
            let o = item.1;
            item = cur(it);
            o
        } else {
            gid
        };
        let (fd, end) = if old < src_num {
            if let Some((start, cache_end, c_fd, c_end)) = cached
                && start <= old
                && old < cache_end
            {
                (c_fd, c_end)
            } else {
                let (fd, raw_end) = src.fd_range(old);
                let clamped_end = raw_end.min(src_num);
                // In formats 3/4, `fd_range` returns `(fd, last_first)` with `last_first <= old`
                // for the trailing range `[last_first, src_num)`; in Null FDSelect, `(0, 1)` applies
                // across `[0, src_num)`. Cache hits are valid through `src_num` in both cases.
                let cache_end = if clamped_end > old {
                    clamped_end
                } else if matches!(src.format(), 3 | 4 | 0xFF) {
                    src_num
                } else {
                    old
                };
                cached = Some((old, cache_end, fd, clamped_end));
                (fd, clamped_end)
            }
        } else {
            (0, INVALID)
        };
        if fd != prev {
            set.insert(fd);
            prev = fd;
            ranges.push((fd, gid));
            if gid == old {
                gid = item.0.wrapping_sub(1).min(end.wrapping_sub(1));
            }
        }
        gid = gid.wrapping_add(1);
    }
    let count = u32::try_from(set.len()).ok()?;
    let fdmap = if count == fd_count {
        FdMap::identity(fd_count)
    } else {
        FdMap(set.iter().copied().zip(0u32..).collect())
    };
    for r in &mut ranges {
        r.0 = fdmap.get(r.0);
    }
    let format = if count > 0xFF {
        if src.format() != 4 {
            return None;
        }
        4
    } else {
        3
    };
    Some(FdPlan {
        count,
        ranges,
        fdmap,
        format,
    })
}

/// `hb_serialize_cff_fdselect` (formats 3 and 4).
pub(super) fn fdselect(s: &mut Serializer, num_glyphs: u32, format: u8, ranges: &[(u32, u32)]) {
    s.u8(format);
    let lo16 = |v: u32| u16::try_from(v & 0xFFFF).unwrap_or(0);
    if format == 4 {
        s.u32(u32::try_from(ranges.len()).unwrap_or(u32::MAX));
        for &(fd, first) in ranges {
            s.u32(first);
            s.u16(lo16(fd));
        }
        s.u32(num_glyphs);
    } else {
        s.u16(lo16(u32::try_from(ranges.len()).unwrap_or(u32::MAX)));
        for &(fd, first) in ranges {
            s.u16(lo16(first));
            s.u8(u8::try_from(fd & 0xFF).unwrap_or(0));
        }
        s.u16(lo16(num_glyphs));
    }
}

/// `drop_hints_param_t`.
#[derive(Default)]
struct DropState {
    seen_moveto: bool,
    ends_in_hint: bool,
    all_dropped: bool,
}

/// `drop_hints_in_str`.
fn drop_hints_in_str(progs: &mut Programs<'_>, id: (Kind, u32), drop: &mut DropState) -> bool {
    let count = progs.get(id.0, id.1).map_or(0, |p| p.values.len());
    let mut seen_hint = false;
    for pos in 0..count {
        let Some(tok) = progs
            .get(id.0, id.1)
            .and_then(|p| p.values.get(pos))
            .copied()
        else {
            break;
        };
        let mut has_hint = false;
        let mark = |progs: &mut Programs<'_>, pos: usize| {
            if let Some(t) = progs.get(id.0, id.1).and_then(|p| p.values.get_mut(pos)) {
                t.hinting = true;
            }
        };
        match tok.op {
            cs::CALLSUBR => {
                has_hint = drop_hints_in_subr(progs, id, pos, (Kind::Local, tok.subr_num), drop);
            }
            cs::CALLGSUBR => {
                has_hint = drop_hints_in_subr(progs, id, pos, (Kind::Global, tok.subr_num), drop);
            }
            cs::RMOVETO | cs::HMOVETO | cs::VMOVETO => drop.seen_moveto = true,
            cs::HINTMASK | cs::CNTRMASK if drop.seen_moveto => mark(progs, pos),
            cs::HINTMASK | cs::CNTRMASK | cs::HSTEMHM | cs::VSTEMHM | cs::HSTEM | cs::VSTEM => {
                has_hint = true;
                mark(progs, pos);
                if progs.get(id.0, id.1).is_some_and(|p| p.at_end(pos)) {
                    drop.ends_in_hint = true;
                }
            }
            cs::DOTSECTION => mark(progs, pos),
            _ => {}
        }
        if has_hint {
            if let Some(p) = progs.get(id.0, id.1) {
                for t in p.values.iter_mut().take(pos).rev() {
                    if t.hinting {
                        break;
                    }
                    t.hinting = true;
                }
            }
            seen_hint = true;
        }
    }
    drop.all_dropped = true;
    if let Some(p) = progs.get(id.0, id.1) {
        for t in &p.values {
            if t.op == cs::RETURN {
                break;
            }
            if !t.hinting {
                drop.all_dropped = false;
                break;
            }
        }
    }
    seen_hint
}

/// `drop_hints_in_subr`.
fn drop_hints_in_subr(
    progs: &mut Programs<'_>,
    id: (Kind, u32),
    pos: usize,
    subr: (Kind, u32),
    drop: &mut DropState,
) -> bool {
    drop.ends_in_hint = false;
    let has_hint = drop_hints_in_str(progs, subr, drop);
    let Some(p) = progs.get(id.0, id.1) else {
        return has_hint;
    };
    if drop.ends_in_hint {
        if let Some(t) = p.values.get_mut(pos) {
            t.hinting = true;
        }
        if !p.at_end(pos) {
            drop.ends_in_hint = false;
        }
    } else if drop.all_dropped
        && let Some(t) = p.values.get_mut(pos)
    {
        t.hinting = true;
    }
    has_hint
}

/// `collect_subr_refs_in_str`: adds the subroutines that `p` calls to
/// the closures using an iterative work stack, without the calls marked
/// as hints when `drop_hints`.
fn collect_subr_refs(
    p: &Parsed,
    gsubrs: &SparseSubrs,
    lsubrs: &SparseSubrs,
    drop_hints: bool,
    global: &mut SubrClosure,
    local: &mut SubrClosure,
    work: &mut Vec<(Kind, u32)>,
) {
    fn enqueue(
        prog: &Parsed,
        drop_hints: bool,
        global: &mut SubrClosure,
        local: &mut SubrClosure,
        work: &mut Vec<(Kind, u32)>,
    ) {
        if !prog.has_calls {
            return;
        }
        for t in &prog.values {
            if drop_hints && t.hinting {
                continue;
            }
            match t.op {
                cs::CALLSUBR if local.insert(t.subr_num) => {
                    work.push((Kind::Local, t.subr_num));
                }
                cs::CALLGSUBR if global.insert(t.subr_num) => {
                    work.push((Kind::Global, t.subr_num));
                }
                _ => {}
            }
        }
    }

    work.clear();
    enqueue(p, drop_hints, global, local, work);
    while let Some((kind, num)) = work.pop() {
        let subr = match kind {
            Kind::Global => gsubrs.get(num),
            Kind::Local => lsubrs.get(num),
            Kind::CharString => None,
        };
        if let Some(s) = subr {
            enqueue(s, drop_hints, global, local, work);
        }
    }
}

/// Iterative subroutine closure over pre-encoded [`RelocCffBank`]s.
#[allow(clippy::too_many_arguments)]
fn collect_subr_refs_reloc(
    bank: &RelocCffBank,
    idx: usize,
    gsubrs: &RelocCffBank,
    lsubrs: &RelocCffBank,
    drop_hints: bool,
    global: &mut SubrClosure,
    local: &mut SubrClosure,
    work: &mut Vec<(Kind, u32)>,
) {
    fn enqueue(
        bank: &RelocCffBank,
        idx: usize,
        drop_hints: bool,
        global: &mut SubrClosure,
        local: &mut SubrClosure,
        work: &mut Vec<(Kind, u32)>,
    ) {
        if !bank.has_calls.get(idx).copied().unwrap_or(false) {
            return;
        }
        for patch in bank.patches_slice(idx) {
            if drop_hints && patch.hinting {
                continue;
            }
            match patch.kind {
                RelocKind::LocalSubr(num) if local.insert(num) => {
                    work.push((Kind::Local, num));
                }
                RelocKind::GlobalSubr(num) if global.insert(num) => {
                    work.push((Kind::Global, num));
                }
                _ => {}
            }
        }
    }

    work.clear();
    enqueue(bank, idx, drop_hints, global, local, work);
    while let Some((kind, num)) = work.pop() {
        let subr = match kind {
            Kind::Global => (gsubrs, num as usize),
            Kind::Local => (lsubrs, num as usize),
            Kind::CharString => continue,
        };
        if subr.1 < subr.0.len() {
            enqueue(subr.0, subr.1, drop_hints, global, local, work);
        }
    }
}

/// Read-only view over either cached relocatable subroutine programs or sparse
/// unprepared subroutine storage.
enum SubrList<'c> {
    Reloc(&'c RelocCffBank),
    Sparse(SparseSubrs),
}

impl SubrList<'_> {
    fn len(&self) -> usize {
        match self {
            SubrList::Reloc(bank) => bank.len(),
            SubrList::Sparse(sparse) => sparse.len(),
        }
    }
}

enum SubrBankMut<'p> {
    Dense(&'p mut [Vec<Parsed>]),
    Sparse(&'p mut [SparseSubrs]),
}

impl SubrBankMut<'_> {
    fn get_fd(&mut self, fd: usize) -> Option<SubrMut<'_>> {
        match self {
            SubrBankMut::Dense(fds) => fds.get_mut(fd).map(|v| SubrMut::Dense(v.as_mut_slice())),
            SubrBankMut::Sparse(fds) => fds.get_mut(fd).map(SubrMut::Sparse),
        }
    }
}

/// Relocatable patch kind in a pre-encoded CFF1 program.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum RelocKind {
    /// Local subroutine call argument slot before `CALLSUBR`.
    LocalSubr(u32),
    /// Global subroutine call argument slot before `CALLGSUBR`.
    GlobalSubr(u32),
    /// Hinting byte span in `ir_bytes` dropped when `NO_HINTING` is active.
    HintSpan(u16),
}

/// One relocation entry in [`RelocCffBank`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RelocPatch {
    pub ir_offset: u32,
    pub op_len: u16,
    pub hinting: bool,
    pub kind: RelocKind,
}

/// Pre-encoded relocatable CFF1 programs for zero-token-scan subsetting.
#[derive(Clone, Debug, Default)]
pub(crate) struct RelocCffBank {
    pub ir_bytes: Vec<u8>,
    pub program_ir_offsets: Vec<u32>,
    pub patches: Vec<RelocPatch>,
    pub program_patch_offsets: Vec<u32>,
    pub hint_dropped: Vec<bool>,
    pub has_calls: Vec<bool>,
    pub has_hints: Vec<bool>,
    pub prefixes: Vec<([u8; 5], u8)>,
}

impl RelocCffBank {
    fn from_parsed<'a>(programs: &[Parsed], src_at: impl Fn(usize) -> &'a [u8]) -> Self {
        let count = programs.len();
        let total_ir: usize = (0..count).map(|i| src_at(i).len()).sum();
        let mut bank = Self {
            ir_bytes: Vec::with_capacity(total_ir),
            program_ir_offsets: Vec::with_capacity(count.saturating_add(1)),
            patches: Vec::new(),
            program_patch_offsets: Vec::with_capacity(count.saturating_add(1)),
            hint_dropped: Vec::with_capacity(count),
            has_calls: Vec::with_capacity(count),
            has_hints: Vec::with_capacity(count),
            prefixes: Vec::with_capacity(count),
        };
        let mut prefix_buf = Vec::with_capacity(5);
        for (i, p) in programs.iter().enumerate() {
            let ir_start = bank.ir_bytes.len();
            bank.program_ir_offsets
                .push(u32::try_from(ir_start).unwrap_or(u32::MAX));
            bank.program_patch_offsets
                .push(u32::try_from(bank.patches.len()).unwrap_or(u32::MAX));
            bank.hint_dropped.push(p.hint_dropped);
            bank.has_calls.push(p.has_calls);

            prefix_buf.clear();
            if let Some(w) = p.prefix {
                cs::encode_num_cs(&mut prefix_buf, w);
            }
            let mut arr = [0u8; 5];
            let plen = prefix_buf.len().min(5);
            if let Some(dst) = arr.get_mut(..plen)
                && let Some(src) = prefix_buf.get(..plen)
            {
                dst.copy_from_slice(src);
            }
            bank.prefixes.push((arr, u8::try_from(plen).unwrap_or(0)));

            let src = src_at(i);
            let mut prog_has_hints = false;
            for t in &p.values {
                let bytes = src.get(t.start..t.end).unwrap_or(&[]);
                let ir_offset =
                    u32::try_from(bank.ir_bytes.len().saturating_sub(ir_start)).unwrap_or(u32::MAX);
                bank.ir_bytes.extend_from_slice(bytes);
                if t.op == cs::CALLSUBR || t.op == cs::CALLGSUBR {
                    let kind = if t.op == cs::CALLSUBR {
                        RelocKind::LocalSubr(t.subr_num)
                    } else {
                        RelocKind::GlobalSubr(t.subr_num)
                    };
                    if t.hinting {
                        prog_has_hints = true;
                    }
                    bank.patches.push(RelocPatch {
                        ir_offset,
                        op_len: u16::try_from(bytes.len()).unwrap_or(u16::MAX),
                        hinting: t.hinting,
                        kind,
                    });
                } else if t.hinting {
                    prog_has_hints = true;
                    let mut span_off = 0usize;
                    while span_off < bytes.len() {
                        let chunk = bytes
                            .len()
                            .saturating_sub(span_off)
                            .min(usize::from(u16::MAX));
                        let chunk_u16 = u16::try_from(chunk).unwrap_or(u16::MAX);
                        bank.patches.push(RelocPatch {
                            ir_offset: ir_offset
                                .saturating_add(u32::try_from(span_off).unwrap_or(u32::MAX)),
                            op_len: chunk_u16,
                            hinting: true,
                            kind: RelocKind::HintSpan(chunk_u16),
                        });
                        span_off = span_off.saturating_add(chunk);
                    }
                }
            }
            bank.has_hints.push(prog_has_hints);
        }
        bank.program_ir_offsets
            .push(u32::try_from(bank.ir_bytes.len()).unwrap_or(u32::MAX));
        bank.program_patch_offsets
            .push(u32::try_from(bank.patches.len()).unwrap_or(u32::MAX));
        bank
    }

    pub fn len(&self) -> usize {
        self.hint_dropped.len()
    }

    fn ir_slice(&self, idx: usize) -> &[u8] {
        let Some(&s) = self.program_ir_offsets.get(idx) else {
            return &[];
        };
        let Some(&e) = self.program_ir_offsets.get(idx.saturating_add(1)) else {
            return &[];
        };
        self.ir_bytes.get(s as usize..e as usize).unwrap_or(&[])
    }

    fn patches_slice(&self, idx: usize) -> &[RelocPatch] {
        let Some(&s) = self.program_patch_offsets.get(idx) else {
            return &[];
        };
        let Some(&e) = self.program_patch_offsets.get(idx.saturating_add(1)) else {
            return &[];
        };
        self.patches.get(s as usize..e as usize).unwrap_or(&[])
    }

    fn encoded_len(
        &self,
        idx: usize,
        global_remap: &Remap,
        local_remap: Option<&Remap>,
        hinting: bool,
    ) -> usize {
        let hint_dropped = self.hint_dropped.get(idx).copied().unwrap_or(false);
        let has_calls = self.has_calls.get(idx).copied().unwrap_or(false);
        let has_hints = self.has_hints.get(idx).copied().unwrap_or(false);
        let prefix_len = if !hinting && hint_dropped {
            self.prefixes.get(idx).map_or(0, |p| usize::from(p.1))
        } else {
            0
        };
        let ir = self.ir_slice(idx);
        if !has_calls && (hinting || !has_hints) {
            return prefix_len.saturating_add(ir.len());
        }
        let mut len = prefix_len;
        let mut pos = 0usize;
        for patch in self.patches_slice(idx) {
            let at = patch.ir_offset as usize;
            len = len.saturating_add(at.saturating_sub(pos));
            match patch.kind {
                RelocKind::HintSpan(span) => {
                    if hinting {
                        len = len.saturating_add(usize::from(span));
                    }
                    pos = at.saturating_add(usize::from(span));
                }
                RelocKind::LocalSubr(num) => {
                    if hinting || !patch.hinting {
                        let n = local_remap.map_or(0, |r| r.biased(num));
                        len = len
                            .saturating_add(cs::int_encoded_len(n))
                            .saturating_add(usize::from(patch.op_len));
                    }
                    pos = at.saturating_add(usize::from(patch.op_len));
                }
                RelocKind::GlobalSubr(num) => {
                    if hinting || !patch.hinting {
                        let n = global_remap.biased(num);
                        len = len
                            .saturating_add(cs::int_encoded_len(n))
                            .saturating_add(usize::from(patch.op_len));
                    }
                    pos = at.saturating_add(usize::from(patch.op_len));
                }
            }
        }
        len.saturating_add(ir.len().saturating_sub(pos))
    }

    fn encode(
        &self,
        out: &mut Vec<u8>,
        idx: usize,
        global_remap: &Remap,
        local_remap: Option<&Remap>,
        hinting: bool,
    ) {
        let hint_dropped = self.hint_dropped.get(idx).copied().unwrap_or(false);
        let has_calls = self.has_calls.get(idx).copied().unwrap_or(false);
        let has_hints = self.has_hints.get(idx).copied().unwrap_or(false);
        if !hinting
            && hint_dropped
            && let Some(&(ref arr, plen)) = self.prefixes.get(idx)
            && plen > 0
        {
            out.extend_from_slice(arr.get(..usize::from(plen)).unwrap_or(&[]));
        }
        let ir = self.ir_slice(idx);
        if !has_calls && (hinting || !has_hints) {
            out.extend_from_slice(ir);
            return;
        }
        let mut pos = 0usize;
        for patch in self.patches_slice(idx) {
            let at = patch.ir_offset as usize;
            if at > pos {
                out.extend_from_slice(ir.get(pos..at).unwrap_or(&[]));
            }
            match patch.kind {
                RelocKind::HintSpan(span) => {
                    let end = at.saturating_add(usize::from(span));
                    if hinting {
                        out.extend_from_slice(ir.get(at..end).unwrap_or(&[]));
                    }
                    pos = end;
                }
                RelocKind::LocalSubr(num) => {
                    let end = at.saturating_add(usize::from(patch.op_len));
                    if hinting || !patch.hinting {
                        let n = local_remap.map_or(0, |r| r.biased(num));
                        cs::encode_int(out, n);
                        out.extend_from_slice(ir.get(at..end).unwrap_or(&[]));
                    }
                    pos = end;
                }
                RelocKind::GlobalSubr(num) => {
                    let end = at.saturating_add(usize::from(patch.op_len));
                    if hinting || !patch.hinting {
                        cs::encode_int(out, global_remap.biased(num));
                        out.extend_from_slice(ir.get(at..end).unwrap_or(&[]));
                    }
                    pos = end;
                }
            }
        }
        if pos < ir.len() {
            out.extend_from_slice(ir.get(pos..).unwrap_or(&[]));
        }
    }
}

/// The pre-encoded relocatable programs of every glyph and subroutine of a font.
#[derive(Clone, Debug)]
pub(crate) struct CffCache {
    charstrings: RelocCffBank,
    gsubrs: RelocCffBank,
    lsubrs: Vec<RelocCffBank>,
}

/// The empty parsed programs of `acc`'s subroutines.
fn empty_subrs(acc: &Acc<'_>) -> (Vec<Parsed>, Vec<Vec<Parsed>>) {
    let gsubrs = vec![Parsed::default(); acc.gsubrs.len() as usize];
    let lsubrs = (0..acc.fd_count)
        .map(|fd| vec![Parsed::default(); acc.local_subrs(fd).len() as usize])
        .collect();
    (gsubrs, lsubrs)
}

/// One glyph of `subr_subsetter_t::subset`'s first loop: parses glyph
/// `old` into `cs`, adds the subroutines it runs to the closures when
/// provided, and with `analyze_hints` marks its hints (`drop_hints_in_str`).
/// `false` when the program cannot be parsed.
#[allow(clippy::too_many_arguments)]
fn parse_glyph(
    acc: &Acc<'_>,
    old: u32,
    cs: &mut Parsed,
    gsubrs: SubrMut<'_>,
    mut lsubrs: SubrBankMut<'_>,
    gclosure: Option<&mut SubrClosure>,
    lclosures: Option<&mut [SubrClosure]>,
    analyze_hints: bool,
) -> bool {
    let fd = acc.fd(old);
    if fd >= acc.fd_count {
        return false;
    }
    let char_string = acc.char_string(old);
    cs.reserve_for(char_string.len());
    let Some(ls) = lsubrs.get_fd(fd as usize) else {
        return false;
    };
    let lc = match lclosures {
        Some(lcs) => match lcs.get_mut(fd as usize) {
            Some(c) => Some(c),
            None => return false,
        },
        None => None,
    };
    let mut env = Env::new(char_string, acc.gsubrs, acc.local_subrs(fd));
    let mut ss = SubrSubset {
        programs: Programs {
            charstring: cs,
            gsubrs,
            lsubrs: ls,
        },
        global_closure: gclosure,
        local_closure: lc,
        current: (Kind::CharString, 0),
    };
    if !cs::interpret(&mut env, &mut ss) {
        return false;
    }
    ss.complete(&mut env);
    if analyze_hints {
        let mut drop = DropState::default();
        if drop_hints_in_str(&mut ss.programs, (Kind::CharString, 0), &mut drop) {
            ss.programs.charstring.hint_dropped = true;
        }
    }
    true
}

/// [`CffCache`] of `font`, or `None` when HarfBuzz's accelerator is not
/// valid or a glyph cannot be parsed (HarfBuzz's preprocessing then
/// fails and leaves no accelerator).
pub(crate) fn prepare(font: &Font<'_>) -> Option<CffCache> {
    let acc = Acc::new(font)?;
    let n = acc.num_glyphs();
    let mut charstrings = vec![Parsed::default(); n as usize];
    let (mut gsubrs, mut lsubrs) = empty_subrs(&acc);
    for (g, cs) in (0..n).zip(charstrings.iter_mut()) {
        // populating the accelerator analyzes the hints of every glyph.
        let ok = parse_glyph(
            &acc,
            g,
            cs,
            SubrMut::Dense(&mut gsubrs),
            SubrBankMut::Dense(&mut lsubrs),
            None,
            None,
            true,
        );
        if !ok {
            return None;
        }
        cs.compact();
    }
    gsubrs.iter_mut().for_each(Parsed::compact);
    lsubrs.iter_mut().flatten().for_each(Parsed::compact);
    let charstrings_bank = RelocCffBank::from_parsed(&charstrings, |g| {
        acc.char_string(u32::try_from(g).unwrap_or(0))
    });
    let gsubrs_bank = RelocCffBank::from_parsed(&gsubrs, |i| {
        acc.gsubrs.get(u32::try_from(i).unwrap_or(0)).unwrap_or(&[])
    });
    let lsubrs_banks = (0..acc.fd_count)
        .zip(lsubrs.iter())
        .map(|(fd, ls)| {
            let src = acc.local_subrs(fd);
            RelocCffBank::from_parsed(ls, |i| {
                src.get(u32::try_from(i).unwrap_or(0)).unwrap_or(&[])
            })
        })
        .collect();
    Some(CffCache {
        charstrings: charstrings_bank,
        gsubrs: gsubrs_bank,
        lsubrs: lsubrs_banks,
    })
}

/// The subroutine subsetter (`subr_subsetter_t`) after `subset`: the
/// parsed programs, borrowed from a [`CffCache`] or parsed for the plan.
struct Subrs<'c> {
    /// By index in `plan.glyphs.new_to_old` when parsed for the plan.
    charstrings: Vec<Parsed>,
    /// By old glyph id when backed by [`RelocCffBank`].
    cached: Option<&'c RelocCffBank>,
    gsubrs: SubrList<'c>,
    lsubrs: Vec<SubrList<'c>>,
    global_remap: Remap,
    local_remaps: Vec<Remap>,
}

/// `subr_subsetter_t::subset`.
fn subset_subrs<'c>(plan: &'c Plan, acc: &Acc<'_>, tag: Tag) -> Result<Subrs<'c>, SubsetError> {
    let fail = SubsetError::Failed { tag };
    let drop_hints = plan.flags.has(Flags::NO_HINTING);
    let fd_count = acc.fd_count as usize;
    let cache = plan.prepared.as_ref().and_then(|p| p.cff());
    let (gsubr_count, lsubr_counts): (usize, Vec<usize>) = match cache {
        Some(c) => (
            c.gsubrs.len(),
            c.lsubrs.iter().map(RelocCffBank::len).collect::<Vec<_>>(),
        ),
        None => (
            acc.gsubrs.len() as usize,
            (0..acc.fd_count)
                .map(|fd| acc.local_subrs(fd).len() as usize)
                .collect(),
        ),
    };
    let dense = dense_subr_budget(gsubr_count, lsubr_counts.iter().copied());
    let slots = |count| if dense { count } else { 0 };

    let mut gclosure =
        (cache.is_none() && !drop_hints).then(|| SubrClosure::new(slots(gsubr_count)));
    let mut lclosures = (cache.is_none() && !drop_hints).then(|| {
        lsubr_counts
            .iter()
            .map(|&len| SubrClosure::new(slots(len)))
            .collect::<Vec<_>>()
    });

    let mut subrs = if let Some(c) = cache {
        Subrs {
            charstrings: Vec::new(),
            cached: Some(&c.charstrings),
            gsubrs: SubrList::Reloc(&c.gsubrs),
            lsubrs: c.lsubrs.iter().map(SubrList::Reloc).collect(),
            global_remap: Remap::default(),
            local_remaps: Vec::new(),
        }
    } else {
        let mut charstrings = vec![Parsed::default(); plan.glyphs.new_to_old.len()];
        let mut gsubrs = SparseSubrs::new(gsubr_count);
        let mut lsubrs: Vec<SparseSubrs> = lsubr_counts
            .iter()
            .map(|&len| SparseSubrs::new(len))
            .collect();
        for (cs, &(new, old)) in charstrings.iter_mut().zip(&plan.glyphs.new_to_old) {
            if new >= plan.num_output_glyphs {
                return Err(fail);
            }
            let ok = parse_glyph(
                acc,
                old,
                cs,
                SubrMut::Sparse(&mut gsubrs),
                SubrBankMut::Sparse(&mut lsubrs),
                gclosure.as_mut(),
                lclosures.as_deref_mut(),
                drop_hints,
            );
            if !ok {
                return Err(fail);
            }
        }
        Subrs {
            charstrings,
            cached: None,
            gsubrs: SubrList::Sparse(gsubrs),
            lsubrs: lsubrs.into_iter().map(SubrList::Sparse).collect(),
            global_remap: Remap::default(),
            local_remaps: Vec::new(),
        }
    };

    // With a cache the closures are computed from the relocatable banks;
    // when dropping hints they are computed again without the hints.
    if let Some(c) = cache {
        let mut globals = SubrClosure::new(slots(c.gsubrs.len()));
        let mut locals = c
            .lsubrs
            .iter()
            .map(|ls| SubrClosure::new(slots(ls.len())))
            .collect::<Vec<_>>();
        let mut work = Vec::new();
        for &(_new, old) in &plan.glyphs.new_to_old {
            let fd = acc.fd(old) as usize;
            if fd >= fd_count {
                return Err(fail);
            }
            let (Some(ls), Some(lc)) = (c.lsubrs.get(fd), locals.get_mut(fd)) else {
                return Err(fail);
            };
            if (old as usize) >= c.charstrings.len() {
                return Err(fail);
            }
            collect_subr_refs_reloc(
                &c.charstrings,
                old as usize,
                &c.gsubrs,
                ls,
                drop_hints,
                &mut globals,
                lc,
                &mut work,
            );
        }
        subrs.global_remap = closure_into_remap(globals);
        subrs.local_remaps = locals.into_iter().map(closure_into_remap).collect();
    } else if drop_hints {
        let mut globals = SubrClosure::new(slots(subrs.gsubrs.len()));
        let mut locals = subrs
            .lsubrs
            .iter()
            .map(|ls| SubrClosure::new(slots(ls.len())))
            .collect::<Vec<_>>();
        let mut work = Vec::new();
        let SubrList::Sparse(ref gsubrs_sparse) = subrs.gsubrs else {
            return Err(fail);
        };
        for (idx, &(_new, old)) in plan.glyphs.new_to_old.iter().enumerate() {
            let fd = acc.fd(old) as usize;
            if fd >= fd_count {
                return Err(fail);
            }
            let (Some(cs), Some(SubrList::Sparse(ls)), Some(lc)) = (
                subrs.charstrings.get(idx),
                subrs.lsubrs.get(fd),
                locals.get_mut(fd),
            ) else {
                return Err(fail);
            };
            collect_subr_refs(
                cs,
                gsubrs_sparse,
                ls,
                drop_hints,
                &mut globals,
                lc,
                &mut work,
            );
        }
        subrs.global_remap = closure_into_remap(globals);
        subrs.local_remaps = locals.into_iter().map(closure_into_remap).collect();
    } else if let (Some(gc), Some(lcs)) = (gclosure, lclosures) {
        subrs.global_remap = closure_into_remap(gc);
        subrs.local_remaps = lcs.into_iter().map(closure_into_remap).collect();
    }
    Ok(subrs)
}

impl Subrs<'_> {
    /// Exact byte length written by [`Subrs::encode`].
    fn encoded_len(&self, p: &Parsed, src: &[u8], fd: u32, hinting: bool) -> usize {
        let local_remap = self.local_remaps.get(fd as usize);
        let mut len = p
            .prefix
            .filter(|_| !hinting && p.hint_dropped)
            .map_or(0, cs::num_cs_encoded_len);
        for t in p.values.iter().filter(|t| hinting || !t.hinting) {
            let call_len = match t.op {
                cs::CALLSUBR => {
                    let n = local_remap.map_or(0, |r| r.biased(t.subr_num));
                    cs::int_encoded_len(n)
                }
                cs::CALLGSUBR => cs::int_encoded_len(self.global_remap.biased(t.subr_num)),
                _ => 0,
            };
            let body_len = src.get(t.start..t.end).map_or(0, <[u8]>::len);
            len = len.saturating_add(call_len).saturating_add(body_len);
        }
        len
    }

    /// `encode_str`.
    fn encode(&self, out: &mut Vec<u8>, p: &Parsed, src: &[u8], fd: u32, hinting: bool) {
        let local_remap = self.local_remaps.get(fd as usize);
        if let Some(w) = p.prefix.filter(|_| !hinting && p.hint_dropped) {
            cs::encode_num_cs(out, w);
        }
        for t in p.values.iter().filter(|t| hinting || !t.hinting) {
            match t.op {
                cs::CALLSUBR => {
                    let n = local_remap.map_or(0, |r| r.biased(t.subr_num));
                    cs::encode_int(out, n);
                }
                cs::CALLGSUBR => cs::encode_int(out, self.global_remap.biased(t.subr_num)),
                _ => {}
            }
            out.extend_from_slice(src.get(t.start..t.end).unwrap_or(&[]));
        }
    }
}

/// `cff1_subset_plan::create`.
fn create(plan: &Plan, acc: &Acc<'_>, tag: Tag) -> Result<CffPlan, SubsetError> {
    let fail = SubsetError::Failed { tag };
    if plan.glyphs.old_gid(0) != Some(0) {
        return Err(fail);
    }
    let flags = plan.flags;
    let num_glyphs = plan.num_output_glyphs;
    let drop_hints = flags.has(Flags::NO_HINTING);
    let desubroutinize = flags.has(Flags::DESUBROUTINIZE);
    let identity_charset = flags.has(Flags::CFF_IDENTITY_CHARSET) && acc.is_cid();
    let min_charstrings_off_size = if flags.has(Flags::IFTB_REQUIREMENTS) {
        4
    } else {
        0
    };
    let subset_charset = !acc.is_predef_charset()
        || identity_charset
        || plan.glyphs.new_to_old.iter().any(|&(n, o)| n != o);
    let subset_encoding = !acc.is_cid() && !acc.is_predef_encoding();

    let mut top_ops = acc.top.ops.clone();
    if subset_encoding && !acc.top.has_op(dict::ENCODING) {
        top_ops.push(DictOp::empty(dict::ENCODING));
    }
    if subset_charset && !acc.top.has_op(dict::CHARSET) {
        top_ops.push(DictOp::empty(dict::CHARSET));
    }

    let (subset_fdcount, fdselect_ranges, fdmap) = if acc.is_cid() {
        let fp = plan_fdselect(plan, &acc.fd_select, acc.num_glyphs(), acc.fd_count).ok_or(fail)?;
        (fp.count, fp.ranges, fp.fdmap)
    } else {
        (1, Vec::new(), FdMap([(0, 0)].into_iter().collect()))
    };

    // collect_sids_in_dicts
    let mut sidmap = SidMap::default();
    let mut top_names = [UNDEF_SID; dict::NAME_COUNT];
    for (slot, &sid) in top_names.iter_mut().zip(&acc.top.names) {
        if sid != UNDEF_SID {
            *slot = sidmap.add(sid);
        }
    }
    if acc.is_cid() {
        for (i, (fd, _)) in (0u32..).zip(&acc.font_dicts) {
            if fdmap.has(i) {
                sidmap.add(fd.font_name);
            }
        }
    }
    if sidmap.vector.len() > 0x8000 {
        return Err(fail);
    }

    // plan_subset_charset
    let mut charset_ranges = Vec::new();
    let mut charset_format = 0u8;
    if subset_charset {
        let mut source = if identity_charset {
            None
        } else {
            CharsetCursor::new(acc.data, acc.offsets.charset)
        };
        let source_glyphs = acc.num_glyphs();
        let mut last_sid = UNDEF_CODE.wrapping_sub(1);
        for (glyph, old) in old_glyphs(plan) {
            let sid = if identity_charset {
                glyph
            } else {
                let sid = source
                    .as_mut()
                    .and_then(|cursor| cursor.sid(old, source_glyphs))
                    .unwrap_or_else(|| acc.hb.sid(old));
                if acc.is_cid() { sid } else { sidmap.add(sid) }
            };
            if sid != last_sid.wrapping_add(1) {
                charset_ranges.push((sid, glyph));
            }
            last_sid = sid;
        }
        complete(&mut charset_ranges, num_glyphs);
        let size0 = u64::from(num_glyphs.saturating_sub(1)).saturating_mul(2);
        let format1_count: u64 = charset_ranges
            .iter()
            .map(|r| u64::from(r.1 / 0x100).saturating_add(1))
            .sum();
        let size1 = format1_count.saturating_mul(3);
        let size2 = (charset_ranges.len() as u64).saturating_mul(4);
        charset_format = if size0 < size1.min(size2) {
            0
        } else if size1 <= size2 {
            1
        } else {
            2
        };
    }

    // Programs.
    let fd_count = acc.fd_count;
    let mut globalsubrs = ProgramIndex::default();
    let mut localsubrs = Vec::new();
    const ENDCHAR: &[u8] = &[cs::ENDCHAR_BYTE];
    let mut charstrings = ProgramIndex::new(num_glyphs as usize);
    if desubroutinize {
        for i in 0..num_glyphs {
            let Some(old) = plan.glyphs.old_gid(i) else {
                charstrings.push(ENDCHAR);
                continue;
            };
            let fd = acc.fd(old);
            if fd >= fd_count {
                return Err(fail);
            }
            let mut env = Env::new(acc.char_string(old), acc.gsubrs, acc.local_subrs(fd));
            if !charstrings
                .push_with(|out| cs::interpret(&mut env, &mut Flatten { out, drop_hints }))
            {
                return Err(fail);
            }
        }
    } else {
        let subrs = subset_subrs(plan, acc, tag)?;
        let identity_programs = !drop_hints
            && flags.has(Flags::NOTDEF_OUTLINE)
            && num_glyphs == acc.num_glyphs()
            && plan.glyphs.new_to_old.len() == num_glyphs as usize
            && plan.glyphs.new_to_old.iter().all(|&(n, o)| n == o);
        let copy = identity_programs
            && subrs.global_remap.back.len() == acc.gsubrs.len() as usize
            && (0..fd_count).filter(|&fd| fdmap.has(fd)).all(|fd| {
                subrs
                    .local_remaps
                    .get(fd as usize)
                    .is_some_and(|r| r.back.len() == acc.local_subrs(fd).len() as usize)
            });
        if copy {
            globalsubrs = ProgramIndex::copy_index(acc.gsubrs);
            localsubrs = (0..fd_count)
                .map(|fd| {
                    if fdmap.has(fd) {
                        ProgramIndex::copy_index(acc.local_subrs(fd))
                    } else {
                        ProgramIndex::default()
                    }
                })
                .collect();
            let total_bytes: usize = (0..acc.num_glyphs())
                .map(|g| acc.char_string(g).len())
                .sum();
            charstrings.reserve_data(total_bytes);
            for glyph in 0..acc.num_glyphs() {
                charstrings.push(acc.char_string(glyph));
            }
        } else if let Some(cs_bank) = subrs.cached {
            let hinting = !drop_hints;
            let mut cs_bytes = 0usize;
            let mut last_len = 0u32;
            for &(gid, old) in &plan.glyphs.new_to_old {
                if gid > last_len {
                    cs_bytes = cs_bytes.saturating_add(gid.saturating_sub(last_len) as usize);
                }
                last_len = gid.saturating_add(1);
                let fd = acc.fd(old);
                if fd >= fd_count || (old as usize) >= cs_bank.len() {
                    return Err(fail);
                }
                let local_remap = subrs.local_remaps.get(fd as usize);
                cs_bytes = cs_bytes.saturating_add(cs_bank.encoded_len(
                    old as usize,
                    &subrs.global_remap,
                    local_remap,
                    hinting,
                ));
            }
            if num_glyphs > last_len {
                cs_bytes = cs_bytes.saturating_add(num_glyphs.saturating_sub(last_len) as usize);
            }
            charstrings.reserve_data(cs_bytes);

            let mut last = 0u32;
            for &(gid, old) in &plan.glyphs.new_to_old {
                while last < gid {
                    charstrings.push(ENDCHAR);
                    last = last.saturating_add(1);
                }
                last = last.saturating_add(1);
                let fd = acc.fd(old);
                if fd >= fd_count || (old as usize) >= cs_bank.len() {
                    return Err(fail);
                }
                let local_remap = subrs.local_remaps.get(fd as usize);
                charstrings.push_with(|out| {
                    cs_bank.encode(out, old as usize, &subrs.global_remap, local_remap, hinting);
                });
            }
            while last < num_glyphs {
                charstrings.push(ENDCHAR);
                last = last.saturating_add(1);
            }
            let encode_bank = |bank: &RelocCffBank, remap: &Remap, fd| {
                let local_remap = subrs.local_remaps.get(fd as usize);
                let total_bytes: usize = remap
                    .back
                    .iter()
                    .map(|&old| {
                        let idx = old as usize;
                        if idx < bank.len() {
                            bank.encoded_len(idx, &subrs.global_remap, local_remap, hinting)
                        } else {
                            0
                        }
                    })
                    .sum();
                let mut result = ProgramIndex::with_capacity(remap.back.len(), total_bytes);
                for &old in &remap.back {
                    let idx = old as usize;
                    result.push_with(|out| {
                        if idx < bank.len() {
                            bank.encode(out, idx, &subrs.global_remap, local_remap, hinting);
                        }
                    });
                }
                result
            };
            globalsubrs = match &subrs.gsubrs {
                SubrList::Reloc(bank) => encode_bank(bank, &subrs.global_remap, 0),
                SubrList::Sparse(_) => return Err(fail),
            };
            localsubrs = (0..fd_count)
                .map(|fd| {
                    if !fdmap.has(fd) {
                        return ProgramIndex::default();
                    }
                    let Some(SubrList::Reloc(bank)) = subrs.lsubrs.get(fd as usize) else {
                        return ProgramIndex::default();
                    };
                    subrs
                        .local_remaps
                        .get(fd as usize)
                        .map_or_else(ProgramIndex::default, |r| encode_bank(bank, r, fd))
                })
                .collect();
        } else {
            let hinting = !drop_hints;
            let mut cs_bytes = 0usize;
            let mut last_len = 0u32;
            for (idx, &(gid, old)) in plan.glyphs.new_to_old.iter().enumerate() {
                if gid > last_len {
                    cs_bytes = cs_bytes.saturating_add(gid.saturating_sub(last_len) as usize);
                }
                last_len = gid.saturating_add(1);
                let fd = acc.fd(old);
                if fd >= fd_count {
                    return Err(fail);
                }
                let p = subrs.charstrings.get(idx).ok_or(fail)?;
                cs_bytes = cs_bytes.saturating_add(subrs.encoded_len(
                    p,
                    acc.char_string(old),
                    fd,
                    hinting,
                ));
            }
            if num_glyphs > last_len {
                cs_bytes = cs_bytes.saturating_add(num_glyphs.saturating_sub(last_len) as usize);
            }
            charstrings.reserve_data(cs_bytes);

            let mut last = 0u32;
            for (idx, &(gid, old)) in plan.glyphs.new_to_old.iter().enumerate() {
                while last < gid {
                    charstrings.push(ENDCHAR);
                    last = last.saturating_add(1);
                }
                last = last.saturating_add(1);
                let fd = acc.fd(old);
                if fd >= fd_count {
                    return Err(fail);
                }
                let p = subrs.charstrings.get(idx).ok_or(fail)?;
                charstrings
                    .push_with(|out| subrs.encode(out, p, acc.char_string(old), fd, hinting));
            }
            while last < num_glyphs {
                charstrings.push(ENDCHAR);
                last = last.saturating_add(1);
            }
            let encode_index = |source: HbIndex<'_>, parsed: &SparseSubrs, remap: &Remap, fd| {
                let total_bytes: usize = remap
                    .back
                    .iter()
                    .map(|&old| {
                        let src = source.get(old).unwrap_or(&[]);
                        parsed
                            .get(old)
                            .map_or(0, |p| subrs.encoded_len(p, src, fd, hinting))
                    })
                    .sum();
                let mut result = ProgramIndex::with_capacity(remap.back.len(), total_bytes);
                for &old in &remap.back {
                    let src = source.get(old).unwrap_or(&[]);
                    result.push_with(|out| {
                        if let Some(p) = parsed.get(old) {
                            subrs.encode(out, p, src, fd, hinting);
                        }
                    });
                }
                result
            };
            let SubrList::Sparse(ref gsubrs_sparse) = subrs.gsubrs else {
                return Err(fail);
            };
            globalsubrs = encode_index(acc.gsubrs, gsubrs_sparse, &subrs.global_remap, 0);
            localsubrs = (0..fd_count)
                .map(|fd| {
                    if !fdmap.has(fd) {
                        return ProgramIndex::default();
                    }
                    let Some(SubrList::Sparse(parsed)) = subrs.lsubrs.get(fd as usize) else {
                        return ProgramIndex::default();
                    };
                    subrs
                        .local_remaps
                        .get(fd as usize)
                        .map_or_else(ProgramIndex::default, |r| {
                            encode_index(acc.local_subrs(fd), parsed, r, fd)
                        })
                })
                .collect();
        }
    }

    // plan_subset_encoding
    let mut enc_ranges = Vec::new();
    let mut enc_supp = Vec::new();
    let mut enc_num_codes = num_glyphs.saturating_sub(1);
    let mut enc_format = 0u8;
    if subset_encoding {
        let mut last_code = UNDEF_CODE.wrapping_sub(1);
        let mut end = num_glyphs.max(1);
        for (glyph, old) in old_glyphs(plan) {
            let code = acc.glyph_to_code(old);
            if code == UNDEF_CODE {
                enc_num_codes = glyph.saturating_sub(1);
                end = glyph;
                break;
            }
            if code != last_code.wrapping_add(1) {
                enc_ranges.push((code, glyph));
            }
            last_code = code;
            let sid = acc.hb.sid(old);
            for c in acc.supplement_codes(sid) {
                enc_supp.push((c, sid));
            }
        }
        complete(&mut enc_ranges, end);
        let size0 = u64::from(enc_num_codes).saturating_add(1);
        let size1 = (enc_ranges.len() as u64)
            .saturating_mul(2)
            .saturating_add(1);
        enc_format = if enc_num_codes <= 0xFF && size0 < size1 {
            0
        } else {
            1
        };
    }

    let fontdicts: Vec<(Option<usize>, u32)> = if acc.is_cid() {
        (0u32..)
            .zip(&acc.font_dicts)
            .filter(|(i, _)| fdmap.has(*i))
            .map(|(i, (d, _))| (Some(i as usize), sidmap.get(d.font_name)))
            .collect()
    } else {
        vec![(None, UNDEF_SID)]
    };
    if charstrings.sizes.len() != num_glyphs as usize || fontdicts.len() != subset_fdcount as usize
    {
        return Err(fail);
    }
    Ok(CffPlan {
        num_glyphs,
        drop_hints,
        desubroutinize,
        min_charstrings_off_size,
        top_ops,
        top_names,
        fdselect_ranges,
        fdmap,
        sidmap,
        subset_charset,
        charset_format,
        charset_ranges,
        subset_encoding,
        enc_format,
        enc_num_codes,
        enc_ranges,
        enc_supp,
        charstrings,
        globalsubrs,
        localsubrs,
        fontdicts,
    })
}

/// `hb_bit_storage`.
fn bit_storage(v: u32) -> u32 {
    32u32.saturating_sub(v.leading_zeros())
}

/// `CFFIndex::serialize_header` (16-bit count): the count, the offset
/// size and the offsets of items of `sizes` bytes.
pub(super) fn index_header(s: &mut Serializer, sizes: &[usize], min_off_size: u32) -> bool {
    index_header_n(s, sizes, min_off_size, false)
}

/// `CFFIndex::serialize_header` with a 32-bit count (CFF2) when `wide`.
pub(super) fn index_header_n(
    s: &mut Serializer,
    sizes: &[usize],
    min_off_size: u32,
    wide: bool,
) -> bool {
    let data_size: u64 = sizes.iter().map(|&l| l as u64).sum();
    let data = u32::try_from(data_size).unwrap_or(u32::MAX);
    let off_size = (bit_storage(data.saturating_add(1)).saturating_add(7) / 8).max(min_off_size);
    let ok = if wide {
        let at = s.zeros(4);
        s.check_assign_u32(at, sizes.len() as u64, Errors::ARRAY_OVERFLOW)
    } else {
        let at = s.zeros(2);
        s.check_assign_u16(at, sizes.len() as u64, Errors::ARRAY_OVERFLOW)
    };
    if !ok {
        return false;
    }
    if sizes.is_empty() {
        return true;
    }
    s.u8(u8::try_from(off_size).unwrap_or(4));
    let mut offset = 1u32;
    let put = |s: &mut Serializer, v: u32| {
        let b = v.to_be_bytes();
        s.extend(
            b.get(4usize.saturating_sub(off_size as usize)..)
                .unwrap_or(&[]),
        );
    };
    for &l in sizes {
        put(s, offset);
        offset = offset.wrapping_add(u32::try_from(l).unwrap_or(u32::MAX));
    }
    put(s, offset);
    true
}

/// `CFFIndex::serialize` of `items`.
pub(super) fn index(s: &mut Serializer, items: &[Vec<u8>], min_off_size: u32) -> bool {
    index_n(s, items, min_off_size, false)
}

/// `CFFIndex::serialize` with a 32-bit count (CFF2) when `wide`.
pub(crate) fn index_n(
    s: &mut Serializer,
    items: &[Vec<u8>],
    min_off_size: u32,
    wide: bool,
) -> bool {
    let sizes: Vec<usize> = items.iter().map(Vec::len).collect();
    if !index_header_n(s, &sizes, min_off_size, wide) {
        return false;
    }
    for it in items {
        s.extend(it);
    }
    !s.in_error()
}

fn index_slices(s: &mut Serializer, items: &[&[u8]], min_off_size: u32) -> bool {
    let sizes: Vec<usize> = items.iter().map(|it| it.len()).collect();
    if !index_header_n(s, &sizes, min_off_size, false) {
        return false;
    }
    for it in items {
        s.extend(it);
    }
    !s.in_error()
}

pub(super) fn op_bytes(op: u32) -> ([u8; 2], usize) {
    let low = u8::try_from(op & 0xFF).unwrap_or(0);
    if op >= 256 {
        ([12, low], 2)
    } else {
        ([low, 0], 1)
    }
}

fn write_op(s: &mut Serializer, op: u32) {
    let (buf, len) = op_bytes(op);
    s.extend(buf.get(..len).unwrap_or(&[]));
}

/// `UnsizedByteStr::serialize_int2`.
pub(super) fn int2(s: &mut Serializer, v: i64) -> bool {
    s.u8(28);
    let at = s.zeros(2);
    let fits = (-32768..=32767).contains(&v);
    s.set_u16(at, u16::try_from(v & 0xFFFF).unwrap_or(0));
    fits || s.err(Errors::INT_OVERFLOW)
}

/// `Dict::serialize_int2_op`.
pub(super) fn int2_op(s: &mut Serializer, op: u32, v: i64) -> bool {
    let ok = int2(s, v);
    write_op(s, op);
    ok && !s.in_error()
}

/// `Dict::serialize_link4_op`.
pub(super) fn link4_op(s: &mut Serializer, op: u32, link: ObjIdx, whence: Whence) {
    let at = s.extend(&[29, 0, 0, 0, 0]).saturating_add(1);
    write_op(s, op);
    s.add_link(at, 4, true, link, whence, 0);
}

/// `Dict::serialize_link2_op`.
pub(super) fn link2_op(s: &mut Serializer, op: u32, link: ObjIdx) {
    let at = s.extend(&[28, 0, 0]).saturating_add(1);
    write_op(s, op);
    s.add_link(at, 2, true, link, Whence::Head, 0);
}

fn sid_value(sid: u32) -> i64 {
    i64::from(sid)
}

/// The links the Top DICT writes (`cff1_sub_table_info_t`).
#[derive(Default)]
struct Info {
    charset: ObjIdx,
    encoding: ObjIdx,
    char_strings: ObjIdx,
    fd_array: ObjIdx,
    fd_select: ObjIdx,
    private: (usize, ObjIdx),
}

/// `accelerator_subset_t::serialize`.
fn serialize<'a>(s: &mut Serializer, acc: &Acc<'a>, p: &CffPlan) -> bool {
    let mut info = Info::default();
    let bytes = |d: &'a [u8], o: &DictOp| -> &'a [u8] { d.get(o.start..o.end).unwrap_or(&[]) };

    // CharStrings first, so that they are laid out last.
    s.push();
    if !p.charstrings.write(s, p.min_charstrings_off_size) {
        s.pop_discard();
        return false;
    }
    info.char_strings = s.pop_pack(false);

    // Private DICTs and local subroutines.
    let mut privates = vec![(0usize, 0 as ObjIdx); p.fontdicts.len()];
    for (i, (pd, pbytes, _)) in acc.privates.iter().enumerate().rev() {
        let i32_ = u32::try_from(i).unwrap_or(u32::MAX);
        if !p.fdmap.has(i32_) {
            continue;
        }
        let mut subrs_link = 0;
        if let Some(local) = p.localsubrs.get(i).filter(|local| !local.sizes.is_empty()) {
            s.push();
            if !local.write(s, 0) {
                s.pop_discard();
                return false;
            }
            subrs_link = s.pop_pack(true);
        }
        s.push();
        for o in &pd.ops {
            if p.drop_hints && dict::is_hint_op(o.op) {
                continue;
            }
            if o.op == dict::SUBRS {
                if !p.desubroutinize && subrs_link != 0 {
                    link2_op(s, o.op, subrs_link);
                }
                continue;
            }
            s.extend(bytes(pbytes, o));
        }
        if s.in_error() {
            s.pop_discard();
            return false;
        }
        let size = s.len();
        let link = s.pop_pack(true);
        if let Some(slot) = privates.get_mut(p.fdmap.get(i32_) as usize) {
            *slot = (size, link);
        }
    }
    if !acc.is_cid() {
        info.private = privates.first().copied().unwrap_or((0, 0));
    }

    // FDArray.
    if acc.is_cid() {
        s.push();
        s.push();
        let mut sizes = Vec::new();
        for ((fd, font_name), &(size, link)) in p.fontdicts.iter().zip(&privates) {
            let start = s.len();
            if let Some((d, b)) = fd.and_then(|i| acc.font_dicts.get(i)) {
                for o in &d.ops {
                    match o.op {
                        dict::FONT_NAME => {
                            int2_op(s, o.op, sid_value(*font_name));
                        }
                        dict::PRIVATE => {
                            int2(s, i64::try_from(size).unwrap_or(i64::MAX));
                            link4_op(s, o.op, link, Whence::Absolute);
                        }
                        _ => {
                            s.extend(bytes(b, o));
                        }
                    }
                }
            }
            sizes.push(s.len().saturating_sub(start));
        }
        s.pop_pack(false);
        if !index_header(s, &sizes, 0) {
            s.pop_discard();
            return false;
        }
        info.fd_array = s.pop_pack(false);
    }

    // FDSelect.
    if acc.is_cid() {
        s.push();
        fdselect(s, p.num_glyphs, 3, &p.fdselect_ranges);
        info.fd_select = s.pop_pack(true);
    }

    // Charset.
    if p.subset_charset {
        s.push();
        s.u8(p.charset_format);
        let lo16 = |v: u32| u16::try_from(v & 0xFFFF).unwrap_or(0);
        match p.charset_format {
            0 => {
                for &(sid, n_left) in &p.charset_ranges {
                    let mut sid = sid;
                    for _ in 0..=n_left {
                        s.u16(lo16(sid));
                        sid = sid.wrapping_add(1);
                    }
                }
            }
            1 => {
                for &(sid, n_left) in &p.charset_ranges {
                    let (mut sid, mut left) = (sid, n_left);
                    loop {
                        s.u16(lo16(sid));
                        s.u8(u8::try_from(left.min(0xFF)).unwrap_or(0xFF));
                        if left <= 0xFF {
                            break;
                        }
                        sid = sid.wrapping_add(0x100);
                        left = left.saturating_sub(0x100);
                    }
                }
            }
            _ => {
                let mut all = 0u32;
                for &(sid, n_left) in &p.charset_ranges {
                    all |= n_left;
                    s.u16(lo16(sid));
                    s.u16(lo16(n_left));
                }
                if all > 0xFFFF {
                    s.pop_discard();
                    return false;
                }
            }
        }
        info.charset = s.pop_pack(true);
    }

    // Encoding.
    if p.subset_encoding {
        s.push();
        let supp = if p.enc_supp.is_empty() { 0 } else { 0x80 };
        s.u8(p.enc_format | supp);
        let lo8 = |v: u32| u8::try_from(v & 0xFF).unwrap_or(0);
        if p.enc_format == 0 {
            s.u8(lo8(p.enc_num_codes));
            let mut glyph = 0u32;
            for &(code, n_left) in &p.enc_ranges {
                let mut code = code;
                for _ in 0..=n_left {
                    s.u8(lo8(code));
                    glyph = glyph.saturating_add(1);
                    code = code.wrapping_add(1);
                }
                if glyph > 0x100 || code > 0x100 {
                    s.pop_discard();
                    return false;
                }
            }
        } else {
            if p.enc_ranges.len() > 0xFF {
                s.err(Errors::OTHER);
                return false;
            }
            s.u8(lo8(u32::try_from(p.enc_ranges.len()).unwrap_or(0)));
            for &(code, n_left) in &p.enc_ranges {
                if code > 0xFF || n_left > 0xFF {
                    s.pop_discard();
                    return false;
                }
                s.u8(lo8(code));
                s.u8(lo8(n_left));
            }
        }
        if !p.enc_supp.is_empty() {
            s.u8(lo8(u32::try_from(p.enc_supp.len()).unwrap_or(0)));
            for &(code, sid) in &p.enc_supp {
                s.u8(lo8(code));
                s.u16(u16::try_from(sid & 0xFFFF).unwrap_or(0));
            }
        }
        info.encoding = s.pop_pack(true);
    }

    // Global subroutines.
    s.push();
    if !p.globalsubrs.write(s, 0) {
        s.pop_discard();
        return false;
    }
    s.pop_pack(false);

    // String INDEX.
    s.push();
    if acc.strings.is_empty() || p.sidmap.vector.is_empty() {
        s.u16(0);
    } else {
        let items: Vec<&[u8]> = p
            .sidmap
            .vector
            .iter()
            .map(|&k| acc.strings.get(k).unwrap_or(&[]))
            .collect();
        if !index_slices(s, &items, 0) {
            s.pop_discard();
            return false;
        }
    }
    s.pop_pack(true);

    // Header and Name INDEX.
    s.extend(&[1, 0, 4, 4]);
    s.extend(acc.names);

    // Top DICT.
    s.push();
    for o in &p.top_ops {
        let ok = match o.op {
            dict::CHARSET if info.charset != 0 => {
                link4_op(s, o.op, info.charset, Whence::Absolute);
                true
            }
            dict::ENCODING if info.encoding != 0 => {
                link4_op(s, o.op, info.encoding, Whence::Absolute);
                true
            }
            dict::PRIVATE => {
                let ok = int2(s, i64::try_from(info.private.0).unwrap_or(i64::MAX));
                link4_op(s, o.op, info.private.1, Whence::Absolute);
                ok
            }
            op if dict::name_index(op).is_some() => {
                let sid = dict::name_index(op)
                    .and_then(|i| p.top_names.get(i))
                    .copied()
                    .unwrap_or(UNDEF_SID);
                int2_op(s, op, sid_value(sid))
            }
            dict::ROS => {
                let len = o.end.saturating_sub(o.start);
                if len < o.last_arg.saturating_add(3) {
                    false
                } else {
                    let a = int2(s, sid_value(p.top_names[dict::REGISTRY]));
                    let b = int2(s, sid_value(p.top_names[dict::ORDERING]));
                    let supp = acc
                        .top_bytes
                        .get(o.start.saturating_add(o.last_arg)..o.end)
                        .unwrap_or(&[]);
                    s.extend(supp);
                    a && b
                }
            }
            dict::CHAR_STRINGS => {
                link4_op(s, o.op, info.char_strings, Whence::Absolute);
                true
            }
            dict::FD_ARRAY => {
                link4_op(s, o.op, info.fd_array, Whence::Absolute);
                true
            }
            dict::FD_SELECT => {
                link4_op(s, o.op, info.fd_select, Whence::Absolute);
                true
            }
            _ => {
                s.extend(bytes(acc.top_bytes, o));
                true
            }
        };
        if !ok || s.in_error() {
            s.pop_discard();
            return false;
        }
    }
    let top_size = s.len();
    s.pop_pack(false);
    index_header(s, &[top_size], 0) && !s.in_error()
}

/// `cff1::accelerator_subset_t::subset`.
pub(crate) fn subset(
    plan: &Plan,
    font: &Font<'_>,
    tag: Tag,
    _src: &[u8],
    s: &mut Serializer,
    _tables: &mut Tables,
) -> Result<bool, SubsetError> {
    let acc = Acc::new(font).ok_or(SubsetError::Failed { tag })?;
    let p = create(plan, &acc, tag)?;
    if !serialize(s, &acc, &p) {
        return Err(SubsetError::Failed { tag });
    }
    Ok(true)
}

#[cfg(test)]
mod subr_limit_tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::needless_range_loop
    )]

    use super::*;

    #[test]
    fn adr0133_i2_dense_budget_counts_global_and_each_fd() {
        const HALF: usize = DENSE_SUBR_LIMIT / 2;
        assert!(dense_subr_budget(HALF, [HALF - 1]));
        assert!(dense_subr_budget(HALF, [HALF]));
        assert!(!dense_subr_budget(HALF, [HALF + 1]));
        assert!(dense_subr_budget(1, [HALF, HALF - 1]));
        assert!(!dense_subr_budget(1, [HALF, HALF]));
        assert!(!dense_subr_budget(0, [HALF, HALF + 1]));
        assert!(!dense_subr_budget(usize::MAX, []));
        assert!(!dense_subr_budget(1, [usize::MAX]));
    }

    #[test]
    fn adr0133_i1_i2_sparse_storage_preserves_order_and_bias_without_dense_slots() {
        // Every INDEX fits individually. The aggregate crosses the limit.
        const HALF: usize = DENSE_SUBR_LIMIT / 2;
        let dense = dense_subr_budget(8, [HALF, HALF]);
        assert!(!dense);
        let mut sparse = SubrClosure::new(if dense { 8 } else { 0 });
        let mut small = SubrClosure::new(8);
        assert_eq!(sparse.marked.capacity(), 0);
        for number in [17, 7, 0, 3, 7, u32::MAX] {
            assert_eq!(sparse.insert(number), small.insert(number));
        }
        let sparse = closure_into_remap(sparse);
        let small = closure_into_remap(small);
        assert_eq!(sparse.map.capacity(), 0);
        assert_eq!(sparse.back, [0, 3, 7, 17, u32::MAX]);
        assert_eq!(sparse.back, small.back);
        for number in [0, 1, 3, 6, 7, 8, 17, 18, u32::MAX] {
            assert_eq!(sparse.biased(number), small.biased(number));
        }

        let explicit = Remap::new([0, 3, 7, 17, u32::MAX].into_iter(), 0);
        assert_eq!(explicit.map.capacity(), 0);
        assert_eq!(explicit.back, small.back);
        assert_eq!(explicit.biased(17), small.biased(17));
    }

    fn parsed_with(toks: &[(u32, usize, usize, bool, u32)]) -> Parsed {
        let has_calls = toks
            .iter()
            .any(|&(op, _, _, _, _)| op == cs::CALLSUBR || op == cs::CALLGSUBR);
        let mut p = Parsed::default();
        p.values = toks
            .iter()
            .map(|&(op, start, end, hinting, subr_num)| cs::Tok {
                op,
                start,
                end,
                hinting,
                subr_num,
            })
            .collect();
        p.parsed = true;
        p.has_calls = has_calls;
        p
    }

    fn collect_subr_refs_reference(
        p: &Parsed,
        gsubrs: &[Parsed],
        lsubrs: &[Parsed],
        drop_hints: bool,
        global: &mut BTreeSet<u32>,
        local: &mut BTreeSet<u32>,
    ) {
        if !p.has_calls {
            return;
        }
        for t in &p.values {
            if drop_hints && t.hinting {
                continue;
            }
            let (subrs, global_call) = match t.op {
                cs::CALLSUBR => (lsubrs, false),
                cs::CALLGSUBR => (gsubrs, true),
                _ => continue,
            };
            let added = if global_call {
                global.insert(t.subr_num)
            } else {
                local.insert(t.subr_num)
            };
            if added && let Some(s) = subrs.get(t.subr_num as usize) {
                collect_subr_refs_reference(s, gsubrs, lsubrs, drop_hints, global, local);
            }
        }
    }

    #[test]
    fn adr0249_i3_collect_subr_refs_matches_recursive_on_cycles_and_diamond() {
        // Diamond + mutual cycle + self-cycle + depth 10 + out-of-range call + hint-marked call.
        let mut gsubrs = vec![Parsed::default(); 14];
        // g0 -> l1 (hint=false) and g1 (hint=true)
        gsubrs[0] = parsed_with(&[
            (cs::CALLSUBR, 0, 2, false, 1),
            (cs::CALLGSUBR, 2, 4, true, 1),
        ]);
        // g1 -> g2
        gsubrs[1] = parsed_with(&[(cs::CALLGSUBR, 0, 2, false, 2)]);
        // g2 -> g0 (cycle) and g999 (out of range)
        gsubrs[2] = parsed_with(&[
            (cs::CALLGSUBR, 0, 2, false, 0),
            (cs::CALLGSUBR, 2, 5, false, 999),
        ]);
        // Deep chain g3 -> g4 -> ... -> g13 (10+ hops)
        for i in 3..13 {
            gsubrs[i] = parsed_with(&[(cs::CALLGSUBR, 0, 2, false, (i + 1) as u32)]);
        }
        gsubrs[13] = parsed_with(&[(cs::CALLGSUBR, 0, 2, false, 13)]); // self-cycle

        let mut lsubrs = vec![Parsed::default(); 4];
        // l0 -> g0 and l2
        lsubrs[0] = parsed_with(&[
            (cs::CALLGSUBR, 0, 2, false, 0),
            (cs::CALLSUBR, 2, 4, false, 2),
        ]);
        // l1 -> l2 (diamond shared with l0) and l3 (hint=true)
        lsubrs[1] = parsed_with(&[
            (cs::CALLSUBR, 0, 2, false, 2),
            (cs::CALLSUBR, 2, 4, true, 3),
        ]);
        // l2 -> l0 (mutual cycle) and g3 (deep chain)
        lsubrs[2] = parsed_with(&[
            (cs::CALLSUBR, 0, 2, false, 0),
            (cs::CALLGSUBR, 2, 4, false, 3),
        ]);
        lsubrs[3] = parsed_with(&[(cs::CALLSUBR, 0, 2, false, 888)]);

        let root = parsed_with(&[
            (cs::CALLSUBR, 0, 2, false, 0),
            (cs::CALLGSUBR, 2, 4, false, 0),
        ]);

        for drop_hints in [false, true] {
            for dense_slots in [14usize, 0usize] {
                let mut ref_g = BTreeSet::new();
                let mut ref_l = BTreeSet::new();
                collect_subr_refs_reference(
                    &root, &gsubrs, &lsubrs, drop_hints, &mut ref_g, &mut ref_l,
                );

                let g_bank = RelocCffBank::from_parsed(&gsubrs, |_| &[0, 0, 0, 0, 0]);
                let l_bank = RelocCffBank::from_parsed(&lsubrs, |_| &[0, 0, 0, 0, 0]);
                let r_bank =
                    RelocCffBank::from_parsed(core::slice::from_ref(&root), |_| &[0, 0, 0, 0, 0]);

                let mut got_g = SubrClosure::new(dense_slots);
                let mut got_l = SubrClosure::new(if dense_slots == 0 { 0 } else { lsubrs.len() });
                let mut work = Vec::new();
                collect_subr_refs_reloc(
                    &r_bank, 0, &g_bank, &l_bank, drop_hints, &mut got_g, &mut got_l, &mut work,
                );

                let g_remap = closure_into_remap(got_g);
                let l_remap = closure_into_remap(got_l);
                assert_eq!(
                    g_remap.back,
                    ref_g.iter().copied().collect::<Vec<_>>(),
                    "drop_hints={drop_hints}, dense_slots={dense_slots}"
                );
                assert_eq!(
                    l_remap.back,
                    ref_l.iter().copied().collect::<Vec<_>>(),
                    "drop_hints={drop_hints}, dense_slots={dense_slots}"
                );
            }
        }
    }

    fn plan_fdselect_reference(
        plan: &Plan,
        src: &HbFdSelect<'_>,
        src_num: u32,
        fd_count: u32,
    ) -> Option<FdPlan> {
        let n = plan.num_output_glyphs;
        let mut set = BTreeSet::new();
        let mut ranges = Vec::new();
        let mut prev = UNDEF_CODE;
        let list = &plan.glyphs.new_to_old;
        let mut it = 0usize;
        let cur = |i: usize| list.get(i).copied().unwrap_or((0, 0));
        let mut gid = 0u32;
        while gid < n {
            let mut item = cur(it);
            let old = if gid == item.0 {
                it = it.saturating_add(1);
                let o = item.1;
                item = cur(it);
                o
            } else {
                gid
            };
            let (fd, end) = if old < src_num {
                let (fd, end) = src.fd_range(old);
                (fd, end.min(src_num))
            } else {
                (0, INVALID)
            };
            if fd != prev {
                set.insert(fd);
                prev = fd;
                ranges.push((fd, gid));
                if gid == old {
                    gid = item.0.wrapping_sub(1).min(end.wrapping_sub(1));
                }
            }
            gid = gid.wrapping_add(1);
        }
        let count = u32::try_from(set.len()).ok()?;
        let fdmap = if count == fd_count {
            FdMap::identity(fd_count)
        } else {
            FdMap(set.iter().copied().zip(0u32..).collect())
        };
        for r in &mut ranges {
            r.0 = fdmap.get(r.0);
        }
        let format = if count > 0xFF {
            if src.format() != 4 {
                return None;
            }
            4
        } else {
            3
        };
        Some(FdPlan {
            count,
            ranges,
            fdmap,
            format,
        })
    }

    fn test_plan_for_fdselect(num_output_glyphs: u32, new_to_old: Vec<(u32, u32)>) -> Plan {
        let mut glyphs = crate::plan::GlyphMap::default();
        glyphs.new_to_old = new_to_old;
        Plan {
            flags: Flags::DEFAULT,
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
            var: crate::instance::VarPlan::default(),
            inert_gvar: false,
            source_glyphs: 0,
            layout: crate::plan::PlanLayout::default(),
            glyphset_cmaped: crate::RangeSet::new(),
            glyphset_mathed: crate::RangeSet::new(),
            glyphset_varced: crate::RangeSet::new(),
            color: crate::tables::colr::ColorPlan::default(),
            prepared: None,
        }
    }

    #[test]
    fn adr0249_i4_plan_fdselect_matches_per_glyph_reference() {
        // Format 3 with 4 ranges covering 20 glyphs: [0..3)->0, [3..10)->1, [10..12)->2, [12..20)->1
        let f3_bytes: Vec<u8> = vec![
            3, 0, 4, // format 3, 4 ranges
            0, 0, 0, // gid 0 -> fd 0
            0, 3, 1, // gid 3 -> fd 1
            0, 10, 2, // gid 10 -> fd 2
            0, 12, 1, // gid 12 -> fd 1 (last range)
            0, 20, // sentinel
        ];
        let counts = FdSelectCounts {
            fd_count: 3,
            glyphs: 20,
            face_glyphs: 20,
        };
        let mut sc = Sanitizer::unlimited(f3_bytes.len());
        let src3 = HbFdSelect::sanitize(&f3_bytes, 0, Version::Cff, counts, &mut sc).unwrap();

        // Format 0 covering 20 glyphs with alternating FDs.
        let mut f0_bytes = vec![0u8];
        for g in 0u8..20 {
            f0_bytes.push(g % 3);
        }
        let mut sc0 = Sanitizer::unlimited(f0_bytes.len());
        let src0 = HbFdSelect::sanitize(&f0_bytes, 0, Version::Cff, counts, &mut sc0).unwrap();

        // Format 4 covering 20 glyphs.
        let f4_bytes: Vec<u8> = vec![
            4, 0, 0, 0, 3, // format 4, 3 ranges
            0, 0, 0, 0, 0, 0, // gid 0 -> fd 0
            0, 0, 0, 5, 0, 2, // gid 5 -> fd 2
            0, 0, 0, 14, 0, 1, // gid 14 -> fd 1
            0, 0, 0, 20, // sentinel
        ];
        let mut sc4 = Sanitizer::unlimited(f4_bytes.len());
        let src4 = HbFdSelect::sanitize(&f4_bytes, 0, Version::Cff2, counts, &mut sc4).unwrap();

        let plans = vec![
            // Monotonic dense remapping spanning all ranges including trailing range.
            test_plan_for_fdselect(
                10,
                vec![
                    (0, 0),
                    (1, 1),
                    (2, 3),
                    (3, 4),
                    (4, 9),
                    (5, 11),
                    (6, 12),
                    (7, 15),
                    (8, 18),
                    (9, 19),
                ],
            ),
            // RETAIN_GIDS with wide gaps across ranges and out-of-range sentinel tail.
            test_plan_for_fdselect(22, vec![(0, 0), (11, 11), (19, 19)]),
            // Non-monotonic / backwards jumps across and within ranges.
            test_plan_for_fdselect(
                8,
                vec![
                    (0, 0),
                    (1, 15),
                    (2, 13),
                    (3, 19),
                    (4, 6),
                    (5, 4),
                    (6, 11),
                    (7, 25),
                ],
            ),
        ];

        for src in [src3, src0, src4, HbFdSelect::null()] {
            for p in &plans {
                let got = plan_fdselect(p, &src, 20, 3).unwrap();
                let want = plan_fdselect_reference(p, &src, 20, 3).unwrap();
                assert_eq!(got.count, want.count);
                assert_eq!(got.format, want.format);
                assert_eq!(got.ranges, want.ranges);
                assert_eq!(got.fdmap.0, want.fdmap.0);
            }
        }
    }

    fn minimal_cff1_with_subrs(
        charstrings: &[Vec<u8>],
        gsubrs: &[Vec<u8>],
        lsubrs: &[Vec<u8>],
    ) -> Vec<u8> {
        let index4 = |items: &[Vec<u8>]| -> Vec<u8> {
            let mut out = Vec::new();
            out.extend((items.len() as u16).to_be_bytes());
            if items.is_empty() {
                return out;
            }
            out.push(4);
            let mut off = 1u32;
            for it in items {
                out.extend(off.to_be_bytes());
                off = off.saturating_add(it.len() as u32);
            }
            out.extend(off.to_be_bytes());
            for it in items {
                out.extend(it);
            }
            out
        };
        let int5 = |v: i32| -> [u8; 5] {
            let b = v.to_be_bytes();
            [29, b[0], b[1], b[2], b[3]]
        };
        // Top DICT: charset(0) 15, CharStrings(off) 17, Private(len, off) 18 -> 23 bytes
        let top_len = 23usize;
        let header = [1u8, 0, 4, 4];
        let names = index4(&[b"Test".to_vec()]);
        let top_idx_len = index4(&[vec![0u8; top_len]]).len();
        let strings = index4(&[]);
        let g_idx = index4(gsubrs);
        let cs_at = header.len() + names.len() + top_idx_len + strings.len() + g_idx.len();
        let cs_idx = index4(charstrings);
        let priv_at = cs_at + cs_idx.len();
        let mut private = Vec::new();
        if !lsubrs.is_empty() {
            private.extend(int5(6)); // subrs offset relative to private
            private.push(19);
        }
        let l_idx = if lsubrs.is_empty() {
            Vec::new()
        } else {
            index4(lsubrs)
        };
        let mut top = Vec::new();
        top.extend(int5(0));
        top.push(15);
        top.extend(int5(cs_at as i32));
        top.push(17);
        top.extend(int5(private.len() as i32));
        top.extend(int5(priv_at as i32));
        top.push(18);
        assert_eq!(top.len(), top_len);

        let mut cff = Vec::new();
        cff.extend(header);
        cff.extend(names);
        cff.extend(index4(&[top]));
        cff.extend(strings);
        cff.extend(g_idx);
        cff.extend(cs_idx);
        cff.extend(private);
        cff.extend(l_idx);

        // Minimal OTTO SFNT with CFF , head, hhea, maxp, hmtx.
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
            (b"CFF ", cff),
            (b"head", {
                let mut h = vec![0u8; 54];
                h[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
                h[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
                h[18..20].copy_from_slice(&1000u16.to_be_bytes());
                h
            }),
            (b"hhea", {
                let mut h = vec![0u8; 36];
                h[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
                h[34..36].copy_from_slice(&1u16.to_be_bytes());
                h
            }),
            (b"hmtx", vec![0u8; charstrings.len() * 4]),
            (b"maxp", {
                let mut m = vec![0u8; 6];
                m[0..4].copy_from_slice(&0x0000_5000u32.to_be_bytes());
                m[4..6].copy_from_slice(&(charstrings.len() as u16).to_be_bytes());
                m
            }),
        ];
        tables.sort_by_key(|(t, _)| *t);
        let table_refs: Vec<(Tag, &[u8])> = tables
            .iter()
            .map(|(t, b)| (Tag::new(t), b.as_slice()))
            .collect();
        sofel_write::build_sfnt(&table_refs).unwrap()
    }

    #[test]
    fn adr0249_i5_program_index_reserves_exact_bytes() {
        // Build a glyph calling local subr 0 and global subr 0 totaling > 256 bytes
        // and > 65,535 bytes so ProgramIndex::data would grow via multiple reallocs
        // without exact capacity reservation.
        let mut long_body = vec![139u8, 139, 21]; // 0 0 rmoveto
        // 400 x (1 0 rlineto) = 1200 bytes in one charstring
        for _ in 0..400 {
            long_body.extend([140u8, 139, 5]);
        }
        let mut g1 = vec![32u8, 10, 32, 29]; // call lsubr 0, call gsubr 0
        g1.extend(&long_body);
        g1.push(14); // endchar

        // Global subr: ~70,000 bytes (crosses 65,535 offSize=3 boundary!)
        let mut big_gsubr = Vec::new();
        for _ in 0..23_350 {
            big_gsubr.extend([140u8, 139, 5]);
        }
        big_gsubr.push(11); // return

        // Local subr: ~300 bytes (crosses 255 offSize=2 boundary!)
        let mut med_lsubr = Vec::new();
        for _ in 0..100 {
            med_lsubr.extend([140u8, 139, 5]);
        }
        med_lsubr.push(11);

        let sfnt = minimal_cff1_with_subrs(&[vec![14], g1, vec![14]], &[big_gsubr], &[med_lsubr]);
        let font = Font::new(&sfnt, 0).unwrap();
        let mut input = crate::Input::new();
        input = input.map_set(crate::SetKind::Glyphs, |s| s.add(1));
        let plan = Plan::new(&font, &input).unwrap();
        let acc = Acc::new(&font).unwrap();
        let cff_plan = create(&plan, &acc, Tag::new(b"CFF ")).unwrap();

        assert_eq!(
            cff_plan.charstrings.data.capacity(),
            cff_plan.charstrings.data.len()
        );
        assert_eq!(
            cff_plan.globalsubrs.data.capacity(),
            cff_plan.globalsubrs.data.len()
        );
        assert_eq!(
            cff_plan.localsubrs[0].data.capacity(),
            cff_plan.localsubrs[0].data.len()
        );
    }
}
