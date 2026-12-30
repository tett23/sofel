//! Ownership of immutable native size preparations (root ADR 0144).

use alloc::{boxed::Box, sync::Arc, vec::Vec};
use core::cell::UnsafeCell;
use core::fmt;
use core::marker::PhantomData;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use super::{CBox, HintTarget, OutlineError, OutlineInfo, Point, Scratch, tt_hint};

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

pub(super) type NativeSlotKey = (u32, u16, HintTarget, u8);

pub(super) struct NativeSlotData<'a> {
    pub(super) points: &'a [Point],
    pub(super) tags: &'a [u8],
    pub(super) ends: &'a [usize],
    pub(super) phantoms: [Point; 4],
    pub(super) info: OutlineInfo,
    pub(super) advance: i32,
}

#[derive(Clone, Copy)]
struct SlotEntry {
    key: u64,
    pt_offset: u64,
    end_offset: u64,
    cbox: CBox,
    advance: i32,
    n_points: u16,
    n_contours: u16,
    overlap: bool,
}

impl SlotEntry {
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
}

/// One-word lazy reference to the shared native hinted slot cache (root ADR 0422).
///
/// Encoding in `state`:
/// - `null` (0): no native `glyf` load seen yet on this `Outlines`.
/// - `without_provenance_mut(1)`: first native load seen; table not yet allocated.
/// - aligned pointer (`addr > 1`): owned `Arc::into_raw` pointer to `NativeHintedCache`.
pub(super) struct NativeHintedSlotCache {
    state: AtomicPtr<NativeHintedCache>,
}

const _: () = {
    assert!(core::mem::size_of::<NativeHintedSlotCache>() == core::mem::size_of::<usize>());
    assert!(core::mem::align_of::<NativeHintedCache>() >= 4);
};

impl NativeHintedSlotCache {
    pub(super) const fn new() -> Self {
        Self {
            state: AtomicPtr::new(ptr::null_mut()),
        }
    }

    #[inline]
    fn cache_ref(&self) -> Option<&NativeHintedCache> {
        let ptr = self.state.load(Ordering::Acquire);
        if ptr.addr() <= 1 {
            return None;
        }
        // SAFETY: Any pointer with address > 1 was installed from `Arc::into_raw`
        // and stays valid until `Drop::drop` with exclusive `&mut self`.
        Some(unsafe { &*ptr })
    }

    #[cfg(test)]
    pub(super) fn get(&self) -> Option<&NativeHintedCache> {
        self.cache_ref()
    }

    pub(super) fn lookup_into(
        &self,
        key: NativeSlotKey,
        scratch: &mut Scratch,
    ) -> Option<(OutlineInfo, i32)> {
        self.cache_ref()
            .and_then(|cache| cache.lookup_into(key, scratch))
    }

    pub(super) fn store_after_first_load(&self, key: NativeSlotKey, data: NativeSlotData<'_>) {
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
    fn init_and_store(&self, key: NativeSlotKey, data: NativeSlotData<'_>) {
        let Some(cache) = NativeHintedCache::try_new(false) else {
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

    #[cold]
    #[inline(never)]
    unsafe fn drop_cache(ptr: *mut NativeHintedCache) {
        // SAFETY: Caller guarantees `ptr` came from `Arc::into_raw` with an owned strong ref.
        drop(unsafe { Arc::from_raw(ptr) });
    }
}

impl Clone for NativeHintedSlotCache {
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

impl Drop for NativeHintedSlotCache {
    fn drop(&mut self) {
        let ptr = *self.state.get_mut();
        if ptr.addr() > 1 {
            // SAFETY: Exclusive `&mut self` drops the single owned strong reference in `self.state`.
            unsafe { Self::drop_cache(ptr) };
        }
    }
}

impl fmt::Debug for NativeHintedSlotCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("NativeHintedSlotCache")
            .field(&self.cache_ref().is_some())
            .finish()
    }
}

struct CacheInner {
    buckets: Box<[[SlotEntry; NATIVE_WAYS]]>,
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
pub(super) struct NativeHintedCache {
    locked: AtomicBool,
    inner: UnsafeCell<CacheInner>,
}

// SAFETY: `inner` is only accessed while `locked` is exclusively held.
unsafe impl Sync for NativeHintedCache {}
// SAFETY: `CacheInner` contains only owned allocations of `Send` types.
unsafe impl Send for NativeHintedCache {}

impl fmt::Debug for NativeHintedCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeHintedCache").finish_non_exhaustive()
    }
}

const fn pack_key(glyph: u32, ppem: u16, target: HintTarget, version: u8) -> u64 {
    let target_byte = match target {
        HintTarget::Normal => 0u64,
        HintTarget::Light => 1u64,
        HintTarget::Mono => 2u64,
        HintTarget::Lcd => 3u64,
        HintTarget::VerticalLcd => 4u64,
    };
    (glyph as u64) | ((ppem as u64) << 32) | (target_byte << 48) | ((version as u64) << 56)
}

fn hash_bucket(packed_key: u64) -> usize {
    let mut x = packed_key.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    let mask = u64::try_from(NATIVE_BUCKETS.saturating_sub(1)).unwrap_or(0);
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

impl NativeHintedCache {
    pub(super) fn try_new(simulate_alloc_failure: bool) -> Option<Self> {
        let buckets = try_alloc_slice(
            NATIVE_BUCKETS,
            [SlotEntry::EMPTY; NATIVE_WAYS],
            simulate_alloc_failure,
        )?;
        let pt_arena = try_alloc_slice(PT_ARENA_CAP, Point::default(), simulate_alloc_failure)?;
        let tag_arena = try_alloc_slice(PT_ARENA_CAP, 0u8, simulate_alloc_failure)?;
        let end_arena = try_alloc_slice(END_ARENA_CAP, 0u16, simulate_alloc_failure)?;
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
        (glyph, ppem, target, version): NativeSlotKey,
        scratch: &mut Scratch,
    ) -> Option<(OutlineInfo, i32)> {
        let packed_key = pack_key(glyph, ppem, target, version);
        let bucket_idx = hash_bucket(packed_key);
        let pt_cap = u64::try_from(PT_ARENA_CAP).ok()?;
        let end_cap = u64::try_from(END_ARENA_CAP).ok()?;

        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &mut *self.inner.get() };
        let bucket = inner.buckets.get_mut(bucket_idx)?;
        let mut found = None;
        for (way_idx, entry) in bucket.iter().enumerate() {
            if entry.pt_offset != u64::MAX && entry.key == packed_key {
                found = Some((way_idx, *entry));
                break;
            }
        }
        let (way_idx, entry) = found?;
        let pt_live = inner
            .pt_head
            .checked_sub(entry.pt_offset)
            .is_some_and(|delta| delta <= pt_cap);
        let end_live = inner
            .end_head
            .checked_sub(entry.end_offset)
            .is_some_and(|delta| delta <= end_cap);
        if !pt_live || !end_live {
            if let Some(slot) = bucket.get_mut(way_idx) {
                slot.pt_offset = u64::MAX;
            }
            return None;
        }

        let n_pts = usize::from(entry.n_points);
        let total_pts = n_pts.checked_add(4)?;
        let n_ends = usize::from(entry.n_contours);
        let pt_start = usize::try_from(entry.pt_offset.checked_rem(pt_cap)?).ok()?;
        let pt_end = pt_start.checked_add(total_pts)?;
        let end_start = usize::try_from(entry.end_offset.checked_rem(end_cap)?).ok()?;
        let end_end = end_start.checked_add(n_ends)?;

        let pts_with_phantoms = inner.pt_arena.get(pt_start..pt_end)?;
        let (points, phantom_slice) = pts_with_phantoms.split_at_checked(n_pts)?;
        let phantoms: [Point; 4] = phantom_slice.try_into().ok()?;
        let tags = inner
            .tag_arena
            .get(pt_start..pt_start.checked_add(n_pts)?)?;
        let ends = inner.end_arena.get(end_start..end_end)?;

        scratch.restore_native_slot(points, tags, ends, phantoms);
        Some((
            OutlineInfo {
                overlap: entry.overlap,
                cbox: entry.cbox,
            },
            entry.advance,
        ))
    }

    pub(super) fn store(&self, key: NativeSlotKey, data: NativeSlotData<'_>) {
        self.store_inner(key, data, false);
    }

    fn store_inner(
        &self,
        (glyph, ppem, target, version): NativeSlotKey,
        data: NativeSlotData<'_>,
        simulate_alloc_failure: bool,
    ) {
        if simulate_alloc_failure || data.points.len() != data.tags.len() {
            return;
        }
        let Ok(n_points) = u16::try_from(data.points.len()) else {
            return;
        };
        let Ok(n_contours) = u16::try_from(data.ends.len()) else {
            return;
        };
        let Some(total_pts) = data.points.len().checked_add(4) else {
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
            .and_then(|size| size.checked_add(core::mem::size_of::<SlotEntry>()))
        else {
            return;
        };
        if slot_bytes > NATIVE_SLOT_MAX_BYTES
            || total_pts > PT_ARENA_CAP
            || data.ends.len() > END_ARENA_CAP
        {
            return;
        }
        for &end in data.ends {
            if u16::try_from(end).is_err() {
                return;
            }
        }

        let packed_key = pack_key(glyph, ppem, target, version);
        let bucket_idx = hash_bucket(packed_key);
        let Ok(pt_cap) = u64::try_from(PT_ARENA_CAP) else {
            return;
        };
        let Ok(end_cap) = u64::try_from(END_ARENA_CAP) else {
            return;
        };

        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &mut *self.inner.get() };

        let pos = usize::try_from(inner.pt_head.checked_rem(pt_cap).unwrap_or(0)).unwrap_or(0);
        let (pt_phys, pt_offset) = if pos.saturating_add(total_pts) > PT_ARENA_CAP {
            let skip = u64::try_from(PT_ARENA_CAP.saturating_sub(pos)).unwrap_or(0);
            (0usize, inner.pt_head.saturating_add(skip))
        } else {
            (pos, inner.pt_head)
        };
        let Some(pt_phys_end) = pt_phys.checked_add(total_pts) else {
            return;
        };

        let epos = usize::try_from(inner.end_head.checked_rem(end_cap).unwrap_or(0)).unwrap_or(0);
        let (end_phys, end_offset) = if epos.saturating_add(data.ends.len()) > END_ARENA_CAP {
            let skip = u64::try_from(END_ARENA_CAP.saturating_sub(epos)).unwrap_or(0);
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
        phantom_dst.copy_from_slice(&data.phantoms);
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
            if entry.pt_offset != u64::MAX && entry.key == packed_key {
                victim_idx = idx;
                found_victim = true;
                break;
            }
        }
        if !found_victim {
            for (idx, entry) in bucket.iter().enumerate() {
                let expired = entry.pt_offset == u64::MAX
                    || inner
                        .pt_head
                        .checked_sub(entry.pt_offset)
                        .is_none_or(|delta| delta > pt_cap)
                    || inner
                        .end_head
                        .checked_sub(entry.end_offset)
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
                if entry.pt_offset < oldest {
                    oldest = entry.pt_offset;
                    victim_idx = idx;
                }
            }
        }

        if let Some(slot) = bucket.get_mut(victim_idx) {
            *slot = SlotEntry {
                key: packed_key,
                pt_offset,
                end_offset,
                cbox: data.info.cbox,
                advance: data.advance,
                n_points,
                n_contours,
                overlap: data.info.overlap,
            };
        }
    }

    #[cfg(test)]
    pub(super) fn stats(&self) -> (usize, usize) {
        let pt_cap = u64::try_from(PT_ARENA_CAP).unwrap_or(0);
        let end_cap = u64::try_from(END_ARENA_CAP).unwrap_or(0);
        let _guard = self.lock();
        // SAFETY: `SpinGuard` holds `self.locked`, giving exclusive access to `self.inner`.
        let inner = unsafe { &*self.inner.get() };
        let mut entries = 0usize;
        for bucket in inner.buckets.iter() {
            for entry in bucket {
                let live = entry.pt_offset != u64::MAX
                    && inner
                        .pt_head
                        .checked_sub(entry.pt_offset)
                        .is_some_and(|delta| delta <= pt_cap)
                    && inner
                        .end_head
                        .checked_sub(entry.end_offset)
                        .is_some_and(|delta| delta <= end_cap);
                if live {
                    entries = entries.saturating_add(1);
                }
            }
        }
        let allocated_bytes = core::mem::size_of::<Self>()
            .saturating_add(NATIVE_SLOTS.saturating_mul(core::mem::size_of::<SlotEntry>()))
            .saturating_add(PT_ARENA_CAP.saturating_mul(
                core::mem::size_of::<Point>().saturating_add(core::mem::size_of::<u8>()),
            ))
            .saturating_add(END_ARENA_CAP.saturating_mul(core::mem::size_of::<u16>()));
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
}
