//! Zero-allocation test for root ADR 0487 (I4):
//! Warm reused buffer shaping for Arabic (`joining_with_masks`), Devanagari
//! (`indic` <= 8 char warm `indic_pos` + `vowel_constraints` fast scan),
//! Khmer, and Myanmar performs zero heap allocations.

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

fn assert_warm_zero_alloc(
    label: &str,
    font_bytes: &[u8],
    tag: [u8; 4],
    dir: Direction,
    cps: &[u32],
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

    fill(&mut buf, 16);
    buf = shape(inst, &scale, &plan, buf).into_unicode();
    fill(&mut buf, 1);
    buf = shape(inst, &scale, &plan, buf).into_unicode();

    fill(&mut buf, 1);
    let (allocs, buf2) = count_allocs(|| shape(inst, &scale, &plan, buf).into_unicode());
    assert_eq!(allocs, 0, "{label} must not allocate when warm");
    drop(buf2);
}

fn script_layout(
    script: &[u8; 4],
    features: &[&[u8; 4]],
    lookups: Vec<support::LookupSpec>,
) -> Vec<u8> {
    let idx: Vec<u16> = (0..features.len() as u16).collect();
    let feats: Vec<(&[u8; 4], Vec<u16>)> = features
        .iter()
        .enumerate()
        .map(|(i, t)| (*t, vec![i as u16]))
        .collect();
    support::layout(
        &[
            (script, vec![support::lang(None, &idx)]),
            (b"DFLT", vec![support::lang(None, &idx)]),
        ],
        &feats,
        &lookups,
    )
}

#[test]
fn adr0487_i4_shaper_fast_paths_warm_zero_alloc() {
    let arab = support::font(
        6,
        &[(0x0628, 1), (0x0644, 2)],
        &[500u16; 6],
        vec![(
            b"GSUB",
            script_layout(
                b"arab",
                &[b"init", b"fina"],
                vec![
                    support::lookup(1, 0, vec![support::single_subst(&[(1, 3), (2, 4)])]),
                    support::lookup(1, 0, vec![support::single_subst(&[(1, 5), (2, 5)])]),
                ],
            ),
        )],
    );
    assert_warm_zero_alloc("arabic", &arab, *b"Arab", Direction::Rtl, &[0x0628, 0x0644]);

    let deva = support::font(
        6,
        &[(0x0915, 1), (0x094D, 2), (0x0924, 3)],
        &[500u16; 6],
        vec![(
            b"GSUB",
            script_layout(
                b"dev2",
                &[b"blwf", b"half"],
                vec![
                    support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 4)])]),
                    support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 5)])]),
                ],
            ),
        )],
    );
    assert_warm_zero_alloc(
        "devanagari",
        &deva,
        *b"Deva",
        Direction::Ltr,
        &[0x0915, 0x094D, 0x0924],
    );

    let khmr = support::font(
        5,
        &[(0x1780, 1), (0x17D2, 2), (0x1781, 3)],
        &[500u16; 5],
        vec![(
            b"GSUB",
            script_layout(
                b"khmr",
                &[b"blwf"],
                vec![support::lookup(
                    4,
                    0,
                    vec![support::ligature_subst(2, &[(&[3], 4)])],
                )],
            ),
        )],
    );
    assert_warm_zero_alloc(
        "khmer",
        &khmr,
        *b"Khmr",
        Direction::Ltr,
        &[0x1780, 0x17D2, 0x1781],
    );

    let mymr = support::font(
        5,
        &[(0x1000, 1), (0x1039, 2), (0x1001, 3)],
        &[500u16; 5],
        vec![(
            b"GSUB",
            script_layout(
                b"mym2",
                &[b"blwf"],
                vec![support::lookup(
                    4,
                    0,
                    vec![support::ligature_subst(2, &[(&[3], 4)])],
                )],
            ),
        )],
    );
    assert_warm_zero_alloc(
        "myanmar",
        &mymr,
        *b"Mymr",
        Direction::Ltr,
        &[0x1000, 0x1039, 0x1001],
    );
}
