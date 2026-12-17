//! Allocation checks for `sofel-inflate` (ADR 0246 I1, I4).
//! The counting global allocator serves the entire test binary, so this
//! file holds this single test only (ADR 0185).

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "support/deflate.rs"]
mod support;

use sofel_inflate::{Error, deflate_into, gzip_into, zlib_into, zlib_into_with_hint};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static CURRENT_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record_alloc(size: usize) {
    ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
    let now = CURRENT_BYTES
        .fetch_add(size, Ordering::SeqCst)
        .saturating_add(size);
    PEAK_BYTES.fetch_max(now, Ordering::SeqCst);
}

fn record_dealloc(size: usize) {
    CURRENT_BYTES.fetch_sub(size, Ordering::SeqCst);
}

// SAFETY: every method forwards its arguments unchanged to `System`,
// which upholds the `GlobalAlloc` contract; the counters only observe counts and sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` passes on to `System`.
        let ptr = unsafe { std::alloc::System.alloc(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc_zeroed` passes on to `System`.
        let ptr = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            record_alloc(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record_dealloc(layout.size());
        // SAFETY: `ptr` came from `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `ptr`, `layout`, and `new_size` passes on to `System`.
        let next = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !next.is_null() {
            ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
            let now = CURRENT_BYTES
                .fetch_add(new_size, Ordering::SeqCst)
                .saturating_add(new_size);
            PEAK_BYTES.fetch_max(now, Ordering::SeqCst);
            CURRENT_BYTES.fetch_sub(layout.size(), Ordering::SeqCst);
        }
        next
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    let base = CURRENT_BYTES.load(Ordering::SeqCst);
    PEAK_BYTES.store(base, Ordering::SeqCst);
    let before = ALLOC_COUNT.load(Ordering::SeqCst);
    let res = f();
    let allocs = ALLOC_COUNT.load(Ordering::SeqCst).saturating_sub(before);
    let peak = PEAK_BYTES.load(Ordering::SeqCst).saturating_sub(base);
    (res, allocs, peak)
}

#[test]
fn adr0246_i1_i4_inflate_into_allocates_zero_when_warm() {
    // Mixed stored + fixed + max dynamic (286 lit/len, 32 dist) DEFLATE stream.
    let mut bw = support::BitWriter::new();
    // 1. Stored block
    let stored_payload = b"ADR0246 stored block";
    bw.put(0, 1);
    bw.put(0, 2);
    bw.align();
    let slen = u16::try_from(stored_payload.len()).unwrap();
    bw.bytes.extend_from_slice(&slen.to_le_bytes());
    bw.bytes.extend_from_slice(&(!slen).to_le_bytes());
    bw.bytes.extend_from_slice(stored_payload);

    // 2. Fixed Huffman block
    bw.put(0, 1);
    bw.put(1, 2);
    let fixed_payload = b"fixed-huffman-data";
    for &b in fixed_payload {
        support::fixed_literal(&mut bw, b);
    }
    bw.put_msb(0, 7);

    // 3. Dynamic Huffman block with max 286/32 trees
    let dyn_expected = support::build_max_dynamic_block(&mut bw, true, b"dynamic-286-32");
    let stream = bw.finish();

    let mut expected = Vec::new();
    expected.extend_from_slice(stored_payload);
    expected.extend_from_slice(fixed_payload);
    expected.extend_from_slice(&dyn_expected);

    let zlib_stream = support::wrap_zlib(&stream, &expected);
    let gzip_stream = support::wrap_gzip(&stream, &expected, None);

    // Warm up destination buffer.
    let mut out = Vec::with_capacity(expected.len());
    zlib_into(&zlib_stream, expected.len(), &mut out).unwrap();
    assert_eq!(out, expected);

    // I4: warm zlib_into, zlib_into_with_hint, deflate_into, and gzip_into must perform 0 heap allocations.
    let (res, allocs, _) = measure(|| zlib_into(&zlib_stream, expected.len(), &mut out));
    assert_eq!(res, Ok(()));
    assert_eq!(out, expected);
    assert_eq!(allocs, 0, "warm zlib_into allocated {allocs} times");

    let (res, allocs, _) =
        measure(|| zlib_into_with_hint(&zlib_stream, expected.len(), expected.len(), &mut out));
    assert_eq!(res, Ok(()));
    assert_eq!(out, expected);
    assert_eq!(
        allocs, 0,
        "warm zlib_into_with_hint allocated {allocs} times"
    );

    let (res, allocs, _) = measure(|| deflate_into(&stream, expected.len(), &mut out));
    assert_eq!(res, Ok(()));
    assert_eq!(out, expected);
    assert_eq!(allocs, 0, "warm deflate_into allocated {allocs} times");

    let (res, allocs, _) = measure(|| gzip_into(&gzip_stream, expected.len(), &mut out));
    assert_eq!(res, Ok(()));
    assert_eq!(out, expected);
    assert_eq!(allocs, 0, "warm gzip_into allocated {allocs} times");

    // Cold zlib_into_with_hint with exact expected size should allocate once with 0 reallocs.
    let (res, allocs, _) = measure(|| {
        let mut cold = Vec::new();
        zlib_into_with_hint(&zlib_stream, expected.len(), expected.len(), &mut cold)?;
        assert_eq!(cold, expected);
        Ok::<(), Error>(())
    });
    assert_eq!(res, Ok(()));
    assert_eq!(
        allocs, 1,
        "cold zlib_into_with_hint did {allocs} allocations"
    );

    // Cold gzip_into with honest ISIZE should reserve once with 0 reallocs (1 alloc total).
    let (res, allocs, _) = measure(|| {
        let mut cold = Vec::new();
        gzip_into(&gzip_stream, expected.len(), &mut cold)?;
        assert_eq!(cold, expected);
        Ok::<(), Error>(())
    });
    assert_eq!(res, Ok(()));
    assert_eq!(
        allocs, 1,
        "cold gzip_into with valid ISIZE did {allocs} allocations"
    );

    // I1: Forged huge ISIZE (u32::MAX) with large limit must not over-allocate based on ISIZE.
    let mut small_bw = support::BitWriter::new();
    small_bw.put(1, 1);
    small_bw.put(1, 2);
    for &b in b"tiny-svg-payload" {
        support::fixed_literal(&mut small_bw, b);
    }
    small_bw.put_msb(0, 7);
    let small_stream = small_bw.finish();
    let forged_big = support::wrap_gzip(&small_stream, b"tiny-svg-payload", Some(u32::MAX));
    let (res, _, peak) = measure(|| {
        let mut cold = Vec::new();
        gzip_into(&forged_big, 1 << 30, &mut cold)
    });
    assert_eq!(res, Err(Error::Checksum));
    assert!(
        peak < 128 * 1024,
        "forged huge ISIZE allocated {peak} bytes"
    );
}
