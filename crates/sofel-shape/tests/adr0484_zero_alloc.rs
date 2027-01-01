//! Zero-allocation test on reused buffers covering ADR 0484 (`apply_present_inner`
//! GPOS mark-only `lookup_props` mask when `HAS_MARKS == 0`).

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
use support::{font, gdef, lang, layout, lookup, pair_pos};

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
fn adr0484_i2_warm_reused_buffer_known_pairs_mark_props_zero_alloc() {
    let map = [(0x61, 10), (0x62, 11), (0x6D, 12)];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 3)]);
    let gpos = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![0, 1])],
        &[
            lookup(2, 0x0008, vec![pair_pos(10, 11, -40)]),
            lookup(2, 0x0100, vec![pair_pos(11, 10, -20)]),
        ],
    );
    let gsub = layout(&[(b"DFLT", vec![lang(None, &[])])], &[], &[]);
    let bytes = font(
        16,
        &map,
        &[500; 16],
        vec![(b"GDEF", gdef_t), (b"GPOS", gpos), (b"GSUB", gsub)],
    );

    let f = Font::for_shaping(&bytes, 0).expect("valid font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let plan = ShapePlan::new(
        f.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let mut buf = UnicodeBuffer::new();
    for text in [
        "abababab",
        "babababa",
        "abababababab",
        "ababbaab",
        "abaababa",
        "baababab",
    ] {
        buf.push_utf8(text.as_bytes(), 0, None);
        buf = shape(f.default_instance(), &scale, &plan, buf).into_unicode();
    }

    let allocs = count_allocs(|| {
        buf.push_utf8(b"ababbaab", 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        assert_eq!(out.glyph_positions()[0].x_advance, 460);
        assert_eq!(out.glyph_positions()[1].x_advance, 480);
        let _ = out.into_unicode();
    });
    assert_eq!(
        allocs, 0,
        "expected 0 heap allocations on warm reused buffer"
    );
}
