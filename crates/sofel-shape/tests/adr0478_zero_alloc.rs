//! Zero-allocation test on reused buffers covering ADR 0478 trigger-skip and dirty-flag gating paths.

#![allow(
    unsafe_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::{Font, HbScale};
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};

struct CountingAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: CountingAlloc = CountingAlloc;

// SAFETY: Forwards all allocations unchanged to `std::alloc::System`.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Same invariants as `GlobalAlloc::alloc`, forwarded to `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Same invariants as `GlobalAlloc::alloc_zeroed`, forwarded to `System`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from `System` via `CountingAlloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: `ptr` and `layout` come from `System` via `CountingAlloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn count_allocs(f: impl FnOnce()) -> usize {
    let before = ALLOC_COUNT.load(Ordering::Relaxed);
    f();
    ALLOC_COUNT.load(Ordering::Relaxed).saturating_sub(before)
}

#[test]
fn adr0478_a1_warm_reused_buffer_zero_alloc() {
    let gsub = support::layout(
        &[(b"dev2", vec![support::lang(None, &[0, 1])])],
        &[(b"rphf", vec![0]), (b"pstf", vec![1])],
        &[
            support::lookup(4, 0, vec![support::ligature_subst(2, &[(&[3], 10)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(4, 11)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(
                &[(4, 0, 0), (11, 0, 0)],
                &[(1, 100, 150)],
            )],
        )],
    );
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 3), (4, 3), (10, 3), (11, 3)]);
    let cmap = [
        (0x0915, 1), // क
        (0x0930, 2), // र
        (0x094D, 3), // ्
        (0x093E, 4), // ा
    ];
    let bytes = support::font(
        16,
        &cmap,
        &[600; 16],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let f = Font::for_shaping(&bytes, 0).expect("valid font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Deva"),
        language: None,
        direction: Direction::Ltr,
    };
    let plan = ShapePlan::new(f.default_instance(), props, &[]);

    let warm_seed = "ककार्क".repeat(16);
    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        buf.push_utf8(warm_seed.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        buf = out.into_unicode();
    }
    for run in ["क", "का", "र्क"] {
        buf.push_utf8(run.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        buf = out.into_unicode();
    }

    let allocs = count_allocs(|| {
        for _ in 0..10 {
            for run in ["क", "का", "र्क"] {
                buf.push_utf8(run.as_bytes(), 0, None);
                let out = shape(f.default_instance(), &scale, &plan, buf);
                assert!(!out.glyph_infos().is_empty());
                buf = out.into_unicode();
            }
        }
    });
    assert_eq!(allocs, 0, "warm reused buffer must allocate 0 times");
}
