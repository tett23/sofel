//! Allocation check for nested `PreparedChainRules` preparation and shaping
//! (ADR 0242 I3, A3), measured with a counting global allocator (ADR 0185).
//! The allocator serves the whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "support/chain.rs"]
mod chain;
#[path = "support/mod.rs"]
mod support;

use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

use chain::{chain_classes, chain_glyphs, chain_rule, class_def, context_coverages, rule_set};
use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::{lang, layout, lookup, single_pos, single_subst};

static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static MAX_ALLOC: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record_alloc(size: usize) {
    CALLS.fetch_add(1, Ordering::SeqCst);
    BYTES.fetch_add(size, Ordering::SeqCst);
    MAX_ALLOC.fetch_max(size, Ordering::SeqCst);
    let now = CURRENT
        .fetch_add(size, Ordering::SeqCst)
        .saturating_add(size);
    PEAK.fetch_max(now, Ordering::SeqCst);
}

fn record_free(size: usize) {
    CURRENT.fetch_sub(size, Ordering::SeqCst);
}

// SAFETY: every method delegates unchanged to `std::alloc::System`, which upholds
// the `GlobalAlloc` contract; the counters only observe allocation sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            record_alloc(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !p.is_null() {
            record_alloc(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        record_free(layout.size());
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `ptr`, `layout`, and `new_size` passes on to `System`.
        let p = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            CALLS.fetch_add(1, Ordering::SeqCst);
            BYTES.fetch_add(new_size, Ordering::SeqCst);
            MAX_ALLOC.fetch_max(new_size, Ordering::SeqCst);
            let now = CURRENT
                .fetch_add(new_size, Ordering::SeqCst)
                .saturating_add(new_size);
            PEAK.fetch_max(now, Ordering::SeqCst);
            CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize, usize) {
    let base_calls = CALLS.load(Ordering::SeqCst);
    let base_bytes = BYTES.load(Ordering::SeqCst);
    let base_cur = CURRENT.load(Ordering::SeqCst);
    PEAK.store(base_cur, Ordering::SeqCst);
    MAX_ALLOC.store(0, Ordering::SeqCst);
    let out = f();
    let calls = CALLS.load(Ordering::SeqCst).saturating_sub(base_calls);
    let bytes = BYTES.load(Ordering::SeqCst).saturating_sub(base_bytes);
    let peak = PEAK.load(Ordering::SeqCst).saturating_sub(base_cur);
    let max_alloc = MAX_ALLOC.load(Ordering::SeqCst);
    (out, calls, bytes, peak, max_alloc)
}

fn build_nested_font(rules_per_set: usize, extra_sets: usize) -> Vec<u8> {
    let mut main_rules = Vec::with_capacity(rules_per_set);
    for i in 0..rules_per_set.saturating_sub(1) {
        let miss = 20u16.saturating_add((i % 30) as u16);
        main_rules.push(Some(chain_rule(&[], &[miss], &[], &[(0, 2)])));
    }
    main_rules.push(Some(chain_rule(&[], &[2], &[], &[(0, 2)])));
    let main_set = rule_set(&main_rules);

    let mut dummy_rules = Vec::with_capacity(64);
    for i in 0u16..64 {
        dummy_rules.push(Some(chain_rule(
            &[],
            &[40u16.saturating_add(i % 10)],
            &[],
            &[(0, 3)],
        )));
    }
    let dummy_set = rule_set(&dummy_rules);

    let mut glyphs = vec![1u16];
    let mut indices = vec![Some(0usize)];
    for k in 0..extra_sets {
        glyphs.push(10u16.saturating_add(k as u16));
        indices.push(Some(1usize));
    }
    let nested1 = chain_glyphs(&glyphs, &[main_set.clone(), dummy_set.clone()], &indices);

    let classes = class_def(&[(1, 1, 1), (2, 2, 2)]);
    let mut class_rules = Vec::with_capacity(rules_per_set);
    for i in 0..rules_per_set.saturating_sub(1) {
        let miss_cls = 10u16.saturating_add((i % 20) as u16);
        class_rules.push(Some(chain_rule(&[], &[], &[miss_cls], &[(0, 3)])));
    }
    class_rules.push(Some(chain_rule(&[], &[], &[2], &[(0, 3)])));
    let nested2 = chain_classes(&[1], &classes, &[None, Some(rule_set(&class_rules))]);

    let gsub_table = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"calt", vec![0])],
        &[
            lookup(5, 0, vec![context_coverages(&[&[1], &[2]], &[(0, 1)])]),
            lookup(6, 0, vec![nested1]),
            lookup(6, 0, vec![nested2]),
            lookup(1, 0, vec![single_subst(&[(1, 7), (2, 8)])]),
        ],
    );

    let gpos_nested = chain_glyphs(&[7], &[main_set], &[Some(0)]);
    let gpos_table = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[
            lookup(7, 0, vec![context_coverages(&[&[7], &[2]], &[(0, 1)])]),
            lookup(8, 0, vec![gpos_nested]),
            lookup(1, 0, vec![single_pos(&[7], 35, -10)]),
        ],
    );

    let cmap = vec![(u32::from(b'a'), 1), (u32::from(b'b'), 2)];
    support::font(
        80,
        &cmap,
        &[500; 80],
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
fn adr0242_i3_nested_prepared_chain_rules_allocate_zero_during_apply() {
    let small_data = build_nested_font(5, 16);
    let large_data = build_nested_font(300, 16);
    let small_font = Font::new(&small_data, 0).unwrap();
    let large_font = Font::new(&large_data, 0).unwrap();

    let small_plan = ShapePlan::new(small_font.default_instance(), props(), &[]);
    let large_plan = ShapePlan::new(large_font.default_instance(), props(), &[]);

    let small_prepared = small_plan.clone().with_prepared_chain_rules();
    let large_to_prepare = large_plan.clone();
    let (large_prepared, prep_calls, prep_bytes, prep_peak, _) =
        measure(|| large_to_prepare.with_prepared_chain_rules());

    // Stage `with_prepared_chain_rules` must prepare the nested sets without
    // allocating a temporary `Vec<ChainRule>` per set.
    assert!(
        prep_bytes > 4096,
        "expected nested chain rule sets to be prepared, got {prep_bytes} bytes"
    );
    assert!(
        prep_calls <= 8,
        "expected no per-set temporary Vec allocations in preparation, got {prep_calls} calls ({prep_bytes} bytes, peak {prep_peak})"
    );
    assert!(
        prep_bytes <= prep_peak.saturating_mul(2).saturating_add(4096),
        "unexpected transient preparation churn: total={prep_bytes}, peak={prep_peak}"
    );

    // Warm up the buffer capacity outside the measurement window.
    let mut small_buf = UnicodeBuffer::new();
    small_buf.push_utf8(b"ab", 0, None);
    let small_want = shape(
        small_font.default_instance(),
        &Scale::unscaled(&small_font),
        &small_plan,
        small_buf.clone(),
    );
    let small_got = shape(
        small_font.default_instance(),
        &Scale::unscaled(&small_font),
        &small_prepared,
        small_buf,
    );
    assert_eq!(small_got.glyph_infos(), small_want.glyph_infos());
    assert_eq!(small_got.glyph_positions(), small_want.glyph_positions());
    assert_eq!(small_got.glyph_infos()[0].glyph, 7);
    assert_eq!(small_got.glyph_positions()[0].x_offset, 35);
    let mut small_buf = small_got.into_unicode();
    // Second warmup settles lazy buffer cache (ADR 0256 defers cache on 1st short shape).
    small_buf.push_utf8(b"ab", 0, None);
    let mut small_buf = shape(
        small_font.default_instance(),
        &Scale::unscaled(&small_font),
        &small_prepared,
        small_buf,
    )
    .into_unicode();

    let mut large_buf = UnicodeBuffer::new();
    large_buf.push_utf8(b"ab", 0, None);
    let large_want = shape(
        large_font.default_instance(),
        &Scale::unscaled(&large_font),
        &large_plan,
        large_buf.clone(),
    );
    let large_got = shape(
        large_font.default_instance(),
        &Scale::unscaled(&large_font),
        &large_prepared,
        large_buf,
    );
    assert_eq!(large_got.glyph_infos(), large_want.glyph_infos());
    assert_eq!(large_got.glyph_positions(), large_want.glyph_positions());
    let mut large_buf = large_got.into_unicode();
    large_buf.push_utf8(b"ab", 0, None);
    let mut large_buf = shape(
        large_font.default_instance(),
        &Scale::unscaled(&large_font),
        &large_prepared,
        large_buf,
    )
    .into_unicode();

    let (_, small_calls, small_bytes, _, small_max) = measure(|| {
        for _ in 0..4 {
            small_buf.push_utf8(b"ab", 0, None);
            let out = shape(
                small_font.default_instance(),
                &Scale::unscaled(&small_font),
                &small_prepared,
                small_buf,
            );
            small_buf = out.into_unicode();
        }
        small_buf
    });

    let (_, large_calls, large_bytes, _, large_max) = measure(|| {
        for _ in 0..4 {
            large_buf.push_utf8(b"ab", 0, None);
            let out = shape(
                large_font.default_instance(),
                &Scale::unscaled(&large_font),
                &large_prepared,
                large_buf,
            );
            large_buf = out.into_unicode();
        }
        large_buf
    });

    assert_eq!(
        large_calls, small_calls,
        "nested chain rule application should allocate nothing extra regardless of rule count: large={large_calls} vs small={small_calls}"
    );
    assert_eq!(
        large_bytes, small_bytes,
        "nested chain rule application allocated extra bytes: large={large_bytes} vs small={small_bytes}"
    );
    assert!(
        large_max <= 256 && small_max <= 256,
        "unexpected large allocation during prepared shape: large_max={large_max}, small_max={small_max}"
    );
}
