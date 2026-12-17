//! Allocation bounds for contextual layout closure, `TableArena`
//! serialization, and `Plan::with_prepared` (ADR 0257 A2, I3), measured by
//! a counting global allocator (ADR 0185). This file holds one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::*;
use sofel_font::Font;
use sofel_subset::{Flags, Input, Plan, Prepared, SetKind};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static REALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method passes its arguments unchanged to `System`, which
// upholds the `GlobalAlloc` contract; the counters only observe call counts
// with atomic saturating/checked updates.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` passes on to `System`.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc_zeroed` passes on to `System`.
        let p = unsafe { std::alloc::System.alloc_zeroed(layout) };
        if !p.is_null() {
            ALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract passes on to `System`.
        let p = unsafe { std::alloc::System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            REALLOC_CALLS.fetch_add(1, Ordering::SeqCst);
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[derive(Clone, Copy, Debug)]
struct Counts {
    allocs: usize,
    reallocs: usize,
}

impl Counts {
    fn total(self) -> usize {
        self.allocs.saturating_add(self.reallocs)
    }
}

fn measure<T>(f: impl FnOnce() -> T) -> (T, Counts) {
    let a0 = ALLOC_CALLS.load(Ordering::SeqCst);
    let r0 = REALLOC_CALLS.load(Ordering::SeqCst);
    let res = f();
    let counts = Counts {
        allocs: ALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(a0),
        reallocs: REALLOC_CALLS.load(Ordering::SeqCst).saturating_sub(r0),
    };
    (res, counts)
}

fn layout_table(features: &[(&[u8; 4], &[u16])], lookups: &[(u16, Vec<u8>)]) -> Vec<u8> {
    let mut langsys = Buf::new().u16(0).u16(0xFFFF).u16(features.len() as u16);
    for i in 0..features.len() {
        langsys = langsys.u16(i as u16);
    }
    let script = link(
        Buf::new().u16(0).u16(0).done(),
        vec![(0, 2, langsys.done())],
    );
    let script_list = link(
        Buf::new().u16(1).tag(b"DFLT").u16(0).done(),
        vec![(6, 2, script)],
    );
    let mut fl = Buf::new().u16(features.len() as u16);
    for (tag, _) in features {
        fl = fl.tag(tag).u16(0);
    }
    let feature_list = link(
        fl.done(),
        features
            .iter()
            .enumerate()
            .map(|(i, (_, ls))| {
                let mut f = Buf::new().u16(0).u16(ls.len() as u16);
                for &l in *ls {
                    f = f.u16(l);
                }
                (2 + i * 6 + 4, 2, f.done())
            })
            .collect(),
    );
    let mut ll = Buf::new().u16(lookups.len() as u16);
    for _ in lookups {
        ll = ll.u16(0);
    }
    let lookup_list = link(
        ll.done(),
        lookups
            .iter()
            .enumerate()
            .map(|(i, (kind, st))| {
                let l = link(
                    Buf::new().u16(*kind).u16(0).u16(1).u16(0).done(),
                    vec![(6, 2, st.clone())],
                );
                (2 + i * 2, 2, l)
            })
            .collect(),
    );
    link(
        Buf::new().u32(0x10000).u16(0).u16(0).u16(0).done(),
        vec![
            (4, 2, script_list),
            (6, 2, feature_list),
            (8, 2, lookup_list),
        ],
    )
}

fn synthetic_chain_context_font(rule_count: usize) -> Vec<u8> {
    // Lookup 1: SingleSubst glyph 1 -> glyph 2
    let single = link(
        Buf::new().u16(2).u16(0).u16(1).u16(2).done(),
        vec![(2, 2, coverage1(&[1]))],
    );
    // Lookup 0: ChainContextFormat1 with `rule_count` ChainRules under glyph 1.
    // All rules mismatch on lookahead glyph 3 (not retained), testing O(1) allocs
    // regardless of `rule_count`.
    let mut set_hdr = Buf::new().u16(rule_count as u16);
    for _ in 0..rule_count {
        set_hdr = set_hdr.u16(0);
    }
    let rule = Buf::new()
        .u16(1) // backtrackCount
        .u16(1) // backtrack[0]
        .u16(1) // inputCount
        .u16(1) // lookaheadCount
        .u16(3) // lookahead[0] (unretained)
        .u16(1) // substCount
        .u16(0) // seqIndex
        .u16(1) // lookupListIndex
        .done();
    let rule_links: Vec<(usize, usize, Vec<u8>)> = (0..rule_count)
        .map(|i| (2 + i * 2, 2, rule.clone()))
        .collect();
    let rule_set = link(set_hdr.done(), rule_links);
    let chain = link(
        Buf::new().u16(1).u16(0).u16(1).u16(0).done(),
        vec![(2, 2, coverage1(&[1])), (6, 2, rule_set)],
    );
    let gsub = layout_table(&[(b"liga", &[0])], &[(6, chain), (1, single)]);
    let mut tables = sample_tables();
    tables.push((b"GSUB", gsub));
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

#[test]
fn adr0257_a2_i3_dedicated_counting_allocator_bounds() {
    // 1. 1,000 ChainRules in a synthetic GSUB font: Plan::new closure must not
    //    allocate per rule (`<= 64` total allocations, independent of R=1000).
    let gsub_bytes = synthetic_chain_context_font(1000);
    let gsub_font = Font::new(&gsub_bytes, 0).unwrap();
    let input_a = Input::new().map_set(SetKind::Unicodes, |s| s.add(0x41));
    let (plan_res, plan_counts) = measure(|| Plan::new(&gsub_font, &input_a));
    let plan = plan_res.unwrap();
    assert_eq!(plan.new_to_old_glyphs(), &[(0, 0), (1, 1)]);
    assert!(
        plan_counts.total() <= 64,
        "Plan::new with 1000 contextual rules exceeded O(1) alloc bound: {plan_counts:?}"
    );

    // 2. Plan::execute with `TableArena` + reused `Serializer` across tables:
    //    constant buffer allocations (`<= 16` allocs+reallocs) independent of table count.
    let a_glyph = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(100, 0), Pt::On(100, 100)]],
        false,
        &[1, 2],
    );
    let b_glyph = composite_glyph(&[comp(1, Args::Xy(10, 10))], [10, 10, 110, 110], false);
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in 0..28 {
        loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());
        let bytes = match g {
            0 | 1 => a_glyph.as_slice(),
            2 => b_glyph.as_slice(),
            _ => &[],
        };
        glyf.extend_from_slice(bytes);
        if glyf.len() % 2 == 1 {
            glyf.push(0);
        }
    }
    loca.extend_from_slice(&((glyf.len() / 2) as u16).to_be_bytes());
    let mut glyf_tables = sample_tables();
    glyf_tables.push((b"glyf", glyf));
    glyf_tables.push((b"loca", loca));
    glyf_tables.push((b"VDMX", vec![0, 0, 0, 0, 0, 0]));
    glyf_tables.push((b"PCLT", vec![0; 54]));
    glyf_tables.push((b"LTSH", vec![0; 32]));
    glyf_tables.push((b"prep", vec![0; 16]));
    glyf_tables.push((b"fpgm", vec![0; 16]));
    glyf_tables.sort_by_key(|(t, _)| **t);
    let multi_bytes = sfnt(&glyf_tables);
    let multi_font = Font::new(&multi_bytes, 0).unwrap();
    let multi_input = Input::new()
        .map_set(SetKind::Unicodes, |s| {
            s.add(0x41);
            s.add(0x42);
        })
        .with_flags(Flags::DEFAULT | Flags::PASSTHROUGH_UNRECOGNIZED);
    let multi_plan = Plan::new(&multi_font, &multi_input).unwrap();
    let (exec_res, exec_counts) = measure(|| multi_plan.execute(&multi_font));
    assert!(!exec_res.unwrap().is_empty());
    assert!(
        exec_counts.total() <= 16,
        "Plan::execute exceeded TableArena constant alloc bound: {exec_counts:?}"
    );

    // 3. Consecutive `Plan::with_prepared` calls must stay within `<= 8` allocations.
    let prepared = Prepared::new(&multi_font);
    let warmup = Plan::with_prepared(&multi_font, &prepared, &multi_input).unwrap();
    drop(warmup);
    let (prep_res, prep_counts) =
        measure(|| Plan::with_prepared(&multi_font, &prepared, &multi_input));
    assert!(prep_res.is_ok());
    assert!(
        prep_counts.total() <= 8,
        "Plan::with_prepared exceeded <= 8 alloc bound: {prep_counts:?}"
    );
}
