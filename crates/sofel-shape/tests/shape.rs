//! The shaping steps with hand-built fonts (ADR 0020, テスト設計 手順の各段):
//! dotted circles, clusters, normalization, fractions, default
//! ignorables, mark widths, fallback positioning and spaces, the
//! unsafe-to-break flags, GSUB and GPOS, scaling and Device tables.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::bool_assert_comparison
)]

mod support;

use sofel_font::read::GlyphId;
use sofel_font::{Font, GlyphExtents, HbScale};
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, Feature, GlyphBuffer, GlyphFlags, Language,
    ResolvedProperties, Scale, Script, ShapePlan, SubFont, UnicodeBuffer, shape, shape_fallback,
    shape_with_extents, shape_with_subfont,
};
use support::{
    gdef, ligature_subst, lookup, mark_base, multiple_subst, pair_pos, simple_layout, single_pos,
    single_pos_device, single_subst,
};

#[test]
fn adr0063_i1_subfont_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SubFont<'static>>();
}

#[test]
fn adr0063_i1_unset_horizontal_origin_inherits_harfbuzz_nil_origin() {
    let scale = Scale::new(HbScale::new(1000, 1000, 1000), 0, 0);
    let root = SubFont::new(scale);
    assert_eq!(root.horizontal_origin(1), Some((0, 0)));

    let mut child = root.child();
    child.set_scale(Scale::new(HbScale::new(2000, 3000, 1000), 0, 0));
    assert_eq!(child.horizontal_origin(1), Some((0, 0)));
}

#[test]
fn adr0063_i1_outline_supplies_box_without_box_callback() {
    let scale = Scale::new(HbScale::new(1000, 1000, 1000), 0, 0);
    let mut font = SubFont::new(scale);
    font.set_outline_func(|_| {
        let mut outline = sofel_shape::GlyphOutline::new();
        outline.move_to(sofel_geom::PointF::new(20.0, 30.0));
        outline.line_to(sofel_geom::PointF::new(120.0, 30.0));
        outline.line_to(sofel_geom::PointF::new(120.0, 230.0));
        outline.close();
        Some(outline)
    });
    assert_eq!(
        font.glyph_extents(1),
        Some(GlyphExtents {
            x_bearing: 20,
            y_bearing: 230,
            width: 100,
            height: -200,
        })
    );
}

/// The glyphs of the test fonts.
const NOTDEF: u32 = 0;
const A: u32 = 1;
const B: u32 = 2;
const F: u32 = 3;
const I: u32 = 4;
const FI: u32 = 5;
const ACUTE: u32 = 6;
const A_ACUTE: u32 = 7;
const CIRCLE: u32 = 8;
const SPACE: u32 = 9;
const ONE: u32 = 10;
const TWO: u32 = 11;
const SLASH: u32 = 12;
const PAREN_L: u32 = 13;
const PAREN_R: u32 = 14;
const COMMA: u32 = 15;
const VCOMMA: u32 = 16;

const ADVANCES: [u16; 17] = [
    500, 510, 520, 300, 250, 550, 0, 510, 600, 200, 400, 400, 100, 330, 330, 210, 1000,
];

fn cmap(with_composite: bool) -> Vec<(u32, u16)> {
    let mut m = vec![
        (0x61, A as u16),
        (0x62, B as u16),
        (0x66, F as u16),
        (0x69, I as u16),
        (0x0301, ACUTE as u16),
        (0x25CC, CIRCLE as u16),
        (0x20, SPACE as u16),
        (0x31, ONE as u16),
        (0x32, TWO as u16),
        (0x2044, SLASH as u16),
        (0x28, PAREN_L as u16),
        (0x29, PAREN_R as u16),
        (0x3001, COMMA as u16),
        (0xFE11, VCOMMA as u16),
    ];
    if with_composite {
        m.push((0xE1, A_ACUTE as u16));
    }
    m
}

fn make_font(with_composite: bool, extra: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
    support::font(17, &cmap(with_composite), &ADVANCES, extra)
}

fn props(direction: Direction) -> ResolvedProperties {
    ResolvedProperties {
        direction,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

struct Run {
    flags: BufferFlags,
    level: ClusterLevel,
    direction: Direction,
    features: Vec<Feature>,
    scale: Option<Scale>,
    extents: Option<fn(GlyphId) -> Option<GlyphExtents>>,
}

impl Default for Run {
    fn default() -> Run {
        Run {
            flags: BufferFlags::DEFAULT,
            level: ClusterLevel::MonotoneGraphemes,
            direction: Direction::Ltr,
            features: Vec::new(),
            scale: None,
            extents: None,
        }
    }
}

fn run(data: &[u8], text: &str, r: Run) -> GlyphBuffer {
    let font = Font::new(data, 0).unwrap();
    let mut b = UnicodeBuffer::new();
    b.push_utf8(text.as_bytes(), 0, None);
    b.set_flags(r.flags);
    b.set_cluster_level(r.level);
    let plan = ShapePlan::new(font.default_instance(), props(r.direction), &r.features);
    let scale = r.scale.unwrap_or_else(|| Scale::unscaled(&font));
    match r.extents {
        Some(e) => shape_with_extents(font.default_instance(), &scale, &plan, b, &e),
        None => shape(font.default_instance(), &scale, &plan, b),
    }
}

fn glyphs(g: &GlyphBuffer) -> Vec<(u32, u32)> {
    g.glyph_infos()
        .iter()
        .map(|i| (i.glyph, i.cluster))
        .collect()
}

fn advances(g: &GlyphBuffer) -> Vec<i32> {
    g.glyph_positions().iter().map(|p| p.x_advance).collect()
}

#[test]
fn adr0208_i2_normalized_shape_matches_the_uncached_path() {
    let data = make_font(true, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(instance, props(Direction::Ltr), &[]);
    let mut uncached = SubFont::new(scale);
    uncached.set_nominal_glyph_func(|cp| font.nominal_glyph_raw(cp).map(|g| g.0));

    let pattern = [
        0x61,
        0x0301,
        0x62,
        0xFE0F,
        0x10FFFF,
        0x2002,
        0x2011,
        0xD800,
        u32::MAX,
    ];
    for len in [0usize, 1, 255, 256, 257, 1000, 1024] {
        let buffer = || {
            let mut b = UnicodeBuffer::new();
            for (index, cp) in pattern.into_iter().cycle().take(len).enumerate() {
                b.push(cp, index as u32);
            }
            b
        };
        let actual = shape(instance, &scale, &plan, buffer());
        let expected = shape_with_subfont(instance, &uncached, &plan, buffer());
        assert_eq!(actual.glyph_infos(), expected.glyph_infos(), "length {len}");
        assert_eq!(
            actual.glyph_positions(),
            expected.glyph_positions(),
            "length {len}"
        );
    }
}

#[test]
fn adr0208_i3_long_run_preserves_nominal_callback_sequence() {
    use std::sync::Mutex;

    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let scale = Scale::unscaled(&font);
    let plan = ShapePlan::new(instance, props(Direction::Ltr), &[]);
    let trace = Mutex::new(Vec::new());
    let mut subfont = SubFont::new(scale);
    subfont.set_nominal_glyph_func(|cp| {
        trace.lock().unwrap().push(cp);
        match cp {
            0x61 => Some(A),
            0x62 => Some(B),
            _ => None,
        }
    });
    let mut buffer = UnicodeBuffer::new();
    buffer.push_utf8(&b"ab".repeat(256), 0, None);
    let shaped = shape_with_subfont(instance, &subfont, &plan, buffer);
    assert_eq!(shaped.len(), 512);
    let calls = trace.lock().unwrap();
    let expected = [0x61, 0x62]
        .into_iter()
        .cycle()
        .take(512)
        .collect::<Vec<_>>();
    assert_eq!(*calls, expected);
}

#[test]
fn adr0063_i1_subfont_inherits_only_unset_functions_and_scales_parent_advance() {
    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let plan = ShapePlan::new(instance, props(Direction::Ltr), &[]);
    let buffer = || {
        let mut b = UnicodeBuffer::new();
        b.push_utf8(b"a", 0, None);
        b
    };

    let plain = SubFont::new(Scale::unscaled(&font));
    let result = shape_with_subfont(instance, &plain, &plan, buffer());
    assert_eq!(glyphs(&result), [(A, 0)]);
    assert_eq!(advances(&result), [510]);

    let mut parent = SubFont::new(Scale::unscaled(&font));
    parent.set_h_advance_func(|_| 777);
    parent.set_h_origin_func(|_| Some((11, 13)));
    let mut child = parent.child();
    child.set_scale(Scale::new(
        HbScale::new(2000, 1000, font.hb_units_per_em()),
        0,
        0,
    ));
    child.set_nominal_glyph_func(|cp| (cp == u32::from(b'a')).then_some(B));
    let result = shape_with_subfont(instance, &child, &plan, buffer());
    assert_eq!(glyphs(&result), [(B, 0)]);
    assert_eq!(advances(&result), [1554]);
    assert_eq!(child.horizontal_origin(B), Some((22, 13)));
    let position = result.glyph_positions()[0];
    assert_eq!((position.x_offset, position.y_offset), (-22, -13));
}

#[test]
fn adr0063_i1_vertical_origin_is_computed_at_parent_scale() {
    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let root = SubFont::new(Scale::unscaled(&font));
    let mut child = root.child();
    child.set_scale(Scale::new(
        HbScale::new(2000, 1000, font.hb_units_per_em()),
        0,
        0,
    ));
    let plan = ShapePlan::new(instance, props(Direction::Ttb), &[]);
    let shape_a = |font: &SubFont| {
        let mut b = UnicodeBuffer::new();
        b.push_utf8(b"a", 0, None);
        shape_with_subfont(instance, font, &plan, b).glyph_positions()[0]
    };
    let plain = shape_a(&child);
    assert_eq!(plain.x_offset, -510);
    child.set_synthetic_bold(0., 0.1, false);
    let bold = shape_a(&child);
    assert_eq!(bold.y_advance, plain.y_advance + 100);
    assert_eq!(bold.y_offset, plain.y_offset - 100);
}

#[test]
fn adr0063_i1_unavailable_origin_uses_the_other_direction_for_one_batch() {
    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let scale = Scale::unscaled(&font);
    let mut child = SubFont::new(scale);
    child.set_h_origin_func(|glyph| (glyph == A).then_some((11, 13)));
    child.set_v_origin_func(|_| Some((30, 40)));
    child.set_h_advance_func(|_| 100);
    let mut buffer = UnicodeBuffer::new();
    let text = format!("{}ba", "a".repeat(31));
    buffer.push_utf8(text.as_bytes(), 0, None);
    let plan = ShapePlan::new(instance, props(Direction::Ltr), &[]);
    let output = shape_with_subfont(instance, &child, &plan, buffer);
    let ascender = instance.scaled_h_extents(&scale.scale).ascender;
    for pos in &output.glyph_positions()[..32] {
        assert_eq!((pos.x_offset, pos.y_offset), (20, ascender - 40));
    }
    let last = output.glyph_positions()[32];
    assert_eq!((last.x_offset, last.y_offset), (-11, -13));
}

#[test]
fn adr0063_i2_synthetic_bold_changes_advance_only_out_of_place() {
    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let plan = ShapePlan::new(instance, props(Direction::Ltr), &[]);
    let buffer = || {
        let mut b = UnicodeBuffer::new();
        b.push_utf8(b"a", 0, None);
        b
    };
    let mut subfont = SubFont::new(Scale::unscaled(&font));
    subfont.set_h_origin_func(|_| Some((12, 15)));
    subfont.set_synthetic_bold(0.1, 0.0, false);
    let out_of_place = shape_with_subfont(instance, &subfont, &plan, buffer());
    assert_eq!(advances(&out_of_place), [610]);
    assert_eq!(subfont.horizontal_origin(A), Some((112, 15)));
    subfont.set_synthetic_bold(0.1, 0.0, true);
    let in_place = shape_with_subfont(instance, &subfont, &plan, buffer());
    assert_eq!(advances(&in_place), [510]);
    assert_eq!(subfont.horizontal_origin(A), Some((12, 15)));
}

#[test]
fn adr0063_i1_child_scales_parent_outline() {
    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let mut parent = SubFont::new(Scale::unscaled(&font));
    parent.set_outline_func(|_| {
        let mut outline = sofel_shape::GlyphOutline::new();
        outline.move_to(sofel_geom::PointF::new(0.0, 0.0));
        outline.line_to(sofel_geom::PointF::new(10.0, 0.0));
        outline.line_to(sofel_geom::PointF::new(10.0, 20.0));
        outline.close();
        Some(outline)
    });
    let mut child = parent.child();
    child.set_scale(Scale::new(
        HbScale::new(2000, 3000, font.hb_units_per_em()),
        0,
        0,
    ));
    let outline = child.glyph_outline(A).unwrap();
    assert_eq!(
        outline.extents(),
        sofel_font::GlyphExtents {
            x_bearing: 0,
            y_bearing: 60,
            width: 20,
            height: -60,
        }
    );
}

#[test]
fn cmap_and_advances() {
    let data = make_font(true, vec![]);
    let g = run(&data, "ab", Run::default());
    assert_eq!(glyphs(&g), [(A, 0), (B, 1)]);
    assert_eq!(advances(&g), [510, 520]);
    // A missing character is glyph 0, or the not-found glyph.
    let g = run(&data, "z", Run::default());
    assert_eq!(glyphs(&g), [(NOTDEF, 0)]);
}

#[test]
fn dotted_circle() {
    let data = make_font(false, vec![]);
    let bot = Run {
        flags: BufferFlags::BOT,
        ..Run::default()
    };
    let g = run(&data, "\u{0301}a", bot);
    assert_eq!(glyphs(&g), [(CIRCLE, 0), (ACUTE, 0), (A, 2)]);
    // Not without BOT, nor when asked not to.
    let g = run(&data, "\u{0301}a", Run::default());
    assert_eq!(glyphs(&g), [(ACUTE, 0), (A, 2)]);
    let no = Run {
        flags: BufferFlags::BOT.union(BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE),
        ..Run::default()
    };
    let g = run(&data, "\u{0301}a", no);
    assert_eq!(glyphs(&g), [(ACUTE, 0), (A, 2)]);
}

#[test]
fn cluster_levels() {
    let data = make_font(false, vec![]);
    let level = |level| Run {
        level,
        ..Run::default()
    };
    // a + combining acute, without a composite glyph.
    let g = run(&data, "a\u{0301}b", level(ClusterLevel::MonotoneGraphemes));
    assert_eq!(glyphs(&g), [(A, 0), (ACUTE, 0), (B, 3)]);
    let g = run(&data, "a\u{0301}b", level(ClusterLevel::Graphemes));
    assert_eq!(glyphs(&g), [(A, 0), (ACUTE, 0), (B, 3)]);
    let g = run(&data, "a\u{0301}b", level(ClusterLevel::MonotoneCharacters));
    assert_eq!(glyphs(&g), [(A, 0), (ACUTE, 1), (B, 3)]);
    let g = run(&data, "a\u{0301}b", level(ClusterLevel::Characters));
    assert_eq!(glyphs(&g), [(A, 0), (ACUTE, 1), (B, 3)]);
    // Characters marks the mark's cluster unsafe to break.
    assert!(
        g.glyph_infos()[1]
            .flags
            .contains(GlyphFlags::UNSAFE_TO_BREAK)
    );
}

#[test]
fn normalization() {
    // Composed when the font has the composite.
    let data = make_font(true, vec![]);
    let g = run(&data, "a\u{0301}", Run::default());
    assert_eq!(glyphs(&g), [(A_ACUTE, 0)]);
    let g = run(&data, "\u{e1}", Run::default());
    assert_eq!(glyphs(&g), [(A_ACUTE, 0)]);
    // Decomposed when it does not.
    let data = make_font(false, vec![]);
    let g = run(&data, "\u{e1}", Run::default());
    assert_eq!(glyphs(&g), [(A, 0), (ACUTE, 0)]);
}

#[test]
fn ligatures_and_multiple() {
    let gsub = simple_layout(
        &[b"liga", b"ccmp"],
        vec![
            lookup(
                4,
                0,
                vec![ligature_subst(F as u16, &[(&[I as u16], FI as u16)])],
            ),
            lookup(2, 0, vec![multiple_subst(B as u16, &[A as u16, A as u16])]),
        ],
    );
    let data = make_font(false, vec![(b"GSUB", gsub)]);
    let g = run(&data, "fib", Run::default());
    assert_eq!(glyphs(&g), [(FI, 0), (A, 2), (A, 2)]);
    // A feature turned off for a range.
    let off = Run {
        features: vec![Feature::parse(b"-liga[0:1]").unwrap()],
        ..Run::default()
    };
    let g = run(&data, "fifi", off);
    assert_eq!(glyphs(&g), [(F, 0), (I, 1), (FI, 2)]);
}

#[test]
fn adr0033_i4_ligature_candidate_order_and_unreadable_candidates() {
    let shape_ligs = |subtable: Vec<u8>, text: &str| {
        let gsub = simple_layout(&[b"liga"], vec![lookup(4, 0, vec![subtable])]);
        let data = make_font(false, vec![(b"GSUB", gsub)]);
        run(
            &data,
            text,
            Run {
                flags: BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                ..Run::default()
            },
        )
    };
    // Empty, one valid, and multiple valid candidates. The first match
    // wins even when a later candidate has the same components.
    let empty = shape_ligs(ligature_subst(F as u16, &[]), "fi");
    assert_eq!(glyphs(&empty), [(F, 0), (I, 1)]);
    let single = ligature_subst(F as u16, &[(&[I as u16], FI as u16)]);
    let expected = shape_ligs(single.clone(), "fi");
    assert_eq!(glyphs(&expected), [(FI, 0)]);
    let many = ligature_subst(
        F as u16,
        &[
            (&[B as u16], B as u16),
            (&[I as u16], FI as u16),
            (&[I as u16], A as u16),
        ],
    );
    assert_eq!(glyphs(&shape_ligs(many.clone(), "fi")), [(FI, 0)]);
    assert_eq!(glyphs(&shape_ligs(many, "f")), [(F, 0)]);

    // More than one offset does not mean more than one valid candidate.
    // A null offset leaves one candidate. An out-of-bounds offset
    // discards GSUB before matching any candidates (ADR 0059).
    for bad in [0u16, u16::MAX] {
        for position in [0usize, 1] {
            let mut subtable = ligature_subst(
                F as u16,
                &[(&[I as u16], FI as u16), (&[I as u16], FI as u16)],
            );
            let set = u16::from_be_bytes([subtable[6], subtable[7]]) as usize;
            let at = set + 2 + position * 2;
            subtable[at..at + 2].copy_from_slice(&bad.to_be_bytes());
            let actual = shape_ligs(subtable, "fi");
            let reference = if bad == 0 { &expected } else { &empty };
            assert_eq!(actual.glyph_infos(), reference.glyph_infos());
            assert_eq!(actual.glyph_positions(), reference.glyph_positions());
        }
    }
}

#[test]
fn fractions() {
    let gsub = simple_layout(
        &[b"numr", b"dnom"],
        vec![
            lookup(1, 0, vec![single_subst(&[(ONE as u16, A as u16)])]),
            lookup(1, 0, vec![single_subst(&[(TWO as u16, B as u16)])]),
        ],
    );
    let data = make_font(false, vec![(b"GSUB", gsub)]);
    let g = run(&data, "1\u{2044}2", Run::default());
    assert_eq!(glyphs(&g), [(A, 0), (SLASH, 1), (B, 4)]);
    // Without digits on both sides nothing happens.
    let g = run(&data, "1\u{2044}", Run::default());
    assert_eq!(glyphs(&g), [(ONE, 0), (SLASH, 1)]);
}

#[test]
fn default_ignorables() {
    let data = make_font(false, vec![]);
    // Hidden as the space glyph, zero advance; ZWJ continues the
    // grapheme.
    let g = run(&data, "a\u{200D}b", Run::default());
    assert_eq!(glyphs(&g), [(A, 0), (SPACE, 0), (B, 4)]);
    assert_eq!(advances(&g), [510, 0, 520]);
    let removed = Run {
        flags: BufferFlags::REMOVE_DEFAULT_IGNORABLES,
        ..Run::default()
    };
    let g = run(&data, "a\u{200D}b", removed);
    assert_eq!(glyphs(&g), [(A, 0), (B, 4)]);
    let kept = Run {
        flags: BufferFlags::PRESERVE_DEFAULT_IGNORABLES,
        ..Run::default()
    };
    let g = run(&data, "a\u{200D}b", kept);
    assert_eq!(glyphs(&g), [(A, 0), (NOTDEF, 0), (B, 4)]);
    assert_eq!(advances(&g), [510, 500, 520]);
}

#[test]
fn mark_widths_are_zeroed() {
    // With GDEF marks and GPOS: zeroed late, offsets kept.
    let gpos = simple_layout(
        &[b"kern"],
        vec![lookup(1, 0, vec![single_pos(&[B as u16], 0, 0)])],
    );
    let data = make_font(
        false,
        vec![(b"GDEF", gdef(&[(ACUTE as u16, 3)])), (b"GPOS", gpos)],
    );
    let g = run(&data, "a\u{0301}", Run::default());
    assert_eq!(advances(&g), [510, 0]);
    assert_eq!(g.glyph_positions()[1].x_offset, 0);
}

fn boxes(g: GlyphId) -> Option<GlyphExtents> {
    // Bases are 0..advance wide and 0..500 tall; the mark is 100 wide.
    let w = i32::from(*ADVANCES.get(g.0 as usize)?);
    Some(if g.0 == ACUTE {
        GlyphExtents {
            x_bearing: -150,
            y_bearing: 700,
            width: 100,
            height: -100,
        }
    } else {
        GlyphExtents {
            x_bearing: 0,
            y_bearing: 500,
            width: w,
            height: -500,
        }
    })
}

#[test]
fn fallback_mark_positioning() {
    // No GPOS: the mark is placed over the base from the boxes.
    let data = make_font(false, vec![]);
    let r = Run {
        extents: Some(boxes),
        ..Run::default()
    };
    let g = run(&data, "a\u{0301}", r);
    let p = g.glyph_positions();
    assert_eq!(p[1].x_advance, 0);
    // Centered: (510 - 100) / 2 - (-150) = 355, minus the base advance.
    assert_eq!(p[1].x_offset, 355 - 510);
    // Above: base top 500 plus the gap 1000 / 16 = 62, minus the mark's
    // top 700 minus its height -100, gives -38; it points down while the
    // gap points up, so half of it is taken back.
    assert_eq!(p[1].y_offset, -38 + 19);
    // Without boxes the mark advance is zeroed and shifted back.
    let g = run(&data, "a\u{0301}", Run::default());
    assert_eq!(g.glyph_positions()[1].x_advance, 0);
    assert_eq!(g.glyph_positions()[1].x_offset, 0);
}

#[test]
fn fallback_spaces() {
    let data = make_font(false, vec![]);
    // EM SPACE and THIN SPACE are not in the font: the space glyph with
    // a fallback width.
    let g = run(&data, "\u{2003}\u{2009}\u{202F}", Run::default());
    assert_eq!(glyphs(&g), [(SPACE, 0), (SPACE, 3), (SPACE, 6)]);
    assert_eq!(advances(&g), [1000, 200, 100]);
}

#[test]
fn gpos_and_unsafe_to_break() {
    let gpos = simple_layout(
        &[b"kern"],
        vec![lookup(2, 0, vec![pair_pos(A as u16, B as u16, -50)])],
    );
    let data = make_font(false, vec![(b"GPOS", gpos)]);
    let g = run(&data, "abab", Run::default());
    assert_eq!(advances(&g), [460, 520, 460, 520]);
    let flags: Vec<u32> = g.glyph_infos().iter().map(|i| i.flags.0).collect();
    // The second glyph of each pair is unsafe to break before.
    assert_eq!(flags, [0, 1, 0, 1]);
    // Scaled to twice the size.
    let font = Font::new(&data, 0).unwrap();
    let r = Run {
        scale: Some(Scale::new(HbScale::for_font(&font, 2000, 2000), 0, 0)),
        ..Run::default()
    };
    let g = run(&data, "ab", r);
    assert_eq!(advances(&g), [920, 1040]);
}

fn pair(format: u16, second_class: u16, device: bool) -> Vec<u8> {
    use support::build::Buf;

    let b = if format == 2 {
        Buf::new().u16(2).u16(32)
    } else {
        Buf::new().u16(4).u32(38)
    };
    let b = b
        .u16(if device { 0x44 } else { 4 })
        .u16(if device { 0 } else { 4 });
    let b = if format == 2 {
        b.u16(38).u16(48)
    } else {
        b.u32(44).u32(54)
    };
    b.u16(2)
        .u16(2)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .i16(-50)
        .u16(if device { 65535 } else { 10 })
        .bytes(&support::coverage(&[1]))
        .u16(2)
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(1)
        .u16(2)
        .u16(1)
        .u16(2)
        .u16(2)
        .u16(second_class)
        .done()
}

#[test]
fn adr0210_i3_selected_pairs_preserve_shaping_output() {
    // The contextual lookup invokes lookup 3 alone. Lookup 0 skips the
    // combining mark and applies a nonzero second ValueRecord. Lookups
    // 1 and 2 exercise an invalid class and an out-of-bounds Device offset.
    let contextual = support::build::Buf::new()
        .u16(3)
        .u16(1)
        .u16(1)
        .u16(12)
        .u16(0)
        .u16(3)
        .bytes(&support::coverage(&[1]))
        .done();
    let make_font = |format| {
        let lookups = [
            support::lookup(2, 8, vec![pair(format, 1, false)]),
            support::lookup(2, 8, vec![pair(format, 2, false)]),
            support::lookup(2, 8, vec![pair(format, 1, true)]),
            support::lookup(2, 8, vec![pair(2, 1, false)]),
            support::lookup(7, 0, vec![contextual.clone()]),
        ];
        let gpos = support::layout(
            &[(b"DFLT", vec![support::lang(None, &[0])])],
            &[(b"kern", vec![0, 1, 2, 4])],
            &lookups,
        );
        support::font(
            4,
            &[(u32::from('a'), 1), (u32::from('b'), 2), (0x300, 3)],
            &[500],
            vec![
                (b"GPOS", gpos),
                (b"GDEF", support::gdef(&[(1, 1), (2, 1), (3, 3)])),
            ],
        )
    };
    let indexed = make_font(2);
    let direct = make_font(4);
    for input in ["ab", "a\u{0300}bab", "aacba", "a\u{0300}a", "a"] {
        let shape = |bytes| {
            run(
                bytes,
                input,
                Run {
                    flags: BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                    ..Run::default()
                },
            )
        };
        let indexed = shape(&indexed);
        let direct = shape(&direct);
        assert_eq!(indexed.glyph_infos(), direct.glyph_infos(), "{input:?}");
        assert_eq!(
            indexed.glyph_positions(),
            direct.glyph_positions(),
            "{input:?}"
        );
        if input == "ab" {
            assert_ne!(indexed.glyph_positions()[0].x_advance, 500);
        }
    }
}

#[test]
fn device_tables_need_a_ppem() {
    let gpos = simple_layout(
        &[b"kern"],
        vec![lookup(
            1,
            0,
            vec![single_pos_device(&[A as u16], 10, 12, &[2, 3])],
        )],
    );
    let data = make_font(false, vec![(b"GPOS", gpos)]);
    let font = Font::new(&data, 0).unwrap();
    let at = |ppem| Run {
        scale: Some(Scale::new(HbScale::unscaled(&font), ppem, ppem)),
        ..Run::default()
    };
    assert_eq!(advances(&run(&data, "a", at(0))), [520]);
    // 3 pixels at 13 ppem: 3 × 1000 / 13 = 230.
    assert_eq!(advances(&run(&data, "a", at(13))), [520 + 230]);
    assert_eq!(advances(&run(&data, "a", at(14))), [520]);
}

#[test]
fn mark_to_base() {
    let gpos = simple_layout(
        &[b"mark"],
        vec![lookup(
            4,
            0,
            vec![mark_base(&[(ACUTE as u16, 50, 0)], &[(A as u16, 250, 600)])],
        )],
    );
    let data = make_font(
        false,
        vec![
            (b"GDEF", gdef(&[(A as u16, 1), (ACUTE as u16, 3)])),
            (b"GPOS", gpos),
        ],
    );
    let g = run(&data, "a\u{0301}", Run::default());
    let p = g.glyph_positions();
    assert_eq!(
        (p[1].x_offset, p[1].y_offset, p[1].x_advance),
        (250 - 50 - 510, 600, 0)
    );
}

#[test]
fn right_to_left_mirrors_and_reverses() {
    let data = make_font(false, vec![]);
    let r = Run {
        direction: Direction::Rtl,
        ..Run::default()
    };
    let g = run(&data, "(ab", r);
    assert_eq!(glyphs(&g), [(B, 2), (A, 1), (PAREN_R, 0)]);
}

#[test]
fn vertical_forms_without_vert() {
    let data = make_font(false, vec![]);
    let r = Run {
        direction: Direction::Ttb,
        ..Run::default()
    };
    let g = run(&data, "\u{3001}", r);
    assert_eq!(glyphs(&g), [(VCOMMA, 0)]);
    // Vertical advances come from the font extents without vmtx.
    assert!(g.glyph_positions()[0].y_advance < 0);
}

#[test]
fn rand_uses_harfbuzz_generator() {
    let gsub = simple_layout(
        &[b"rand"],
        vec![lookup(
            3,
            0,
            vec![support::alternate_subst(
                A as u16,
                &[B as u16, F as u16, I as u16],
            )],
        )],
    );
    let data = make_font(false, vec![(b"GSUB", gsub)]);
    let g = run(&data, "aaaa", Run::default());
    // HarfBuzz's `state * 48271 % 2147483647` with the product wrapped
    // to 32 bits; each value mod 3 plus 1 picks the alternate.
    let mut state = 1u32;
    let want: Vec<u32> = (0..4)
        .map(|_| {
            state = state.wrapping_mul(48271) % 2_147_483_647;
            [B, F, I][(state % 3) as usize]
        })
        .collect();
    let got: Vec<u32> = g.glyph_infos().iter().map(|i| i.glyph).collect();
    assert_eq!(got, want);
}

#[test]
fn fallback_shaper() {
    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let mut b = UnicodeBuffer::new();
    b.push_utf8("ab\u{200D}".as_bytes(), 0, None);
    let g = shape_fallback(
        font.default_instance(),
        &Scale::unscaled(&font),
        &props(Direction::Rtl),
        b,
    );
    assert_eq!(glyphs(&g), [(SPACE, 2), (B, 1), (A, 0)]);
    assert_eq!(advances(&g), [0, 520, 510]);
}

#[test]
fn buffers_are_reused() {
    let data = make_font(false, vec![]);
    let font = Font::new(&data, 0).unwrap();
    let plan = ShapePlan::new(font.default_instance(), props(Direction::Ltr), &[]);
    let mut b = UnicodeBuffer::new();
    b.set_flags(BufferFlags::BOT);
    b.push_utf8(b"ab", 0, None);
    let g = shape(font.default_instance(), &Scale::unscaled(&font), &plan, b);
    let mut b = g.into_unicode();
    assert!(b.is_empty());
    assert_eq!(b.flags(), BufferFlags::BOT);
    b.push_utf8(b"ba", 0, None);
    let g = shape(font.default_instance(), &Scale::unscaled(&font), &plan, b);
    assert_eq!(glyphs(&g), [(B, 0), (A, 1)]);
    let _ = Language::new(b"en");
}

#[test]
fn adr0027_i_gpos_variation_index_applies_without_ppem() {
    use sofel_font::var::{Location, Variation};

    let mut sub = single_pos_device(&[A as u16], 10, 12, &[2]);
    let device_offset = u16::from_be_bytes([sub[8], sub[9]]) as usize;
    sub[device_offset..device_offset + 6].copy_from_slice(&[0, 0, 0, 0, 0x80, 0]);
    let gpos = simple_layout(&[b"kern"], vec![lookup(1, 0, vec![sub])]);
    let store = [
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, // region-list offset, one data offset
        0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, // one axis and one full region
        0, 1, 0, 1, 0, 1, 0, 0, 0, 21, // one row with delta 21
    ];
    let mut gdef = vec![0, 1, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 18];
    gdef.extend_from_slice(&store);
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let data = make_font(
        false,
        vec![(b"GPOS", gpos), (b"GDEF", gdef), (b"fvar", fvar)],
    );
    let font = Font::new(&data, 0).unwrap();
    let mut b = UnicodeBuffer::new();
    b.push_utf8(b"a", 0, None);
    let scale = Scale::unscaled(&font);
    let loc = Location::new(&font, None, &[Variation::parse("wght=1").unwrap()]);
    let plan = ShapePlan::new(font.instance(&loc), props(Direction::Ltr), &[]);
    let glyphs = shape(font.instance(&loc), &scale, &plan, b);
    assert_eq!(advances(&glyphs), [541]);
}

#[test]
fn adr0049_i4_variable_shape_matches_uncached_advance_and_default_fields() {
    use sofel_font::var::Location;

    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let store = [
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, 0, 2, 0, 1, 0, 1,
        0, 0, 0, 21, 0xff, 0xe1,
    ];
    let mut hvar = vec![0, 1, 0, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    hvar.extend_from_slice(&store);
    let gsub = simple_layout(
        &[b"liga"],
        vec![lookup(
            4,
            0,
            vec![ligature_subst(F as u16, &[(&[I as u16], FI as u16)])],
        )],
    );
    let bytes = make_font(
        false,
        vec![(b"fvar", fvar), (b"HVAR", hvar), (b"GSUB", gsub)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let location = Location::from_design(&font, &[1.0]);
    let scale = Scale::unscaled(&font);
    for text in ["", "a", "aaaaaaaaaaaaaaaa", "fi", "afia"] {
        let run = |instance| {
            let plan = ShapePlan::new(instance, props(Direction::Ltr), &[]);
            let mut buffer = UnicodeBuffer::new();
            buffer.push_utf8(text.as_bytes(), 0, None);
            shape(instance, &scale, &plan, buffer)
        };
        let default = run(font.default_instance());
        let instance = font.instance(&location);
        let varied = run(instance);
        assert_eq!(varied.glyph_infos(), default.glyph_infos(), "{text}");
        for (info, position) in varied.glyph_infos().iter().zip(varied.glyph_positions()) {
            assert_eq!(
                position.x_advance,
                instance.advance(GlyphId(info.glyph)).cast_signed(),
                "{text}"
            );
            assert_eq!(
                (position.y_advance, position.x_offset, position.y_offset),
                (0, 0, 0),
                "{text}"
            );
        }
    }
}

#[test]
fn adr0060_i1_aat_feat_selector_range_uses_the_input_clusters() {
    // The chain's one noncontextual lookup replaces glyph 1 with 2 when liga is on.
    let words = [
        0x0002_0000u32,
        1,
        0,
        48,
        1,
        1,
        0x0001_0002,
        1,
        u32::MAX,
        20,
        4,
        1,
        0x0008_0001,
        0x0001_0002,
    ];
    let morx = words
        .into_iter()
        .flat_map(u32::to_be_bytes)
        .collect::<Vec<_>>();
    // feat version, one feature, feature type 1, one selector at offset 24.
    let feat = [0x10000u32, 0x10000, 0, 0x10001, 24, 0, 0x20000]
        .into_iter()
        .flat_map(u32::to_be_bytes)
        .collect::<Vec<_>>();
    let data = make_font(false, vec![(b"morx", morx), (b"feat", feat)]);
    for (feature, expected) in [
        (b"liga[1:3]=1".as_slice(), vec![A, B, B, A]),
        (b"liga=1", vec![B; 4]),
        (b"liga=0", vec![A; 4]),
        (b"liga[2:2]=1", vec![A; 4]),
    ] {
        let glyphs = run(
            &data,
            "aaaa",
            Run {
                features: vec![Feature::parse(feature).unwrap()],
                ..Run::default()
            },
        );
        assert_eq!(
            glyphs
                .glyph_infos()
                .iter()
                .map(|i| i.glyph)
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn adr0060_i2_aat_state_stops_at_a_nonadvancing_cycle_and_rejects_a_short_entry() {
    // Extended rearrangement machine: the only row loops without consuming a glyph.
    let words = [
        0x0002_0000u32,
        1,
        1,
        64,
        0,
        1,
        48,
        0,
        1,
        4,
        16,
        24,
        32,
        0x0008_0001,
        0x0001_0001,
        0,
        0,
        0x0000_4000,
    ];
    let mut morx: Vec<_> = words.into_iter().flat_map(u32::to_be_bytes).collect();
    let check = |table, expected| {
        let data = make_font(false, vec![(b"morx", table)]);
        let font = Font::new(&data, 0).unwrap();
        let properties = ResolvedProperties {
            direction: Direction::Rtl,
            script: Script::from_iso15924(b"Arab"),
            language: None,
        };
        assert_eq!(
            ShapePlan::new(font.default_instance(), properties, &[]).shaper(),
            expected
        );
        assert_eq!(glyphs(&run(&data, "a", Run::default())), [(A, 0)]);
    };
    check(morx.clone(), sofel_shape::Shaper::Dumber);
    morx.pop();
    check(morx, sofel_shape::Shaper::Arabic);
}

#[test]
fn adr0060_i1_legacy_kern_format3_class_matrix() {
    let mut kern = vec![0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 28, 0, 3, 0, 0];
    kern.extend_from_slice(&[
        0, 3, 2, 2, 2, 0, 0, 0, 0xff, 0xd8, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1,
    ]);
    let data = make_font(false, vec![(b"kern", kern)]);
    assert_eq!(advances(&run(&data, "ab", Run::default())), [490, 500]);
    assert_eq!(advances(&run(&data, "ba", Run::default())), [520, 510]);
}

#[test]
fn adr0060_i1_kerx6_word_width_and_tuple_offsets() {
    for long in [false, true] {
        for tuple in [false, true] {
            let width = if long { 4 } else { 2 };
            let mut sub = vec![0; 36];
            sub[7] = 6;
            sub[11] = u8::from(tuple);
            sub[15] = u8::from(long);
            sub[17] = 2;
            sub[19] = 2;
            for (field, glyph, value) in [(20, 1, 2u32), (24, 2, 1)] {
                let offset = sub.len() as u32;
                sub[field..field + 4].copy_from_slice(&offset.to_be_bytes());
                sub.extend_from_slice(&[0, 8, 0, glyph, 0, 1]);
                sub.extend_from_slice(&value.to_be_bytes()[4 - width..]);
            }
            let offset = sub.len() as u32;
            sub[28..32].copy_from_slice(&offset.to_be_bytes());
            for value in [0i32, 0, 0, if tuple { 2 } else { -40 }] {
                sub.extend_from_slice(&value.to_be_bytes()[4 - width..]);
            }
            if tuple {
                let offset = sub.len() as u32;
                sub[32..36].copy_from_slice(&offset.to_be_bytes());
                sub.extend_from_slice(&[0, 0, 0xff, 0xd8]);
            }
            let len = sub.len() as u32;
            sub[..4].copy_from_slice(&len.to_be_bytes());
            let mut kerx = vec![0, 2, 0, 0, 0, 0, 0, 1];
            kerx.extend_from_slice(&sub);
            let data = make_font(false, vec![(b"kerx", kerx)]);
            let glyphs = run(&data, "ab", Run::default());
            assert_eq!(advances(&glyphs), [490, 500], "{long} {tuple}");
            assert_eq!(glyphs.glyph_positions()[1].x_offset, -20);
        }
    }
}

fn kerx_ab_pair() -> Vec<u8> {
    let mut pair = vec![0; 28];
    pair[..4].copy_from_slice(&34u32.to_be_bytes());
    pair[15] = 1;
    pair.extend_from_slice(&[0, 1, 0, 2, 0xff, 0xd8]);
    pair
}

#[test]
fn adr0060_i1_i2_unknown_kerx_does_not_hide_valid_pair() {
    let pair = kerx_ab_pair();
    for length in [11, 12, 13] {
        let mut unknown = [0; 12];
        unknown[3] = length;
        unknown[7] = 255;
        for first in [true, false] {
            let mut table = vec![0, 2, 0, 0, 0, 0, 0, 2];
            for sub in if first {
                [&unknown[..], &pair]
            } else {
                [&pair[..], &unknown]
            } {
                table.extend_from_slice(sub);
            }
            let data = make_font(false, vec![(b"kerx", table)]);
            let glyphs = run(&data, "ab", Run::default());
            let offset = if length == 12 { -20 } else { 0 };
            assert_eq!(
                glyphs.glyph_positions()[1].x_offset,
                offset,
                "{length} {first}"
            );
        }
    }
}

#[test]
fn adr0060_i2_kerx_v3_requires_valid_glyph_coverage() {
    let mut table = vec![0, 3, 0, 0, 0, 0, 0, 1];
    let pair = kerx_ab_pair();
    table.extend_from_slice(&pair);
    for (coverage, offset) in [
        (&[][..], 0),
        (&[0, 0, 0], 0),
        (&[0, 0, 0, 0], -20),
        (&[255; 4], -20),
        (&[0, 0, 0, 4], 0),
    ] {
        let mut kerx = table.clone();
        kerx.extend_from_slice(coverage);
        let data = make_font(false, vec![(b"kerx", kerx)]);
        let glyphs = run(&data, "ab", Run::default());
        assert_eq!(glyphs.glyph_positions()[1].x_offset, offset, "{coverage:?}");
    }
}

#[test]
fn adr0060_i1_aat_selects_kerx_and_gpos_per_feature() {
    for morx in [false, true] {
        for feature in [b"kern", b"dist"] {
            let gpos = simple_layout(&[feature], vec![lookup(2, 0, vec![pair_pos(1, 2, -50)])]);
            let gsub = simple_layout(
                &[b"liga"],
                vec![lookup(1, 0, vec![single_subst(&[(1, 1)])])],
            );
            let mut kerx = vec![0, 2, 0, 0, 0, 0, 0, 1];
            kerx.extend(kerx_ab_pair());
            let mut tables = vec![(b"GPOS", gpos), (b"GSUB", gsub), (b"kerx", kerx)];
            if morx {
                tables.push((
                    b"morx",
                    [0x0002_0000u32, 1, 0, 16, 0, 0]
                        .into_iter()
                        .flat_map(u32::to_be_bytes)
                        .collect(),
                ));
            }
            let data = make_font(false, tables);
            let glyphs = run(&data, "ab", Run::default());
            let (adv, offset) = if morx {
                ([490, 500], -20)
            } else {
                ([460, 520], 0)
            };
            assert_eq!(advances(&glyphs), adv);
            assert_eq!(glyphs.glyph_positions()[1].x_offset, offset);
            assert_eq!(glyphs.glyph_infos()[1].flags.0, 1);
        }
    }
}

#[test]
fn adr0060_i1_trak_point_size_boundaries_with_and_without_stat() {
    // Horizontal normal track: +60 at 8 pt, -20 at 16 pt.
    let mut trak = vec![
        0, 1, 0, 0, 0, 0, 0, 12, 0, 0, 0, 0, 0, 1, 0, 2, 0, 0, 0, 28, 0, 0, 0, 0, 0, 0, 0, 36,
    ];
    trak.extend((8i32 << 16).to_be_bytes());
    trak.extend((16i32 << 16).to_be_bytes());
    trak.extend(60i16.to_be_bytes());
    trak.extend((-20i16).to_be_bytes());
    for stat in [false, true] {
        let mut tables = vec![(b"trak", trak.clone())];
        if stat {
            tables.push((
                b"STAT",
                vec![0, 1, 0, 1, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2],
            ));
        }
        let bytes = make_font(false, tables);
        for (size, adjustment) in [
            (0., 20),
            (7.9, 60),
            (8., 60),
            (8.1, 59),
            (15.9, -19),
            (16., -20),
            (16.1, -20),
        ] {
            let scale = Scale::new(HbScale::new(1000, 1000, 1000).with_ptem(size), 0, 0);
            let result = run(
                &bytes,
                "ab",
                Run {
                    scale: Some(scale),
                    ..Run::default()
                },
            );
            let extra = if stat { adjustment } else { 0 };
            assert_eq!(
                advances(&result),
                [510 + extra, 520 + extra],
                "{stat} {size}"
            );
        }
    }
}

#[test]
fn adr0060_i1_aat_marks_the_whole_buffer_unsafe_to_concat() {
    let morx = [0x0002_0000u32, 1, 0, 16, 0, 0]
        .into_iter()
        .flat_map(u32::to_be_bytes)
        .collect::<Vec<_>>();
    let mut kerx = vec![0, 2, 0, 0, 0, 0, 0, 1];
    kerx.extend(kerx_ab_pair());
    for table in [(b"morx", morx), (b"kerx", kerx)] {
        let data = make_font(false, vec![table]);
        for len in [1, 255, 256] {
            let text = "a".repeat(len);
            let g = run(
                &data,
                &text,
                Run {
                    flags: BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                    ..Run::default()
                },
            );
            assert_eq!(g.glyph_infos().len(), len);
            assert!(
                g.glyph_infos()
                    .iter()
                    .all(|g| g.flags == GlyphFlags::UNSAFE_TO_CONCAT)
            );
        }
    }
}

/// GDEF 1.0 with a format 2 GlyphClassDef of `ranges` and a format 2
/// MarkAttachClassDef of `attach`.
fn gdef_with_attach(ranges: &[(u16, u16, u16)], attach: &[(u16, u16, u16)]) -> Vec<u8> {
    use support::build::Buf;
    let class_def = |ranges: &[(u16, u16, u16)]| {
        let mut b = Buf::new().u16(2).u16(ranges.len() as u16);
        for &(first, last, class) in ranges {
            b = b.u16(first).u16(last).u16(class);
        }
        b.done()
    };
    let classes = class_def(ranges);
    let attach = class_def(attach);
    Buf::new()
        .u32(0x0001_0000)
        .u16(12)
        .u16(0)
        .u16(0)
        .u16(12 + classes.len() as u16)
        .bytes(&classes)
        .bytes(&attach)
        .done()
}

#[test]
fn adr0211_i2_indexed_glyph_classes_preserve_shaping_output() {
    // Glyphs: 1 'a' and 2 'b' are bases, 3 U+0300 is a mark of attach
    // class 1, 4 U+0301 a mark of attach class 2, and 5 a ligature. GSUB
    // turns 'b' into the U+0301 mark and the two marks into the
    // ligature glyph; GPOS attaches marks of attach class 1 only.
    let make_font = |extra_range: bool| {
        let mut ranges = vec![(1, 2, 1), (3, 4, 3), (5, 5, 2)];
        if extra_range {
            // A class 0 range that widens the table past 16,384 glyph
            // ids: the plan keeps the ClassDef lookup.
            ranges.push((20_000, 20_000, 0));
        }
        let gsub = simple_layout(
            &[b"ccmp", b"liga"],
            vec![
                support::lookup(1, 0, vec![support::single_subst(&[(2, 4)])]),
                support::lookup(4, 0, vec![support::ligature_subst(3, &[(&[4], 5)])]),
            ],
        );
        let gpos = simple_layout(
            &[b"mark"],
            vec![support::lookup(
                4,
                0x0100,
                vec![support::mark_base(&[(3, 10, 20)], &[(1, 300, 400)])],
            )],
        );
        support::font(
            6,
            &[
                (u32::from('a'), 1),
                (u32::from('b'), 2),
                (0x300, 3),
                (0x301, 4),
            ],
            &[500, 600, 0, 0, 700],
            vec![
                (b"GDEF", gdef_with_attach(&ranges, &[(3, 3, 1), (4, 4, 2)])),
                (b"GSUB", gsub),
                (b"GPOS", gpos),
            ],
        )
    };
    let indexed = make_font(false);
    let direct = make_font(true);
    for input in [
        "a\u{0300}",
        "a\u{0301}\u{0300}",
        "ab\u{0300}",
        "a\u{0300}\u{0301}",
        "b",
        "",
    ] {
        let shape = |bytes| {
            run(
                bytes,
                input,
                Run {
                    flags: BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                    ..Run::default()
                },
            )
        };
        let (indexed, direct) = (shape(&indexed), shape(&direct));
        assert_eq!(indexed.glyph_infos(), direct.glyph_infos(), "{input:?}");
        assert_eq!(
            indexed.glyph_positions(),
            direct.glyph_positions(),
            "{input:?}"
        );
        if input == "a\u{0300}" {
            // The mark is attached: base anchor 300 minus mark anchor 10,
            // back over the 600 advance of glyph 1.
            assert_eq!(indexed.glyph_positions()[1].x_offset, 290 - 600);
        }
    }
}
