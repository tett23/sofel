//! Root ADR 0428 I2: warmed automatic hinting on reused `Outlines`,
//! `AutoHintCache`, and `Scratch` performs zero heap allocations per glyph
//! (including 4-way collision eviction). The global allocator covers this
//! whole test binary, so this file holds this one test only.
#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::panic)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_outline::{AutoHintCache, HintTarget, Outlines, Scratch};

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
fn adr0428_i2_warm_autohint_allocates_zero_bytes() {
    let Some(data) = fixture("harfbuzz/perf/fonts/Roboto-Regular.ttf") else {
        return;
    };
    let font = Font::new(&data, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let mut cache = AutoHintCache::new(&outlines);
    let mut scratch = Scratch::default();
    let glyphs: Vec<GlyphId> = (1..font.num_glyphs().min(400)).map(GlyphId).collect();

    // Pass 1 (1st miss sets state=1, warms AutoHintCache and Scratch) and
    // Pass 2 (allocates AutoHintedCache and populates all sampled glyphs).
    for _pass in 0..2 {
        for &glyph in &glyphs {
            let _ =
                outlines.load_auto_hinted(glyph, 16, HintTarget::Normal, &mut cache, &mut scratch);
        }
    }
    // Also warm Light style metrics in AutoHintCache so target-switching misses do not allocate style metrics.
    for &glyph in &glyphs {
        let _ = outlines.load_auto_hinted(glyph, 16, HintTarget::Light, &mut cache, &mut scratch);
    }

    let before_events = ALLOC_EVENTS.load(Ordering::SeqCst);
    let before_bytes = ALLOC_BYTES.load(Ordering::SeqCst);
    let mut count = 0usize;
    for &glyph in &glyphs {
        if outlines
            .load_auto_hinted(glyph, 16, HintTarget::Normal, &mut cache, &mut scratch)
            .is_ok()
        {
            count = count.saturating_add(scratch.points().len());
        }
        if outlines
            .load_auto_hinted(glyph, 16, HintTarget::Light, &mut cache, &mut scratch)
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
        "warm automatic hinting and slot evictions must perform zero heap allocations"
    );

    // Warm ppem=20 once into AutoHintCache scaled slots, then measure warm zero-alloc store/hit.
    for &glyph in &glyphs {
        let _ = outlines.load_auto_hinted(glyph, 20, HintTarget::Normal, &mut cache, &mut scratch);
    }
    let before_events2 = ALLOC_EVENTS.load(Ordering::SeqCst);
    let before_bytes2 = ALLOC_BYTES.load(Ordering::SeqCst);
    for &glyph in &glyphs {
        let _ = outlines.load_auto_hinted(glyph, 20, HintTarget::Normal, &mut cache, &mut scratch);
    }
    let events2 = ALLOC_EVENTS.load(Ordering::SeqCst) - before_events2;
    let bytes2 = ALLOC_BYTES.load(Ordering::SeqCst) - before_bytes2;
    assert_eq!((events2, bytes2), (0, 0));
}
