//! Zero-allocation test for root ADR 0486 (I2):
//! Warm reused buffer shaping of Hebrew `HAS_CONTINUATIONS != 0` runs with
//! 2-mark descending swaps (`05B8` -> `05C1`) performs zero heap allocations.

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

fn count_allocs<R, F: FnOnce() -> R>(f: F) -> (usize, R) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    let out = f();
    (ALLOC_COUNT.load(Ordering::SeqCst), out)
}

#[test]
fn adr0486_i2_hebrew_two_mark_swap_warm_zero_alloc() {
    let map: &[(u32, u16)] = &[
        (0x05E9, 1), // Shin
        (0x05B8, 2), // Qamats (mcc 21)
        (0x05C1, 3), // Shin Dot (mcc 10)
        (0x05DC, 4), // Lamed
        (0x05D5, 5), // Vav
        (0x05B9, 6), // Holam (mcc 19)
        (0x05DD, 7), // Final Mem
    ];
    let advances = vec![500u16; 8];
    let gdef = support::gdef(&[(1, 1), (2, 3), (3, 3), (4, 1), (5, 1), (6, 3), (7, 1)]);
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::LookupSpec {
            ty: 4,
            flag: 0,
            mark_set: None,
            subtables: vec![support::mark_base(
                &[(2, 0, -100), (3, 0, 200), (6, 0, 220)],
                &[(1, 250, 400), (4, 250, 400), (5, 250, 400)],
            )],
        }],
    );
    let font_bytes = support::font(8, map, &advances, vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::new(&font_bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Rtl,
            script: Some(Script::from_raw_tag(*b"Hebr")),
            language: None,
        },
        &[],
    )
    .with_eager_lookups();

    let word = [0x05E9u32, 0x05B8, 0x05C1, 0x05DC, 0x05D5, 0x05B9, 0x05DD];
    let mut buf = UnicodeBuffer::new();
    let fill = |b: &mut UnicodeBuffer, reps: usize| {
        b.clear();
        b.set_flags(BufferFlags::DEFAULT);
        let mut cl = 0u32;
        for _ in 0..reps {
            for &cp in &word {
                b.push(cp, cl);
                cl += 1;
            }
        }
    };

    fill(&mut buf, 40);
    buf = shape(inst, &scale, &plan, buf).into_unicode();

    fill(&mut buf, 20);
    let (allocs, buf2) = count_allocs(|| shape(inst, &scale, &plan, buf).into_unicode());
    assert_eq!(allocs, 0, "Hebrew 2-mark swap must not allocate when warm");

    drop(buf2);
}
