//! Integration tests for root ADR 0492 I2:
//! `anchor_fmt3_devices` exact budget deduction & ADR 0059 I1 parity through `assess`.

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
    // MarkArray at 12 + mcov + bcov: count=1, class=0, anchorOff=6 -> Anchor fmt3 (10B) + devices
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
fn adr0492_i2_assess_anchor_fmt3_dedup_variation_and_malformed_device() {
    let gpos_tag = Tag::new(b"GPOS");

    // 1. Valid Device fmt=1 (start=10, end=12, size=8) shared via x_off == y_off.
    let dev_fmt1 = Buf::new().u16(10).u16(12).u16(1).u16(0x1234).done();
    let table_dup = gpos_mark_base_anchor3(&dev_fmt1, &[], true);
    assert_eq!(assess(gpos_tag, Some(&table_dup)), Admission::Accepted);

    // 2. VariationIndex (0x8000) has 0 device delta cost and is accepted.
    let var_idx = Buf::new().u16(1).u16(2).u16(0x8000).done();
    let table_var = gpos_mark_base_anchor3(&var_idx, &var_idx, false);
    assert_eq!(assess(gpos_tag, Some(&table_var)), Admission::Accepted);

    // 3. x_off valid Device, y_off malformed short (< 6 bytes) -> Discarded.
    let short_dev = vec![0u8, 10, 0, 12];
    let table_bad = gpos_mark_base_anchor3(&dev_fmt1, &short_dev, false);
    assert_eq!(assess(gpos_tag, Some(&table_bad)), Admission::Discarded);

    // 4. x_off valid Device, y_off Device fmt=3 claiming deltas past table end -> Discarded.
    let trunc_dev = Buf::new().u16(10).u16(30).u16(3).done();
    let table_trunc = gpos_mark_base_anchor3(&dev_fmt1, &trunc_dev, false);
    assert_eq!(assess(gpos_tag, Some(&table_trunc)), Admission::Discarded);
}
