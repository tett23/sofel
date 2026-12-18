//! ADR 0253 A2, I4: warm `MaskCells` reuse during `PaintMask::intersect_bounded`
//! performs zero heap allocations across varied mask dimensions and shapes.
//! The counting allocator covers this whole test binary, so this file holds
//! this single test only (ADR 0185).

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use sofel_geom::{Pen, PointF, Transform};
use sofel_raster::{MaskCells, PaintMask};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method delegates unchanged to `System`, which upholds the
// `GlobalAlloc` contract; the counters only record allocation counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's `layout` contract passes on to `System`.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's `layout` contract passes on to `System`.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's contract passes on to `System`.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn adr0253_a2_i4_paint_mask_zero_alloc() {
    let mut big_mask = PaintMask::new(Transform::IDENTITY, 1 << 16);
    big_mask.move_to_float(PointF::new(2.0, 2.0));
    big_mask.line_to_float(PointF::new(60.0, 2.0));
    big_mask.line_to_float(PointF::new(60.0, 60.0));
    big_mask.line_to_float(PointF::new(2.0, 60.0));
    big_mask.close();

    let mut small_mask = PaintMask::new(Transform::IDENTITY, 1 << 16);
    small_mask.move_to_float(PointF::new(10.0, 10.0));
    small_mask.quad_to_float(PointF::new(24.0, 12.0), PointF::new(20.0, 26.0));
    small_mask.line_to_float(PointF::new(11.0, 22.0));
    small_mask.close();

    let mut cells = MaskCells::default();
    let mut parent = vec![255u8; 64 * 64];
    let mut budget = 1usize << 20;

    // Warmup with largest mask surface.
    assert!(
        big_mask
            .intersect_bounded(0, 64, 64, &mut parent, &mut cells, &mut budget)
            .is_some()
    );

    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);

    for _ in 0..32 {
        parent.fill(255);
        budget = 1usize << 20;
        let touched = small_mask
            .intersect_bounded(0, 64, 64, &mut parent, &mut cells, &mut budget)
            .unwrap();
        assert!(touched.is_some());

        parent[..32 * 32].fill(255);
        budget = 1usize << 20;
        let touched_small = small_mask
            .intersect_bounded(0, 32, 32, &mut parent[..32 * 32], &mut cells, &mut budget)
            .unwrap();
        assert!(touched_small.is_some());
    }

    assert_eq!(ALLOC_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(REALLOC_CALLS.load(Ordering::SeqCst), 0);
}
