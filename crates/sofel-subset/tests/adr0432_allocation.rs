//! Zero-realloc bounds for `RETAIN_GIDS` `TableArena` and `hmtx`/`vmtx`
//! serialization (ADR 0432 I1, I3), measured by a counting global allocator
//! (ADR 0185). This file holds one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::*;
use sofel_font::Font;
use sofel_subset::{Flags, Input, Plan, SetKind};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static LARGE_REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method passes its arguments unchanged to `System`, which
// upholds the `GlobalAlloc` contract; the counters only observe call counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` passes on to `System`.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc_zeroed` passes on to `System`.
        let p = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !p.is_null() {
            ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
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
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    let a0 = ALLOC_CALLS.load(Ordering::SeqCst);
    let r0 = REALLOC_CALLS.load(Ordering::SeqCst);
    let lr0 = LARGE_REALLOC_CALLS.load(Ordering::SeqCst);
    let res = f();
    (
        res,
        ALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(a0),
        REALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(r0),
        LARGE_REALLOC_CALLS
            .load(Ordering::SeqCst)
            .saturating_sub(lr0),
    )
}

fn large_retain_gids_font(num_glyphs: u16) -> Vec<u8> {
    let long_h: Vec<(u16, i16)> = (0..num_glyphs)
        .map(|g| {
            (
                if g + 1 == num_glyphs {
                    0
                } else {
                    500 + (g % 100)
                },
                g.cast_signed(),
            )
        })
        .collect();
    let long_v: Vec<(u16, i16)> = (0..num_glyphs)
        .map(|g| (if g + 1 == num_glyphs { 0 } else { 1000 }, -g.cast_signed()))
        .collect();
    let mut vhea_bytes = hhea(num_glyphs);
    vhea_bytes[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    let cmap_table = cmap(&[(
        3,
        1,
        cmap4(&[
            seg(0x41, 0x41, 1 - 0x41),
            seg(
                0x42,
                0x42,
                (num_glyphs - 1).wrapping_sub(0x42).cast_signed(),
            ),
            seg(0xFFFF, 0xFFFF, 1),
        ]),
    )]);
    let mut tables = vec![
        (b"cmap", cmap_table),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(num_glyphs)),
        (b"hmtx", hmtx(&long_h, &[])),
        (b"maxp", maxp05(num_glyphs)),
        (b"vhea", vhea_bytes),
        (b"vmtx", hmtx(&long_v, &[])),
    ];
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

#[test]
fn adr0432_i1_i3_retain_gids_arena_zero_realloc() {
    let bytes = large_retain_gids_font(6000);
    let font = Font::new(&bytes, 0).unwrap();
    let input = Input::new()
        .map_set(SetKind::Unicodes, |s| {
            s.add(0x41);
            s.add(0x42);
        })
        .with_flags(Flags::RETAIN_GIDS | Flags::RETAIN_NUM_GLYPHS);
    let plan = Plan::new(&font, &input).unwrap();
    assert_eq!(plan.num_output_glyphs(), 6000);

    let (res, allocs, reallocs, large_reallocs) = measure(|| plan.execute(&font));
    let out = res.unwrap();
    assert!(!out.is_empty());
    assert_eq!(
        large_reallocs, 0,
        "Plan::execute with RETAIN_GIDS performed {large_reallocs} large reallocs (reallocs={reallocs}, allocs={allocs})"
    );
    assert!(
        reallocs <= 1,
        "Plan::execute with RETAIN_GIDS performed unexpected reallocs={reallocs} (allocs={allocs})"
    );
}
