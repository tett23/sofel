//! Zero-allocation check for ADR 0244 I1 (`sofel_container::unwrap_cow`
//! borrows uncompressed SFNT/TTC/arbitrary inputs with 0 heap allocations),
//! measured by a counting global allocator (ADR 0185). The allocator serves
//! the whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};

static EVENTS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method passes its arguments unchanged to `std::alloc::System`,
// which upholds the `GlobalAlloc` contract; the counters only observe allocations.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` passes to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            EVENTS.fetch_add(1, Ordering::SeqCst);
            BYTES.fetch_add(layout.size(), Ordering::SeqCst);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc_zeroed` passes to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            EVENTS.fetch_add(1, Ordering::SeqCst);
            BYTES.fetch_add(layout.size(), Ordering::SeqCst);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract passes to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            EVENTS.fetch_add(1, Ordering::SeqCst);
            BYTES.fetch_add(new_size, Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn adr0244_i1_unwrap_cow_zero_heap_alloc_on_uncompressed() {
    let mut sfnt = vec![0u8; 4096];
    sfnt[..4].copy_from_slice(&[0, 1, 0, 0]);
    let mut ttc = vec![0u8; 4096];
    ttc[..4].copy_from_slice(b"ttcf");
    let raw = [0xdeu8, 0xad, 0xbe, 0xef, 0x00, 0x01];

    for input in [sfnt.as_slice(), ttc.as_slice(), raw.as_slice(), b""] {
        for limit in [0usize, 10, 0x7fff_ffff] {
            let e0 = EVENTS.load(Ordering::SeqCst);
            let b0 = BYTES.load(Ordering::SeqCst);
            let out = sofel_container::unwrap_cow(input, limit).unwrap();
            let e1 = EVENTS.load(Ordering::SeqCst);
            let b1 = BYTES.load(Ordering::SeqCst);
            assert!(matches!(out, Cow::Borrowed(s) if core::ptr::eq(s.as_ptr(), input.as_ptr())));
            assert_eq!(
                (e1 - e0, b1 - b0),
                (0, 0),
                "unexpected alloc for limit={limit}"
            );
        }
    }
}
