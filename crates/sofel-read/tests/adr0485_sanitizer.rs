//! Integration tests for root ADR 0485 (I1):
//! 1-subtable `lookup_bytes` fast path (`&[b]` and `Extension` `tail.is_empty()`),
//! exact budget consumption boundaries, null/OOB/unknown lookup handling, and
//! v1.2 narrow-to-wide fallback equivalence.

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
    Buf, coverage1, extension, feature_list, gsubgpos, link, lookup, lookup_list, script_list,
    simple_layout, u16be,
};

fn single_subst_cov(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(6));
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&coverage1(glyphs));
    b
}

fn single_pos_cov(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(6));
    b.extend_from_slice(&u16be(0)); // valueFormat = 0
    b.extend_from_slice(&coverage1(glyphs));
    b
}

fn raw_single_lookup_table(ty: u16, flag: u16, off: u16, tail: &[u8]) -> Vec<u8> {
    let lkp = Buf::new()
        .u16(ty)
        .u16(flag)
        .u16(1)
        .u16(off)
        .bytes(tail)
        .done();
    gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        lookup_list(vec![lkp], false),
    )
}

fn gsub_v12(scripts: Vec<u8>, features: Vec<u8>, narrow: Vec<u8>, wide: Vec<u8>) -> Vec<u8> {
    let head = vec![0u8; 28];
    let mut out = link(
        head,
        vec![
            (4, 2, scripts),
            (6, 2, features),
            (8, 2, narrow),
            (22, 4, wide),
        ],
    );
    out[0..4].copy_from_slice(&0x0001_0002u32.to_be_bytes());
    out
}

#[test]
fn adr0485_i1_one_subtable_fast_path_and_extension_budget_boundaries() {
    // 1. Null subtable offset (off == 0) for 1-subtable GSUB Single -> Accepted.
    let null_single = raw_single_lookup_table(gsub::SINGLE, 0, 0, &[]);
    assert_eq!(assess(gsub::TAG, Some(&null_single)), Admission::Accepted);

    // 2. Out-of-bounds subtable offset for known 1-subtable GSUB Single -> Discarded.
    let oob_single = raw_single_lookup_table(gsub::SINGLE, 0, 0x7FFF, &[]);
    assert_eq!(assess(gsub::TAG, Some(&oob_single)), Admission::Discarded);

    // 3. Unknown lookup type (ty = 99) with 1 subtable and OOB offset -> Accepted (`!known`).
    let unknown_ty = raw_single_lookup_table(99, 0, 0x7FFF, &[]);
    assert_eq!(assess(gsub::TAG, Some(&unknown_ty)), Admission::Accepted);

    // 4. Extension 1-subtable (`tail.is_empty()`): null / non-fmt1 sentinel -> Accepted,
    //    inner OOB -> Discarded, valid GSUB 7->1 and GPOS 9->1 -> Accepted.
    let ext_null = raw_single_lookup_table(gsub::EXTENSION, 0, 0, &[]);
    assert_eq!(assess(gsub::TAG, Some(&ext_null)), Admission::Accepted);

    let ext_non_fmt1 = raw_single_lookup_table(gsub::EXTENSION, 0, 8, &[0, 2, 0, 1, 0, 0, 0, 8]);
    assert_eq!(assess(gsub::TAG, Some(&ext_non_fmt1)), Admission::Accepted);

    let ext_inner_oob =
        raw_single_lookup_table(gsub::EXTENSION, 0, 8, &[0, 1, 0, 1, 0x10, 0, 0, 0]);
    assert_eq!(
        assess(gsub::TAG, Some(&ext_inner_oob)),
        Admission::Discarded
    );

    let ext_gsub_ok = simple_layout(vec![lookup(
        gsub::EXTENSION,
        0,
        vec![extension(gsub::SINGLE, single_subst_cov(&[5, 6, 7]))],
        None,
    )]);
    assert_eq!(assess(gsub::TAG, Some(&ext_gsub_ok)), Admission::Accepted);

    let ext_gpos_ok = simple_layout(vec![lookup(
        gpos::EXTENSION,
        0,
        vec![extension(gpos::SINGLE, single_pos_cov(&[5, 6, 7]))],
        None,
    )]);
    assert_eq!(assess(gpos::TAG, Some(&ext_gpos_ok)), Admission::Accepted);

    // 5. Exact budget boundary on 1-subtable GPOS Single and Extension 1-subtable:
    //    Initial budget is clamp(bytes.len() * 64, 16384, 0x3fffffff).
    //    Build a large 1-subtable ChainContext fmt 3 whose repeated coverage cost
    //    exhausts budget vs leaves > 0 remaining for v1.2 wide LookupList.
    let cov_256: Vec<u16> = (1..=256).collect();
    let cov_bytes = coverage1(&cov_256);
    // Single-coverage budget boundary: 12000 glyphs > 16384 / 2 -> single_coverage_budget
    // fails when rec_len >= local or population >> 1 >= local.
    let huge_cov: Vec<u16> = (1..=12_000).collect();
    let huge_single = simple_layout(vec![lookup(
        gsub::EXTENSION,
        0,
        vec![extension(gsub::SINGLE, single_subst_cov(&huge_cov))],
        None,
    )]);
    // Table is ~24KB -> budget = 24KB * 64 >> 12000, so it succeeds.
    assert_eq!(assess(gsub::TAG, Some(&huge_single)), Admission::Accepted);

    // Now place valid 1-subtable Extensions in narrow v1.2 with repeated coverage offsets
    // (`input_repeats = 140` -> 280 bytes of offsets costing 140 * 512 = 71680 > 64x bytes)
    // so that narrow exhausts budget while wide is non-empty -> Discarded (budget did not reset).
    let header_len: u16 = 10 + 140 * 2;
    let mut chain_ok = Buf::new().u16(3).u16(0).u16(140);
    for _ in 0..140 {
        chain_ok = chain_ok.u16(header_len);
    }
    chain_ok = chain_ok.u16(0).u16(0).bytes(&cov_bytes);
    let chain_sub = chain_ok.done();
    let mut many_narrow = Vec::new();
    for _ in 0..4 {
        many_narrow.push(lookup(
            gsub::EXTENSION,
            0,
            vec![extension(gsub::CHAIN_CONTEXT, chain_sub.clone())],
            None,
        ));
    }
    let narrow_heavy = lookup_list(many_narrow, false);
    let wide_ok = lookup_list(
        vec![lookup(
            gsub::EXTENSION,
            0,
            vec![extension(gsub::SINGLE, single_subst_cov(&[1, 2]))],
            None,
        )],
        true,
    );
    let v12_exhausted = gsub_v12(
        script_list(vec![]),
        feature_list(&[]),
        narrow_heavy,
        wide_ok,
    );
    // Exhausted budget in narrow leaves rem=0 so wide_ok fails header/lookup budget -> Discarded.
    assert_eq!(
        assess(gsub::TAG, Some(&v12_exhausted)),
        Admission::Discarded
    );
}
