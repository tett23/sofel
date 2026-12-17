//! ADR 0253 A2, I5: warm `render_glyph_color_into` and
//! `unpremultiply_bgra_to_rgba_into` perform zero heap allocations in steady state.
//! The counting allocator covers this whole test binary, so this file holds
//! this single test only (ADR 0185).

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

use build::{Buf, Pt, colr_v1, cpal, glyph_font_with, simple_glyph};
use sofel_color::PaintOptions;
use sofel_font::{Font, read::GlyphId};
use sofel_glyph_render::{ColorScratch, RenderedImage, render_glyph_color_into};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::{Rasterizer, RgbaImage, unpremultiply_bgra_to_rgba_into};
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

fn square(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<u8> {
    simple_glyph(
        &[&[
            Pt::On(x0, y0),
            Pt::On(x0, y1),
            Pt::On(x1, y1),
            Pt::On(x1, y0),
        ]],
        false,
        &[],
    )
}

fn with_child(mut parent: Vec<u8>, child: Vec<u8>) -> Vec<u8> {
    let n = parent.len() as u32;
    parent[1..4].copy_from_slice(&n.to_be_bytes()[1..]);
    parent.extend(child);
    parent
}

fn solid(palette: u16, alpha: i16) -> Vec<u8> {
    Buf::new().u8(2).u16(palette).i16(alpha).done()
}

fn paint_glyph(g: u16) -> Vec<u8> {
    Buf::new().u8(10).u24(0).u16(g).done()
}

#[test]
fn adr0253_a2_i5_warm_render_and_unpremultiply_zero_alloc() {
    let glyphs = vec![
        Vec::new(),
        square(50, 50, 450, 450),
        square(80, 80, 320, 320),
    ];
    let cpal = cpal(1, &[0], &[[10, 80, 220, 200], [200, 120, 30, 180]], None);
    let layer0 = with_child(paint_glyph(1), solid(0, 0x4000));
    let layer1 = with_child(paint_glyph(2), solid(1, 0x4000));
    let layers = Buf::new().u8(1).u8(2).u32(0).done();
    let clip_big = Buf::new().u8(1).i16(0).i16(0).i16(500).i16(500).done();
    let clip_small = Buf::new().u8(1).i16(40).i16(40).i16(360).i16(360).done();
    let colr = colr_v1(
        &[],
        &[],
        &[layers, layer0, layer1],
        &[(1, 0), (2, 2)],
        &[1, 2],
        &[(1, 1, clip_big), (2, 2, clip_small)],
    );
    let bytes = glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());

    let options = PaintOptions::default();
    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();
    let mut out = RenderedImage::Rgba(RgbaImage::default());

    // Warmup both glyphs (larger glyph first so buffers are sized for peak).
    render_glyph_color_into(
        &outlines,
        GlyphId(1),
        64,
        &options,
        false,
        &mut scratch,
        &mut color,
        &mut raster,
        &mut out,
    )
    .unwrap();
    render_glyph_color_into(
        &outlines,
        GlyphId(2),
        64,
        &options,
        false,
        &mut scratch,
        &mut color,
        &mut raster,
        &mut out,
    )
    .unwrap();

    let bgra = vec![64u8; 32 * 32 * 4];
    let mut rgba_out = Vec::with_capacity(32 * 32 * 4);
    unpremultiply_bgra_to_rgba_into(&bgra, 32, 32, 32 * 4, &mut rgba_out);

    ALLOC_CALLS.store(0, Ordering::SeqCst);
    REALLOC_CALLS.store(0, Ordering::SeqCst);

    for _ in 0..32 {
        render_glyph_color_into(
            &outlines,
            GlyphId(1),
            64,
            &options,
            false,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut out,
        )
        .unwrap();
        render_glyph_color_into(
            &outlines,
            GlyphId(2),
            64,
            &options,
            false,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut out,
        )
        .unwrap();
        unpremultiply_bgra_to_rgba_into(&bgra, 32, 32, 32 * 4, &mut rgba_out);
    }

    assert_eq!(ALLOC_CALLS.load(Ordering::SeqCst), 0);
    assert_eq!(REALLOC_CALLS.load(Ordering::SeqCst), 0);
}
