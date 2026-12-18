//! Allocation check for ADR 0256 I6 and A3: reusing `UnicodeBuffer`
//! across `shape` and `GlyphBuffer::into_unicode` with a variable font
//! (`SourceSerifVariable-Roman wght=500`) performs zero heap allocations
//! on round 2 after warmup, and invalidates `RecycledAdvanceCache` and
//! `LazyLayoutCache` cleanly when switching fonts or variation locations.
//! The counting allocator serves the whole binary, so this file holds
//! this one test only (ADR 0185).

#![allow(unsafe_code)]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod support;

use std::alloc::System;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::var::{Location, Variation};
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

fn synthetic_variable_font(base_a: u16, delta_a: i16) -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 400 << 16, 900 << 16] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let mut store = vec![
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, 0, 2, 0, 1, 0, 1,
        0, 0,
    ];
    store.extend_from_slice(&delta_a.to_be_bytes());
    store.extend_from_slice(&(-20i16).to_be_bytes());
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
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -15)])],
    );
    support::font(
        6,
        &[
            (u32::from('a'), 1),
            (u32::from('b'), 2),
            (u32::from('f'), 3),
            (u32::from('i'), 4),
            (u32::from(' '), 1),
        ],
        &[500, base_a, 520, 300, 250, 550],
        vec![
            (b"fvar", fvar),
            (b"HVAR", hvar),
            (b"GSUB", gsub),
            (b"GPOS", gpos),
        ],
    )
}

#[test]
fn adr0256_i6_reused_buffer_lazy_and_advance_cache_zero_alloc() {
    let root = std::env::var_os("SOFEL_TESTDATA").map_or_else(
        || std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
        std::path::PathBuf::from,
    );
    let serif_path = root.join("harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf");
    let primary_bytes = match std::fs::read(&serif_path) {
        Ok(b) => b,
        Err(_) => {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "missing {}; run scripts/fetch-testdata.sh",
                serif_path.display()
            );
            synthetic_variable_font(510, 80)
        }
    };
    let font1 = Font::new(&primary_bytes, 0).unwrap().with_shaping_tables();
    let loc_500 = Location::new(
        &font1,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 500.0,
        }],
    );
    let loc_700 = Location::new(
        &font1,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 700.0,
        }],
    );
    assert!(loc_500.hb_nonzero());
    let inst1 = font1.instance(&loc_500);
    let scale1 = Scale::unscaled(&font1);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let plan1 = ShapePlan::new(inst1, props.clone(), &[]);

    let long_line = "office first value affine To AV ".repeat(12);
    let lines: [&str; 20] = [
        &long_line,
        "a",
        "",
        "fi",
        "office",
        "AV",
        "To",
        "",
        "first",
        "affine",
        "a",
        "b",
        "",
        "office first",
        "value",
        "fi",
        "",
        "To AV",
        "aa",
        "first office",
    ];
    let flags = BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);

    let shape_fresh = |inst,
                       scale: &Scale,
                       plan: &ShapePlan<'_>,
                       line: &str|
     -> (Vec<GlyphInfo>, Vec<GlyphPosition>) {
        let mut b = UnicodeBuffer::new();
        b.set_flags(flags);
        b.push_utf8(line.as_bytes(), 0, None);
        let g = shape(inst, scale, plan, b);
        (g.glyph_infos().to_vec(), g.glyph_positions().to_vec())
    };

    let expected: Vec<_> = lines
        .iter()
        .map(|line| shape_fresh(inst1, &scale1, &plan1, line))
        .collect();

    // Round 1: warmup buffer, LazyLayoutCache, and RecycledAdvanceCache.
    let mut buffer = UnicodeBuffer::new();
    buffer.set_flags(flags);
    for (i, line) in lines.iter().enumerate() {
        buffer.push_utf8(line.as_bytes(), 0, None);
        let glyphs = shape(inst1, &scale1, &plan1, buffer);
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

    // Round 2: steady state must perform 0 heap allocations.
    let mut round2_events = 0usize;
    let mut round2_bytes = 0usize;
    for (i, line) in lines.iter().enumerate() {
        let e0 = ALLOC_EVENTS.load(Ordering::SeqCst);
        let b0 = ALLOC_BYTES.load(Ordering::SeqCst);
        buffer.push_utf8(line.as_bytes(), 0, None);
        let glyphs = shape(inst1, &scale1, &plan1, buffer);
        let e1 = ALLOC_EVENTS.load(Ordering::SeqCst);
        let b1 = ALLOC_BYTES.load(Ordering::SeqCst);
        round2_events = round2_events.saturating_add(e1.saturating_sub(e0));
        round2_bytes = round2_bytes.saturating_add(b1.saturating_sub(b0));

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

        let e2 = ALLOC_EVENTS.load(Ordering::SeqCst);
        let b2 = ALLOC_BYTES.load(Ordering::SeqCst);
        buffer = glyphs.into_unicode();
        let e3 = ALLOC_EVENTS.load(Ordering::SeqCst);
        let b3 = ALLOC_BYTES.load(Ordering::SeqCst);
        round2_events = round2_events.saturating_add(e3.saturating_sub(e2));
        round2_bytes = round2_bytes.saturating_add(b3.saturating_sub(b2));
    }
    assert_eq!(
        (round2_events, round2_bytes),
        (0, 0),
        "expected zero heap allocations in round 2"
    );

    // Location switch (different hb_coords on same font) must invalidate RecycledAdvanceCache.
    let inst1_700 = font1.instance(&loc_700);
    let plan1_700 = ShapePlan::new(inst1_700, props.clone(), &[]);
    let exp_700 = shape_fresh(inst1_700, &scale1, &plan1_700, "office a");
    buffer.push_utf8(b"office a", 0, None);
    let got_700 = shape(inst1_700, &scale1, &plan1_700, buffer);
    assert_eq!(got_700.glyph_infos(), exp_700.0.as_slice());
    assert_eq!(got_700.glyph_positions(), exp_700.1.as_slice());
    buffer = got_700.into_unicode();

    // Font switch (different hmtx/HVAR slice) must invalidate both caches.
    let alt_bytes = synthetic_variable_font(777, 150);
    let font2 = Font::new(&alt_bytes, 0).unwrap().with_shaping_tables();
    let loc2 = Location::new(
        &font2,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 500.0,
        }],
    );
    let inst2 = font2.instance(&loc2);
    let scale2 = Scale::unscaled(&font2);
    let plan2 = ShapePlan::new(inst2, props, &[]);
    let exp_font2 = shape_fresh(inst2, &scale2, &plan2, "afi ab");
    buffer.push_utf8(b"afi ab", 0, None);
    let got_font2 = shape(inst2, &scale2, &plan2, buffer);
    assert_eq!(got_font2.glyph_infos(), exp_font2.0.as_slice());
    assert_eq!(got_font2.glyph_positions(), exp_font2.1.as_slice());
}
