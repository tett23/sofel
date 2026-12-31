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

use alloc::borrow::Cow;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::OnceCell;
use core::ops::Range;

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

use charset::{CharsetCache, CharsetCursor, CharsetRunsCursor};
use cs::{
    DirectProg, DirectScratch, DirectStep, DirectSubrs, Env, Flatten, Kind, Parsed, Programs, Seac,
    SparseSubrs, SubrClosure, SubrMut, SubrSubset,
};
use dict::{Dict, DictOp};

/// `CFF_UNDEF_CODE`.
const UNDEF_CODE: u32 = 0xFFFF_FFFF;

/// HarfBuzz's subset accelerator (`OT::cff1::accelerator_subset_t`):
/// [`HbCff1`] and what the subsetter reads besides.
struct Acc<'a> {
    font: &'a Font<'a>,
    hb: OnceCell<Option<HbCff1<'a>>>,
    data: &'a [u8],
    strings: HbIndex<'a>,
    gsubrs: HbIndex<'a>,
    char_strings: HbIndex<'a>,
    fd_select: HbFdSelect<'a>,
    fd_count: u32,
    parts: Cow<'a, AccParts>,
}

/// What [`Acc`] reads from the table, without borrowing it: byte strings
/// are positions, and INDEXes have no data.
#[derive(Clone, Debug)]
struct AccParts {
    table_len: usize,
    num_glyphs: u32,
    is_cid: bool,
    names: Range<usize>,
    top_bytes: Range<usize>,
    top: Dict,
    offsets: HbDict,
    strings: HbIndex<'static>,
    gsubrs: HbIndex<'static>,
    char_strings: HbIndex<'static>,
    fd_select: HbFdSelect<'static>,
    fd_count: u32,
    /// The Font DICTs of a CID-keyed font, with their bytes.
    font_dicts: Vec<(Dict, Range<usize>)>,
    /// Each Font DICT's Private DICT, its bytes and its local subroutines.
    privates: Vec<(Dict, Range<usize>, HbIndex<'static>)>,
}

/// Where `part`, a part of `data`, is in it.
fn range_in(data: &[u8], part: &[u8]) -> Range<usize> {
    let at = part.as_ptr().addr().wrapping_sub(data.as_ptr().addr());
    if part.is_empty() || at >= data.len() {
        return 0..0;
    }
    at..at.saturating_add(part.len())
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
    /// [`Acc::new`], with what was read before from the same font.
    fn with_cache(font: &'a Font<'a>, cache: Option<&'a CffCache>) -> Option<Acc<'a>> {
        if let Some(parts) = cache.map(|c| &c.acc)
            && let Some(data) = font.table(Tag::new(b"CFF "))
            && data.len() == parts.table_len
            && font.num_glyphs() == parts.num_glyphs
        {
            return Some(Acc::from_parts(font, data, Cow::Borrowed(parts)));
        }
        Acc::new(font)
    }

    fn from_parts(font: &'a Font<'a>, data: &'a [u8], parts: Cow<'a, AccParts>) -> Acc<'a> {
        Acc {
            font,
            hb: OnceCell::new(),
            data,
            strings: parts.strings.with_data(data),
            gsubrs: parts.gsubrs.with_data(data),
            char_strings: parts.char_strings.with_data(data),
            fd_select: parts.fd_select.with_data(data),
            fd_count: parts.fd_count,
            parts,
        }
    }

    /// `None` exactly when HarfBuzz's accelerator is not valid.
    fn new(font: &'a Font<'a>) -> Option<Acc<'a>> {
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
        let private = |bytes: &[u8], fd: u32| {
            let subrs = hb.local_subrs(fd).with_data(&[]);
            let dict = dict::parse(bytes, dict::Kind::Private)?;
            Some((dict, range_in(data, bytes), subrs))
        };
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
                privates.push(private(p, i)?);
                font_dicts.push((fd, range_in(data, bytes)));
            }
            (fd_select, fd_array.len())
        } else {
            let p = private_bytes(data, &mut sc, offsets.private_offset, offsets.private_size)?;
            privates.push(private(p, 0)?);
            (HbFdSelect::null(), 1)
        };
        let parts = AccParts {
            table_len: data.len(),
            num_glyphs,
            is_cid: hb.is_cid(),
            names: range_in(data, names),
            top_bytes: range_in(data, top_bytes),
            top,
            offsets,
            strings: strings.with_data(&[]),
            gsubrs: hb.global_subrs().with_data(&[]),
            char_strings: hb.char_strings().with_data(&[]),
            fd_select: fd_select.with_data(&[]),
            fd_count,
            font_dicts,
            privates,
        };
        let acc = Acc::from_parts(font, data, Cow::Owned(parts));
        // Not set yet, so this succeeds.
        let _ = acc.hb.set(Some(hb));
        Some(acc)
    }

    fn bytes(&self, at: &Range<usize>) -> &'a [u8] {
        self.data.get(at.clone()).unwrap_or(&[])
    }

    fn is_cid(&self) -> bool {
        self.parts.is_cid
    }

    fn num_glyphs(&self) -> u32 {
        self.parts.num_glyphs
    }

    fn char_string(&self, glyph: u32) -> &'a [u8] {
        self.char_strings.get(glyph).unwrap_or(&[])
    }

    fn local_subrs(&self, fd: u32) -> HbIndex<'a> {
        self.parts
            .privates
            .get(fd as usize)
            .map_or(HbIndex::null(), |p| p.2.with_data(self.data))
    }

    /// `glyph_to_sid`.
    fn sid(&self, glyph: u32) -> u32 {
        self.hb
            .get_or_init(|| HbCff1::new(self.font))
            .map_or(0, |hb| hb.sid(glyph))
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
        self.parts.offsets.charset <= 2
    }

    fn is_predef_encoding(&self) -> bool {
        self.parts.offsets.encoding <= 1
    }

    /// The encoding's format byte position (non-predefined encodings).
    fn encoding_at(&self) -> Option<usize> {
        if self.is_predef_encoding() || self.is_cid() {
            return None;
        }
        usize::try_from(self.parts.offsets.encoding).ok()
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
    /// The number of each string below 2^16, [`INVALID`] for none; a SID
    /// has 16 bits, but a DICT can hold a larger number.
    low: Vec<u32>,
    high: BTreeMap<u32, u32>,
    vector: Vec<u32>,
}

impl SidMap {
    fn add(&mut self, sid: u32) -> u32 {
        if sid < NUM_STANDARD_STRINGS || sid == UNDEF_SID {
            return sid;
        }
        let k = sid.wrapping_sub(NUM_STANDARD_STRINGS);
        let next = u32::try_from(self.vector.len()).unwrap_or(u32::MAX);
        let slot = if k > 0xFFFF {
            self.high.entry(k).or_insert(INVALID)
        } else {
            let at = k as usize;
            if at >= self.low.len() {
                self.low.resize((at | 0x3FF).saturating_add(1), INVALID);
            }
            let Some(slot) = self.low.get_mut(at) else {
                return INVALID;
            };
            slot
        };
        if *slot == INVALID {
            self.vector.push(k);
            *slot = next;
        }
        slot.wrapping_add(NUM_STANDARD_STRINGS)
    }

    /// Registers a run of up to `max_count` consecutive SIDs starting at `sid`,
    /// returning `(first_new_sid, count_processed)` where all `count_processed`
    /// SIDs map consecutively.
    fn add_run(&mut self, sid: u32, max_count: u32) -> (u32, u32) {
        if max_count <= 1 || sid == UNDEF_SID {
            return (self.add(sid), 1);
        }
        if sid < NUM_STANDARD_STRINGS {
            let count = max_count.min(NUM_STANDARD_STRINGS.saturating_sub(sid));
            return (sid, count);
        }
        let k = sid.wrapping_sub(NUM_STANDARD_STRINGS);
        if k > 0xFFFF {
            return (self.add(sid), 1);
        }
        let want = max_count.min(0x1_0000u32.saturating_sub(k)).max(1);
        let start = k as usize;
        let end = start.saturating_add(want as usize);
        if end > self.low.len() {
            let target = (end.saturating_sub(1) | 0x3FF).saturating_add(1);
            self.low.resize(target, INVALID);
        }
        let Some(slice) = self.low.get_mut(start..end) else {
            return (INVALID, 1);
        };
        let Some(&first) = slice.first() else {
            return (INVALID, 1);
        };
        if first != INVALID {
            return (first.wrapping_add(NUM_STANDARD_STRINGS), 1);
        }
        let run = slice
            .iter()
            .position(|&v| v != INVALID)
            .unwrap_or(slice.len());
        let next = u32::try_from(self.vector.len()).unwrap_or(u32::MAX);
        let run32 = u32::try_from(run).unwrap_or(1);
        self.vector.extend(k..k.saturating_add(run32));
        if let Some(dst) = slice.get_mut(..run) {
            for (slot, new_idx) in dst.iter_mut().zip(next..) {
                *slot = new_idx;
            }
        }
        (next.wrapping_add(NUM_STANDARD_STRINGS), run32)
    }

    fn get(&self, sid: u32) -> u32 {
        if sid < NUM_STANDARD_STRINGS || sid == UNDEF_SID {
            return sid;
        }
        let k = sid.wrapping_sub(NUM_STANDARD_STRINGS);
        self.low
            .get(k as usize)
            .or_else(|| self.high.get(&k))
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
/// When there are no dense slots, old numbers are searched for in `back`,
/// which ascends.
#[derive(Default)]
struct Remap {
    map: Vec<u32>,
    back: Vec<u32>,
    bias: i32,
}

impl Remap {
    #[cfg(test)]
    fn new(closure: impl Iterator<Item = u32>, count: usize) -> Remap {
        let back: Vec<u32> = closure.collect();
        Self::from_back(back, count)
    }

    fn from_back(back: Vec<u32>, count: usize) -> Remap {
        // A few subroutines of many (or < 32 kept) use binary search over `back`
        // instead of allocating and initializing `vec![INVALID; count]`.
        let table = count > 0 && back.len() >= 32 && back.len() >= (count >> 3);
        let mut map = vec![INVALID; if table { count } else { 0 }];
        if table {
            for (&old, new) in back.iter().zip(0u32..) {
                if let Some(slot) = map.get_mut(old as usize) {
                    *slot = new;
                }
            }
        }
        let bias = cs::bias(u32::try_from(back.len()).unwrap_or(u32::MAX));
        Remap { map, back, bias }
    }

    #[inline]
    fn biased(&self, old: u32) -> i32 {
        let new = self
            .map
            .get(old as usize)
            .copied()
            .or_else(|| {
                let at = self.back.binary_search(&old).ok()?;
                u32::try_from(at).ok()
            })
            .unwrap_or(INVALID);
        i32::from_ne_bytes(new.to_ne_bytes()).wrapping_sub(self.bias)
    }
}

fn closure_into_remap(closure: SubrClosure) -> Remap {
    let limit = closure.limit;
    let mut back = Vec::with_capacity(closure.len());
    back.extend(closure.iter());
    Remap::from_back(back, limit)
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
    sizes: Vec<u32>,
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
        self.sizes
            .push(size32(self.data.len().saturating_sub(start)));
        result
    }

    fn push(&mut self, bytes: &[u8]) {
        self.push_with(|data| data.extend_from_slice(bytes));
    }

    /// Adds `count` programs of only `endchar`.
    fn push_endchars(&mut self, count: u32) {
        let count = count as usize;
        self.sizes.resize(self.sizes.len().saturating_add(count), 1);
        let len = self.data.len().saturating_add(count);
        self.data.resize(len, cs::ENDCHAR_BYTE);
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
    let mut cached: Option<(u32, u32, u32)> = None;
    let mut gid = 0u32;
    while gid < n {
        let (old, gap_end) = match list.get(it).copied() {
            Some((k, o)) if k == gid => {
                it = it.saturating_add(1);
                (o, gid.saturating_add(1))
            }
            Some((k, _)) => (gid, k.min(n).max(gid.saturating_add(1))),
            None => (gid, n),
        };
        let (fd, step_end) = if old < src_num {
            let (fd, range_end) = if let Some((start, cache_end, c_fd)) = cached
                && start <= old
                && old < cache_end
            {
                (c_fd, cache_end)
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
                    old.saturating_add(1).min(src_num)
                };
                cached = Some((old, cache_end, fd));
                (fd, cache_end)
            };
            let step_end = if gap_end > gid.saturating_add(1) {
                gap_end.min(range_end)
            } else {
                gid.saturating_add(1)
            };
            (fd, step_end)
        } else {
            let step_end = if gap_end > gid.saturating_add(1) {
                gap_end
            } else {
                gid.saturating_add(1)
            };
            (0, step_end)
        };
        if fd != prev {
            set.insert(fd);
            prev = fd;
            ranges.push((fd, gid));
        }
        gid = step_end.max(gid.saturating_add(1));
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
        match u32::from(tok.op) {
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
            if u32::from(t.op) == cs::RETURN {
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

/// `collect_subr_refs_in_str`: adds the subroutines that program `idx` of
/// `bank` calls to the closures using an iterative work stack, without the
/// calls marked as hints when `drop_hints`.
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
        for call in bank.calls_slice(idx) {
            if drop_hints && call.hinting {
                continue;
            }
            if call.local {
                if local.insert(call.num) {
                    work.push((Kind::Local, call.num));
                }
            } else if global.insert(call.num) {
                work.push((Kind::Global, call.num));
            }
        }
    }

    work.clear();
    enqueue(bank, idx, drop_hints, global, local, work);
    while let Some((kind, num)) = work.pop() {
        let subrs = match kind {
            Kind::Global => gsubrs,
            Kind::Local => lsubrs,
            Kind::CharString => continue,
        };
        if let Some(idx) = subrs.program(num) {
            enqueue(subrs, idx, drop_hints, global, local, work);
        }
    }
}

enum SubrBankMut<'p> {
    Dense(&'p mut [Vec<Parsed>]),
    Sparse(&'p mut [Option<SparseSubrs>]),
}

impl SubrBankMut<'_> {
    fn get_fd(&mut self, fd: usize) -> Option<SubrMut<'_>> {
        match self {
            SubrBankMut::Dense(fds) => fds.get_mut(fd).map(|v| SubrMut::Dense(v.as_mut_slice())),
            SubrBankMut::Sparse(fds) => fds
                .get_mut(fd)
                .and_then(Option::as_mut)
                .map(SubrMut::Sparse),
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

/// A subroutine call of a [`RelocCffBank`] program: its operator is at
/// `ir_offset`, and the number goes before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RelocCall {
    pub ir_offset: u32,
    pub num: u32,
    pub local: bool,
    pub hinting: bool,
}

/// Pre-encoded relocatable CFF1 programs for zero-token-scan subsetting.
#[derive(Clone, Debug, Default)]
pub(crate) struct RelocCffBank {
    pub ir_bytes: Vec<u8>,
    pub program_ir_offsets: Vec<u32>,
    pub patches: Vec<RelocPatch>,
    /// `patches` is left empty: hints are not dropped.
    without_patches: bool,
    pub program_patch_offsets: Vec<u32>,
    /// The calls of `patches` alone, for programs that keep their hints.
    pub calls: Vec<RelocCall>,
    pub program_call_offsets: Vec<u32>,
    pub hint_dropped: Vec<bool>,
    pub has_calls: Vec<bool>,
    pub has_hints: Vec<bool>,
    pub prefixes: Vec<([u8; 5], u8)>,
}

impl RelocCffBank {
    fn from_parsed<'a>(programs: &[Parsed], src_at: impl Fn(usize) -> &'a [u8]) -> Self {
        let count = programs.len();
        let mut bank =
            Self::with_capacity(count, (0..count).map(|i| src_at(i).len()).sum::<usize>());
        for (i, p) in programs.iter().enumerate() {
            bank.push(p, src_at(i));
        }
        bank
    }

    fn with_capacity(count: usize, total_ir: usize) -> Self {
        let offsets = || {
            let mut v = Vec::with_capacity(count.saturating_add(1));
            v.push(0u32);
            v
        };
        Self {
            ir_bytes: Vec::with_capacity(total_ir),
            program_ir_offsets: offsets(),
            patches: Vec::new(),
            without_patches: false,
            program_patch_offsets: offsets(),
            calls: Vec::new(),
            program_call_offsets: offsets(),
            hint_dropped: Vec::with_capacity(count),
            has_calls: Vec::with_capacity(count),
            has_hints: Vec::with_capacity(count),
            prefixes: Vec::with_capacity(count),
        }
    }

    /// The index of the program of subroutine `num`.
    fn program(&self, num: u32) -> Option<usize> {
        let idx = num as usize;
        (idx < self.len()).then_some(idx)
    }

    /// Adds the program `p` of the bytes `src`.
    fn push(&mut self, p: &Parsed, src: &[u8]) {
        if self.program_ir_offsets.is_empty() {
            self.program_ir_offsets.push(0);
            self.program_patch_offsets.push(0);
            self.program_call_offsets.push(0);
        }
        let to32 = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        self.hint_dropped.push(p.hint_dropped);
        self.has_calls.push(p.has_calls);

        let (arr, plen) = match p.prefix {
            Some(w) => {
                let (arr, len) = cs::num_cs_bytes(w);
                (arr, u8::try_from(len).unwrap_or(0))
            }
            None => ([0u8; 5], 0),
        };
        self.prefixes.push((arr, plen));

        let ir_start = self.ir_bytes.len();
        // Tokens without a gap, as every program read to its end has, are
        // copied at once.
        let whole = p
            .values
            .iter()
            .try_fold(0usize, |at, t| {
                let s = t.start as usize;
                let e = t.end as usize;
                (s == at && at <= e).then_some(e)
            })
            .and_then(|end| src.get(..end));
        if let Some(whole) = whole {
            self.ir_bytes.extend_from_slice(whole);
        }
        let mut has_hints = false;
        let mut tokens = p.values.iter().peekable();
        while let Some(t) = tokens.next() {
            let ir_offset = match whole {
                Some(_) => t.start,
                None => to32(self.ir_bytes.len().saturating_sub(ir_start)),
            };
            let is_call = |t: &cs::Tok| {
                let op = u32::from(t.op);
                op == cs::CALLSUBR || op == cs::CALLGSUBR
            };
            let mut end = t.end;
            if !is_call(t) {
                // Tokens that follow each other are copied together.
                while let Some(n) =
                    tokens.next_if(|n| !is_call(n) && n.hinting == t.hinting && n.start == end)
                {
                    end = n.end;
                }
            }
            let bytes = src.get(t.start as usize..end as usize).unwrap_or(&[]);
            if whole.is_none() {
                self.ir_bytes.extend_from_slice(bytes);
            }
            has_hints |= t.hinting;
            if is_call(t) {
                let local = u32::from(t.op) == cs::CALLSUBR;
                self.calls.push(RelocCall {
                    ir_offset,
                    num: t.subr_num,
                    local,
                    hinting: t.hinting,
                });
                if self.without_patches {
                    continue;
                }
                self.patches.push(RelocPatch {
                    ir_offset,
                    op_len: u16::try_from(bytes.len()).unwrap_or(u16::MAX),
                    hinting: t.hinting,
                    kind: if local {
                        RelocKind::LocalSubr(t.subr_num)
                    } else {
                        RelocKind::GlobalSubr(t.subr_num)
                    },
                });
            } else if t.hinting && !self.without_patches {
                let mut at = ir_offset;
                for chunk in bytes.chunks(usize::from(u16::MAX)) {
                    let len = u16::try_from(chunk.len()).unwrap_or(u16::MAX);
                    self.patches.push(RelocPatch {
                        ir_offset: at,
                        op_len: len,
                        hinting: true,
                        kind: RelocKind::HintSpan(len),
                    });
                    at = at.saturating_add(u32::from(len));
                }
            }
        }
        self.has_hints.push(has_hints);
        self.program_ir_offsets.push(to32(self.ir_bytes.len()));
        self.program_patch_offsets.push(to32(self.patches.len()));
        self.program_call_offsets.push(to32(self.calls.len()));
    }

    pub fn len(&self) -> usize {
        self.hint_dropped.len()
    }

    /// Element `idx` of a list of `offsets` as a range.
    #[inline]
    fn span(offsets: &[u32], idx: usize) -> core::ops::Range<usize> {
        match offsets.get(idx..idx.saturating_add(2)) {
            Some(&[s, e]) => s as usize..e as usize,
            _ => 0..0,
        }
    }

    fn ir_slice(&self, idx: usize) -> &[u8] {
        self.ir_bytes
            .get(Self::span(&self.program_ir_offsets, idx))
            .unwrap_or(&[])
    }

    fn patches_slice(&self, idx: usize) -> &[RelocPatch] {
        self.patches
            .get(Self::span(&self.program_patch_offsets, idx))
            .unwrap_or(&[])
    }

    fn calls_slice(&self, idx: usize) -> &[RelocCall] {
        self.calls
            .get(Self::span(&self.program_call_offsets, idx))
            .unwrap_or(&[])
    }

    /// The bytes of program `idx` in `ir_bytes` when it is written as it
    /// is: with its hints, and without calls.
    #[inline]
    fn plain(&self, idx: usize, hinting: bool) -> Option<core::ops::Range<usize>> {
        (hinting && self.has_calls.get(idx) == Some(&false))
            .then(|| Self::span(&self.program_ir_offsets, idx))
    }

    /// No program is encoded in more bytes than this: a call takes at most
    /// three for its number, and the width at most five.
    fn max_encoded_len(&self, idx: usize) -> usize {
        Self::span(&self.program_ir_offsets, idx)
            .len()
            .saturating_add(
                Self::span(&self.program_call_offsets, idx)
                    .len()
                    .saturating_mul(3),
            )
            .saturating_add(5)
    }

    fn encode(
        &self,
        out: &mut Vec<u8>,
        idx: usize,
        global_remap: &Remap,
        local_remap: Option<&Remap>,
        hinting: bool,
    ) {
        debug_assert!(hinting || !self.without_patches);
        if hinting {
            let ir = Self::span(&self.program_ir_offsets, idx);
            let calls = self.calls_slice(idx);
            if calls.is_empty() {
                out.extend_from_slice(self.ir_bytes.get(ir).unwrap_or(&[]));
                return;
            }
            let mut from = ir.start;
            for call in calls {
                let at = ir.start.saturating_add(call.ir_offset as usize);
                out.extend_from_slice(self.ir_bytes.get(from..at).unwrap_or(&[]));
                let n = if call.local {
                    local_remap.map_or(0, |r| r.biased(call.num))
                } else {
                    global_remap.biased(call.num)
                };
                cs::encode_int(out, n);
                // The operator is copied with what follows it.
                from = at;
            }
            out.extend_from_slice(self.ir_bytes.get(from..ir.end).unwrap_or(&[]));
            return;
        }
        let hint_dropped = self.hint_dropped.get(idx).copied().unwrap_or(false);
        let has_calls = self.has_calls.get(idx).copied().unwrap_or(false);
        let has_hints = self.has_hints.get(idx).copied().unwrap_or(false);
        if hint_dropped
            && let Some(&(ref arr, plen)) = self.prefixes.get(idx)
            && plen > 0
        {
            out.extend_from_slice(arr.get(..usize::from(plen)).unwrap_or(&[]));
        }
        let ir = self.ir_slice(idx);
        if !has_calls && !has_hints {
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
                    pos = end;
                }
                RelocKind::LocalSubr(num) => {
                    let end = at.saturating_add(usize::from(patch.op_len));
                    if !patch.hinting {
                        let n = local_remap.map_or(0, |r| r.biased(num));
                        cs::encode_int(out, n);
                        out.extend_from_slice(ir.get(at..end).unwrap_or(&[]));
                    }
                    pos = end;
                }
                RelocKind::GlobalSubr(num) => {
                    let end = at.saturating_add(usize::from(patch.op_len));
                    if !patch.hinting {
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
    acc: AccParts,
    /// The Font DICT of each glyph (`Acc::fd`).
    fds: Vec<u32>,
    charset: Option<CharsetCache>,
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

/// Cached last FDSelect range `(start, end, fd)` for linear glyph walks.
#[derive(Default)]
struct FdRangeCache {
    cached: Option<(u32, u32, u32)>,
}

impl FdRangeCache {
    #[inline]
    fn fd(&mut self, acc: &Acc<'_>, old: u32) -> u32 {
        self.fd_in(&acc.fd_select, acc.num_glyphs(), old)
    }

    fn fd_in(&mut self, fd_select: &HbFdSelect<'_>, num_glyphs: u32, old: u32) -> u32 {
        if old >= num_glyphs {
            return 0;
        }
        if let Some((start, end, fd)) = self.cached
            && start <= old
            && old < end
        {
            return fd;
        }
        let (fd, raw_end) = fd_select.fd_range(old);
        let clamped_end = raw_end.min(num_glyphs);
        let cache_end = if clamped_end > old {
            clamped_end
        } else if matches!(fd_select.format(), 3 | 4 | 0xFF) {
            num_glyphs
        } else {
            old
        };
        self.cached = Some((old, cache_end, fd));
        fd
    }
}

fn encode_direct_steps(
    prog: DirectProg,
    steps: &[DirectStep],
    src: &[u8],
    out: &mut Vec<u8>,
    global_remap: &Remap,
    local_remap: Option<&Remap>,
) {
    if prog.steps_end == u32::MAX {
        out.extend_from_slice(src.get(..prog.steps_start as usize).unwrap_or(&[]));
        return;
    }
    if prog.prefix.1 > 0 {
        out.extend_from_slice(
            prog.prefix
                .0
                .get(..usize::from(prog.prefix.1))
                .unwrap_or(&[]),
        );
    }
    for &step in steps {
        match step {
            DirectStep::Copy(s, e) => {
                out.extend_from_slice(src.get(s as usize..e as usize).unwrap_or(&[]));
            }
            DirectStep::LocalCall {
                num,
                op_start,
                op_end,
            } => {
                let n = local_remap.map_or(0, |r| r.biased(num));
                cs::encode_int(out, n);
                if op_end == op_start.saturating_add(1) {
                    if let Some(&op) = src.get(op_start as usize) {
                        out.push(op);
                    }
                } else {
                    out.extend_from_slice(
                        src.get(op_start as usize..op_end as usize).unwrap_or(&[]),
                    );
                }
            }
            DirectStep::GlobalCall {
                num,
                op_start,
                op_end,
            } => {
                cs::encode_int(out, global_remap.biased(num));
                if op_end == op_start.saturating_add(1) {
                    if let Some(&op) = src.get(op_start as usize) {
                        out.push(op);
                    }
                } else {
                    out.extend_from_slice(
                        src.get(op_start as usize..op_end as usize).unwrap_or(&[]),
                    );
                }
            }
        }
    }
}

/// Direct charstring representation for unprepared subsetting, avoiding `ir_bytes` copies.
#[derive(Default)]
struct DirectCharStrings {
    programs: Vec<DirectProg>,
    steps: Vec<DirectStep>,
}

impl DirectCharStrings {
    fn with_capacity(count: usize) -> Self {
        Self {
            programs: Vec::with_capacity(count),
            steps: Vec::with_capacity(count.saturating_mul(4)),
        }
    }

    fn steps_slice(&self, prog: DirectProg) -> &[DirectStep] {
        if prog.steps_end == u32::MAX {
            return &[];
        }
        self.steps
            .get(prog.steps_start as usize..prog.steps_end as usize)
            .unwrap_or(&[])
    }

    fn push(&mut self, p: &Parsed, hinting: bool) {
        if let Some(end) = parsed_plain_end(p, hinting) {
            let end32 = u32::try_from(end).unwrap_or(u32::MAX);
            self.programs.push(DirectProg {
                prefix: ([0; 5], 0),
                steps_start: end32,
                steps_end: u32::MAX,
                max_len: end32,
            });
            return;
        }
        let prefix = if !hinting && p.hint_dropped {
            match p.prefix {
                Some(w) => {
                    let (arr, len) = cs::num_cs_bytes(w);
                    (arr, u8::try_from(len).unwrap_or(0))
                }
                None => ([0; 5], 0),
            }
        } else {
            ([0; 5], 0)
        };
        let steps_start = u32::try_from(self.steps.len()).unwrap_or(u32::MAX);
        let mut max_len = u32::from(prefix.1);
        let mut span_start = 0u32;
        let mut span_end = 0u32;
        let flush_span =
            |steps: &mut Vec<DirectStep>, s: &mut u32, e: &mut u32, max_len: &mut u32| {
                if *e > *s {
                    steps.push(DirectStep::Copy(*s, *e));
                    *max_len = max_len.saturating_add(e.saturating_sub(*s));
                }
                *s = 0;
                *e = 0;
            };
        for &t in &p.values {
            if !hinting && t.hinting {
                continue;
            }
            let op = u32::from(t.op);
            if op == cs::CALLSUBR || op == cs::CALLGSUBR {
                flush_span(
                    &mut self.steps,
                    &mut span_start,
                    &mut span_end,
                    &mut max_len,
                );
                let step = if op == cs::CALLSUBR {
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
                };
                self.steps.push(step);
                max_len = max_len
                    .saturating_add(t.end.saturating_sub(t.start))
                    .saturating_add(3);
            } else if span_end > span_start && t.start == span_end {
                span_end = t.end;
            } else {
                flush_span(
                    &mut self.steps,
                    &mut span_start,
                    &mut span_end,
                    &mut max_len,
                );
                span_start = t.start;
                span_end = t.end;
            }
        }
        flush_span(
            &mut self.steps,
            &mut span_start,
            &mut span_end,
            &mut max_len,
        );
        let steps_end = u32::try_from(self.steps.len()).unwrap_or(u32::MAX);
        self.programs.push(DirectProg {
            prefix,
            steps_start,
            steps_end,
            max_len,
        });
    }

    fn encode_prog(
        &self,
        idx: usize,
        src: &[u8],
        out: &mut Vec<u8>,
        global_remap: &Remap,
        local_remap: Option<&Remap>,
    ) {
        let Some(&prog) = self.programs.get(idx) else {
            return;
        };
        encode_direct_steps(
            prog,
            self.steps_slice(prog),
            src,
            out,
            global_remap,
            local_remap,
        );
    }
}

fn parsed_plain_end(p: &Parsed, hinting: bool) -> Option<usize> {
    if p.has_calls {
        return None;
    }
    if !hinting && (p.hint_dropped || p.values.iter().any(|t| t.hinting)) {
        return None;
    }
    let end = p.values.iter().try_fold(0usize, |at, t| {
        let s = t.start as usize;
        let e = t.end as usize;
        (s == at && at <= e).then_some(e)
    })?;
    Some(end)
}

fn parsed_encoded_len(
    p: &Parsed,
    global_remap: &Remap,
    local_remap: Option<&Remap>,
    hinting: bool,
) -> usize {
    if let Some(end) = parsed_plain_end(p, hinting) {
        return end;
    }
    let mut total = 0usize;
    if !hinting
        && p.hint_dropped
        && let Some(w) = p.prefix
    {
        total = total.saturating_add(cs::num_cs_bytes(w).1);
    }
    for &t in &p.values {
        if !hinting && t.hinting {
            continue;
        }
        let op = u32::from(t.op);
        if op == cs::CALLSUBR || op == cs::CALLGSUBR {
            let n = if op == cs::CALLSUBR {
                local_remap.map_or(0, |r| r.biased(t.subr_num))
            } else {
                global_remap.biased(t.subr_num)
            };
            total = total
                .saturating_add(cs::int_len(n))
                .saturating_add(t.end.saturating_sub(t.start) as usize);
        } else {
            total = total.saturating_add(t.end.saturating_sub(t.start) as usize);
        }
    }
    total
}

fn encode_parsed_prog(
    p: &Parsed,
    src: &[u8],
    out: &mut Vec<u8>,
    global_remap: &Remap,
    local_remap: Option<&Remap>,
    hinting: bool,
) {
    if let Some(end) = parsed_plain_end(p, hinting) {
        out.extend_from_slice(src.get(..end).unwrap_or(&[]));
        return;
    }
    if !hinting
        && p.hint_dropped
        && let Some(w) = p.prefix
    {
        cs::encode_num_cs(out, w);
    }
    let mut span_start = 0usize;
    let mut span_end = 0usize;
    let flush_span = |out: &mut Vec<u8>, s: &mut usize, e: &mut usize| {
        if *e > *s {
            out.extend_from_slice(src.get(*s..*e).unwrap_or(&[]));
        }
        *s = 0;
        *e = 0;
    };
    for &t in &p.values {
        if !hinting && t.hinting {
            continue;
        }
        let op = u32::from(t.op);
        let s = t.start as usize;
        let e = t.end as usize;
        if op == cs::CALLSUBR || op == cs::CALLGSUBR {
            flush_span(out, &mut span_start, &mut span_end);
            let n = if op == cs::CALLSUBR {
                local_remap.map_or(0, |r| r.biased(t.subr_num))
            } else {
                global_remap.biased(t.subr_num)
            };
            cs::encode_int(out, n);
            out.extend_from_slice(src.get(s..e).unwrap_or(&[]));
        } else if span_end > span_start && s == span_end {
            span_end = e;
        } else {
            flush_span(out, &mut span_start, &mut span_end);
            span_start = s;
            span_end = e;
        }
    }
    flush_span(out, &mut span_start, &mut span_end);
}

fn encode_direct_subrs(
    direct: &DirectSubrs,
    source: HbIndex<'_>,
    remap: &Remap,
    global_remap: &Remap,
    local_remap: Option<&Remap>,
) -> ProgramIndex {
    let total_bytes: usize = remap
        .back
        .iter()
        .filter_map(|&old| direct.get(old))
        .map(|prog| prog.max_len as usize)
        .sum();
    let mut result = ProgramIndex::with_capacity(remap.back.len(), total_bytes);
    for &old in &remap.back {
        result.push_with(|out| {
            if let Some(prog) = direct.get(old) {
                let src = source.get(old).unwrap_or(&[]);
                encode_direct_steps(
                    prog,
                    direct.steps_slice(prog),
                    src,
                    out,
                    global_remap,
                    local_remap,
                );
            }
        });
    }
    result
}

fn encode_sparse_bank(
    sparse: &SparseSubrs,
    source: HbIndex<'_>,
    remap: &Remap,
    global_remap: &Remap,
    local_remap: Option<&Remap>,
    hinting: bool,
) -> ProgramIndex {
    let total_bytes: usize = remap
        .back
        .iter()
        .filter_map(|&old| sparse.get(old))
        .map(|p| parsed_encoded_len(p, global_remap, local_remap, hinting))
        .sum();
    let mut result = ProgramIndex::with_capacity(remap.back.len(), total_bytes);
    for &old in &remap.back {
        result.push_with(|out| {
            if let Some(p) = sparse.get(old) {
                let src = source.get(old).unwrap_or(&[]);
                encode_parsed_prog(p, src, out, global_remap, local_remap, hinting);
            }
        });
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn collect_subr_refs_direct(
    prog: DirectProg,
    charstrings: &DirectCharStrings,
    gsubrs: &SparseSubrs,
    lsubrs: &SparseSubrs,
    drop_hints: bool,
    global: &mut SubrClosure,
    local: &mut SubrClosure,
    work: &mut Vec<(Kind, u32)>,
) {
    work.clear();
    for &step in charstrings.steps_slice(prog) {
        match step {
            DirectStep::Copy(..) => {}
            DirectStep::LocalCall { num, .. } => {
                if local.insert(num) {
                    work.push((Kind::Local, num));
                }
            }
            DirectStep::GlobalCall { num, .. } => {
                if global.insert(num) {
                    work.push((Kind::Global, num));
                }
            }
        }
    }
    while let Some((kind, num)) = work.pop() {
        let p = match kind {
            Kind::Global => gsubrs.get(num),
            Kind::Local => lsubrs.get(num),
            Kind::CharString => continue,
        };
        let Some(p) = p.filter(|p| p.has_calls) else {
            continue;
        };
        for &t in &p.values {
            if drop_hints && t.hinting {
                continue;
            }
            match u32::from(t.op) {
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
}

/// One glyph of `subr_subsetter_t::subset`'s first loop: parses glyph
/// `old` into `cs`, adds the subroutines it runs to the closures when
/// provided, and with `analyze_hints` marks its hints (`drop_hints_in_str`).
/// `false` when the program cannot be parsed.
#[allow(clippy::too_many_arguments)]
fn parse_glyph<'a>(
    acc: &Acc<'a>,
    env: &mut Env<'a>,
    old: u32,
    fd: u32,
    cs: &mut Parsed,
    gsubrs: SubrMut<'_>,
    mut lsubrs: SubrBankMut<'_>,
    gclosure: Option<&mut SubrClosure>,
    lclosures: Option<&mut [Option<SubrClosure>]>,
    analyze_hints: bool,
) -> bool {
    if fd >= acc.fd_count {
        return false;
    }
    let char_string = acc.char_string(old);
    cs.reserve_for(char_string.len());
    let Some(ls) = lsubrs.get_fd(fd as usize) else {
        return false;
    };
    let lc = match lclosures {
        Some(lcs) => match lcs.get_mut(fd as usize).and_then(Option::as_mut) {
            Some(c) => Some(c),
            None => return false,
        },
        None => None,
    };
    env.restart(char_string, acc.local_subrs(fd));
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
    if !cs::parse(env, &mut ss) {
        return false;
    }
    ss.complete(env);
    if analyze_hints {
        let mut drop = DropState::default();
        if drop_hints_in_str(&mut ss.programs, (Kind::CharString, 0), &mut drop) {
            ss.programs.charstring.hint_dropped = true;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn parse_glyph_direct<'a>(
    acc: &Acc<'a>,
    env: &mut Env<'a>,
    old: u32,
    fd: u32,
    charstrings: &mut DirectCharStrings,
    gsubrs: &mut DirectSubrs,
    lsubrs: &mut [Option<DirectSubrs>],
    gclosure: &mut SubrClosure,
    lclosures: &mut [Option<SubrClosure>],
    scratch: &mut DirectScratch,
) -> bool {
    if fd >= acc.fd_count {
        return false;
    }
    let Some(ls) = lsubrs.get_mut(fd as usize).and_then(Option::as_mut) else {
        return false;
    };
    let Some(lc) = lclosures.get_mut(fd as usize).and_then(Option::as_mut) else {
        return false;
    };
    let char_string = acc.char_string(old);
    env.restart(char_string, acc.local_subrs(fd));
    let Some(prog) = cs::parse_direct(
        env,
        &mut charstrings.steps,
        gsubrs,
        ls,
        gclosure,
        lc,
        scratch,
    ) else {
        return false;
    };
    charstrings.programs.push(prog);
    true
}

/// [`CffCache`] of `font`, or `None` when HarfBuzz's accelerator is not
/// valid or a glyph cannot be parsed (HarfBuzz's preprocessing then
/// fails and leaves no accelerator).
pub(crate) fn prepare(font: &Font<'_>) -> Option<CffCache> {
    let acc = Acc::new(font)?;
    let n = acc.num_glyphs();
    let (mut gsubrs, mut lsubrs) = empty_subrs(&acc);
    let mut charstrings = RelocCffBank::with_capacity(
        n as usize,
        (0..n).map(|g| acc.char_string(g).len()).sum::<usize>(),
    );
    let mut fds = Vec::with_capacity(n as usize);
    let mut fd_cache = FdRangeCache::default();
    let mut cs = Parsed::default();
    let mut env = Env::new(&[], acc.gsubrs, acc.gsubrs);
    for g in 0..n {
        cs.restart();
        let fd = fd_cache.fd(&acc, g);
        fds.push(fd);
        // populating the accelerator analyzes the hints of every glyph.
        let ok = parse_glyph(
            &acc,
            &mut env,
            g,
            fd,
            &mut cs,
            SubrMut::Dense(&mut gsubrs),
            SubrBankMut::Dense(&mut lsubrs),
            None,
            None,
            true,
        );
        if !ok {
            return None;
        }
        // Later glyphs change the marks of subroutines only.
        charstrings.push(&cs, acc.char_string(g));
    }
    gsubrs.iter_mut().for_each(Parsed::compact);
    lsubrs.iter_mut().flatten().for_each(Parsed::compact);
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
    let charset = CharsetCache::new(acc.data, acc.parts.offsets.charset, n, acc.is_cid());
    Some(CffCache {
        acc: acc.parts.into_owned(),
        fds,
        charset,
        charstrings,
        gsubrs: gsubrs_bank,
        lsubrs: lsubrs_banks,
    })
}

/// Program storage for [`Subrs`]: borrowed [`RelocCffBank`]s from [`CffCache`],
/// direct parsed representations for `drop_hints` unprepared subsetting, or
/// zero-`Tok` direct steps for `!drop_hints` unprepared subsetting.
enum SubrPrograms<'c> {
    Cached {
        charstrings: &'c RelocCffBank,
        gsubrs: &'c RelocCffBank,
        lsubrs: Vec<&'c RelocCffBank>,
    },
    Direct {
        charstrings: DirectCharStrings,
        gsubrs: SparseSubrs,
        lsubrs: Vec<Option<SparseSubrs>>,
    },
    DirectKeepHints {
        charstrings: DirectCharStrings,
        gsubrs: DirectSubrs,
        lsubrs: Vec<Option<DirectSubrs>>,
    },
}

/// The subroutine subsetter (`subr_subsetter_t`) after `subset`: the
/// parsed programs, borrowed from a [`CffCache`] or parsed for the plan.
struct Subrs<'c> {
    programs: SubrPrograms<'c>,
    global_remap: Remap,
    local_remaps: Vec<Option<Remap>>,
    /// The Font DICT of each entry of `plan.glyphs.new_to_old`.
    fds: Vec<u32>,
}

/// `subr_subsetter_t::subset`.
fn subset_subrs<'c>(plan: &'c Plan, acc: &Acc<'_>, tag: Tag) -> Result<Subrs<'c>, SubsetError> {
    let fail = SubsetError::Failed { tag };
    let drop_hints = plan.flags.has(Flags::NO_HINTING);
    let cache = plan.prepared.as_ref().and_then(|p| p.cff());
    let kept = &plan.glyphs.new_to_old;
    let mut fd_cache = FdRangeCache::default();
    let fds: Vec<u32> = kept
        .iter()
        .map(|&(_, old)| {
            cache
                .and_then(|c| c.fds.get(old as usize).copied())
                .unwrap_or_else(|| fd_cache.fd(acc, old))
        })
        .collect();
    let mut used_fds = vec![false; acc.fd_count as usize];
    for &fd in &fds {
        let Some(slot) = used_fds.get_mut(fd as usize) else {
            return Err(fail);
        };
        *slot = true;
    }

    let lsubr_counts: Vec<usize> = (0..acc.fd_count)
        .map(|fd| acc.local_subrs(fd).len() as usize)
        .collect();
    let gsubr_count = acc.gsubrs.len() as usize;
    let dense = dense_subr_budget(gsubr_count, lsubr_counts.iter().copied());
    let slots = |count| if dense { count } else { 0 };
    let mut gclosure = SubrClosure::new(slots(gsubr_count));
    let mut lclosures: Vec<Option<SubrClosure>> = used_fds
        .iter()
        .zip(&lsubr_counts)
        .map(|(&used, &len)| used.then(|| SubrClosure::new(slots(len))))
        .collect();

    let programs = if let Some(c) = cache {
        if c.lsubrs.len() != acc.fd_count as usize
            || kept
                .iter()
                .any(|&(_, old)| old as usize >= c.charstrings.len())
        {
            return Err(fail);
        }
        let lsubrs_refs: Vec<&RelocCffBank> = c.lsubrs.iter().collect();
        let mut work = Vec::new();
        for (&(_, old), &fd) in kept.iter().zip(&fds) {
            let (Some(ls), Some(lc)) = (
                lsubrs_refs.get(fd as usize),
                lclosures.get_mut(fd as usize).and_then(Option::as_mut),
            ) else {
                return Err(fail);
            };
            collect_subr_refs_reloc(
                &c.charstrings,
                old as usize,
                &c.gsubrs,
                ls,
                drop_hints,
                &mut gclosure,
                lc,
                &mut work,
            );
        }
        SubrPrograms::Cached {
            charstrings: &c.charstrings,
            gsubrs: &c.gsubrs,
            lsubrs: lsubrs_refs,
        }
    } else if !drop_hints {
        let mut charstrings = DirectCharStrings::with_capacity(kept.len());
        let mut gsubrs = DirectSubrs::new(gsubr_count);
        let mut lsubrs: Vec<Option<DirectSubrs>> = used_fds
            .iter()
            .zip(&lsubr_counts)
            .map(|(&used, &len)| used.then(|| DirectSubrs::new(len)))
            .collect();
        let mut scratch = DirectScratch::default();
        let mut env = Env::new(&[], acc.gsubrs, acc.gsubrs);
        for (&(new, old), &fd) in kept.iter().zip(&fds) {
            if new >= plan.num_output_glyphs {
                return Err(fail);
            }
            if !parse_glyph_direct(
                acc,
                &mut env,
                old,
                fd,
                &mut charstrings,
                &mut gsubrs,
                &mut lsubrs,
                &mut gclosure,
                &mut lclosures,
                &mut scratch,
            ) {
                return Err(fail);
            }
        }
        SubrPrograms::DirectKeepHints {
            charstrings,
            gsubrs,
            lsubrs,
        }
    } else {
        let mut charstrings = DirectCharStrings::with_capacity(kept.len());
        let mut gsubrs = SparseSubrs::new(gsubr_count);
        let mut lsubrs: Vec<Option<SparseSubrs>> = used_fds
            .iter()
            .zip(&lsubr_counts)
            .map(|(&used, &len)| used.then(|| SparseSubrs::new(len)))
            .collect();
        let mut cs = Parsed::default();
        let mut env = Env::new(&[], acc.gsubrs, acc.gsubrs);
        for (&(new, old), &fd) in kept.iter().zip(&fds) {
            if new >= plan.num_output_glyphs {
                return Err(fail);
            }
            cs.restart();
            let ok = parse_glyph(
                acc,
                &mut env,
                old,
                fd,
                &mut cs,
                SubrMut::Sparse(&mut gsubrs),
                SubrBankMut::Sparse(&mut lsubrs),
                None,
                None,
                true,
            );
            if !ok {
                return Err(fail);
            }
            charstrings.push(&cs, false);
        }
        let mut work = Vec::new();
        for (i, &fd) in fds.iter().enumerate() {
            let (Some(&prog), Some(ls), Some(lc)) = (
                charstrings.programs.get(i),
                lsubrs.get(fd as usize).and_then(Option::as_ref),
                lclosures.get_mut(fd as usize).and_then(Option::as_mut),
            ) else {
                return Err(fail);
            };
            collect_subr_refs_direct(
                prog,
                &charstrings,
                &gsubrs,
                ls,
                true,
                &mut gclosure,
                lc,
                &mut work,
            );
        }
        SubrPrograms::Direct {
            charstrings,
            gsubrs,
            lsubrs,
        }
    };

    Ok(Subrs {
        programs,
        global_remap: closure_into_remap(gclosure),
        local_remaps: lclosures
            .into_iter()
            .map(|c| c.map(closure_into_remap))
            .collect(),
        fds,
    })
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

    let mut top_ops = acc.parts.top.ops.clone();
    if subset_encoding && !acc.parts.top.has_op(dict::ENCODING) {
        top_ops.push(DictOp::empty(dict::ENCODING));
    }
    if subset_charset && !acc.parts.top.has_op(dict::CHARSET) {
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
    for (slot, &sid) in top_names.iter_mut().zip(&acc.parts.top.names) {
        if sid != UNDEF_SID {
            *slot = sidmap.add(sid);
        }
    }
    if acc.is_cid() {
        for (i, (fd, _)) in (0u32..).zip(&acc.parts.font_dicts) {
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
        let charset_cache = plan
            .prepared
            .as_ref()
            .and_then(|p| p.cff())
            .filter(|c| acc.data.len() == c.acc.table_len && acc.num_glyphs() == c.acc.num_glyphs)
            .and_then(|c| c.charset.as_ref());
        let source_glyphs = acc.num_glyphs();
        if !identity_charset
            && acc.is_cid()
            && let Some(cc) = charset_cache
            && num_glyphs <= cc.covered_end
            && plan.glyphs.new_to_old.iter().all(|&(n, o)| n == o)
        {
            let k = cc.cid_ranges.partition_point(|&(_, g)| g < num_glyphs);
            charset_ranges.extend_from_slice(cc.cid_ranges.get(..k).unwrap_or(&[]));
            complete(&mut charset_ranges, num_glyphs);
        } else {
            enum CharsetSource<'a> {
                Cached(CharsetRunsCursor<'a>),
                Cursor(CharsetCursor<'a>),
            }
            let mut source = if identity_charset {
                None
            } else if let Some(cc) = charset_cache {
                Some(CharsetSource::Cached(cc.cursor()))
            } else {
                CharsetCursor::new(acc.data, acc.parts.offsets.charset).map(CharsetSource::Cursor)
            };
            let mut last_sid = UNDEF_CODE.wrapping_sub(1);
            let mut kept = plan
                .glyphs
                .new_to_old
                .iter()
                .filter(|p| p.0 != 0)
                .peekable();
            let mut glyph = 1u32;
            while glyph < num_glyphs {
                // The old glyph, and the end of the glyphs that are not kept.
                let (old, hole_end) = match kept.peek() {
                    Some(&&(n, o)) if n == glyph => {
                        kept.next();
                        (o, glyph)
                    }
                    Some(&&(n, _)) => (glyph, n.min(num_glyphs)),
                    None => (glyph, num_glyphs),
                };
                let gap_len = hole_end.saturating_sub(glyph).max(1);
                let (sid, step) = if identity_charset {
                    (glyph, gap_len)
                } else {
                    let found = source.as_mut().and_then(|s| match s {
                        CharsetSource::Cached(c) => c.sid_and_left(old, source_glyphs),
                        CharsetSource::Cursor(c) => c
                            .sid(old, source_glyphs)
                            .map(|raw_sid| (raw_sid, c.left(old, source_glyphs))),
                    });
                    let (raw_sid, left) = match found {
                        Some((raw_sid, left)) => (raw_sid, left),
                        None => (acc.sid(old), 1),
                    };
                    let max_step = left.min(gap_len).max(1);
                    if acc.is_cid() {
                        (raw_sid, max_step)
                    } else if found.is_some() && old > 0 && old < source_glyphs {
                        sidmap.add_run(raw_sid, max_step)
                    } else {
                        (sidmap.add(raw_sid), 1)
                    }
                };
                if sid != last_sid.wrapping_add(1) {
                    charset_ranges.push((sid, glyph));
                }
                last_sid = sid.wrapping_add(step.wrapping_sub(1));
                glyph = glyph.saturating_add(step);
            }
            complete(&mut charset_ranges, num_glyphs);
        }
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
                    .and_then(Option::as_ref)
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
        } else {
            let hinting = !drop_hints;
            let kept = &plan.glyphs.new_to_old;
            match &subrs.programs {
                SubrPrograms::Cached {
                    charstrings: cs_bank,
                    gsubrs: gsubrs_bank,
                    lsubrs: lsubrs_banks,
                } => {
                    let cs_bytes = kept
                        .iter()
                        .map(|&(_, old)| cs_bank.max_encoded_len(old as usize))
                        .fold(num_glyphs as usize, usize::saturating_add);
                    charstrings.reserve_data(cs_bytes);

                    // Programs written as they are and stored one after the other
                    // are copied together.
                    let mut run = 0..0usize;
                    let flush = |run: &mut core::ops::Range<usize>, out: &mut Vec<u8>| {
                        out.extend_from_slice(cs_bank.ir_bytes.get(run.clone()).unwrap_or(&[]));
                        *run = 0..0;
                    };
                    let mut last = 0u32;
                    for (&(gid, old), &fd) in kept.iter().zip(&subrs.fds) {
                        if last < gid {
                            flush(&mut run, &mut charstrings.data);
                            charstrings.push_endchars(gid.saturating_sub(last));
                        }
                        last = gid.saturating_add(1);
                        let idx = old as usize;
                        if let Some(range) = cs_bank.plain(idx, hinting) {
                            charstrings.sizes.push(size32(range.len()));
                            if run.end != range.start {
                                flush(&mut run, &mut charstrings.data);
                                run.start = range.start;
                            }
                            run.end = range.end;
                            continue;
                        }
                        flush(&mut run, &mut charstrings.data);
                        let local_remap =
                            subrs.local_remaps.get(fd as usize).and_then(Option::as_ref);
                        charstrings.push_with(|out| {
                            cs_bank.encode(out, idx, &subrs.global_remap, local_remap, hinting);
                        });
                    }
                    flush(&mut run, &mut charstrings.data);
                    charstrings.push_endchars(num_glyphs.saturating_sub(last));
                    let encode_bank = |bank: &RelocCffBank, remap: &Remap, fd| {
                        let local_remap =
                            subrs.local_remaps.get(fd as usize).and_then(Option::as_ref);
                        let programs = || remap.back.iter().map(|&old| bank.program(old));
                        let total_bytes: usize = programs()
                            .flatten()
                            .map(|idx| bank.max_encoded_len(idx))
                            .sum();
                        let mut result = ProgramIndex::with_capacity(remap.back.len(), total_bytes);
                        for idx in programs() {
                            result.push_with(|out| {
                                if let Some(idx) = idx {
                                    bank.encode(
                                        out,
                                        idx,
                                        &subrs.global_remap,
                                        local_remap,
                                        hinting,
                                    );
                                }
                            });
                        }
                        result
                    };
                    globalsubrs = encode_bank(gsubrs_bank, &subrs.global_remap, 0);
                    localsubrs = (0..fd_count)
                        .map(|fd| {
                            let i = fd as usize;
                            match (
                                lsubrs_banks.get(i),
                                subrs.local_remaps.get(i).and_then(Option::as_ref),
                            ) {
                                (Some(bank), Some(remap)) if fdmap.has(fd) => {
                                    encode_bank(bank, remap, fd)
                                }
                                _ => ProgramIndex::default(),
                            }
                        })
                        .collect();
                }
                SubrPrograms::DirectKeepHints {
                    charstrings: cs_direct,
                    gsubrs: gsubrs_direct,
                    lsubrs: lsubrs_direct,
                } => {
                    let cs_bytes = cs_direct
                        .programs
                        .iter()
                        .map(|p| p.max_len as usize)
                        .fold(num_glyphs as usize, usize::saturating_add);
                    charstrings.reserve_data(cs_bytes);

                    let mut last = 0u32;
                    for (i, (&(gid, old), &fd)) in kept.iter().zip(&subrs.fds).enumerate() {
                        if last < gid {
                            charstrings.push_endchars(gid.saturating_sub(last));
                        }
                        last = gid.saturating_add(1);
                        let src = acc.char_string(old);
                        let local_remap =
                            subrs.local_remaps.get(fd as usize).and_then(Option::as_ref);
                        charstrings.push_with(|out| {
                            cs_direct.encode_prog(i, src, out, &subrs.global_remap, local_remap);
                        });
                    }
                    charstrings.push_endchars(num_glyphs.saturating_sub(last));
                    globalsubrs = encode_direct_subrs(
                        gsubrs_direct,
                        acc.gsubrs,
                        &subrs.global_remap,
                        &subrs.global_remap,
                        subrs.local_remaps.first().and_then(Option::as_ref),
                    );
                    localsubrs = (0..fd_count)
                        .map(|fd| {
                            let i = fd as usize;
                            match (
                                lsubrs_direct.get(i).and_then(Option::as_ref),
                                subrs.local_remaps.get(i).and_then(Option::as_ref),
                            ) {
                                (Some(direct), Some(remap)) if fdmap.has(fd) => {
                                    encode_direct_subrs(
                                        direct,
                                        acc.local_subrs(fd),
                                        remap,
                                        &subrs.global_remap,
                                        Some(remap),
                                    )
                                }
                                _ => ProgramIndex::default(),
                            }
                        })
                        .collect();
                }
                SubrPrograms::Direct {
                    charstrings: cs_direct,
                    gsubrs: gsubrs_sparse,
                    lsubrs: lsubrs_sparse,
                } => {
                    let cs_bytes = cs_direct
                        .programs
                        .iter()
                        .map(|p| p.max_len as usize)
                        .fold(num_glyphs as usize, usize::saturating_add);
                    charstrings.reserve_data(cs_bytes);

                    let mut last = 0u32;
                    for (i, (&(gid, old), &fd)) in kept.iter().zip(&subrs.fds).enumerate() {
                        if last < gid {
                            charstrings.push_endchars(gid.saturating_sub(last));
                        }
                        last = gid.saturating_add(1);
                        let src = acc.char_string(old);
                        let local_remap =
                            subrs.local_remaps.get(fd as usize).and_then(Option::as_ref);
                        charstrings.push_with(|out| {
                            cs_direct.encode_prog(i, src, out, &subrs.global_remap, local_remap);
                        });
                    }
                    charstrings.push_endchars(num_glyphs.saturating_sub(last));
                    globalsubrs = encode_sparse_bank(
                        gsubrs_sparse,
                        acc.gsubrs,
                        &subrs.global_remap,
                        &subrs.global_remap,
                        subrs.local_remaps.first().and_then(Option::as_ref),
                        hinting,
                    );
                    localsubrs = (0..fd_count)
                        .map(|fd| {
                            let i = fd as usize;
                            match (
                                lsubrs_sparse.get(i).and_then(Option::as_ref),
                                subrs.local_remaps.get(i).and_then(Option::as_ref),
                            ) {
                                (Some(sparse), Some(remap)) if fdmap.has(fd) => encode_sparse_bank(
                                    sparse,
                                    acc.local_subrs(fd),
                                    remap,
                                    &subrs.global_remap,
                                    Some(remap),
                                    hinting,
                                ),
                                _ => ProgramIndex::default(),
                            }
                        })
                        .collect();
                }
            }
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
            let sid = acc.sid(old);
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
            .zip(&acc.parts.font_dicts)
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

/// The size of an INDEX item.
pub(super) fn size32(size: usize) -> u32 {
    u32::try_from(size).unwrap_or(u32::MAX)
}

/// `hb_bit_storage`.
fn bit_storage(v: u32) -> u32 {
    32u32.saturating_sub(v.leading_zeros())
}

/// `CFFIndex::serialize_header` (16-bit count): the count, the offset
/// size and the offsets of items of `sizes` bytes.
pub(super) fn index_header(s: &mut Serializer, sizes: &[u32], min_off_size: u32) -> bool {
    index_header_n(s, sizes, min_off_size, false)
}

/// `CFFIndex::serialize_header` with a 32-bit count (CFF2) when `wide`.
pub(super) fn index_header_n(
    s: &mut Serializer,
    sizes: &[u32],
    min_off_size: u32,
    wide: bool,
) -> bool {
    let data_size: u64 = sizes.iter().map(|&l| u64::from(l)).sum();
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
    let width = off_size as usize;
    let out = s.alloc(sizes.len().saturating_add(1).saturating_mul(width));
    match width {
        1 => index_offsets::<1>(out, sizes),
        2 => index_offsets::<2>(out, sizes),
        3 => index_offsets::<3>(out, sizes),
        _ => index_offsets::<4>(out, sizes),
    }
    true
}

/// The offsets of items of `sizes` bytes, in `N` bytes each.
fn index_offsets<const N: usize>(out: &mut [u8], sizes: &[u32]) {
    let mut offset = 1u32;
    let chunks = out.as_chunks_mut::<N>().0;
    for (d, &len) in chunks.iter_mut().zip(sizes.iter()) {
        if let Some(b) = offset.to_be_bytes().last_chunk::<N>() {
            *d = *b;
        }
        offset = offset.wrapping_add(len);
    }
    if let Some((last, b)) = chunks
        .last_mut()
        .zip(offset.to_be_bytes().last_chunk::<N>())
    {
        *last = *b;
    }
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
    let sizes: Vec<u32> = items.iter().map(|it| size32(it.len())).collect();
    if !index_header_n(s, &sizes, min_off_size, wide) {
        return false;
    }
    for it in items {
        s.extend(it);
    }
    !s.in_error()
}

fn index_slices(s: &mut Serializer, data: &[u8], items: &[&[u8]], min_off_size: u32) -> bool {
    let sizes: Vec<u32> = items.iter().map(|it| size32(it.len())).collect();
    if !index_header_n(s, &sizes, min_off_size, false) {
        return false;
    }
    // Items that follow each other in `data` are copied together.
    let mut run = 0..0usize;
    for it in items.iter().filter(|it| !it.is_empty()) {
        let at = range_in(data, it);
        if at.start == run.end {
            run.end = at.end;
        } else {
            s.extend(data.get(run).unwrap_or(&[]));
            run = at;
        }
    }
    s.extend(data.get(run).unwrap_or(&[]));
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
    for (i, (pd, pat, _)) in acc.parts.privates.iter().enumerate().rev() {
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
            s.extend(bytes(acc.bytes(pat), o));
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
            if let Some((d, b)) = fd.and_then(|i| acc.parts.font_dicts.get(i)) {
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
                            s.extend(bytes(acc.bytes(b), o));
                        }
                    }
                }
            }
            sizes.push(size32(s.len().saturating_sub(start)));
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
        if !index_slices(s, acc.data, &items, 0) {
            s.pop_discard();
            return false;
        }
    }
    s.pop_pack(true);

    // Header and Name INDEX.
    s.extend(&[1, 0, 4, 4]);
    s.extend(acc.bytes(&acc.parts.names));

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
                        .bytes(&acc.parts.top_bytes)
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
                s.extend(bytes(acc.bytes(&acc.parts.top_bytes), o));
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
    index_header(s, &[size32(top_size)], 0) && !s.in_error()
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
    let cache = plan.prepared.as_ref().and_then(|p| p.cff());
    let acc = Acc::with_cache(font, cache).ok_or(SubsetError::Failed { tag })?;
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
        clippy::needless_range_loop,
        clippy::field_reassign_with_default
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
                op: op as u16,
                start: start as u32,
                end: end as u32,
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
            let (subrs, global_call) = match u32::from(t.op) {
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
    fn adr0249_i5_program_index_is_reserved_once() {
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

        // The room reserved before the first program: a little more than
        // needed (`max_encoded_len`), which growing would at least double.
        for (index, spare) in [
            (&cff_plan.charstrings, 3 * 5 + 2 * 3 + 3),
            (&cff_plan.globalsubrs, 5),
            (&cff_plan.localsubrs[0], 5),
        ] {
            let (len, capacity) = (index.data.len(), index.data.capacity());
            assert!(len <= capacity && capacity <= len + spare);
        }
    }

    #[test]
    fn adr0424_i3_fd_range_cache_boundaries() {
        let f3_bytes: Vec<u8> = vec![
            3, 0, 4, // format 3, 4 ranges
            0, 0, 0, // [0..3) -> 0
            0, 3, 1, // [3..10) -> 1
            0, 10, 2, // [10..12) -> 2
            0, 12, 1, // [12..20) -> 1
            0, 20, // sentinel
        ];
        let counts = FdSelectCounts {
            fd_count: 3,
            glyphs: 20,
            face_glyphs: 20,
        };
        let mut sc = Sanitizer::unlimited(f3_bytes.len());
        let src3 = HbFdSelect::sanitize(&f3_bytes, 0, Version::Cff, counts, &mut sc).unwrap();

        let mut f0_bytes = vec![0u8];
        for g in 0u8..20 {
            f0_bytes.push(g % 3);
        }
        let mut sc0 = Sanitizer::unlimited(f0_bytes.len());
        let src0 = HbFdSelect::sanitize(&f0_bytes, 0, Version::Cff, counts, &mut sc0).unwrap();

        let f4_bytes: Vec<u8> = vec![
            4, 0, 0, 0, 3, // format 4, 3 ranges
            0, 0, 0, 0, 0, 0, // [0..5) -> 0
            0, 0, 0, 5, 0, 2, // [5..14) -> 2
            0, 0, 0, 14, 0, 1, // [14..20) -> 1
            0, 0, 0, 20, // sentinel
        ];
        let mut sc4 = Sanitizer::unlimited(f4_bytes.len());
        let src4 = HbFdSelect::sanitize(&f4_bytes, 0, Version::Cff2, counts, &mut sc4).unwrap();

        // Check monotonic, boundary, tail, out-of-range, and backwards queries.
        let queries = [
            0, 1, 2, 3, 4, 9, 10, 11, 12, 15, 19, 20, 25, 13, 18, 2, 0, 12, 11, 19,
        ];
        for fd_select in [src3, src0, src4, HbFdSelect::null()] {
            let mut cache = FdRangeCache::default();
            for &g in &queries {
                let expected = if g < 20 { fd_select.fd(g) } else { 0 };
                assert_eq!(cache.fd_in(&fd_select, 20, g), expected, "gid={g}");
            }
        }
    }

    #[test]
    fn adr0424_i1_i4_reloc_cff_bank_hinting_and_prefix_5b_parity() {
        // Widths covering 1B, 2B, 3B, and 5B (16.16) encodings.
        for width in [10.0, 300.0, 2000.0, 1.5, 20000.5] {
            let mut expected_prefix = Vec::new();
            cs::encode_num_cs(&mut expected_prefix, width);
            let (arr, len) = cs::num_cs_bytes(width);
            assert_eq!(&arr[..len], expected_prefix.as_slice());

            let mut p = Parsed::default();
            p.prefix = Some(width);
            p.hint_dropped = true;
            p.values = vec![
                cs::Tok {
                    start: 0,
                    end: 4,
                    subr_num: 0,
                    op: cs::HSTEM as u16,
                    hinting: true,
                },
                cs::Tok {
                    start: 4,
                    end: 5,
                    subr_num: 0,
                    op: cs::CALLSUBR as u16,
                    hinting: false,
                },
                cs::Tok {
                    start: 5,
                    end: 8,
                    subr_num: 0,
                    op: cs::ENDCHAR as u16,
                    hinting: false,
                },
            ];
            p.has_calls = true;

            let src = [149u8, 150, 1, 139, 10, 139, 139, 14];
            let mut bank = RelocCffBank::with_capacity(1, src.len());
            bank.push(&p, &src);
            assert_eq!(
                bank.prefixes[0].0[..bank.prefixes[0].1 as usize],
                expected_prefix
            );

            let global_remap = Remap::new([0u32].into_iter(), 1);
            let local_remap = Remap::new([0u32].into_iter(), 1);
            for hinting in [false, true] {
                let mut out_bank = Vec::new();
                bank.encode(&mut out_bank, 0, &global_remap, Some(&local_remap), hinting);

                let mut out_direct = Vec::new();
                encode_parsed_prog(
                    &p,
                    &src,
                    &mut out_direct,
                    &global_remap,
                    Some(&local_remap),
                    hinting,
                );
                assert_eq!(out_bank, out_direct, "width={width}, hinting={hinting}");
            }
        }

        // End-to-end CFF1 subset parity across Prepared/unprepared and NO_HINTING on/off
        // with a 5-byte fixed width charstring and subroutines.
        let g1 = vec![255u8, 0, 1, 0x80, 0, 149, 150, 1, 32, 10, 139, 139, 21, 14]; // width=1.5, hstem, callsubr 0, rmoveto, endchar
        let l0 = vec![140u8, 139, 5, 11];
        let sfnt = minimal_cff1_with_subrs(&[vec![14], g1], &[], &[l0]);
        let font = Font::new(&sfnt, 0).unwrap();
        let prep = crate::Prepared::new(&font);
        for flags in [Flags::DEFAULT, Flags::NO_HINTING] {
            let input = crate::Input::new()
                .with_flags(flags)
                .map_set(crate::SetKind::Glyphs, |s| s.add(1));
            let direct = crate::subset(&font, &input).unwrap();
            let prepared = crate::Plan::with_prepared(&font, &prep, &input)
                .unwrap()
                .execute(&font)
                .unwrap();
            assert_eq!(direct, prepared, "flags={flags:?}");
        }
    }

    fn minimal_cid_cff1(
        charstrings: &[Vec<u8>],
        lsubrs_per_fd: &[Vec<Vec<u8>>],
        fdselect_ranges: &[(u16, u8)],
        charset_format1_or_2: Option<&[u8]>,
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

        let header = [1u8, 0, 4, 4];
        let names = index4(&[b"TestCID".to_vec()]);
        // Top DICT: ROS (391 392 0 12 30), charset(off) 15, CharStrings(off) 17,
        // FDArray(off) 12 36, FDSelect(off) 12 37 -> fixed length 43 bytes.
        let top_len = 43usize;
        let top_idx_len = index4(&[vec![0u8; top_len]]).len();
        let strings = index4(&[b"Adobe".to_vec(), b"Identity".to_vec()]);
        let gsubrs = index4(&[]);

        let mut charset = Vec::new();
        if let Some(cs_bytes) = charset_format1_or_2 {
            charset.extend_from_slice(cs_bytes);
        } else {
            // Format 2 single identity range for glyphs 1..N.
            charset.push(2);
            charset.extend(1u16.to_be_bytes());
            charset.extend(((charstrings.len().saturating_sub(2)) as u16).to_be_bytes());
        }
        let mut fdselect = Vec::new();
        fdselect.push(3);
        fdselect.extend((fdselect_ranges.len() as u16).to_be_bytes());
        for &(first, fd) in fdselect_ranges {
            fdselect.extend(first.to_be_bytes());
            fdselect.push(fd);
        }
        fdselect.extend((charstrings.len() as u16).to_be_bytes());

        // Each Private DICT has optional Subrs offset (6 bytes) -> 6 bytes, plus LocalSubrs INDEX.
        let mut priv_blobs = Vec::with_capacity(lsubrs_per_fd.len());
        for ls in lsubrs_per_fd {
            let mut priv_bytes = Vec::new();
            let l_idx = if ls.is_empty() {
                Vec::new()
            } else {
                priv_bytes.extend(int5(6));
                priv_bytes.push(19);
                index4(ls)
            };
            let p_len = priv_bytes.len();
            priv_bytes.extend(l_idx);
            priv_blobs.push((p_len, priv_bytes));
        }

        // Each Font DICT: Private(len, off) 18 -> 11 bytes.
        let fd_item_len = 11usize;
        let fd_arr_len = index4(&vec![vec![0u8; fd_item_len]; lsubrs_per_fd.len()]).len();

        let charset_at = header.len() + names.len() + top_idx_len + strings.len() + gsubrs.len();
        let fdselect_at = charset_at + charset.len();
        let cs_at = fdselect_at + fdselect.len();
        let cs_idx = index4(charstrings);
        let fd_arr_at = cs_at + cs_idx.len();
        let mut priv_at = fd_arr_at + fd_arr_len;
        let mut fd_dicts = Vec::with_capacity(lsubrs_per_fd.len());
        for (p_len, blob) in &priv_blobs {
            let mut fd = Vec::with_capacity(fd_item_len);
            fd.extend(int5(*p_len as i32));
            fd.extend(int5(priv_at as i32));
            fd.push(18);
            assert_eq!(fd.len(), fd_item_len);
            fd_dicts.push(fd);
            priv_at += blob.len();
        }
        let fd_array = index4(&fd_dicts);
        assert_eq!(fd_array.len(), fd_arr_len);

        let mut top = Vec::with_capacity(top_len);
        top.extend(int5(391));
        top.extend(int5(392));
        top.extend(int5(0));
        top.extend([12, 30]);
        top.extend(int5(charset_at as i32));
        top.push(15);
        top.extend(int5(cs_at as i32));
        top.push(17);
        top.extend(int5(fd_arr_at as i32));
        top.extend([12, 36]);
        top.extend(int5(fdselect_at as i32));
        top.extend([12, 37]);
        assert_eq!(top.len(), top_len);

        let mut cff = Vec::new();
        cff.extend(header);
        cff.extend(names);
        cff.extend(index4(&[top]));
        cff.extend(strings);
        cff.extend(gsubrs);
        cff.extend(charset);
        cff.extend(fdselect);
        cff.extend(cs_idx);
        cff.extend(fd_array);
        for (_, blob) in priv_blobs {
            cff.extend(blob);
        }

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
    fn adr0429_i3_used_fd_only_and_sparse_remap_threshold() {
        // 1. Remap sparse vs dense thresholds and biased() parity.
        let r_16_1000 = Remap::new(0..16, 1000);
        assert!(r_16_1000.map.is_empty());
        assert_eq!(r_16_1000.biased(0), -107);
        assert_eq!(r_16_1000.biased(15), 15 - 107);
        assert_eq!(r_16_1000.biased(999), -1 - 107);

        let r_31_128 = Remap::new(0..31, 128);
        assert!(r_31_128.map.is_empty());

        let r_31_256 = Remap::new(0..31, 256);
        assert!(r_31_256.map.is_empty());

        let r_32_256 = Remap::new(0..32, 256);
        assert_eq!(r_32_256.map.len(), 256);
        for old in 0..40u32 {
            let expected = if old < 32 { old as i32 - 107 } else { -1 - 107 };
            assert_eq!(r_32_256.biased(old), expected);
        }

        let r_63_512 = Remap::new(0..63, 512);
        assert!(r_63_512.map.is_empty());

        let r_64_512 = Remap::new(0..64, 512);
        assert_eq!(r_64_512.map.len(), 512);

        let r_zero_count = Remap::new((0..40).map(|i| i * 3), 0);
        assert!(r_zero_count.map.is_empty());
        assert_eq!(r_zero_count.biased(30), 10 - 107);

        // 2. CID font with 4 Font DICTs where subset only references FD 0 and FD 2.
        let cs = vec![
            vec![14],                      // gid 0 -> FD 0
            vec![149, 150, 1, 32, 10, 14], // gid 1 -> FD 2, calls lsubr 0
            vec![32, 10, 14],              // gid 2 -> FD 1 (unused!)
            vec![32, 10, 14],              // gid 3 -> FD 3 (unused!)
        ];
        let lsubr = vec![vec![140, 139, 5, 11]; 10];
        let sfnt = minimal_cid_cff1(
            &cs,
            &[lsubr.clone(), lsubr.clone(), lsubr.clone(), lsubr],
            &[(0, 0), (1, 2), (2, 1), (3, 3)],
            None,
        );
        let font = Font::new(&sfnt, 0).unwrap();
        let prep = crate::Prepared::new(&font);

        for flags in [Flags::DEFAULT, Flags::NO_HINTING] {
            let input = crate::Input::new()
                .with_flags(flags)
                .map_set(crate::SetKind::Glyphs, |s| s.add(1));

            let plan = Plan::new(&font, &input).unwrap();
            let acc = Acc::new(&font).unwrap();
            let subrs = subset_subrs(&plan, &acc, Tag::new(b"CFF ")).unwrap();
            assert!(subrs.local_remaps[0].is_some());
            assert!(subrs.local_remaps[1].is_none());
            assert!(subrs.local_remaps[2].is_some());
            assert!(subrs.local_remaps[3].is_none());
            match &subrs.programs {
                SubrPrograms::DirectKeepHints { lsubrs, .. } => {
                    assert!(lsubrs[0].is_some());
                    assert!(lsubrs[1].is_none());
                    assert!(lsubrs[2].is_some());
                    assert!(lsubrs[3].is_none());
                }
                SubrPrograms::Direct { lsubrs, .. } => {
                    assert!(lsubrs[0].is_some());
                    assert!(lsubrs[1].is_none());
                    assert!(lsubrs[2].is_some());
                    assert!(lsubrs[3].is_none());
                }
                SubrPrograms::Cached { .. } => unreachable!(),
            }

            let plan_prep = Plan::with_prepared(&font, &prep, &input).unwrap();
            let subrs_prep = subset_subrs(&plan_prep, &acc, Tag::new(b"CFF ")).unwrap();
            assert!(subrs_prep.local_remaps[1].is_none());
            assert!(subrs_prep.local_remaps[3].is_none());

            let out_direct = plan.execute(&font).unwrap();
            let out_prep = plan_prep.execute(&font).unwrap();
            assert_eq!(out_direct, out_prep, "flags={flags:?}");
        }
    }

    #[test]
    fn adr0429_i1_i4_retain_gids_fdselect_and_charset_gap_skipping() {
        // 1. Wide RETAIN_GIDS gaps across FDSelect Format 0, 3, 4, Null including
        //    adjacent equal-FD ranges, trailing range, and out-of-range tail.
        let f3_bytes: Vec<u8> = vec![
            3, 0, 4, // format 3, 4 ranges over 2000 glyphs
            0, 0, 0, // [0..100) -> 0
            0, 100, 1, // [100..400) -> 1
            0x01, 0x90, 1, // [400..800) -> 1 (same FD across range boundary!)
            0x03, 0x20, 2, // [800..2000) -> 2 (trailing range)
            0x07, 0xD0, // sentinel 2000
        ];
        let counts = FdSelectCounts {
            fd_count: 3,
            glyphs: 2000,
            face_glyphs: 2000,
        };
        let mut sc3 = Sanitizer::unlimited(f3_bytes.len());
        let src3 = HbFdSelect::sanitize(&f3_bytes, 0, Version::Cff, counts, &mut sc3).unwrap();

        let mut f0_bytes = vec![0u8];
        for g in 0u32..2000 {
            f0_bytes.push(if g < 500 {
                0
            } else if g < 1500 {
                1
            } else {
                2
            });
        }
        let mut sc0 = Sanitizer::unlimited(f0_bytes.len());
        let src0 = HbFdSelect::sanitize(&f0_bytes, 0, Version::Cff, counts, &mut sc0).unwrap();

        let f4_bytes: Vec<u8> = vec![
            4, 0, 0, 0, 3, // format 4, 3 ranges
            0, 0, 0, 0, 0, 0, // [0..300) -> 0
            0, 0, 1, 0x2C, 0, 2, // [300..1200) -> 2
            0, 0, 4, 0xB0, 0, 1, // [1200..2000) -> 1
            0, 0, 7, 0xD0, // sentinel 2000
        ];
        let mut sc4 = Sanitizer::unlimited(f4_bytes.len());
        let src4 = HbFdSelect::sanitize(&f4_bytes, 0, Version::Cff2, counts, &mut sc4).unwrap();

        let wide_plan = test_plan_for_fdselect(2050, vec![(0, 0), (500, 500), (1900, 1900)]);
        for src in [src3, src0, src4, HbFdSelect::null()] {
            let got = plan_fdselect(&wide_plan, &src, 2000, 3).unwrap();
            let want = plan_fdselect_reference(&wide_plan, &src, 2000, 3).unwrap();
            assert_eq!(got.count, want.count);
            assert_eq!(got.format, want.format);
            assert_eq!(got.ranges, want.ranges);
            assert_eq!(got.fdmap.0, want.fdmap.0);
        }

        // 2. CID font with RETAIN_GIDS & CFF_IDENTITY_CHARSET across wide Format 2 charset gap.
        let cid_cs = vec![vec![14]; 300];
        let cid_sfnt = minimal_cid_cff1(&cid_cs, &[Vec::new()], &[(0, 0)], None);
        let cid_font = Font::new(&cid_sfnt, 0).unwrap();
        let cid_prep = crate::Prepared::new(&cid_font);
        for flags in [
            Flags::RETAIN_GIDS,
            Flags::RETAIN_GIDS | Flags::CFF_IDENTITY_CHARSET,
        ] {
            let input =
                crate::Input::new()
                    .with_flags(flags)
                    .map_set(crate::SetKind::Glyphs, |s| {
                        s.add(10);
                        s.add(290);
                    });
            let direct = crate::subset(&cid_font, &input).unwrap();
            let prepared = crate::Plan::with_prepared(&cid_font, &cid_prep, &input)
                .unwrap()
                .execute(&cid_font)
                .unwrap();
            assert_eq!(direct, prepared, "cid flags={flags:?}");
        }

        // 3. Name-keyed font with standard SIDs, already-seen custom SIDs inside an unkept gap,
        //    and wide RETAIN_GIDS gaps.
        //    Check `SidMap::add_run` directly when an interior SID is already registered.
        let mut sm_ref = SidMap::default();
        let mut sm_batch = SidMap::default();
        sm_ref.add(505);
        sm_batch.add(505);
        let mut ref_out = Vec::new();
        for s in 501..510u32 {
            ref_out.push(sm_ref.add(s));
        }
        let mut batch_out = Vec::new();
        let mut cur = 501u32;
        while cur < 510 {
            let (first, count) = sm_batch.add_run(cur, 510 - cur);
            for i in 0..count {
                batch_out.push(first + i);
            }
            cur += count;
        }
        assert_eq!(batch_out, ref_out);
        assert_eq!(sm_batch.vector, sm_ref.vector);

        //    Build a minimal name-keyed CFF with 260 glyphs and Format 1 charset where:
        //    - glyphs 1..10 use standard SIDs 1..10
        //    - glyphs 10..260 use custom SIDs 391..641, except glyph 120 duplicates SID 400 (kept via glyph 19!)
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
        let mut strings_vec = Vec::new();
        for i in 0..250u16 {
            strings_vec.push(alloc::format!("g{i}").into_bytes());
        }
        let strings = index4(&strings_vec);
        // Format 1 charset:
        // [1..10) -> SID 1 (nLeft=8)
        // [10..120) -> SID 391 (nLeft=109)
        // [120..121) -> SID 400 (already mapped when glyph 19 is kept! nLeft=0)
        // [121..260) -> SID 501 (nLeft=138)
        let charset = vec![
            1, 0, 1, 8, // 1..=9
            1, 135, 109, // 391..=500 (10..=119)
            1, 144, 0, // 400 (120)
            1, 245, 138, // 501..=639 (121..=259)
        ];
        let header = [1u8, 0, 4, 4];
        let names = index4(&[b"TestName".to_vec()]);
        let top_len = 23usize;
        let top_idx_len = index4(&[vec![0u8; top_len]]).len();
        let gsubrs = index4(&[]);
        let charset_at = header.len() + names.len() + top_idx_len + strings.len() + gsubrs.len();
        let cs_at = charset_at + charset.len();
        let cs_idx = index4(&vec![vec![14]; 260]);
        let priv_at = cs_at + cs_idx.len();
        let mut top = Vec::with_capacity(top_len);
        top.extend(int5(charset_at as i32));
        top.push(15);
        top.extend(int5(cs_at as i32));
        top.push(17);
        top.extend(int5(0));
        top.extend(int5(priv_at as i32));
        top.push(18);
        assert_eq!(top.len(), top_len);
        let mut cff = Vec::new();
        cff.extend(header);
        cff.extend(names);
        cff.extend(index4(&[top]));
        cff.extend(strings);
        cff.extend(gsubrs);
        cff.extend(charset);
        cff.extend(cs_idx);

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
            (b"hmtx", vec![0u8; 260 * 4]),
            (b"maxp", {
                let mut m = vec![0u8; 6];
                m[0..4].copy_from_slice(&0x0000_5000u32.to_be_bytes());
                m[4..6].copy_from_slice(&260u16.to_be_bytes());
                m
            }),
        ];
        tables.sort_by_key(|(t, _)| *t);
        let table_refs: Vec<(Tag, &[u8])> = tables
            .iter()
            .map(|(t, b)| (Tag::new(t), b.as_slice()))
            .collect();
        let name_sfnt = sofel_write::build_sfnt(&table_refs).unwrap();
        let name_font = Font::new(&name_sfnt, 0).unwrap();
        let name_prep = crate::Prepared::new(&name_font);
        let name_input = crate::Input::new().with_flags(Flags::RETAIN_GIDS).map_set(
            crate::SetKind::Glyphs,
            |s| {
                s.add(19);
                s.add(250);
            },
        );
        let name_direct = crate::subset(&name_font, &name_input).unwrap();
        let name_prepared = crate::Plan::with_prepared(&name_font, &name_prep, &name_input)
            .unwrap()
            .execute(&name_font)
            .unwrap();
        assert_eq!(name_direct, name_prepared);
        let out_font = Font::new(&name_direct, 0).unwrap();
        let out_cff = HbCff1::new(&out_font).unwrap();
        assert_eq!(out_cff.num_glyphs(), 251);
        assert_eq!(out_cff.sid(5), 5);
        assert_eq!(out_cff.sid(19), out_cff.sid(120));
    }

    #[test]
    fn adr0441_i5_direct_subrs_max_len_reservation_parity() {
        let index4_local = |items: &[Vec<u8>]| -> Vec<u8> {
            let mut out = Vec::new();
            out.extend_from_slice(&(items.len() as u16).to_be_bytes());
            if items.is_empty() {
                return out;
            }
            out.push(4);
            let mut off = 1u32;
            for it in items {
                out.extend_from_slice(&off.to_be_bytes());
                off += it.len() as u32;
            }
            out.extend_from_slice(&off.to_be_bytes());
            for it in items {
                out.extend_from_slice(it);
            }
            out
        };
        let int5 = |v: i32| -> [u8; 5] {
            let b = v.to_be_bytes();
            [29, b[0], b[1], b[2], b[3]]
        };
        // Global subr 0: 0 1 rmoveto return; Local subr 0 calls global subr 0 (-107) and local subr 1 (-106).
        let gsubr0 = vec![139u8, 140, 21, 11];
        let lsubr0 = vec![
            139u8, 140, 21, 28, 0xFF, 0x95, 29, 28, 0xFF, 0x96, 10, 140, 140, 21, 11,
        ];
        let lsubr1 = vec![141u8, 142, 5, 11];
        let g1 = vec![28, 0xFF, 0x95, 10, 14];
        let header = [1u8, 0, 4, 4];
        let names = index4_local(&[b"TestSubr".to_vec()]);
        let strings = index4_local(&[]);
        let gsubrs = index4_local(&[gsubr0]);
        let lsubrs = index4_local(&[lsubr0, lsubr1]);
        let cs_idx = index4_local(&[vec![14], g1]);
        let top_len = 17usize;
        let top_idx_len = index4_local(&[vec![0u8; top_len]]).len();
        let cs_at = header.len() + names.len() + top_idx_len + strings.len() + gsubrs.len();
        let priv_at = cs_at + cs_idx.len();
        let mut priv_bytes = Vec::new();
        priv_bytes.extend(int5(6));
        priv_bytes.push(19);
        let mut top = Vec::with_capacity(top_len);
        top.extend(int5(cs_at as i32));
        top.push(17);
        top.extend(int5(priv_bytes.len() as i32));
        top.extend(int5(priv_at as i32));
        top.push(18);
        assert_eq!(top.len(), top_len);
        let mut cff = Vec::new();
        cff.extend(header);
        cff.extend(names);
        cff.extend(index4_local(&[top]));
        cff.extend(strings);
        cff.extend(gsubrs);
        cff.extend(cs_idx);
        cff.extend(priv_bytes);
        cff.extend(lsubrs);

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
            (b"hmtx", vec![0u8; 8]),
            (b"maxp", {
                let mut m = vec![0u8; 6];
                m[0..4].copy_from_slice(&0x0000_5000u32.to_be_bytes());
                m[4..6].copy_from_slice(&2u16.to_be_bytes());
                m
            }),
        ];
        tables.sort_by_key(|(t, _)| *t);
        let table_refs: Vec<(Tag, &[u8])> = tables
            .iter()
            .map(|(t, b)| (Tag::new(t), b.as_slice()))
            .collect();
        let sfnt = sofel_write::build_sfnt(&table_refs).unwrap();
        let font = Font::new(&sfnt, 0).unwrap();
        let acc = Acc::new(&font).unwrap();
        let prep = crate::Prepared::new(&font);
        let inp = crate::Input::new().map_set(crate::SetKind::Glyphs, |s| s.add(1));

        let plan_unprep = Plan::new(&font, &inp).unwrap();
        let subrs = subset_subrs(&plan_unprep, &acc, Tag::new(b"CFF ")).unwrap();
        if let SubrPrograms::DirectKeepHints { lsubrs: ls_dir, .. } = &subrs.programs {
            let l0_dir = ls_dir[0].as_ref().unwrap();
            let l0_remap = subrs.local_remaps[0].as_ref().unwrap();
            let total_max: usize = l0_remap
                .back
                .iter()
                .filter_map(|&old| l0_dir.get(old))
                .map(|p| p.max_len as usize)
                .sum();
            let encoded = encode_direct_subrs(
                l0_dir,
                acc.local_subrs(0),
                l0_remap,
                &subrs.global_remap,
                Some(l0_remap),
            );
            assert!(encoded.data.capacity() >= total_max);
            assert_eq!(
                encoded.sizes.iter().map(|&x| x as usize).sum::<usize>(),
                encoded.data.len()
            );
        } else {
            unreachable!("expected DirectKeepHints");
        }
        assert_eq!(
            crate::subset(&font, &inp).unwrap(),
            Plan::with_prepared(&font, &prep, &inp)
                .unwrap()
                .execute(&font)
                .unwrap()
        );
    }

    #[test]
    fn adr0445_i3_unprepared_cff1_subset_matches_prepared_parity() {
        // Build a minimal 2-FD CID-keyed CFF1 font exercising GlobalCall, LocalCall, Copy,
        // repeated already-parsed subroutine calls, and RETAIN_GIDS.
        let int5 = |v: i32| -> [u8; 5] {
            let b = v.to_be_bytes();
            [29, b[0], b[1], b[2], b[3]]
        };
        let index4_local = |items: &[Vec<u8>]| -> Vec<u8> {
            let mut out = Vec::new();
            out.extend_from_slice(&u16::try_from(items.len()).unwrap().to_be_bytes());
            if items.is_empty() {
                return out;
            }
            out.push(4);
            let mut off = 1u32;
            out.extend_from_slice(&off.to_be_bytes());
            for item in items {
                off = off.checked_add(u32::try_from(item.len()).unwrap()).unwrap();
                out.extend_from_slice(&off.to_be_bytes());
            }
            for item in items {
                out.extend_from_slice(item);
            }
            out
        };

        // gsubr 0: pure path subr
        let gsubrs = index4_local(&[vec![140, 140, 5, 11]]);
        // lsubr fd0: calls gsubr 0 + path
        let lsubr0 = index4_local(&[vec![139 - 107, 29, 141, 142, 5, 11]]);
        // lsubr fd1: plain path
        let lsubr1 = index4_local(&[vec![143, 144, 5, 11]]);

        // 4 glyphs: 0 (.notdef), 1 (fd0, calls l0 twice), 2 (fd1, calls l0 and g0), 3 (fd0, plain)
        let cs_idx = index4_local(&[
            vec![14],
            vec![149, 150, 1, 19, 0x80, 139 - 107, 10, 139 - 107, 10, 14],
            vec![149, 150, 1, 21, 139 - 107, 10, 139 - 107, 29, 14],
            vec![140, 140, 21, 14],
        ]);
        let header = [1u8, 0, 4, 4];
        let names = index4_local(&[b"TestCID".to_vec()]);
        // Standard strings >= 391: Registry/Ordering SIDs 391, 392.
        let strings = index4_local(&[b"Adobe".to_vec(), b"Identity".to_vec()]);
        // Charset format 0 for 3 non-.notdef glyphs (CIDs 1, 2, 3).
        let charset = vec![0, 0, 1, 0, 2, 0, 3];
        // FDSelect format 3: 2 ranges: [0..2) -> 0, [2..4) -> 1, sentinel 4.
        let fdselect = vec![3, 0, 2, 0, 0, 0, 0, 2, 1, 0, 4];

        // Compute Top DICT size: ROS (12 + 30) = 5+5+1+2 = 13, charset (6), charstrings (6),
        // fdarray (7), fdselect (7) -> total 39 bytes.
        let top_len = 13 + 6 + 6 + 7 + 7;
        let top_idx_len = 2 + 1 + 8 + top_len;
        let charset_at = header.len() + names.len() + top_idx_len + strings.len() + gsubrs.len();
        let fdselect_at = charset_at + charset.len();
        let cs_at = fdselect_at + fdselect.len();
        let priv0 = vec![29, 0, 0, 0, 6, 19]; // Subrs offset = 6
        let priv1 = vec![29, 0, 0, 0, 6, 19];
        // FontDict: Private (size, offset) -> int5(size) + int5(off) + op 18 = 11 bytes each.
        let fd_len = 11usize;
        let fdarray_idx_len = 2 + 1 + 12 + fd_len * 2;
        let fdarray_at = cs_at + cs_idx.len();
        let priv0_at = fdarray_at + fdarray_idx_len;
        let priv1_at = priv0_at + priv0.len() + lsubr0.len();

        let make_fd = |psize: i32, poff: i32| -> Vec<u8> {
            let mut v = Vec::with_capacity(fd_len);
            v.extend(int5(psize));
            v.extend(int5(poff));
            v.push(18);
            v
        };
        let fdarray = index4_local(&[
            make_fd(priv0.len() as i32, priv0_at as i32),
            make_fd(priv1.len() as i32, priv1_at as i32),
        ]);
        assert_eq!(fdarray.len(), fdarray_idx_len);

        let mut top = Vec::with_capacity(top_len);
        top.extend(int5(391));
        top.extend(int5(392));
        top.push(139);
        top.extend([12, 30]); // ROS
        top.extend(int5(charset_at as i32));
        top.push(15); // charset
        top.extend(int5(cs_at as i32));
        top.push(17); // CharStrings
        top.extend(int5(fdarray_at as i32));
        top.extend([12, 36]); // FDArray
        top.extend(int5(fdselect_at as i32));
        top.extend([12, 37]); // FDSelect
        assert_eq!(top.len(), top_len);

        let mut cff = Vec::new();
        cff.extend(header);
        cff.extend(names);
        cff.extend(index4_local(&[top]));
        cff.extend(strings);
        cff.extend(gsubrs);
        cff.extend(charset);
        cff.extend(fdselect);
        cff.extend(cs_idx);
        cff.extend(fdarray);
        cff.extend(priv0);
        cff.extend(lsubr0);
        cff.extend(priv1);
        cff.extend(lsubr1);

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
                h[34..36].copy_from_slice(&4u16.to_be_bytes());
                h
            }),
            (b"hmtx", vec![0u8; 16]),
            (b"maxp", {
                let mut m = vec![0u8; 6];
                m[0..4].copy_from_slice(&0x0000_5000u32.to_be_bytes());
                m[4..6].copy_from_slice(&4u16.to_be_bytes());
                m
            }),
        ];
        tables.sort_by_key(|(t, _)| *t);
        let table_refs: Vec<(Tag, &[u8])> = tables
            .iter()
            .map(|(t, b)| (Tag::new(t), b.as_slice()))
            .collect();
        let sfnt = sofel_write::build_sfnt(&table_refs).unwrap();
        let font = Font::new(&sfnt, 0).unwrap();
        let prep = crate::Prepared::new(&font);

        for flags in [Flags::DEFAULT, Flags::RETAIN_GIDS] {
            let inp = crate::Input::new()
                .map_set(crate::SetKind::Glyphs, |s| {
                    s.add(1);
                    s.add(2);
                })
                .with_flags(flags);
            let unprep = crate::subset(&font, &inp).unwrap();
            let preped = Plan::with_prepared(&font, &prep, &inp)
                .unwrap()
                .execute(&font)
                .unwrap();
            assert_eq!(unprep, preped, "flags={flags:?}");
        }
    }
}
