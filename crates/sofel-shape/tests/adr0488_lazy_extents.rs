//! Integration tests for root ADR 0488 (I1..I3):
//! - I1: `shape_with_extents_mut` does not invoke the `extents` callback on
//!   `Ltr + GPOS` runs or vertical `Ttb` runs with `VORG` or `vmtx + glyf`,
//!   and matches `shape_with_extents`.
//! - I2: `shape_with_extents_mut` lazily invokes `extents` when fallback mark
//!   positioning (`fallback_mark_positioning == true` with marks) or vertical
//!   origin fallback requires glyph boxes, matching `shape_with_extents`.
//! - I3: `HbScale::v_origin` / `v_origin_scaled` and `Instance::v_origin` /
//!   `scaled_v_origin` / `scaled_v_origin_with_scratch` accept `FnMut`
//!   callbacks, call them 0 times for `VORG`, and match `Fn`
//!   when boxes are required.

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
use sofel_font::{Font, GlyphExtents, GlyphScratch, HbScale};
use sofel_shape::{
    Direction, GlyphBuffer, GlyphInfo, GlyphPosition, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape_with_extents, shape_with_extents_mut,
};
use support::build::{self, Buf};

#[derive(Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    flags: u32,
    x_advance: i32,
    y_advance: i32,
    x_offset: i32,
    y_offset: i32,
}

fn snapshot(g: &GlyphBuffer) -> Vec<ShapedGlyph> {
    g.glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p): (&GlyphInfo, &GlyphPosition)| ShapedGlyph {
            glyph: i.glyph,
            cluster: i.cluster,
            flags: i.flags.0,
            x_advance: p.x_advance,
            y_advance: p.y_advance,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        })
        .collect()
}

fn simple_glyph(x_min: i16, y_min: i16, x_max: i16, y_max: i16) -> Vec<u8> {
    Buf::new()
        .i16(1)
        .i16(x_min)
        .i16(y_min)
        .i16(x_max)
        .i16(y_max)
        .u16(0)
        .u16(0)
        .u8(1)
        .u8(0)
        .u8(0)
        .done()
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

fn make_buf(text: &str) -> UnicodeBuffer {
    let mut b = UnicodeBuffer::new();
    b.push_utf8(text.as_bytes(), 0, None);
    b
}

#[test]
fn adr0488_i1_shape_with_extents_mut_skips_callback_when_unused() {
    let cmap = [(0x61, 1u16), (0x62, 2), (0x0301, 3)];
    let hadv = [500u16, 600, 560, 0];

    // 1) Ltr + GPOS: even with a combining mark, fallback mark positioning is off.
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -40)])],
    );
    let ltr_gpos_bytes = support::font(4, &cmap, &hadv, vec![(b"GPOS", gpos)]);
    let ltr_font = Font::for_shaping(&ltr_gpos_bytes, 0).unwrap();
    let ltr_scale = Scale::unscaled(&ltr_font);
    let ltr_props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let ltr_plan = ShapePlan::new(ltr_font.default_instance(), ltr_props, &[]);

    let mut calls = 0usize;
    let mut lazy_cache: Option<()> = None;
    let mut lazy_extents = |g: GlyphId| {
        calls += 1;
        lazy_cache.get_or_insert(());
        fake_box(g)
    };
    let got = shape_with_extents_mut(
        ltr_font.default_instance(),
        &ltr_scale,
        &ltr_plan,
        make_buf("aba\u{0301}"),
        &mut lazy_extents,
    );
    let eager = shape_with_extents(
        ltr_font.default_instance(),
        &ltr_scale,
        &ltr_plan,
        make_buf("aba\u{0301}"),
        &fake_box,
    );
    assert_eq!(calls, 0);
    assert!(lazy_cache.is_none());
    assert_eq!(snapshot(&got), snapshot(&eager));

    // 2) Ttb with VORG: vertical origins come directly from VORG without extents.
    let vadv = [(1000u16, 0i16), (1000, 50), (1000, 60), (1000, 0)];
    let vorg_bytes = support::font(
        4,
        &cmap,
        &hadv,
        vec![
            (b"vhea", build::hhea(4)),
            (b"vmtx", build::hmtx(&vadv, &[])),
            (b"VORG", build::vorg(1, 880, &[(1, 850), (2, 810)])),
        ],
    );
    let vorg_font = Font::for_shaping(&vorg_bytes, 0).unwrap();
    let vorg_scale = Scale::unscaled(&vorg_font);
    let ttb_props = ResolvedProperties {
        script: Script::from_iso15924(b"Hani"),
        language: None,
        direction: Direction::Ttb,
    };
    let vorg_plan = ShapePlan::new(vorg_font.default_instance(), ttb_props.clone(), &[]);

    let mut vorg_calls = 0usize;
    let mut vorg_extents = |g: GlyphId| {
        vorg_calls += 1;
        fake_box(g)
    };
    let got_vorg = shape_with_extents_mut(
        vorg_font.default_instance(),
        &vorg_scale,
        &vorg_plan,
        make_buf("ab"),
        &mut vorg_extents,
    );
    let eager_vorg = shape_with_extents(
        vorg_font.default_instance(),
        &vorg_scale,
        &vorg_plan,
        make_buf("ab"),
        &fake_box,
    );
    assert_eq!(vorg_calls, 0);
    assert_eq!(snapshot(&got_vorg), snapshot(&eager_vorg));

    // 3) Ttb with vmtx + glyf (no VORG): phantom_top supplies vertical origins without extents.
    let (glyf, loca) = build::glyf_loca(
        &[
            vec![],
            simple_glyph(20, 0, 580, 700),
            simple_glyph(40, 50, 520, 650),
            vec![],
        ],
        false,
    );
    let vmtx_glyf_bytes = support::font(
        4,
        &cmap,
        &hadv,
        vec![
            (b"vhea", build::hhea(4)),
            (b"vmtx", build::hmtx(&vadv, &[])),
            (b"glyf", glyf),
            (b"loca", loca),
        ],
    );
    let vmtx_font = Font::for_shaping(&vmtx_glyf_bytes, 0).unwrap();
    let vmtx_scale = Scale::unscaled(&vmtx_font);
    let vmtx_plan = ShapePlan::new(vmtx_font.default_instance(), ttb_props, &[]);

    let mut vmtx_calls = 0usize;
    let mut vmtx_extents = |g: GlyphId| {
        vmtx_calls += 1;
        fake_box(g)
    };
    let got_vmtx = shape_with_extents_mut(
        vmtx_font.default_instance(),
        &vmtx_scale,
        &vmtx_plan,
        make_buf("ab"),
        &mut vmtx_extents,
    );
    let eager_vmtx = shape_with_extents(
        vmtx_font.default_instance(),
        &vmtx_scale,
        &vmtx_plan,
        make_buf("ab"),
        &fake_box,
    );
    assert_eq!(vmtx_calls, 0);
    assert_eq!(snapshot(&got_vmtx), snapshot(&eager_vmtx));
}

#[test]
fn adr0488_i2_shape_with_extents_mut_calls_lazily_and_matches_eager() {
    let cmap = [(0x61, 1u16), (0x62, 2), (0x0301, 3)];
    let hadv = [500u16, 600, 560, 0];

    // 1) No GPOS -> fallback_mark_positioning == true.
    let no_gpos_bytes = support::font(4, &cmap, &hadv, vec![]);
    let font = Font::for_shaping(&no_gpos_bytes, 0).unwrap();
    let scale = Scale::unscaled(&font);
    let ltr_props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let ltr_plan = ShapePlan::new(font.default_instance(), ltr_props, &[]);

    struct LazyState {
        calls: usize,
        table: Option<u32>,
    }
    impl LazyState {
        fn query(&mut self, g: GlyphId) -> Option<GlyphExtents> {
            self.calls += 1;
            let _ = self.table.get_or_insert(0x4346_4620);
            fake_box(g)
        }
    }
    let mut state = LazyState {
        calls: 0,
        table: None,
    };

    // First run without marks: lazy table stays uninitialized.
    let got_plain = shape_with_extents_mut(
        font.default_instance(),
        &scale,
        &ltr_plan,
        make_buf("ab"),
        &mut |g| state.query(g),
    );
    let eager_plain = shape_with_extents(
        font.default_instance(),
        &scale,
        &ltr_plan,
        make_buf("ab"),
        &fake_box,
    );
    assert_eq!(state.calls, 0);
    assert!(state.table.is_none());
    assert_eq!(snapshot(&got_plain), snapshot(&eager_plain));

    // Second run with base + combining mark: callback is invoked lazily and matches eager.
    let got_mark = shape_with_extents_mut(
        font.default_instance(),
        &scale,
        &ltr_plan,
        make_buf("a\u{0301}"),
        &mut |g| state.query(g),
    );
    let eager_mark = shape_with_extents(
        font.default_instance(),
        &scale,
        &ltr_plan,
        make_buf("a\u{0301}"),
        &fake_box,
    );
    assert!(state.calls > 0);
    assert_eq!(state.table, Some(0x4346_4620));
    assert_eq!(snapshot(&got_mark), snapshot(&eager_mark));
    assert_ne!(got_mark.glyph_positions()[1].x_offset, 0);

    // 2) Ttb without VORG/vmtx/glyf: vertical origin falls back to extents.
    let ttb_props = ResolvedProperties {
        script: Script::from_iso15924(b"Hani"),
        language: None,
        direction: Direction::Ttb,
    };
    let ttb_plan = ShapePlan::new(font.default_instance(), ttb_props.clone(), &[]);
    let mut ttb_calls = 0usize;
    let mut ttb_init: Option<bool> = None;
    let mut ttb_extents = |g: GlyphId| {
        ttb_calls += 1;
        let _ = ttb_init.get_or_insert(true);
        fake_box(g)
    };
    let got_ttb = shape_with_extents_mut(
        font.default_instance(),
        &scale,
        &ttb_plan,
        make_buf("ab"),
        &mut ttb_extents,
    );
    let eager_ttb = shape_with_extents(
        font.default_instance(),
        &scale,
        &ttb_plan,
        make_buf("ab"),
        &fake_box,
    );
    assert_eq!(ttb_calls, 2);
    assert_eq!(ttb_init, Some(true));
    assert_eq!(snapshot(&got_ttb), snapshot(&eager_ttb));

    // 3) Ttb with vmtx only (no glyf, no VORG): still requires glyph extents.
    let vadv = [(1000u16, 0i16), (1000, 50), (1000, 60), (1000, 0)];
    let vmtx_only_bytes = support::font(
        4,
        &cmap,
        &hadv,
        vec![
            (b"vhea", build::hhea(4)),
            (b"vmtx", build::hmtx(&vadv, &[])),
        ],
    );
    let vmtx_only_font = Font::for_shaping(&vmtx_only_bytes, 0).unwrap();
    let vmtx_only_scale = Scale::unscaled(&vmtx_only_font);
    let vmtx_only_plan = ShapePlan::new(vmtx_only_font.default_instance(), ttb_props, &[]);
    let mut vmtx_only_calls = 0usize;
    let mut vmtx_only_extents = |g: GlyphId| {
        vmtx_only_calls += 1;
        fake_box(g)
    };
    let got_vmtx_only = shape_with_extents_mut(
        vmtx_only_font.default_instance(),
        &vmtx_only_scale,
        &vmtx_only_plan,
        make_buf("ab"),
        &mut vmtx_only_extents,
    );
    let eager_vmtx_only = shape_with_extents(
        vmtx_only_font.default_instance(),
        &vmtx_only_scale,
        &vmtx_only_plan,
        make_buf("ab"),
        &fake_box,
    );
    assert_eq!(vmtx_only_calls, 2);
    assert_eq!(snapshot(&got_vmtx_only), snapshot(&eager_vmtx_only));
}

#[test]
fn adr0488_i3_font_v_origin_accepts_fn_mut_and_matches_fn() {
    let cmap = [(0x61, 1u16), (0x62, 2)];
    let hadv = [500u16, 600, 560];
    let vadv = [(1000u16, 0i16), (1000, 50), (1000, 60)];

    // Direct VORG skips FnMut extents.
    let vorg_bytes = support::font(
        3,
        &cmap,
        &hadv,
        vec![
            (b"vhea", build::hhea(3)),
            (b"vmtx", build::hmtx(&vadv, &[])),
            (b"VORG", build::vorg(1, 880, &[(1, 850)])),
        ],
    );
    let vorg_font = Font::for_shaping(&vorg_bytes, 0).unwrap();
    let vorg_inst = vorg_font.default_instance();
    let vorg_scale = HbScale::for_font(&vorg_font, 1200, 1200);
    let mut vorg_calls = 0usize;
    let mut scratch = GlyphScratch::default();
    assert_eq!(
        vorg_scale.v_origin(&vorg_font, GlyphId(1), |g| {
            vorg_calls += 1;
            fake_box(g)
        }),
        vorg_scale.v_origin(&vorg_font, GlyphId(1), fake_box)
    );
    let vorg_scaled_box = |g: GlyphId| fake_box(g).map(|e| vorg_scale.scale_glyph_extents(e));
    assert_eq!(
        vorg_scale.v_origin_scaled(&vorg_font, GlyphId(1), |g| {
            vorg_calls += 1;
            vorg_scaled_box(g)
        }),
        vorg_scale.v_origin_scaled(&vorg_font, GlyphId(1), vorg_scaled_box)
    );
    assert_eq!(
        vorg_inst.v_origin(GlyphId(1), |g| {
            vorg_calls += 1;
            fake_box(g)
        }),
        vorg_inst.v_origin(GlyphId(1), fake_box)
    );
    assert_eq!(
        vorg_inst.scaled_v_origin(&vorg_scale, GlyphId(1), |g| {
            vorg_calls += 1;
            fake_box(g)
        }),
        vorg_inst.scaled_v_origin(&vorg_scale, GlyphId(1), fake_box)
    );
    assert_eq!(
        vorg_inst.scaled_v_origin_with_scratch(
            &vorg_scale,
            GlyphId(1),
            |g| {
                vorg_calls += 1;
                fake_box(g)
            },
            &mut scratch,
        ),
        vorg_inst.scaled_v_origin_with_scratch(&vorg_scale, GlyphId(1), fake_box, &mut scratch)
    );
    assert_eq!(vorg_calls, 0);

    // Fallback without VORG/vmtx invokes FnMut extents and matches Fn.
    let fb_bytes = support::font(3, &cmap, &hadv, vec![]);
    let fb_font = Font::for_shaping(&fb_bytes, 0).unwrap();
    let fb_inst = fb_font.default_instance();
    let fb_scale = HbScale::for_font(&fb_font, 1200, 1200);
    let scaled_box = |g: GlyphId| fake_box(g).map(|e| fb_scale.scale_glyph_extents(e));
    let mut fb_calls = 0usize;

    assert_eq!(
        fb_scale.v_origin(&fb_font, GlyphId(1), |g| {
            fb_calls += 1;
            fake_box(g)
        }),
        fb_scale.v_origin(&fb_font, GlyphId(1), fake_box)
    );
    assert_eq!(
        fb_scale.v_origin_scaled(&fb_font, GlyphId(1), |g| {
            fb_calls += 1;
            scaled_box(g)
        }),
        fb_scale.v_origin_scaled(&fb_font, GlyphId(1), scaled_box)
    );
    assert_eq!(
        fb_inst.v_origin(GlyphId(1), |g| {
            fb_calls += 1;
            fake_box(g)
        }),
        fb_inst.v_origin(GlyphId(1), fake_box)
    );
    assert_eq!(
        fb_inst.scaled_v_origin(&fb_scale, GlyphId(1), |g| {
            fb_calls += 1;
            scaled_box(g)
        }),
        fb_inst.scaled_v_origin(&fb_scale, GlyphId(1), scaled_box)
    );
    assert_eq!(
        fb_inst.scaled_v_origin_with_scratch(
            &fb_scale,
            GlyphId(1),
            |g| {
                fb_calls += 1;
                scaled_box(g)
            },
            &mut scratch,
        ),
        fb_inst.scaled_v_origin_with_scratch(&fb_scale, GlyphId(1), scaled_box, &mut scratch)
    );
    assert_eq!(fb_calls, 5);
}
