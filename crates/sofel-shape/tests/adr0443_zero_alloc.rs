//! Allocation check for ADR 0443 I5: warm short horizontal and vertical
//! shaping with a reused `UnicodeBuffer` performs zero heap allocations.
//! The counting allocator serves the whole binary, so this file holds this
//! one test only (ADR 0185).

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod support;

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::build::{self, Buf};

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method delegates unchanged to `std::alloc::System`.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded to `System`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: forwarded to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn count_allocs(f: impl FnOnce()) -> usize {
    let before = ALLOC_EVENTS.load(Ordering::SeqCst);
    f();
    ALLOC_EVENTS.load(Ordering::SeqCst).saturating_sub(before)
}

#[test]
fn adr0443_i5_warm_short_horizontal_and_vertical_zero_alloc() {
    let h_bytes = support::font(
        5,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500; 5],
        vec![(
            b"GSUB",
            support::layout(
                &[(b"DFLT", vec![support::lang(None, &[0])])],
                &[(b"liga", vec![0])],
                &[support::lookup(
                    1,
                    0,
                    vec![support::single_subst(&[(1, 4)])],
                )],
            ),
        )],
    );
    let h_font = Font::for_shaping(&h_bytes, 0).unwrap();
    let h_scale = Scale::unscaled(&h_font);
    let h_plan = ShapePlan::new(
        h_font.default_instance(),
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Latn"),
            language: None,
        },
        &[],
    );

    let mut h_buf = UnicodeBuffer::new();
    for _ in 0..3 {
        h_buf.push_utf8(b"abc", 0, None);
        h_buf = shape(h_font.default_instance(), &h_scale, &h_plan, h_buf).into_unicode();
    }
    let h_allocs = count_allocs(|| {
        for _ in 0..5 {
            h_buf.push_utf8(b"abc", 0, None);
            h_buf = shape(h_font.default_instance(), &h_scale, &h_plan, h_buf).into_unicode();
        }
    });
    assert_eq!(h_allocs, 0, "warm short horizontal allocated {h_allocs}x");

    let v_bytes = support::font(
        4,
        &[(0x4E00, 1), (0x4E01, 2)],
        &[1000; 4],
        vec![
            (b"vhea", build::hhea(4)),
            (
                b"vmtx",
                build::hmtx(&[(1000, 0), (1000, 50), (1000, 40), (1000, 0)], &[]),
            ),
            (b"VORG", build::vorg(1, 880, &[(1, 860), (2, 810)])),
            (
                b"GSUB",
                Buf::new()
                    .u32(0x0001_0000)
                    .u16(10)
                    .u16(10)
                    .u16(10)
                    .u16(0)
                    .done(),
            ),
        ],
    );
    let v_font = Font::for_shaping(&v_bytes, 0).unwrap();
    let v_scale = Scale::unscaled(&v_font);
    let v_plan = ShapePlan::new(
        v_font.default_instance(),
        ResolvedProperties {
            direction: Direction::Ttb,
            script: Script::from_iso15924(b"Hani"),
            language: None,
        },
        &[],
    );

    let mut v_buf = UnicodeBuffer::new();
    for _ in 0..3 {
        v_buf.push_utf8("\u{4E00}\u{4E01}".as_bytes(), 0, None);
        v_buf = shape(v_font.default_instance(), &v_scale, &v_plan, v_buf).into_unicode();
    }
    let v_allocs = count_allocs(|| {
        for _ in 0..5 {
            v_buf.push_utf8("\u{4E00}\u{4E01}".as_bytes(), 0, None);
            v_buf = shape(v_font.default_instance(), &v_scale, &v_plan, v_buf).into_unicode();
        }
    });
    assert_eq!(v_allocs, 0, "warm short vertical allocated {v_allocs}x");
}
