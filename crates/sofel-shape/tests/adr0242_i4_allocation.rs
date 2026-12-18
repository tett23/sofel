//! Allocation check for fallback `chain_rule_set_apply` and `SequenceContext`
//! format 1 & 2 `rule_set_apply` (ADR 0242 I4), measured with a counting
//! global allocator (ADR 0185). The allocator serves the whole binary, so
//! this file holds this one test only.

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

use chain::{
    chain_glyphs, chain_rule, class_def, context_classes, context_glyphs, rule_set, simple_rule,
};
use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::{lang, layout, lookup, single_subst};

static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static MAX_ALLOC: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn record(size: usize) {
    CALLS.fetch_add(1, Ordering::SeqCst);
    BYTES.fetch_add(size, Ordering::SeqCst);
    MAX_ALLOC.fetch_max(size, Ordering::SeqCst);
}

// SAFETY: every method delegates unchanged to `std::alloc::System`, which upholds
// the `GlobalAlloc` contract; the counters only observe allocation sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's `layout` contract passes on to `System`.
        let p = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !p.is_null() {
            record(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract for `ptr`, `layout`, and `new_size` passes on to `System`.
        let p = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            record(new_size);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn measure<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    let base_calls = CALLS.load(Ordering::SeqCst);
    let base_bytes = BYTES.load(Ordering::SeqCst);
    MAX_ALLOC.store(0, Ordering::SeqCst);
    let out = f();
    let calls = CALLS.load(Ordering::SeqCst).saturating_sub(base_calls);
    let bytes = BYTES.load(Ordering::SeqCst).saturating_sub(base_bytes);
    let max_alloc = MAX_ALLOC.load(Ordering::SeqCst);
    (out, calls, bytes, max_alloc)
}

/// Builds a font with:
/// - Lookup 0 (selected): `SequenceContextFormat1` with `rules_per_set` rules -> calls lookup 1.
/// - Lookup 1 (nested): `SequenceContextFormat2` with `rules_per_set` rules -> calls lookup 2.
/// - Lookup 2 (nested): `ChainedSequenceContextFormat1` exceeding `65_536` rules
///   (67 sets pointing to a 1,000-rule dummy set = 67,000 rules, plus the target
///   set at coverage index 67 with `rules_per_set` rules -> always falls back).
/// - Lookup 3 (nested): `SingleSubst` `270 -> 280`.
fn build_fallback_and_context_font(rules_per_set: usize) -> Vec<u8> {
    let classes = class_def(&[(270, 270, 1), (271, 271, 2)]);
    let mut ctx2_rules = Vec::with_capacity(rules_per_set);
    for i in 0..rules_per_set.saturating_sub(1) {
        let miss_cls = 10u16.saturating_add((i % 20) as u16);
        ctx2_rules.push(Some(simple_rule(&[miss_cls], &[(0, 2)])));
    }
    ctx2_rules.push(Some(simple_rule(&[2], &[(0, 2)])));

    let mut dummy_chain = Vec::with_capacity(1000);
    for i in 0u16..1000 {
        dummy_chain.push(Some(chain_rule(
            &[],
            &[40u16.saturating_add(i % 10)],
            &[],
            &[(0, 3)],
        )));
    }
    let dummy_set = rule_set(&dummy_chain);

    let mut target_chain = Vec::with_capacity(rules_per_set);
    for i in 0..rules_per_set.saturating_sub(1) {
        let miss = 20u16.saturating_add((i % 30) as u16);
        target_chain.push(Some(chain_rule(&[], &[miss], &[], &[(0, 3)])));
    }
    target_chain.push(Some(chain_rule(&[], &[271], &[], &[(0, 3)])));
    let target_set = rule_set(&target_chain);

    let mut cov_glyphs: Vec<u16> = (10u16..77).collect();
    cov_glyphs.push(270);
    let mut set_indices = vec![Some(0usize); 67];
    set_indices.push(Some(1usize));
    let overflow_chain = chain_glyphs(&cov_glyphs, &[dummy_set, target_set], &set_indices);

    let ctx1_270 = context_glyphs(
        &[270],
        &[rule_set(&ctx1_rules_270(rules_per_set))],
        &[Some(0)],
    );
    let ctx2_270 = context_classes(&[270], &classes, &[None, Some(rule_set(&ctx2_rules))]);

    let gsub_table = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"calt", vec![0])],
        &[
            lookup(5, 0, vec![ctx1_270]),
            lookup(5, 0, vec![ctx2_270]),
            lookup(6, 0, vec![overflow_chain]),
            lookup(1, 0, vec![single_subst(&[(270, 280)])]),
        ],
    );

    let cmap = vec![(u32::from(b'a'), 270), (u32::from(b'b'), 271)];
    support::font(300, &cmap, &[500; 300], vec![(b"GSUB", gsub_table)])
}

fn ctx1_rules_270(rules_per_set: usize) -> Vec<Option<Vec<u8>>> {
    let mut rules = Vec::with_capacity(rules_per_set);
    for i in 0..rules_per_set.saturating_sub(1) {
        let miss = 20u16.saturating_add((i % 30) as u16);
        rules.push(Some(simple_rule(&[miss], &[(0, 1)])));
    }
    rules.push(Some(simple_rule(&[271], &[(0, 1)])));
    rules
}

fn props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

#[test]
fn adr0242_i4_fallback_and_context_ruleset_reuse_scratch() {
    let small_data = build_fallback_and_context_font(5);
    let large_data = build_fallback_and_context_font(300);
    let small_font = Font::new(&small_data, 0).unwrap();
    let large_font = Font::new(&large_data, 0).unwrap();

    let small_unprepared = ShapePlan::new(small_font.default_instance(), props(), &[]);
    let large_unprepared = ShapePlan::new(large_font.default_instance(), props(), &[]);
    let small_prepared = small_unprepared.clone().with_prepared_chain_rules();
    let large_prepared = large_unprepared.clone().with_prepared_chain_rules();

    for (label, font, unprepared, prepared) in [
        ("small", &small_font, &small_unprepared, &small_prepared),
        ("large", &large_font, &large_unprepared, &large_prepared),
    ] {
        // Warm up once before measuring, then measure both unprepared and overflow-fallback prepared.
        for plan in [unprepared, prepared] {
            let mut buf = UnicodeBuffer::new();
            buf.push_utf8(b"ab", 0, None);
            let out = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
            assert_eq!(out.glyph_infos()[0].glyph, 280, "{label}");
        }
        let mut u_buf = UnicodeBuffer::new();
        u_buf.push_utf8(b"ab", 0, None);
        let u_out = shape(
            font.default_instance(),
            &Scale::unscaled(font),
            unprepared,
            u_buf,
        );
        let mut p_buf = UnicodeBuffer::new();
        p_buf.push_utf8(b"ab", 0, None);
        let p_out = shape(
            font.default_instance(),
            &Scale::unscaled(font),
            prepared,
            p_buf,
        );
        assert_eq!(p_out.glyph_infos(), u_out.glyph_infos(), "{label}");
        assert_eq!(p_out.glyph_positions(), u_out.glyph_positions(), "{label}");
    }

    for is_prepared in [false, true] {
        let small_plan = if is_prepared {
            &small_prepared
        } else {
            &small_unprepared
        };
        let large_plan = if is_prepared {
            &large_prepared
        } else {
            &large_unprepared
        };

        let mut s_buf = UnicodeBuffer::new();
        s_buf.push_utf8(b"ab", 0, None);
        let s_warm = shape(
            small_font.default_instance(),
            &Scale::unscaled(&small_font),
            small_plan,
            s_buf,
        );
        let mut s_buf = s_warm.into_unicode();
        // Second warmup settles lazy buffer cache (ADR 0256 defers cache on 1st short shape).
        s_buf.push_utf8(b"ab", 0, None);
        let mut s_buf = shape(
            small_font.default_instance(),
            &Scale::unscaled(&small_font),
            small_plan,
            s_buf,
        )
        .into_unicode();

        let mut l_buf = UnicodeBuffer::new();
        l_buf.push_utf8(b"ab", 0, None);
        let l_warm = shape(
            large_font.default_instance(),
            &Scale::unscaled(&large_font),
            large_plan,
            l_buf,
        );
        let mut l_buf = l_warm.into_unicode();
        l_buf.push_utf8(b"ab", 0, None);
        let mut l_buf = shape(
            large_font.default_instance(),
            &Scale::unscaled(&large_font),
            large_plan,
            l_buf,
        )
        .into_unicode();

        let (_, s_calls, s_bytes, s_max) = measure(|| {
            for _ in 0..4 {
                s_buf.push_utf8(b"ab", 0, None);
                let g = shape(
                    small_font.default_instance(),
                    &Scale::unscaled(&small_font),
                    small_plan,
                    s_buf,
                );
                s_buf = g.into_unicode();
            }
            s_buf
        });

        let (_, l_calls, l_bytes, l_max) = measure(|| {
            for _ in 0..4 {
                l_buf.push_utf8(b"ab", 0, None);
                let g = shape(
                    large_font.default_instance(),
                    &Scale::unscaled(&large_font),
                    large_plan,
                    l_buf,
                );
                l_buf = g.into_unicode();
            }
            l_buf
        });

        assert_eq!(
            l_calls, s_calls,
            "is_prepared={is_prepared}: fallback/context rule evaluation allocated extra times: large={l_calls} vs small={s_calls}"
        );
        assert_eq!(
            l_bytes, s_bytes,
            "is_prepared={is_prepared}: fallback/context rule evaluation allocated extra bytes: large={l_bytes} vs small={s_bytes}"
        );
        assert!(
            l_max <= 256 && s_max <= 256,
            "is_prepared={is_prepared}: unexpected Vec<Rule>/Vec<ChainRule> allocation: large_max={l_max}, small_max={s_max}"
        );
    }
}
