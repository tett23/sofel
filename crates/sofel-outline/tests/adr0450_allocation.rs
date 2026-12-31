//! Allocation bounds for `CompositeChildCache` in `Scratch` (root ADR 0450 I2, I3),
//! measured by a counting global allocator (ADR 0185).
//! The allocator serves the whole binary, so this file holds this one test only.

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

use build::{Buf, Pt, glyph_font_with, simple_glyph};
use sofel_font::Font;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::{Location, Variation};
use sofel_geom::FnPen;
use sofel_outline::{Outlines, Scale, Scratch};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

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
fn adr0450_i2_i3_composite_child_cache_warm_zero_alloc() {
    // Simple glyphs 1, 2, 3, and composites 4..6 referencing them (including same-bucket collisions).
    let rect = simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::On(100, 0),
            Pt::On(100, 100),
            Pt::On(0, 100),
        ]],
        false,
        &[],
    );
    let composite_of = |c0: u16, c1: u16| {
        Buf::new()
            .i16(-1)
            .i16(0)
            .i16(0)
            .i16(300)
            .i16(300)
            .u16(0x0200 | 0x0002 | 0x0020)
            .u16(c0)
            .u8(0)
            .u8(0)
            .u16(0x0002)
            .u16(c1)
            .u8(20)
            .u8(10)
            .done()
    };
    let mut glyphs = vec![Vec::new()];
    // Create 1,100 simple glyphs so we can trigger 2-way bucket collisions and ring eviction.
    for _ in 0..1100 {
        glyphs.push(rect.clone());
    }
    let comp_base = glyphs.len() as u32;
    // GIDs 1, 611, 988 all map to bucket 316 under `(g * 0x9E37_79B1 >> 23) & 0x1ff`.
    glyphs.push(composite_of(1, 2));
    glyphs.push(composite_of(611, 988));
    glyphs.push(composite_of(1, 3));

    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(400 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let bytes = glyph_font_with(&glyphs, false, false, vec![(b"fvar", fvar)]);
    let font = Font::new(&bytes, 0).unwrap();
    let mut loc1 = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 500.0,
        }],
    );
    loc1.prepare(&font);
    let mut loc2 = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 700.0,
        }],
    );
    loc2.prepare(&font);

    let o1 = Outlines::new(font.instance(&loc1));
    let o2 = Outlines::new(font.instance(&loc2));
    let mut scratch = Scratch::default();

    // Standalone simple glyph must NOT allocate CompositeChildCache (~184 KiB).
    let (_, _, simple_bytes) = count_allocs(|| {
        for _ in 0..4 {
            o1.draw(
                GlyphId(1),
                Scale::Unscaled,
                &mut scratch,
                &mut FnPen(|_| {}),
            )
            .unwrap();
        }
    });
    // After 1st simple draw (Scratch::decoded), repeated simple draws allocate zero.
    let (_, simple_warm_events, simple_warm_bytes) = count_allocs(|| {
        o1.draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|_| {}),
        )
        .unwrap();
    });
    assert_eq!((simple_warm_events, simple_warm_bytes), (0, 0));
    assert!(
        simple_bytes < 32_768,
        "standalone simple glyph unexpectedly allocated {simple_bytes} bytes"
    );

    // First composite draw allocates CompositeChildCache (~184 KiB).
    let (_, first_comp_events, first_comp_bytes) = count_allocs(|| {
        o1.draw(
            GlyphId(comp_base),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|_| {}),
        )
        .unwrap();
    });
    assert!(
        first_comp_events >= 1 && first_comp_bytes >= 150_000,
        "expected lazy allocation of CompositeChildCache on first composite child, got ({first_comp_events}, {first_comp_bytes})"
    );
    assert!(
        first_comp_bytes <= 260_000,
        "CompositeChildCache exceeded expected ~184 KiB bound: {first_comp_bytes}"
    );

    // Pre-warm scratch vectors for 2-component composite capacity if needed, then verify 0 allocs across:
    // repeated draws, 2-way bucket collisions, scale switch, and location switch!
    for gid in [comp_base, comp_base + 1, comp_base + 2] {
        o1.draw(
            GlyphId(gid),
            Scale::pixels(&font, 48, 48),
            &mut scratch,
            &mut FnPen(|_| {}),
        )
        .unwrap();
    }
    let (_, warm_events, warm_bytes) = count_allocs(|| {
        for _ in 0..4 {
            for gid in [comp_base, comp_base + 1, comp_base + 2] {
                o1.draw(
                    GlyphId(gid),
                    Scale::Unscaled,
                    &mut scratch,
                    &mut FnPen(|_| {}),
                )
                .unwrap();
                o2.draw(
                    GlyphId(gid),
                    Scale::pixels(&font, 48, 48),
                    &mut scratch,
                    &mut FnPen(|_| {}),
                )
                .unwrap();
            }
        }
    });
    assert_eq!(
        (warm_events, warm_bytes),
        (0, 0),
        "warmed composite child cache must allocate zero bytes on hits, collisions, and context switches"
    );
}
