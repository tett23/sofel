//! Integration tests for root ADR 0486 (I3):
//! Complete coverage of `ADR 0485 M1a3` 1-subtable `lookup_bytes` fast-path types:
//! - non-extension `GSUB 4/6` and `GPOS 1/2/4/8`
//! - extension `GSUB 4` and `GPOS 2/4/8`
//! - null offset, outer OOB, inner OOB, valid subtable, and true budget exhaustion.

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
    Buf, coverage1, extension, feature_list, gsubgpos, lookup, lookup_list, script_list,
    simple_layout,
};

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

fn gsub4_ligature_valid() -> Vec<u8> {
    // format=1, covOff=8, ligSetCount=1, ligSetOff=14, cov=[5], set=[1, 4], lig=[9, 2, 6]
    let cov = coverage1(&[5]); // 6 bytes
    Buf::new()
        .u16(1)
        .u16(8)
        .u16(1)
        .u16(14)
        .bytes(&cov) // offset 8..14
        .u16(1) // offset 14: ligCount=1
        .u16(4) // offset 16: ligOff=4 (at 18)
        .u16(9) // ligGlyph=9
        .u16(2) // compCount=2
        .u16(6) // comp[1]=6
        .done()
}

fn gsub4_ligature_inner_oob() -> Vec<u8> {
    let cov = coverage1(&[5]);
    Buf::new()
        .u16(1)
        .u16(8)
        .u16(1)
        .u16(0x7FFF) // OOB ligatureSet offset
        .bytes(&cov)
        .done()
}

fn chain_fmt3_valid(cov_glyphs: &[u16], input_repeats: usize) -> Vec<u8> {
    let cov = coverage1(cov_glyphs);
    let header_len = 10u16 + (input_repeats as u16) * 2;
    let mut b = Buf::new().u16(3).u16(0).u16(input_repeats as u16);
    for _ in 0..input_repeats {
        b = b.u16(header_len);
    }
    b.u16(0).u16(0).bytes(&cov).done()
}

fn chain_fmt3_inner_oob() -> Vec<u8> {
    // format=3, btCount=0, inputCount=1, inputCovOff=0x7FFF (OOB), laCount=0, lookupCount=0
    Buf::new()
        .u16(3)
        .u16(0)
        .u16(1)
        .u16(0x7FFF)
        .u16(0)
        .u16(0)
        .done()
}

fn gpos1_single_valid() -> Vec<u8> {
    let cov = coverage1(&[5, 6]);
    Buf::new().u16(1).u16(6).u16(0).bytes(&cov).done()
}

fn gpos1_single_inner_oob() -> Vec<u8> {
    // format=1, covOff=0x7FFF (OOB), valueFormat=0
    Buf::new().u16(1).u16(0x7FFF).u16(0).done()
}

fn gpos2_pair_valid() -> Vec<u8> {
    // format=1, covOff=12, vf1=0, vf2=0, pairSetCount=1, pairSetOff=18
    // cov at 12 (6 bytes), pairSet at 18: pairValueCount=1, secondGlyph=6
    let cov = coverage1(&[5]);
    Buf::new()
        .u16(1)
        .u16(12)
        .u16(0)
        .u16(0)
        .u16(1)
        .u16(18)
        .bytes(&cov)
        .u16(1) // pairValueCount=1
        .u16(6) // secondGlyph=6
        .done()
}

fn gpos2_pair_inner_oob() -> Vec<u8> {
    let cov = coverage1(&[5]);
    Buf::new()
        .u16(1)
        .u16(12)
        .u16(0)
        .u16(0)
        .u16(1)
        .u16(0x7FFF) // OOB pairSet
        .bytes(&cov)
        .done()
}

fn gpos4_mark_base_valid() -> Vec<u8> {
    // format=1, markCovOff=12, baseCovOff=18, markClassCount=1, markArrayOff=24, baseArrayOff=34
    // markCov=[5] (6B @12), baseCov=[6] (6B @18)
    // markArray @24 (10B): count=1, class=0, anchorOff=6 -> anchor @30 (fmt1, x=0, y=0 -> 6B)
    // Actually markArray size = 2 + 4 = 6, plus anchor(6B) = 12B -> baseArray @36
    let mark_cov = coverage1(&[5]);
    let base_cov = coverage1(&[6]);
    Buf::new()
        .u16(1)
        .u16(12)
        .u16(18)
        .u16(1)
        .u16(24)
        .u16(36)
        .bytes(&mark_cov) // 12..18
        .bytes(&base_cov) // 18..24
        .u16(1) // 24..26: markCount=1
        .u16(0) // 26..28: class=0
        .u16(6) // 28..30: anchorOff=6 -> 30
        .u16(1) // 30..32: anchor fmt=1
        .i16(0) // 32..34: x=0
        .i16(0) // 34..36: y=0
        .u16(1) // 36..38: baseCount=1
        .u16(4) // 38..40: anchorOff=4 -> 40
        .u16(1) // 40..42: anchor fmt=1
        .i16(100) // 42..44: x=100
        .i16(200) // 44..46: y=200
        .done()
}

fn gpos4_mark_base_inner_oob() -> Vec<u8> {
    let mark_cov = coverage1(&[5]);
    let base_cov = coverage1(&[6]);
    Buf::new()
        .u16(1)
        .u16(12)
        .u16(18)
        .u16(1)
        .u16(0x7FFF) // OOB markArray
        .u16(24)
        .bytes(&mark_cov)
        .bytes(&base_cov)
        .done()
}

#[test]
fn adr0486_i3_remaining_one_subtable_types_and_true_budget_exhaustion() {
    // 1. Non-extension 1-subtable: GSUB 4/6 and GPOS 1/2/4/8 (null, outer OOB, inner OOB, valid).
    for (tag, ty, valid_sub, inner_oob_sub) in [
        (
            gsub::TAG,
            gsub::LIGATURE,
            gsub4_ligature_valid(),
            Some(gsub4_ligature_inner_oob()),
        ),
        (
            gsub::TAG,
            gsub::CHAIN_CONTEXT,
            chain_fmt3_valid(&[5], 1),
            Some(chain_fmt3_inner_oob()),
        ),
        (
            gpos::TAG,
            gpos::SINGLE,
            gpos1_single_valid(),
            Some(gpos1_single_inner_oob()),
        ),
        (
            gpos::TAG,
            gpos::PAIR,
            gpos2_pair_valid(),
            Some(gpos2_pair_inner_oob()),
        ),
        (
            gpos::TAG,
            gpos::MARK_BASE,
            gpos4_mark_base_valid(),
            Some(gpos4_mark_base_inner_oob()),
        ),
        (
            gpos::TAG,
            gpos::CHAIN_CONTEXT,
            chain_fmt3_valid(&[5], 1),
            Some(chain_fmt3_inner_oob()),
        ),
    ] {
        let null_tbl = raw_single_lookup_table(ty, 0, 0, &[]);
        assert_eq!(
            assess(tag, Some(&null_tbl)),
            Admission::Accepted,
            "{tag:?} ty={ty} null"
        );

        let oob_tbl = raw_single_lookup_table(ty, 0, 0x7FFF, &[]);
        assert_eq!(
            assess(tag, Some(&oob_tbl)),
            Admission::Discarded,
            "{tag:?} ty={ty} oob"
        );

        let valid_tbl = simple_layout(vec![lookup(ty, 0, vec![valid_sub], None)]);
        assert_eq!(
            assess(tag, Some(&valid_tbl)),
            Admission::Accepted,
            "{tag:?} ty={ty} valid"
        );

        if let Some(bad_sub) = inner_oob_sub {
            let bad_tbl = simple_layout(vec![lookup(ty, 0, vec![bad_sub], None)]);
            assert_eq!(
                assess(tag, Some(&bad_tbl)),
                Admission::Discarded,
                "{tag:?} ty={ty} inner_oob"
            );
        }
    }

    // 2. Extension 1-subtable (`tail.is_empty()`): GSUB 4 and GPOS 2/4/8
    //    (null ext, inner OOB subtable, valid).
    for (tag, ext_ty, inner_ty, valid_sub, inner_oob_sub) in [
        (
            gsub::TAG,
            gsub::EXTENSION,
            gsub::LIGATURE,
            gsub4_ligature_valid(),
            Some(gsub4_ligature_inner_oob()),
        ),
        (
            gpos::TAG,
            gpos::EXTENSION,
            gpos::PAIR,
            gpos2_pair_valid(),
            Some(gpos2_pair_inner_oob()),
        ),
        (
            gpos::TAG,
            gpos::EXTENSION,
            gpos::MARK_BASE,
            gpos4_mark_base_valid(),
            Some(gpos4_mark_base_inner_oob()),
        ),
        (
            gpos::TAG,
            gpos::EXTENSION,
            gpos::CHAIN_CONTEXT,
            chain_fmt3_valid(&[5], 1),
            Some(chain_fmt3_inner_oob()),
        ),
    ] {
        let ext_null = raw_single_lookup_table(ext_ty, 0, 0, &[]);
        assert_eq!(assess(tag, Some(&ext_null)), Admission::Accepted);

        let ext_outer_oob = raw_single_lookup_table(ext_ty, 0, 0x7FFF, &[]);
        assert_eq!(assess(tag, Some(&ext_outer_oob)), Admission::Discarded);

        let ext_valid = simple_layout(vec![lookup(
            ext_ty,
            0,
            vec![extension(inner_ty, valid_sub)],
            None,
        )]);
        assert_eq!(assess(tag, Some(&ext_valid)), Admission::Accepted);

        let ext_inner_oob_hdr = raw_single_lookup_table(
            ext_ty,
            0,
            8,
            &Buf::new().u16(1).u16(inner_ty).u32(0x1000_0000).done(),
        );
        assert_eq!(assess(tag, Some(&ext_inner_oob_hdr)), Admission::Discarded);

        if let Some(bad_sub) = inner_oob_sub {
            let ext_bad = simple_layout(vec![lookup(
                ext_ty,
                0,
                vec![extension(inner_ty, bad_sub)],
                None,
            )]);
            assert_eq!(assess(tag, Some(&ext_bad)), Admission::Discarded);
        }
    }

    // 3. True budget-exhaustion assertion on 1-subtable GSUB 6, GPOS 8, Extension GSUB 6, and Extension GPOS 8:
    //    All offsets are valid; only repeating the same 256-glyph coverage (`512` bytes/repeat)
    //    pushes total cost past `budget = clamp(len * 64, 16384, 0x3fffffff)`.
    let cov_256: Vec<u16> = (1..=256).collect();
    let under_budget_sub = chain_fmt3_valid(&cov_256, 30);
    let over_budget_sub = chain_fmt3_valid(&cov_256, 150);
    assert!(over_budget_sub.len() < 1000);

    for &(tag, ty, ext_ty) in &[
        (gsub::TAG, gsub::CHAIN_CONTEXT, gsub::EXTENSION),
        (gpos::TAG, gpos::CHAIN_CONTEXT, gpos::EXTENSION),
    ] {
        let non_ext_under =
            simple_layout(vec![lookup(ty, 0, vec![under_budget_sub.clone()], None)]);
        assert_eq!(assess(tag, Some(&non_ext_under)), Admission::Accepted);

        let non_ext_over = simple_layout(vec![lookup(ty, 0, vec![over_budget_sub.clone()], None)]);
        assert_eq!(assess(tag, Some(&non_ext_over)), Admission::Discarded);

        let ext_under = simple_layout(vec![lookup(
            ext_ty,
            0,
            vec![extension(ty, under_budget_sub.clone())],
            None,
        )]);
        assert_eq!(assess(tag, Some(&ext_under)), Admission::Accepted);

        let ext_over = simple_layout(vec![lookup(
            ext_ty,
            0,
            vec![extension(ty, over_budget_sub.clone())],
            None,
        )]);
        assert_eq!(assess(tag, Some(&ext_over)), Admission::Discarded);
    }

    // Also test non-ext GSUB 4 repeated ligature set offsets crossing budget:
    // Each ligature set has 128 rule offsets (256B), repeated 200 times (~51KB > 64 * ~1KB).
    let lig_set = {
        let mut s = Buf::new().u16(128);
        let lig_off: u16 = 2 + 128 * 2;
        for _ in 0..128 {
            s = s.u16(lig_off);
        }
        s.u16(9).u16(2).u16(6).done()
    };
    let cov1 = coverage1(&[5]);
    let build_gsub4_repeat = |sets: usize, as_ext: bool| {
        let cov_off = 6 + sets * 2;
        let set_off = cov_off + cov1.len();
        let mut sub = Buf::new().u16(1).u16(cov_off as u16).u16(sets as u16);
        for _ in 0..sets {
            sub = sub.u16(set_off as u16);
        }
        sub = sub.bytes(&cov1).bytes(&lig_set);
        let lkp = if as_ext {
            lookup(
                gsub::EXTENSION,
                0,
                vec![extension(gsub::LIGATURE, sub.done())],
                None,
            )
        } else {
            lookup(gsub::LIGATURE, 0, vec![sub.done()], None)
        };
        simple_layout(vec![lkp])
    };
    for as_ext in [false, true] {
        assert_eq!(
            assess(gsub::TAG, Some(&build_gsub4_repeat(10, as_ext))),
            Admission::Accepted
        );
        assert_eq!(
            assess(gsub::TAG, Some(&build_gsub4_repeat(220, as_ext))),
            Admission::Discarded
        );
    }
}
