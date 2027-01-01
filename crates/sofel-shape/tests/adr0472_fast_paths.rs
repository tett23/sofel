//! Integration tests for ADR 0472:
//! - I1: Warm `GPOS` `len <= 1` skip (`gpos_len1_known` / `gpos_len1_possible`) handles
//!   `len == 0/1/2`, lookup types `2/3/4/6/9` (including Extension `9` wrapping `1/2`),
//!   lookup indices `>= 64`, `PRODUCE_UNSAFE_TO_CONCAT`, and font-swap invalidation.
//! - I2: `tables_synced` caches `sync_tables`/`sync_gdef_key`/`set_glyph_class` and invalidates
//!   across lazy->lazy and lazy->eager font swaps and short-warm `GSUB`.
//! - I3: `Utf8::add_context` and `Buffer::add_utf` single-chunk fast path match normal
//!   decoding across `room == 0`, `item_len == 0`, `item_len < room`, `item_len == room`,
//!   `item_offset > 0`, and multi-byte/ill-formed UTF-8 context boundaries.
//! - I4: Fused `substitute_pre_short_cached` and `normalize_short_cached` match
//!   `ShapePlan::with_eager_lookups()` across non-ASCII `Default` (with/without GDEF,
//!   range user features, partial decomposition `done < len`, and `HAS_CGJ`) and `Arabic`.
//! - I5/I6: Direct `lc.subtables` lookup (`list`/`only`) and `props == 0 && !has_di`
//!   neighbor fast paths (`!deep` single-neighbor, dual-neighbor, `DEEP`, `ZWNJ`, edges)
//!   match `ShapePlan::with_eager_lookups()`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "support/chain.rs"]
mod chain;
mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, Feature, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer,
    shape,
};
use support::build::Buf;

type Out = Vec<(u32, u32, u32, i32, i32, i32, i32)>;

fn collect_out(g: &sofel_shape::GlyphBuffer) -> Out {
    g.glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| {
            (
                i.glyph,
                i.cluster,
                i.flags.0,
                p.x_advance,
                p.y_advance,
                p.x_offset,
                p.y_offset,
            )
        })
        .collect()
}

fn shape_with_plan(bytes: &[u8], plan: &ShapePlan<'_>, buf: UnicodeBuffer) -> (Out, UnicodeBuffer) {
    let font = Font::for_shaping(bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let g = shape(font.default_instance(), &scale, plan, buf);
    let out = collect_out(&g);
    (out, g.into_unicode())
}

fn shape_eager_utf8(
    bytes: &[u8],
    props: ResolvedProperties,
    features: &[Feature],
    flags: BufferFlags,
    text: &str,
    offset: usize,
    len: Option<usize>,
) -> Out {
    let font = Font::for_shaping(bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(font.default_instance(), props, features).with_eager_lookups();
    let mut buf = UnicodeBuffer::new();
    buf.set_flags(flags);
    buf.push_utf8(text.as_bytes(), offset, len);
    let g = shape(font.default_instance(), &scale, &plan, buf);
    collect_out(&g)
}

fn ext_subtable(inner_type: u16, inner_sub: &[u8]) -> Vec<u8> {
    Buf::new()
        .u16(1)
        .u16(inner_type)
        .u32(8)
        .bytes(inner_sub)
        .done()
}

fn cursive_pos(records: &[(u16, i16, i16, i16, i16)]) -> Vec<u8> {
    let cov = support::coverage(&records.iter().map(|r| r.0).collect::<Vec<_>>());
    let cov_off = 6 + 4 * records.len();
    let body_off = cov_off + cov.len();
    let mut b = Buf::new()
        .u16(1)
        .u16(cov_off as u16)
        .u16(records.len() as u16);
    let mut anchors = Vec::new();
    for &(_, ex, ey, xx, xy) in records {
        let eo = body_off + anchors.len();
        anchors.extend_from_slice(&Buf::new().u16(1).i16(ex).i16(ey).done());
        let xo = body_off + anchors.len();
        anchors.extend_from_slice(&Buf::new().u16(1).i16(xx).i16(xy).done());
        b = b.u16(eo as u16).u16(xo as u16);
    }
    b.bytes(&cov).bytes(&anchors).done()
}

#[test]
fn adr0472_i1_gpos_len01_skip_types_extension_overflow_and_unsafe_flags() {
    let cmap = [(b'a' as u32, 1), (b'b' as u32, 2), (0x0301, 3)];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 3)]);

    // Font A: only Pair(2), Cursive(3), MarkBase(4), MarkMark(6), plus Extension(9)->Pair(2).
    let pair = support::pair_pos(1, 2, -40);
    let curs = cursive_pos(&[(1, 0, 0, 400, 0), (2, 100, 0, 450, 0)]);
    let mark_base = support::mark_base(&[(3, 0, 100)], &[(1, 250, 500)]);
    let mark_mark = support::mark_base(&[(3, 0, 80)], &[(3, 0, 200)]);
    let ext_pair = ext_subtable(2, &pair);
    let gpos_pair_only = support::simple_layout(
        &[b"kern", b"curs", b"mark", b"mkmk", b"kern"],
        vec![
            support::lookup(2, 0, vec![pair.clone()]),
            support::lookup(3, 0, vec![curs]),
            support::lookup(4, 0, vec![mark_base]),
            support::lookup(6, 0, vec![mark_mark]),
            support::lookup(9, 0, vec![ext_pair]),
        ],
    );
    let font_a_bytes = support::font(
        5,
        &cmap,
        &[500, 500, 500, 0, 500],
        vec![(b"GDEF", gdef.clone()), (b"GPOS", gpos_pair_only)],
    );

    // Font B: SinglePos(1), Context(7)->SinglePos, ChainContext(8)->SinglePos, Extension(9)->SinglePos.
    let single = support::single_pos(&[1], 15, 25);
    let single_ctx_target = support::single_pos(&[2], 7, 13);
    let ctx1 = chain::context_glyphs(
        &[2],
        &[chain::rule_set(&[Some(chain::simple_rule(&[], &[(0, 1)]))])],
        &[Some(0)],
    );
    let chain1 = chain::context_glyphs(
        &[1],
        &[chain::rule_set(&[Some(chain::chain_rule(
            &[],
            &[],
            &[],
            &[(0, 1)],
        ))])],
        &[Some(0)],
    );
    let ext_single = ext_subtable(1, &single);
    let gpos_single = support::simple_layout(
        &[b"kern", b"kern", b"kern"],
        vec![
            support::lookup(7, 0, vec![ctx1]),
            support::lookup(1, 0, vec![single_ctx_target]),
            support::lookup(9, 0, vec![ext_single]),
        ],
    );
    let font_b_bytes = support::font(
        5,
        &cmap,
        &[500, 500, 500, 0, 500],
        vec![(b"GDEF", gdef.clone()), (b"GPOS", gpos_single)],
    );

    // Font C: ChainContext(8) at index 0 invoking SinglePos at index 1.
    let gpos_chain = support::simple_layout(
        &[b"kern", b"kern"],
        vec![
            support::lookup(8, 0, vec![chain1]),
            support::lookup(1, 0, vec![single.clone()]),
        ],
    );
    let font_c_bytes = support::font(
        5,
        &cmap,
        &[500, 500, 500, 0, 500],
        vec![(b"GDEF", gdef.clone()), (b"GPOS", gpos_chain)],
    );

    // Font D: 66 lookups (>= 64 conservative fallback) with SinglePos at index 65.
    let mut lookups_66 = Vec::new();
    let mut feat_indices = Vec::new();
    for i in 0..65 {
        lookups_66.push(support::lookup(2, 0, vec![pair.clone()]));
        feat_indices.push(i as u16);
    }
    lookups_66.push(support::lookup(1, 0, vec![single]));
    feat_indices.push(65);
    let gpos_66 = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0])])],
        &[(b"kern", feat_indices)],
        &lookups_66,
    );
    let font_d_bytes = support::font(
        5,
        &cmap,
        &[500, 500, 500, 0, 500],
        vec![(b"GDEF", gdef), (b"GPOS", gpos_66)],
    );

    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let warmup_text = "abababababababababababababababababababababababababababababababab";

    let mut buf = UnicodeBuffer::new();
    let fa = Font::for_shaping(&font_a_bytes, 0).unwrap();
    let plan_a = ShapePlan::new(fa.default_instance(), props.clone(), &[]);
    buf.push_utf8(warmup_text.as_bytes(), 0, None);
    buf = shape_with_plan(&font_a_bytes, &plan_a, buf).1;

    // Warm len == 0, len == 1, len == 2 across Font A, B, C, D on reused buffer.
    for (label, bytes) in [
        ("A_pair_only", &font_a_bytes),
        ("B_ext_and_ctx", &font_b_bytes),
        ("C_chain_ctx", &font_c_bytes),
        ("D_idx_ge_64", &font_d_bytes),
    ] {
        let f = Font::for_shaping(bytes, 0).unwrap();
        let lazy_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]);
        for &flags in &[BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
            for &text in &["", "a", "b", "ab", "a\u{0301}"] {
                buf.set_flags(flags);
                buf.push_utf8(text.as_bytes(), 0, None);
                let (actual, next_buf) = shape_with_plan(bytes, &lazy_plan, buf);
                buf = next_buf;
                let expected = shape_eager_utf8(bytes, props.clone(), &[], flags, text, 0, None);
                assert_eq!(actual, expected, "{label} flags={flags:?} text={text:?}");
            }
        }
    }
}

#[test]
fn adr0472_i2_tables_synced_swap_and_short_warm_gsub() {
    let cmap = [(b'a' as u32, 1), (b'b' as u32, 2), (0x0301, 3)];
    // Font 1: GDEF classifies gid 1 as Base (1), gid 3 as Mark (3); GSUB ligature 1+3 -> 4.
    let gdef1 = support::gdef(&[(1, 1), (2, 1), (3, 3), (4, 1)]);
    let gsub1 = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(1, &[(&[3], 4)])],
        )],
    );
    let gpos1 = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            1,
            0,
            vec![support::single_pos(&[4], 10, 20)],
        )],
    );
    let font1_bytes = support::font(
        6,
        &cmap,
        &[500, 500, 500, 0, 550, 500],
        vec![(b"GDEF", gdef1), (b"GSUB", gsub1), (b"GPOS", gpos1)],
    );

    // Font 2: Different GDEF (gid 2 as Mark=3, gid 3 as Base=1) and different GSUB (1+2 -> 5).
    let gdef2 = support::gdef(&[(1, 1), (2, 3), (3, 1), (5, 2)]);
    let gsub2 = support::simple_layout(
        &[b"liga", b"calt"],
        vec![
            support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 5)])]),
            support::lookup(1, 0x0008, vec![support::single_subst(&[(5, 1)])]),
        ],
    );
    let font2_bytes = support::font(
        6,
        &cmap,
        &[500, 500, 500, 0, 550, 600],
        vec![(b"GDEF", gdef2), (b"GSUB", gsub2)],
    );

    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let f1 = Font::for_shaping(&font1_bytes, 0).unwrap();
    let f2 = Font::for_shaping(&font2_bytes, 0).unwrap();
    let p1_lazy = ShapePlan::new(f1.default_instance(), props.clone(), &[]);
    let p2_lazy = ShapePlan::new(f2.default_instance(), props.clone(), &[]);
    let p2_eager = ShapePlan::new(f2.default_instance(), props.clone(), &[]).with_eager_lookups();

    let warmup = "abababababababababababababababababababababababababababababababab";
    let mut buf = UnicodeBuffer::new();
    buf.push_utf8(warmup.as_bytes(), 0, None);
    buf = shape_with_plan(&font1_bytes, &p1_lazy, buf).1;

    // Warm short-run GSUB on Font 1 (tables_synced = true).
    buf.push_utf8("a\u{0301}b".as_bytes(), 0, None);
    let (out1, next_buf) = shape_with_plan(&font1_bytes, &p1_lazy, buf);
    buf = next_buf;
    assert_eq!(
        out1,
        shape_eager_utf8(
            &font1_bytes,
            props.clone(),
            &[],
            BufferFlags::DEFAULT,
            "a\u{0301}b",
            0,
            None
        )
    );

    // Swap to Font 2 with eager plan directly (bypasses `ensure_buffer_lazy_cache`, tests `set_glyph_class`).
    buf.push_utf8("ab".as_bytes(), 0, None);
    let (out2_eager_on_warm, next_buf) = shape_with_plan(&font2_bytes, &p2_eager, buf);
    buf = next_buf;
    assert_eq!(
        out2_eager_on_warm,
        shape_eager_utf8(
            &font2_bytes,
            props.clone(),
            &[],
            BufferFlags::DEFAULT,
            "ab",
            0,
            None
        )
    );

    // Swap back to Font 1 lazy, then Font 2 lazy.
    buf.push_utf8("a\u{0301}b".as_bytes(), 0, None);
    let (out1b, next_buf) = shape_with_plan(&font1_bytes, &p1_lazy, buf);
    buf = next_buf;
    assert_eq!(out1b, out1);

    buf.push_utf8("ab".as_bytes(), 0, None);
    let (out2_lazy, _) = shape_with_plan(&font2_bytes, &p2_lazy, buf);
    assert_eq!(
        out2_lazy,
        shape_eager_utf8(
            &font2_bytes,
            props,
            &[],
            BufferFlags::DEFAULT,
            "ab",
            0,
            None
        )
    );
}

#[test]
fn adr0472_i3_utf8_add_context_and_add_utf_boundaries() {
    let cmap = [
        (b'a' as u32, 1),
        (b'b' as u32, 2),
        (0x3042, 3),  // あ (3-byte UTF-8)
        (0x1F600, 4), // 😀 (4-byte UTF-8)
        (0xFFFD, 5),
    ];
    // Contextual GSUB looking ahead for `あ` (3) or `😀` (4) in context[1] or buffer.
    let chain_sub = chain::context_glyphs(
        &[1],
        &[chain::rule_set(&[Some(chain::chain_rule(
            &[],
            &[],
            &[3],
            &[(0, 1)],
        ))])],
        &[Some(0)],
    );
    let gsub = support::simple_layout(
        &[b"calt", b"calt"],
        vec![
            support::lookup(6, 0, vec![chain_sub]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 2)])]),
        ],
    );
    let bytes = support::font(6, &cmap, &[500; 6], vec![(b"GSUB", gsub)]);
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);

    // 1. Fresh buffer (`room == 0`): empty, 1 byte, exact boundary, > 32 bytes.
    for &(text, off, len) in &[
        ("", 0, None),
        ("a", 0, None),
        ("abあ😀", 0, Some(0)),
        ("abあ😀a", 1, Some(1)),
        ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 0, None), // 31 == room-1
        ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 0, None), // 32 == room
        ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", 0, None),
    ] {
        let mut buf = UnicodeBuffer::new();
        buf.push_utf8(text.as_bytes(), off, len);
        let (actual, _) = shape_with_plan(&bytes, &plan, buf);
        let expected = shape_eager_utf8(
            &bytes,
            props.clone(),
            &[],
            BufferFlags::DEFAULT,
            text,
            off,
            len,
        );
        assert_eq!(actual, expected, "cold text={text:?} off={off} len={len:?}");
    }

    // 2. Reused warm buffer (`room > 0`): hits fast path (`item_len < room`) and fallback (`item_len >= room`),
    // plus multi-byte & ill-formed UTF-8 in trailing `context[1]`.
    let mut buf = UnicodeBuffer::new();
    buf.push_utf8("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".as_bytes(), 0, None);
    buf = shape_with_plan(&bytes, &plan, buf).1;

    let mut bad_ctx = Vec::from(&b"a"[..]);
    bad_ctx.extend_from_slice(&[0xE3, 0x81, 0x82, 0x80, 0xF0, 0x9F, 0x98, 0x80, 0xE3, 0x81]);
    let samples: &[(&[u8], usize, Option<usize>)] = &[
        (b"", 0, None),
        (b"a\xe3\x81\x82", 0, Some(0)),
        (b"a\xe3\x81\x82", 0, Some(1)),
        (&bad_ctx, 0, Some(1)),
        (b"ab\xe3\x81\x82\xf0\x9f\x98\x80", 0, None),
        (b"ab\xe3\x81\x82\xf0\x9f\x98\x80", 1, Some(1)),
        (&[b'a'; 128], 0, None),
    ];
    for &(raw, off, len) in samples {
        buf.push_utf8(raw, off, len);
        let (actual, next_buf) = shape_with_plan(&bytes, &plan, buf);
        buf = next_buf;

        let eager_plan =
            ShapePlan::new(font.default_instance(), props.clone(), &[]).with_eager_lookups();
        let mut eb = UnicodeBuffer::new();
        eb.push_utf8(raw, off, len);
        let (expected, _) = shape_with_plan(&bytes, &eager_plan, eb);
        assert_eq!(
            actual,
            expected,
            "warm raw len={} off={off} len={len:?}",
            raw.len()
        );
    }
}

#[test]
fn adr0472_i4_short_cached_normalize_and_fused_substitute_pre() {
    // Non-ASCII Default (`あ`, `é`, `e` + U+0301, CGJ U+034F) and Arabic (`ب`).
    // Notice `é` (0x00E9) is intentionally omitted from cmap so `done < len` triggers NFD decomposition to `e` + U+0301!
    let cmap = [
        (b'e' as u32, 1),
        (0x0301, 2),
        (0x3042, 3), // あ (non-ASCII!)
        (0x034F, 4), // CGJ
        (0x0628, 5), // ب (Arabic)
    ];
    let gdef = support::gdef(&[(1, 1), (2, 3), (3, 1), (4, 0), (5, 1)]);
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(&[(2, 0, 100)], &[(1, 250, 500)])],
        )],
    );
    let gsub = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            1,
            0,
            vec![support::single_subst(&[(3, 1)])],
        )],
    );
    let bytes_gdef = support::font(
        7,
        &cmap,
        &[500, 500, 0, 500, 0, 500, 500],
        vec![
            (b"GDEF", gdef),
            (b"GSUB", gsub.clone()),
            (b"GPOS", gpos.clone()),
        ],
    );
    let bytes_no_gdef = support::font(
        7,
        &cmap,
        &[500, 500, 0, 500, 0, 500, 500],
        vec![(b"GSUB", gsub), (b"GPOS", gpos)],
    );

    let default_props = ResolvedProperties {
        script: Script::from_iso15924(b"Hira"),
        language: None,
        direction: Direction::Ltr,
    };
    let arab_props = ResolvedProperties {
        script: Script::from_iso15924(b"Arab"),
        language: None,
        direction: Direction::Rtl,
    };
    let range_feats = [Feature::parse(b"-liga[0:1]").unwrap()];

    for (bytes, props, feats) in [
        (&bytes_gdef, default_props.clone(), &[][..]),
        (&bytes_gdef, default_props.clone(), &range_feats[..]),
        (&bytes_no_gdef, default_props, &[][..]),
        (&bytes_gdef, arab_props, &[][..]),
    ] {
        let f = Font::for_shaping(bytes, 0).unwrap();
        let plan = ShapePlan::new(f.default_instance(), props.clone(), feats);
        let mut buf = UnicodeBuffer::new();
        buf.push_utf8("あ".repeat(20).as_bytes(), 0, None);
        buf = shape_with_plan(bytes, &plan, buf).1;

        for &text in &[
            "ああ",                 // done == len, no CGJ, non-ASCII
            "あ\u{00E9}あ",         // done < len partial short-circuit fallback
            "e\u{0301}あ",          // HAS_CONTINUATIONS
            "あ\u{0301}\u{034F}あ", // HAS_CGJ
            "ببب",                  // Arabic setup_masks
        ] {
            buf.push_utf8(text.as_bytes(), 0, None);
            let (actual, next_buf) = shape_with_plan(bytes, &plan, buf);
            buf = next_buf;
            let expected = shape_eager_utf8(
                bytes,
                props.clone(),
                feats,
                BufferFlags::DEFAULT,
                text,
                0,
                None,
            );
            assert_eq!(actual, expected, "text={text:?} feats={}", feats.len());
        }
    }
}

#[test]
fn adr0472_i5_i6_lazy_subtables_direct_and_props0_neighbor_fast_paths() {
    let cmap = [
        (b'a' as u32, 1),
        (b'b' as u32, 2),
        (b'c' as u32, 3),
        (b'd' as u32, 4),
        (b'e' as u32, 5),
        (0x200C, 6), // ZWNJ (default ignorable)
    ];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 1), (5, 1), (6, 3)]);

    // Multi-subtable contextual lookup (`list.is_some()`, `only.is_some()`, `props == 0`):
    // - Subtable 0: rule matching `a` followed by `b` (`SIDE_NEXT0`) -> apply SingleSubst(a->d)
    // - Subtable 1: rule matching `c` preceded by `b` (`SIDE_PREV0`) -> apply SingleSubst(c->e)
    // - Plus a `DEEP` rule set (> 16 rules) with `SIDE_NEXT1` and `SIDE_PREV1`.
    let sub_next0 = chain::context_glyphs(
        &[1],
        &[chain::rule_set(&[Some(chain::chain_rule(
            &[],
            &[],
            &[2],
            &[(0, 1)],
        ))])],
        &[Some(0)],
    );
    let sub_prev0 = chain::context_glyphs(
        &[3],
        &[chain::rule_set(&[Some(chain::chain_rule(
            &[2],
            &[],
            &[],
            &[(0, 2)],
        ))])],
        &[Some(0)],
    );
    let mut deep_rules = Vec::new();
    for g in 10u16..28 {
        deep_rules.push(Some(chain::chain_rule(&[2, 1], &[], &[3, 4], &[(0, 1)])));
        let _ = g;
    }
    deep_rules.push(Some(chain::chain_rule(&[2, 1], &[], &[2, 3], &[(0, 2)])));
    let sub_deep = chain::context_glyphs(&[4], &[chain::rule_set(&deep_rules)], &[Some(0)]);
    let sub_fmt3 = chain::context_coverages(&[&[5], &[2]], &[(0, 2)]);

    let gsub = support::simple_layout(
        &[b"calt", b"calt", b"calt", b"calt"],
        vec![
            support::lookup(6, 0, vec![sub_next0, sub_prev0, sub_deep]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 4)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(3, 5), (4, 5), (5, 2)])]),
            support::lookup(5, 0, vec![sub_fmt3]),
        ],
    );
    let bytes = support::font(8, &cmap, &[500; 8], vec![(b"GDEF", gdef), (b"GSUB", gsub)]);
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);

    let mut buf = UnicodeBuffer::new();
    buf.push_utf8(
        "abababababababababababababababababababababababababababababababab".as_bytes(),
        0,
        None,
    );
    buf = shape_with_plan(&bytes, &plan, buf).1;

    for &text in &[
        "a",
        "c",
        "ab",
        "bc",
        "abc",
        "a\u{200C}b",
        "b\u{200C}c",
        "abdbc",
        "abd\u{200C}bc",
        "aeb",
        "dcba",
    ] {
        buf.push_utf8(text.as_bytes(), 0, None);
        let (actual, next_buf) = shape_with_plan(&bytes, &plan, buf);
        buf = next_buf;
        let expected = shape_eager_utf8(
            &bytes,
            props.clone(),
            &[],
            BufferFlags::DEFAULT,
            text,
            0,
            None,
        );
        assert_eq!(actual, expected, "text={text:?}");
    }
}
