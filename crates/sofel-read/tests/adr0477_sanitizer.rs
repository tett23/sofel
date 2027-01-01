//! Integration tests for root ADR 0477:
//! local-register `rem: &mut usize` budget threading across `sofel-read`
//! layout sanitization (`lists`, `children`, `lookups`), preserving exact
//! `Admission`, exhaustion, and `Extension` mismatch restore behavior.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_read::Tag;
use sofel_read::layout::sanitize::{Admission, assess};
use support::build::{
    Buf, coverage1, extension, feature_list, gsubgpos, lookup, lookup_list, script_list,
    simple_layout, u16be,
};

const GSUB: Tag = Tag::new(b"GSUB");
const GPOS: Tag = Tag::new(b"GPOS");

fn single_subst_cov(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(6));
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&coverage1(glyphs));
    b
}

#[test]
fn adr0477_i3_context_chain_and_extension_restore_admission_parity() {
    // 1. GSUB Context fmt=1 valid rule set passes visit_sets + context_body.
    let ctx_cov = coverage1(&[10, 11]);
    let ctx_rule = Buf::new().u16(2).u16(1).u16(12).u16(0).u16(0).done();
    let ctx_set = Buf::new().u16(1).u16(4).bytes(&ctx_rule).done();
    let ctx_cov_off = 8usize;
    let ctx_set_off = ctx_cov_off + ctx_cov.len();
    let ctx_sub = Buf::new()
        .u16(1)
        .u16(ctx_cov_off as u16)
        .u16(1)
        .u16(ctx_set_off as u16)
        .bytes(&ctx_cov)
        .bytes(&ctx_set)
        .done();
    assert_eq!(
        assess(
            GSUB,
            Some(&simple_layout(vec![lookup(
                5,
                0,
                vec![ctx_sub.clone()],
                None
            )]))
        ),
        Admission::Accepted
    );

    // 2. Truncated ChainContext fmt=3 (covers multiple coverage arrays) -> Discarded.
    let chain_fmt3_oob_la = Buf::new()
        .u16(3)
        .u16(1)
        .u16(12) // btCov[0]
        .u16(0) // inputCount=0
        .u16(1) // laCount=1
        .u16(500) // oob laCov[0]
        .u16(0) // substCount=0
        .bytes(&coverage1(&[1]))
        .done();
    assert_eq!(
        assess(
            GSUB,
            Some(&simple_layout(vec![lookup(
                6,
                0,
                vec![chain_fmt3_oob_la],
                None
            )]))
        ),
        Admission::Discarded
    );

    // 3. Version 1.2 GSUB: narrow LookupList fails with a heavy Extension subtable
    // followed by a mismatched Extension inner type, restoring Budget so wide
    // LookupList (itself near the Budget limit) still passes -> Accepted.
    let heavy_cov: Vec<u16> = (1..=300).collect();
    let narrow_lookups = lookup_list(
        vec![lookup(
            7,
            0,
            vec![
                extension(1, single_subst_cov(&heavy_cov)),
                extension(2, vec![0, 1, 0, 4, 0, 0]),
            ],
            None,
        )],
        false,
    );
    let wide_lookups = lookup_list(vec![lookup(7, 0, vec![extension(5, ctx_sub)], None)], true);
    let scripts = script_list(vec![]);
    let features = feature_list(&[]);
    let header_len = 26usize;
    let s_off = header_len;
    let f_off = s_off + scripts.len();
    let nl_off = f_off + features.len();
    let wl_off = nl_off + narrow_lookups.len();
    let v12 = Buf::new()
        .u32(0x0001_0002)
        .u16(s_off as u16)
        .u16(f_off as u16)
        .u16(nl_off as u16)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(wl_off as u32)
        .bytes(&scripts)
        .bytes(&features)
        .bytes(&narrow_lookups)
        .bytes(&wide_lookups)
        .done();
    assert_eq!(assess(GSUB, Some(&v12)), Admission::Accepted);

    // 4. Exhaustion inside GSUB SingleSubst fmt=1 with huge coverage repeat -> Discarded.
    // Repeat the same Coverage offset 200 times across Single fmt=2 subtables where
    // Coverage has 100 glyphs (cost 200 per subtable * 200 subtables = 40_000 + ...),
    // wait: Budget::new = table.len() * 64 -> sharing one huge lookup across 1000 offsets in LookupList!
    let big_sub = single_subst_cov(&(1..=400).collect::<Vec<_>>());
    let shared_lookup = lookup(1, 0, vec![big_sub], None);
    // LookupList with 400 offsets all pointing to the same SingleSubst lookup:
    // table size ~ 1600B => Budget ~ 102_400; 400 * 800 = 320_000 > Budget => Discarded.
    let mut ll = Vec::new();
    ll.extend_from_slice(&u16be(400));
    let l_off = 2usize + 400 * 2;
    for _ in 0..400 {
        ll.extend_from_slice(&u16be(l_off as u16));
    }
    ll.extend_from_slice(&shared_lookup);
    let table = gsubgpos(0x0001_0000, script_list(vec![]), feature_list(&[]), ll);
    assert_eq!(assess(GSUB, Some(&table)), Admission::Discarded);

    // 5. GPOS Single fmt=1 valid and truncated -> Accepted / Discarded.
    let gpos_single_ok = Buf::new()
        .u16(1)
        .u16(6)
        .u16(0)
        .bytes(&coverage1(&[5, 6]))
        .done();
    let gpos_ok = gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        lookup_list(vec![lookup(1, 0, vec![gpos_single_ok], None)], false),
    );
    assert_eq!(assess(GPOS, Some(&gpos_ok)), Admission::Accepted);

    let gpos_single_trunc = Buf::new().u16(1).u16(6).u16(0x000F).done();
    let gpos_bad = gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        lookup_list(vec![lookup(1, 0, vec![gpos_single_trunc], None)], false),
    );
    assert_eq!(assess(GPOS, Some(&gpos_bad)), Admission::Discarded);
}
