//! Zero-allocation test for root ADR 0489 (I3):
//! Warm reused buffer shaping via `shape_soa` / `shape_with_extents_mut_soa`
//! and `ShapedBuffer::into_unicode` performs zero heap allocations.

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
use sofel_font::read::GlyphId;
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape_soa,
    shape_with_extents_mut_soa,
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

fn assert_warm_zero_alloc(
    label: &str,
    font_bytes: &[u8],
    tag: [u8; 4],
    dir: Direction,
    cps: &[u32],
    use_extents_mut: bool,
) {
    let font = Font::new(font_bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: dir,
            script: Some(Script::from_raw_tag(tag)),
            language: None,
        },
        &[],
    );
    let mut buf = UnicodeBuffer::new();
    let fill = |b: &mut UnicodeBuffer, reps: usize| {
        b.clear();
        b.set_flags(BufferFlags::DEFAULT);
        let mut cl = 0u32;
        for _ in 0..reps {
            for &cp in cps {
                b.push(cp, cl);
                cl += 1;
            }
        }
    };
    let mut no_extents = |_g: GlyphId| None;

    for reps in [16, 1] {
        fill(&mut buf, reps);
        let sb = if use_extents_mut {
            shape_with_extents_mut_soa(inst, &scale, &plan, buf, &mut no_extents)
        } else {
            shape_soa(inst, &scale, &plan, buf)
        };
        buf = sb.into_unicode();
    }

    fill(&mut buf, 1);
    let (allocs, buf2) = count_allocs(|| {
        let sb = if use_extents_mut {
            shape_with_extents_mut_soa(inst, &scale, &plan, buf, &mut no_extents)
        } else {
            shape_soa(inst, &scale, &plan, buf)
        };
        let mut sum = 0u64;
        for (((&g, &c), f), p) in sb
            .glyph_ids()
            .iter()
            .zip(sb.clusters())
            .zip(sb.flags_iter())
            .zip(sb.positions_iter())
        {
            sum = sum
                .wrapping_add(u64::from(g))
                .wrapping_add(u64::from(c))
                .wrapping_add(u64::from(f.0))
                .wrapping_add(u64::from(p.x_advance.cast_unsigned()));
        }
        (sum, sb.into_unicode())
    });
    assert_eq!(allocs, 0, "{label} must not allocate when warm");
    let (_sum, buf2) = buf2;
    drop(buf2);
}

#[test]
fn adr0489_i3_warm_soa_shaping_performs_zero_allocations() {
    let latin_cmap = [(0x61, 1u16), (0x62, 2)];
    let latin_adv = [500u16, 520, 480];
    let fast_bytes = support::font(3, &latin_cmap, &latin_adv, Vec::new());
    assert_warm_zero_alloc(
        "ascii_fast_soa",
        &fast_bytes,
        *b"Latn",
        Direction::Ltr,
        &[0x61, 0x62, 0x61],
        false,
    );

    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -40)])],
    );
    let ot_bytes = support::font(3, &latin_cmap, &latin_adv, vec![(b"GPOS", gpos)]);
    assert_warm_zero_alloc(
        "latin_gpos_soa",
        &ot_bytes,
        *b"Latn",
        Direction::Ltr,
        &[0x61, 0x62],
        true,
    );

    let arab_cmap = [(0x0628, 1u16), (0x062A, 2)];
    let arab_gsub = support::layout(
        &[(b"arab", vec![support::lang(None, &[0])])],
        &[(b"init", vec![0])],
        &[support::lookup(
            1,
            0,
            vec![support::single_subst(&[(1, 2)])],
        )],
    );
    let arab_bytes = support::font(3, &arab_cmap, &latin_adv, vec![(b"GSUB", arab_gsub)]);
    assert_warm_zero_alloc(
        "arabic_soa",
        &arab_bytes,
        *b"arab",
        Direction::Rtl,
        &[0x0628, 0x062A],
        true,
    );
}
