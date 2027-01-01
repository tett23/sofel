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

use sofel_font::{Font, HbScale};
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};
use support::build::{Buf, HeadSpec, cmap, cmap12_13, device, head, hhea, hmtx, maxp05, sfnt};
use support::{
    coverage, font, gdef, ligature_subst, lookup, mark_base, multiple_subst, pair_pos,
    simple_layout, single_pos, single_subst,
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

fn font_with_upem(
    units_per_em: u16,
    num_glyphs: u16,
    map: &[(u32, u16)],
    advances: &[u16],
    extra: Vec<(&'static [u8; 4], Vec<u8>)>,
) -> Vec<u8> {
    let groups: Vec<(u32, u32, u32)> = map.iter().map(|&(c, g)| (c, c, u32::from(g))).collect();
    let mut sorted = groups.clone();
    sorted.sort();
    let long: Vec<(u16, i16)> = advances.iter().map(|&a| (a, 0)).collect();
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cmap", cmap(&[(3, 10, cmap12_13(12, &sorted))])),
        (
            b"head",
            head(HeadSpec {
                units_per_em,
                ..HeadSpec::default()
            }),
        ),
        (b"hhea", hhea(advances.len() as u16)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(num_glyphs)),
    ];
    tables.extend(extra);
    tables.sort_by_key(|t| *t.0);
    sfnt(&tables)
}

type ShapedRun = (Vec<(u32, u32, u32)>, Vec<(i32, i32, i32, i32)>);

fn shape_warm_vs_eager(
    font_bytes: &[u8],
    scale_fn: fn(&Font<'_>) -> Scale,
    warmup: &[&str],
    inputs: &[&str],
    script_tag: &[u8; 4],
    dir: Direction,
) -> Vec<ShapedRun> {
    let f = Font::for_shaping(font_bytes, 0).expect("valid test font");
    let scale = scale_fn(&f);
    let props = ResolvedProperties {
        script: Script::from_iso15924(script_tag),
        language: None,
        direction: dir,
    };
    let lazy_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]);
    let eager_plan = ShapePlan::new(f.default_instance(), props, &[]).with_eager_lookups();

    let mut lazy_buf = UnicodeBuffer::new();
    for w in warmup {
        lazy_buf.push_utf8(w.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &lazy_plan, lazy_buf);
        lazy_buf = out.into_unicode();
    }

    let mut results = Vec::with_capacity(inputs.len());
    for text in inputs {
        lazy_buf.push_utf8(text.as_bytes(), 0, None);
        let lazy_out = shape(f.default_instance(), &scale, &lazy_plan, lazy_buf);
        let lazy_infos: Vec<_> = lazy_out
            .glyph_infos()
            .iter()
            .map(|i| (i.glyph, i.cluster, i.flags.0))
            .collect();
        let lazy_pos: Vec<_> = lazy_out
            .glyph_positions()
            .iter()
            .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
            .collect();
        lazy_buf = lazy_out.into_unicode();

        let mut eager_buf = UnicodeBuffer::new();
        eager_buf.push_utf8(text.as_bytes(), 0, None);
        let eager_out = shape(f.default_instance(), &scale, &eager_plan, eager_buf);
        let eager_infos: Vec<_> = eager_out
            .glyph_infos()
            .iter()
            .map(|i| (i.glyph, i.cluster, i.flags.0))
            .collect();
        let eager_pos: Vec<_> = eager_out
            .glyph_positions()
            .iter()
            .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
            .collect();

        assert_eq!(lazy_infos, eager_infos, "info mismatch for {text:?}");
        assert_eq!(lazy_pos, eager_pos, "pos mismatch for {text:?}");
        results.push((lazy_infos, lazy_pos));
    }
    results
}

#[test]
fn adr0474_i2_apply_by_rules_side_scan_and_deferred_rule_bytes() {
    // Glyphs: 'a'->10, 'b'->11, 'c'->12, 'd'->13, 'e'->14, 'm'->15 (mark), U+200C ZWNJ->16
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x65, 14),
        (0x6D, 15),
        (0x200C, 16),
    ];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 1), (13, 1), (14, 1), (15, 3)]);

    // Nested lookups
    let lkp_single = lookup(1, 0, vec![single_subst(&[(11, 21), (12, 22)])]);
    let lkp_lig = lookup(4, 0, vec![ligature_subst(10, &[(&[11], 23)])]);

    // Mix of Single, Ligature, ChainRule (with bt+in+la -> need_next && need_prev),
    // Rule, and ChainCoverages within <= 16 units so apply_by_rules hits fused side scan
    // and deferred rule_bytes paths.
    let rule_lkp_chain_props0 = lookup(
        6,
        0,
        vec![
            chain::chain_glyphs(
                &[11],
                &[chain::rule_set(&[
                    Some(chain::chain_rule(&[10], &[12], &[13], &[(0, 0)])),
                    Some(chain::chain_rule(&[14], &[], &[13], &[(0, 0)])),
                ])],
                &[Some(0)],
            ),
            chain_coverages(&[&[10]], &[&[11]], &[&[14]], &[(0, 0)]),
        ],
    );
    // Lookup with IGNORE_MARKS (0x0008) exercising props != 0 + HAS_DEFAULT_IGNORABLES in scan_next_one / scan_prev_one
    let rule_lkp_ignore_marks = lookup(
        6,
        0x0008,
        vec![
            chain::chain_glyphs(
                &[12],
                &[chain::rule_set(&[Some(chain::chain_rule(
                    &[10],
                    &[],
                    &[13],
                    &[(0, 0)],
                ))])],
                &[Some(0)],
            ),
            chain::context_glyphs(
                &[10],
                &[chain::rule_set(&[Some(chain::simple_rule(
                    &[11],
                    &[(0, 1)],
                ))])],
                &[Some(0)],
            ),
        ],
    );
    // Plain ligature lookup exercising UnitKind::Ligature
    let lig_only_lkp = lookup(4, 0, vec![ligature_subst(13, &[(&[14], 24)])]);

    let gsub = simple_layout(
        &[b"calt", b"ccmp", b"liga"],
        vec![
            lkp_single,
            lkp_lig,
            rule_lkp_chain_props0,
            rule_lkp_ignore_marks,
            lig_only_lkp,
        ],
    );
    let bytes = font(
        32,
        &map,
        &[500; 32],
        vec![(b"GSUB", gsub), (b"GDEF", gdef_t)],
    );

    let warm_long = "abm\u{200C}cdemabceabde".repeat(12);
    let inputs = [
        "abcd",  // matches chain_rule(&[10], &[12], &[13], &[(0, 0)]) across next_side/prev_side
        "abcdx", // both next_side & prev_side
        "abce",  // ChainCoverages
        "am\u{200C}cd", // IGNORE_MARKS + ZWNJ in scan_prev_one / scan_next_one
        "am\u{200C}b", // Rule -> Ligature under IGNORE_MARKS + ZWNJ
        "de",    // direct Ligature
        "aebd",  // next_side hits & prev_side matches
    ];
    shape_warm_vs_eager(
        &bytes,
        Scale::unscaled,
        &[&warm_long],
        &inputs,
        b"Latn",
        Direction::Ltr,
    );
}

#[test]
fn adr0474_i3_deferred_em_fscale_xy_and_advance_use_present_match_eager() {
    // Glyphs: 'a'->10, 'b'->11, 'c'->12, 'd'->13, 'm'->14 (mark)
    let map = [(0x61, 10), (0x62, 11), (0x63, 12), (0x64, 13), (0x6D, 14)];
    let gdef_t = gdef(&[(10, 1), (11, 1), (12, 1), (13, 1), (14, 3)]);

    // GSUB: ChainContext (with skipped_any + has_context) + MultipleSubst + SingleSubst
    let lkp_sub1 = lookup(1, 0, vec![single_subst(&[(10, 20), (11, 21)])]);
    let lkp_mul = lookup(2, 0, vec![multiple_subst(12, &[22, 23])]);
    let lkp_chain = lookup(
        6,
        0,
        vec![
            chain_coverages(&[&[20]], &[&[13]], &[], &[(0, 0)]),
            chain_coverages(&[], &[&[10]], &[], &[(0, 0)]),
            chain_coverages(&[], &[&[12]], &[], &[(0, 1)]),
        ],
    );
    let gsub = simple_layout(&[b"calt"], vec![lkp_sub1, lkp_mul, lkp_chain]);

    // GPOS:
    // - PairPos (10, 11) -> apply_pairs
    // - MarkToBase with Anchor::Format3 (Device fmt 1 on x and fmt 3 on y) -> exercises em_fscale_xy
    // - Cursive Format1 with Anchor::Format1 and Format2 -> exercises em_fscale_xy
    let x_dev = device(10, 20, 1, &[0x5555, 0x5555, 0x5555]);
    let y_dev = device(16, 26, 3, &[0x0404, 0x0404, 0x0404, 0x0404, 0x0404, 0x0404]);
    let mut anc3_mark = Buf::new()
        .u16(3)
        .i16(120)
        .i16(-80)
        .u16(10)
        .u16((10 + x_dev.len()) as u16)
        .done();
    anc3_mark.extend_from_slice(&x_dev);
    anc3_mark.extend_from_slice(&y_dev);
    let anc2_base = Buf::new().u16(2).i16(250).i16(450).u16(0).done();

    let mcov = coverage(&[14]);
    let bcov = coverage(&[10, 20]);
    let mc_off = 12usize;
    let bc_off = mc_off + mcov.len();
    let ma_off = bc_off + bcov.len();
    let ma = Buf::new().u16(1).u16(0).u16(6).bytes(&anc3_mark).done();
    let ba_off = ma_off + ma.len();
    let ba_body_off = 6usize;
    let ba = Buf::new()
        .u16(2)
        .u16(ba_body_off as u16)
        .u16(ba_body_off as u16)
        .bytes(&anc2_base)
        .done();
    let mark_fmt3 = Buf::new()
        .u16(1)
        .u16(mc_off as u16)
        .u16(bc_off as u16)
        .u16(1)
        .u16(ma_off as u16)
        .u16(ba_off as u16)
        .bytes(&mcov)
        .bytes(&bcov)
        .bytes(&ma)
        .bytes(&ba)
        .done();

    let cursive_cov = coverage(&[11, 21]);
    let curs_entry = Buf::new().u16(1).i16(10).i16(25).done();
    let curs_exit = Buf::new().u16(1).i16(420).i16(45).done();
    let curs_hdr = 6 + 2 * 4;
    let curs_cov_off = curs_hdr;
    let curs_entry_off = curs_cov_off + cursive_cov.len();
    let curs_exit_off = curs_entry_off + curs_entry.len();
    let cursive_sub = Buf::new()
        .u16(1)
        .u16(curs_cov_off as u16)
        .u16(2)
        .u16(curs_entry_off as u16)
        .u16(curs_exit_off as u16)
        .u16(curs_entry_off as u16)
        .u16(curs_exit_off as u16)
        .bytes(&cursive_cov)
        .bytes(&curs_entry)
        .bytes(&curs_exit)
        .done();

    let gpos = simple_layout(
        &[b"kern", b"mark", b"curs"],
        vec![
            lookup(2, 0, vec![pair_pos(10, 11, -40)]),
            lookup(
                4,
                0,
                vec![mark_fmt3, mark_base(&[(14, 50, -30)], &[(22, 200, 300)])],
            ),
            lookup(3, 0, vec![cursive_sub]),
            lookup(1, 0, vec![single_pos(&[13], 15, 30)]),
        ],
    );

    // Non-default upem=2048 and anisotropic scale (1000, 1500) at ppem=(16, 24)
    let bytes = font_with_upem(
        2048,
        32,
        &map,
        &[600; 32],
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef_t)],
    );

    let custom_scale =
        |f: &Font<'_>| Scale::new(HbScale::new(1000, 1500, f.hb_units_per_em()), 16, 24);

    // Cold run (> 32 glyphs with MultipleSubst growth) -> exercises USE_PRESENT=false in apply_map_fallback_cold
    let cold_long = format!("{}acdb", "b".repeat(36));
    shape_warm_vs_eager(
        &bytes,
        custom_scale,
        &[],
        &[&cold_long],
        b"Latn",
        Direction::Ltr,
    );

    // Warm short (len <= 12) -> USE_PRESENT=false in apply_short_warm_gsub + USE_PRESENT=true in GPOS
    // Warm long (len > 12) -> USE_PRESENT=true in apply_present_inner for both GSUB and GPOS
    let warmup_text = "amcdbb".repeat(25);
    let short_and_long = ["am", "amcdbb", &"amcdbb".repeat(4)];
    let res = shape_warm_vs_eager(
        &bytes,
        custom_scale,
        &[&warmup_text],
        &short_and_long,
        b"Latn",
        Direction::Ltr,
    );
    // Verify non-zero anchor offsets from MarkToBase Format3 at non-default upem/scale
    let am_pos = &res[0].1;
    assert_ne!(am_pos[1].2, 0);
    assert_ne!(am_pos[1].3, 0);
}
