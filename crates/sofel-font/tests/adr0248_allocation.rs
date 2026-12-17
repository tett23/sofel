//! Allocation bounds for Location creation and gvar shared tuple scalars
//! (ADR 0248 I2, I3, A3), measured by a counting global allocator (ADR 0185).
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

use build::{Buf, Cff2Spec, cff2, item_variation_store, otto_font, sample_tables_with_glyf, sfnt};
use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::var::{Location, StoreKind, Variation};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method passes its arguments unchanged to `System`, which
// upholds the `GlobalAlloc` contract; the counter only counts calls.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's contract for `alloc` passes on to `System`.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's contract for `alloc_zeroed` passes on to `System`.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: `ptr`, `layout`, and `new_size` pass on to `System`.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn count_allocs<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = ALLOC_CALLS.load(Ordering::SeqCst);
    let out = f();
    let after = ALLOC_CALLS.load(Ordering::SeqCst);
    (out, after.saturating_sub(before))
}

fn fvar_two_axes() -> Vec<u8> {
    let mut b = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(0)
        .u16(8);
    for (tag, min, def, max) in [
        (b"wght", 100 << 16, 400 << 16, 900 << 16),
        (b"wdth", 75 << 16, 100 << 16, 125 << 16),
    ] {
        b = b.tag(tag).i32(min).i32(def).i32(max).u16(0).u16(256);
    }
    b.done()
}

fn gvar_with_shared_tuples(shared_count: u16) -> Vec<u8> {
    let shared_len = usize::from(shared_count) * 4;
    let glyph_at = 24 + shared_len;
    let mut b = Buf::new()
        .u32(0x0001_0000)
        .u16(2)
        .u16(shared_count)
        .u32(24)
        .u16(1)
        .u16(0)
        .u32(glyph_at as u32)
        .u16(0)
        .u16(4);
    for i in 0..shared_count {
        let p0 = match i % 4 {
            0 => 0x4000i16,
            1 => 0x2000,
            2 => -0x2000,
            _ => 0,
        };
        let p1 = match (i / 4) % 3 {
            0 => 0,
            1 => 0x4000,
            _ => -0x4000,
        };
        b = b.i16(p0).i16(p1);
    }
    // One empty glyph variation header with 1 tuple referencing shared tuple 0.
    b = b
        .u16(1)
        .u16(8)
        .u16(0)
        .u16(0)
        .u8(3)
        .u8(0)
        .u8(0)
        .u8(0)
        .u8(0)
        .u8(0x83);
    b.done()
}

fn multi_store_glyf_font(shared_tuples: u16) -> Vec<u8> {
    let regions = vec![
        vec![(0, 0x4000, 0x4000), (0, 0, 0)],
        vec![(0, 0, 0), (-0x4000, -0x4000, 0)],
        vec![(0, 0x2000, 0x4000), (0, 0x2000, 0x4000)],
    ];
    let store = item_variation_store(2, &regions, &[vec![0, 1, 2]]);
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    let vvar = Buf::new()
        .u32(0x0001_0000)
        .u32(24)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    let mvar = Buf::new()
        .u32(0x0001_0000)
        .u16(0)
        .u16(8)
        .u16(1)
        .u16(20)
        .tag(b"hasc")
        .u16(0)
        .u16(0)
        .bytes(&store)
        .done();
    let gdef = Buf::new()
        .u32(0x0001_0003)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u32(16)
        .bytes(&store)
        .done();
    let mut tables = sample_tables_with_glyf();
    tables.push((b"fvar", fvar_two_axes()));
    tables.push((b"HVAR", hvar));
    tables.push((b"VVAR", vvar));
    tables.push((b"MVAR", mvar));
    tables.push((b"GDEF", gdef));
    tables.push((b"gvar", gvar_with_shared_tuples(shared_tuples)));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

fn cff2_multi_store_font() -> Vec<u8> {
    let store = item_variation_store(
        2,
        &[
            vec![(0, 0x4000, 0x4000), (0, 0, 0)],
            vec![(0, 0, 0), (0, 0x4000, 0x4000)],
        ],
        &[vec![0, 1]],
    );
    let table = cff2(&Cff2Spec {
        charstrings: vec![Vec::new()],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(store.clone()),
        ..Cff2Spec::default()
    });
    let hvar = Buf::new()
        .u32(0x0001_0000)
        .u32(20)
        .u32(0)
        .u32(0)
        .u32(0)
        .bytes(&store)
        .done();
    otto_font(
        1,
        vec![
            (b"CFF2", table),
            (b"HVAR", hvar),
            (b"fvar", fvar_two_axes()),
        ],
    )
}

#[test]
fn adr0248_i3_gvar_shared_scalars_direct_tuple_no_inner_allocs() {
    let small_bytes = multi_store_glyf_font(0);
    let large_bytes = multi_store_glyf_font(64);
    let cff2_bytes = cff2_multi_store_font();
    let small_font = Font::new(&small_bytes, 0).unwrap();
    let large_font = Font::new(&large_bytes, 0).unwrap();
    let cff2_font = Font::new(&cff2_bytes, 0).unwrap();
    let vars = [
        Variation {
            tag: Tag::new(b"wght"),
            value: 600.0,
        },
        Variation {
            tag: Tag::new(b"wdth"),
            value: 110.0,
        },
    ];

    // Warm up allocator / check constant allocation count for every Location
    // constructor regardless of store count or shared tuple count (I2).
    let (_, small_new_allocs) = count_allocs(|| Location::new(&small_font, None, &vars));
    let (mut large_loc, large_new_allocs) =
        count_allocs(|| Location::new(&large_font, None, &vars));
    let (_, cff2_new_allocs) = count_allocs(|| Location::new(&cff2_font, None, &vars));
    assert_eq!(small_new_allocs, large_new_allocs);
    assert_eq!(small_new_allocs, cff2_new_allocs);
    assert!(
        large_new_allocs <= 6,
        "Location::new should only allocate coordinate Vecs, got {large_new_allocs}"
    );
    for (label, ctor) in [
        (
            "named_instance",
            (|f| Location::named_instance(f, 0)) as for<'a> fn(&'a Font<'a>) -> Location<'a>,
        ),
        ("from_design", |f| Location::from_design(f, &[600.0, 110.0])),
        ("from_normalized_16_16", |f| {
            Location::from_normalized_16_16(
                f,
                &[
                    sofel_font::read::Fixed(0x8000),
                    sofel_font::read::Fixed(0x4000),
                ],
            )
        }),
        ("from_normalized_2_14", |f| {
            Location::from_normalized_2_14(f, &[0x2000, 0x1000])
        }),
    ] {
        let (_, a) = count_allocs(|| ctor(&small_font));
        let (_, b) = count_allocs(|| ctor(&large_font));
        let (_, c) = count_allocs(|| ctor(&cff2_font));
        assert_eq!(a, b, "{label} allocs differed with gvar/stores");
        assert_eq!(a, c, "{label} allocs differed with CFF2");
    }

    // Preparing 64 shared gvar tuples must allocate only the two output Vecs
    // (gvar_hb and gvar_ft), with zero per-tuple inner Vec allocations (I3, A3).
    let ((), gvar_allocs) = count_allocs(|| large_loc.prepare_gvar(&large_font));
    assert!(
        gvar_allocs <= 2,
        "prepare_gvar with 64 shared tuples should allocate at most 2 Vecs, got {gvar_allocs}"
    );

    // Idempotent second call must allocate nothing (I4).
    let ((), repeat_gvar_allocs) = count_allocs(|| large_loc.prepare_gvar(&large_font));
    assert_eq!(repeat_gvar_allocs, 0);

    // Store preparation followed by idempotent repeat and full prepare.
    let ((), hvar_allocs) = count_allocs(|| large_loc.prepare_store(&large_font, StoreKind::Hvar));
    assert!(hvar_allocs <= 2);
    let ((), repeat_hvar_allocs) =
        count_allocs(|| large_loc.prepare_store(&large_font, StoreKind::Hvar));
    assert_eq!(repeat_hvar_allocs, 0);

    large_loc.prepare(&large_font);
    let ((), repeat_all_allocs) = count_allocs(|| large_loc.prepare(&large_font));
    assert_eq!(repeat_all_allocs, 0);
}
