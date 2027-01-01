//! Zero-allocation test on reused buffers covering ADR 0474 paths.
//!
//! `GlobalAlloc` requires `unsafe` implementations even when auditing
//! allocation-free paths; the `#![forbid(unsafe_code)]` guarantee stays on the
//! `sofel-shape` crate itself.

#![allow(
    unsafe_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod support;

#[path = "support/chain.rs"]
mod chain;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use sofel_font::{Font, HbScale};
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::build::{HeadSpec, cmap, cmap12_13, head, hhea, hmtx, maxp05, sfnt};
use support::{gdef, ligature_subst, lookup, mark_base, simple_layout, single_subst};

struct CountingAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: CountingAlloc = CountingAlloc;

// SAFETY: Forwards all allocations unchanged to `std::alloc::System`.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Same invariants as `GlobalAlloc::alloc`, forwarded to `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Same invariants as `GlobalAlloc::alloc_zeroed`, forwarded to `System`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from `System` via `CountingAlloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: `ptr` and `layout` come from `System` via `CountingAlloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn count_allocs(f: impl FnOnce()) -> usize {
    let before = ALLOC_COUNT.load(Ordering::Relaxed);
    f();
    ALLOC_COUNT.load(Ordering::Relaxed).saturating_sub(before)
}

#[test]
fn adr0474_i4_warm_reused_buffer_zero_alloc() {
    let map: [(u32, u16); 4] = [(0x61, 10), (0x62, 11), (0x63, 12), (0x6D, 13)];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 1), (13, 3)]);
    let lkp_sub = lookup(1, 0, vec![single_subst(&[(11, 21)])]);
    let lkp_ctx = lookup(
        6,
        0,
        vec![chain::chain_glyphs(
            &[11],
            &[chain::rule_set(&[Some(chain::chain_rule(
                &[10],
                &[],
                &[12],
                &[(0, 0)],
            ))])],
            &[Some(0)],
        )],
    );
    let lkp_lig = lookup(4, 0, vec![ligature_subst(10, &[(&[21], 22)])]);
    let gsub = simple_layout(&[b"calt", b"liga"], vec![lkp_sub, lkp_ctx, lkp_lig]);
    let gpos = simple_layout(
        &[b"mark"],
        vec![lookup(
            4,
            0,
            vec![mark_base(&[(13, 40, -20)], &[(22, 200, 300)])],
        )],
    );

    let groups: Vec<(u32, u32, u32)> = map.iter().map(|&(c, g)| (c, c, u32::from(g))).collect();
    let long = vec![(500u16, 0i16); 32];
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cmap", cmap(&[(3, 10, cmap12_13(12, &groups))])),
        (
            b"head",
            head(HeadSpec {
                units_per_em: 2048,
                ..HeadSpec::default()
            }),
        ),
        (b"hhea", hhea(32)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(32)),
        (b"GSUB", gsub),
        (b"GPOS", gpos),
        (b"GDEF", gdef_t),
    ];
    tables.sort_by_key(|t| *t.0);
    let bytes = sfnt(&tables);

    let f = Font::for_shaping(&bytes, 0).expect("valid font");
    let scale = Scale::new(HbScale::new(1000, 1200, f.hb_units_per_em()), 16, 20);
    let plan = ShapePlan::new(
        f.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let warmup = "abmc".repeat(40);
    let mut buf = UnicodeBuffer::new();
    for _ in 0..8 {
        buf.push_utf8(warmup.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        buf = out.into_unicode();
    }

    let short = "abmc";
    let long_run = "abmcabmcabmcabmc";
    let mut opt_buf = Some(buf);
    let allocs = count_allocs(|| {
        if let Some(mut b) = opt_buf.take() {
            for text in [short, long_run] {
                b.push_utf8(text.as_bytes(), 0, None);
                let out = shape(f.default_instance(), &scale, &plan, b);
                b = out.into_unicode();
            }
            opt_buf = Some(b);
        }
    });
    assert_eq!(allocs, 0, "warm reused buffer must allocate 0 times");
}
