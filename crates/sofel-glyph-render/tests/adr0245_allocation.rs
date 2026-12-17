//! ADR 0245 I5, A2: warm `ColorScratch` COLRv1 rendering avoids
//! reallocations in `PaintMask::edges`, recorded commands, and reused
//! mask/layer pools.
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

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::{Buf, Pt, colr_v1, cpal, glyph_font_with, simple_glyph};
use sofel_color::PaintOptions;
use sofel_font::{Font, read::GlyphId};
use sofel_glyph_render::{ColorGlyph, ColorScratch, render_color_with};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::{BgraImage, Rasterizer};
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

fn paint_transform(
    xx: i32,
    yx: i32,
    xy: i32,
    yy: i32,
    dx: i32,
    dy: i32,
    child: Vec<u8>,
) -> Vec<u8> {
    let mut t = Buf::new().u8(12).u24(7).u24(7 + child.len() as u32).done();
    t.extend(child);
    t.extend(
        Buf::new()
            .i32(xx)
            .i32(yx)
            .i32(xy)
            .i32(yy)
            .i32(dx)
            .i32(dy)
            .done(),
    );
    t
}

fn composite(mode: u8, backdrop: Vec<u8>, source: Vec<u8>) -> Vec<u8> {
    let source_off = 8u32;
    let backdrop_off = source_off + source.len() as u32;
    let mut b = Buf::new()
        .u8(32)
        .u24(source_off)
        .u8(mode)
        .u24(backdrop_off)
        .done();
    b.extend(source);
    b.extend(backdrop);
    b
}

fn colrv1_curved_font() -> Vec<u8> {
    let curved_a = simple_glyph(
        &[&[
            Pt::On(50, 50),
            Pt::Off(500, 10),
            Pt::On(900, 120),
            Pt::Off(960, 500),
            Pt::On(800, 880),
            Pt::Off(400, 960),
            Pt::On(120, 820),
            Pt::Off(20, 420),
        ]],
        false,
        &[],
    );
    let curved_b = simple_glyph(
        &[&[
            Pt::On(140, 160),
            Pt::Off(480, 90),
            Pt::On(820, 220),
            Pt::Off(840, 540),
            Pt::On(520, 820),
            Pt::Off(160, 620),
        ]],
        false,
        &[],
    );
    let glyphs = vec![
        Vec::new(),
        curved_a,
        curved_b,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    ];

    let layer0 = composite(
        3,
        with_child(paint_glyph(1), solid(0, 0x4000)),
        paint_transform(
            0x0000_CCCD,
            0x0000_6666,
            -0x0000_6666,
            0x0000_CCCD,
            40 << 16,
            20 << 16,
            with_child(paint_glyph(2), solid(1, 0x3000)),
        ),
    );
    let layer1 = with_child(paint_glyph(1), with_child(paint_glyph(2), solid(0, 0x4000)));
    let p_complex = Buf::new().u8(1).u8(2).u32(0).done();
    let p_other = composite(
        13,
        with_child(paint_glyph(2), solid(1, 0x4000)),
        with_child(paint_glyph(1), solid(0, 0x2800)),
    );

    let colr = colr_v1(
        &[],
        &[],
        &[layer0, layer1, p_complex, p_other],
        &[(4, 2), (5, 3)],
        &[0, 1],
        &[(
            4,
            5,
            Buf::new().u8(1).i16(0).i16(0).i16(960).i16(960).done(),
        )],
    );
    let cpal = cpal(2, &[0], &[[10, 40, 220, 255], [220, 160, 20, 255]], None);
    glyph_font_with(
        &glyphs,
        false,
        false,
        vec![(b"COLR", colr), (b"CPAL", cpal)],
    )
}

#[test]
fn adr0245_i5_warm_colrv1_render_avoids_edge_and_recording_allocs() {
    let bytes = colrv1_curved_font();
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let options = PaintOptions::default();

    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();
    let mut image = BgraImage::default();

    // Warm up at peak size and peak nesting depth across both glyphs.
    for ppem in [96u16, 32] {
        for gid in [4u32, 5] {
            let res = render_color_with(
                &outlines,
                GlyphId(gid),
                ppem,
                &options,
                &mut scratch,
                &mut color,
                &mut raster,
                &mut image,
            )
            .unwrap();
            assert!(matches!(res, ColorGlyph::Color));
        }
    }

    let a0 = ALLOC_CALLS.load(Ordering::SeqCst);
    let r0 = REALLOC_CALLS.load(Ordering::SeqCst);
    for _ in 0..3 {
        for ppem in [32u16, 96] {
            for gid in [4u32, 5] {
                let res = render_color_with(
                    &outlines,
                    GlyphId(gid),
                    ppem,
                    &options,
                    &mut scratch,
                    &mut color,
                    &mut raster,
                    &mut image,
                )
                .unwrap();
                assert!(matches!(res, ColorGlyph::Color));
            }
        }
    }
    let allocs = ALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(a0);
    let reallocs = REALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(r0);
    assert_eq!(
        (allocs, reallocs),
        (0, 0),
        "expected 0 heap allocations on warm COLRv1 render, got allocs={allocs}, reallocs={reallocs}"
    );
}
