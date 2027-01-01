//! Allocation check for ADR 0472 I7: warm shaping across `GPOS` `len <= 1` skip,
//! `tables_synced`, `add_utf` single-chunk + `Utf8::add_context`, fused non-ASCII
//! `substitute_pre_short_cached`, and `!deep` `props == 0` neighbor fast paths
//! performs zero heap allocations on a reused `UnicodeBuffer`.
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

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};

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
fn adr0472_i7_warm_fast_paths_zero_alloc() {
    let cmap = [(0x3042, 1), (0x3044, 2), (0x3046, 3)]; // あいう
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1)]);
    let chain_sub = chain::context_glyphs(
        &[1],
        &[chain::rule_set(&[Some(chain::chain_rule(
            &[],
            &[],
            &[2],
            &[(0, 1)],
        ))])],
        &[Some(0)],
    );
    let gsub = support::simple_layout(
        &[b"calt", b"calt"],
        vec![
            support::lookup(6, 0, vec![chain_sub]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 3)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -20)])],
    );
    let bytes = support::font(
        5,
        &cmap,
        &[500; 5],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Hira"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let warmup = "あいう".repeat(32);
    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        buf.push_utf8(warmup.as_bytes(), 0, None);
        buf = shape(font.default_instance(), &scale, &plan, buf).into_unicode();
        buf.push_utf8("あいう".as_bytes(), 0, Some(3));
        buf = shape(font.default_instance(), &scale, &plan, buf).into_unicode();
        buf.push_utf8("あ".as_bytes(), 0, None);
        buf = shape(font.default_instance(), &scale, &plan, buf).into_unicode();
    }

    let mut opt_buf = Some(buf);
    let allocs = count_allocs(|| {
        let mut b = opt_buf.take().unwrap();
        for _ in 0..8 {
            b.push_utf8("あ".as_bytes(), 0, None);
            b = shape(font.default_instance(), &scale, &plan, b).into_unicode();
            b.push_utf8("あいう".as_bytes(), 0, Some(3));
            b = shape(font.default_instance(), &scale, &plan, b).into_unicode();
            b.push_utf8("あいう".as_bytes(), 0, None);
            b = shape(font.default_instance(), &scale, &plan, b).into_unicode();
        }
        opt_buf = Some(b);
    });
    assert_eq!(allocs, 0, "expected 0 allocs on warm ADR 0472 fast paths");
}
