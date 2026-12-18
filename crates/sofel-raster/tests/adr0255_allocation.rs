//! ADR 0255 I2, I3: reusing a `Rasterizer` with `DirectPen` (`begin_placed`
//! / `finish`) across single-band, multi-band, overlap, and dropped
//! unfinished sessions performs zero heap allocations and never appends
//! to `commands` (nor `edges` in single-band mode).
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
use sofel_raster::{FillRule, PixelBox, Rasterizer, RenderOptions, pixel_box};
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

fn draw_complex_shifted(pen: &mut dyn Pen, shift: Point, mul: i32) {
    let tr = |x: i32, y: i32| p((x + shift.x) * mul, (y + shift.y) * mul);
    pen.move_to(tr(0, 0));
    pen.quad_to(tr(120 * 48, 10 * 48), tr(150 * 48, 180 * 48));
    pen.cubic_to(
        tr(80 * 48, 220 * 48),
        tr(-20 * 48, 200 * 48),
        tr(10 * 48, 40 * 48),
    );
    pen.line_to(tr(160 * 48, 40 * 48));
    pen.line_to(tr(160 * 48, 190 * 48));
    pen.line_to(tr(0, 0));
    pen.close();
}

#[test]
fn adr0255_i2_i3_direct_pen_zero_alloc_and_no_commands() {
    let small_box = pixel_box(-20 * 48, 0, 160 * 48, 220 * 48);
    let tiny_box = PixelBox {
        left: 0,
        top: 64,
        width: 64,
        rows: 64,
    };

    // SingleBand path must not touch `commands` or `edges`.
    let mut single = Rasterizer::with_band_cells(8192);
    {
        let mut pen = single
            .begin_placed(
                tiny_box,
                RenderOptions {
                    fill: FillRule::NonZero,
                    overlap: false,
                    ppem: None,
                },
            )
            .unwrap();
        let shift = tiny_box.shift();
        pen.move_to(p(shift.x, shift.y));
        pen.line_to(p(shift.x + 64 * 64, shift.y));
        pen.line_to(p(shift.x + 64 * 64, shift.y + 64 * 64));
        pen.line_to(p(shift.x, shift.y + 64 * 64));
        pen.close();
        let bm = pen.finish();
        assert_eq!((bm.width, bm.rows), (64, 64));
    }
    assert_eq!(single.command_count(), 0);
    assert_eq!(single.edge_count(), 0);

    let run_cases = |r: &mut Rasterizer| {
        for overlap in [false, true] {
            for fill in [FillRule::NonZero, FillRule::EvenOdd] {
                let mul = if overlap { 4 } else { 1 };
                let mut pen = r
                    .begin_placed(
                        small_box,
                        RenderOptions {
                            fill,
                            overlap,
                            ppem: None,
                        },
                    )
                    .unwrap();
                draw_complex_shifted(&mut pen, small_box.shift(), mul);
                let bm = pen.finish();
                assert!(bm.width > 0 && bm.rows > 0);
                assert_eq!(r.command_count(), 0);
            }
        }
        // Unfinished DirectPen drop followed by another render.
        {
            let mut pen = r
                .begin_placed(
                    tiny_box,
                    RenderOptions {
                        fill: FillRule::NonZero,
                        overlap: false,
                        ppem: None,
                    },
                )
                .unwrap();
            let shift = tiny_box.shift();
            pen.move_to(p(shift.x, shift.y));
            pen.line_to(p(shift.x + 32 * 64, shift.y + 32 * 64));
            drop(pen);
        }
        let mut pen = r
            .begin_placed(
                tiny_box,
                RenderOptions {
                    fill: FillRule::EvenOdd,
                    overlap: true,
                    ppem: None,
                },
            )
            .unwrap();
        let shift = tiny_box.shift();
        pen.move_to(p(shift.x * 4, shift.y * 4));
        pen.line_to(p((shift.x + 64 * 64) * 4, (shift.y + 64 * 64) * 4));
        pen.line_to(p(shift.x * 4, (shift.y + 64 * 64) * 4));
        pen.close();
        let bm = pen.finish();
        assert_eq!((bm.width, bm.rows), (64, 64));
        assert_eq!(r.command_count(), 0);
    };

    for capacity in [64usize, 8192] {
        let mut r = Rasterizer::with_band_cells(capacity);
        // Warm up buffers across single-band, multi-band, overlap, and drop paths.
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
            "capacity={capacity}: expected 0 allocations on DirectPen reuse, got allocs={allocs}, reallocs={reallocs}"
        );
    }
}
