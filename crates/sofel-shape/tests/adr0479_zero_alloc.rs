//! Zero-allocation tests for root ADR 0479 warm shaping paths.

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
fn adr0479_a1_warm_reused_buffer_zero_alloc() {
    let mut map: Vec<(u32, u16)> = (b'a'..=b'z')
        .enumerate()
        .map(|(i, c)| (u32::from(c), (i + 1) as u16))
        .collect();
    map.extend_from_slice(&[
        (0x0350, 27), // non-composable mark
        (0x0327, 28), // cedilla
        (0x05D1, 29), // Hebrew Bet
        (0x05B4, 30), // Hebrew Hiriq
        (0x0627, 31), // Arabic Alef
        (0x0628, 32), // Arabic Beh
        (0x0653, 33), // Arabic Maddah
        (0x064E, 34), // Arabic Fatha
        (0x0915, 35), // Devanagari Ka
        (0x0924, 36), // Devanagari Ta
        (0x093E, 37), // Devanagari Aa
    ]);
    let advances = vec![500u16; 38];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (27, 3),
        (28, 3),
        (29, 1),
        (30, 3),
        (31, 1),
        (32, 1),
        (33, 3),
        (34, 3),
        (35, 1),
        (36, 1),
        (37, 2),
    ]);
    let gpos = support::simple_layout(
        &[b"kern", b"mark"],
        vec![
            support::LookupSpec {
                ty: 2,
                flag: 0,
                mark_set: None,
                subtables: vec![support::pair_pos(1, 2, -25)],
            },
            support::LookupSpec {
                ty: 4,
                flag: 0,
                mark_set: None,
                subtables: vec![support::mark_base(&[(30, 0, -100)], &[(29, 250, 400)])],
            },
        ],
    );
    let gsub = support::simple_layout(
        &[b"init", b"medi"],
        vec![
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(32, 1)])],
            },
            support::LookupSpec {
                ty: 1,
                flag: 0,
                mark_set: None,
                subtables: vec![support::single_subst(&[(32, 2)])],
            },
        ],
    );
    let font_bytes = support::font(
        38,
        &map,
        &advances,
        vec![(b"GDEF", gdef), (b"GPOS", gpos), (b"GSUB", gsub)],
    );
    let font = Font::new(&font_bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);

    let latn_plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(*b"Latn")),
            language: None,
        },
        &[],
    )
    .with_eager_lookups();
    let arab_plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Rtl,
            script: Some(Script::from_raw_tag(*b"Arab")),
            language: None,
        },
        &[],
    )
    .with_eager_lookups();
    let hebr_plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Rtl,
            script: Some(Script::from_raw_tag(*b"Hebr")),
            language: None,
        },
        &[],
    )
    .with_eager_lookups();
    let deva_plan = ShapePlan::new(
        inst,
        ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(*b"Deva")),
            language: None,
        },
        &[],
    )
    .with_eager_lookups();

    let mut buf = UnicodeBuffer::new();
    // Pre-allocate capacity above all subsequent warm runs.
    let warmup_pat: Vec<u32> = (b'a'..=b'z').map(u32::from).collect();
    fill_repeat(&mut buf, &warmup_pat, 16); // 416 glyphs
    buf = shape(inst, &scale, &latn_plan, buf).into_unicode();

    // Pre-warm lazy_cache once per shaper/plan if needed.
    fill_repeat(&mut buf, &[0x0627, 0x0628], 140);
    buf = shape(inst, &scale, &arab_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x05D1, 0x05B4], 140);
    buf = shape(inst, &scale, &hebr_plan, buf).into_unicode();
    fill_repeat(&mut buf, &[0x0915, 0x0924, 0x093E], 95);
    buf = shape(inst, &scale, &deva_plan, buf).into_unicode();

    // 1. G2: Default LTR ASCII fused path.
    fill_repeat(&mut buf, &[b'a' as u32, b'b' as u32, b'c' as u32], 90);
    let (allocs_latn, mut buf) =
        count_allocs(|| shape(inst, &scale, &latn_plan, buf).into_unicode());
    assert_eq!(
        allocs_latn, 0,
        "warm G2 default LTR ASCII must not allocate"
    );

    // 2. G1: Non-composable multi-mark reordering + compose-skip.
    fill_repeat(&mut buf, &[b'a' as u32, 0x0350, 0x0327], 80);
    let (allocs_marks, mut buf) =
        count_allocs(|| shape(inst, &scale, &latn_plan, buf).into_unicode());
    assert_eq!(allocs_marks, 0, "warm G1 mark normalize must not allocate");

    // 3. G1: Hebrew GPOS mark gating.
    fill_repeat(&mut buf, &[0x05D1, 0x05B4], 100);
    let (allocs_hebr, mut buf) =
        count_allocs(|| shape(inst, &scale, &hebr_plan, buf).into_unicode());
    assert_eq!(allocs_hebr, 0, "warm G1 Hebrew GPOS mark must not allocate");

    // 4. G4: Arabic `setup_masks` + `substitute_pre_short_cached`.
    fill_repeat(&mut buf, &[0x0627, 0x0628], 130);
    let (allocs_arab, mut buf) =
        count_allocs(|| shape(inst, &scale, &arab_plan, buf).into_unicode());
    assert_eq!(
        allocs_arab, 0,
        "warm G4 Arabic short-cached must not allocate"
    );

    // 5. G4: Devanagari `ComposedDiacriticsNoShortCircuit` in `substitute_pre_short_cached`.
    fill_repeat(&mut buf, &[0x0915, 0x0924, 0x093E], 90);
    let (allocs_deva, _buf) = count_allocs(|| shape(inst, &scale, &deva_plan, buf).into_unicode());
    assert_eq!(
        allocs_deva, 0,
        "warm G4 Deva short-cached must not allocate"
    );
}
