//! Integration tests for root ADR 0481 (I1):
//! `Extension` (GSUB 7 / GPOS 9) static dispatch `check_ext_chunks`,
//! leading null / non-fmt1 sentinel `0`, and `*rem = saved` rollback.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_read::layout::sanitize::{Admission, assess};
use sofel_read::{gpos, gsub};
use support::build::{
    Buf, coverage1, extension, feature_list, lookup, lookup_list, script_list, simple_layout, u16be,
};

fn single_subst_cov(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(6));
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&coverage1(glyphs));
    b
}

#[test]
fn adr0481_i1_extension_sentinel_and_large_budget_rollback() {
    // 1. GSUB 7 Extension valid subtables (Single + ChainContext) -> Accepted.
    let single = single_subst_cov(&[5, 6, 7]);
    let cov = coverage1(&[5]);
    let chain3 = Buf::new()
        .u16(3)
        .u16(0)
        .u16(1)
        .u16(10)
        .u16(0)
        .u16(0)
        .bytes(&cov)
        .done();
    let gsub_ok = simple_layout(vec![
        lookup(
            gsub::EXTENSION,
            0,
            vec![extension(gsub::SINGLE, single.clone())],
            None,
        ),
        lookup(
            gsub::EXTENSION,
            0,
            vec![extension(gsub::CHAIN_CONTEXT, chain3)],
            None,
        ),
    ]);
    assert_eq!(assess(gsub::TAG, Some(&gsub_ok)), Admission::Accepted);

    // 2. Leading non-fmt1 + null offset share sentinel 0 (via raw LookupList + GSUB 1.0):
    // Build Lookup with subCount = 2: off[0] = 0 (null -> sentinel 0), off[1] = non-fmt1 (fmt=2 -> sentinel 0).
    let non_fmt1 = Buf::new().u16(2).u16(0).u32(0).done();
    let lookup_hdr_len = 10usize;
    let sentinel_lookup = Buf::new()
        .u16(gsub::EXTENSION)
        .u16(0)
        .u16(2)
        .u16(0)
        .u16(lookup_hdr_len as u16)
        .bytes(&non_fmt1)
        .done();
    let ll_sentinel = Buf::new().u16(1).u16(4).bytes(&sentinel_lookup).done();
    let scripts = script_list(vec![(
        b"DFLT",
        Buf::new().u16(4).u16(0).u16(0).u16(0xFFFF).u16(0).done(),
    )]);
    let features = feature_list(&[(b"liga", &[0])]);
    let s_off = 10usize;
    let f_off = s_off + scripts.len();
    let l_off = f_off + features.len();
    let gsub_sentinel = Buf::new()
        .u32(0x0001_0000)
        .u16(s_off as u16)
        .u16(f_off as u16)
        .u16(l_off as u16)
        .bytes(&scripts)
        .bytes(&features)
        .bytes(&ll_sentinel)
        .done();
    assert_eq!(assess(gsub::TAG, Some(&gsub_sentinel)), Admission::Accepted);

    // Leading null followed by fmt1(inner=1) mismatches sentinel (0 != 1) -> Discarded.
    let fmt1_ext = extension(gsub::SINGLE, single);
    let mismatch_lookup = Buf::new()
        .u16(gsub::EXTENSION)
        .u16(0)
        .u16(2)
        .u16(0)
        .u16(lookup_hdr_len as u16)
        .bytes(&fmt1_ext)
        .done();
    let ll_mismatch = Buf::new().u16(1).u16(4).bytes(&mismatch_lookup).done();
    let gsub_mismatch = Buf::new()
        .u32(0x0001_0000)
        .u16(s_off as u16)
        .u16(f_off as u16)
        .u16(l_off as u16)
        .bytes(&scripts)
        .bytes(&features)
        .bytes(&ll_mismatch)
        .done();
    assert_eq!(
        assess(gsub::TAG, Some(&gsub_mismatch)),
        Admission::Discarded
    );

    // 3. Large-budget GPOS 1.2 fallback:
    // Narrow LookupList has heavy valid SinglePos subtable followed by mismatched PairPos subtable.
    // `check_ext_chunks::<true, 1>` scans `rest`, detects mismatch, restores `*rem = saved`,
    // leaving full budget for wide LookupList -> Accepted.
    let heavy_cov: Vec<u16> = (1..=300).collect();
    let gpos_single_heavy = Buf::new()
        .u16(1)
        .u16(6)
        .u16(0)
        .bytes(&coverage1(&heavy_cov))
        .done();
    let gpos_single_small = Buf::new()
        .u16(1)
        .u16(6)
        .u16(0)
        .bytes(&coverage1(&[10, 11]))
        .done();
    let narrow_ll = lookup_list(
        vec![lookup(
            gpos::EXTENSION,
            0,
            vec![
                extension(gpos::SINGLE, gpos_single_heavy),
                extension(gpos::PAIR, vec![0, 1, 0, 4, 0, 0]),
            ],
            None,
        )],
        false,
    );
    let wide_ll = lookup_list(
        vec![lookup(
            gpos::EXTENSION,
            0,
            vec![extension(gpos::SINGLE, gpos_single_small)],
            None,
        )],
        true,
    );
    let header_len = 26usize;
    let s2_off = header_len;
    let f2_off = s2_off + scripts.len();
    let nl_off = f2_off + features.len();
    let wl_off = nl_off + narrow_ll.len();
    let gpos_v12 = Buf::new()
        .u32(0x0001_0002)
        .u16(s2_off as u16)
        .u16(f2_off as u16)
        .u16(nl_off as u16)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(wl_off as u32)
        .bytes(&scripts)
        .bytes(&features)
        .bytes(&narrow_ll)
        .bytes(&wide_ll)
        .done();
    assert_eq!(assess(gpos::TAG, Some(&gpos_v12)), Admission::Accepted);
}
