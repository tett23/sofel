//! ADR 0251 I2, A2: reusing a `Rasterizer` across `overlap = true` and
//! `overlap = false` renders (both `render` and `render_placed`, across
//! small and default band capacities) performs zero heap allocations.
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

use sofel_geom::{Pen, Point};
use sofel_raster::{FillRule, PixelBox, Rasterizer, RenderOptions};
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

fn p(x: i32, y: i32) -> Point {
    Point { x, y }
}

fn draw_complex_glyph(r: &mut Rasterizer, scale: i32) {
    // Self-intersecting curves + steep diagonals + vertical/horizontal segments.
    r.clear();
    r.move_to(p(0, 0));
    r.quad_to(p(120 * scale, 10 * scale), p(150 * scale, 180 * scale));
    r.cubic_to(
        p(80 * scale, 220 * scale),
        p(-20 * scale, 200 * scale),
        p(10 * scale, 40 * scale),
    );
    r.line_to(p(160 * scale, 40 * scale));
    r.line_to(p(160 * scale, 190 * scale));
    r.line_to(p(0, 0));
    r.close();
}

#[test]
fn adr0251_i2_a2_overlap_reuse_zero_allocations() {
    let run_cases = |r: &mut Rasterizer| {
        for scale in [64, 48, 24] {
            for overlap in [true, false] {
                for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                    draw_complex_glyph(r, scale);
                    let bm = r
                        .render(RenderOptions {
                            fill,
                            overlap,
                            ppem: None,
                        })
                        .unwrap();
                    assert!(bm.width > 0 && bm.rows > 0);
                }
            }
        }
        // Wide rectangle + tall narrow rectangle + render_placed on 64x64 box
        for (w, h) in [(800, 4), (2, 120)] {
            r.clear();
            r.move_to(p(0, 0));
            r.line_to(p(w * 64, 0));
            r.line_to(p(w * 64, h * 64));
            r.line_to(p(0, h * 64));
            r.line_to(p(0, 0));
            r.close();
            let _ = r
                .render(RenderOptions {
                    fill: FillRule::NonZero,
                    overlap: true,
                    ppem: None,
                })
                .unwrap();
        }
        r.clear();
        let mul = 4;
        r.move_to(p(0, 0));
        r.line_to(p(64 * 64 * mul, 64 * 64 * mul));
        r.line_to(p(0, 64 * 64 * mul));
        r.line_to(p(0, 0));
        r.close();
        let _ = r
            .render_placed(
                PixelBox {
                    left: 0,
                    top: 64,
                    width: 64,
                    rows: 64,
                },
                RenderOptions {
                    fill: FillRule::EvenOdd,
                    overlap: true,
                    ppem: None,
                },
            )
            .unwrap();
    };

    for capacity in [64usize, 8192] {
        let mut r = Rasterizer::with_band_cells(capacity);
        // Warm up buffers across all shapes and scales.
        run_cases(&mut r);

        let a0 = ALLOC_CALLS.load(Ordering::SeqCst);
        let r0 = REALLOC_CALLS.load(Ordering::SeqCst);
        for _ in 0..3 {
            run_cases(&mut r);
        }
        let allocs = ALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(a0);
        let reallocs = REALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(r0);
        assert_eq!(
            (allocs, reallocs),
            (0, 0),
            "capacity={capacity}: expected 0 allocations on reuse, got allocs={allocs}, reallocs={reallocs}"
        );
    }
}
