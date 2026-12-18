//! Allocation check for ADR 0243 I4 and A3: recursive context matching
//! (`recurse_func` -> inner `match_input`) performs zero heap allocations in
//! steady state, measured with a counting global allocator (ADR 0185). The
//! allocator serves the whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "support/mod.rs"]
mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::{coverage, lang, layout, lookup, single_pos, single_subst};

static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record_alloc(size: usize) {
    CALLS.fetch_add(1, Ordering::SeqCst);
    BYTES.fetch_add(size, Ordering::SeqCst);
}

// SAFETY: every method delegates unchanged to `std::alloc::System`, which upholds
// the `GlobalAlloc` contract; the counters only observe allocation counts and sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            record_alloc(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            record_alloc(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with `layout`.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `ptr`, `layout`, and `new_size` passes on to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            record_alloc(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize) {
    let base_calls = CALLS.load(Ordering::SeqCst);
    let base_bytes = BYTES.load(Ordering::SeqCst);
    let out = f();
    let calls = CALLS.load(Ordering::SeqCst).saturating_sub(base_calls);
    let bytes = BYTES.load(Ordering::SeqCst).saturating_sub(base_bytes);
    (out, calls, bytes)
}

fn context_coverages(glyph_lists: &[&[u16]], records: &[(u16, u16)]) -> Vec<u8> {
    let header = 6 + 2 * glyph_lists.len() + 4 * records.len();
    let mut body = Vec::new();
    let mut offsets = Vec::new();
    for list in glyph_lists {
        offsets.push((header + body.len()) as u16);
        body.extend_from_slice(&coverage(list));
    }
    let mut b = Vec::new();
    b.extend(3u16.to_be_bytes());
    b.extend((glyph_lists.len() as u16).to_be_bytes());
    b.extend((records.len() as u16).to_be_bytes());
    for off in offsets {
        b.extend(off.to_be_bytes());
    }
    for &(seq, lkp) in records {
        b.extend(seq.to_be_bytes());
        b.extend(lkp.to_be_bytes());
    }
    b.extend(body);
    b
}

fn chain_coverages(
    backtrack: &[&[u16]],
    input: &[&[u16]],
    lookahead: &[&[u16]],
    records: &[(u16, u16)],
) -> Vec<u8> {
    let header =
        10 + 2 * backtrack.len() + 2 * input.len() + 2 * lookahead.len() + 4 * records.len();
    let mut body = Vec::new();
    let mut push_covs = |lists: &[&[u16]]| -> Vec<u16> {
        let mut offs = Vec::with_capacity(lists.len());
        for list in lists {
            offs.push((header + body.len()) as u16);
            body.extend_from_slice(&coverage(list));
        }
        offs
    };
    let bt_offs = push_covs(backtrack);
    let in_offs = push_covs(input);
    let la_offs = push_covs(lookahead);

    let mut b = Vec::new();
    b.extend(3u16.to_be_bytes());
    b.extend((backtrack.len() as u16).to_be_bytes());
    bt_offs.iter().for_each(|&o| b.extend(o.to_be_bytes()));
    b.extend((input.len() as u16).to_be_bytes());
    in_offs.iter().for_each(|&o| b.extend(o.to_be_bytes()));
    b.extend((lookahead.len() as u16).to_be_bytes());
    la_offs.iter().for_each(|&o| b.extend(o.to_be_bytes()));
    b.extend((records.len() as u16).to_be_bytes());
    for &(seq, lkp) in records {
        b.extend(seq.to_be_bytes());
        b.extend(lkp.to_be_bytes());
    }
    b.extend(body);
    b
}

/// Builds a font with 10 nested levels of `ChainedSequenceContext` /
/// `SequenceContext` format 3 lookups in GSUB and 2 nested levels in GPOS.
fn build_depth_10_recursive_font() -> Vec<u8> {
    let mut gsub_lookups = Vec::new();
    // Lookup 0 (top-level): matches [1, 2, 3] with lookahead [4], recurses into lookup 1 at 0 and lookup 10 at 2.
    gsub_lookups.push(lookup(
        6,
        0,
        vec![chain_coverages(
            &[],
            &[&[1], &[2], &[3]],
            &[&[4]],
            &[(0, 1), (2, 10)],
        )],
    ));
    // Lookups 1..=9: alternating SequenceContext format 3 and ChainedSequenceContext format 3,
    // each with an early-fail subtable first ([1, 99]) so `match_input` executes repeatedly.
    for depth in 1..=9u16 {
        let next = depth + 1;
        if depth % 2 == 1 {
            gsub_lookups.push(lookup(
                6,
                0,
                vec![
                    chain_coverages(&[], &[&[1], &[99]], &[], &[(0, next)]),
                    chain_coverages(&[], &[&[1], &[2], &[3]], &[], &[(0, next)]),
                ],
            ));
        } else {
            gsub_lookups.push(lookup(
                5,
                0,
                vec![
                    context_coverages(&[&[1], &[99]], &[(0, next)]),
                    context_coverages(&[&[1], &[2]], &[(0, next)]),
                ],
            ));
        }
    }
    // Lookup 10: SingleSubst 1 -> 20, 3 -> 22.
    gsub_lookups.push(lookup(1, 0, vec![single_subst(&[(1, 20), (3, 22)])]));

    let gsub_table = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"calt", vec![0])],
        &gsub_lookups,
    );

    let gpos_table = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[
            lookup(
                8,
                0,
                vec![chain_coverages(&[], &[&[20], &[2]], &[&[22]], &[(0, 1)])],
            ),
            lookup(7, 0, vec![context_coverages(&[&[20], &[2]], &[(0, 2)])]),
            lookup(1, 0, vec![single_pos(&[20], 25, 10)]),
        ],
    );

    let cmap = vec![
        (u32::from(b'a'), 1),
        (u32::from(b'b'), 2),
        (u32::from(b'c'), 3),
        (u32::from(b'd'), 4),
    ];
    support::font(
        105,
        &cmap,
        &[500; 105],
        vec![(b"GSUB", gsub_table), (b"GPOS", gpos_table)],
    )
}

fn props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

#[test]
fn adr0243_i4_recursive_match_allocates_zero_bytes() {
    let data = build_depth_10_recursive_font();
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(instance, props(), &[]);

    // Warm up UnicodeBuffer / GlyphBuffer capacities outside the measurement window.
    let mut buf = UnicodeBuffer::new();
    buf.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    buf.push_utf8(b"abcdabcd", 0, None);
    let warm = shape(instance, &scale, &plan, buf);
    let glyphs: Vec<u32> = warm.glyph_infos().iter().map(|i| i.glyph).collect();
    assert_eq!(glyphs, [20, 2, 22, 4, 20, 2, 22, 4]);
    assert_eq!(warm.glyph_positions()[0].x_offset, 25);
    assert_eq!(warm.glyph_positions()[0].x_advance, 510);
    assert_eq!(warm.glyph_positions()[4].x_offset, 25);

    let mut buf = warm.into_unicode();
    buf.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    buf.push_utf8(b"abcdabcd", 0, None);
    let warm = shape(instance, &scale, &plan, buf);
    let mut buf = warm.into_unicode();
    let (buf, calls, bytes) = measure(|| {
        for _ in 0..8 {
            buf.push_utf8(b"abcdabcd", 0, None);
            let out = shape(instance, &scale, &plan, buf);
            assert!(
                out.glyph_infos()
                    .iter()
                    .map(|i| i.glyph)
                    .eq([20, 2, 22, 4, 20, 2, 22, 4])
            );
            assert_eq!(out.glyph_positions()[0].x_offset, 25);
            buf = out.into_unicode();
        }
        buf
    });
    drop(buf);

    assert_eq!(
        (calls, bytes),
        (0, 0),
        "recursive context matching should make 0 heap allocations in steady state, got {calls} calls ({bytes} bytes)"
    );
}
