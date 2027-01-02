//! Parity tests for root ADR 0498 I1 (`ChainContext` fmt 3 raw prefilter), I3 (`load_column`), and I4 (`apply_packed_chain_units` / `word_and4`).

#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_sign_loss
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    unsafe_to_break: bool,
    unsafe_to_concat: bool,
    x_adv: i32,
    x_off: i32,
}

fn collect_shaped_with_flags(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    flags: BufferFlags,
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(flags);
    buf.set_cluster_level(ClusterLevel::MonotoneGraphemes);
    for &(cp, cluster) in chars {
        buf.push(cp, cluster);
    }
    let out = shape(inst, &scale, plan, buf);
    let glyphs = out
        .glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(i, p)| ShapedGlyph {
            glyph: i.glyph,
            cluster: i.cluster,
            unsafe_to_break: i.flags.contains(GlyphFlags::UNSAFE_TO_BREAK),
            unsafe_to_concat: i.flags.contains(GlyphFlags::UNSAFE_TO_CONCAT),
            x_adv: p.x_advance,
            x_off: p.x_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

fn collect_shaped(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    collect_shaped_with_flags(font, plan, chars, BufferFlags::DEFAULT, reuse)
}

#[test]
fn adr0498_i1_cold_chain_fmt3_end_to_end_unsafe_to_concat_parity() {
    // End-to-end cold GSUB + GPOS ChainContext fmt 3 test with invalid, length-exceeded,
    // prefilter-pruned (before parse), fmt-3 Coverage fallback, and surviving subtables,
    // verifying exact parity with and without PRODUCE_UNSAFE_TO_CONCAT against eager lookups.
    let cov12 = support::coverage(&[12]);
    // Coverage format 3 for glyph 13.
    let cov13_fmt3 = Buf::new().u16(3).u8(0).u16(1).u8(0).u16(13).done();

    // Helper for fmt 3 subtable: header = 16 bytes for bt=1,in=1,la=1,rec=1.
    let build_fmt3 = |bt: u16, inp: &[u16], la: &[u8], rec: Option<(u16, u16)>| -> Vec<u8> {
        let mut hdr = Buf::new()
            .u16(3)
            .u16(1)
            .u16(0) // bt placeholder
            .u16(inp.len() as u16);
        for _ in inp {
            hdr = hdr.u16(0);
        }
        hdr = hdr.u16(1).u16(0); // la placeholder
        if let Some((seq, lid)) = rec {
            hdr = hdr.u16(1).u16(seq).u16(lid);
        } else {
            hdr = hdr.u16(0);
        }
        let mut out = hdr.done();
        let bt_off = out.len() as u16;
        out.extend_from_slice(&support::coverage(&[bt]));
        let mut in_offs = Vec::new();
        for &g in inp {
            in_offs.push(out.len() as u16);
            out.extend_from_slice(&support::coverage(&[g]));
        }
        let la_off = out.len() as u16;
        out.extend_from_slice(la);
        out[4..6].copy_from_slice(&bt_off.to_be_bytes());
        for (i, off) in in_offs.iter().enumerate() {
            let at = 8 + i * 2;
            out[at..at + 2].copy_from_slice(&off.to_be_bytes());
        }
        let la_at = 8 + inp.len() * 2 + 2;
        out[la_at..la_at + 2].copy_from_slice(&la_off.to_be_bytes());
        out
    };

    let exceeds_len = build_fmt3(10, &[11, 12, 10, 11, 12], &cov12, None);
    let prefilter_pruned = build_fmt3(10, &[11], &cov12, Some((0, 0))); // la=12 misses [10,11,13]
    let surviving_fmt3_cov = build_fmt3(10, &[11], &cov13_fmt3, Some((0, 0)));

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(11, 14)])]),
            support::lookup(
                6,
                0,
                vec![
                    exceeds_len.clone(),
                    prefilter_pruned.clone(),
                    surviving_fmt3_cov,
                ],
            ),
        ],
    );
    let gpos_surviving = build_fmt3(10, &[14], &cov13_fmt3, Some((0, 0)));
    let single_pos = support::single_pos(&[14], 0, 123);
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![1])],
        &[
            support::lookup(1, 0, vec![single_pos]),
            support::lookup(8, 0, vec![exceeds_len, prefilter_pruned, gpos_surviving]),
        ],
    );
    let bytes = support::font(
        16,
        &[(0x0041, 10), (0x0042, 11), (0x0043, 12), (0x0044, 13)],
        &[500; 16],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy_plan = ShapePlan::new(font.default_instance(), props, &[]);
    let eager_plan = lazy_plan.clone().with_eager_lookups();
    let chars = &[(0x0041, 0), (0x0042, 1), (0x0044, 2)];
    for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        let (l, _) = collect_shaped_with_flags(&font, &lazy_plan, chars, flags, None);
        let (e, _) = collect_shaped_with_flags(&font, &eager_plan, chars, flags, None);
        assert_eq!(l, e, "flags={flags:?}");
        assert_eq!(l[1].glyph, 14);
        assert_eq!(l[1].x_adv, 623);
    }
}

#[test]
fn adr0498_i3_load_column_warm_single_and_multi_word_parity() {
    // Test both words == 1 and words > 1 (> 64 lookups) across warm buffer reuse,
    // including an unmapped character (gid 0) and glyphs activating later lookups.
    for extra_lookups in [1usize, 66] {
        let mut gsub_lookups: Vec<_> = (0..extra_lookups)
            .map(|_| support::lookup(1, 0, vec![support::single_subst(&[(30, 31)])]))
            .collect();
        let target_id = gsub_lookups.len() as u16;
        gsub_lookups.push(support::lookup(
            1,
            0,
            vec![support::single_subst(&[(10, 11)])],
        ));
        let gsub = support::layout(
            &[(b"DFLT", vec![support::lang(None, &[0])])],
            &[(b"liga", vec![target_id])],
            &gsub_lookups,
        );
        let bytes = support::font(
            32,
            &[(0x0041, 10), (0x0042, 11), (0x0043, 12)],
            &[500; 32],
            vec![(b"GSUB", gsub)],
        );
        let font = Font::new(&bytes, 0).expect("font");
        let props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Latn"),
            language: None,
        };
        let lazy_plan = ShapePlan::new(font.default_instance(), props, &[]);
        let eager_plan = lazy_plan.clone().with_eager_lookups();
        let mut lazy_buf = None;
        let mut eager_buf = None;
        // Run 0..=4 warms cache then tests unknown/unmapped glyph 0x007A (gid 0).
        for run in 0..5 {
            let chars: &[(u32, u32)] = if run < 3 {
                &[(0x0041, 0), (0x0043, 1)]
            } else {
                &[(0x0041, 0), (0x007A, 1), (0x0043, 2)]
            };
            let (l, lb) = collect_shaped(&font, &lazy_plan, chars, lazy_buf.take());
            let (e, eb) = collect_shaped(&font, &eager_plan, chars, eager_buf.take());
            assert_eq!(l, e, "extra={extra_lookups} run={run}");
            lazy_buf = Some(lb);
            eager_buf = Some(eb);
        }
    }
}

#[test]
fn adr0498_i4_packed_chain_oob_before_resolve_and_wide_rules_parity() {
    // Build a ChainedSequenceContext format 2 subtable with > 64 rules (`list.long == true`)
    // where earlier rules require backtrack=2, input=2, lookahead=2 (out of bounds on 1-2 glyph
    // buffers) and a final rule (bt=0, in=1, la=0) triggers SingleSubst lookup 0 (10 -> 11).
    let cov = support::coverage(&[10]);
    // ClassDef format 1: startGlyph=10, glyphCount=3, classes=[1, 2, 1].
    let cd = Buf::new().u16(1).u16(10).u16(3).u16(1).u16(2).u16(1).done();
    // Long rule: bt=2 [1,1], in=2 [1], la=2 [1,1], rec=1 (0, 0).
    let long_rule = Buf::new()
        .u16(2)
        .u16(1)
        .u16(1)
        .u16(2)
        .u16(1)
        .u16(2)
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(0)
        .u16(0)
        .done();
    // Short rule: bt=0, in=1, la=0, rec=1 (0, 0).
    let short_rule = Buf::new().u16(0).u16(1).u16(0).u16(1).u16(0).u16(0).done();
    let rule_count = 70usize;
    let set_hdr = 2 + 2 * rule_count;
    let mut set_b = Buf::new().u16(rule_count as u16);
    let mut set_body = Vec::new();
    for i in 0..rule_count {
        set_b = set_b.u16((set_hdr + set_body.len()) as u16);
        if i + 1 < rule_count {
            set_body.extend_from_slice(&long_rule);
        } else {
            set_body.extend_from_slice(&short_rule);
        }
    }
    let mut set_bytes = set_b.done();
    set_bytes.extend_from_slice(&set_body);

    // ChainedSequenceContext format 2: fmt=2, covOff, btCdOff, inCdOff, laCdOff, setCount=2, [0, set1].
    let sub_hdr = 16usize;
    let cov_off = sub_hdr;
    let cd_off = cov_off + cov.len();
    let set_off = cd_off + cd.len();
    let mut chain_sub = Buf::new()
        .u16(2)
        .u16(cov_off as u16)
        .u16(cd_off as u16)
        .u16(cd_off as u16)
        .u16(cd_off as u16)
        .u16(2)
        .u16(0)
        .u16(set_off as u16)
        .done();
    chain_sub.extend_from_slice(&cov);
    chain_sub.extend_from_slice(&cd);
    chain_sub.extend_from_slice(&set_bytes);

    let gsub = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"calt", vec![1])],
        &[
            support::lookup(1, 0, vec![support::single_subst(&[(10, 11)])]),
            support::lookup(6, 0, vec![chain_sub]),
        ],
    );
    let bytes = support::font(
        16,
        &[(0x0041, 10), (0x0042, 11), (0x0043, 12)],
        &[500; 16],
        vec![(b"GSUB", gsub)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy_plan = ShapePlan::new(font.default_instance(), props, &[]);
    let eager_plan = lazy_plan.clone().with_eager_lookups();
    let mut lazy_buf = None;
    let mut eager_buf = None;
    for run in 0..5 {
        let chars: &[(u32, u32)] = if run % 2 == 0 {
            &[(0x0041, 0)]
        } else {
            &[(0x0041, 0), (0x0043, 1), (0x0041, 2)]
        };
        let (l, lb) = collect_shaped(&font, &lazy_plan, chars, lazy_buf.take());
        let (e, eb) = collect_shaped(&font, &eager_plan, chars, eager_buf.take());
        assert_eq!(l, e, "run={run}");
        assert_eq!(l[0].glyph, 11);
        lazy_buf = Some(lb);
        eager_buf = Some(eb);
    }
}
