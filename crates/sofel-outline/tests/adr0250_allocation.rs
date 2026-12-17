//! Root ADR 0250 I3: warmed native TrueType hinting on reused `Outlines`
//! and `Scratch` performs zero heap allocations per glyph (root ADR 0185).
//! The global allocator covers this whole test binary, so this file holds
//! this one test only.
#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_outline::{HintTarget, Outlines, Scratch};

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record(size: usize) {
    ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
    ALLOC_BYTES.fetch_add(size, Ordering::SeqCst);
}

// SAFETY: every method passes its arguments unchanged to `std::alloc::System`,
// which upholds the `GlobalAlloc` contract; the atomics only count allocations.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: caller upholds `layout`; forwarded to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: caller upholds `layout`; forwarded to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr` and `layout` come from `System`; new_size is forwarded.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            record(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn fixture(relative_path: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"));
    let path = dir.join(relative_path);
    let Ok(data) = std::fs::read(&path) else {
        assert!(
            std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "missing {}",
            path.display()
        );
        return None;
    };
    Some(data)
}

#[test]
fn adr0250_i3_warm_tt_hint_allocates_zero_bytes() {
    let Some(data) = fixture("harfbuzz/perf/fonts/Roboto-Regular.ttf") else {
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    let glyphs: Vec<GlyphId> = (1..font.num_glyphs().min(300)).map(GlyphId).collect();

    // Warm up both the native size cache (2 slots: Normal v40 + Mono v35)
    // and the per-glyph `Scratch` work buffers across all sampled glyphs
    // (including composite glyphs).
    for &glyph in &glyphs {
        let _ = outlines.load_truetype_v40(glyph, 16, HintTarget::Normal, &mut scratch);
        let _ = outlines.load_truetype_v35_with_advance(glyph, 16, HintTarget::Mono, &mut scratch);
    }

    let before_events = ALLOC_EVENTS.load(Ordering::SeqCst);
    let before_bytes = ALLOC_BYTES.load(Ordering::SeqCst);
    let mut count = 0usize;
    for &glyph in &glyphs {
        if outlines
            .load_truetype_v40(glyph, 16, HintTarget::Normal, &mut scratch)
            .is_ok()
        {
            count = count.saturating_add(scratch.points().len());
        }
        if outlines
            .load_truetype_v35_with_advance(glyph, 16, HintTarget::Mono, &mut scratch)
            .is_ok()
        {
            count = count.saturating_add(scratch.points().len());
        }
    }
    let events = ALLOC_EVENTS.load(Ordering::SeqCst) - before_events;
    let bytes = ALLOC_BYTES.load(Ordering::SeqCst) - before_bytes;

    assert!(count > 0);
    assert_eq!(
        (events, bytes),
        (0, 0),
        "warm native TrueType hinting must perform zero heap allocations"
    );
}
