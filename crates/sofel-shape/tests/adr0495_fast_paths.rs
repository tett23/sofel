//! Parity tests for root ADR 0495 (`apply_lazy_other_gsub` `GSUB Multiple`
//! caching gated on `c.parsed_cache.is_some()`).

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

fn gdef_base_and_mark() -> Vec<u8> {
    let cd = Buf::new()
        .u16(2)
        .u16(4)
        .u16(10)
        .u16(10)
        .u16(1)
        .u16(11)
        .u16(11)
        .u16(1)
        .u16(12)
        .u16(12)
        .u16(1)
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
        .bytes(&cd)
        .done()
}

#[test]
fn adr0495_i1_gsub_multiple_short_and_long_parsed_cache_parity() {
    // Glyphs: 10='a' (expands to [11, 20, 12]), 11='b' (base), 12='c' (base), 20=mark.
    let gdef = gdef_base_and_mark();
    let mult_sub = support::multiple_subst(10, &[11, 20, 12]);
    let gsub = support::simple_layout(&[b"ccmp"], vec![support::lookup(2, 0, vec![mult_sub])]);
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0,
            vec![support::mark_base(&[(20, 5, 15)], &[(11, 120, 300)])],
        )],
    );
    let bytes = support::font(
        32,
        &[(0x0061, 10), (0x0062, 11), (0x0063, 12), (0x0300, 20)],
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let short_1 = vec![(0x0061, 0)];
    let short_8: Vec<(u32, u32)> = (0..8u32)
        .map(|i| (if i % 2 == 0 { 0x0061 } else { 0x0062 }, i))
        .collect();
    let short_15: Vec<(u32, u32)> = (0..15u32)
        .map(|i| (if i % 2 == 0 { 0x0061 } else { 0x0062 }, i))
        .collect();
    let long_16: Vec<(u32, u32)> = (0..16u32)
        .map(|i| (if i % 2 == 0 { 0x0061 } else { 0x0062 }, i))
        .collect();
    let long_32: Vec<(u32, u32)> = (0..32u32)
        .map(|i| (if i % 3 == 0 { 0x0061 } else { 0x0063 }, i))
        .collect();

    for (label, chars) in [
        ("short_1", &short_1),
        ("short_8", &short_8),
        ("short_15", &short_15),
        ("long_16", &long_16),
        ("long_32", &long_32),
    ] {
        for cl in [
            ClusterLevel::MonotoneGraphemes,
            ClusterLevel::MonotoneCharacters,
            ClusterLevel::Characters,
            ClusterLevel::Graphemes,
        ] {
            let mut warm_buf = UnicodeBuffer::new();
            for pass in 0..3 {
                let (got, next) = collect_shaped(
                    &font,
                    &lazy,
                    chars,
                    cl,
                    BufferFlags::DEFAULT,
                    Some(warm_buf),
                );
                warm_buf = next;
                let (exp_eager, _) =
                    collect_shaped(&font, &eager, chars, cl, BufferFlags::DEFAULT, None);
                let (exp_unsafe, _) = collect_shaped(
                    &font,
                    &lazy,
                    chars,
                    cl,
                    BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                    None,
                );
                assert_eq!(got, exp_eager, "{label} pass={pass} cl={cl:?} vs eager");
                assert_eq!(got, exp_unsafe, "{label} pass={pass} cl={cl:?} vs unsafe");
            }
        }
    }
}
