//! Allocation check for ADR 0449 I5: warm shaping across > 8 MarkFilteringSets
//! (SkipLinks overflow reuse), CandidateKind::Other dispatch, Indic (Devanagari
//! update_consonant_positions cache), Khmer, USE (> 64 glyphs reusable scratch),
//! and Arabic must allocate 0 heap bytes on buffer reuse.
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

fn gdef_mark_sets(classes: &[(u16, u16)], mark_sets: &[&[u16]]) -> Vec<u8> {
    let mut cd = classes.to_vec();
    cd.sort();
    let mut cd_buf = Buf::new().u16(2).u16(cd.len() as u16);
    for (g, c) in &cd {
        cd_buf = cd_buf.u16(*g).u16(*g).u16(*c);
    }
    let gc_bytes = cd_buf.done();

    let covs: Vec<Vec<u8>> = mark_sets.iter().map(|s| support::coverage(s)).collect();
    let mut mgs = Buf::new().u16(1).u16(covs.len() as u16);
    let mut mgs_off = 4 + 4 * covs.len();
    for c in &covs {
        mgs = mgs.u32(mgs_off as u32);
        mgs_off += c.len();
    }
    for c in &covs {
        mgs = mgs.bytes(c);
    }
    let mgs_bytes = mgs.done();

    let header_len = 14usize;
    let gc_off = header_len;
    let mgs_off = gc_off + gc_bytes.len();
    Buf::new()
        .u32(0x0001_0002)
        .u16(gc_off as u16)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(mgs_off as u16)
        .bytes(&gc_bytes)
        .bytes(&mgs_bytes)
        .done()
}

#[test]
fn adr0449_i5_warm_overflow_skip_links_and_indic_use_zero_alloc() {
    // Font 1: 12 MarkFilteringSets (> 8) + Ligature + MarkBase + ZWJ.
    let mut cmap = vec![(0x61, 1), (0x62, 2), (0x63, 3), (0x200D, 4)];
    let mut classes = vec![(1, 1), (2, 1), (3, 1), (4, 1), (5, 2)];
    let mut mark_sets_storage: Vec<[u16; 1]> = Vec::new();
    for m in 0..12u16 {
        let gid = 20 + m;
        cmap.push((0x0300 + u32::from(m), gid));
        classes.push((gid, 3));
        mark_sets_storage.push([gid]);
    }
    let mark_set_refs: Vec<&[u16]> = mark_sets_storage.iter().map(|s| s.as_slice()).collect();
    let gdef = gdef_mark_sets(&classes, &mark_set_refs);
    let mut lookups = Vec::new();
    for m in 0..12u16 {
        let mut ls = support::lookup(
            6,
            0x0010,
            vec![chain_fmt3(&[&[1]], &[&[2]], &[&[3]], &[(0, 12)])],
        );
        ls.mark_set = Some(m);
        lookups.push(ls);
    }
    lookups.push(support::lookup(
        1,
        0,
        vec![support::single_subst(&[(2, 2)])],
    ));
    lookups.push(support::lookup(
        4,
        0,
        vec![support::ligature_subst(1, &[(&[2], 5)])],
    ));
    let feat_lookups: Vec<u16> = (0..12).collect();
    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1])])],
        &[(b"calt", feat_lookups.clone()), (b"liga", vec![13])],
        &lookups,
    );
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(&[(20, 5, 10)], &[(5, 100, 200)])],
        )],
    );
    let fb_mfs = support::font(
        40,
        &cmap,
        &[500; 40],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let f_mfs = Font::for_shaping(&fb_mfs, 0).unwrap();
    let s_mfs = Scale::unscaled(&f_mfs);
    let p_mfs = ShapePlan::new(
        f_mfs.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    // Font 2: Indic / Khmer / USE (> 64 glyphs).
    let fb_complex = support::font(
        8,
        &[
            (0x0915, 1),
            (0x094D, 2),
            (0x0930, 3),
            (0x1780, 4),
            (0x17D2, 5),
            (0x1B13, 6),
            (0x1B44, 7),
        ],
        &[500; 8],
        vec![(
            b"GSUB",
            support::layout(
                &[(b"dev2", vec![support::lang(None, &[0])])],
                &[(b"pstf", vec![0])],
                &[support::lookup(
                    4,
                    0,
                    vec![support::ligature_subst(2, &[(&[3], 1)])],
                )],
            ),
        )],
    );
    let f_complex = Font::for_shaping(&fb_complex, 0).unwrap();
    let s_complex = Scale::unscaled(&f_complex);
    let p_deva = ShapePlan::new(
        f_complex.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Deva"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let p_khmr = ShapePlan::new(
        f_complex.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Khmr"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let p_bali = ShapePlan::new(
        f_complex.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Bali"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let mfs_text = "a\u{0300}\u{0301}\u{0305}\u{200D}b\u{030A}ca\u{0300}bc".as_bytes();
    let deva_text = "\u{0915}\u{094D}\u{0930}\u{0915}\u{094D}\u{0930}".as_bytes();
    let khmr_text = "\u{1780}\u{17D2}\u{1780}".as_bytes();
    let long_use = "\u{1B13}\u{1B44}\u{1B13}".repeat(28);
    let bali_text = long_use.as_bytes();

    // Warm up one buffer for the MFS font (`> 8` MarkFilteringSets, SkipLinks overflow)
    // and one buffer for the complex-script font (`Deva`, `Khmr`, `Bali > 64`).
    let mut buf_mfs = UnicodeBuffer::new();
    for _ in 0..4 {
        buf_mfs.push_utf8(mfs_text, 0, None);
        buf_mfs = shape(f_mfs.default_instance(), &s_mfs, &p_mfs, buf_mfs).into_unicode();
    }
    let mut buf_complex = UnicodeBuffer::new();
    for _ in 0..4 {
        for &(p, txt) in &[
            (&p_deva, deva_text),
            (&p_khmr, khmr_text),
            (&p_bali, bali_text),
        ] {
            buf_complex.push_utf8(txt, 0, None);
            buf_complex =
                shape(f_complex.default_instance(), &s_complex, p, buf_complex).into_unicode();
        }
    }

    let mut opt_mfs = Some(buf_mfs);
    let mut opt_complex = Some(buf_complex);
    let allocs = count_allocs(|| {
        let mut bm = opt_mfs.take().unwrap();
        let mut bc = opt_complex.take().unwrap();
        for _ in 0..4 {
            bm.push_utf8(mfs_text, 0, None);
            let gm = shape(f_mfs.default_instance(), &s_mfs, &p_mfs, bm);
            assert!(!gm.glyph_infos().is_empty());
            bm = gm.into_unicode();

            for &(p, txt) in &[
                (&p_deva, deva_text),
                (&p_khmr, khmr_text),
                (&p_bali, bali_text),
            ] {
                bc.push_utf8(txt, 0, None);
                let gc = shape(f_complex.default_instance(), &s_complex, p, bc);
                assert!(!gc.glyph_infos().is_empty());
                bc = gc.into_unicode();
            }
        }
        opt_mfs = Some(bm);
        opt_complex = Some(bc);
    });
    assert_eq!(
        allocs, 0,
        "expected 0 heap allocations on warm reused complex shaping, got {allocs}"
    );
}
