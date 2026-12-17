//! Allocation bound check for ADR 0244 A2 (`render_text_color_with` and
//! `render_glyph_color_into` reuse `ShapePlan` and `BgraImage` pixel buffers
//! across glyphs), measured by a counting global allocator (ADR 0185). The
//! allocator serves the whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-shape/tests/support/mod.rs"]
#[allow(dead_code)]
mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_color::{PaintOptions, Palette};
use sofel_font::Font;
use sofel_font::geom::Color;
use sofel_font::read::GlyphId;
use sofel_glyph_render::{
    ColorScratch, RenderedImage, render_glyph_color_into, render_text_color, render_text_color_with,
};
use sofel_outline::{Outlines, Scratch};
use sofel_raster::Rasterizer;
use sofel_shape::{Direction, ResolvedProperties, Script, ShapePlan};
use support::build::{
    Buf, HeadSpec, Pt, cmap, cmap12_13, colr_v1, cpal, glyf_loca, head, hhea, hmtx, maxp05, sfnt,
    simple_glyph,
};

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
static MAX_SINGLE: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record(size: usize) {
    ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
    ALLOC_BYTES.fetch_add(size, Ordering::SeqCst);
    MAX_SINGLE.fetch_max(size, Ordering::SeqCst);
}

// SAFETY: every method delegates unchanged to `std::alloc::System`, which
// upholds the `GlobalAlloc` contract; the counters only observe allocations.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract passes to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract passes to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract passes to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            record(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn rect_glyph(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<u8> {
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

fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    MAX_SINGLE.store(0, Ordering::SeqCst);
    let e0 = ALLOC_EVENTS.load(Ordering::SeqCst);
    let b0 = ALLOC_BYTES.load(Ordering::SeqCst);
    let res = f();
    let e1 = ALLOC_EVENTS.load(Ordering::SeqCst);
    let b1 = ALLOC_BYTES.load(Ordering::SeqCst);
    let max_single = MAX_SINGLE.load(Ordering::SeqCst);
    (res, e1 - e0, b1 - b0, max_single)
}

#[test]
fn adr0244_a2_render_text_color_with_reuses_plan_and_bgra_pixels() {
    // 1000 upem, 50 ppem => 1000 units = 50 px.
    // Large glyph 'B': 1200x1200 -> 60x60 px => 14,400 B BgraImage.
    // Small glyph 'S': 400x400 -> 20x20 px => 1,600 B BgraImage.
    let glyphs = vec![
        Vec::new(),                   // 0: .notdef
        Vec::new(),                   // 1: ' '
        Vec::new(),                   // 2: 'B' COLRv1 large
        Vec::new(),                   // 3: 'S' COLRv1 small
        rect_glyph(0, 0, 1200, 1200), // 4: large rect
        rect_glyph(0, 0, 400, 400),   // 5: small rect
    ];
    let (glyf, loca) = glyf_loca(&glyphs, false);

    let mut p_large = Buf::new().u8(10).u24(0).u16(4).done();
    let solid_red = Buf::new().u8(2).u16(0).i16(0x4000).done();
    let off = p_large.len() as u32;
    p_large[1..4].copy_from_slice(&off.to_be_bytes()[1..]);
    p_large.extend_from_slice(&solid_red);

    let mut p_small = Buf::new().u8(10).u24(0).u16(5).done();
    let solid_green = Buf::new().u8(2).u16(1).i16(0x4000).done();
    let off = p_small.len() as u32;
    p_small[1..4].copy_from_slice(&off.to_be_bytes()[1..]);
    p_small.extend_from_slice(&solid_green);

    let colr = colr_v1(&[], &[], &[p_large, p_small], &[(2, 0), (3, 1)], &[], &[]);
    let cpal_t = cpal(2, &[0], &[[0, 0, 255, 255], [0, 255, 0, 255]], None);
    // Include 100 GSUB lookups so ShapePlan::new dominates fresh allocations if rebuilt.
    let mut lookups = Vec::new();
    for _ in 0..100 {
        lookups.push(support::lookup(
            1,
            0,
            vec![support::single_subst(&[(4, 4)])],
        ));
    }
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"liga", (0..100).collect())],
        &lookups,
    );
    let hmtx_pairs = vec![(500, 0), (200, 0), (1200, 0), (400, 0), (1200, 0), (400, 0)];
    let mut tables = vec![
        (
            b"cmap",
            cmap(&[(
                3,
                10,
                cmap12_13(12, &[(0x20, 0x20, 1), (0x42, 0x42, 2), (0x53, 0x53, 3)]),
            )]),
        ),
        (b"GSUB", gsub),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(hmtx_pairs.len() as u16)),
        (b"hmtx", hmtx(&hmtx_pairs, &[])),
        (b"maxp", maxp05(glyphs.len() as u16)),
        (b"COLR", colr),
        (b"CPAL", cpal_t),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    tables.sort_by_key(|t| *t.0);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let ppem = 50u16;
    let opts = PaintOptions {
        palette: Palette::Font(0),
        foreground: Color::new(0, 0, 0, 255),
        ppem,
    };

    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_iso15924(b"Latn").unwrap()),
        language: None,
    };
    let plan = ShapePlan::new(font.default_instance(), props, &[]);
    let mut scratch = Scratch::default();
    let mut color = ColorScratch::default();
    let mut raster = Rasterizer::new();

    // 1. Warm up ColorScratch & RenderedImage on the 60x60 (14,400 B) glyph 'B'.
    let mut reused_glyph = RenderedImage::Rgba(Default::default());
    render_glyph_color_into(
        &outlines,
        GlyphId(2),
        ppem,
        &opts,
        true,
        &mut scratch,
        &mut color,
        &mut raster,
        &mut reused_glyph,
    )
    .unwrap();

    // 2. Drawing the smaller 20x20 (1,600 B) glyph 'S' with `render_glyph_color_into`
    // reuses both `ColorScratch::bgra` and `reused_glyph` without any >= 1,600 B allocation.
    let (_, _, _, max_single_glyph) = measure(|| {
        render_glyph_color_into(
            &outlines,
            GlyphId(3),
            ppem,
            &opts,
            true,
            &mut scratch,
            &mut color,
            &mut raster,
            &mut reused_glyph,
        )
        .unwrap();
    });
    assert!(
        max_single_glyph < 1600,
        "steady render_glyph_color_into allocated a pixel buffer: max_single={max_single_glyph}"
    );

    // 3. `render_text_color_with` avoids ShapePlan rebuild and steady BgraImage reallocation.
    let (fresh_img, fresh_events, fresh_bytes, _) =
        measure(|| render_text_color(&outlines, ppem, &opts, true, "BSSS", &[], None).unwrap());
    let (reused_img, reused_events, reused_bytes, _) = measure(|| {
        render_text_color_with(
            &outlines,
            &plan,
            ppem,
            &opts,
            true,
            "BSSS",
            &mut scratch,
            &mut color,
            &mut raster,
        )
        .unwrap()
    });
    assert_eq!(reused_img, fresh_img);
    assert!(
        reused_events * 2 < fresh_events && reused_bytes < fresh_bytes / 2,
        "expected render_text_color_with to avoid ShapePlan and BgraImage allocs: fresh=({fresh_events}, {fresh_bytes}), reused=({reused_events}, {reused_bytes})"
    );
}
