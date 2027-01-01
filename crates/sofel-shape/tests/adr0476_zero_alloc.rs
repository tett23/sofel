//! Zero-allocation test on reused buffers covering ADR 0476 handoff and backward paths.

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
use support::build::Buf;
use support::{font, gdef, layout, lookup, multiple_subst, single_pos, single_subst};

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

fn reverse_chain_single(cov: &[u16], bt: &[&[u16]], la: &[&[u16]], subs: &[u16]) -> Vec<u8> {
    let cov_b = support::coverage(cov);
    let bt_c: Vec<Vec<u8>> = bt.iter().map(|c| support::coverage(c)).collect();
    let la_c: Vec<Vec<u8>> = la.iter().map(|c| support::coverage(c)).collect();
    let header = 10 + 2 * bt.len() + 2 * la.len() + 2 * subs.len();
    let mut off = header;
    let mut b = Buf::new().u16(1).u16(off as u16);
    off += cov_b.len();
    b = b.u16(bt.len() as u16);
    for c in &bt_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(la.len() as u16);
    for c in &la_c {
        b = b.u16(off as u16);
        off += c.len();
    }
    b = b.u16(subs.len() as u16);
    for &s in subs {
        b = b.u16(s);
    }
    b = b.bytes(&cov_b);
    for c in bt_c.iter().chain(&la_c) {
        b = b.bytes(c);
    }
    b.done()
}

#[test]
fn adr0476_i4_warm_reused_buffer_zero_alloc() {
    let cmap: [(u32, u16); 5] = [
        (0x0628, 1),
        (0x062A, 2),
        (0x062B, 3),
        (0x064E, 4),
        (0x200C, 5),
    ];
    let advances = [500u16; 30];
    let gsub = layout(
        &[(b"arab", vec![support::lang(None, &[0, 1])])],
        &[(b"ccmp", vec![0]), (b"calt", vec![1])],
        &[
            lookup(2, 0, vec![multiple_subst(1, &[10, 11, 12, 13, 14])]),
            lookup(
                8,
                0x0008,
                vec![
                    reverse_chain_single(&[11], &[&[25]], &[&[12]], &[21]),
                    reverse_chain_single(&[11], &[&[10]], &[&[12]], &[20]),
                ],
            ),
            lookup(1, 0, vec![single_subst(&[(20, 22)])]),
        ],
    );
    let cls_def = chain::class_def(&[(10, 10, 1), (12, 12, 3), (13, 13, 4), (20, 20, 2)]);
    let gpos_rules = vec![
        Some(chain::chain_rule(&[], &[4], &[], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[3, 4], &[], &[(0, 1)])),
        Some(chain::chain_rule(&[1], &[], &[3, 4], &[(0, 1)])),
        Some(chain::chain_rule(&[1], &[], &[3], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[], &[3, 4], &[(0, 1)])),
    ];
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![
            lookup(
                8,
                0x0008,
                vec![chain::chain_classes(
                    &[20],
                    &cls_def,
                    &[None, None, Some(chain::rule_set(&gpos_rules))],
                )],
            ),
            lookup(1, 0, vec![single_pos(&[20], 25, 0)]),
        ],
    );
    let gdef_t = gdef(&[(4, 3), (10, 1), (20, 1), (12, 1), (13, 1)]);
    let bytes = font(
        30,
        &cmap,
        &advances,
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef_t)],
    );
    let f = Font::for_shaping(&bytes, 0).expect("valid font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"arab"),
        language: None,
        direction: Direction::Rtl,
    };
    let plan = ShapePlan::new(f.default_instance(), props, &[]);

    let warm_input = "\u{0628}\u{064E}".repeat(10);
    let mut buf = UnicodeBuffer::new();
    for _ in 0..3 {
        buf.push_utf8(warm_input.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        buf = out.into_unicode();
    }

    let allocs = count_allocs(|| {
        for _ in 0..10 {
            buf.push_utf8(warm_input.as_bytes(), 0, None);
            let out = shape(f.default_instance(), &scale, &plan, buf);
            assert!(out.glyph_infos().iter().any(|g| g.glyph == 20));
            buf = out.into_unicode();
        }
    });
    assert_eq!(allocs, 0, "warm reused buffer must allocate 0 times");
}
