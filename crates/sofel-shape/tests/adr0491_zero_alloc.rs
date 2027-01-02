//! Zero-allocation tests for root ADR 0491 warm shaping paths.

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
    expected_glyphs: &[u32],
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
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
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
    let got: Vec<u32> = out.glyph_infos().iter().map(|g| g.glyph).collect();
    assert_eq!(got, expected_glyphs, "{label}: output glyphs mismatch");
}

#[test]
fn adr0491_i4_warm_ligature_and_default_ignorable_zero_alloc() {
    // 1. Single GSUB Ligature lookup on short warm buffer (`apply_short_ligature_soa`).
    let lig_gdef = support::gdef(&[(10, 1), (11, 1), (20, 2)]);
    let lig_gsub = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(10, &[(&[11], 20)])],
        )],
    );
    let lig_bytes = support::font(
        24,
        &[(0x66, 10), (0x69, 11)],
        &[500; 24],
        vec![(b"GDEF", lig_gdef), (b"GSUB", lig_gsub)],
    );
    assert_warm_zero_alloc(
        "short_ligature_soa",
        &lig_bytes,
        Some(*b"Latn"),
        Direction::Ltr,
        &[0x66, 0x69, 0x66, 0x69],
        &[20, 20],
    );

    // 2. Buffer with default ignorable (ZWJ) exercising `digest_second` skip under `!TRACK_UNSAFE`.
    let di_gsub = support::simple_layout(
        &[b"liga", b"calt"],
        vec![
            support::lookup(4, 0, vec![support::ligature_subst(10, &[(&[11], 20)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(12, 13)])]),
        ],
    );
    let di_bytes = support::font(
        24,
        &[(0x61, 12), (0x66, 10), (0x69, 11), (0x200D, 14)],
        &[500; 24],
        vec![(b"GSUB", di_gsub)],
    );
    assert_warm_zero_alloc(
        "digest_second_default_ignorable",
        &di_bytes,
        Some(*b"Latn"),
        Direction::Ltr,
        &[0x61, 0x200D, 0x61],
        &[13, 13],
    );
}
