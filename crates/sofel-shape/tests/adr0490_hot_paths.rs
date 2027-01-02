//! Regression and parity tests for root ADR 0490 (`apply_known_pairs::<true>`,
//! `HEBREW_SWAP` hoisted loop, `ASCII` default space fallback, and lazy
//! `iter_input_synced`).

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
    x_adv: i32,
    y_adv: i32,
    x_off: i32,
    y_off: i32,
}

fn collect_shaped(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    cl: ClusterLevel,
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(BufferFlags::DEFAULT);
    buf.set_cluster_level(cl);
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
            x_adv: p.x_advance,
            y_adv: p.y_advance,
            x_off: p.x_offset,
            y_off: p.y_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

fn str_to_chars(s: &str) -> Vec<(u32, u32)> {
    s.char_indices()
        .map(|(i, c)| (c as u32, i as u32))
        .collect()
}

fn context_pos_single_lookup(first: u16, second: u16, target_lookup: u16) -> Vec<u8> {
    // ContextPosFormat1 matching [first, second] and applying `target_lookup` at sequence index 0.
    // Rule = glyphCount(2), substCount(1), input=[second], SubstLookupRecord=(0, target_lookup).
    let cov = support::coverage(&[first]);
    let rule = Buf::new()
        .u16(2)
        .u16(1)
        .u16(second)
        .u16(0)
        .u16(target_lookup)
        .done();
    let rule_set = Buf::new().u16(1).u16(4).bytes(&rule).done();
    // Header = 8 bytes (format, covOffset, ruleSetCount, ruleSetOffset[0])
    Buf::new()
        .u16(1)
        .u16(8)
        .u16(1)
        .u16((8 + cov.len()) as u16)
        .bytes(&cov)
        .bytes(&rule_set)
        .done()
}

#[test]
fn adr0490_i1_known_pairs_ignore_marks_parity_and_unsafe_flags() {
    // 'a'->10 (base), 'b'->11 (base), 'c'->12 (base), 'd'->13 (lig),
    // U+0301 -> 14 (mark), U+0302 -> 15 (mark)
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 13),
        (0x0301, 14),
        (0x0302, 15),
    ];
    let gdef_t = support::gdef(&[(10, 1), (11, 1), (12, 1), (13, 2), (14, 3), (15, 3)]);

    // Lookup 0: PairPos with IGNORE_MARKS (0x0008), 3 subtables: (10,11)->-50, (11,12)->-30, (13,11)->-40
    let l0 = support::lookup(
        2,
        0x0008,
        vec![
            support::pair_pos(10, 11, -50),
            support::pair_pos(11, 12, -30),
            support::pair_pos(13, 11, -40),
        ],
    );
    // Lookup 1: PairPos with LookupFlag=0 (no IGNORE_MARKS), (10,14)->-10
    let l1 = support::lookup(2, 0x0000, vec![support::pair_pos(10, 14, -10)]);
    // Lookup 2: PairPos with MARK_ATTACHMENT_TYPE=1 | IGNORE_MARKS (0x0108) -> fallback path
    let l2 = support::lookup(2, 0x0108, vec![support::pair_pos(12, 10, -25)]);

    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", vec![0, 1, 2])],
        &[l0, l1, l2],
    );
    let gsub = support::layout(&[(b"DFLT", vec![support::lang(None, &[])])], &[], &[]);
    let bytes = support::font(
        20,
        &map,
        &[500; 20],
        vec![(b"GDEF", gdef_t), (b"GPOS", gpos), (b"GSUB", gsub)],
    );
    let font = Font::new(&bytes, 0).expect("valid font");

    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let warmup = [
        str_to_chars("abca\u{0301}b\u{0302}cd\u{0301}ba"),
        str_to_chars("a\u{0301}\u{0302}bc\u{0301}ad\u{0302}b"),
        str_to_chars("abababca\u{0301}b"),
    ];
    let cases = [
        ("plain", str_to_chars("abcdb")),
        ("single_mark_skip", str_to_chars("a\u{0301}bd\u{0302}bc")),
        (
            "multi_mark_skip",
            str_to_chars("a\u{0301}\u{0302}\u{0301}b\u{0301}\u{0302}c"),
        ),
        (
            "trailing_marks",
            str_to_chars("a\u{0301}\u{0302}ba\u{0301}\u{0302}"),
        ),
        ("only_marks", str_to_chars("\u{0301}\u{0302}\u{0301}")),
        ("lig_and_fallback", str_to_chars("d\u{0301}bca")),
        (
            "non_monotonic_clusters",
            vec![
                (0x61, 10),
                (0x0301, 2),
                (0x0302, 7),
                (0x62, 4),
                (0x0301, 1),
                (0x63, 9),
            ],
        ),
        (
            "same_cluster_marks",
            vec![(0x61, 5), (0x0301, 5), (0x0302, 5), (0x62, 6)],
        ),
    ];

    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        let mut warm_lazy = None;
        for w in &warmup {
            let (_, b) = collect_shaped(&font, &lazy, w, cl, warm_lazy);
            warm_lazy = Some(b);
        }
        for (name, input) in &cases {
            let (ec, _) = collect_shaped(&font, &eager, input, cl, None);
            let (lc, _) = collect_shaped(&font, &lazy, input, cl, None);
            assert_eq!(lc, ec, "cold mismatch for {cl:?} {name}");

            let (lw, next_b) = collect_shaped(&font, &lazy, input, cl, warm_lazy);
            warm_lazy = Some(next_b);
            assert_eq!(lw, ec, "warm mismatch for {cl:?} {name}");
        }
    }

    // Explicitly verify UNSAFE_TO_BREAK propagation across skipped marks (`j..=next`):
    // HarfBuzz sets UNSAFE_TO_BREAK on every glyph in `j..=next` whose cluster != min_c.
    let (span_out, _) = collect_shaped(
        &font,
        &lazy,
        &[(0x61, 10), (0x0301, 2), (0x0302, 7), (0x62, 4)],
        ClusterLevel::Characters,
        None,
    );
    assert_eq!(span_out.len(), 4);
    // Lookup 0 (`IGNORE_MARKS`) adds -50 for (10, 11), and Lookup 1 (flag=0) adds -10 for (10, 14).
    assert_eq!(span_out[0].x_adv, 440);
    assert_eq!(
        span_out
            .iter()
            .map(|g| g.unsafe_to_break)
            .collect::<Vec<_>>(),
        vec![true, false, true, true],
        "non-min_c glyphs across base..=base with skipped marks must carry UNSAFE_TO_BREAK"
    );
}

#[test]
fn adr0490_i2_hebrew_short_swap_hoisted_parity() {
    // Base + Hebrew marks so HEBREW_SWAP short path runs cleanly on `len <= 16`.
    let map: &[(u32, u16)] = &[
        (0x0020, 1), // space
        (0x05E9, 2), // shin
        (0x05B8, 3), // qamats (mcc 18)
        (0x05C1, 4), // shin dot (mcc 10)
        (0x05BD, 5), // meteg (mcc 22)
        (0x05B4, 6), // hiriq (mcc 14)
        (0x05DC, 7), // lamed
    ];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 3), (4, 3), (5, 3), (6, 3), (7, 1)]);
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(
                &[(3, 0, 0), (4, 0, 0), (5, 0, 0), (6, 0, 0)],
                &[(2, 250, 400), (7, 250, 400)],
            )],
        )],
    );
    let bytes = support::font(10, map, &[500; 10], vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::new(&bytes, 0).expect("valid hebrew font");
    let props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Some(Script::from_raw_tag(*b"Hebr")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let mut long_warm = Vec::new();
    for k in 0..32u32 {
        let base = k * 3;
        long_warm.push((0x05E9, base));
        long_warm.push((0x05B8, base + 1));
        long_warm.push((0x05C1, base + 2));
    }

    let short_cases: &[(&str, &[(u32, u32)])] = &[
        ("single_swap_eof", &[(0x05E9, 0), (0x05B8, 1), (0x05C1, 2)]),
        (
            "double_swap_in_short",
            &[
                (0x05E9, 0),
                (0x05B8, 1),
                (0x05C1, 2),
                (0x0020, 3),
                (0x05E9, 4),
                (0x05BD, 5),
                (0x05B4, 6),
            ],
        ),
        (
            "swap_then_unmapped_mid_short",
            &[
                (0x05E9, 0),
                (0x05B8, 1),
                (0x05C1, 2),
                (0x0020, 3),
                (0x05EF, 4),
            ],
        ),
        (
            "three_marks_fallback_after_swap",
            &[
                (0x05E9, 0),
                (0x05B8, 1),
                (0x05C1, 2),
                (0x05DC, 3),
                (0x05BD, 4),
                (0x05B8, 5),
                (0x05C1, 6),
            ],
        ),
    ];

    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        let (_, mut warm_buf) = collect_shaped(&font, &lazy, &long_warm, cl, None);
        for &(name, input) in short_cases {
            let (ec, _) = collect_shaped(&font, &eager, input, cl, None);
            let (lc, _) = collect_shaped(&font, &lazy, input, cl, None);
            assert_eq!(lc, ec, "cold hebrew mismatch for {cl:?} {name}");

            let (lw, next_buf) = collect_shaped(&font, &lazy, input, cl, Some(warm_buf));
            warm_buf = next_buf;
            assert_eq!(lw, ec, "warm hebrew mismatch for {cl:?} {name}");
        }
    }
}

#[test]
fn adr0490_i3_ascii_default_space_fallback_dirty_buffer_parity() {
    // Deliberately omit U+0020 space from cmap so `map_ascii_miss` triggers.
    let map = [(0x61, 1), (0x62, 2), (0x63, 3), (0x00E9, 4), (0x2003, 5)];
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -40)])],
    );
    let gsub = support::layout(&[(b"DFLT", vec![support::lang(None, &[])])], &[], &[]);
    let bytes = support::font(8, &map, &[500; 8], vec![(b"GPOS", gpos), (b"GSUB", gsub)]);
    let font = Font::new(&bytes, 0).expect("valid ascii fallback font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: None,
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    // Dirty the warm buffer first with non-ASCII chars (including U+2003 space separator
    // so unicode_props slots at indices 0..5 hold non-zero GeneralCategory / SpaceType).
    let dirty_run = str_to_chars("\u{2003}\u{00E9}\u{2003}\u{00E9}\u{2003}");
    let ascii_cases = ["a b c", "  ab  ", "ab c ", "   "];

    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
    ] {
        let (_, mut warm_buf) = collect_shaped(&font, &lazy, &dirty_run, cl, None);
        for text in ascii_cases {
            let input = str_to_chars(text);
            let (ec, _) = collect_shaped(&font, &eager, &input, cl, None);
            let (lc, _) = collect_shaped(&font, &lazy, &input, cl, None);
            assert_eq!(lc, ec, "cold ascii mismatch for {cl:?} {text:?}");

            let (lw, next_buf) = collect_shaped(&font, &lazy, &input, cl, Some(warm_buf));
            warm_buf = next_buf;
            assert_eq!(
                lw, ec,
                "warm dirty-buffer ascii mismatch for {cl:?} {text:?}"
            );
        }
    }

    // Also test via `push_utf8` (which skips `soa.wipe` on reuse) with a non-zero invisible glyph
    // so `fallback_spaces` fires and would clobber `'a'` at index 0 if `unicode_props` stayed stale.
    let inst = font.default_instance();
    let scale = Scale::unscaled(&font);
    let mut dirty = UnicodeBuffer::new();
    dirty.set_invisible_glyph(6);
    dirty.push_utf8(
        "\u{2003}\u{00E9}\u{2003}\u{00E9}\u{2003}".as_bytes(),
        0,
        None,
    );
    let mut reused = shape(inst, &scale, &lazy, dirty).into_unicode();
    reused.set_invisible_glyph(6);
    reused.push_utf8(b"a b c", 0, None);
    let got_reused = shape(inst, &scale, &lazy, reused);

    let mut fresh = UnicodeBuffer::new();
    fresh.set_invisible_glyph(6);
    fresh.push_utf8(b"a b c", 0, None);
    let got_fresh = shape(inst, &scale, &eager, fresh);
    assert_eq!(
        got_reused.glyph_positions(),
        got_fresh.glyph_positions(),
        "push_utf8 dirty-buffer ascii space fallback mismatch"
    );
    assert_eq!(got_reused.glyph_positions()[0].x_advance, 500);
}

#[test]
fn adr0490_i4_lazy_iter_input_synced_with_mark_mark_and_contextual() {
    // Lookup 0: PairPos with IGNORE_MARKS (enters apply_known_pairs without set_lookup_props)
    // Lookup 1: MarkMark (type 6, calls `find_base` which sets IGNORE_MARKS via lazy iter_input_synced)
    // Lookup 2: SinglePos (applied only via Lookup 3 ContextPos)
    // Lookup 3: ContextPos (type 7 format 1, calls `match_input` requiring `ensure_iter_input`)
    let map = [
        (0x61, 10),   // 'a' base
        (0x62, 11),   // 'b' base
        (0x0301, 12), // mark 1
        (0x0302, 13), // mark 2
    ];
    let gdef = support::gdef(&[(10, 1), (11, 1), (12, 3), (13, 3)]);
    let l0_pair = support::lookup(2, 0x0008, vec![support::pair_pos(10, 11, -35)]);
    // MarkMark format 1 has the exact same layout as MarkBase format 1.
    let l1_mkmk = support::lookup(
        6,
        0,
        vec![support::mark_base(&[(13, 10, 20)], &[(12, 50, 300)])],
    );
    let l2_single = support::lookup(1, 0, vec![support::single_pos(&[10], 0, -15)]);
    let l3_ctx = support::lookup(7, 0x0008, vec![context_pos_single_lookup(10, 11, 2)]);

    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2])])],
        &[(b"kern", vec![0]), (b"mkmk", vec![1]), (b"dist", vec![3])],
        &[l0_pair, l1_mkmk, l2_single, l3_ctx],
    );
    let gsub = support::layout(&[(b"DFLT", vec![support::lang(None, &[])])], &[], &[]);
    let bytes = support::font(
        16,
        &map,
        &[500; 16],
        vec![(b"GDEF", gdef), (b"GPOS", gpos), (b"GSUB", gsub)],
    );
    let font = Font::new(&bytes, 0).expect("valid contextual/mkmk font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let runs = [
        str_to_chars("a\u{0301}\u{0302}ba\u{0301}ba"),
        str_to_chars("ab\u{0301}\u{0302}a\u{0301}\u{0302}"),
        str_to_chars("a\u{0302}\u{0301}a\u{0301}\u{0302}b"),
    ];

    let mut warm_lazy = None;
    for r in &runs {
        let (_, b) = collect_shaped(&font, &lazy, r, ClusterLevel::MonotoneGraphemes, warm_lazy);
        warm_lazy = Some(b);
    }
    for r in &runs {
        let (ec, _) = collect_shaped(&font, &eager, r, ClusterLevel::MonotoneGraphemes, None);
        let (lc, _) = collect_shaped(&font, &lazy, r, ClusterLevel::MonotoneGraphemes, None);
        assert_eq!(lc, ec, "cold contextual/mkmk mismatch");

        let (lw, next_b) =
            collect_shaped(&font, &lazy, r, ClusterLevel::MonotoneGraphemes, warm_lazy);
        warm_lazy = Some(next_b);
        assert_eq!(lw, ec, "warm contextual/mkmk mismatch");
    }
}
