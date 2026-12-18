//! Allocation check for ADR 0247 I3 (and I4): empty and short variable-font
//! lines skip the 1,040 B `AdvanceCache` heap allocation while long lines
//! allocate it once and all lengths produce identical advances. The counting
//! allocator serves the whole binary, so this file holds this one test only
//! (ADR 0185).

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod support;

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_font::var::{AdvanceCache, Location, StoreKind, Variation};
use sofel_shape::{
    Direction, ResolvedProperties, Scale, Script, ShapePlan, SubFont, UnicodeBuffer, shape,
    shape_fallback, shape_with_subfont,
};

static ALLOC_EVENTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);
static MAX_ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record_alloc(size: usize) {
    ALLOC_EVENTS.fetch_add(1, Ordering::SeqCst);
    ALLOC_BYTES.fetch_add(size, Ordering::SeqCst);
    MAX_ALLOC_BYTES.fetch_max(size, Ordering::SeqCst);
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

fn variable_font_bytes() -> Vec<u8> {
    // Axis `wght` with min=0, default=400, max=900 so wght=500 is non-default.
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 400 << 16, 900 << 16] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let store = [
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, 0, 2, 0, 1, 0, 1,
        0, 0, 0, 50, 0xff, 0xd8,
    ];
    let mut hvar = vec![0, 1, 0, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    hvar.extend_from_slice(&store);
    let gsub = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(3, &[(&[4], 5)])],
        )],
    );
    support::font(
        6,
        &[
            (u32::from('a'), 1),
            (u32::from('b'), 2),
            (u32::from('f'), 3),
            (u32::from('i'), 4),
        ],
        &[500, 510, 520, 300, 250, 550],
        vec![(b"fvar", fvar), (b"HVAR", hvar), (b"GSUB", gsub)],
    )
}

fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    MAX_ALLOC_BYTES.store(0, Ordering::SeqCst);
    let events_before = ALLOC_EVENTS.load(Ordering::SeqCst);
    let bytes_before = ALLOC_BYTES.load(Ordering::SeqCst);
    let res = f();
    let events_after = ALLOC_EVENTS.load(Ordering::SeqCst);
    let bytes_after = ALLOC_BYTES.load(Ordering::SeqCst);
    let max_single = MAX_ALLOC_BYTES.load(Ordering::SeqCst);
    (
        res,
        events_after.saturating_sub(events_before),
        bytes_after.saturating_sub(bytes_before),
        max_single,
    )
}

#[test]
fn adr0247_i3_empty_line_variable_font_skips_advance_cache() {
    let bytes = variable_font_bytes();
    let font = Font::new(&bytes, 0).unwrap();
    let mut loc = Location::new(&font, None, &[Variation::parse("wght=500").unwrap()]);
    assert!(loc.hb_nonzero());
    let instance = font.instance(&loc);
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let plan = ShapePlan::new(instance, props.clone(), &[]);

    // 1. Fresh empty buffer on variable font: 0 allocations, preserves Direction.
    let empty_buf = UnicodeBuffer::new();
    let (glyphs, events, total_bytes, _) = measure(|| shape(instance, &scale, &plan, empty_buf));
    assert!(glyphs.is_empty());
    assert_eq!(glyphs.direction(), Direction::Rtl);
    assert_eq!((events, total_bytes), (0, 0), "empty fresh shape allocated");

    // 2. Warmup a buffer to 64 glyphs so capacity is established.
    let mut buf = glyphs.into_unicode();
    buf.push_utf8(&b"a".repeat(64), 0, None);
    let (warm_long, _, _, long_max_alloc) = measure(|| shape(instance, &scale, &plan, buf));
    assert_eq!(warm_long.len(), 64);
    assert!(
        long_max_alloc >= core::mem::size_of::<AdvanceCache<'_, '_, '_, '_>>(),
        "expected long line to allocate AdvanceCache"
    );
    for (info, pos) in warm_long
        .glyph_infos()
        .iter()
        .zip(warm_long.glyph_positions())
    {
        assert_eq!(
            pos.x_advance,
            instance.advance(GlyphId(info.glyph)).cast_signed()
        );
    }
    buf = warm_long.into_unicode();

    // 3. Reused empty line preserves capacity and performs 0 allocations.
    let (empty_reused, events, total_bytes, _) = measure(|| shape(instance, &scale, &plan, buf));
    assert!(empty_reused.is_empty());
    assert_eq!(empty_reused.direction(), Direction::Rtl);
    assert_eq!(
        (events, total_bytes),
        (0, 0),
        "reused empty shape allocated"
    );
    buf = empty_reused.into_unicode();

    // 4. Short variable-font lines (< 16 glyphs) repeatedly skip AdvanceCache (0 allocs, exact advances).
    let short_lines = ["a", "fi", "abia", "ababab", "aaaaaaaaaaaaaaa"];
    for _ in 0..20 {
        for line in short_lines {
            let (g, events, total_bytes, max_single) = measure(|| {
                buf.push_utf8(line.as_bytes(), 0, None);
                shape(instance, &scale, &plan, buf)
            });
            assert_eq!(
                (events, total_bytes, max_single),
                (0, 0, 0),
                "short variable line {line:?} allocated"
            );
            for (info, pos) in g.glyph_infos().iter().zip(g.glyph_positions()) {
                assert_eq!(
                    pos.x_advance,
                    instance.advance(GlyphId(info.glyph)).cast_signed(),
                    "line {line:?}"
                );
                assert_eq!(
                    (pos.y_advance, pos.x_offset, pos.y_offset),
                    (0, 0, 0),
                    "line {line:?}"
                );
            }
            buf = g.into_unicode();
        }
    }

    // 5. SubFont and fallback shaping also handle empty lines with 0 allocations and preserve short/long advances.
    let subfont = SubFont::new(scale);
    let (sub_empty, events, total_bytes, _) =
        measure(|| shape_with_subfont(instance, &subfont, &plan, buf));
    assert!(sub_empty.is_empty());
    assert_eq!(
        (events, total_bytes),
        (0, 0),
        "empty subfont shape allocated"
    );
    buf = sub_empty.into_unicode();

    let (fb_empty, events, total_bytes, _) =
        measure(|| shape_fallback(instance, &scale, &props, buf));
    assert!(fb_empty.is_empty());
    assert_eq!(
        (events, total_bytes),
        (0, 0),
        "empty fallback shape allocated"
    );
    buf = fb_empty.into_unicode();

    // 6. Reused buffer already retains RecycledAdvanceCache (0 allocs), while
    //    a fresh buffer on a long line allocates it once cleanly.
    let long_text = "afib".repeat(8); // 32 chars
    let cache_size = core::mem::size_of::<AdvanceCache<'_, '_, '_, '_>>();
    buf.push_utf8(long_text.as_bytes(), 0, None);
    let (long_glyphs, events, total_bytes, _) = measure(|| shape(instance, &scale, &plan, buf));
    assert_eq!(
        (events, total_bytes),
        (0, 0),
        "expected reused buffer to keep RecycledAdvanceCache across shapes"
    );
    for (info, pos) in long_glyphs
        .glyph_infos()
        .iter()
        .zip(long_glyphs.glyph_positions())
    {
        assert_eq!(
            pos.x_advance,
            instance.advance(GlyphId(info.glyph)).cast_signed()
        );
    }
    let mut buf = long_glyphs.into_unicode();

    // 7. Once HVAR is prepared on Location (ADR 0248), reusing `buf` still allocates 0 times,
    //    and a fresh UnicodeBuffer allocates RecycledAdvanceCache once.
    loc.prepare_store(&font, StoreKind::Hvar);
    let prepared_instance = font.instance(&loc);
    let prepared_plan = ShapePlan::new(prepared_instance, props, &[]);
    buf.push_utf8(long_text.as_bytes(), 0, None);
    let (prep_glyphs, events, total_bytes, _) =
        measure(|| shape(prepared_instance, &scale, &prepared_plan, buf));
    assert_eq!(
        (events, total_bytes),
        (0, 0),
        "expected reused buffer 0 allocs"
    );
    for (info, pos) in prep_glyphs
        .glyph_infos()
        .iter()
        .zip(prep_glyphs.glyph_positions())
    {
        assert_eq!(
            pos.x_advance,
            prepared_instance.advance(GlyphId(info.glyph)).cast_signed()
        );
    }

    let mut fresh_buf = UnicodeBuffer::new();
    fresh_buf.push_utf8(long_text.as_bytes(), 0, None);
    let (fresh_glyphs, _, total_bytes, max_single) =
        measure(|| shape(prepared_instance, &scale, &prepared_plan, fresh_buf));
    assert!(total_bytes >= cache_size);
    assert!(max_single >= cache_size);
    assert_eq!(
        fresh_glyphs.glyph_positions(),
        prep_glyphs.glyph_positions()
    );
}
