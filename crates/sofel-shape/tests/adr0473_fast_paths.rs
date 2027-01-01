#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod support;

#[path = "support/chain.rs"]
mod chain;

use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::{
    coverage, font, lang, layout, lookup, multiple_subst, simple_layout, single_pos, single_subst,
};

fn chain_coverages(
    backtrack: &[&[u16]],
    input: &[&[u16]],
    lookahead: &[&[u16]],
    records: &[(u16, u16)],
) -> Vec<u8> {
    let header =
        10 + 2 * backtrack.len() + 2 * input.len() + 2 * lookahead.len() + 4 * records.len();
    let mut body = Vec::new();
    let mut push_covs = |lists: &[&[u16]]| -> Vec<u16> {
        let mut offs = Vec::with_capacity(lists.len());
        for list in lists {
            offs.push((header + body.len()) as u16);
            body.extend_from_slice(&coverage(list));
        }
        offs
    };
    let bt_offs = push_covs(backtrack);
    let in_offs = push_covs(input);
    let la_offs = push_covs(lookahead);

    let mut b = Vec::new();
    b.extend(3u16.to_be_bytes());
    b.extend((backtrack.len() as u16).to_be_bytes());
    bt_offs.iter().for_each(|&o| b.extend(o.to_be_bytes()));
    b.extend((input.len() as u16).to_be_bytes());
    in_offs.iter().for_each(|&o| b.extend(o.to_be_bytes()));
    b.extend((lookahead.len() as u16).to_be_bytes());
    la_offs.iter().for_each(|&o| b.extend(o.to_be_bytes()));
    b.extend((records.len() as u16).to_be_bytes());
    for &(seq, lkp) in records {
        b.extend(seq.to_be_bytes());
        b.extend(lkp.to_be_bytes());
    }
    b.extend(body);
    b
}

fn shape_cold_vs_eager(font_bytes: &[u8], text: &str, script_tag: &[u8; 4], dir: Direction) {
    let f = Font::for_shaping(font_bytes, 0).expect("valid test font");
    let scale = Scale::unscaled(&f);
    let props = ResolvedProperties {
        script: Script::from_iso15924(script_tag),
        language: None,
        direction: dir,
    };
    let cold_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]);
    let eager_plan = ShapePlan::new(f.default_instance(), props, &[]).with_eager_lookups();

    let mut cold_buf = UnicodeBuffer::new();
    cold_buf.push_utf8(text.as_bytes(), 0, None);
    let cold_out = shape(f.default_instance(), &scale, &cold_plan, cold_buf);

    let mut eager_buf = UnicodeBuffer::new();
    eager_buf.push_utf8(text.as_bytes(), 0, None);
    let eager_out = shape(f.default_instance(), &scale, &eager_plan, eager_buf);

    let cold_infos: Vec<_> = cold_out
        .glyph_infos()
        .iter()
        .map(|i| (i.glyph, i.cluster, i.flags.0))
        .collect();
    let eager_infos: Vec<_> = eager_out
        .glyph_infos()
        .iter()
        .map(|i| (i.glyph, i.cluster, i.flags.0))
        .collect();
    assert_eq!(cold_infos, eager_infos, "glyph info mismatch for {text:?}");

    let cold_pos: Vec<_> = cold_out
        .glyph_positions()
        .iter()
        .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
        .collect();
    let eager_pos: Vec<_> = eager_out
        .glyph_positions()
        .iter()
        .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
        .collect();
    assert_eq!(cold_pos, eager_pos, "glyph position mismatch for {text:?}");
}

#[test]
fn adr0473_i1_cold_multi_subtable_over_64_gsub_and_gpos_match_eager() {
    // 72 subtables (> 64) in both GSUB lookup 0 and GPOS lookup 0.
    let mut gsub_subs = Vec::with_capacity(72);
    let mut gpos_subs = Vec::with_capacity(72);
    let mut map = Vec::with_capacity(72);
    for i in 0u16..72 {
        let src_gid = 10 + i * 2;
        let dst_gid = src_gid + 1;
        let cp = 0x0041 + u32::from(i);
        map.push((cp, src_gid));
        gsub_subs.push(single_subst(&[(src_gid, dst_gid)]));
        gpos_subs.push(single_pos(&[dst_gid], i.cast_signed() + 5, 20));
    }

    let gsub = simple_layout(&[b"liga"], vec![lookup(1, 0, gsub_subs)]);
    let gpos = simple_layout(&[b"kern"], vec![lookup(1, 0, gpos_subs)]);
    let bytes = font(
        200,
        &map,
        &[500; 200],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
    );

    // Hits at subtable #0, #65, #69, #71 in both GSUB and GPOS
    let text: String = [0u32, 65, 69, 71]
        .into_iter()
        .filter_map(|i| char::from_u32(0x0041 + i))
        .collect();
    shape_cold_vs_eager(&bytes, &text, b"Latn", Direction::Ltr);
}

#[test]
fn adr0473_i1_cold_gsub_chain_mutation_refresh_and_growth_fallback() {
    // Glyph map: 'a'->10, 'b'->11, 'c'->12, 'd'->13; outputs 20..35
    let map = [(0x61, 10), (0x62, 11), (0x63, 12), (0x64, 13)];

    let lkp1 = lookup(1, 0, vec![single_subst(&[(10, 20)])]);
    let lkp2 = lookup(1, 0, vec![single_subst(&[(11, 12)])]);
    let lkp3 = lookup(1, 0, vec![single_subst(&[(12, 30)])]);
    let lkp4 = lookup(2, 0, vec![multiple_subst(10, &[20, 21])]);
    let lkp5 = lookup(1, 0, vec![single_subst(&[(11, 31)])]);

    // Case A: inplace ChainContext mutation activating backtrack-dependent ChainContext
    let lkp0_inplace = lookup(
        6,
        0,
        vec![
            chain_coverages(&[&[20]], &[&[12]], &[], &[(0, 3)]),
            chain_coverages(&[], &[&[10], &[11]], &[], &[(0, 1), (1, 2)]),
        ],
    );
    let gsub_inplace = simple_layout(&[b"calt"], vec![lkp0_inplace, lkp1, lkp2, lkp3, lkp4, lkp5]);
    let font_inplace = font(40, &map, &[500; 40], vec![(b"GSUB", gsub_inplace)]);
    shape_cold_vs_eager(&font_inplace, "ab", b"Latn", Direction::Ltr);

    // Case B: separate_output expansion (MultipleSubst 10 -> [20, 21]) within len <= 32
    let lkp0_sep = lookup(
        6,
        0,
        vec![
            chain_coverages(&[&[21]], &[&[11]], &[], &[(0, 5)]),
            chain_coverages(&[], &[&[10]], &[], &[(0, 4)]),
        ],
    );
    let gsub_sep = simple_layout(
        &[b"calt"],
        vec![
            lkp0_sep,
            lookup(1, 0, vec![single_subst(&[(10, 20)])]),
            lookup(1, 0, vec![single_subst(&[(11, 12)])]),
            lookup(1, 0, vec![single_subst(&[(12, 30)])]),
            lookup(2, 0, vec![multiple_subst(10, &[20, 21])]),
            lookup(1, 0, vec![single_subst(&[(11, 31)])]),
        ],
    );
    let font_sep = font(40, &map, &[500; 40], vec![(b"GSUB", gsub_sep)]);
    shape_cold_vs_eager(&font_sep, "abd", b"Latn", Direction::Ltr);

    // Case C: len starts <= 32 (30 glyphs) and expands via MultipleSubst past N=32 -> raw_fallback
    let grow_input = format!("{}ab", "a".repeat(28));
    assert_eq!(grow_input.len(), 30);
    shape_cold_vs_eager(&font_sep, &grow_input, b"Latn", Direction::Ltr);
}

#[test]
fn adr0473_i3_map_builder_two_pointer_merge_complex_and_simple_match_eager() {
    let features: &[&[u8; 4]] = &[
        b"abvm", b"blwm", b"calt", b"ccmp", b"clig", b"curs", b"dlig", b"falt", b"fina", b"half",
        b"init", b"isol", b"kern", b"liga", b"locl", b"mark", b"medi", b"mkmk", b"pref", b"pres",
        b"pstf", b"psts", b"rlig", b"rphf", b"vert", b"vpal",
    ];
    let mut feat_entries = Vec::with_capacity(features.len());
    for &tag in features {
        let lkp_idx = if *tag == *b"init" {
            vec![0]
        } else if *tag == *b"liga" {
            vec![1]
        } else {
            Vec::new()
        };
        feat_entries.push((tag, lkp_idx));
    }
    let feat_indices: Vec<u16> = (0..features.len() as u16).collect();
    let lkp_init = lookup(1, 0, vec![single_subst(&[(10, 12)])]);
    let lkp_liga = lookup(1, 0, vec![single_subst(&[(11, 13)])]);

    let gsub = layout(
        &[
            (b"arab", vec![lang(None, &feat_indices)]),
            (b"latn", vec![lang(None, &feat_indices)]),
        ],
        &feat_entries,
        &[lkp_init, lkp_liga],
    );
    let bytes = font(
        20,
        &[(0x0628, 10), (0x062A, 11), (0x61, 10), (0x62, 11)],
        &[500; 20],
        vec![(b"GSUB", gsub)],
    );

    shape_cold_vs_eager(&bytes, "\u{0628}\u{062A}", b"Arab", Direction::Rtl);
    shape_cold_vs_eager(&bytes, "ab", b"Latn", Direction::Ltr);
}
