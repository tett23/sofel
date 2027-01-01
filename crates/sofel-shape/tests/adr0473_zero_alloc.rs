//! Zero-allocation test on reused buffers covering ADR 0473 paths.
//!
//! `GlobalAlloc` requires `unsafe` implementations even when auditing
//! allocation-free paths; the `#![forbid(unsafe_code)]` guarantee stays on the
//! `sofel-shape` crate itself.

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

use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::{font, lookup, simple_layout, single_pos, single_subst};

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
fn adr0473_i4_warm_reused_buffer_zero_alloc() {
    let mut gsub_subs = Vec::with_capacity(72);
    let mut gpos_subs = Vec::with_capacity(72);
    let mut map = Vec::with_capacity(72);
    for i in 0u16..72 {
        let src_gid = 10 + i * 2;
        let dst_gid = src_gid + 1;
        let cp = 0x0041 + u32::from(i);
        map.push((cp, src_gid));
        gsub_subs.push(single_subst(&[(src_gid, dst_gid)]));
        gpos_subs.push(single_pos(&[dst_gid], 4, 20));
    }

    let gsub = simple_layout(&[b"liga"], vec![lookup(1, 0, gsub_subs)]);
    let gpos = simple_layout(&[b"kern"], vec![lookup(1, 0, gpos_subs)]);
    let bytes = font(
        200,
        &map,
        &[500; 200],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let f = Font::for_shaping(&bytes, 0).expect("valid font");
    let scale = Scale::unscaled(&f);
    let plan = ShapePlan::new(
        f.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let text: String = (0u32..16)
        .filter_map(|i| char::from_u32(0x0041 + i * 4))
        .collect();
    let mut buf = UnicodeBuffer::new();
    for _ in 0..8 {
        buf.push_utf8(text.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        buf = out.into_unicode();
    }

    let mut opt_buf = Some(buf);
    let allocs = count_allocs(|| {
        if let Some(mut b) = opt_buf.take() {
            b.push_utf8(text.as_bytes(), 0, None);
            let out = shape(f.default_instance(), &scale, &plan, b);
            assert_eq!(out.glyph_infos().len(), 16);
            opt_buf = Some(out.into_unicode());
        }
    });
    assert_eq!(allocs, 0, "warm reused buffer must allocate 0 times");
}
