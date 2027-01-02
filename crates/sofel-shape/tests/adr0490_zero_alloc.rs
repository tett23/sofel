//! Zero-allocation tests for root ADR 0490 warm shaping paths.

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

fn assert_warm_zero_alloc(
    label: &str,
    font_bytes: &[u8],
    script: Option<[u8; 4]>,
    direction: Direction,
    cps: &[u32],
) {
    let font = Font::new(font_bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction,
        script: script.map(Script::from_raw_tag),
        language: None,
    };
    let plan = ShapePlan::new(inst, props, &[]);

    let mut buf = UnicodeBuffer::new();
    for &cp in cps {
        buf.push(cp, 0);
    }
    buf.set_flags(BufferFlags::DEFAULT);
    // Warm up caches and buffer backing storage.
    for _ in 0..3 {
        let out = shape(inst, &scale, &plan, buf);
        buf = out.into_unicode();
        for (idx, &cp) in cps.iter().enumerate() {
            buf.push(cp, idx as u32);
        }
        buf.set_flags(BufferFlags::DEFAULT);
    }

    let (allocs, out) = count_allocs(|| shape(inst, &scale, &plan, buf));
    assert_eq!(allocs, 0, "{label}: warm shaping must allocate 0 times");
    drop(out);
}

#[test]
fn adr0490_i5_warm_hot_paths_zero_alloc() {
    // 1. Latn IGNORE_MARKS kerning across skipped marks (`apply_known_pairs::<true>` + `iter_input_synced`).
    let latn_gdef = support::gdef(&[(10, 1), (11, 1), (12, 3), (13, 3)]);
    let latn_gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            2,
            0x0008,
            vec![support::pair_pos(10, 11, -45)],
        )],
    );
    let latn_bytes = support::font(
        16,
        &[(0x61, 10), (0x62, 11), (0x0301, 12), (0x0302, 13)],
        &[500; 16],
        vec![(b"GDEF", latn_gdef), (b"GPOS", latn_gpos)],
    );
    assert_warm_zero_alloc(
        "latn_ignore_marks",
        &latn_bytes,
        Some(*b"Latn"),
        Direction::Ltr,
        &[0x61, 0x0301, 0x0302, 0x62],
    );

    // 2. Hebr short two-mark swap with hoisted SoaColumns / LazyLayoutCache.
    let hebr_gdef = support::gdef(&[(1, 1), (2, 1), (3, 3), (4, 3)]);
    let hebr_gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(
                &[(3, 0, 0), (4, 0, 0)],
                &[(2, 250, 400)],
            )],
        )],
    );
    let hebr_bytes = support::font(
        8,
        &[(0x0020, 1), (0x05E9, 2), (0x05B8, 3), (0x05C1, 4)],
        &[500; 8],
        vec![(b"GDEF", hebr_gdef), (b"GPOS", hebr_gpos)],
    );
    assert_warm_zero_alloc(
        "hebr_short_swap",
        &hebr_bytes,
        Some(*b"Hebr"),
        Direction::Rtl,
        &[0x05E9, 0x05B8, 0x05C1, 0x0020, 0x05E9, 0x05B8, 0x05C1],
    );

    // 3. Default LTR ASCII fast path with `map_ascii_miss` on unmapped space (0x20).
    let ascii_gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -25)])],
    );
    let ascii_bytes = support::font(
        6,
        &[(0x61, 1), (0x62, 2)],
        &[500; 6],
        vec![(b"GPOS", ascii_gpos)],
    );
    assert_warm_zero_alloc(
        "ascii_space_miss",
        &ascii_bytes,
        None,
        Direction::Ltr,
        &[0x61, 0x20, 0x62, 0x20, 0x61, 0x62],
    );
}
