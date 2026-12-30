//! Allocation bounds for warmed `HbExtents::glyph_extents_with_scratch` and
//! `HbExtents::scaled_glyph_extents_with_scratch` (root ADR 0419 I3), measured by
//! a counting global allocator (root ADR 0185).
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

use build::{
    Args, Buf, Pt, SCALED_COMPONENT_OFFSET, USE_MY_METRICS, Xf, comp, composite_glyph,
    glyph_font_with, simple_glyph,
};
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::{Location, Variation};
use sofel_font::{Font, GlyphScratch, HbScale};
use sofel_outline::HbExtents;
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

fn var_glyf_font() -> Vec<u8> {
    let g1 = simple_glyph(
        &[&[
            Pt::On(10, 0),
            Pt::On(110, 0),
            Pt::On(110, 200),
            Pt::On(10, 200),
        ]],
        false,
        &[],
    );
    let g2 = simple_glyph(
        &[&[Pt::On(0, 50), Pt::On(80, 150), Pt::On(160, 50)]],
        false,
        &[],
    );
    let mut c1 = comp(1, Args::Xy(20, 10));
    c1.flags = USE_MY_METRICS;
    let mut c2 = comp(2, Args::Xy(40, -10));
    c2.flags = SCALED_COMPONENT_OFFSET;
    c2.xf = Xf::Scale(0x2000);
    let g3 = composite_glyph(&[c1, c2], [0, 0, 200, 210], false);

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

    let g1_tuple = [2u8, 1, 0, 2, 1, 10, 40, 1, 0, 5];
    let g2_tuple = [0u8, 6, 0, 40, 0, 0, 0, 0, 0, 0x86];
    let g3_tuple = [0u8, 5, 0, 40, 0, 0, 0, 0, 0x85];

    let make_glyph_var = |tuple: &[u8]| -> Vec<u8> {
        let mut v = Buf::new()
            .u16(1)
            .u16(10)
            .u16(tuple.len() as u16)
            .u16(0x8000 | 0x2000)
            .i16(0x4000)
            .bytes(tuple)
            .done();
        if v.len() % 2 != 0 {
            v.push(0);
        }
        v
    };
    let gv1 = make_glyph_var(&g1_tuple);
    let gv2 = make_glyph_var(&g2_tuple);
    let gv3 = make_glyph_var(&g3_tuple);

    let o2 = (gv1.len() / 2) as u32;
    let o3 = o2 + (gv2.len() / 2) as u32;
    let o4 = o3 + (gv3.len() / 2) as u32;
    let data_offset: u32 = 20 + 5 * 2;
    let gvar = Buf::new()
        .u32(0x0001_0000)
        .u16(1)
        .u16(0)
        .u32(data_offset)
        .u16(4)
        .u16(0)
        .u32(data_offset)
        .u16(0)
        .u16(0)
        .u16(o2 as u16)
        .u16(o3 as u16)
        .u16(o4 as u16)
        .bytes(&gv1)
        .bytes(&gv2)
        .bytes(&gv3)
        .done();

    glyph_font_with(
        &[Vec::new(), g1, g2, g3],
        false,
        false,
        vec![(b"fvar", fvar), (b"gvar", gvar)],
    )
}

#[test]
fn adr0419_i3_warm_hb_extents_with_scratch_allocates_zero() {
    let bytes = var_glyf_font();
    let font = Font::new(&bytes, 0).unwrap();
    let wght = Variation {
        tag: Tag::new(b"wght"),
        value: 650.0,
    };
    let raw_loc = Location::new(&font, None, &[wght]);
    let mut prep_loc = raw_loc.clone();
    prep_loc.prepare(&font);
    let scale = HbScale::for_font(&font, 24, 24);

    for (label, boxes) in [
        ("prepared", HbExtents::new(font.instance(&prep_loc))),
        ("unprepared", HbExtents::new(font.instance(&raw_loc))),
    ] {
        let mut scratch = GlyphScratch::default();
        // Warm up across all glyphs (empty, simple, composite).
        for g in 0..font.num_glyphs() {
            let gid = GlyphId(g);
            let _ = boxes.glyph_extents_with_scratch(gid, &mut scratch);
            let _ = boxes.scaled_glyph_extents_with_scratch(gid, &scale, &mut scratch);
        }

        let (_, events, bytes_alloc) = count_allocs(|| {
            for _ in 0..8 {
                for g in 0..font.num_glyphs() {
                    let gid = GlyphId(g);
                    let unscaled = boxes.glyph_extents_with_scratch(gid, &mut scratch);
                    let scaled = boxes.scaled_glyph_extents_with_scratch(gid, &scale, &mut scratch);
                    std::hint::black_box((unscaled, scaled));
                }
            }
        });
        assert_eq!(
            (events, bytes_alloc),
            (0, 0),
            "{label}: warmed HbExtents::glyph_extents_with_scratch must perform zero heap allocations"
        );
    }
}
