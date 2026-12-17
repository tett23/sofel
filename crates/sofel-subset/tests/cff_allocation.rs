//! Allocation bounds for CFF preparation and subsetting (ADR 0249 A2,
//! I2, I5), measured by a counting global allocator (ADR 0185). The
//! allocator serves the whole binary, so this file holds this one test
//! only.

#![allow(unsafe_code)]
#![allow(
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::*;
use sofel_font::Font;
use sofel_subset::{Flags, Input, Plan, Prepared, SetKind, subset};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static LARGE_REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method passes its arguments unchanged to `System`, which
// upholds the `GlobalAlloc` contract; the counters only observe counts
// and sizes using saturating/atomic operations.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` passes on to `System`.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::SeqCst);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc_zeroed` passes on to `System`.
        let p = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !p.is_null() {
            ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
            ALLOC_BYTES.fetch_add(layout.size(), Ordering::SeqCst);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract passes on to `System`.
        let p = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            REALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
            if new_size >= 1024 {
                LARGE_REALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
            }
            ALLOC_BYTES.fetch_add(new_size.saturating_sub(layout.size()), Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[derive(Clone, Copy, Debug)]
struct Counts {
    allocs: usize,
    reallocs: usize,
    large_reallocs: usize,
    bytes: usize,
}

fn measure<T>(f: impl FnOnce() -> T) -> (T, Counts) {
    let a0 = ALLOC_CALLS.load(Ordering::SeqCst);
    let r0 = REALLOC_CALLS.load(Ordering::SeqCst);
    let lr0 = LARGE_REALLOC_CALLS.load(Ordering::SeqCst);
    let b0 = ALLOC_BYTES.load(Ordering::SeqCst);
    let res = f();
    let counts = Counts {
        allocs: ALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(a0),
        reallocs: REALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(r0),
        large_reallocs: LARGE_REALLOC_CALLS
            .load(Ordering::SeqCst)
            .saturating_sub(lr0),
        bytes: ALLOC_BYTES.load(Ordering::SeqCst).saturating_sub(b0),
    };
    (res, counts)
}

#[test]
fn adr0249_a2_i2_i5_counting_allocator_bounds() {
    // 1. Font with 400 glyphs, each ~40 tokens (~60 bytes), plus subroutines:
    //    `Prepared::new` must pre-reserve `Parsed::values` and compact in-place
    //    (0 extra Vec allocs in `compact()` and near-zero `realloc`s).
    let mut glyph_ops = vec![
        Cs::I(500),
        Cs::I(10),
        Cs::I(20),
        Cs::Op(1),
        Cs::Op(21),
        Cs::I(-107),
        Cs::Op(10),
    ];
    for _ in 0..12 {
        glyph_ops.push(Cs::I(10));
        glyph_ops.push(Cs::I(5));
        glyph_ops.push(Cs::Op(5));
    }
    glyph_ops.push(Cs::Op(14));
    let cs_40t = charstring(&glyph_ops);

    let mut lsubr_ops = Vec::new();
    for _ in 0..10 {
        lsubr_ops.push(Cs::I(3));
        lsubr_ops.push(Cs::I(4));
        lsubr_ops.push(Cs::Op(5));
    }
    lsubr_ops.push(Cs::Op(11));
    let lsubr = charstring(&lsubr_ops);

    let mut spec = Cff1Spec::new(vec![cs_40t; 400]);
    spec.lsubrs = vec![lsubr; 200];
    let font_bytes = otto_font(400, vec![(b"CFF ", cff1(&spec))]);
    let font = Font::new(&font_bytes, 0).unwrap();

    let (_prepared, prep_counts) = measure(|| Prepared::new(&font));
    // Before ADR 0249: 400 glyphs * ~4 reallocs + compact 2nd Vec (~401 allocs)
    // produces > 1,600 reallocs and > 1,600 allocs. With ADR 0249: <= 20 reallocs
    // and <= 1,250 allocs (1 Parsed::values + Env vectors per glyph, 0 in compact()).
    assert!(
        prep_counts.reallocs <= 20,
        "Prepared::new had too many reallocs (Parsed::values grow_one): {prep_counts:?}"
    );
    assert!(
        prep_counts.allocs <= 1250,
        "Prepared::new had too many allocs (Parsed::compact 2nd Vec): {prep_counts:?}"
    );

    // 2. Large CFF subsetting with > 80 KB charstrings & subroutines:
    //    `Subrs::encode` must precompute exact byte capacity for `ProgramIndex::data`
    //    and avoid doubling `realloc`s.
    let mut big_ops = vec![Cs::I(-107), Cs::Op(29), Cs::I(0), Cs::I(0), Cs::Op(21)];
    for _ in 0..300 {
        big_ops.push(Cs::I(2));
        big_ops.push(Cs::I(3));
        big_ops.push(Cs::Op(5));
    }
    big_ops.push(Cs::Op(14));
    let big_cs = charstring(&big_ops); // ~908 bytes each -> 100 glyphs = ~90 KB

    let mut big_gsubr_ops = Vec::new();
    for _ in 0..250 {
        big_gsubr_ops.push(Cs::I(4));
        big_gsubr_ops.push(Cs::I(1));
        big_gsubr_ops.push(Cs::Op(5));
    }
    big_gsubr_ops.push(Cs::Op(11));
    let big_gsubr = charstring(&big_gsubr_ops); // ~751 bytes each -> 120 subrs = ~90 KB
    let mut caller_chain = Vec::new();
    for i in 0..120 {
        caller_chain.push(Cs::I(i - 107));
        caller_chain.push(Cs::Op(29));
    }
    caller_chain.push(Cs::I(0));
    caller_chain.push(Cs::I(0));
    caller_chain.push(Cs::Op(21));
    caller_chain.push(Cs::Op(14));
    let g1_chain = charstring(&caller_chain);

    let mut big_cs_vec = vec![charstring(&[Cs::Op(14)]), g1_chain];
    big_cs_vec.extend(std::iter::repeat_n(big_cs, 99));
    let mut big_spec = Cff1Spec::new(big_cs_vec);
    big_spec.gsubrs = vec![big_gsubr; 120];
    let big_font_bytes = otto_font(101, vec![(b"CFF ", cff1(&big_spec))]);
    let big_font = Font::new(&big_font_bytes, 0).unwrap();
    let big_prep = Prepared::new(&big_font);
    let big_input = Input::new().map_set(SetKind::Glyphs, |s| {
        for g in 1..101 {
            s.add(g);
        }
    });
    let big_plan = Plan::with_prepared(&big_font, &big_prep, &big_input).unwrap();
    let (out, exec_counts) = measure(|| big_plan.execute(&big_font).unwrap());
    assert!(!out.is_empty());
    // Before ADR 0249: ProgramIndex::data doubles 1KB->2KB->...->128KB for both
    // charstrings and globalsubrs (~16 large reallocs). After ADR 0249: ProgramIndex::data
    // does 0 reallocs (only Serializer's internal buffer extensions remain, <= 6).
    assert!(
        exec_counts.large_reallocs <= 6,
        "Plan::execute had too many large reallocs (ProgramIndex::data): {exec_counts:?}"
    );

    // 3. Unprepared `RETAIN_GIDS` subset selecting 1 glyph out of 2000 glyphs + 1000 subrs:
    //    must not allocate `Parsed` slots for unselected glyphs/subrs.
    let mut sparse_spec = Cff1Spec::new(vec![charstring(&[Cs::Op(14)]); 2000]);
    sparse_spec.lsubrs = vec![vec![11]; 1000];
    let sparse_bytes = otto_font(2000, vec![(b"CFF ", cff1(&sparse_spec))]);
    let sparse_font = Font::new(&sparse_bytes, 0).unwrap();
    let sparse_input = Input::new()
        .with_flags(Flags::RETAIN_GIDS)
        .map_set(SetKind::Glyphs, |s| s.add(1));
    let (sparse_out, sparse_counts) = measure(|| subset(&sparse_font, &sparse_input).unwrap());
    assert!(!sparse_out.is_empty());
    assert!(
        sparse_counts.bytes <= 150_000,
        "subset_unprepared allocated too much for 1 retained glyph: {sparse_counts:?}"
    );
}
