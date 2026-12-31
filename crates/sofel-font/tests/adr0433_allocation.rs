//! Allocation bounds for single-pass `ft_gvar_deltas_points` (ADR 0433 I4),
//! measured by a counting global allocator (ADR 0185).

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::{Buf, sample_tables_with_glyf, sfnt};
use sofel_font::Font;
use sofel_font::read::Fixed;
use sofel_font::var::Location;
use sofel_font::var::gvar::FtScratch;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record(size: usize) {
    ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
    ALLOC_BYTES.fetch_add(size, Ordering::SeqCst);
}

// SAFETY: forwards to `System` and only updates atomic counters.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: caller upholds `layout`; forwarded to `System`.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: caller upholds `layout`; forwarded to `System`.
        let p = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr` and `layout` came from `System`.
        let p = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            record(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn count_allocs<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    let before_events = ALLOC_EVENTS.load(Ordering::SeqCst);
    let before_bytes = ALLOC_BYTES.load(Ordering::SeqCst);
    let out = f();
    let events = ALLOC_EVENTS
        .load(Ordering::SeqCst)
        .saturating_sub(before_events);
    let bytes = ALLOC_BYTES
        .load(Ordering::SeqCst)
        .saturating_sub(before_bytes);
    (out, events, bytes)
}

#[test]
fn adr0433_i4_single_pass_ft_gvar_deltas_allocates_zero_after_warmup() {
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 24, 0, 1, 0, 0, // shared tuple at 24, 1 glyph
        0, 0, 0, 26, // data at 26
        0, 0, 0, 13, // glyph 0: 26 bytes
        0x40, 0x00, // shared tuple 0: 1.0
        0, 1, 0, 10, // 1 tuple, data at 10
        0, 15, 0x80, 0, 0x40, 0x00, // size 15, embedded peak 1.0
        7, 10, 20, 30, 40, 0, 0, 0, 0, // 8 x deltas (9 bytes)
        3, 0xf6, 0xec, 0xe2, 0xd8, 0x83, // 8 y deltas (6 bytes)
        0,    // pad to 26 bytes
    ];
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();

    let loc = Location::from_normalized_16_16(&font, &[Fixed(0x8000)]);
    let inst = font.instance(&loc);
    let pts = [
        sofel_geom::Point { x: 0, y: 0 },
        sofel_geom::Point { x: 100, y: 0 },
        sofel_geom::Point { x: 100, y: 100 },
        sofel_geom::Point { x: 0, y: 100 },
    ];
    let phantoms = [sofel_geom::Point::default(); 4];
    let mut scratch = FtScratch::default();
    assert_eq!(
        inst.ft_gvar_deltas_points(0, &pts, &phantoms, || core::iter::once(3), &mut scratch),
        Ok(true)
    );

    let (_, events, alloc_bytes) = count_allocs(|| {
        for _ in 0..8 {
            assert_eq!(
                inst.ft_gvar_deltas_points(
                    0,
                    &pts,
                    &phantoms,
                    || core::iter::once(3),
                    &mut scratch
                ),
                Ok(true)
            );
        }
    });
    assert_eq!(
        (events, alloc_bytes),
        (0, 0),
        "warmed single-pass ft_gvar_deltas_points must perform zero heap allocations"
    );
}
