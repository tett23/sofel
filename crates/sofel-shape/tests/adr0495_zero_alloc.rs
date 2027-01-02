//! Zero-allocation test for root ADR 0495 short-run `GSUB Multiple` path.

#![allow(
    unsafe_code,
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod support;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::alloc::System;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::build::Buf;

struct CountingAlloc;

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

// SAFETY: delegates allocation and deallocation directly to `std::alloc::System`.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: `layout` satisfies the `GlobalAlloc::alloc` contract forwarded from the caller.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from a prior `System.alloc` call with matching layout.
        unsafe { System.dealloc(ptr, layout) };
    }
}

fn count_allocs<T>(f: impl FnOnce() -> T) -> (usize, T) {
    ALLOCS.store(0, Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);
    let out = f();
    COUNTING.store(false, Ordering::SeqCst);
    (ALLOCS.load(Ordering::SeqCst), out)
}

#[test]
fn adr0495_i1_gsub_multiple_short_warm_zero_alloc() {
    let gdef_cd = Buf::new().u16(2).u16(2).u16(10).u16(12).u16(1).done();
    let gdef = Buf::new()
        .u32(0x0001_0000)
        .u16(12)
        .u16(0)
        .u16(0)
        .u16(0)
        .bytes(&gdef_cd)
        .done();
    let mult_sub = support::multiple_subst(10, &[11, 12]);
    let gsub = support::simple_layout(&[b"ccmp"], vec![support::lookup(2, 0, vec![mult_sub])]);
    let bytes = support::font(
        32,
        &[(0x0061, 10), (0x0062, 11), (0x0063, 12)],
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub)],
    );
    let font = Font::new(&bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let plan = ShapePlan::new(inst, props, &[]);

    let cps = [0x0061u32, 0x0062, 0x0061, 0x0063];
    let mut buf = UnicodeBuffer::new();
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
    buf.set_flags(BufferFlags::DEFAULT);
    for _ in 0..3 {
        let out = shape(inst, &scale, &plan, buf);
        buf = out.into_unicode();
        for (idx, &cp) in cps.iter().enumerate() {
            buf.push(cp, idx as u32);
        }
        buf.set_flags(BufferFlags::DEFAULT);
    }

    let (allocs, out) = count_allocs(|| shape(inst, &scale, &plan, buf));
    assert_eq!(
        allocs, 0,
        "warm short GSUB Multiple run must not heap-allocate"
    );
    let glyphs: Vec<u32> = out.glyph_infos().iter().map(|g| g.glyph).collect();
    assert_eq!(glyphs, vec![11, 12, 11, 11, 12, 12]);
}
