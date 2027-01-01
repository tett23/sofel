//! Zero-allocation tests for root ADR 0485 warm `HAS_CONTINUATIONS` short path.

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
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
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

fn fill_repeat(buf: &mut UnicodeBuffer, pat: &[u32], repeats: usize) {
    buf.clear();
    buf.set_flags(BufferFlags::DEFAULT);
    let mut cl = 0u32;
    for _ in 0..repeats {
        for &cp in pat {
            buf.push(cp, cl);
            cl += 1;
        }
    }
}

#[test]
fn adr0485_i4_warm_reused_buffer_continuations_short_path_zero_alloc() {
    let map: &[(u32, u16)] = &[
        (0x0061, 1),  // 'a'
        (0x0316, 2),  // ccc 220 (non-composable)
        (0x0350, 3),  // ccc 230 (non-composable)
        (0x05D1, 4),  // Hebrew Bet
        (0x05B4, 5),  // Hebrew Hiriq
        (0x0628, 6),  // Arabic Beh
        (0x0650, 7),  // Arabic Kasra
        (0x0915, 8),  // Devanagari Ka
        (0x094D, 9),  // Devanagari Virama
        (0x0937, 10), // Devanagari Ssa
        (0x1780, 11), // Khmer Ka
        (0x17CA, 12), // Khmer Triisap
        (0x1000, 13), // Myanmar Ka
        (0x1039, 14), // Myanmar Virama
        (0x1B13, 15), // Balinese Ka
        (0x1B36, 16), // Balinese Ulu
    ];
    let advances = vec![500u16; 17];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 3),
        (3, 3),
        (4, 1),
        (5, 3),
        (6, 1),
        (7, 3),
        (8, 1),
        (9, 3),
        (10, 1),
        (11, 1),
        (12, 3),
        (13, 1),
        (14, 3),
        (15, 1),
        (16, 3),
    ]);
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::LookupSpec {
            ty: 4,
            flag: 0,
            mark_set: None,
            subtables: vec![support::mark_base(&[(5, 0, -100)], &[(4, 250, 400)])],
        }],
    );
    let font_bytes = support::font(17, map, &advances, vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::new(&font_bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);

    let make_plan = |dir, tag: &[u8; 4]| {
        ShapePlan::new(
            inst,
            ResolvedProperties {
                direction: dir,
                script: Some(Script::from_raw_tag(*tag)),
                language: None,
            },
            &[],
        )
        .with_eager_lookups()
    };

    let latn_plan = make_plan(Direction::Ltr, b"Latn");
    let hebr_plan = make_plan(Direction::Rtl, b"Hebr");
    let arab_plan = make_plan(Direction::Rtl, b"Arab");
    let deva_plan = make_plan(Direction::Ltr, b"Deva");
    let khmr_plan = make_plan(Direction::Ltr, b"Khmr");
    let mymr_plan = make_plan(Direction::Ltr, b"Mymr");
    let bali_plan = make_plan(Direction::Ltr, b"Bali");

    let mut buf = UnicodeBuffer::new();
    // Warm capacity and lazy_cache across all plans.
    fill_repeat(&mut buf, &[0x0061, 0x0316, 0x0350], 140);
    buf = shape(inst, &scale, &latn_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x05D1, 0x05B4], 140);
    buf = shape(inst, &scale, &hebr_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x0628, 0x0650], 140);
    buf = shape(inst, &scale, &arab_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x0915, 0x094D, 0x0937], 100);
    buf = shape(inst, &scale, &deva_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x1780, 0x17CA], 140);
    buf = shape(inst, &scale, &khmr_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x1000, 0x1039, 0x1000], 100);
    buf = shape(inst, &scale, &mymr_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x1B13, 0x1B36], 140);
    buf = shape(inst, &scale, &bali_plan, buf).into_unicode();

    for (name, plan, pat, reps) in [
        (
            "latn-2asc",
            &latn_plan,
            &[0x0061u32, 0x0316, 0x0350][..],
            80usize,
        ),
        ("hebr-gpos", &hebr_plan, &[0x05D1u32, 0x05B4][..], 80),
        ("arab-1mark", &arab_plan, &[0x0628u32, 0x0650][..], 80),
        (
            "deva-virama",
            &deva_plan,
            &[0x0915u32, 0x094D, 0x0937][..],
            80,
        ),
        ("khmr-1mark", &khmr_plan, &[0x1780u32, 0x17CA][..], 80),
        (
            "mymr-virama",
            &mymr_plan,
            &[0x1000u32, 0x1039, 0x1000][..],
            80,
        ),
        ("bali-1mark", &bali_plan, &[0x1B13u32, 0x1B36][..], 80),
    ] {
        fill_repeat(&mut buf, pat, reps);
        let (allocs, next_buf) = count_allocs(|| shape(inst, &scale, plan, buf).into_unicode());
        buf = next_buf;
        assert_eq!(allocs, 0, "{name} must not allocate on warm reused buffer");
    }
}
