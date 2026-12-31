//! Ownership of immutable native size preparations (root ADR 0144) and
//! bounded keyed glyph slot caches (root ADR 0422, root ADR 0428, root ADR 0442).

use alloc::{boxed::Box, sync::Arc, vec::Vec};
use core::cell::UnsafeCell;
use core::fmt;
use core::marker::PhantomData;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use super::{
    CBox, HintTarget, OutlineError, OutlineInfo, Point, PostScriptHintProperties, Scratch, tt_hint,
};

type NativeSizeKey = (u16, HintTarget, u8);
pub(super) type NativePreparation = Result<(Arc<tt_hint::Interpreter>, usize), OutlineError>;

#[derive(Clone)]
struct NativeSize {
    key: NativeSizeKey,
    preparation: NativePreparation,
}

impl fmt::Debug for NativeSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeSize")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// Retains the first two distinct configurations used by an outline view.
#[derive(Debug)]
pub(super) struct NativeSizeCache([NativeSizeSlot; 2]);

impl NativeSizeCache {
    pub(super) const fn new() -> Self {
        Self([NativeSizeSlot::new(), NativeSizeSlot::new()])
    }

    pub(super) fn get_or_prepare(
        &self,
        key: NativeSizeKey,
        prepare: impl Fn() -> NativePreparation,
    ) -> NativePreparation {
        for slot in &self.0 {
            let size = slot.get_or_init(|| NativeSize {
                key,
                preparation: prepare(),
            });
            if size.key == key {
                return size.preparation.clone();
            }
        }
        prepare()
    }
}

impl Clone for NativeSizeCache {
    fn clone(&self) -> Self {
        let [first, second] = &self.0;
        // Seeing a populated second slot implies the first is already
        // published. Read in that order to keep that invariant in the clone.
        let second = second.clone();
        Self([first.clone(), second])
    }
}

/// Owns the published value and never replaces it until exclusive drop.
pub(super) struct OnceBoxSlot<T> {
    value: AtomicPtr<T>,
    // Match the owned value's auto traits, since AtomicPtr alone does not.
    owns: PhantomData<Box<T>>,
}

type NativeSizeSlot = OnceBoxSlot<NativeSize>;
pub(super) type PreparedLocationSlot<'data> = OnceBoxSlot<sofel_font::var::Location<'data>>;
pub(super) type CffAccelSlot<'data> = OnceBoxSlot<Arc<sofel_font::CffAccel<'data>>>;

pub(super) const NATIVE_BUCKETS: usize = 4096;
pub(super) const NATIVE_WAYS: usize = 4;
#[cfg(test)]
pub(super) const NATIVE_SLOTS: usize = NATIVE_BUCKETS * NATIVE_WAYS;
pub(super) const PT_ARENA_CAP: usize = 332_000;
pub(super) const END_ARENA_CAP: usize = 100_000;
pub(super) const NATIVE_SLOT_MAX_BYTES: usize = 4096;
#[cfg(test)]
pub(super) const NATIVE_CACHE_MAX_BYTES: usize = 4 * 1024 * 1024;

pub(super) const AUTOHINT_BUCKETS: usize = 4096;
pub(super) const AUTOHINT_WAYS: usize = 8;
#[cfg(test)]
pub(super) const AUTOHINT_SLOTS: usize = AUTOHINT_BUCKETS * AUTOHINT_WAYS;
pub(super) const AUTOHINT_PAYLOAD_ARENA_CAP: usize = 3_120_000;
pub(super) const AUTOHINT_SLOT_MAX_BYTES: usize = 4096;
pub(super) const AUTOHINT_MAX_PAYLOAD: usize =
    AUTOHINT_SLOT_MAX_BYTES - core::mem::size_of::<AutoHintSlotEntry>();
#[cfg(test)]
pub(super) const AUTOHINT_CACHE_MAX_BYTES: usize = 4 * 1024 * 1024;

pub(super) type NativeSlotKey = (u32, u16, HintTarget, u8);

#[derive(Clone, Copy)]
pub(super) struct AutoHintSlotKey {
    pub(super) glyph: u32,
    pub(super) ppem: u16,
    pub(super) target: HintTarget,
    pub(super) config_tag: u64,
}

pub(super) struct SlotData<'a> {
    pub(super) points: &'a [Point],
    pub(super) tags: &'a [u8],
    pub(super) ends: &'a [usize],
    pub(super) phantoms: [Point; 4],
    pub(super) info: OutlineInfo,
    pub(super) advance: i32,
}

pub(super) struct NativeSlotData<'a> {
    pub(super) points: &'a [Point],
    pub(super) tags: &'a [u8],
    pub(super) ends: &'a [usize],
    pub(super) phantoms: [Point; 4],
    pub(super) info: OutlineInfo,
    pub(super) advance: i32,
}

impl<'a> From<NativeSlotData<'a>> for SlotData<'a> {
    fn from(data: NativeSlotData<'a>) -> Self {
        Self {
            points: data.points,
            tags: data.tags,
            ends: data.ends,
            phantoms: data.phantoms,
            info: data.info,
            advance: data.advance,
        }
    }
}

pub(super) struct AutoHintSlotData<'a> {
    pub(super) points: &'a [Point],
    pub(super) tags: &'a [u8],
    pub(super) ends: &'a [usize],
    pub(super) info: OutlineInfo,
    pub(super) advance: i32,
}

impl<'a> From<AutoHintSlotData<'a>> for SlotData<'a> {
    fn from(data: AutoHintSlotData<'a>) -> Self {
        Self {
            points: data.points,
            tags: data.tags,
            ends: data.ends,
            phantoms: [Point::default(); 4],
            info: data.info,
            advance: data.advance,
        }
    }
}

pub(super) trait SlotRecord: Copy + Sized {
    type Key: Copy;
    const EMPTY: Self;
    const BUCKETS: usize;
    #[cfg(test)]
    const WAYS: usize;
    const PT_CAP: usize;
    const END_CAP: usize;
    const SLOT_MAX_BYTES: usize;
    const EXTRA_POINTS: usize;
    fn bucket_index(key: Self::Key) -> usize;
    fn matches(&self, key: Self::Key) -> bool;
    fn is_empty(&self) -> bool;
    fn pt_offset(&self) -> u64;
    fn end_offset(&self) -> u64;
    fn clear_entry(&mut self);
    fn counts(&self) -> (usize, usize);
    fn info_advance(&self) -> (OutlineInfo, i32);
    fn build(
        key: Self::Key,
        pt_offset: u64,
        end_offset: u64,
        n_points: u16,
        n_contours: u16,
        info: OutlineInfo,
        advance: i32,
    ) -> Self;
}

pub(super) trait SlotCacheTable: Sized {
    type Key: Copy;
    fn try_new_table(simulate_alloc_failure: bool) -> Option<Self>;
    fn lookup_into(&self, key: Self::Key, scratch: &mut Scratch) -> Option<(OutlineInfo, i32)>;
    fn store(&self, key: Self::Key, data: SlotData<'_>);
}

#[derive(Clone, Copy)]
pub(super) struct SlotEntry {
    key: u64,
    pt_offset: u64,
    end_offset: u64,
    cbox: CBox,
    advance: i32,
    n_points: u16,
    n_contours: u16,
    overlap: bool,
}

impl SlotRecord for SlotEntry {
    type Key = NativeSlotKey;
    const EMPTY: Self = Self {
        key: 0,
        pt_offset: u64::MAX,
        end_offset: 0,
        cbox: CBox {
            x_min: 0,
            y_min: 0,
            x_max: 0,
            y_max: 0,
        },
        advance: 0,
        n_points: 0,
        n_contours: 0,
        overlap: false,
    };
    const BUCKETS: usize = NATIVE_BUCKETS;
    #[cfg(test)]
    const WAYS: usize = NATIVE_WAYS;
    const PT_CAP: usize = PT_ARENA_CAP;
    const END_CAP: usize = END_ARENA_CAP;
    const SLOT_MAX_BYTES: usize = NATIVE_SLOT_MAX_BYTES;
    const EXTRA_POINTS: usize = 4;

    fn bucket_index((glyph, ppem, target, version): Self::Key) -> usize {
        hash_bucket(pack_key(glyph, ppem, target, version))
    }

    fn matches(&self, (glyph, ppem, target, version): Self::Key) -> bool {
        self.key == pack_key(glyph, ppem, target, version)
    }

    fn is_empty(&self) -> bool {
        self.pt_offset == u64::MAX
    }

    fn pt_offset(&self) -> u64 {
        self.pt_offset
    }

    fn end_offset(&self) -> u64 {
        self.end_offset
    }

    fn clear_entry(&mut self) {
        self.pt_offset = u64::MAX;
    }

    fn counts(&self) -> (usize, usize) {
        (usize::from(self.n_points), usize::from(self.n_contours))
    }

    fn info_advance(&self) -> (OutlineInfo, i32) {
        (
            OutlineInfo {
                overlap: self.overlap,
                cbox: self.cbox,
            },
            self.advance,
        )
    }

    fn build(
        (glyph, ppem, target, version): Self::Key,
        pt_offset: u64,
        end_offset: u64,
        n_points: u16,
        n_contours: u16,
        info: OutlineInfo,
        advance: i32,
    ) -> Self {
        Self {
            key: pack_key(glyph, ppem, target, version),
            pt_offset,
            end_offset,
            cbox: info.cbox,
            advance,
            n_points,
            n_contours,
            overlap: info.overlap,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct AutoHintSlotEntry {
    config_tag: u64,
    payload_offset: u64, // u64::MAX = empty
    glyph: u32,
    advance: i32,
    ppem: u16,
    n_points: u16,
    n_contours: u16,
    // bits 0..12: payload_len.saturating_sub(1) (when n_points > 0), bits 12..15: target (0..=4), bit 15: overlap
    packed: u16,
}

impl AutoHintSlotEntry {
    const EMPTY: Self = Self {
        config_tag: 0,
        payload_offset: u64::MAX,
        glyph: 0,
        advance: 0,
        ppem: 0,
        n_points: 0,
        n_contours: 0,
        packed: 0,
    };

    fn bucket_index(key: AutoHintSlotKey) -> usize {
        let packed = u64::from(key.glyph)
            | (u64::from(key.ppem) << 32)
            | (u64::from(target_byte(key.target)) << 48);
        hash_bucket_with(packed ^ key.config_tag, AUTOHINT_BUCKETS)
    }

    fn matches(&self, key: AutoHintSlotKey) -> bool {
        self.glyph == key.glyph
            && self.ppem == key.ppem
            && ((self.packed >> 12) & 0x07) == u16::from(target_byte(key.target))
            && self.config_tag == key.config_tag
    }

    const fn is_empty(&self) -> bool {
        self.payload_offset == u64::MAX
    }

    fn clear_entry(&mut self) {
        self.payload_offset = u64::MAX;
    }

    const fn payload_len(&self) -> usize {
        if self.n_points == 0 {
            0
        } else {
            ((self.packed & 0x0FFF) as usize).saturating_add(1)
        }
    }

    const fn overlap(&self) -> bool {
        (self.packed >> 15) != 0
    }

    fn build(
        key: AutoHintSlotKey,
        payload_offset: u64,
        payload_len: usize,
        n_points: u16,
        n_contours: u16,
        overlap: bool,
        advance: i32,
    ) -> Option<Self> {
        let len_bits = if n_points == 0 {
            0u16
        } else {
            let enc = payload_len.checked_sub(1)?;
            if enc > 0x0FFF {
                return None;
            }
            u16::try_from(enc).ok()?
        };
        let target_bits = u16::from(target_byte(key.target) & 0x07) << 12;
        let overlap_bit = if overlap { 1u16 << 15 } else { 0u16 };
        Some(Self {
            config_tag: key.config_tag,
            payload_offset,
            glyph: key.glyph,
            advance,
            ppem: key.ppem,
            n_points,
            n_contours,
            packed: len_bits | target_bits | overlap_bit,
        })
    }
}

struct AutoHintCacheInner {
    buckets: Box<[[AutoHintSlotEntry; AUTOHINT_WAYS]]>,
    payload_arena: Box<[u8]>,
    payload_head: u64,
}

/// Compact 4,096 × 8-way hashed slot table with delta-encoded byte ring arena (<= 4 MiB, root ADR 0442).
pub(super) struct AutoHintRingCache {
    locked: AtomicBool,
    inner: UnsafeCell<AutoHintCacheInner>,
}

// SAFETY: `inner` is only accessed while `locked` is exclusively held.
unsafe impl Sync for AutoHintRingCache {}
// SAFETY: `AutoHintCacheInner` contains only owned allocations of `Send` types.
unsafe impl Send for AutoHintRingCache {}

impl fmt::Debug for AutoHintRingCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AutoHintRingCache").finish_non_exhaustive()
    }
}

#[inline]
fn encode_delta(delta: i32, dst: &mut [u8], pos: usize) -> Option<(u8, usize)> {
    if delta == 0 {
        Some((0, 0))
    } else if let Ok(v) = i8::try_from(delta) {
        *dst.get_mut(pos)? = v.to_le_bytes()[0];
        Some((1, 1))
    } else if let Ok(v) = i16::try_from(delta) {
        let bytes = v.to_le_bytes();
        dst.get_mut(pos..pos.checked_add(2)?)?
            .copy_from_slice(&bytes);
        Some((2, 2))
    } else {
        let bytes = delta.to_le_bytes();
        dst.get_mut(pos..pos.checked_add(4)?)?
            .copy_from_slice(&bytes);
        Some((3, 4))
    }
}

fn encode_autohint_payload(
    points: &[Point],
    tags: &[u8],
    ends: &[usize],
    buf: &mut [u8; AUTOHINT_MAX_PAYLOAD],
) -> Option<usize> {
    if points.len() != tags.len() {
        return None;
    }
    if points.is_empty() {
        return if ends.is_empty() { Some(0) } else { None };
    }
    let last_pt = points.len().checked_sub(1)?;
    if ends.is_empty() || *ends.last()? != last_pt {
        return None;
    }
    let mut end_idx = 0usize;
    let mut next_end = *ends.first()?;
    let mut prev_x = 0i32;
    let mut prev_y = 0i32;
    let mut pos = 0usize;
    for (idx, (pt, &tag)) in points.iter().zip(tags.iter()).enumerate() {
        if tag > 3 {
            return None;
        }
        let is_end = if idx == next_end {
            end_idx = end_idx.saturating_add(1);
            if let Some(&nxt) = ends.get(end_idx) {
                if nxt <= next_end {
                    return None;
                }
                next_end = nxt;
            }
            true
        } else {
            false
        };
        let dx = pt.x.wrapping_sub(prev_x);
        let dy = pt.y.wrapping_sub(prev_y);
        prev_x = pt.x;
        prev_y = pt.y;

        let flag_pos = pos;
        let after_flag = flag_pos.checked_add(1)?;
        let (dx_kind, dx_len) = encode_delta(dx, buf, after_flag)?;
        let after_dx = after_flag.checked_add(dx_len)?;
        let (dy_kind, dy_len) = encode_delta(dy, buf, after_dx)?;
        let flag = (tag & 3) | if is_end { 4 } else { 0 } | (dx_kind << 3) | (dy_kind << 5);
        *buf.get_mut(flag_pos)? = flag;
        pos = after_dx.checked_add(dy_len)?;
    }
    if end_idx != ends.len() {
        return None;
    }
    Some(pos)
}

impl SlotCacheTable for AutoHintRingCache {
    type Key = AutoHintSlotKey;

    fn try_new_table(simulate_alloc_failure: bool) -> Option<Self> {
        Self::try_new(simulate_alloc_failure)
    }

    fn lookup_into(&self, key: Self::Key, scratch: &mut Scratch) -> Option<(OutlineInfo, i32)> {
        self.lookup_into(key, scratch)
    }

    fn store(&self, key: Self::Key, data: SlotData<'_>) {
        self.store(key, data);
    }
}

impl AutoHintRingCache {
    pub(super) fn try_new(simulate_alloc_failure: bool) -> Option<Self> {
        let buckets = try_alloc_slice(
            AUTOHINT_BUCKETS,
            [AutoHintSlotEntry::EMPTY; AUTOHINT_WAYS],
            simulate_alloc_failure,
        )?;
        let payload_arena =
            try_alloc_slice(AUTOHINT_PAYLOAD_ARENA_CAP, 0u8, simulate_alloc_failure)?;
        Some(Self {
            locked: AtomicBool::new(false),
            inner: UnsafeCell::new(AutoHintCacheInner {
                buckets,
                payload_arena,
                payload_head: 0,
            }),
        })
    }

    fn lock(&self) -> SpinGuard<'_> {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
        SpinGuard {
            locked: &self.locked,
        }
    }

    pub(super) fn lookup_into(
        &self,
        key: AutoHintSlotKey,
        scratch: &mut Scratch,
    ) -> Option<(OutlineInfo, i32)> {
        let bucket_idx = AutoHintSlotEntry::bucket_index(key);
        let cap = u64::try_from(AUTOHINT_PAYLOAD_ARENA_CAP).ok()?;

        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &mut *self.inner.get() };
        let bucket = inner.buckets.get_mut(bucket_idx)?;
        let mut found = None;
        for (way_idx, entry) in bucket.iter().enumerate() {
            if !entry.is_empty() && entry.matches(key) {
                found = Some((way_idx, *entry));
                break;
            }
        }
        let (way_idx, entry) = found?;
        let live = inner
            .payload_head
            .checked_sub(entry.payload_offset)
            .is_some_and(|delta| delta <= cap);
        if !live {
            if let Some(slot) = bucket.get_mut(way_idx) {
                slot.clear_entry();
            }
            return None;
        }

        let n_points = usize::from(entry.n_points);
        let n_contours = usize::from(entry.n_contours);
        let payload_len = entry.payload_len();
        let payload = if n_points == 0 {
            &[][..]
        } else {
            let start = usize::try_from(entry.payload_offset.checked_rem(cap)?).ok()?;
            let end = start.checked_add(payload_len)?;
            inner.payload_arena.get(start..end)?
        };
        let cbox = scratch.restore_autohint_compact(n_points, n_contours, payload)?;
        Some((
            OutlineInfo {
                overlap: entry.overlap(),
                cbox,
            },
            entry.advance,
        ))
    }

    pub(super) fn store<'a>(&self, key: AutoHintSlotKey, data: impl Into<SlotData<'a>>) {
        self.store_inner(key, data.into(), false);
    }

    fn store_inner<'a>(
        &self,
        key: AutoHintSlotKey,
        data: impl Into<SlotData<'a>>,
        simulate_alloc_failure: bool,
    ) {
        let data = data.into();
        if simulate_alloc_failure {
            return;
        }
        let Ok(n_points) = u16::try_from(data.points.len()) else {
            return;
        };
        let Ok(n_contours) = u16::try_from(data.ends.len()) else {
            return;
        };
        let mut encoded = [0u8; AUTOHINT_MAX_PAYLOAD];
        let Some(payload_len) =
            encode_autohint_payload(data.points, data.tags, data.ends, &mut encoded)
        else {
            return;
        };
        let Some(payload_slice) = encoded.get(..payload_len) else {
            return;
        };
        let bucket_idx = AutoHintSlotEntry::bucket_index(key);
        let Ok(cap) = u64::try_from(AUTOHINT_PAYLOAD_ARENA_CAP) else {
            return;
        };

        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &mut *self.inner.get() };

        let payload_offset = if payload_len == 0 {
            inner.payload_head
        } else {
            let pos =
                usize::try_from(inner.payload_head.checked_rem(cap).unwrap_or(0)).unwrap_or(0);
            let (phys, offset) = if pos.saturating_add(payload_len) > AUTOHINT_PAYLOAD_ARENA_CAP {
                let skip =
                    u64::try_from(AUTOHINT_PAYLOAD_ARENA_CAP.saturating_sub(pos)).unwrap_or(0);
                (0usize, inner.payload_head.saturating_add(skip))
            } else {
                (pos, inner.payload_head)
            };
            let Some(phys_end) = phys.checked_add(payload_len) else {
                return;
            };
            let Some(dst) = inner.payload_arena.get_mut(phys..phys_end) else {
                return;
            };
            dst.copy_from_slice(payload_slice);
            inner.payload_head = offset.saturating_add(u64::try_from(payload_len).unwrap_or(0));
            offset
        };

        let Some(built) = AutoHintSlotEntry::build(
            key,
            payload_offset,
            payload_len,
            n_points,
            n_contours,
            data.info.overlap,
            data.advance,
        ) else {
            return;
        };

        let Some(bucket) = inner.buckets.get_mut(bucket_idx) else {
            return;
        };
        let mut victim_idx = 0usize;
        let mut found_victim = false;
        for (idx, entry) in bucket.iter().enumerate() {
            if !entry.is_empty() && entry.matches(key) {
                victim_idx = idx;
                found_victim = true;
                break;
            }
        }
        if !found_victim {
            for (idx, entry) in bucket.iter().enumerate() {
                let expired = entry.is_empty()
                    || inner
                        .payload_head
                        .checked_sub(entry.payload_offset)
                        .is_none_or(|delta| delta > cap);
                if expired {
                    victim_idx = idx;
                    found_victim = true;
                    break;
                }
            }
        }
        if !found_victim {
            let mut oldest = u64::MAX;
            for (idx, entry) in bucket.iter().enumerate() {
                if entry.payload_offset < oldest {
                    oldest = entry.payload_offset;
                    victim_idx = idx;
                }
            }
        }

        if let Some(slot) = bucket.get_mut(victim_idx) {
            *slot = built;
        }
    }

    #[cfg(test)]
    pub(super) fn stats(&self) -> (usize, usize) {
        let cap = u64::try_from(AUTOHINT_PAYLOAD_ARENA_CAP).unwrap_or(0);
        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &*self.inner.get() };
        let mut entries = 0usize;
        for bucket in inner.buckets.iter() {
            for entry in bucket {
                let live = !entry.is_empty()
                    && inner
                        .payload_head
                        .checked_sub(entry.payload_offset)
                        .is_some_and(|delta| delta <= cap);
                if live {
                    entries = entries.saturating_add(1);
                }
            }
        }
        let allocated_bytes = core::mem::size_of::<Self>()
            .saturating_add(
                AUTOHINT_BUCKETS
                    .saturating_mul(AUTOHINT_WAYS)
                    .saturating_mul(core::mem::size_of::<AutoHintSlotEntry>()),
            )
            .saturating_add(AUTOHINT_PAYLOAD_ARENA_CAP);
        (entries, allocated_bytes)
    }
}

/// One-word lazy reference to a shared bounded slot cache (root ADR 0422, root ADR 0428).
///
/// Encoding in `state`:
/// - `null` (0): no eligible load seen yet on this `Outlines`.
/// - `without_provenance_mut(1)`: first eligible load seen; table not yet allocated.
/// - aligned pointer (`addr > 1`): owned `Arc::into_raw` pointer to `T`.
pub(super) struct LazySlotCache<T> {
    state: AtomicPtr<T>,
}

pub(super) type NativeHintedSlotCache = LazySlotCache<NativeHintedCache>;
pub(super) type AutoHintSlotCache = LazySlotCache<AutoHintedCache>;
pub(super) type NativeHintedCache = RingSlotCache<SlotEntry>;
pub(super) type AutoHintedCache = AutoHintRingCache;

const _: () = {
    assert!(core::mem::size_of::<NativeHintedSlotCache>() == core::mem::size_of::<usize>());
    assert!(core::mem::size_of::<AutoHintSlotCache>() == core::mem::size_of::<usize>());
    assert!(core::mem::align_of::<NativeHintedCache>() >= 4);
    assert!(core::mem::align_of::<AutoHintedCache>() >= 4);
};

impl<T: SlotCacheTable> LazySlotCache<T> {
    pub(super) const fn new() -> Self {
        Self {
            state: AtomicPtr::new(ptr::null_mut()),
        }
    }

    #[inline]
    fn cache_ref(&self) -> Option<&T> {
        let ptr = self.state.load(Ordering::Acquire);
        if ptr.addr() <= 1 {
            return None;
        }
        // SAFETY: Any pointer with address > 1 was installed from `Arc::into_raw`
        // and stays valid until `Drop::drop` with exclusive `&mut self`.
        Some(unsafe { &*ptr })
    }

    #[cfg(test)]
    pub(super) fn get(&self) -> Option<&T> {
        self.cache_ref()
    }

    pub(super) fn lookup_into(
        &self,
        key: T::Key,
        scratch: &mut Scratch,
    ) -> Option<(OutlineInfo, i32)> {
        self.cache_ref()
            .and_then(|cache| cache.lookup_into(key, scratch))
    }

    pub(super) fn store_after_first_load<'a>(&self, key: T::Key, data: impl Into<SlotData<'a>>) {
        let ptr = self.state.load(Ordering::Acquire);
        if ptr.is_null() {
            let _ = self.state.compare_exchange(
                ptr::null_mut(),
                ptr::without_provenance_mut(1),
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
            return;
        }
        let data = data.into();
        if ptr.addr() == 1 {
            self.init_and_store(key, data);
            return;
        }
        // SAFETY: `ptr.addr() > 1` means `ptr` came from `Arc::into_raw`
        // and stays valid for the lifetime of `&self`.
        let cache = unsafe { &*ptr };
        cache.store(key, data);
    }

    #[cold]
    #[inline(never)]
    fn init_and_store(&self, key: T::Key, data: SlotData<'_>) {
        let Some(cache) = T::try_new_table(false) else {
            return;
        };
        let raw = Arc::into_raw(Arc::new(cache)).cast_mut();
        let published = match self.state.compare_exchange(
            ptr::without_provenance_mut(1),
            raw,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => raw,
            Err(existing) => {
                // SAFETY: `raw` came from `Arc::into_raw` and CAS failed to install it.
                drop(unsafe { Arc::from_raw(raw) });
                existing
            }
        };
        if published.addr() > 1 {
            // SAFETY: `published` was installed via `Arc::into_raw` and stays valid for `&self`.
            let cache = unsafe { &*published };
            cache.store(key, data);
        }
    }
}

impl<T> LazySlotCache<T> {
    #[cold]
    #[inline(never)]
    unsafe fn drop_cache(ptr: *mut T) {
        // SAFETY: Caller guarantees `ptr` came from `Arc::into_raw` with an owned strong ref.
        drop(unsafe { Arc::from_raw(ptr) });
    }
}

impl<T: SlotCacheTable> Clone for LazySlotCache<T> {
    fn clone(&self) -> Self {
        let ptr = self.state.load(Ordering::Acquire);
        let cloned = if ptr.addr() <= 1 {
            ptr::null_mut()
        } else {
            // SAFETY: `ptr.addr() > 1` guarantees `ptr` came from `Arc::into_raw`
            // and remains alive during `&self`.
            unsafe { Arc::increment_strong_count(ptr) };
            ptr
        };
        Self {
            state: AtomicPtr::new(cloned),
        }
    }
}

impl<T> Drop for LazySlotCache<T> {
    fn drop(&mut self) {
        let ptr = *self.state.get_mut();
        if ptr.addr() > 1 {
            // SAFETY: Exclusive `&mut self` drops the single owned strong reference in `self.state`.
            unsafe { Self::drop_cache(ptr) };
        }
    }
}

impl<T: SlotCacheTable> fmt::Debug for LazySlotCache<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("LazySlotCache")
            .field(&self.cache_ref().is_some())
            .finish()
    }
}

struct CacheInner<E: SlotRecord> {
    buckets: Box<[[E; NATIVE_WAYS]]>,
    pt_arena: Box<[Point]>,
    tag_arena: Box<[u8]>,
    end_arena: Box<[u16]>,
    pt_head: u64,
    end_head: u64,
}

struct SpinGuard<'a> {
    locked: &'a AtomicBool,
}

impl Drop for SpinGuard<'_> {
    fn drop(&mut self) {
        self.locked.store(false, Ordering::Release);
    }
}

/// Bounded 4-way hashed slot table with preallocated ring arenas (<= 4 MiB).
pub(super) struct RingSlotCache<E: SlotRecord> {
    locked: AtomicBool,
    inner: UnsafeCell<CacheInner<E>>,
}

// SAFETY: `inner` is only accessed while `locked` is exclusively held.
unsafe impl<E: SlotRecord + Send> Sync for RingSlotCache<E> {}
// SAFETY: `CacheInner<E>` contains only owned allocations of `Send` types.
unsafe impl<E: SlotRecord + Send> Send for RingSlotCache<E> {}

impl<E: SlotRecord> fmt::Debug for RingSlotCache<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RingSlotCache").finish_non_exhaustive()
    }
}

const fn target_byte(target: HintTarget) -> u8 {
    match target {
        HintTarget::Normal => 0,
        HintTarget::Light => 1,
        HintTarget::Mono => 2,
        HintTarget::Lcd => 3,
        HintTarget::VerticalLcd => 4,
    }
}

const fn pack_key(glyph: u32, ppem: u16, target: HintTarget, version: u8) -> u64 {
    (glyph as u64)
        | ((ppem as u64) << 32)
        | ((target_byte(target) as u64) << 48)
        | ((version as u64) << 56)
}

const fn mix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

pub(super) const fn autohint_config_tag(
    increase_x_height: u32,
    target: HintTarget,
    autofitter: PostScriptHintProperties,
    fallback_style: u16,
    default_style: u16,
    shaping_serial: u64,
) -> u64 {
    let mut h = mix64(increase_x_height as u64);
    h = mix64(h ^ ((fallback_style as u64) | ((default_style as u64) << 16)));
    h = mix64(h ^ shaping_serial);
    if matches!(target, HintTarget::Light) {
        h = mix64(h ^ (autofitter.no_stem_darkening as u64));
        let [p0, p1, p2, p3, p4, p5, p6, p7] = autofitter.darkening_parameters;
        h = mix64(h ^ (p0.cast_unsigned() as u64));
        h = mix64(h ^ (p1.cast_unsigned() as u64));
        h = mix64(h ^ (p2.cast_unsigned() as u64));
        h = mix64(h ^ (p3.cast_unsigned() as u64));
        h = mix64(h ^ (p4.cast_unsigned() as u64));
        h = mix64(h ^ (p5.cast_unsigned() as u64));
        h = mix64(h ^ (p6.cast_unsigned() as u64));
        h = mix64(h ^ (p7.cast_unsigned() as u64));
    }
    h
}

fn hash_bucket(packed_key: u64) -> usize {
    hash_bucket_with(packed_key, NATIVE_BUCKETS)
}

fn hash_bucket_with(packed_key: u64, buckets: usize) -> usize {
    let x = mix64(packed_key);
    let mask = u64::try_from(buckets.saturating_sub(1)).unwrap_or(0);
    usize::try_from(x & mask).unwrap_or(0)
}

fn try_alloc_slice<T: Clone>(
    len: usize,
    value: T,
    simulate_alloc_failure: bool,
) -> Option<Box<[T]>> {
    if simulate_alloc_failure {
        return None;
    }
    let mut vec = Vec::new();
    if vec.try_reserve_exact(len).is_err() {
        return None;
    }
    vec.resize(len, value);
    Some(vec.into_boxed_slice())
}

impl<E: SlotRecord> SlotCacheTable for RingSlotCache<E> {
    type Key = E::Key;

    fn try_new_table(simulate_alloc_failure: bool) -> Option<Self> {
        Self::try_new(simulate_alloc_failure)
    }

    fn lookup_into(&self, key: Self::Key, scratch: &mut Scratch) -> Option<(OutlineInfo, i32)> {
        self.lookup_into(key, scratch)
    }

    fn store(&self, key: Self::Key, data: SlotData<'_>) {
        self.store(key, data);
    }
}

impl<E: SlotRecord> RingSlotCache<E> {
    pub(super) fn try_new(simulate_alloc_failure: bool) -> Option<Self> {
        let buckets = try_alloc_slice(E::BUCKETS, [E::EMPTY; NATIVE_WAYS], simulate_alloc_failure)?;
        let pt_arena = try_alloc_slice(E::PT_CAP, Point::default(), simulate_alloc_failure)?;
        let tag_arena = try_alloc_slice(E::PT_CAP, 0u8, simulate_alloc_failure)?;
        let end_arena = try_alloc_slice(E::END_CAP, 0u16, simulate_alloc_failure)?;
        Some(Self {
            locked: AtomicBool::new(false),
            inner: UnsafeCell::new(CacheInner {
                buckets,
                pt_arena,
                tag_arena,
                end_arena,
                pt_head: 0,
                end_head: 0,
            }),
        })
    }

    fn lock(&self) -> SpinGuard<'_> {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
        SpinGuard {
            locked: &self.locked,
        }
    }

    pub(super) fn lookup_into(
        &self,
        key: E::Key,
        scratch: &mut Scratch,
    ) -> Option<(OutlineInfo, i32)> {
        let bucket_idx = E::bucket_index(key);
        let pt_cap = u64::try_from(E::PT_CAP).ok()?;
        let end_cap = u64::try_from(E::END_CAP).ok()?;

        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &mut *self.inner.get() };
        let bucket = inner.buckets.get_mut(bucket_idx)?;
        let mut found = None;
        for (way_idx, entry) in bucket.iter().enumerate() {
            if !entry.is_empty() && entry.matches(key) {
                found = Some((way_idx, *entry));
                break;
            }
        }
        let (way_idx, entry) = found?;
        let pt_live = inner
            .pt_head
            .checked_sub(entry.pt_offset())
            .is_some_and(|delta| delta <= pt_cap);
        let end_live = inner
            .end_head
            .checked_sub(entry.end_offset())
            .is_some_and(|delta| delta <= end_cap);
        if !pt_live || !end_live {
            if let Some(slot) = bucket.get_mut(way_idx) {
                slot.clear_entry();
            }
            return None;
        }

        let (n_pts, n_ends) = entry.counts();
        let total_pts = n_pts.checked_add(E::EXTRA_POINTS)?;
        let pt_start = usize::try_from(entry.pt_offset().checked_rem(pt_cap)?).ok()?;
        let pt_end = pt_start.checked_add(total_pts)?;
        let end_start = usize::try_from(entry.end_offset().checked_rem(end_cap)?).ok()?;
        let end_end = end_start.checked_add(n_ends)?;

        let pts_with_phantoms = inner.pt_arena.get(pt_start..pt_end)?;
        let (points, phantom_slice) = pts_with_phantoms.split_at_checked(n_pts)?;
        let phantoms = if E::EXTRA_POINTS == 4 {
            phantom_slice.try_into().ok()?
        } else {
            [Point::default(); 4]
        };
        let tags = inner
            .tag_arena
            .get(pt_start..pt_start.checked_add(n_pts)?)?;
        let ends = inner.end_arena.get(end_start..end_end)?;

        scratch.restore_native_slot(points, tags, ends, phantoms);
        Some(entry.info_advance())
    }

    pub(super) fn store<'a>(&self, key: E::Key, data: impl Into<SlotData<'a>>) {
        self.store_inner(key, data.into(), false);
    }

    fn store_inner<'a>(
        &self,
        key: E::Key,
        data: impl Into<SlotData<'a>>,
        simulate_alloc_failure: bool,
    ) {
        let data = data.into();
        if simulate_alloc_failure || data.points.len() != data.tags.len() {
            return;
        }
        let Ok(n_points) = u16::try_from(data.points.len()) else {
            return;
        };
        let Ok(n_contours) = u16::try_from(data.ends.len()) else {
            return;
        };
        let Some(total_pts) = data.points.len().checked_add(E::EXTRA_POINTS) else {
            return;
        };
        let Some(slot_bytes) = total_pts
            .checked_mul(core::mem::size_of::<Point>().saturating_add(core::mem::size_of::<u8>()))
            .and_then(|size| {
                data.ends
                    .len()
                    .checked_mul(core::mem::size_of::<u16>())
                    .and_then(|end_bytes| size.checked_add(end_bytes))
            })
            .and_then(|size| size.checked_add(core::mem::size_of::<E>()))
        else {
            return;
        };
        if slot_bytes > E::SLOT_MAX_BYTES || total_pts > E::PT_CAP || data.ends.len() > E::END_CAP {
            return;
        }
        for &end in data.ends {
            if u16::try_from(end).is_err() {
                return;
            }
        }

        let bucket_idx = E::bucket_index(key);
        let Ok(pt_cap) = u64::try_from(E::PT_CAP) else {
            return;
        };
        let Ok(end_cap) = u64::try_from(E::END_CAP) else {
            return;
        };

        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &mut *self.inner.get() };

        let pos = usize::try_from(inner.pt_head.checked_rem(pt_cap).unwrap_or(0)).unwrap_or(0);
        let (pt_phys, pt_offset) = if pos.saturating_add(total_pts) > E::PT_CAP {
            let skip = u64::try_from(E::PT_CAP.saturating_sub(pos)).unwrap_or(0);
            (0usize, inner.pt_head.saturating_add(skip))
        } else {
            (pos, inner.pt_head)
        };
        let Some(pt_phys_end) = pt_phys.checked_add(total_pts) else {
            return;
        };

        let epos = usize::try_from(inner.end_head.checked_rem(end_cap).unwrap_or(0)).unwrap_or(0);
        let (end_phys, end_offset) = if epos.saturating_add(data.ends.len()) > E::END_CAP {
            let skip = u64::try_from(E::END_CAP.saturating_sub(epos)).unwrap_or(0);
            (0usize, inner.end_head.saturating_add(skip))
        } else {
            (epos, inner.end_head)
        };
        let Some(end_phys_end) = end_phys.checked_add(data.ends.len()) else {
            return;
        };

        let Some(pt_slice) = inner.pt_arena.get_mut(pt_phys..pt_phys_end) else {
            return;
        };
        let Some((pt_dst, phantom_dst)) = pt_slice.split_at_mut_checked(data.points.len()) else {
            return;
        };
        let Some(tag_dst) = inner
            .tag_arena
            .get_mut(pt_phys..pt_phys.saturating_add(data.tags.len()))
        else {
            return;
        };
        let Some(end_dst) = inner.end_arena.get_mut(end_phys..end_phys_end) else {
            return;
        };

        pt_dst.copy_from_slice(data.points);
        if E::EXTRA_POINTS == 4 {
            phantom_dst.copy_from_slice(&data.phantoms);
        }
        tag_dst.copy_from_slice(data.tags);
        for (dst, &src) in end_dst.iter_mut().zip(data.ends.iter()) {
            *dst = u16::try_from(src).unwrap_or(0);
        }

        inner.pt_head = pt_offset.saturating_add(u64::try_from(total_pts).unwrap_or(0));
        inner.end_head = end_offset.saturating_add(u64::try_from(data.ends.len()).unwrap_or(0));

        let Some(bucket) = inner.buckets.get_mut(bucket_idx) else {
            return;
        };
        let mut victim_idx = 0usize;
        let mut found_victim = false;
        for (idx, entry) in bucket.iter().enumerate() {
            if !entry.is_empty() && entry.matches(key) {
                victim_idx = idx;
                found_victim = true;
                break;
            }
        }
        if !found_victim {
            for (idx, entry) in bucket.iter().enumerate() {
                let expired = entry.is_empty()
                    || inner
                        .pt_head
                        .checked_sub(entry.pt_offset())
                        .is_none_or(|delta| delta > pt_cap)
                    || inner
                        .end_head
                        .checked_sub(entry.end_offset())
                        .is_none_or(|delta| delta > end_cap);
                if expired {
                    victim_idx = idx;
                    found_victim = true;
                    break;
                }
            }
        }
        if !found_victim {
            let mut oldest = u64::MAX;
            for (idx, entry) in bucket.iter().enumerate() {
                if entry.pt_offset() < oldest {
                    oldest = entry.pt_offset();
                    victim_idx = idx;
                }
            }
        }

        if let Some(slot) = bucket.get_mut(victim_idx) {
            *slot = E::build(
                key,
                pt_offset,
                end_offset,
                n_points,
                n_contours,
                data.info,
                data.advance,
            );
        }
    }

    #[cfg(test)]
    pub(super) fn stats(&self) -> (usize, usize) {
        let pt_cap = u64::try_from(E::PT_CAP).unwrap_or(0);
        let end_cap = u64::try_from(E::END_CAP).unwrap_or(0);
        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &*self.inner.get() };
        let mut entries = 0usize;
        for bucket in inner.buckets.iter() {
            for entry in bucket {
                let live = !entry.is_empty()
                    && inner
                        .pt_head
                        .checked_sub(entry.pt_offset())
                        .is_some_and(|delta| delta <= pt_cap)
                    && inner
                        .end_head
                        .checked_sub(entry.end_offset())
                        .is_some_and(|delta| delta <= end_cap);
                if live {
                    entries = entries.saturating_add(1);
                }
            }
        }
        let allocated_bytes = core::mem::size_of::<Self>()
            .saturating_add(
                E::BUCKETS
                    .saturating_mul(E::WAYS)
                    .saturating_mul(core::mem::size_of::<E>()),
            )
            .saturating_add(E::PT_CAP.saturating_mul(
                core::mem::size_of::<Point>().saturating_add(core::mem::size_of::<u8>()),
            ))
            .saturating_add(E::END_CAP.saturating_mul(core::mem::size_of::<u16>()));
        (entries, allocated_bytes)
    }
}

impl<T> OnceBoxSlot<T> {
    pub(super) const fn new() -> Self {
        Self {
            value: AtomicPtr::new(ptr::null_mut()),
            owns: PhantomData,
        }
    }

    fn get(&self) -> Option<&T> {
        let value = self.value.load(Ordering::Acquire);
        // SAFETY: A non-null pointer came from a fully initialized Box and
        // is only freed with exclusive access after this borrow ends.
        unsafe { value.as_ref() }
    }

    pub(super) fn get_or_init(&self, init: impl FnOnce() -> T) -> &T {
        self.get().unwrap_or_else(|| self.publish(init()))
    }

    #[cold]
    fn publish(&self, candidate: T) -> &T {
        let candidate = Box::into_raw(Box::new(candidate));
        let published = match self.value.compare_exchange(
            ptr::null_mut(),
            candidate,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => candidate,
            Err(published) => {
                // SAFETY: This was our Box and the failed CAS never
                // transferred ownership to the slot.
                drop(unsafe { Box::from_raw(candidate) });
                published
            }
        };
        // SAFETY: A successful CAS installed our initialized Box. A failed
        // CAS observed the other initialized Box with Acquire. Either stays
        // allocated until the slot is dropped, beyond this borrow.
        unsafe { &*published }
    }
}

impl<T: Clone> Clone for OnceBoxSlot<T> {
    fn clone(&self) -> Self {
        let value = self.get().map_or(ptr::null_mut(), |value| {
            Box::into_raw(Box::new(value.clone()))
        });
        Self {
            value: AtomicPtr::new(value),
            owns: PhantomData,
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for OnceBoxSlot<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("OnceBoxSlot").field(&self.get()).finish()
    }
}

impl<T> Drop for OnceBoxSlot<T> {
    fn drop(&mut self) {
        let value = *self.value.get_mut();
        if !value.is_null() {
            // SAFETY: Exclusive access ends all borrows of this slot, and
            // a non-null pointer was transferred from exactly one Box.
            drop(unsafe { Box::from_raw(value) });
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use core::ptr;
    #[cfg(not(target_os = "wasi"))]
    use std::sync::Barrier;
    #[cfg(not(target_os = "wasi"))]
    use std::thread;

    use super::{Arc, HintTarget, NativeSize, NativeSizeSlot, tt_hint};
    use crate::Font;

    fn prepare(ppem: u16) -> (Arc<tt_hint::Interpreter>, usize) {
        // A TrueType sfnt with only a version 0.5 maxp table.
        let data = [
            0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0, b'm', b'a', b'x', b'p', 0, 0, 0, 0, 0, 0, 0, 28,
            0, 0, 0, 6, 0, 0, 0x50, 0, 0, 0,
        ];
        let font = Font::for_shaping(&data, 0).unwrap();
        let (vm, limit) = tt_hint::Interpreter::native(
            font.default_instance(),
            ppem,
            HintTarget::Normal,
            40,
            false,
        )
        .unwrap();
        (Arc::new(vm), limit)
    }

    #[test]
    fn adr0144_i2_two_keys_are_reused_and_a_third_is_not_cached() {
        use crate::tt_prepared::NativeSizeCache;

        let cache = NativeSizeCache::new();
        let keys = [
            (12, HintTarget::Normal, 40),
            (12, HintTarget::Light, 40),
            (12, HintTarget::Light, 35),
        ];
        let values = keys.map(|(ppem, _, _)| prepare(ppem));
        let calls = keys.map(|_| core::cell::Cell::new(0usize));

        for index in [0, 1, 0, 1, 2, 0, 2, 1] {
            let key = keys.get(index).copied().unwrap();
            let (expected, limit) = values.get(index).unwrap();
            let calls = calls.get(index).unwrap();
            let (vm, actual_limit) = cache
                .get_or_prepare(key, || {
                    calls.set(calls.get().wrapping_add(1));
                    Ok((Arc::clone(expected), *limit))
                })
                .unwrap();
            assert!(Arc::ptr_eq(&vm, expected));
            assert_eq!(actual_limit, *limit);
        }

        assert_eq!(calls.map(|calls| calls.get()), [1, 1, 2]);
    }

    #[test]
    fn adr0144_i3_publishes_once_and_drops_each_candidate() {
        let slot = NativeSizeSlot::new();
        let (first, first_limit) = prepare(12);
        let (second, second_limit) = prepare(16);
        let contenders = [(12, &first, first_limit), (16, &second, second_limit)];
        let candidate = |(ppem, vm, limit): (u16, &Arc<tt_hint::Interpreter>, usize)| NativeSize {
            key: (ppem, HintTarget::Normal, 40),
            preparation: Ok((Arc::clone(vm), limit)),
        };

        // wasm32-wasip1 has no threads, so the candidates are published in turn there.
        #[cfg(not(target_os = "wasi"))]
        let [left, right] = {
            let ready = Barrier::new(2);
            thread::scope(|scope| {
                let workers = contenders.map(|contender| {
                    let slot = &slot;
                    let ready = &ready;
                    scope.spawn(move || {
                        let candidate = candidate(contender);
                        ready.wait();
                        slot.publish(candidate)
                    })
                });
                workers.map(|worker| worker.join().unwrap())
            })
        };
        #[cfg(target_os = "wasi")]
        let [left, right] = contenders.map(|contender| slot.publish(candidate(contender)));

        assert!(ptr::eq(left, right));
        let (winner, loser) = if left.key.0 == 12 {
            (&first, &second)
        } else {
            (&second, &first)
        };
        assert_eq!(Arc::strong_count(winner), 2);
        assert_eq!(Arc::strong_count(loser), 1);
        drop(slot);
        assert_eq!(Arc::strong_count(&first), 1);
        assert_eq!(Arc::strong_count(&second), 1);
    }

    #[test]
    fn adr0422_i2_i4_cache_budget_and_outlines_size_delta() {
        use super::{
            END_ARENA_CAP, NATIVE_CACHE_MAX_BYTES, NATIVE_SLOTS, NativeHintedCache,
            NativeHintedSlotCache, PT_ARENA_CAP, SlotEntry,
        };
        use crate::{Outlines, Point};

        const {
            assert!(core::mem::size_of::<SlotEntry>() <= 56);
            assert!(
                core::mem::size_of::<NativeHintedCache>()
                    + NATIVE_SLOTS * core::mem::size_of::<SlotEntry>()
                    + PT_ARENA_CAP * (core::mem::size_of::<Point>() + core::mem::size_of::<u8>())
                    + END_ARENA_CAP * core::mem::size_of::<u16>()
                    <= NATIVE_CACHE_MAX_BYTES
            );
        }

        assert_eq!(
            core::mem::size_of::<NativeHintedSlotCache>(),
            core::mem::size_of::<usize>()
        );
        // Ensure Outlines exists and has a valid size.
        assert!(core::mem::size_of::<Outlines<'static, 'static, 'static>>() > 0);
    }

    #[test]
    fn adr0422_i3_i4_collision_evicts_oldest_and_ring_wrap_invalidates() {
        use super::{
            NATIVE_BUCKETS, NATIVE_CACHE_MAX_BYTES, NATIVE_SLOT_MAX_BYTES, NATIVE_WAYS,
            NativeHintedCache, NativeSlotData, PT_ARENA_CAP, hash_bucket, pack_key,
        };
        use crate::{OutlineInfo, Point, Scratch};

        let cache = NativeHintedCache::try_new(false).unwrap();
        let (_, total_bytes) = cache.stats();
        assert!(total_bytes <= NATIVE_CACHE_MAX_BYTES);

        let points = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }];
        let tags = [1u8, 0u8];
        let ends = [1usize];
        let phantoms = [Point::default(); 4];
        let info = OutlineInfo::default();
        let mut scratch = Scratch::default();

        // Find 5 distinct keys that map to the same bucket to force a 4-way collision eviction.
        let base_key = (7u32, 16u16, HintTarget::Normal, 40u8);
        let target_bucket = hash_bucket(pack_key(base_key.0, base_key.1, base_key.2, base_key.3));
        assert!(target_bucket < NATIVE_BUCKETS);

        let mut colliding_keys = alloc::vec![base_key];
        let mut gid = 100u32;
        while colliding_keys.len() <= NATIVE_WAYS {
            if hash_bucket(pack_key(gid, 16, HintTarget::Light, 40)) == target_bucket {
                colliding_keys.push((gid, 16, HintTarget::Light, 40));
            }
            gid = gid.saturating_add(1);
        }

        // Fill all 4 ways of the bucket.
        for (idx, &k) in colliding_keys.iter().take(NATIVE_WAYS).enumerate() {
            cache.store(
                k,
                NativeSlotData {
                    points: &points,
                    tags: &tags,
                    ends: &ends,
                    phantoms,
                    info,
                    advance: i32::try_from(idx).unwrap().saturating_add(100),
                },
            );
        }
        // All 4 entries hit.
        for (idx, &k) in colliding_keys.iter().take(NATIVE_WAYS).enumerate() {
            let hit = cache.lookup_into(k, &mut scratch).unwrap();
            assert_eq!(hit.1, i32::try_from(idx).unwrap().saturating_add(100));
        }

        // Storing the 5th colliding key evicts the oldest entry (index 0) without growing allocations.
        let fifth = colliding_keys.get(NATIVE_WAYS).copied().unwrap();
        cache.store(
            fifth,
            NativeSlotData {
                points: &[Point { x: 99, y: 99 }],
                tags: &[1u8],
                ends: &[0usize],
                phantoms,
                info,
                advance: 999,
            },
        );
        assert!(cache.lookup_into(base_key, &mut scratch).is_none());
        let hit_fifth = cache.lookup_into(fifth, &mut scratch).unwrap();
        assert_eq!(hit_fifth.1, 999);
        assert_eq!(scratch.points(), &[Point { x: 99, y: 99 }]);

        // Oversize glyph (> NATIVE_SLOT_MAX_BYTES) is rejected and falls back.
        let too_many_points =
            (NATIVE_SLOT_MAX_BYTES / core::mem::size_of::<Point>()).saturating_add(1);
        let big_points = alloc::vec![Point { x: 1, y: 1 }; too_many_points];
        let big_tags = alloc::vec![1u8; too_many_points];
        let big_ends = [too_many_points.saturating_sub(1)];
        cache.store(
            (8, 16, HintTarget::Normal, 40),
            NativeSlotData {
                points: &big_points,
                tags: &big_tags,
                ends: &big_ends,
                phantoms,
                info,
                advance: 640,
            },
        );
        assert!(
            cache
                .lookup_into((8, 16, HintTarget::Normal, 40), &mut scratch)
                .is_none()
        );

        // Allocation failure falls back cleanly.
        assert!(NativeHintedCache::try_new(true).is_none());
        cache.store_inner(
            (9, 16, HintTarget::Normal, 40),
            NativeSlotData {
                points: &points,
                tags: &tags,
                ends: &ends,
                phantoms,
                info,
                advance: 640,
            },
            true,
        );
        assert!(
            cache
                .lookup_into((9, 16, HintTarget::Normal, 40), &mut scratch)
                .is_none()
        );

        // Ring arena wrap invalidates overwritten entries safely.
        let chunk_pts = alloc::vec![Point { x: 7, y: 8 }; 300];
        let chunk_tags = alloc::vec![1u8; 300];
        let chunk_ends = [299usize];
        let writes_to_wrap = (PT_ARENA_CAP / 304).saturating_add(5);
        for i in 0..writes_to_wrap {
            let k = (
                u32::try_from(10_000 + i).unwrap(),
                16,
                HintTarget::Normal,
                40,
            );
            cache.store(
                k,
                NativeSlotData {
                    points: &chunk_pts,
                    tags: &chunk_tags,
                    ends: &chunk_ends,
                    phantoms,
                    info,
                    advance: 500,
                },
            );
        }
        // `fifth` was written before the wrap and must now be invalidated (missed).
        assert!(cache.lookup_into(fifth, &mut scratch).is_none());
    }

    #[cfg(not(target_os = "wasi"))]
    #[test]
    fn adr0422_i1_i2_concurrent_store_and_lookup_stay_consistent() {
        use super::{NativeHintedSlotCache, NativeSlotData};
        use crate::{OutlineInfo, Point, Scratch};
        use std::sync::Barrier;
        use std::thread;

        let slot_cache = NativeHintedSlotCache::new();
        let phantoms = [Point::default(); 4];
        let info = OutlineInfo::default();
        let pts_a = [Point { x: 11, y: 22 }];
        let tags_a = [1u8];
        let ends_a = [0usize];

        // Seed 1st and 2nd native loads before spawning workers.
        for _ in 0..2 {
            slot_cache.store_after_first_load(
                (1, 16, HintTarget::Normal, 40),
                NativeSlotData {
                    points: &pts_a,
                    tags: &tags_a,
                    ends: &ends_a,
                    phantoms,
                    info,
                    advance: 100,
                },
            );
        }

        let barrier = Barrier::new(4);
        thread::scope(|scope| {
            for tid in 0..4u32 {
                let cache = slot_cache.clone();
                let barrier = &barrier;
                scope.spawn(move || {
                    let mut scratch = Scratch::default();
                    let pts = [Point {
                        x: i32::try_from(tid).unwrap().saturating_add(10),
                        y: 30,
                    }];
                    barrier.wait();
                    for round in 0..200u32 {
                        let gid = round % 16;
                        let key = (gid, 16, HintTarget::Light, 40);
                        if let Some((_, adv)) = cache.lookup_into(key, &mut scratch) {
                            assert!((200..204).contains(&adv));
                            assert_eq!(scratch.points().len(), 1);
                        } else {
                            cache.store_after_first_load(
                                key,
                                NativeSlotData {
                                    points: &pts,
                                    tags: &tags_a,
                                    ends: &ends_a,
                                    phantoms,
                                    info,
                                    advance: 200i32.saturating_add(i32::try_from(tid).unwrap()),
                                },
                            );
                        }
                    }
                });
            }
        });
    }

    #[test]
    fn adr0428_i2_i4_autohint_cache_budget_and_outlines_size_delta() {
        use super::{
            AUTOHINT_CACHE_MAX_BYTES, AUTOHINT_PAYLOAD_ARENA_CAP, AUTOHINT_SLOTS,
            AutoHintSlotCache, AutoHintSlotEntry, AutoHintedCache,
        };
        use crate::Outlines;

        const {
            assert!(core::mem::size_of::<AutoHintSlotEntry>() <= 56);
            assert!(core::mem::size_of::<AutoHintedCache>() <= 88);
            assert!(
                core::mem::size_of::<AutoHintedCache>()
                    + AUTOHINT_SLOTS * core::mem::size_of::<AutoHintSlotEntry>()
                    + AUTOHINT_PAYLOAD_ARENA_CAP
                    <= AUTOHINT_CACHE_MAX_BYTES
            );
        }

        assert_eq!(
            core::mem::size_of::<AutoHintSlotCache>(),
            core::mem::size_of::<usize>()
        );
        assert!(core::mem::size_of::<Outlines<'static, 'static, 'static>>() > 0);
    }

    #[test]
    fn adr0428_i3_i4_autohint_collision_evicts_oldest_and_ring_wrap_invalidates() {
        use super::{
            AUTOHINT_BUCKETS, AUTOHINT_CACHE_MAX_BYTES, AUTOHINT_PAYLOAD_ARENA_CAP, AUTOHINT_WAYS,
            AutoHintSlotData, AutoHintSlotEntry, AutoHintSlotKey, AutoHintedCache,
        };
        use crate::{OutlineInfo, Point, Scratch};

        let cache = AutoHintedCache::try_new(false).unwrap();
        let (_, total_bytes) = cache.stats();
        assert!(total_bytes <= AUTOHINT_CACHE_MAX_BYTES);

        let points = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }];
        let tags = [1u8, 0u8];
        let ends = [1usize];
        let info = OutlineInfo::default();
        let mut scratch = Scratch::default();

        // Empty (0-point) glyph can be stored and looked up cleanly.
        let empty_key = AutoHintSlotKey {
            glyph: 0,
            ppem: 16,
            target: HintTarget::Normal,
            config_tag: 0,
        };
        cache.store(
            empty_key,
            AutoHintSlotData {
                points: &[],
                tags: &[],
                ends: &[],
                info,
                advance: 320,
            },
        );
        let hit_empty = cache.lookup_into(empty_key, &mut scratch).unwrap();
        assert_eq!(hit_empty.1, 320);
        assert!(scratch.points().is_empty());

        // Find 9 distinct keys that map to the same bucket to force an 8-way collision eviction.
        let base_key = AutoHintSlotKey {
            glyph: 7,
            ppem: 16,
            target: HintTarget::Normal,
            config_tag: 1,
        };
        let target_bucket = AutoHintSlotEntry::bucket_index(base_key);
        assert!(target_bucket < AUTOHINT_BUCKETS);

        let mut colliding_keys = alloc::vec![base_key];
        let mut gid = 100u32;
        while colliding_keys.len() <= AUTOHINT_WAYS {
            let candidate = AutoHintSlotKey {
                glyph: gid,
                ppem: 16,
                target: HintTarget::Light,
                config_tag: 2,
            };
            if AutoHintSlotEntry::bucket_index(candidate) == target_bucket {
                colliding_keys.push(candidate);
            }
            gid = gid.saturating_add(1);
        }

        // Fill all 8 ways of the bucket.
        for (idx, &k) in colliding_keys.iter().take(AUTOHINT_WAYS).enumerate() {
            cache.store(
                k,
                AutoHintSlotData {
                    points: &points,
                    tags: &tags,
                    ends: &ends,
                    info,
                    advance: i32::try_from(idx).unwrap().saturating_add(100),
                },
            );
        }
        // All 8 entries hit.
        for (idx, &k) in colliding_keys.iter().take(AUTOHINT_WAYS).enumerate() {
            let hit = cache.lookup_into(k, &mut scratch).unwrap();
            assert_eq!(hit.1, i32::try_from(idx).unwrap().saturating_add(100));
        }

        // Storing the 9th colliding key evicts the oldest entry (index 0).
        let ninth = colliding_keys.get(AUTOHINT_WAYS).copied().unwrap();
        cache.store(
            ninth,
            AutoHintSlotData {
                points: &[Point { x: 99, y: 99 }],
                tags: &[1u8],
                ends: &[0usize],
                info,
                advance: 999,
            },
        );
        assert!(cache.lookup_into(base_key, &mut scratch).is_none());
        let hit_ninth = cache.lookup_into(ninth, &mut scratch).unwrap();
        assert_eq!(hit_ninth.1, 999);
        assert_eq!(scratch.points(), &[Point { x: 99, y: 99 }]);

        // Oversize glyph (> AUTOHINT_SLOT_MAX_BYTES) is rejected.
        let too_many_points = 500usize;
        let big_points: alloc::vec::Vec<Point> = (0..too_many_points)
            .map(|i| {
                let v = i32::try_from(i).unwrap().saturating_mul(40_000);
                if i % 2 == 0 {
                    Point { x: v, y: v }
                } else {
                    Point { x: -v, y: -v }
                }
            })
            .collect();
        let big_tags = alloc::vec![1u8; too_many_points];
        let big_ends = [too_many_points.saturating_sub(1)];
        let big_key = AutoHintSlotKey {
            glyph: 8,
            ppem: 16,
            target: HintTarget::Normal,
            config_tag: 0,
        };
        cache.store(
            big_key,
            AutoHintSlotData {
                points: &big_points,
                tags: &big_tags,
                ends: &big_ends,
                info,
                advance: 640,
            },
        );
        assert!(cache.lookup_into(big_key, &mut scratch).is_none());

        // Allocation failure falls back cleanly.
        assert!(AutoHintedCache::try_new(true).is_none());
        let oom_key = AutoHintSlotKey {
            glyph: 9,
            ppem: 16,
            target: HintTarget::Normal,
            config_tag: 0,
        };
        cache.store_inner(
            oom_key,
            AutoHintSlotData {
                points: &points,
                tags: &tags,
                ends: &ends,
                info,
                advance: 640,
            },
            true,
        );
        assert!(cache.lookup_into(oom_key, &mut scratch).is_none());

        // Ring arena wrap invalidates overwritten entries safely (~2,700 bytes/entry).
        let chunk_pts: alloc::vec::Vec<Point> = (0..300usize)
            .map(|i| {
                let v = if i % 2 == 0 { 0 } else { 100_000 };
                Point { x: v, y: v }
            })
            .collect();
        let chunk_tags = alloc::vec![1u8; 300];
        let chunk_ends = [299usize];
        let writes_to_wrap = (AUTOHINT_PAYLOAD_ARENA_CAP / 2700).saturating_add(5);
        for i in 0..writes_to_wrap {
            let k = AutoHintSlotKey {
                glyph: u32::try_from(10_000 + i).unwrap(),
                ppem: 16,
                target: HintTarget::Normal,
                config_tag: 0,
            };
            cache.store(
                k,
                AutoHintSlotData {
                    points: &chunk_pts,
                    tags: &chunk_tags,
                    ends: &chunk_ends,
                    info,
                    advance: 500,
                },
            );
        }
        assert!(cache.lookup_into(ninth, &mut scratch).is_none());
        assert!(cache.lookup_into(empty_key, &mut scratch).is_none());
    }

    #[test]
    fn adr0442_i2_compact_autohint_cache_budget() {
        use super::{
            AUTOHINT_BUCKETS, AUTOHINT_CACHE_MAX_BYTES, AUTOHINT_MAX_PAYLOAD,
            AUTOHINT_PAYLOAD_ARENA_CAP, AUTOHINT_SLOT_MAX_BYTES, AUTOHINT_SLOTS, AUTOHINT_WAYS,
            AutoHintSlotCache, AutoHintSlotEntry, AutoHintedCache,
        };
        use crate::Outlines;

        const {
            assert!(AUTOHINT_BUCKETS == 4096);
            assert!(AUTOHINT_WAYS == 8);
            assert!(AUTOHINT_SLOTS == 32_768);
            assert!(AUTOHINT_PAYLOAD_ARENA_CAP == 3_120_000);
            assert!(AUTOHINT_SLOT_MAX_BYTES == 4096);
            assert!(core::mem::size_of::<AutoHintSlotEntry>() == 32);
            assert!(AUTOHINT_MAX_PAYLOAD == 4064);
            #[cfg(target_pointer_width = "64")]
            assert!(core::mem::size_of::<AutoHintedCache>() == 48);
            assert!(core::mem::size_of::<AutoHintedCache>() <= 48);
            assert!(
                core::mem::size_of::<AutoHintedCache>()
                    + AUTOHINT_SLOTS * core::mem::size_of::<AutoHintSlotEntry>()
                    + AUTOHINT_PAYLOAD_ARENA_CAP
                    <= AUTOHINT_CACHE_MAX_BYTES
            );
        }

        let cache = AutoHintedCache::try_new(false).unwrap();
        let (entries, total_bytes) = cache.stats();
        assert_eq!(entries, 0);
        assert!(total_bytes <= AUTOHINT_CACHE_MAX_BYTES);
        assert_eq!(
            core::mem::size_of::<AutoHintSlotCache>(),
            core::mem::size_of::<usize>()
        );
        assert!(core::mem::size_of::<Outlines<'static, 'static, 'static>>() > 0);
    }

    #[test]
    fn adr0442_i1_i4_compact_delta_roundtrip_and_invalid_inputs() {
        use super::{
            AUTOHINT_MAX_PAYLOAD, AutoHintSlotData, AutoHintSlotKey, AutoHintedCache,
            encode_autohint_payload,
        };
        use crate::{CBox, OutlineInfo, Point, Scratch};

        let cache = AutoHintedCache::try_new(false).unwrap();
        let mut scratch = Scratch::default();

        // Exercise every dx/dy encoding kind (0, i8, i16, i32), wrapping across i32::MIN..=i32::MAX,
        // tags 0..=3, and multiple contours.
        let pts = [
            Point { x: 0, y: 0 },       // (0, 0)
            Point { x: 127, y: 0 },     // (i8, 0)
            Point { x: 127, y: -128 },  // (0, i8)
            Point { x: 0, y: -1 },      // (i8, i8)
            Point { x: 32_767, y: -1 }, // (i16, 0)
            Point {
                x: 32_767,
                y: -32_769,
            }, // (0, i16)
            Point {
                x: 32_894,
                y: -32_700,
            }, // (i8, i8)
            Point { x: 200, y: -200 },  // (i16, i16)
            Point {
                x: 200_000,
                y: -200,
            }, // (i32, 0)
            Point {
                x: 200_000,
                y: -200_000,
            }, // (0, i32)
            Point {
                x: 200_010,
                y: -250_000,
            }, // (i8, i16)
            Point {
                x: 190_000,
                y: -249_990,
            }, // (i16, i8)
            Point {
                x: 190_050,
                y: 200_000,
            }, // (i8, i32)
            Point {
                x: -300_000,
                y: 200_010,
            }, // (i32, i8)
            Point {
                x: -299_000,
                y: -400_000,
            }, // (i16, i32)
            Point {
                x: 400_000,
                y: -399_000,
            }, // (i32, i16)
            Point {
                x: i32::MAX,
                y: i32::MIN,
            }, // (i32, i32)
            Point {
                x: i32::MIN,
                y: i32::MAX,
            }, // (i32, i32) wrapping
        ];
        let tags = [0, 1, 2, 3, 1, 0, 2, 1, 3, 0, 1, 2, 1, 0, 2, 3, 1, 2];
        let ends = [3usize, 10, 17];
        let info = OutlineInfo {
            overlap: true,
            cbox: CBox {
                x_min: i32::MIN,
                y_min: i32::MIN,
                x_max: i32::MAX,
                y_max: i32::MAX,
            },
        };
        let key = AutoHintSlotKey {
            glyph: 42,
            ppem: 32,
            target: HintTarget::Lcd,
            config_tag: 0xDEAD_BEEF,
        };
        cache.store(
            key,
            AutoHintSlotData {
                points: &pts,
                tags: &tags,
                ends: &ends,
                info,
                advance: 1234,
            },
        );
        let (got_info, got_adv) = cache.lookup_into(key, &mut scratch).unwrap();
        assert_eq!(got_info, info);
        assert_eq!(got_adv, 1234);
        assert_eq!(scratch.points(), &pts);
        assert_eq!(scratch.point_tags(), &tags);
        assert_eq!(scratch.contour_ends(), &ends);

        // Exact payload cap boundary: 4064 bytes fits, 4065 bytes is rejected.
        let mut buf = [0u8; AUTOHINT_MAX_PAYLOAD];
        let fit_pts = alloc::vec![Point { x: 0, y: 0 }; AUTOHINT_MAX_PAYLOAD];
        let fit_tags = alloc::vec![1u8; AUTOHINT_MAX_PAYLOAD];
        let fit_ends = [AUTOHINT_MAX_PAYLOAD - 1];
        assert_eq!(
            encode_autohint_payload(&fit_pts, &fit_tags, &fit_ends, &mut buf),
            Some(AUTOHINT_MAX_PAYLOAD)
        );
        let fit_key = AutoHintSlotKey {
            glyph: 43,
            ppem: 16,
            target: HintTarget::Normal,
            config_tag: 0,
        };
        cache.store(
            fit_key,
            AutoHintSlotData {
                points: &fit_pts,
                tags: &fit_tags,
                ends: &fit_ends,
                info: OutlineInfo::default(),
                advance: 777,
            },
        );
        assert_eq!(cache.lookup_into(fit_key, &mut scratch).unwrap().1, 777);

        let over_pts = alloc::vec![Point { x: 0, y: 0 }; AUTOHINT_MAX_PAYLOAD + 1];
        let over_tags = alloc::vec![1u8; AUTOHINT_MAX_PAYLOAD + 1];
        let over_ends = [AUTOHINT_MAX_PAYLOAD];
        assert!(encode_autohint_payload(&over_pts, &over_tags, &over_ends, &mut buf).is_none());

        // Malformed inputs are rejected cleanly without storing.
        let bad_cases: &[(&[Point], &[u8], &[usize])] = &[
            (&[Point { x: 1, y: 2 }], &[], &[0]),  // len mismatch
            (&[Point { x: 1, y: 2 }], &[4], &[0]), // tag > 3
            (&[], &[], &[0]),                      // 0 points with non-empty ends
            (&[Point { x: 1, y: 2 }], &[1], &[]),  // non-empty points with empty ends
            (&pts[..4], &tags[..4], &[2, 2, 3]),   // non-strictly-increasing ends
            (&pts[..4], &tags[..4], &[2]),         // ends.last != len - 1
            (&pts[..4], &tags[..4], &[5]),         // out-of-range end
        ];
        for (idx, &(b_pts, b_tags, b_ends)) in bad_cases.iter().enumerate() {
            assert!(
                encode_autohint_payload(b_pts, b_tags, b_ends, &mut buf).is_none(),
                "bad case {idx} should fail encoding"
            );
            let bad_key = AutoHintSlotKey {
                glyph: u32::try_from(1000 + idx).unwrap(),
                ppem: 16,
                target: HintTarget::Normal,
                config_tag: 0,
            };
            cache.store(
                bad_key,
                AutoHintSlotData {
                    points: b_pts,
                    tags: b_tags,
                    ends: b_ends,
                    info: OutlineInfo::default(),
                    advance: 100,
                },
            );
            assert!(cache.lookup_into(bad_key, &mut scratch).is_none());
        }
    }

    #[test]
    fn adr0442_i2_i3_eight_way_eviction_and_ring_wrap() {
        use super::{
            AUTOHINT_BUCKETS, AUTOHINT_PAYLOAD_ARENA_CAP, AUTOHINT_WAYS, AutoHintSlotData,
            AutoHintSlotEntry, AutoHintSlotKey, AutoHintedCache,
        };
        use crate::{OutlineInfo, Point, Scratch};

        let cache = AutoHintedCache::try_new(false).unwrap();
        let mut scratch = Scratch::default();
        let info = OutlineInfo::default();
        let base_key = AutoHintSlotKey {
            glyph: 11,
            ppem: 16,
            target: HintTarget::Normal,
            config_tag: 9,
        };
        let target_bucket = AutoHintSlotEntry::bucket_index(base_key);
        assert!(target_bucket < AUTOHINT_BUCKETS);

        let mut keys = alloc::vec![base_key];
        let mut g = 500u32;
        while keys.len() <= AUTOHINT_WAYS {
            let cand = AutoHintSlotKey {
                glyph: g,
                ppem: 16,
                target: HintTarget::Normal,
                config_tag: 9,
            };
            if AutoHintSlotEntry::bucket_index(cand) == target_bucket {
                keys.push(cand);
            }
            g = g.saturating_add(1);
        }
        assert_eq!(keys.len(), 9);

        for (i, &k) in keys.iter().take(8).enumerate() {
            cache.store(
                k,
                AutoHintSlotData {
                    points: &[Point {
                        x: i32::try_from(i).unwrap(),
                        y: 1,
                    }],
                    tags: &[1],
                    ends: &[0],
                    info,
                    advance: i32::try_from(10 + i).unwrap(),
                },
            );
        }
        for (i, &k) in keys.iter().take(8).enumerate() {
            assert_eq!(
                cache.lookup_into(k, &mut scratch).unwrap().1,
                i32::try_from(10 + i).unwrap()
            );
        }

        // 9th key evicts oldest (keys[0]) while keys[1..8] stay intact.
        let ninth = *keys.get(8).unwrap();
        cache.store(
            ninth,
            AutoHintSlotData {
                points: &[],
                tags: &[],
                ends: &[],
                info,
                advance: 888,
            },
        );
        assert!(
            cache
                .lookup_into(*keys.first().unwrap(), &mut scratch)
                .is_none()
        );
        for &k in keys.get(1..=8).unwrap() {
            assert!(cache.lookup_into(k, &mut scratch).is_some());
        }

        // Wrap past AUTOHINT_PAYLOAD_ARENA_CAP invalidates even 0-point entry `ninth`.
        let wrap_pts: alloc::vec::Vec<Point> = (0..400usize)
            .map(|i| {
                let v = if i % 2 == 0 { 0 } else { 100_000 };
                Point { x: v, y: v }
            })
            .collect();
        let wrap_tags = alloc::vec![1u8; 400];
        let wrap_ends = [399usize];
        let writes = (AUTOHINT_PAYLOAD_ARENA_CAP / 3600).saturating_add(5);
        for i in 0..writes {
            let k = AutoHintSlotKey {
                glyph: u32::try_from(50_000 + i).unwrap(),
                ppem: 16,
                target: HintTarget::Normal,
                config_tag: 1,
            };
            cache.store(
                k,
                AutoHintSlotData {
                    points: &wrap_pts,
                    tags: &wrap_tags,
                    ends: &wrap_ends,
                    info,
                    advance: 500,
                },
            );
        }
        assert!(cache.lookup_into(ninth, &mut scratch).is_none());
        assert!(AutoHintedCache::try_new(true).is_none());
    }

    #[cfg(not(target_os = "wasi"))]
    #[test]
    fn adr0428_i1_i2_concurrent_autohint_store_and_lookup_stay_consistent() {
        use super::{AutoHintSlotCache, AutoHintSlotData, AutoHintSlotKey};
        use crate::{OutlineInfo, Point, Scratch};
        use std::sync::Barrier;
        use std::thread;

        let slot_cache = AutoHintSlotCache::new();
        let info = OutlineInfo::default();
        let pts_a = [Point { x: 11, y: 22 }];
        let tags_a = [1u8];
        let ends_a = [0usize];

        let seed_key = AutoHintSlotKey {
            glyph: 1,
            ppem: 16,
            target: HintTarget::Normal,
            config_tag: 0,
        };
        for _ in 0..2 {
            slot_cache.store_after_first_load(
                seed_key,
                AutoHintSlotData {
                    points: &pts_a,
                    tags: &tags_a,
                    ends: &ends_a,
                    info,
                    advance: 100,
                },
            );
        }

        let barrier = Barrier::new(4);
        thread::scope(|scope| {
            for tid in 0..4u32 {
                let cache = slot_cache.clone();
                let barrier = &barrier;
                scope.spawn(move || {
                    let mut scratch = Scratch::default();
                    let pts = [Point {
                        x: i32::try_from(tid).unwrap().saturating_add(10),
                        y: 30,
                    }];
                    barrier.wait();
                    for round in 0..200u32 {
                        let gid = round % 16;
                        let key = AutoHintSlotKey {
                            glyph: gid,
                            ppem: 16,
                            target: HintTarget::Light,
                            config_tag: 1,
                        };
                        if let Some((_, adv)) = cache.lookup_into(key, &mut scratch) {
                            assert!((200..204).contains(&adv));
                            assert_eq!(scratch.points().len(), 1);
                        } else {
                            cache.store_after_first_load(
                                key,
                                AutoHintSlotData {
                                    points: &pts,
                                    tags: &tags_a,
                                    ends: &ends_a,
                                    info,
                                    advance: 200i32.saturating_add(i32::try_from(tid).unwrap()),
                                },
                            );
                        }
                    }
                });
            }
        });
    }
}
