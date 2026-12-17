//! Allocation check for ADR 0247 I2 and I5: reusing `UnicodeBuffer`
//! across `shape` and `GlyphBuffer::into_unicode` performs zero heap
//! allocations on round 2 after warmup, and produces the exact same
//! glyphs and positions as fresh single-line shaping. The counting
//! allocator serves the whole binary, so this file holds this one test
//! only (ADR 0185).

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod support;

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, GlyphInfo, GlyphPosition, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record_alloc(size: usize) {
    ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
    ALLOC_BYTES.fetch_add(size, Ordering::SeqCst);
}

// SAFETY: every method delegates unchanged to `std::alloc::System`, which
// upholds the `GlobalAlloc` contract; the counters only observe counts and sizes.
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
        // SAFETY: `ptr` came from `System` with `layout`, as the caller
        // promises for this allocator.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `ptr`, `layout` and `new_size`
        // passes on to `System`.
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            record_alloc(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn build_test_font() -> Vec<u8> {
    // Glyphs: 0 .notdef, 1 'a', 2 'b', 3 U+0301, 4 'f', 5 'i', 6 'fi', 7 'x', 8 'y'.
    let cmap = vec![
        (u32::from('a'), 1),
        (u32::from('b'), 2),
        (0x0301, 3),
        (u32::from('f'), 4),
        (u32::from('i'), 5),
        (u32::from('x'), 7),
        (u32::from('y'), 8),
    ];
    let advances = [500, 510, 520, 0, 300, 250, 550, 400, 450];
    let gsub = support::simple_layout(
        &[b"ccmp", b"liga"],
        vec![
            // Single substitution 'f' -> 'fi' (6) to exercise GSUB without `match_positions` (ADR 0243).
            support::lookup(1, 0, vec![support::single_subst(&[(4, 6)])]),
            // Expand 'b' -> [7, 8] to force `have_separate_output` (`Buffer::out`).
            support::lookup(2, 0, vec![support::multiple_subst(2, &[7, 8])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"mark", b"kern"],
        vec![
            support::lookup(
                4,
                0x0100,
                vec![support::mark_base(&[(3, 10, 20)], &[(1, 300, 400)])],
            ),
            support::lookup(2, 0, vec![support::pair_pos(1, 6, -30)]),
        ],
    );
    let gdef = support::gdef(&[(1, 1), (3, 3), (4, 1), (5, 1), (6, 2), (7, 1), (8, 1)]);
    // Include `trak` so `tracking` runs during `position()`.
    let mut trak = vec![
        0, 1, 0, 0, 0, 0, 0, 12, 0, 0, 0, 0, 0, 1, 0, 2, 0, 0, 0, 28, 0, 0, 0, 0, 0, 0, 0, 36,
    ];
    trak.extend((8i32 << 16).to_be_bytes());
    trak.extend((16i32 << 16).to_be_bytes());
    trak.extend(20i16.to_be_bytes());
    trak.extend((-10i16).to_be_bytes());
    support::font(
        9,
        &cmap,
        &advances,
        vec![
            (b"GSUB", gsub),
            (b"GPOS", gpos),
            (b"GDEF", gdef),
            (b"trak", trak),
        ],
    )
}

#[test]
fn adr0247_i2_i5_reused_glyph_buffer_loop_zero_allocs() {
    let bytes = build_test_font();
    let font = Font::new(&bytes, 0).unwrap();
    let instance = font.default_instance();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let plan = ShapePlan::new(instance, props, &[]);

    let long_line = "a\u{0301}fib".repeat(125); // 500 bytes, exercises clusters, ligatures, expansion, marks, trak.
    let lines: [&str; 20] = [
        &long_line,
        "a",
        "",
        "aba",
        "fi",
        "a\u{0301}",
        "bbbb",
        "",
        "a\u{0301}fib",
        "fia",
        "ab\u{0301}",
        "b",
        "",
        "fififia",
        "a\u{0301}a\u{0301}b",
        "fa",
        "",
        "bfi",
        "aa",
        "fib",
    ];

    let flags = BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    let expected: Vec<(Vec<GlyphInfo>, Vec<GlyphPosition>)> = lines
        .iter()
        .map(|line| {
            let mut b = UnicodeBuffer::new();
            b.set_flags(flags);
            b.push_utf8(line.as_bytes(), 0, None);
            let g = shape(instance, &scale, &plan, b);
            (g.glyph_infos().to_vec(), g.glyph_positions().to_vec())
        })
        .collect();

    // Round 1: warmup buffer capacities to the longest line.
    let mut buffer = UnicodeBuffer::new();
    buffer.set_flags(flags);
    for (i, line) in lines.iter().enumerate() {
        buffer.push_utf8(line.as_bytes(), 0, None);
        let glyphs = shape(instance, &scale, &plan, buffer);
        assert_eq!(
            glyphs.glyph_infos(),
            expected[i].0.as_slice(),
            "round 1 line {i}"
        );
        assert_eq!(
            glyphs.glyph_positions(),
            expected[i].1.as_slice(),
            "round 1 line {i}"
        );
        buffer = glyphs.into_unicode();
    }

    // Round 2: steady-state shaping across long, short, and empty lines must perform 0 heap allocations.
    let mut round2_events = 0usize;
    let mut round2_bytes = 0usize;
    for (i, line) in lines.iter().enumerate() {
        let events_before = ALLOC_EVENTS.load(Ordering::SeqCst);
        let bytes_before = ALLOC_BYTES.load(Ordering::SeqCst);

        buffer.push_utf8(line.as_bytes(), 0, None);
        let glyphs = shape(instance, &scale, &plan, buffer);

        let events_after = ALLOC_EVENTS.load(Ordering::SeqCst);
        let bytes_after = ALLOC_BYTES.load(Ordering::SeqCst);
        round2_events = round2_events.saturating_add(events_after.saturating_sub(events_before));
        round2_bytes = round2_bytes.saturating_add(bytes_after.saturating_sub(bytes_before));

        assert_eq!(
            glyphs.glyph_infos(),
            expected[i].0.as_slice(),
            "round 2 line {i}"
        );
        assert_eq!(
            glyphs.glyph_positions(),
            expected[i].1.as_slice(),
            "round 2 line {i}"
        );

        let events_before_recycle = ALLOC_EVENTS.load(Ordering::SeqCst);
        let bytes_before_recycle = ALLOC_BYTES.load(Ordering::SeqCst);
        buffer = glyphs.into_unicode();
        let events_after_recycle = ALLOC_EVENTS.load(Ordering::SeqCst);
        let bytes_after_recycle = ALLOC_BYTES.load(Ordering::SeqCst);
        round2_events = round2_events
            .saturating_add(events_after_recycle.saturating_sub(events_before_recycle));
        round2_bytes =
            round2_bytes.saturating_add(bytes_after_recycle.saturating_sub(bytes_before_recycle));
    }

    assert_eq!(
        (round2_events, round2_bytes),
        (0, 0),
        "expected zero heap allocations in round 2"
    );
}
