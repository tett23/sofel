//! Allocation check for ADR 0447 I5: warm complex-script-pattern shaping
//! (apply_present, SkipLinks::back_ignore/fore_ignore, Digest::is_full,
//! PairCache::bind empty coords, add_utf ASCII+UTF-8, rotate_right)
//! performs zero heap allocations on a reused `UnicodeBuffer`.
//! The counting allocator serves the whole binary, so this file holds this
//! one test only (ADR 0185).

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

fn chain_fmt3(bt: &[&[u16]], inp: &[&[u16]], la: &[&[u16]], recs: &[(u16, u16)]) -> Vec<u8> {
    let bt_c: Vec<Vec<u8>> = bt.iter().map(|c| support::coverage(c)).collect();
    let in_c: Vec<Vec<u8>> = inp.iter().map(|c| support::coverage(c)).collect();
    let la_c: Vec<Vec<u8>> = la.iter().map(|c| support::coverage(c)).collect();
    let header =
        2 + (2 + 2 * bt.len()) + (2 + 2 * inp.len()) + (2 + 2 * la.len()) + (2 + 4 * recs.len());
    let mut b = Buf::new().u16(3);
    let mut off = header;
    b = b.u16(bt.len() as u16);
    for c in &bt_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(inp.len() as u16);
    for c in &in_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(la.len() as u16);
    for c in &la_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(recs.len() as u16);
    for &(seq_idx, lookup_idx) in recs {
        b = b.u16(seq_idx).u16(lookup_idx);
    }
    for c in bt_c.into_iter().chain(in_c).chain(la_c) {
        b = b.bytes(&c);
    }
    b.done()
}

#[test]
fn adr0447_i5_warm_complex_shaping_zero_alloc() {
    let cmap = vec![(0x61, 1), (0x62, 2), (0x63, 3), (0x0301, 4)];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 3), (5, 1), (6, 2)]);
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"ccmp", vec![0]), (b"calt", vec![1]), (b"liga", vec![2])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(1, 5)])]),
            support::lookup(
                6,
                0x0008,
                vec![chain_fmt3(&[&[5]], &[&[2]], &[&[3]], &[(0, 3)])],
            ),
            support::lookup(4, 0, vec![support::ligature_subst(5, &[(&[5], 6)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(2, 5)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            2,
            0x0008,
            vec![support::pair_pos(5, 3, -25)],
        )],
    );
    let font_bytes = support::font(
        10,
        &cmap,
        &[500; 10],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::for_shaping(&font_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    // Pre-warm buffer capacity and glyph/pair caches with longer UTF-8 + ASCII string
    // and the target string so all lazy caches are warm before measuring reuse.
    let mut buf = UnicodeBuffer::new();
    let warmup = "a\u{0301}b\u{0301}ca\u{0301}abcab\u{0301}ca\u{0301}a";
    let target = "a\u{0301}b\u{0301}caa\u{0301}c";
    for _ in 0..4 {
        buf.push_utf8(warmup.as_bytes(), 0, None);
        buf = shape(font.default_instance(), &scale, &plan, buf).into_unicode();
        buf.push_utf8(target.as_bytes(), 0, None);
        buf = shape(font.default_instance(), &scale, &plan, buf).into_unicode();
    }

    let mut opt_buf = Some(buf);
    let allocs = count_allocs(|| {
        let mut b = opt_buf.take().unwrap();
        for _ in 0..8 {
            b.push_utf8(target.as_bytes(), 0, None);
            let glyphs = shape(font.default_instance(), &scale, &plan, b);
            assert!(!glyphs.glyph_infos().is_empty());
            b = glyphs.into_unicode();
        }
        opt_buf = Some(b);
    });
    assert_eq!(
        allocs, 0,
        "expected 0 heap allocations on warm complex shaping, got {allocs}"
    );
}
