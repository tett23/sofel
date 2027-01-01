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
    coverage1, device, extension, feature_list, gsubgpos, link, lookup, lookup_list, script_list,
    simple_layout, u16be,
};

const GSUB: Tag = Tag::new(b"GSUB");
const GPOS: Tag = Tag::new(b"GPOS");

fn single_subst_fmt1(glyph: u16, delta: i16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(6));
    b.extend_from_slice(&delta.to_be_bytes());
    b.extend_from_slice(&coverage1(&[glyph]));
    b
}

fn chain_fmt3_repeated(cov_glyphs: &[u16], input_repeats: usize) -> Vec<u8> {
    let header_len = 10 + input_repeats * 2;
    let cov_off = header_len as u16;
    let mut b = Vec::new();
    b.extend_from_slice(&u16be(3));
    b.extend_from_slice(&u16be(0));
    b.extend_from_slice(&u16be(input_repeats as u16));
    for _ in 0..input_repeats {
        b.extend_from_slice(&u16be(cov_off));
    }
    b.extend_from_slice(&u16be(0));
    b.extend_from_slice(&u16be(0));
    b.extend_from_slice(&coverage1(cov_glyphs));
    b
}

fn mark_base_fmt1(mark_anchor: Vec<u8>) -> Vec<u8> {
    let cov = coverage1(&[10]);
    let base_cov = coverage1(&[20]);
    let mark_cov_off = 12usize;
    let base_cov_off = mark_cov_off + cov.len();
    let base_arr_off = base_cov_off + base_cov.len();
    // BaseArray: baseCount(2) + [anchorOff(2)] = 4 bytes, anchorOff = 0
    let mark_arr_off = base_arr_off + 4;
    // MarkArray: count(2) + [class(2), anchorOff(2)] = 6 bytes, anchor at very end of table
    let mark_arr_len = 6usize;

    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(mark_cov_off as u16));
    b.extend_from_slice(&u16be(base_cov_off as u16));
    b.extend_from_slice(&u16be(1)); // classCount
    b.extend_from_slice(&u16be(mark_arr_off as u16));
    b.extend_from_slice(&u16be(base_arr_off as u16));
    b.extend_from_slice(&cov);
    b.extend_from_slice(&base_cov);
    // BaseArray
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(0));
    // MarkArray
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(0));
    b.extend_from_slice(&u16be(mark_arr_len as u16));
    b.extend_from_slice(&mark_anchor);
    b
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
fn adr0473_i2_extension_first_chunk_and_v12_budget_restore() {
    // < 8 byte Extension subtable with fmt != 1 succeeds; fmt == 1 or invalid inner fails.
    let short_fmt2 = simple_layout(vec![lookup(7, 0, vec![vec![0, 2, 0, 0]], None)]);
    assert_eq!(assess(GSUB, Some(&short_fmt2)), Admission::Accepted);

    let short_fmt1 = simple_layout(vec![lookup(7, 0, vec![vec![0, 1, 0, 1, 0, 0]], None)]);
    assert_eq!(assess(GSUB, Some(&short_fmt1)), Admission::Discarded);

    let inner_zero = simple_layout(vec![lookup(
        7,
        0,
        vec![extension(0, single_subst_fmt1(1, 1))],
        None,
    )]);
    assert_eq!(assess(GSUB, Some(&inner_zero)), Admission::Discarded);

    let inner_ext = simple_layout(vec![lookup(
        7,
        0,
        vec![extension(7, single_subst_fmt1(1, 1))],
        None,
    )]);
    assert_eq!(assess(GSUB, Some(&inner_ext)), Admission::Discarded);

    // v1.2 narrow Extension mismatch restores budget before visiting wide LookupList.
    let cov_256: Vec<u16> = (1..=256).collect();
    let heavy_chain = chain_fmt3_repeated(&cov_256, 140);
    let narrow_list = lookup_list(
        vec![lookup(
            7,
            0,
            vec![
                extension(6, heavy_chain.clone()),
                extension(1, single_subst_fmt1(1, 1)),
            ],
            None,
        )],
        false,
    );
    let wide_list = lookup_list(vec![lookup(6, 0, vec![heavy_chain], None)], true);
    let scripts = script_list(vec![]);
    let features = feature_list(&[]);
    let v12_mismatch = gsub_v12(
        scripts.clone(),
        features.clone(),
        narrow_list,
        wide_list.clone(),
    );
    assert_eq!(assess(GSUB, Some(&v12_mismatch)), Admission::Accepted);

    // Same narrow subtable 0 followed by a subtable whose body fails (inputCount=0) and
    // subtable 2 mismatches type also restores budget via rest check before wide list.
    let bad_chain = vec![0, 3, 0, 0, 0, 0, 0, 0, 0, 0];
    let narrow_body_fail = lookup_list(
        vec![lookup(
            7,
            0,
            vec![
                extension(6, chain_fmt3_repeated(&cov_256, 140)),
                extension(6, bad_chain),
                extension(1, single_subst_fmt1(1, 1)),
            ],
            None,
        )],
        false,
    );
    let v12_body_fail_mismatch = gsub_v12(scripts, features, narrow_body_fail, wide_list);
    assert_eq!(
        assess(GSUB, Some(&v12_body_fail_mismatch)),
        Admission::Accepted
    );
}

#[test]
fn adr0473_i2_marks_fmt1_anchors_and_chain_body_fmt3() {
    let gpos_table = |anchor: Vec<u8>| -> Vec<u8> {
        gsubgpos(
            0x0001_0000,
            script_list(vec![]),
            feature_list(&[]),
            lookup_list(
                vec![lookup(4, 0, vec![mark_base_fmt1(anchor)], None)],
                false,
            ),
        )
    };

    // Anchor format 1: valid 6B vs short 5B
    assert_eq!(
        assess(GPOS, Some(&gpos_table(vec![0, 1, 0, 10, 0, 20]))),
        Admission::Accepted
    );
    assert_eq!(
        assess(GPOS, Some(&gpos_table(vec![0, 1, 0, 10, 0]))),
        Admission::Discarded
    );

    // Anchor format 2: valid 8B vs short 7B
    assert_eq!(
        assess(GPOS, Some(&gpos_table(vec![0, 2, 0, 10, 0, 20, 0, 3]))),
        Admission::Accepted
    );
    assert_eq!(
        assess(GPOS, Some(&gpos_table(vec![0, 2, 0, 10, 0, 20, 0]))),
        Admission::Discarded
    );

    // Anchor format 3: valid 10B with Device fmt 1 vs short 9B
    let dev = device(10, 11, 1, &[0x1200]);
    let mut anc3 = vec![0, 3, 0, 10, 0, 20, 0, 10, 0, 0];
    anc3.extend_from_slice(&dev);
    assert_eq!(assess(GPOS, Some(&gpos_table(anc3))), Admission::Accepted);
    assert_eq!(
        assess(GPOS, Some(&gpos_table(vec![0, 3, 0, 10, 0, 20, 0, 0, 0]))),
        Admission::Discarded
    );

    // Unknown anchor format 4 is accepted by HarfBuzz sanitizer
    assert_eq!(
        assess(GPOS, Some(&gpos_table(vec![0, 4]))),
        Admission::Accepted
    );

    // ChainContextSubst fmt 3: valid empty backtrack/lookahead vs inputCount == 0
    let valid_chain = simple_layout(vec![lookup(
        6,
        0,
        vec![chain_fmt3_repeated(&[1, 2], 1)],
        None,
    )]);
    assert_eq!(assess(GSUB, Some(&valid_chain)), Admission::Accepted);

    let empty_input_chain = simple_layout(vec![lookup(
        6,
        0,
        vec![vec![0, 3, 0, 0, 0, 0, 0, 0, 0, 0]],
        None,
    )]);
    assert_eq!(assess(GSUB, Some(&empty_input_chain)), Admission::Discarded);
}
