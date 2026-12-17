//! ADR 0251 I4, A2: `encode_png` pre-reserves output capacity so that
//! encoding emits at most one initial allocation and zero reallocations.
//! The counting allocator covers the whole test binary, so this file holds
//! this single test only (ADR 0185).

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use sofel_png::{decode_rgba, encode_gray, encode_rgba};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method delegates unchanged to `System`, which upholds the
// `GlobalAlloc` contract; the counters only record allocation counts.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's `layout` contract passes on to `System`.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's `layout` contract passes on to `System`.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        REALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's contract passes on to `System`.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn xorshift_bytes(len: usize, mut seed: u32) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed >> 24) as u8
        })
        .collect()
}

fn measure_encode<F: FnOnce() -> Vec<u8>>(f: F) -> (Vec<u8>, usize, usize) {
    let a0 = ALLOC_CALLS.load(Ordering::SeqCst);
    let r0 = REALLOC_CALLS.load(Ordering::SeqCst);
    let out = f();
    let a1 = ALLOC_CALLS.load(Ordering::SeqCst);
    let r1 = REALLOC_CALLS.load(Ordering::SeqCst);
    (out, a1.saturating_sub(a0), r1.saturating_sub(r0))
}

#[test]
fn adr0251_i4_encode_png_single_alloc_no_realloc() {
    let gray_256 = xorshift_bytes(256 * 256, 0x1357_2468);
    let rgba_256 = xorshift_bytes(256 * 256 * 4, 0x9abc_def0);
    let gray_1024x64 = xorshift_bytes(1024 * 64, 0x2468_ace0);
    let solid_rgba_256 = vec![0x33u8; 256 * 256 * 4];

    for (name, w, h, channels, pixels) in [
        ("gray_256x256", 256u32, 256u32, 1usize, &gray_256[..]),
        ("rgba_256x256", 256, 256, 4, &rgba_256[..]),
        ("gray_1024x64", 1024, 64, 1, &gray_1024x64[..]),
        ("solid_rgba_256x256", 256, 256, 4, &solid_rgba_256[..]),
    ] {
        let (png, allocs, reallocs) = measure_encode(|| match channels {
            1 => encode_gray(w, h, pixels).unwrap(),
            4 => encode_rgba(w, h, pixels).unwrap(),
            _ => unreachable!(),
        });
        assert_eq!(
            reallocs, 0,
            "{name}: expected 0 reallocs, got {reallocs} (allocs={allocs})"
        );
        assert!(
            allocs <= 1,
            "{name}: expected <= 1 alloc, got {allocs} (reallocs={reallocs})"
        );

        let decoded = decode_rgba(&png, (w as usize) * (h as usize)).unwrap();
        assert_eq!(decoded.width, w, "{name}");
        assert_eq!(decoded.height, h, "{name}");
        if channels == 4 {
            assert_eq!(decoded.rgba, pixels, "{name}");
        } else {
            let expected: Vec<u8> = pixels.iter().flat_map(|&v| [v, v, v, 255]).collect();
            assert_eq!(decoded.rgba, expected, "{name}");
        }
    }
}
