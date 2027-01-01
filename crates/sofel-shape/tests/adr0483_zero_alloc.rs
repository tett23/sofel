//! Zero-allocation test on reused buffers covering ADR 0483 (`try_packed_chain_trie`,
//! `apply_lookup_from_slice` `seq_index > 0` + `try_recurse_gsub_simple`, `lc.present` reuse,
//! `LazyParsedCache` short skip, `h_advances_zeroed_skip_marks`, and `shape_core` boundaries).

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
use support::{
    font, gdef, lang, layout, lookup, mark_base, multiple_subst, pair_pos, single_subst,
};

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
fn adr0483_i4_warm_reused_buffer_k1_k2_k3_k4_zero_alloc() {
    // Font 1 (Latn): K1 (>64 rules, bt==0, in+la>=3) + K2 (seq_index>0 Single/Multiple) + K3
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

    let lkp_single = lookup(1, 0, vec![single_subst(&[(11, 21)])]);
    let lkp_mult = lookup(2, 0, vec![multiple_subst(12, &[22, 23])]);

    let mut rules: Vec<Option<Vec<u8>>> = Vec::new();
    // Rule 0 (word 0): input=[2,3], la=[4], seq_index=2 -> Multiple (12->[22,23])
    rules.push(Some(chain::chain_rule(&[], &[2, 3], &[4], &[(2, 1)])));
    for _ in 1..64 {
        rules.push(Some(chain::chain_rule(&[], &[5], &[5, 5], &[(0, 0)])));
    }
    // Rule 70 (word 1): input=[2], la=[4,5], seq_index=1 -> Single (11->21)
    for k in 64..76 {
        if k == 70 {
            rules.push(Some(chain::chain_rule(&[], &[2], &[4, 5], &[(1, 0)])));
        } else {
            rules.push(Some(chain::chain_rule(&[], &[5], &[5, 5], &[(0, 0)])));
        }
    }
    let lkp_chain = lookup(
        6,
        0,
        vec![chain::chain_classes(
            &[10],
            &cls_def,
            &[None, Some(chain::rule_set(&rules))],
        )],
    );
    let gsub = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"calt", vec![2])],
        &[lkp_single, lkp_mult, lkp_chain],
    );
    let gpos = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![0])],
        &[lookup(2, 0, vec![pair_pos(10, 21, -20)])],
    );
    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef_t)],
    );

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

    let short_a = "abcd";
    let short_b = "abde";
    let long_mix = format!("{}{}", short_a.repeat(8), short_b.repeat(8));

    let mut buf = UnicodeBuffer::new();
    for _ in 0..8 {
        buf.push_utf8(long_mix.as_bytes(), 0, None);
        buf = shape(f.default_instance(), &scale, &plan, buf).into_unicode();
    }
    for text in [short_a, short_b] {
        buf.push_utf8(text.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &plan, buf);
        assert!(
            out.glyph_infos().iter().any(|g| g.glyph >= 21),
            "Latn K1/K2 lookup must fire for {text:?}"
        );
        buf = out.into_unicode();
    }

    let mut opt_buf = Some(buf);
    let allocs = count_allocs(|| {
        if let Some(mut b) = opt_buf.take() {
            for text in [short_a, short_b, long_mix.as_str(), short_a] {
                b.push_utf8(text.as_bytes(), 0, None);
                let out = shape(f.default_instance(), &scale, &plan, b);
                b = out.into_unicode();
            }
            opt_buf = Some(b);
        }
    });
    assert_eq!(allocs, 0, "warm reused Latn buffer must allocate 0 times");

    // Font 2 (Mymr): K4 ByGdefEarly + !adjust mark zeroing with GSUB pres + GPOS mark
    let map_m: [(u32, u16); 2] = [(0x1000, 10), (0x102D, 11)];
    let gdef_m = gdef(&[(10, 1), (11, 3), (12, 3)]);
    let gsub_m = layout(
        &[(b"mym2", vec![lang(None, &[0])])],
        &[(b"pres", vec![0])],
        &[lookup(1, 0, vec![single_subst(&[(11, 12)])])],
    );
    let gpos_m = layout(
        &[(b"mym2", vec![lang(None, &[0])])],
        &[(b"mark", vec![0])],
        &[lookup(
            4,
            0,
            vec![mark_base(&[(12, 0, 80)], &[(10, 120, 240)])],
        )],
    );
    let mut adv_m = vec![500u16; 32];
    adv_m[11] = 777;
    let bytes_m = font(
        32,
        &map_m,
        &adv_m,
        vec![(b"GSUB", gsub_m), (b"GPOS", gpos_m), (b"GDEF", gdef_m)],
    );
    let fm = Font::for_shaping(&bytes_m, 0).expect("valid mymr font");
    let sm = Scale::new(HbScale::new(1000, 1000, fm.hb_units_per_em()), 16, 16);
    let pm = ShapePlan::new(
        fm.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Mymr"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let short_m = "\u{1000}\u{102D}";
    let long_m = short_m.repeat(12);
    let mut mbuf = UnicodeBuffer::new();
    for _ in 0..8 {
        mbuf.push_utf8(long_m.as_bytes(), 0, None);
        mbuf = shape(fm.default_instance(), &sm, &pm, mbuf).into_unicode();
    }
    mbuf.push_utf8(short_m.as_bytes(), 0, None);
    let mout = shape(fm.default_instance(), &sm, &pm, mbuf);
    assert_eq!(mout.glyph_infos()[1].glyph, 12);
    assert_eq!(mout.glyph_positions()[1].x_advance, 0);
    mbuf = mout.into_unicode();

    let mut opt_mbuf = Some(mbuf);
    let allocs_m = count_allocs(|| {
        if let Some(mut b) = opt_mbuf.take() {
            for text in [short_m, long_m.as_str(), short_m] {
                b.push_utf8(text.as_bytes(), 0, None);
                let out = shape(fm.default_instance(), &sm, &pm, b);
                b = out.into_unicode();
            }
            opt_mbuf = Some(b);
        }
    });
    assert_eq!(allocs_m, 0, "warm reused Mymr buffer must allocate 0 times");
}
