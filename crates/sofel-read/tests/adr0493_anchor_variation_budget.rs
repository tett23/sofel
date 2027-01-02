//! Integration tests for root ADR 0493 I1:
//! `anchor_fmt3_devices` VariationIndex (`0x8000`) fast path mixed with
//! hinting `Device` (`deltaFormat = 1..=3`) through `assess`.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_read::Tag;
use sofel_read::layout::sanitize::{Admission, assess};
use support::build::{Buf, coverage1, feature_list, gsubgpos, lookup_list, script_list};

fn gpos_mark_base_anchor3(x_dev: &[u8], y_dev: &[u8], same_xy: bool) -> Vec<u8> {
    let mcov = coverage1(&[5]);
    let bcov = coverage1(&[6]);
    let mut mark_anchor = Buf::new().u16(3).i16(10).i16(20);
    let x_off = 10u16;
    let y_off = if same_xy {
        x_off
    } else {
        x_off + x_dev.len() as u16
    };
    mark_anchor = mark_anchor.u16(x_off).u16(y_off).bytes(x_dev);
    if !same_xy {
        mark_anchor = mark_anchor.bytes(y_dev);
    }
    let ma = Buf::new()
        .u16(1)
        .u16(0)
        .u16(6)
        .bytes(&mark_anchor.done())
        .done();
    let ba = Buf::new().u16(1).u16(4).u16(1).i16(0).i16(0).done();
    let mc = 12u16;
    let bc = mc + mcov.len() as u16;
    let bo = bc + bcov.len() as u16;
    let mo = bo + ba.len() as u16;
    let sub = Buf::new()
        .u16(1)
        .u16(mc)
        .u16(bc)
        .u16(1)
        .u16(mo)
        .u16(bo)
        .bytes(&mcov)
        .bytes(&bcov)
        .bytes(&ba)
        .bytes(&ma)
        .done();
    let lkp = Buf::new().u16(4).u16(0).u16(1).u16(8).bytes(&sub).done();
    gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        lookup_list(vec![lkp], false),
    )
}

#[test]
fn adr0493_i1_assess_mixed_variation_and_hinting_anchor_fmt3() {
    let gpos_tag = Tag::new(b"GPOS");
    let var_idx = Buf::new().u16(1).u16(2).u16(0x8000).done();
    let dev_fmt1 = Buf::new().u16(10).u16(12).u16(1).u16(0x1234).done();
    let trunc_dev = Buf::new().u16(10).u16(30).u16(3).done();
    let short_var = vec![0u8, 1, 0, 2];

    // 1. Both x and y VariationIndex: valid and accepted.
    let table_both_var = gpos_mark_base_anchor3(&var_idx, &var_idx, false);
    assert_eq!(assess(gpos_tag, Some(&table_both_var)), Admission::Accepted);

    // 2. x = VariationIndex, y = valid Device fmt=1: delegates to hinting path and accepts.
    let table_var_dev = gpos_mark_base_anchor3(&var_idx, &dev_fmt1, false);
    assert_eq!(assess(gpos_tag, Some(&table_var_dev)), Admission::Accepted);

    // 3. x = valid Device fmt=1, y = VariationIndex: accepted.
    let table_dev_var = gpos_mark_base_anchor3(&dev_fmt1, &var_idx, false);
    assert_eq!(assess(gpos_tag, Some(&table_dev_var)), Admission::Accepted);

    // 4. x = VariationIndex, y = truncated hinting Device fmt=3 -> Discarded.
    let table_var_trunc = gpos_mark_base_anchor3(&var_idx, &trunc_dev, false);
    assert_eq!(
        assess(gpos_tag, Some(&table_var_trunc)),
        Admission::Discarded
    );

    // 5. x = valid Device fmt=1, y = truncated VariationIndex (< 6B) -> Discarded.
    let table_dev_short_var = gpos_mark_base_anchor3(&dev_fmt1, &short_var, false);
    assert_eq!(
        assess(gpos_tag, Some(&table_dev_short_var)),
        Admission::Discarded
    );

    // 6. same_xy (x_off == y_off != 0) with VariationIndex and with Device fmt=3 -> Accepted.
    let table_same_var = gpos_mark_base_anchor3(&var_idx, &[], true);
    assert_eq!(assess(gpos_tag, Some(&table_same_var)), Admission::Accepted);
    let dev_fmt3 = Buf::new()
        .u16(10)
        .u16(12)
        .u16(3)
        .u16(0x0102)
        .u16(0x0300)
        .done();
    let table_same_fmt3 = gpos_mark_base_anchor3(&dev_fmt3, &[], true);
    assert_eq!(
        assess(gpos_tag, Some(&table_same_fmt3)),
        Admission::Accepted
    );
    let table_var_fmt3 = gpos_mark_base_anchor3(&var_idx, &dev_fmt3, false);
    assert_eq!(assess(gpos_tag, Some(&table_var_fmt3)), Admission::Accepted);

    // 7. Reserved deltaFormat (0, 4, 0xFFFF) with valid 6B header -> Accepted.
    for fmt in [0u16, 4, 0xFFFF] {
        let reserved = Buf::new().u16(10).u16(12).u16(fmt).done();
        let table_res = gpos_mark_base_anchor3(&reserved, &reserved, false);
        assert_eq!(assess(gpos_tag, Some(&table_res)), Admission::Accepted);
    }

    // 8. Truncated x_off (< 6B) -> Discarded.
    let table_short_x = gpos_mark_base_anchor3(&short_var, &[], true);
    assert_eq!(assess(gpos_tag, Some(&table_short_x)), Admission::Discarded);

    // 9. x_off = VariationIndex (valid), y_off = out-of-bounds -> Discarded.
    let mut table_oob_y = gpos_mark_base_anchor3(&var_idx, &var_idx, false);
    // Point mark Anchor's y_off (last 2+6 bytes back from end) past table end.
    let anchor_start = table_oob_y.len() - (10 + var_idx.len() * 2);
    table_oob_y[anchor_start + 8] = 0x7F;
    table_oob_y[anchor_start + 9] = 0xFF;
    assert_eq!(assess(gpos_tag, Some(&table_oob_y)), Admission::Discarded);
}
