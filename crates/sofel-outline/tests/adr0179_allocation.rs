//! The allocation peak of one outline load on the chains of root ADR 0179
//! (I3, I5). The counting allocator covers this whole test binary, so the
//! file holds this one test only (root ADR 0185).
#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::panic)]

#[path = "support/adr0179_fonts.rs"]
mod fonts;

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_geom::FnPen;
use sofel_outline::{HintMode, HintTarget, OutlineError, Outlines, Scale, Scratch};

/// The bytes allocated now and the most allocated since the last reset.
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn grow(size: usize) {
    let now = CURRENT
        .fetch_add(size, Ordering::Relaxed)
        .saturating_add(size);
    PEAK.fetch_max(now, Ordering::Relaxed);
}

fn shrink(size: usize) {
    CURRENT.fetch_sub(size, Ordering::Relaxed);
}

// SAFETY: every method hands the request unchanged to `System`, which
// upholds the `GlobalAlloc` contract; the counters only observe sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            grow(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            grow(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with `layout`, as the caller
        // promises for this allocator.
        unsafe { System.dealloc(ptr, layout) };
        shrink(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `ptr`, `layout` and `new_size`
        // passes on to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            grow(new_size);
            shrink(layout.size());
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// I5's bound: 16 MiB besides the font bytes.
const BUDGET: usize = 16 << 20;

/// Runs `load` and returns its result and the most bytes it held at once
/// beyond what was allocated before it.
fn peak<T>(load: impl FnOnce() -> T) -> (T, usize) {
    let base = CURRENT.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let result = load();
    (result, PEAK.load(Ordering::Relaxed).saturating_sub(base))
}

#[test]
fn adr0179_i3_i5_chains_stop_within_budget() {
    let inputs = [
        (
            "comp-D16",
            fonts::chain(16, false),
            OutlineError::InvalidComposite,
        ),
        (
            "comp-D60",
            fonts::chain(60, false),
            OutlineError::InvalidComposite,
        ),
        (
            "compE-D60",
            fonts::chain(60, true),
            OutlineError::InvalidComposite,
        ),
        (
            "cff-D4-K8",
            fonts::cff_d4_k8(),
            OutlineError::InvalidCharString,
        ),
    ];
    for (name, bytes, want) in &inputs {
        let font = Font::new(bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let (drawn, bytes_drawn) = peak(|| {
            let mut scratch = Scratch::default();
            outlines
                .draw(
                    GlyphId(1),
                    Scale::Unscaled,
                    &mut scratch,
                    &mut FnPen(|_| {}),
                )
                .map(|_| ())
        });
        assert_eq!(drawn, Err(*want), "draw {name}");
        assert!(bytes_drawn <= BUDGET, "draw {name}: {bytes_drawn} bytes");
        let (hinted, bytes_hinted) = peak(|| {
            let mut scratch = Scratch::default();
            outlines
                .load_with_hint(
                    GlyphId(1),
                    16,
                    HintMode::NativeV40,
                    HintTarget::Normal,
                    &mut scratch,
                )
                .map(|_| ())
        });
        assert_eq!(hinted, Err(*want), "load_with_hint {name}");
        assert!(
            bytes_hinted <= BUDGET,
            "load_with_hint {name}: {bytes_hinted} bytes"
        );
    }
}
