//! ADR 0402 I4: the 1 MiB difference array is allocated at most once per
//! `Rasterizer`, and second and subsequent draws allocate 0 times.
//! The counting allocator covers this whole test binary, so this file
//! holds this single test only (ADR 0185).

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use sofel_geom::Point;
use sofel_raster::{FillRule, OutlinePoints, PixelBox, Rasterizer, RenderOptions};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static DELTA_ARRAY_ALLOCS: AtomicUsize = AtomicUsize::new(0);

const DELTA_BYTES: usize = (1 << 18) * core::mem::size_of::<i32>();

struct Counting;

// SAFETY: every method delegates unchanged to `System`, which upholds the
// `GlobalAlloc` contract; the counters only record allocation counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        if layout.size() == DELTA_BYTES {
            DELTA_ARRAY_ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
        // SAFETY: the caller's `layout` contract passes on to `System`.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        if layout.size() == DELTA_BYTES {
            DELTA_ARRAY_ALLOCS.fetch_add(1, Ordering::SeqCst);
        }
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

fn square(x: i32, y: i32, s: i32) -> [Point; 4] {
    [(x, y), (x + s, y), (x + s, y + s), (x, y + s)].map(|(x, y)| Point { x, y })
}

#[test]
fn adr0402_i4_diff_array_allocates_once_per_rasterizer() {
    let tags = [1u8; 4];
    let ends = [3usize];
    let big_box = PixelBox {
        left: 0,
        top: 64,
        width: 64,
        rows: 64,
    };
    let small_box = PixelBox {
        left: 0,
        top: 32,
        width: 32,
        rows: 32,
    };
    let big_pts = square(0, 0, 64 * 64);
    let small_pts = square(0, 0, 32 * 64);

    let mut r = Rasterizer::new();
    let d_before = DELTA_ARRAY_ALLOCS.load(Ordering::SeqCst);
    assert!(r.render_points(
        OutlinePoints {
            points: &big_pts,
            tags: &tags,
            ends: &ends,
        },
        big_box.shift(),
        4,
        big_box,
        RenderOptions {
            fill: FillRule::NonZero,
            overlap: true,
            ppem: None,
        },
    ));
    let d_first = DELTA_ARRAY_ALLOCS
        .load(Ordering::SeqCst)
        .saturating_sub(d_before);
    assert_eq!(
        d_first, 1,
        "first draw must allocate the 1 MiB diff array once"
    );

    let a0 = ALLOC_CALLS.load(Ordering::SeqCst);
    let r0 = REALLOC_CALLS.load(Ordering::SeqCst);
    let d0 = DELTA_ARRAY_ALLOCS.load(Ordering::SeqCst);

    for (pts, b) in [
        (&small_pts, small_box),
        (&big_pts, big_box),
        (&small_pts, small_box),
    ] {
        for overlap in [false, true] {
            for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                let m = if overlap { 4 } else { 1 };
                assert!(r.render_points(
                    OutlinePoints {
                        points: pts,
                        tags: &tags,
                        ends: &ends,
                    },
                    b.shift(),
                    m,
                    b,
                    RenderOptions {
                        fill,
                        overlap,
                        ppem: None,
                    },
                ));
                assert_eq!(
                    (r.placed_bitmap(b).width, r.placed_bitmap(b).rows),
                    (b.width, b.rows)
                );
            }
        }
    }

    // Fallback (outside point) and mid-outline invalid tag fallback, then clear and redraw.
    let outside = square(-1, 0, 32 * 64);
    assert!(!r.render_points(
        OutlinePoints {
            points: &outside,
            tags: &tags,
            ends: &ends,
        },
        small_box.shift(),
        1,
        small_box,
        RenderOptions {
            fill: FillRule::NonZero,
            overlap: false,
            ppem: None,
        },
    ));
    let bad_tags = [1u8, 1, 3, 1];
    assert!(!r.render_points(
        OutlinePoints {
            points: &small_pts,
            tags: &bad_tags,
            ends: &ends,
        },
        small_box.shift(),
        1,
        small_box,
        RenderOptions {
            fill: FillRule::NonZero,
            overlap: false,
            ppem: None,
        },
    ));
    r.clear();
    assert!(r.render_points(
        OutlinePoints {
            points: &small_pts,
            tags: &tags,
            ends: &ends,
        },
        small_box.shift(),
        1,
        small_box,
        RenderOptions {
            fill: FillRule::NonZero,
            overlap: false,
            ppem: None,
        },
    ));

    let allocs = ALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(a0);
    let reallocs = REALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(r0);
    let delta_allocs = DELTA_ARRAY_ALLOCS.load(Ordering::SeqCst).saturating_sub(d0);
    assert_eq!(
        (allocs, reallocs, delta_allocs),
        (0, 0, 0),
        "subsequent draws must not allocate: allocs={allocs}, reallocs={reallocs}, delta_allocs={delta_allocs}"
    );
}
