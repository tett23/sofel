//! Allocation bounds for warmed 1-pass streaming `Outlines::draw` and
//! `DarkeningTape` reverse-winding CFF darkening (ADR 0254 I2, A2), measured
//! by a counting global allocator (ADR 0185).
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

use Cs::{I, Op};
use build::{
    Buf, Cff1Spec, Cs, Pt, cff1, charstring, glyph_font, glyph_font_with, otto_font, simple_glyph,
};
use sofel_font::Font;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::{Location, Variation};
use sofel_geom::FnPen;
use sofel_outline::{HintMode, HintProperties, HintTarget, Outlines, Scale, Scratch};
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
fn adr0254_i2_a2_warm_streaming_draw_and_darkening_tape_allocate_zero() {
    let glyf_bytes = glyph_font(
        &[
            Vec::new(),
            simple_glyph(
                &[&[
                    Pt::On(0, 0),
                    Pt::Off(100, 300),
                    Pt::On(200, 0),
                    Pt::On(200, 500),
                    Pt::On(0, 500),
                ]],
                false,
                &[],
            ),
        ],
        false,
        false,
    );
    let glyf_font = Font::new(&glyf_bytes, 0).unwrap();
    let glyf_outlines = Outlines::new(glyf_font.default_instance());

    let var_fvar = Buf::new()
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
    let var_tuple = [2u8, 1, 0, 2, 1, 10, 20, 1, 5, 10]; // private points 0, 2
    let var_gvar = Buf::new()
        .u32(0x0001_0000)
        .u16(1)
        .u16(0)
        .u32(20)
        .u16(2)
        .u16(0)
        .u32(26)
        .u16(0)
        .u16(0)
        .u16(((10 + var_tuple.len() + 1) / 2) as u16)
        .u16(1)
        .u16(10)
        .u16(var_tuple.len() as u16)
        .u16(0x8000 | 0x2000)
        .i16(0x4000)
        .bytes(&var_tuple)
        .done();
    let var_glyf_bytes = glyph_font_with(
        &[
            Vec::new(),
            simple_glyph(
                &[&[
                    Pt::On(0, 0),
                    Pt::On(100, 0),
                    Pt::On(100, 100),
                    Pt::On(0, 100),
                ]],
                false,
                &[],
            ),
        ],
        false,
        false,
        vec![(b"fvar", var_fvar), (b"gvar", var_gvar)],
    );
    let var_glyf_font = Font::new(&var_glyf_bytes, 0).unwrap();
    let mut var_loc = Location::new(
        &var_glyf_font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    var_loc.prepare(&var_glyf_font);
    let var_glyf_outlines = Outlines::new(var_glyf_font.instance(&var_loc));

    // Clockwise square (negative winding_momentum) with hstem + hintmask to exercise DarkeningTape.
    let cw_square = charstring(&[
        I(0),
        I(20),
        Op(1), // hstem (0..20)
        I(480),
        I(20),
        Op(1), // hstem (500..520)
        Op(19),
        Cs::Raw(vec![0x80]), // hintmask
        I(0),
        I(0),
        Op(21), // rmoveto (0, 0)
        I(500),
        Op(7), // vlineto (0, 500)
        I(500),
        Op(6), // hlineto (500, 500)
        I(-500),
        Op(7),  // vlineto (500, 0)
        Op(14), // endchar
    ]);
    let cff_spec = Cff1Spec::new(vec![charstring(&[Op(14)]), cw_square]);
    let cff_bytes = otto_font(2, vec![(b"CFF ", cff1(&cff_spec))]);
    let cff_font = Font::new(&cff_bytes, 0).unwrap();
    let cff_outlines = Outlines::new(cff_font.default_instance());

    let mut scratch = Scratch::default();
    let mut props = HintProperties::default();
    props.cff.no_stem_darkening = false;

    // Warm up caches and Scratch capacities.
    let _ = glyf_outlines
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|_| {}),
        )
        .unwrap();
    let _ = var_glyf_outlines
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|_| {}),
        )
        .unwrap();
    let _ = cff_outlines
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|_| {}),
        )
        .unwrap();
    let _ = cff_outlines
        .load_with_hint_properties(
            GlyphId(1),
            16,
            HintMode::NativeV40,
            HintTarget::Normal,
            &mut scratch,
            &props,
        )
        .unwrap();

    let (_, glyf_events, glyf_bytes_alloc) = count_allocs(|| {
        for _ in 0..8 {
            let _ = glyf_outlines
                .draw(
                    GlyphId(1),
                    Scale::Unscaled,
                    &mut scratch,
                    &mut FnPen(|_| {}),
                )
                .unwrap();
        }
    });
    assert_eq!(
        (glyf_events, glyf_bytes_alloc),
        (0, 0),
        "warmed 1-pass simple glyf draw must perform zero heap allocations"
    );

    let (_, var_glyf_events, var_glyf_bytes_alloc) = count_allocs(|| {
        for _ in 0..8 {
            let _ = var_glyf_outlines
                .draw(
                    GlyphId(1),
                    Scale::Unscaled,
                    &mut scratch,
                    &mut FnPen(|_| {}),
                )
                .unwrap();
        }
    });
    assert_eq!(
        (var_glyf_events, var_glyf_bytes_alloc),
        (0, 0),
        "warmed 1-pass variable simple glyf draw must perform zero heap allocations"
    );

    let (_, cff_events, cff_bytes_alloc) = count_allocs(|| {
        for _ in 0..8 {
            let _ = cff_outlines
                .draw(
                    GlyphId(1),
                    Scale::Unscaled,
                    &mut scratch,
                    &mut FnPen(|_| {}),
                )
                .unwrap();
        }
    });
    assert_eq!(
        (cff_events, cff_bytes_alloc),
        (0, 0),
        "warmed 1-pass CFF draw must perform zero heap allocations"
    );

    let (_, dark_events, dark_bytes_alloc) = count_allocs(|| {
        for _ in 0..8 {
            let _ = cff_outlines
                .load_with_hint_properties(
                    GlyphId(1),
                    16,
                    HintMode::NativeV40,
                    HintTarget::Normal,
                    &mut scratch,
                    &props,
                )
                .unwrap();
        }
    });
    assert_eq!(
        (dark_events, dark_bytes_alloc),
        (0, 0),
        "warmed CFF darkened reverse-winding draw must perform zero heap allocations"
    );
}
