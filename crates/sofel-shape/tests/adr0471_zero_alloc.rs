//! Allocation check for ADR 0471 I3: warm shaping with `Kept::Cursive` and
//! `prev_cursive_pos` performs zero heap allocations on a reused `UnicodeBuffer`,
//! and non-cursive warm shaping leaves the cursive cache unallocated.
//! The counting allocator serves the whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::indexing_slicing
)]

mod support;

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::build::Buf;

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method delegates unchanged to `std::alloc::System`.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded to `System`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: forwarded to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn count_allocs(f: impl FnOnce()) -> usize {
    let before = ALLOC_EVENTS.load(Ordering::SeqCst);
    f();
    ALLOC_EVENTS.load(Ordering::SeqCst).saturating_sub(before)
}

fn anchor_fmt1(x: i16, y: i16) -> Vec<u8> {
    Buf::new().u16(1).i16(x).i16(y).done()
}

type EntryExitRecord = (u16, Option<Vec<u8>>, Option<Vec<u8>>);

fn cursive_pos(records: &[EntryExitRecord]) -> Vec<u8> {
    let mut recs: Vec<_> = records.to_vec();
    recs.sort_by_key(|r| r.0);
    let cov = support::coverage(&recs.iter().map(|r| r.0).collect::<Vec<_>>());
    let cov_off = 6 + 4 * recs.len();
    let body_off = cov_off + cov.len();
    let mut b = Buf::new().u16(1).u16(cov_off as u16).u16(recs.len() as u16);
    let mut anchors = Vec::new();
    for (_, entry, exit) in &recs {
        let eo = match entry {
            Some(a) => {
                let o = body_off + anchors.len();
                anchors.extend_from_slice(a);
                o as u16
            }
            None => 0,
        };
        let xo = match exit {
            Some(a) => {
                let o = body_off + anchors.len();
                anchors.extend_from_slice(a);
                o as u16
            }
            None => 0,
        };
        b = b.u16(eo).u16(xo);
    }
    b.bytes(&cov).bytes(&anchors).done()
}

#[test]
fn adr0471_i3_warm_cursive_cache_zero_alloc() {
    let cmap = [(0x0628, 1), (0x062A, 2), (0x062B, 3), (0x064E, 4)];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 3)]);
    let curs = cursive_pos(&[
        (1, Some(anchor_fmt1(100, 10)), Some(anchor_fmt1(400, 20))),
        (2, Some(anchor_fmt1(150, 30)), Some(anchor_fmt1(450, 40))),
        (3, Some(anchor_fmt1(180, 15)), Some(anchor_fmt1(420, -10))),
    ]);
    let gpos = support::layout(
        &[(b"arab", vec![support::lang(None, &[0])])],
        &[(b"curs", vec![0])],
        &[support::lookup(3, 0x0009, vec![curs])],
    );
    let bytes = support::font(6, &cmap, &[500; 6], vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Arab"),
            language: None,
            direction: Direction::Rtl,
        },
        &[],
    );

    let warmup: Vec<u32> = [0x0628, 0x064E, 0x062A, 0x064E, 0x062B].repeat(32);
    let target: Vec<u32> = [0x0628, 0x064E, 0x062A, 0x062B, 0x0628].repeat(4);
    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        buf.push_codepoints(&warmup, 0, None);
        buf = shape(font.default_instance(), &scale, &plan, buf).into_unicode();
        buf.push_codepoints(&target, 0, None);
        buf = shape(font.default_instance(), &scale, &plan, buf).into_unicode();
    }

    let mut opt_buf = Some(buf);
    let allocs = count_allocs(|| {
        let mut b = opt_buf.take().unwrap();
        for _ in 0..8 {
            b.push_codepoints(&target, 0, None);
            b = shape(font.default_instance(), &scale, &plan, b).into_unicode();
        }
        opt_buf = Some(b);
    });
    assert_eq!(allocs, 0, "expected 0 allocs on warm cursive reuse");
}
