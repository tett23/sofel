//! Zero-allocation tests for root ADR 0492 warm `apply_known_marks` path.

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
fn adr0492_i4_warm_apply_known_marks_zero_alloc() {
    let gdef = support::gdef(&[(10, 1), (20, 3), (21, 3)]);
    let gpos = support::simple_layout(
        &[b"mark", b"mkmk"],
        vec![
            support::lookup(
                4,
                0,
                vec![support::mark_base(
                    &[(20, 10, 20), (21, 5, 15)],
                    &[(10, 200, 600)],
                )],
            ),
            support::lookup(
                6,
                0,
                vec![support::mark_base(&[(21, 0, -30)], &[(20, 0, 100)])],
            ),
        ],
    );
    let bytes = support::font(
        32,
        &[(0x61, 10), (0x0300, 20), (0x0301, 21)],
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GPOS", gpos)],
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

    let cps = [0x61u32, 0x0300, 0x0301, 0x61, 0x0300];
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
    assert_eq!(allocs, 0, "warm apply_known_marks must allocate 0 times");
    let got: Vec<u32> = out.glyph_infos().iter().map(|g| g.glyph).collect();
    assert_eq!(got, &[10, 20, 21, 10, 20]);
    let pos1 = out.glyph_positions().get(1).copied().unwrap();
    assert_eq!((pos1.x_offset, pos1.y_offset), (-310, 580));
    let pos2 = out.glyph_positions().get(2).copied().unwrap();
    assert_eq!((pos2.x_offset, pos2.y_offset), (-310, 710));
}
