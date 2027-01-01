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
    coverage1, device, feature_list, gsubgpos, lookup, lookup_list, script_list, u16be,
};

const GPOS: Tag = Tag::new(b"GPOS");

fn mark_base_with_anchors(anchors: &[Vec<u8>]) -> Vec<u8> {
    let mark_glyphs: Vec<u16> = (10..10 + anchors.len() as u16).collect();
    let cov = coverage1(&mark_glyphs);
    let base_cov = coverage1(&[200]);
    let mark_cov_off = 12usize;
    let base_cov_off = mark_cov_off + cov.len();
    let base_arr_off = base_cov_off + base_cov.len();
    let mark_arr_off = base_arr_off + 4;
    let mark_arr_hdr_len = 2 + 4 * anchors.len();

    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(mark_cov_off as u16));
    b.extend_from_slice(&u16be(base_cov_off as u16));
    b.extend_from_slice(&u16be(1)); // classCount
    b.extend_from_slice(&u16be(mark_arr_off as u16));
    b.extend_from_slice(&u16be(base_arr_off as u16));
    b.extend_from_slice(&cov);
    b.extend_from_slice(&base_cov);
    // BaseArray: 1 base, null anchor offset
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(0));
    // MarkArray
    b.extend_from_slice(&u16be(anchors.len() as u16));
    let mut anc_body = Vec::new();
    for anc in anchors {
        let off = mark_arr_hdr_len + anc_body.len();
        b.extend_from_slice(&u16be(0));
        b.extend_from_slice(&u16be(off as u16));
        anc_body.extend_from_slice(anc);
    }
    b.extend_from_slice(&anc_body);
    b
}

fn wrap_gpos_mark_base(subtables: Vec<Vec<u8>>) -> Vec<u8> {
    gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        lookup_list(vec![lookup(4, 0, subtables, None)], false),
    )
}

#[test]
fn adr0474_i1_marks_fmt1_anchor_fmt3_devices_and_non_1_to_3_formats() {
    // 1. Anchor fmt 3 with zero device offsets [0; 4]
    let zero_dev = vec![0, 3, 0, 12, 0, 0xFC, 0, 0, 0, 0];
    assert_eq!(
        assess(
            GPOS,
            Some(&wrap_gpos_mark_base(vec![mark_base_with_anchors(
                std::slice::from_ref(&zero_dev)
            )]))
        ),
        Admission::Accepted
    );

    // 2. Anchor fmt 3 with both x_device (fmt 1) and y_device (fmt 3)
    let x_dev = device(10, 12, 1, &[0x1200]);
    let y_dev = device(10, 11, 3, &[0x0102]);
    let mut both_dev = vec![0, 3, 0, 12, 0, 8, 0, 10, 0, (10 + x_dev.len()) as u8];
    both_dev.extend_from_slice(&x_dev);
    both_dev.extend_from_slice(&y_dev);
    assert_eq!(
        assess(
            GPOS,
            Some(&wrap_gpos_mark_base(vec![mark_base_with_anchors(&[
                both_dev
            ])]))
        ),
        Admission::Accepted
    );

    // 3. Anchor fmt 3 with non-1..=3 Device formats (VariationIndex 0x8000 and reserved 4)
    let var_dev = device(0, 1, 0x8000, &[]);
    let res_dev = device(0, 1, 4, &[]);
    let mut non_1_to_3 = vec![0, 3, 0, 5, 0, 5, 0, 10, 0, (10 + var_dev.len()) as u8];
    non_1_to_3.extend_from_slice(&var_dev);
    non_1_to_3.extend_from_slice(&res_dev);
    assert_eq!(
        assess(
            GPOS,
            Some(&wrap_gpos_mark_base(vec![mark_base_with_anchors(&[
                non_1_to_3
            ])]))
        ),
        Admission::Accepted
    );

    // 4. Truncated Device table or out-of-bounds Device offset inside anchor_fmt3_devices -> Discarded
    let bad_oob = vec![0, 3, 0, 0, 0, 0, 0, 200, 0, 0];
    assert_eq!(
        assess(
            GPOS,
            Some(&wrap_gpos_mark_base(vec![mark_base_with_anchors(&[
                bad_oob
            ])]))
        ),
        Admission::Discarded
    );
    let mut bad_trunc_dev = vec![0, 3, 0, 0, 0, 0, 0, 10, 0, 0];
    bad_trunc_dev.extend_from_slice(&[0, 10, 0, 20, 0, 1]); // needs 2 delta words, truncated!
    assert_eq!(
        assess(
            GPOS,
            Some(&wrap_gpos_mark_base(vec![mark_base_with_anchors(&[
                bad_trunc_dev
            ])]))
        ),
        Admission::Discarded
    );

    // 5. Budget exhaustion across repeated heavy Device fmt 3 tables in marks_fmt1.
    // Budget::new(table.len()) = table.len() * 64; 100 rows * 30006 bytes > table.len() * 64.
    let mut repeated_sub = vec![0u8; 12];
    let cov100 = coverage1(&(10..110u16).collect::<Vec<_>>());
    let base_cov = coverage1(&[200]);
    let mc_off = 12usize;
    let bc_off = mc_off + cov100.len();
    let ba_off = bc_off + base_cov.len();
    let ma_off = ba_off + 4;
    repeated_sub[0..2].copy_from_slice(&u16be(1));
    repeated_sub[2..4].copy_from_slice(&u16be(mc_off as u16));
    repeated_sub[4..6].copy_from_slice(&u16be(bc_off as u16));
    repeated_sub[6..8].copy_from_slice(&u16be(1));
    repeated_sub[8..10].copy_from_slice(&u16be(ma_off as u16));
    repeated_sub[10..12].copy_from_slice(&u16be(ba_off as u16));
    repeated_sub.extend_from_slice(&cov100);
    repeated_sub.extend_from_slice(&base_cov);
    repeated_sub.extend_from_slice(&u16be(1));
    repeated_sub.extend_from_slice(&u16be(0));
    let anc_rel = 2usize + 100 * 4;
    repeated_sub.extend_from_slice(&u16be(100));
    for _ in 0..100 {
        repeated_sub.extend_from_slice(&u16be(0));
        repeated_sub.extend_from_slice(&u16be(anc_rel as u16));
    }
    let big_dev = device(1, 30000, 3, &vec![0u16; 15000]);
    repeated_sub.extend_from_slice(&[0, 3, 0, 0, 0, 0, 0, 10, 0, 0]);
    repeated_sub.extend_from_slice(&big_dev);
    assert_eq!(
        assess(GPOS, Some(&wrap_gpos_mark_base(vec![repeated_sub]))),
        Admission::Discarded
    );
}
