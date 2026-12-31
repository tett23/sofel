//! Integration tests for ADR 0464 I3:
//! Single-pass `EXTENSION` inspection in `sanitize::assess` across empty, single,
//! multi-subtable, mismatched, null/non-format-1, nested, unknown, and v1.2 fallback inputs.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_read::Tag;
use sofel_read::layout::sanitize::{Admission, assess};
use support::build::{Buf, coverage1, extension, gsubgpos, lookup, lookup_list, simple_layout};

fn single_subst_sub() -> Vec<u8> {
    let mut s = vec![0, 1, 0, 6, 0, 1];
    s.extend(coverage1(&[1]));
    s
}

fn non_fmt1_sub() -> Vec<u8> {
    vec![0, 2, 0, 0]
}

#[test]
fn adr0464_i3_single_pass_extension_sanitize_boundaries() {
    let gsub = Tag::new(b"GSUB");
    let gpos = Tag::new(b"GPOS");

    // n == 0 extension subtables -> Accepted.
    let empty_ext = simple_layout(vec![lookup(7, 0, vec![], None)]);
    assert_eq!(assess(gsub, Some(&empty_ext)), Admission::Accepted);

    // n == 1: valid fmt 1, null offset, non-fmt1, and nested extension.
    let one_valid = simple_layout(vec![lookup(
        7,
        0,
        vec![extension(1, single_subst_sub())],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&one_valid)), Admission::Accepted);

    let one_non_fmt1 = simple_layout(vec![lookup(7, 0, vec![non_fmt1_sub()], None)]);
    assert_eq!(assess(gsub, Some(&one_non_fmt1)), Admission::Accepted);

    let one_nested = simple_layout(vec![lookup(
        7,
        0,
        vec![extension(7, single_subst_sub())],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&one_nested)), Admission::Discarded);

    // Null offset lookup (manually encoded with offset = 0).
    let null_one = gsubgpos(
        0x0001_0000,
        support::build::script_list(vec![]),
        support::build::feature_list(&[]),
        lookup_list(vec![Buf::new().u16(7).u16(0).u16(1).u16(0).done()], false),
    );
    assert_eq!(assess(gsub, Some(&null_one)), Admission::Accepted);

    // n >= 2: agreeing extension subtables -> Accepted; mismatched -> Discarded.
    let two_agree = simple_layout(vec![lookup(
        7,
        0,
        vec![
            extension(1, single_subst_sub()),
            extension(1, single_subst_sub()),
        ],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&two_agree)), Admission::Accepted);

    let mut alt = vec![0, 1, 0, 8, 0, 1, 0, 14];
    alt.extend(coverage1(&[1]));
    alt.extend([0, 1, 0, 2]);
    let two_mismatch = simple_layout(vec![lookup(
        7,
        0,
        vec![extension(1, single_subst_sub()), extension(3, alt)],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&two_mismatch)), Admission::Discarded);

    // n >= 2: two non-fmt1 (type 0) agree -> Accepted; non-fmt1 + fmt1 -> Discarded.
    let two_non_fmt1 = simple_layout(vec![lookup(
        7,
        0,
        vec![non_fmt1_sub(), non_fmt1_sub()],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&two_non_fmt1)), Admission::Accepted);

    let mixed_fmt = simple_layout(vec![lookup(
        7,
        0,
        vec![non_fmt1_sub(), extension(1, single_subst_sub())],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&mixed_fmt)), Admission::Discarded);

    // n >= 2: null offset + fmt1 -> Discarded; null + non-fmt1 -> Accepted.
    let null_plus_fmt1 = gsubgpos(
        0x0001_0000,
        support::build::script_list(vec![]),
        support::build::feature_list(&[]),
        lookup_list(
            vec![
                Buf::new()
                    .u16(7)
                    .u16(0)
                    .u16(2)
                    .u16(0)
                    .u16(10)
                    .bytes(&extension(1, single_subst_sub()))
                    .done(),
            ],
            false,
        ),
    );
    assert_eq!(assess(gsub, Some(&null_plus_fmt1)), Admission::Discarded);

    // n >= 2: null + non-fmt1 -> Accepted.
    let null_plus_non_fmt1 = gsubgpos(
        0x0001_0000,
        support::build::script_list(vec![]),
        support::build::feature_list(&[]),
        lookup_list(
            vec![
                Buf::new()
                    .u16(7)
                    .u16(0)
                    .u16(2)
                    .u16(0)
                    .u16(10)
                    .bytes(&non_fmt1_sub())
                    .done(),
            ],
            false,
        ),
    );
    assert_eq!(assess(gsub, Some(&null_plus_non_fmt1)), Admission::Accepted);

    // n >= 2: fmt=1 with inner_type=0 must NOT collide with null / non-fmt1 sentinel -> Discarded.
    let inner_zero_ext = Buf::new().u16(1).u16(0).u32(8).done();
    for (first_null, second) in [
        (true, inner_zero_ext.clone()),
        (false, inner_zero_ext.clone()),
    ] {
        let lookup_data = if first_null {
            Buf::new()
                .u16(7)
                .u16(0)
                .u16(2)
                .u16(0)
                .u16(10)
                .bytes(&second)
                .done()
        } else {
            Buf::new()
                .u16(7)
                .u16(0)
                .u16(2)
                .u16(10)
                .u16(0)
                .bytes(&second)
                .done()
        };
        let table = gsubgpos(
            0x0001_0000,
            support::build::script_list(vec![]),
            support::build::feature_list(&[]),
            lookup_list(vec![lookup_data], false),
        );
        assert_eq!(assess(gsub, Some(&table)), Admission::Discarded);
    }
    let inner_zero_and_non_fmt1 = simple_layout(vec![lookup(
        7,
        0,
        vec![inner_zero_ext.clone(), non_fmt1_sub()],
        None,
    )]);
    assert_eq!(
        assess(gsub, Some(&inner_zero_and_non_fmt1)),
        Admission::Discarded
    );
    let non_fmt1_and_inner_zero = simple_layout(vec![lookup(
        7,
        0,
        vec![non_fmt1_sub(), inner_zero_ext],
        None,
    )]);
    assert_eq!(
        assess(gsub, Some(&non_fmt1_and_inner_zero)),
        Admission::Discarded
    );

    // n >= 2: nested extension in GPOS (9 -> 9) -> Discarded.
    let gpos_nested = simple_layout(vec![lookup(
        9,
        0,
        vec![extension(1, vec![0, 1, 0, 4, 0, 0]), extension(9, vec![0])],
        None,
    )]);
    assert_eq!(assess(gpos, Some(&gpos_nested)), Admission::Discarded);

    // n >= 2: unknown inner type (99) agreeing -> Accepted; disagreeing -> Discarded.
    let two_unknown = simple_layout(vec![lookup(
        7,
        0,
        vec![extension(99, vec![0]), extension(99, vec![0])],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&two_unknown)), Admission::Accepted);

    let unknown_mismatch = simple_layout(vec![lookup(
        7,
        0,
        vec![extension(99, vec![0]), extension(1, single_subst_sub())],
        None,
    )]);
    assert_eq!(assess(gsub, Some(&unknown_mismatch)), Admission::Discarded);

    // Version 1.2: narrow LookupList fails (mismatched extension) while wide LookupList succeeds -> Accepted.
    let scripts = support::build::script_list(vec![]);
    let features = support::build::feature_list(&[]);
    let narrow_lookups = lookup_list(
        vec![lookup(
            7,
            0,
            vec![
                extension(1, single_subst_sub()),
                extension(2, vec![0, 1, 0, 4, 0, 0]),
            ],
            None,
        )],
        false,
    );
    let wide_lookups = lookup_list(
        vec![lookup(7, 0, vec![extension(1, single_subst_sub())], None)],
        true,
    );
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
    assert_eq!(assess(gsub, Some(&v12)), Admission::Accepted);
}
