//! Allocation check for ADR 0452 I3: warm shaping across PairPos (PairCache),
//! VORG vertical single-pass (VerticalCache), and nested Context/ChainContext (lazy iter_context sync)
//! must allocate 0 heap bytes on buffer reuse.
//! The counting allocator serves the whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::indexing_slicing
)]

#[path = "support/chain.rs"]
mod chain;
mod support;

use chain::simple_rule;

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::build::Buf;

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
fn adr0452_i3_warm_pair_vorg_and_nested_context_zero_alloc() {
    let ctx1 = chain::context_glyphs(
        &[1],
        &[chain::rule_set(&[Some(simple_rule(&[2], &[(0, 1)]))])],
        &[Some(0)],
    );
    let gsub = support::simple_layout(
        &[b"calt"],
        vec![
            support::lookup(5, 0, vec![ctx1]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 3)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(3, 2, -30)])],
    );
    let vhea = Buf::new()
        .u32(0x0001_0000)
        .i16(500)
        .i16(-500)
        .i16(0)
        .i16(1000)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .u16(8)
        .done();
    let mut vmtx = Buf::new();
    for g in 0..8u16 {
        vmtx = vmtx.u16(900 + g * 10).i16(50);
    }
    let vorg = Buf::new().u16(1).u16(0).i16(880).u16(0).done();
    let font_bytes = support::font(
        16,
        &[(0x61, 1), (0x62, 2), (0x63, 4)],
        &[600; 16],
        vec![
            (b"GSUB", gsub),
            (b"GPOS", gpos),
            (b"vhea", vhea),
            (b"vmtx", vmtx.done()),
            (b"VORG", vorg),
        ],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan_ltr = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let plan_ttb = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Hani"),
            language: None,
            direction: Direction::Ttb,
        },
        &[],
    );

    let mut buf = UnicodeBuffer::new();
    for _ in 0..3 {
        buf.push_utf8(b"abcabc", 0, None);
        buf = shape(font.default_instance(), &scale, &plan_ltr, buf).into_unicode();
        buf.push_utf8("日本語abc".as_bytes(), 0, None);
        buf = shape(font.default_instance(), &scale, &plan_ttb, buf).into_unicode();
    }

    let mut buf = Some(buf);
    let allocs = count_allocs(|| {
        let mut b = buf.take().unwrap();
        b.push_utf8(b"abcabc", 0, None);
        b = shape(font.default_instance(), &scale, &plan_ltr, b).into_unicode();
        b.push_utf8("日本語abc".as_bytes(), 0, None);
        b = shape(font.default_instance(), &scale, &plan_ttb, b).into_unicode();
        buf = Some(b);
    });
    assert_eq!(allocs, 0, "warm buffer reuse must not allocate");
}
