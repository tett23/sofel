//! Integration tests for root ADR 0489 (I1..I2):
//! - I1: `ShapedBuffer` (`shape_soa` / `shape_with_extents_mut_soa`) matches
//!   `GlyphBuffer` (`shape` / `shape_with_extents_mut`) bit-for-bit across
//!   empty, LTR, RTL (with unsafe/tatweel flags), and TTB (with extents) runs,
//!   and returns `None` for out-of-bounds indexed accessors.
//! - I2: `ShapedBuffer::into_unicode` returns an empty `UnicodeBuffer` that
//!   preserves all buffer settings, clears context/random_state, and yields
//!   identical shaping results on subsequent reuse.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::read::GlyphId;
use sofel_font::{Font, GlyphExtents};
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, GlyphBuffer, GlyphInfo, GlyphPosition,
    ResolvedProperties, Scale, Script, ShapePlan, ShapedBuffer, UnicodeBuffer, shape, shape_soa,
    shape_with_extents_mut, shape_with_extents_mut_soa,
};
use support::build::Buf;

fn assert_equivalent(gb: &GlyphBuffer, sb: &ShapedBuffer) {
    assert_eq!(sb.len(), gb.len());
    assert_eq!(sb.is_empty(), gb.is_empty());
    assert_eq!(sb.direction(), gb.direction());

    let infos = gb.glyph_infos();
    let positions = gb.glyph_positions();
    assert_eq!(sb.glyph_ids().len(), infos.len());
    assert_eq!(sb.clusters().len(), infos.len());

    let flags: Vec<_> = sb.flags_iter().collect();
    let sb_positions: Vec<_> = sb.positions_iter().collect();
    assert_eq!(flags.len(), infos.len());
    assert_eq!(sb_positions.len(), positions.len());

    for idx in 0..infos.len() {
        let expected_info: GlyphInfo = infos[idx];
        let expected_pos: GlyphPosition = positions[idx];

        assert_eq!(sb.glyph_ids()[idx], expected_info.glyph);
        assert_eq!(sb.clusters()[idx], expected_info.cluster);
        assert_eq!(flags[idx], expected_info.flags);
        assert_eq!(sb.glyph_flags(idx), Some(expected_info.flags));
        assert_eq!(sb.glyph_info(idx), Some(expected_info));
        assert_eq!(sb_positions[idx], expected_pos);
        assert_eq!(sb.position(idx), Some(expected_pos));
    }

    assert_eq!(sb.glyph_flags(infos.len()), None);
    assert_eq!(sb.glyph_info(infos.len()), None);
    assert_eq!(sb.position(infos.len()), None);
    assert_eq!(sb.glyph_flags(usize::MAX), None);
    assert_eq!(sb.glyph_info(usize::MAX), None);
    assert_eq!(sb.position(usize::MAX), None);
}

fn fake_box(glyph: GlyphId) -> Option<GlyphExtents> {
    match glyph.0 {
        1 => Some(GlyphExtents {
            x_bearing: 20,
            y_bearing: 700,
            width: 560,
            height: -700,
        }),
        2 => Some(GlyphExtents {
            x_bearing: 40,
            y_bearing: 650,
            width: 480,
            height: -600,
        }),
        3 => Some(GlyphExtents {
            x_bearing: -150,
            y_bearing: 720,
            width: 120,
            height: -100,
        }),
        _ => None,
    }
}

fn make_buf(text: &str, flags: BufferFlags) -> UnicodeBuffer {
    let mut b = UnicodeBuffer::new();
    b.set_flags(flags);
    b.push_utf8(text.as_bytes(), 0, None);
    b
}

#[test]
fn adr0489_i1_shaped_buffer_matches_glyph_buffer_across_directions_and_flags() {
    let cmap = [
        (0x61, 1u16),
        (0x62, 2),
        (0x0301, 3),
        (0x0628, 4),
        (0x062A, 5),
        (0x6F22, 6),
    ];
    let hadv = [500u16, 600, 560, 0, 520, 480, 1000];
    let gsub = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(1, &[(&[2], 6)])],
        )],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -40)])],
    );
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 3), (4, 1), (5, 1), (6, 2)]);
    let vmtx = Buf::new()
        .u16(1000)
        .i16(880)
        .u16(1000)
        .i16(880)
        .u16(1000)
        .i16(880)
        .u16(1000)
        .i16(880)
        .u16(1000)
        .i16(880)
        .u16(1000)
        .i16(880)
        .u16(1000)
        .i16(880)
        .done();
    let vhea = Buf::new()
        .u32(0x0001_0000)
        .i16(500)
        .i16(-500)
        .i16(0)
        .i16(1000)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(1)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(0)
        .u16(7)
        .done();

    // 1) Empty + LTR + GPOS/GSUB + fallback mark positioning.
    let ot_bytes = support::font(
        7,
        &cmap,
        &hadv,
        vec![(b"GDEF", gdef), (b"GPOS", gpos), (b"GSUB", gsub)],
    );
    let ot_font = Font::for_shaping(&ot_bytes, 0).unwrap();
    let ot_scale = Scale::unscaled(&ot_font);
    let ltr_plan = ShapePlan::new(
        ot_font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let gb_empty = shape(
        ot_font.default_instance(),
        &ot_scale,
        &ltr_plan,
        make_buf("", BufferFlags::DEFAULT),
    );
    let sb_empty = shape_soa(
        ot_font.default_instance(),
        &ot_scale,
        &ltr_plan,
        make_buf("", BufferFlags::DEFAULT),
    );
    assert!(sb_empty.is_empty());
    assert_equivalent(&gb_empty, &sb_empty);

    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT.union(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL),
    ] {
        let gb = shape(
            ot_font.default_instance(),
            &ot_scale,
            &ltr_plan,
            make_buf("aba\u{0301}b", flags),
        );
        let sb = shape_soa(
            ot_font.default_instance(),
            &ot_scale,
            &ltr_plan,
            make_buf("aba\u{0301}b", flags),
        );
        assert_equivalent(&gb, &sb);
    }

    // 2) RTL with Arabic + PRODUCE_UNSAFE_TO_CONCAT | PRODUCE_SAFE_TO_INSERT_TATWEEL.
    let rtl_plan = ShapePlan::new(
        ot_font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Arab"),
            language: None,
            direction: Direction::Rtl,
        },
        &[],
    );
    let rtl_flags =
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT.union(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL);
    let gb_rtl = shape(
        ot_font.default_instance(),
        &ot_scale,
        &rtl_plan,
        make_buf("\u{0628}\u{062A}", rtl_flags),
    );
    let sb_rtl = shape_soa(
        ot_font.default_instance(),
        &ot_scale,
        &rtl_plan,
        make_buf("\u{0628}\u{062A}", rtl_flags),
    );
    assert_equivalent(&gb_rtl, &sb_rtl);

    // 3) TTB with extents callback and fallback mark positioning (no GPOS).
    let no_gpos_bytes = support::font(7, &cmap, &hadv, vec![(b"vhea", vhea), (b"vmtx", vmtx)]);
    let no_gpos_font = Font::for_shaping(&no_gpos_bytes, 0).unwrap();
    let no_gpos_scale = Scale::unscaled(&no_gpos_font);
    let ttb_plan = ShapePlan::new(
        no_gpos_font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Hani"),
            language: None,
            direction: Direction::Ttb,
        },
        &[],
    );
    let mut f_gb = |g| fake_box(g);
    let mut f_sb = |g| fake_box(g);
    let gb_ttb = shape_with_extents_mut(
        no_gpos_font.default_instance(),
        &no_gpos_scale,
        &ttb_plan,
        make_buf("a\u{0301}\u{6F22}", BufferFlags::DEFAULT),
        &mut f_gb,
    );
    let sb_ttb = shape_with_extents_mut_soa(
        no_gpos_font.default_instance(),
        &no_gpos_scale,
        &ttb_plan,
        make_buf("a\u{0301}\u{6F22}", BufferFlags::DEFAULT),
        &mut f_sb,
    );
    assert_equivalent(&gb_ttb, &sb_ttb);

    // 4) ASCII fast path (no GSUB/GPOS, default LTR).
    let fast_plan = ShapePlan::new(
        no_gpos_font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let gb_fast = shape(
        no_gpos_font.default_instance(),
        &no_gpos_scale,
        &fast_plan,
        make_buf("abba", BufferFlags::DEFAULT),
    );
    let sb_fast = shape_soa(
        no_gpos_font.default_instance(),
        &no_gpos_scale,
        &fast_plan,
        make_buf("abba", BufferFlags::DEFAULT),
    );
    assert_equivalent(&gb_fast, &sb_fast);
}

#[test]
fn adr0489_i2_shaped_buffer_into_unicode_preserves_settings_and_reuses_cleanly() {
    let cmap = [(0x61, 1u16), (0x62, 2), (0x0301, 3)];
    let hadv = [500u16, 600, 560, 0];
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -40)])],
    );
    let bytes = support::font(4, &cmap, &hadv, vec![(b"GPOS", gpos)]);
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(
        font.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );

    let flags = BufferFlags::BOT
        .union(BufferFlags::EOT)
        .union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    let mut u = UnicodeBuffer::new();
    u.set_flags(flags);
    u.set_cluster_level(ClusterLevel::Characters);
    u.set_replacement_codepoint(0x25A1);
    u.set_invisible_glyph(7);
    u.set_not_found_glyph(8);
    u.set_not_found_variation_selector_glyph(Some(9));
    u.set_random_state(42);
    u.push_utf8("xa\u{0301}by".as_bytes(), 1, Some(3));
    assert!(!u.pre_context().is_empty());
    assert!(!u.post_context().is_empty());

    let shaped1 = shape_soa(font.default_instance(), &scale, &plan, u);
    let mut reused = shaped1.into_unicode();

    assert!(reused.is_empty());
    assert_eq!(reused.len(), 0);
    assert!(reused.pre_context().is_empty());
    assert!(reused.post_context().is_empty());
    assert_eq!(reused.flags(), flags);
    assert_eq!(reused.cluster_level(), ClusterLevel::Characters);
    assert_eq!(reused.replacement_codepoint(), 0x25A1);
    assert_eq!(reused.invisible_glyph(), 7);
    assert_eq!(reused.not_found_glyph(), 8);
    assert_eq!(reused.not_found_variation_selector_glyph(), Some(9));
    assert_eq!(reused.random_state(), 1);

    reused.push_utf8(b"ab", 0, None);
    let sb_reused = shape_soa(font.default_instance(), &scale, &plan, reused);

    let mut fresh = UnicodeBuffer::new();
    fresh.set_flags(flags);
    fresh.set_cluster_level(ClusterLevel::Characters);
    fresh.set_replacement_codepoint(0x25A1);
    fresh.set_invisible_glyph(7);
    fresh.set_not_found_glyph(8);
    fresh.set_not_found_variation_selector_glyph(Some(9));
    fresh.push_utf8(b"ab", 0, None);
    let gb_fresh = shape(font.default_instance(), &scale, &plan, fresh);

    assert_equivalent(&gb_fresh, &sb_reused);
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<sofel_shape::ShapedBuffer>();
}
