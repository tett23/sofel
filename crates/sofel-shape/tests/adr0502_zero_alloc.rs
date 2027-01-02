//! Zero-allocation test for root ADR 0502 (I1, I2):
//! Warm reused-buffer shaping on `HEBREW_SWAP` (`wide_cmap` reused) and
//! `apply_short_ligature_soa` (`HAS_LIG_PROPS` + `!have_output` scan) performs
//! zero heap allocations.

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

#[test]
fn adr0502_i1_i2_warm_buffer_reuse_zero_alloc() {
    let hebrew = support::font(
        20,
        &[
            (0x007E, 5),
            (0x0080, 6),
            (0x05D1, 10),
            (0x05BC, 11),
            (0x05B8, 12),
        ],
        &[500; 20],
        vec![
            (b"GDEF", support::gdef(&[(10, 1), (11, 3), (12, 3)])),
            (
                b"GSUB",
                support::simple_layout(
                    &[b"ccmp"],
                    vec![support::lookup(
                        1,
                        0,
                        vec![support::single_subst(&[(11, 13)])],
                    )],
                ),
            ),
        ],
    );
    assert_warm_zero_alloc(
        "hebrew wide_cmap + no_mark_attach",
        &hebrew,
        *b"Hebr",
        Direction::Rtl,
        &[0x007E, 0x0080, 0x05D1, 0x05BC, 0x05B8],
    );

    let short_lig = support::font(
        32,
        &[(b'a' as u32, 10), (b'b' as u32, 11), (b'c' as u32, 12)],
        &[500; 32],
        vec![(
            b"GSUB",
            support::simple_layout(
                &[b"liga"],
                vec![support::lookup(
                    4,
                    0,
                    vec![support::ligature_subst(11, &[(&[12], 20)])],
                )],
            ),
        )],
    );
    assert_warm_zero_alloc(
        "short_ligature HAS_LIG_PROPS + !have_output",
        &short_lig,
        *b"Latn",
        Direction::Ltr,
        &[b'a' as u32, b'a' as u32, b'b' as u32, b'c' as u32],
    );
}
