//! Allocation bounds for warmed gvar evaluation and HVAR advance lookup
//! (ADR 0254 I2, A2), measured by a counting global allocator (ADR 0185).
//! The allocator serves the whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::{Buf, item_variation_store, sample_tables_with_glyf, sfnt};
use sofel_font::Font;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::gvar::{FtScratch, HbScratch, Point};
use sofel_font::var::{Location, Variation};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record(size: usize) {
    ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
    ALLOC_BYTES.fetch_add(size, Ordering::SeqCst);
}

// SAFETY: every method passes its arguments unchanged to `std::alloc::System`,
// which upholds the `GlobalAlloc` contract; the atomics only count allocations.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: caller upholds `layout`; forwarded to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: caller upholds `layout`; forwarded to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: `ptr` and `layout` come from `System`; new_size is forwarded.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            record(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn count_allocs<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    let before_events = ALLOC_EVENTS.load(Ordering::SeqCst);
    let before_bytes = ALLOC_BYTES.load(Ordering::SeqCst);
    let out = f();
    let events = ALLOC_EVENTS
        .load(Ordering::SeqCst)
        .saturating_sub(before_events);
    let bytes = ALLOC_BYTES
        .load(Ordering::SeqCst)
        .saturating_sub(before_bytes);
    (out, events, bytes)
}

fn fvar_two_axes() -> Vec<u8> {
    let mut b = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(0)
        .u16(12);
    for (tag, min, def, max) in [
        (b"wght", 100 << 16, 400 << 16, 900 << 16),
        (b"wdth", 75 << 16, 100 << 16, 125 << 16),
    ] {
        b = b.tag(tag).i32(min).i32(def).i32(max).u16(0).u16(256);
    }
    b.done()
}

fn gvar_multi_tuple_font() -> Vec<u8> {
    // Glyph 0: 2 tuples: tuple 0 uses shared all-points, tuple 1 uses private points (0, 2, 4, 6).
    // Tuple 0: shared index 0, private points (all points)
    let tuple0_data = [0u8, 7, 10, 0, 10, 0, 10, 0, 10, 0, 0x87];
    let tuple1_data = [
        4u8, 3, 0, 2, 2, 2, // packed points: 4 points: 0, 2, 4, 6
        3, 5, 6, 7, 8, // 4 x deltas
        3, 1, 2, 3, 4, // 4 y deltas
    ];
    let data_offset = 16usize; // 4-byte header + 4-byte tuple0 + 8-byte tuple1
    let glyph_len = data_offset + tuple0_data.len() + tuple1_data.len();
    let padded_len = (glyph_len + 1) & !1;
    let gvar = Buf::new()
        .u32(0x0001_0000)
        .u16(2) // axisCount
        .u16(1) // sharedTupleCount
        .u32(24) // sharedTuplesOffset
        .u16(1) // glyphCount
        .u16(0) // flags (16-bit offsets)
        .u32(28) // glyphVariationDataArrayOffset
        .u16(0)
        .u16((padded_len / 2) as u16)
        .i16(0x4000)
        .i16(0)
        // Glyph 0 header: 2 tuples
        .u16(2)
        .u16(data_offset as u16)
        // Tuple 0: shared index 0, private points (0u8 = all points)
        .u16(tuple0_data.len() as u16)
        .u16(0x2000)
        // Tuple 1: embedded peak, private points
        .u16(tuple1_data.len() as u16)
        .u16(0x8000 | 0x2000)
        .i16(0x4000)
        .i16(0)
        .bytes(&tuple0_data)
        .bytes(&tuple1_data)
        .u8(0)
        .done();

    let regions = vec![
        vec![(0, 0x4000, 0x4000), (0, 0, 0)],
        vec![(0, 0, 0), (0, 0x4000, 0x4000)],
    ];
    let store = item_variation_store(2, &regions, &[vec![0, 1]]);
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();

    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_two_axes()));
    tables.push((b"HVAR", hvar));
    tables.push((b"gvar", gvar));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

#[test]
fn adr0254_i2_a2_warm_gvar_and_hvar_advance_allocate_zero() {
    let bytes = gvar_multi_tuple_font();
    let font = Font::new(&bytes, 0).unwrap();
    let mut loc = Location::new(
        &font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    loc.prepare(&font);
    assert!(
        !loc.ft_coords().iter().all(|c| c.0 == 0),
        "ft_coords all zero: {:?}",
        loc.ft_coords()
    );
    let gv = sofel_font::read::gvar::Gvar::new(
        font.table(Tag::new(b"gvar")).unwrap(),
        Tag::new(b"gvar"),
    )
    .unwrap();
    assert!(gv.glyph_data(0).is_some(), "glyph_data(0) is None");
    let inst = font.instance(&loc);

    let template_ft = [
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 100 << 16,
            y: 0,
            end: false,
        },
        Point {
            x: 100 << 16,
            y: 100 << 16,
            end: true,
        },
        Point {
            x: 200 << 16,
            y: 200 << 16,
            end: false,
        },
        Point {
            x: 300 << 16,
            y: 200 << 16,
            end: false,
        },
        Point {
            x: 300 << 16,
            y: 300 << 16,
            end: true,
        },
        Point {
            x: 0,
            y: 0,
            end: false,
        },
        Point {
            x: 500 << 16,
            y: 0,
            end: false,
        },
    ];
    let template_hb = [
        Point {
            x: 0.0,
            y: 0.0,
            end: false,
        },
        Point {
            x: 100.0,
            y: 0.0,
            end: false,
        },
        Point {
            x: 100.0,
            y: 100.0,
            end: true,
        },
        Point {
            x: 200.0,
            y: 200.0,
            end: false,
        },
        Point {
            x: 300.0,
            y: 200.0,
            end: false,
        },
        Point {
            x: 300.0,
            y: 300.0,
            end: true,
        },
        Point {
            x: 0.0,
            y: 0.0,
            end: false,
        },
        Point {
            x: 500.0,
            y: 0.0,
            end: false,
        },
    ];

    let mut ft_scratch = FtScratch::default();
    let mut hb_scratch = HbScratch::default();

    // Warm up scratch buffers.
    let mut ft_pts = template_ft;
    assert_eq!(
        inst.apply_gvar_ft(0, &mut ft_pts, &mut ft_scratch),
        Ok(true)
    );
    let mut hb_pts = template_hb;
    let mut budget = 10_000;
    assert_eq!(
        inst.apply_gvar_hb(0, &mut hb_pts, &mut hb_scratch, false, &mut budget),
        Ok(true)
    );
    let _ = inst.advance(GlyphId(0));

    let (_, ft_events, ft_bytes) = count_allocs(|| {
        for _ in 0..8 {
            let mut pts = template_ft;
            assert_eq!(inst.apply_gvar_ft(0, &mut pts, &mut ft_scratch), Ok(true));
        }
    });
    assert_eq!(
        (ft_events, ft_bytes),
        (0, 0),
        "warmed apply_gvar_ft must perform zero heap allocations"
    );

    let (_, hb_events, hb_bytes) = count_allocs(|| {
        for _ in 0..8 {
            let mut pts = template_hb;
            let mut budget = 10_000;
            assert_eq!(
                inst.apply_gvar_hb(0, &mut pts, &mut hb_scratch, false, &mut budget),
                Ok(true)
            );
        }
    });
    assert_eq!(
        (hb_events, hb_bytes),
        (0, 0),
        "warmed apply_gvar_hb must perform zero heap allocations"
    );

    let (adv_sum, adv_events, adv_bytes) = count_allocs(|| {
        let mut sum = 0u32;
        for _ in 0..16 {
            sum = sum.wrapping_add(inst.advance(GlyphId(0)));
        }
        sum
    });
    assert!(adv_sum > 0);
    assert_eq!(
        (adv_events, adv_bytes),
        (0, 0),
        "prepared Instance::advance with HVAR must perform zero heap allocations"
    );
}
