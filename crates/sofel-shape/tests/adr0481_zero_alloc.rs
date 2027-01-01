//! Zero-allocation test for root ADR 0481 `Extension` shaping on a warm reused buffer.

#![allow(
    unsafe_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_font::read::layout::sanitize::{Admission, assess};
use sofel_font::read::{gpos, gsub};
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};

struct CountingAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

// SAFETY: delegates every allocation method directly to `std::alloc::System`.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: caller upholds `GlobalAlloc::alloc` layout invariants; forwarded to `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: caller upholds `GlobalAlloc::dealloc` invariants; forwarded to `System`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: caller upholds `GlobalAlloc::alloc_zeroed` invariants; forwarded to `System`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: caller upholds `GlobalAlloc::realloc` invariants; forwarded to `System`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn fill_cps(buf: &mut UnicodeBuffer, cps: &[u32]) {
    buf.clear();
    buf.set_flags(BufferFlags::DEFAULT);
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
}

#[test]
fn adr0481_i1_extension_warm_reused_buffer_zero_alloc() {
    let map: &[(u32, u16)] = &[(0x0061, 1), (0x0062, 2), (0x0063, 3)];
    let advances = vec![500u16; 8];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 1)]);
    let gsub_bytes = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            gsub::EXTENSION,
            0,
            vec![support::build::extension(
                gsub::SINGLE,
                support::single_subst(&[(1, 4)]),
            )],
        )],
    );
    let gpos_bytes = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            gpos::EXTENSION,
            0,
            vec![support::build::extension(
                gpos::PAIR,
                support::pair_pos(4, 2, -25),
            )],
        )],
    );
    let bytes = support::font(
        8,
        map,
        &advances,
        vec![
            (b"GDEF", gdef),
            (b"GSUB", gsub_bytes.clone()),
            (b"GPOS", gpos_bytes.clone()),
        ],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let inst = font.default_instance();

    ALLOC_COUNT.store(0, Ordering::SeqCst);
    assert_eq!(assess(gsub::TAG, Some(&gsub_bytes)), Admission::Accepted);
    assert_eq!(assess(gpos::TAG, Some(&gpos_bytes)), Admission::Accepted);
    assert_eq!(ALLOC_COUNT.load(Ordering::SeqCst), 0);
    let plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Latn"),
            language: None,
        },
        &[],
    );

    let run = [0x0061u32, 0x0062, 0x0063];
    let warm_fill: Vec<u32> = std::iter::repeat_n(0x0061u32, 32).collect();
    let mut buf = UnicodeBuffer::default();
    fill_cps(&mut buf, &warm_fill);
    buf = shape(inst, &Scale::unscaled(&font), &plan, buf).into_unicode();
    fill_cps(&mut buf, &run);
    buf = shape(inst, &Scale::unscaled(&font), &plan, buf).into_unicode();

    ALLOC_COUNT.store(0, Ordering::SeqCst);
    for _ in 0..8 {
        fill_cps(&mut buf, &run);
        buf = shape(inst, &Scale::unscaled(&font), &plan, buf).into_unicode();
    }
    let allocs = ALLOC_COUNT.load(Ordering::SeqCst);
    assert_eq!(allocs, 0);
    buf.clear();
}
