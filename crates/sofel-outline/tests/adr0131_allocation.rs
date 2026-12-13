//! Root ADR 0131 I3: Coverage and ClassDef views of formats 1 and 2
//! borrow the table's bytes and are built and searched without a heap
//! allocation. This file holds a single test so that the counting
//! allocator sees no other test's allocations (root ADR 0185). It
//! lives in sofel-outline, whose lints allow the allocator's `unsafe`
//! in tests, and reads the views through `sofel_font::read`.
#![allow(unsafe_code)]
#![allow(clippy::unwrap_used)]

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::read::GlyphId;
use sofel_font::read::layout::{ClassDef, Coverage};

struct Counting;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every method hands the request unchanged to `System`, which
// upholds the `GlobalAlloc` contract; the counter only counts calls.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's `layout` contract passes on to `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's `layout` contract passes on to `System`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with `layout`, as the caller
        // promises for this allocator.
        unsafe { System.dealloc(ptr, layout) };
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn adr0131_i3_views_borrow_and_do_not_allocate() {
    let coverage1 = [0u8, 1, 0, 3, 0, 2, 0, 9, 0, 40];
    let coverage2 = [0u8, 2, 0, 2, 0, 5, 0, 9, 0, 0, 0, 20, 0, 30, 0, 5];
    let class1 = [0u8, 1, 0, 4, 0, 2, 0, 1, 0, 2];
    let class2 = [0u8, 2, 0, 1, 0, 5, 0, 9, 0, 3];
    let before = ALLOCATIONS.load(Ordering::SeqCst);
    let mut sum = 0u64;
    for _ in 0..100 {
        let c1 = Coverage::new(&coverage1).unwrap();
        let c2 = Coverage::new(&coverage2).unwrap();
        let k1 = ClassDef::new(&class1).unwrap();
        let k2 = ClassDef::new(&class2).unwrap();
        assert!(core::ptr::eq(c1.data(), &coverage1[..]));
        assert!(core::ptr::eq(c2.data(), &coverage2[..]));
        assert!(core::ptr::eq(k1.data(), &class1[..]));
        assert!(core::ptr::eq(k2.data(), &class2[..]));
        for g in 0..64 {
            let g = GlyphId(g);
            sum += u64::from(c1.get(g).unwrap_or(0) + c2.get(g).unwrap_or(0));
            sum += u64::from(k1.get(g) + k2.get(g));
        }
    }
    let after = ALLOCATIONS.load(Ordering::SeqCst);
    assert_eq!(after - before, 0);
    assert_ne!(sum, 0);
}
