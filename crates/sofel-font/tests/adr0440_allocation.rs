//! Allocation bounds for inline `Location::new` (ADR 0440 I4),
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
use sofel_font::read::Tag;
use sofel_font::var::{Location, Variation};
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
fn adr0440_i4_location_new_inline_allocates_zero() {
    // 13-axis font (same axis count as RobotoFlex-Variable) with avar.
    let mut fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(13)
        .u16(20)
        .u16(0)
        .u16(4 + 13 * 4);
    let mut avar = Buf::new().u16(1).u16(0).u16(0).u16(13);
    for i in 0..13u8 {
        let tag = [b'a' + i, b'x', b'0', b'0'];
        let tag = if i == 0 { *b"wght" } else { tag };
        fvar = fvar
            .tag(&tag)
            .i32(100 << 16)
            .i32(400 << 16)
            .i32(900 << 16)
            .u16(0)
            .u16(256);
        avar = avar
            .u16(3)
            .i16(-0x4000)
            .i16(-0x4000)
            .i16(0)
            .i16(0)
            .i16(0x4000)
            .i16(0x4000);
    }
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar.done()));
    tables.push((b"avar", avar.done()));
    tables.sort_by_key(|(tag, _)| **tag);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();

    let variations = [Variation {
        tag: Tag::new(b"wght"),
        value: 500.0,
    }];
    let (loc, events, alloc_bytes) = count_allocs(|| Location::new(&font, None, &variations));
    assert_eq!(loc.coords_normalized().len(), 13);
    assert_eq!(
        (events, alloc_bytes),
        (0, 0),
        "Location::new with <= 16 axes must perform zero heap allocations"
    );
}
