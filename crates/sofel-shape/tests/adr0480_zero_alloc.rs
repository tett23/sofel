//! Zero-allocation tests for root ADR 0480 paths (warm reused buffer and `sofel-read` sanitize).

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
use sofel_font::read::gsub;
use sofel_font::read::layout::sanitize::{Admission, assess};
use sofel_shape::{
    BufferFlags, Direction, Language, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer,
    shape,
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

fn fill_cps(buf: &mut UnicodeBuffer, cps: &[u32]) {
    buf.clear();
    buf.set_flags(BufferFlags::DEFAULT);
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
}

#[test]
fn adr0480_i1_i2_warm_reused_buffer_shape_and_sanitize_zero_alloc() {
    let map: &[(u32, u16)] = &[
        (0x0061, 1),
        (0x0062, 2),
        (0x0063, 3),
        (0x0301, 4),
        (0x0627, 5),
        (0x0628, 6),
    ];
    let advances = vec![500u16; 10];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 3), (5, 1), (6, 1), (7, 1)]);
    let gsub_bytes = support::simple_layout(
        &[b"liga", b"isol"],
        vec![support::lookup(
            1,
            0x0008,
            vec![support::single_subst(&[(1, 7), (6, 7)])],
        )],
    );
    let gpos_bytes = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(7, 2, -25)])],
    );
    let bytes = support::font(
        10,
        map,
        &advances,
        vec![
            (b"GDEF", gdef),
            (b"GSUB", gsub_bytes.clone()),
            (b"GPOS", gpos_bytes),
        ],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let inst = font.default_instance();

    // Pre-verify `sofel-read` sanitize path allocates zero heap bytes.
    let (sanitize_allocs, adm) = count_allocs(|| assess(gsub::TAG, Some(&gsub_bytes)));
    assert_eq!(adm, Admission::Accepted);
    assert_eq!(sanitize_allocs, 0);

    let latn_plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Latn"),
            language: None,
        },
        &[],
    );
    let arab_plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Rtl,
            script: Script::from_iso15924(b"Arab"),
            language: Language::new(b"ar"),
        },
        &[],
    );

    let run16: Vec<u32> = std::iter::repeat_n(0x0061u32, 16).collect();
    let run17: Vec<u32> = std::iter::repeat_n(0x0061u32, 17).collect();
    let run_marks = [0x0061u32, 0x0301, 0x0062, 0x0063];
    let run_arab = [0x0628u32, 0x0627];

    // Pre-warm `latn_plan` and buffer capacity (`shape_count >= 1` -> lazy cache active).
    let mut buf = UnicodeBuffer::default();
    let run128: Vec<u32> = std::iter::repeat_n(0x0061u32, 128).collect();
    fill_cps(&mut buf, &run128);
    buf = shape(inst, &Scale::unscaled(&font), &latn_plan, buf).into_unicode();
    fill_cps(&mut buf, &run_marks);
    buf = shape(inst, &Scale::unscaled(&font), &latn_plan, buf).into_unicode();

    let (latn_allocs, mut buf) = count_allocs(|| {
        let mut b = buf;
        for _ in 0..8 {
            for run in [run16.as_slice(), run17.as_slice(), run_marks.as_slice()] {
                fill_cps(&mut b, run);
                let out = shape(inst, &Scale::unscaled(&font), &latn_plan, b);
                b = out.into_unicode();
            }
        }
        b
    });
    assert_eq!(latn_allocs, 0);

    // Pre-warm `arab_plan`, then shape repeatedly with zero allocations.
    fill_cps(&mut buf, &run_arab);
    buf = shape(inst, &Scale::unscaled(&font), &arab_plan, buf).into_unicode();
    let (arab_allocs, mut buf) = count_allocs(|| {
        let mut b = buf;
        for _ in 0..8 {
            fill_cps(&mut b, &run_arab);
            let out = shape(inst, &Scale::unscaled(&font), &arab_plan, b);
            b = out.into_unicode();
        }
        b
    });
    assert_eq!(arab_allocs, 0);
    buf.clear();
}
