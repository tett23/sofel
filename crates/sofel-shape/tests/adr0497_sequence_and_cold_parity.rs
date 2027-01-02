//! Parity tests for root ADR 0497 I4 (`apply_sequence` hoisted GDEF sync and base props).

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
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(BufferFlags::DEFAULT);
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
            x_adv: p.x_advance,
            y_adv: p.y_advance,
            x_off: p.x_offset,
            y_off: p.y_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

fn gdef_base_and_mark_component() -> Vec<u8> {
    // Glyph 10 = base (1), 11 = base (1), 12 = ligature (2), 20 = mark (3).
    let g_cd = Buf::new()
        .u16(2)
        .u16(3)
        .u16(10)
        .u16(11)
        .u16(1)
        .u16(12)
        .u16(12)
        .u16(2)
        .u16(20)
        .u16(20)
        .u16(3)
        .done();
    Buf::new()
        .u32(0x0001_0000)
        .u16(12)
        .u16(0)
        .u16(0)
        .u16(0)
        .bytes(&g_cd)
        .done()
}

#[test]
fn adr0497_i4_apply_sequence_hoisted_sync_and_props_parity() {
    // Test both with GDEF (has_glyph_classes = true, where a MultipleSubst component is a MARK
    // so HAS_MARKS and subsequent MarkBase attachment must match) and without GDEF (false,
    // including ligature->sequence where klass = BASE_GLYPH vs non-ligature klass = 0),
    // with > 64 GSUB lookups (present.len() > 1 -> note_glyph path) and fresh buffers
    // (lazy_cache == None on the first run, warm on subsequent runs).
    for with_gdef in [true, false] {
        let sub_liga = support::ligature_subst(10, &[(&[11], 12)]);
        let sub_mult_2 = support::multiple_subst(10, &[11, 20]);
        let sub_mult_4 = support::multiple_subst(12, &[11, 20, 11, 20]);
        let mut gsub_lookups: Vec<_> = (0..62)
            .map(|_| support::lookup(1, 0, vec![support::single_subst(&[(30, 31)])]))
            .collect();
        gsub_lookups.push(support::lookup(4, 0, vec![sub_liga]));
        gsub_lookups.push(support::lookup(2, 0, vec![sub_mult_2]));
        gsub_lookups.push(support::lookup(2, 0, vec![sub_mult_4]));
        let gsub = support::layout(
            &[(b"arab", vec![support::lang(None, &[0, 1])])],
            &[(b"liga", vec![62]), (b"ccmp", vec![63, 64])],
            &gsub_lookups,
        );
        let mark0 = support::mark_base(&[(20, 5, 10)], &[(11, 100, 300)]);
        let gpos = support::layout(
            &[(b"arab", vec![support::lang(None, &[0])])],
            &[(b"mark", vec![0])],
            &[support::lookup(4, 0, vec![mark0])],
        );
        let mut tables = vec![(b"GSUB", gsub), (b"GPOS", gpos)];
        if with_gdef {
            tables.push((b"GDEF", gdef_base_and_mark_component()));
        }
        let bytes = support::font(
            32,
            &[(0x0628, 10), (0x062A, 11), (0x062B, 12), (0x0650, 20)],
            &[500; 32],
            tables,
        );
        let font = Font::new(&bytes, 0).expect("font");
        let props = ResolvedProperties {
            direction: Direction::Rtl,
            script: Script::from_iso15924(b"Arab"),
            language: None,
        };
        let lazy_plan = ShapePlan::new(font.default_instance(), props, &[]);
        let eager_plan = lazy_plan.clone().with_eager_lookups();
        let chars = &[(0x0628, 0), (0x062A, 1), (0x0628, 2)];

        // Run 0 uses a fresh buffer (`lazy_cache == None`); runs 1..8 reuse warm `lazy_cache`.
        let (l0, _) = collect_shaped(&font, &lazy_plan, chars, None);
        let (e0, _) = collect_shaped(&font, &eager_plan, chars, None);
        assert_eq!(
            l0, e0,
            "fresh lazy_cache=None mismatch with_gdef={with_gdef}"
        );

        let mut lazy_buf = None;
        let mut eager_buf = None;
        for _ in 0..8 {
            let (l, lb) = collect_shaped(&font, &lazy_plan, chars, lazy_buf.take());
            let (e, eb) = collect_shaped(&font, &eager_plan, chars, eager_buf.take());
            assert_eq!(l, e, "apply_sequence mismatch with_gdef={with_gdef}");
            lazy_buf = Some(lb);
            eager_buf = Some(eb);
        }
    }
}
