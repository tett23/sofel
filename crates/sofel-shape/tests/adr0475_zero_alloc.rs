//! Zero-allocation test on reused buffers covering ADR 0475 `ChainRulePacked` paths.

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
use support::{gdef, lookup, simple_layout, single_pos, single_subst};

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
fn adr0475_i3_warm_reused_buffer_packed_chain_zero_alloc() {
    let map: [(u32, u16); 6] = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x6D, 15),
    ];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 1), (13, 1), (14, 1), (15, 3)]);
    let cls_def = chain::class_def(&[
        (10, 10, 1),
        (11, 11, 2),
        (12, 12, 3),
        (13, 13, 4),
        (14, 14, 5),
        (15, 15, 6),
    ]);
    let lkp_sub = lookup(1, 0, vec![single_subst(&[(11, 21)])]);
    let mut rules = Vec::new();
    for tail in 1u16..=6 {
        rules.push(Some(chain::chain_rule(
            &[1],
            &[3, 4],
            &[5, tail],
            &[(0, 0)],
        )));
    }
    rules.push(Some(chain::chain_rule(&[1], &[3], &[4], &[(0, 0)])));
    let lkp_chain = lookup(
        6,
        0x0008,
        vec![chain::chain_classes(
            &[11],
            &cls_def,
            &[None, None, Some(chain::rule_set(&rules))],
        )],
    );
    let gsub = simple_layout(&[b"calt"], vec![lkp_sub, lkp_chain]);
    let gpos = simple_layout(
        &[b"kern"],
        vec![
            lookup(1, 0, vec![single_pos(&[21], 20, 0)]),
            lookup(
                8,
                0,
                vec![chain::chain_classes(
                    &[21],
                    &chain::class_def(&[(10, 10, 1), (21, 21, 2), (12, 12, 3)]),
                    &[
                        None,
                        None,
                        Some(chain::rule_set(&[Some(chain::chain_rule(
                            &[1],
                            &[3],
                            &[],
                            &[(0, 0)],
                        ))])),
                    ],
                )],
            ),
        ],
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
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let plan = ShapePlan::new(
        f.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let warmup = "abmcde".repeat(30);
    let mut buf = UnicodeBuffer::new();
    for _ in 0..8 {
        buf.push_utf8(warmup.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        buf = out.into_unicode();
    }

    let short = "abmcd";
    let long_run = "abmcdeabmcdeabmcd";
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
