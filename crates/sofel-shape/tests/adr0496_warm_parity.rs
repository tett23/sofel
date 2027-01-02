//! Parity tests for root ADR 0496 I4 (`apply_short_warm_gsub` with pauses and
//! `apply_known_marks` `lprops` filter).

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
    flags: BufferFlags,
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(flags);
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

fn gdef_with_mark_classes() -> Vec<u8> {
    // Glyph 10, 11 = base (1); 20 = mark (3, markAttachClass 1); 21 = mark (3, markAttachClass 2).
    let g_cd = Buf::new()
        .u16(2)
        .u16(3)
        .u16(10)
        .u16(11)
        .u16(1)
        .u16(20)
        .u16(20)
        .u16(3)
        .u16(21)
        .u16(21)
        .u16(3)
        .done();
    let m_cd = Buf::new()
        .u16(2)
        .u16(2)
        .u16(20)
        .u16(20)
        .u16(1)
        .u16(21)
        .u16(21)
        .u16(2)
        .done();
    let g_off = 12u16;
    let m_off = g_off + g_cd.len() as u16;
    Buf::new()
        .u32(0x0001_0000)
        .u16(g_off)
        .u16(0)
        .u16(0)
        .u16(m_off)
        .bytes(&g_cd)
        .bytes(&m_cd)
        .done()
}

#[test]
fn adr0496_i4_short_warm_with_pause_and_known_marks_props_parity() {
    // Arabic script exercises `Shaper::Arabic` (pauses between joining stages -> `with_pause`
    // in `apply_short_warm_gsub`), plus two MarkBase lookups: one with flag=0 and one with
    // markAttachClass=1 (0x0100).
    let gdef = gdef_with_mark_classes();
    let sub_init = support::single_subst(&[(10, 11)]);
    let sub_liga = support::ligature_subst(11, &[(&[11], 11)]);
    let gsub = support::layout(
        &[(b"arab", vec![support::lang(None, &[0, 1])])],
        &[(b"init", vec![0]), (b"liga", vec![1])],
        &[
            support::lookup(1, 0, vec![sub_init]),
            support::lookup(4, 0, vec![sub_liga]),
        ],
    );
    let mark0 = support::mark_base(&[(20, 5, 10), (21, 7, 14)], &[(11, 100, 300)]);
    let mark1 = support::mark_base(&[(20, 0, 20), (21, 0, 40)], &[(11, 120, 320)]);
    let gpos = support::layout(
        &[(b"arab", vec![support::lang(None, &[0])])],
        &[(b"mark", vec![0, 1])],
        &[
            support::lookup(4, 0, vec![mark0]),
            support::lookup(4, 0x0100, vec![mark1]),
        ],
    );
    let bytes = support::font(
        32,
        &[(0x0628, 10), (0x062A, 11), (0x0650, 20), (0x064E, 21)],
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Arab"),
        language: None,
    };
    let lazy_plan = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager_plan = lazy_plan.clone().with_eager_lookups();

    let chars = &[(0x0628, 0), (0x0650, 0), (0x062A, 1), (0x064E, 1)];
    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        let mut lazy_buf = None;
        let mut eager_buf = None;
        let mut unsafe_buf = None;
        for _run in 0..8 {
            let (l, lb) = collect_shaped(
                &font,
                &lazy_plan,
                chars,
                cl,
                BufferFlags::DEFAULT,
                lazy_buf.take(),
            );
            let (e, eb) = collect_shaped(
                &font,
                &eager_plan,
                chars,
                cl,
                BufferFlags::DEFAULT,
                eager_buf.take(),
            );
            let (u, ub) = collect_shaped(
                &font,
                &lazy_plan,
                chars,
                cl,
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                unsafe_buf.take(),
            );
            assert_eq!(l, e, "lazy vs eager mismatch for {cl:?}");
            assert_eq!(l.len(), u.len());
            for (lg, ug) in l.iter().zip(u.iter()) {
                assert_eq!(lg.glyph, ug.glyph);
                assert_eq!(lg.cluster, ug.cluster);
                assert_eq!(lg.x_adv, ug.x_adv);
                assert_eq!(lg.y_adv, ug.y_adv);
                assert_eq!(lg.x_off, ug.x_off);
                assert_eq!(lg.y_off, ug.y_off);
            }
            lazy_buf = Some(lb);
            eager_buf = Some(eb);
            unsafe_buf = Some(ub);
        }
    }
}
