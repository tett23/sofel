//! Zero-allocation tests for root ADR 0493 warm short ligature + `MarkMark` mark-set path.

#![allow(
    unsafe_code,
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod support;

use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::alloc::System;

use sofel_font::{Font, read::Tag};
use sofel_shape::{
    BufferFlags, Direction, Feature, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer,
    shape,
};
use support::LookupSpec;
use support::build::Buf;

struct CountingAlloc;

static COUNTING: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

// SAFETY: delegates allocation and deallocation directly to `std::alloc::System`.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNTING.load(Ordering::Relaxed) {
            ALLOCS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: `layout` satisfies the `GlobalAlloc::alloc` contract forwarded from the caller.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from a prior `System.alloc` call with matching layout.
        unsafe { System.dealloc(ptr, layout) };
    }
}

fn count_allocs<T>(f: impl FnOnce() -> T) -> (usize, T) {
    ALLOCS.store(0, Ordering::SeqCst);
    COUNTING.store(true, Ordering::SeqCst);
    let out = f();
    COUNTING.store(false, Ordering::SeqCst);
    (ALLOCS.load(Ordering::SeqCst), out)
}

fn gdef_with_mark_set(classes: &[(u16, u16)], mark_set: &[u16]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();
    let cov = support::coverage(mark_set);
    let mgs = Buf::new().u16(1).u16(1).u32(8).bytes(&cov).done();
    let cd_off = 14u16;
    let mgs_off = cd_off + cd.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(mgs_off)
        .bytes(&cd)
        .bytes(&mgs)
        .done()
}

#[test]
fn adr0493_i5_warm_short_ligature_and_marks_zero_alloc() {
    let gdef = gdef_with_mark_set(&[(15, 2), (25, 2), (20, 3), (21, 3)], &[20, 21]);
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"ccmp", vec![0]), (b"dlig", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 15)])]),
            support::lookup(4, 0, vec![support::ligature_subst(15, &[(&[11], 25)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"mark", b"mkmk"],
        vec![
            support::lookup(
                4,
                0,
                vec![support::mark_base(&[(20, 5, 10)], &[(25, 200, 600)])],
            ),
            LookupSpec {
                ty: 6,
                flag: 0,
                mark_set: Some(0),
                subtables: vec![support::mark_base(&[(21, 0, -30)], &[(20, 0, 100)])],
            },
        ],
    );
    let bytes = support::font(
        32,
        &[(0x61, 10), (0x62, 11), (0x0300, 20), (0x0301, 21)],
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("valid font");
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let feat = [Feature {
        tag: Tag::new(b"dlig"),
        value: 1,
        start: 0,
        end: u32::MAX,
    }];
    let plan = ShapePlan::new(inst, props, &feat);

    let cps = [0x61u32, 0x62, 0x0300, 0x0301];
    let mut buf = UnicodeBuffer::new();
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
    buf.set_flags(BufferFlags::DEFAULT);
    for _ in 0..3 {
        let out = shape(inst, &scale, &plan, buf);
        buf = out.into_unicode();
        for (idx, &cp) in cps.iter().enumerate() {
            buf.push(cp, idx as u32);
        }
        buf.set_flags(BufferFlags::DEFAULT);
    }

    let (allocs, out) = count_allocs(|| shape(inst, &scale, &plan, buf));
    assert_eq!(
        allocs, 0,
        "warm short ligature + mark-set mkmk must not heap-allocate"
    );
    assert_eq!(out.glyph_infos()[0].glyph, 25);
    assert_eq!(out.glyph_positions().len(), 3);
}
