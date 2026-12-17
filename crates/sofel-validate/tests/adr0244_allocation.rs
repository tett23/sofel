//! Allocation bound for ADR 0244 I2 (`sofel_validate::validate_with_limit`
//! borrows uncompressed SFNT/TTC inputs without copying the font bytes),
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

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_validate::{validate_unwrapped, validate_with_limit};

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static MAX_SINGLE: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn add(size: usize) {
    let now = CURRENT
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |c| {
            Some(c.saturating_add(size))
        })
        .unwrap_or(0)
        .saturating_add(size);
    PEAK.fetch_max(now, Ordering::SeqCst);
    MAX_SINGLE.fetch_max(size, Ordering::SeqCst);
}

fn sub(size: usize) {
    let _ = CURRENT.try_update(Ordering::SeqCst, Ordering::SeqCst, |c| {
        Some(c.saturating_sub(size))
    });
}

// SAFETY: every method passes its arguments unchanged to `std::alloc::System`,
// which upholds the `GlobalAlloc` contract; the counters only observe sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` is passed on to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc_zeroed` passes to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        sub(layout.size());
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `ptr`, `layout` and `new_size` passes to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                add(new_size - layout.size());
            } else {
                sub(layout.size() - new_size);
            }
            MAX_SINGLE.fetch_max(new_size, Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn adr0244_i2_validate_avoids_full_font_copy() {
    // Construct a ~4.8 MiB uncompressed SFNT font with a large custom table
    // so copying the whole font dominates peak live allocation bytes.
    let mut tables = build::sample_tables_with_glyf();
    let pad_len = 4_800_000usize;
    tables.push((b"ZZZZ", vec![0u8; pad_len]));
    tables.sort_by_key(|t| *t.0);
    let font_bytes = build::sfnt(&tables);
    assert!(font_bytes.len() > 4_800_000);

    let expected = validate_unwrapped(&font_bytes);

    let base = CURRENT.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    MAX_SINGLE.store(0, Ordering::SeqCst);

    let actual = validate_with_limit(&font_bytes, 0x7fff_ffff);

    let peak_live = PEAK.load(Ordering::SeqCst).saturating_sub(base);
    let max_single = MAX_SINGLE.load(Ordering::SeqCst);

    assert_eq!(actual, expected);
    assert!(
        peak_live < 256 * 1024,
        "validate_with_limit copied large font: peak_live={peak_live}, font_len={}",
        font_bytes.len()
    );
    assert!(
        max_single < font_bytes.len() / 8,
        "validate_with_limit made a large allocation: max_single={max_single}, font_len={}",
        font_bytes.len()
    );
}
