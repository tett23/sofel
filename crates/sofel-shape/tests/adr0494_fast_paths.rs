//! Parity tests for root ADR 0494 (`apply_known_marks` hoisted `last_base` and
//! `MarkMark` `MARK_ATTACHMENT_TYPE` / `USE_MARK_FILTERING_SET` lookup flags).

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
use support::LookupSpec;
use support::build::Buf;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    unsafe_to_break: bool,
    unsafe_to_concat: bool,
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
            unsafe_to_concat: i.flags.contains(GlyphFlags::UNSAFE_TO_CONCAT),
            x_adv: p.x_advance,
            y_adv: p.y_advance,
            x_off: p.x_offset,
            y_off: p.y_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

fn assert_warm_parity(
    label: &str,
    font: &Font<'_>,
    lazy: &ShapePlan,
    eager: &ShapePlan,
    chars: &[(u32, u32)],
) {
    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        let mut warm_buf = UnicodeBuffer::new();
        for pass in 0..3 {
            let (got, next) =
                collect_shaped(font, lazy, chars, cl, BufferFlags::DEFAULT, Some(warm_buf));
            warm_buf = next;
            let (exp_eager, _) = collect_shaped(font, eager, chars, cl, BufferFlags::DEFAULT, None);
            let (exp_unsafe, _) = collect_shaped(
                font,
                lazy,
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

fn gdef_with_mark_attach(classes: &[(u16, u16)], attach: &[(u16, u16)]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();

    let mut attach = attach.to_vec();
    attach.sort();
    let mut macd = Buf::new().u16(2).u16(attach.len() as u16);
    for (g, c) in &attach {
        macd = macd.u16(*g).u16(*g).u16(*c);
    }
    let macd = macd.done();

    let header = 12usize;
    let cd_off = header as u16;
    let macd_off = (header + cd.len()) as u16;
    Buf::new()
        .u32(0x0001_0000)
        .u16(cd_off)
        .u16(0)
        .u16(macd_off)
        .u16(0)
        .bytes(&cd)
        .bytes(&macd)
        .done()
}

#[test]
fn adr0494_i2_apply_known_marks_last_base_hoist_parity() {
    // Glyphs: 10='a' (base), 11='b' (base), 20=U+0300 (mark), 21=U+0301 (mark), 22=U+0302 (mark, uncached)
    let gdef = gdef_with_mark_attach(&[(10, 1), (11, 1), (20, 3), (21, 3), (22, 3)], &[]);
    let mb_sub = support::mark_base(
        &[(20, 10, 40), (21, 20, 60)],
        &[(10, 100, 200), (11, 150, 250)],
    );
    let gpos = support::simple_layout(&[b"mark"], vec![support::lookup(4, 0, vec![mb_sub])]);
    let bytes = support::font(
        32,
        &[
            (0x0061, 10),
            (0x0062, 11),
            (0x0300, 20),
            (0x0301, 21),
            (0x0302, 22),
        ],
        &[600; 32],
        vec![(b"GDEF", gdef), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let chars = [
        (0x0061, 0),
        (0x0300, 0),
        (0x0301, 0),
        (0x0062, 1),
        (0x0300, 1),
        (0x0302, 1),
        (0x0301, 1),
        (0x0061, 2),
        (0x0301, 2),
    ];
    assert_warm_parity("adr0494_last_base_hoist", &font, &lazy, &eager, &chars);
}

#[test]
fn adr0494_i2_apply_known_marks_mark_mark_attachment_type_parity() {
    // Glyphs: 10='a' (base), 20=U+0300 (mark, attach=1), 21=U+0301 (mark, attach=2), 22=U+0302 (mark, attach=1)
    let gdef = gdef_with_mark_attach(
        &[(10, 1), (20, 3), (21, 3), (22, 3)],
        &[(20, 1), (21, 2), (22, 1)],
    );
    // LookupFlag = MarkAttachmentType(1) << 8 = 0x0100 (props & USE_MARK_FILTERING_SET == 0)
    let mm_sub = support::mark_base(&[(22, 5, 15)], &[(20, 25, 45)]);
    let gpos = support::simple_layout(
        &[b"mkmk"],
        vec![LookupSpec {
            ty: 6,
            flag: 0x0100,
            mark_set: None,
            subtables: vec![mm_sub],
        }],
    );
    let bytes = support::font(
        32,
        &[(0x0061, 10), (0x0300, 20), (0x0301, 21), (0x0302, 22)],
        &[600; 32],
        vec![(b"GDEF", gdef), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let chars = [(0x0061, 0), (0x0300, 0), (0x0301, 0), (0x0302, 0)];
    assert_warm_parity("adr0494_mkmk_attach_type", &font, &lazy, &eager, &chars);
}

fn gdef_with_mark_sets(classes: &[(u16, u16)], mark_sets: &[&[u16]]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();

    let mut covs = Vec::new();
    for s in mark_sets {
        covs.push(support::coverage(s));
    }
    let mgs_header = 4 + 4 * mark_sets.len();
    let mut off = mgs_header;
    let mut mgs = Buf::new().u16(1).u16(mark_sets.len() as u16);
    for c in &covs {
        mgs = mgs.u32(off as u32);
        off += c.len();
    }
    let mut mgs = mgs.done();
    for c in covs {
        mgs.extend_from_slice(&c);
    }

    let cd_off = 14u16;
    let mgs_off = cd_off + cd.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(mgs_off)
        .bytes(&cd)
        .bytes(&mgs)
        .done()
}

#[test]
fn adr0494_i2_apply_known_marks_mark_filtering_set_parity() {
    // Glyphs: 10='a' (base), 20=U+0300 (in set 0), 21=U+0301 (NOT in set 0), 22=U+0302 (in set 0)
    let gdef = gdef_with_mark_sets(&[(10, 1), (20, 3), (21, 3), (22, 3)], &[&[20, 22]]);
    let mm_sub = support::mark_base(&[(22, 5, 15)], &[(20, 25, 45)]);
    let gpos = support::simple_layout(
        &[b"mkmk"],
        vec![LookupSpec {
            ty: 6,
            flag: 0,
            mark_set: Some(0),
            subtables: vec![mm_sub],
        }],
    );
    let bytes = support::font(
        32,
        &[(0x0061, 10), (0x0300, 20), (0x0301, 21), (0x0302, 22)],
        &[600; 32],
        vec![(b"GDEF", gdef), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).expect("font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let chars = [(0x0061, 0), (0x0300, 0), (0x0301, 0), (0x0302, 0)];
    assert_warm_parity("adr0494_mkmk_filter_set", &font, &lazy, &eager, &chars);
}
