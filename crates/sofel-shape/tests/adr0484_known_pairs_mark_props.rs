//! Invariant tests for ADR 0484 (`apply_present_inner` GPOS mark-only
//! `lookup_props` mask when `HAS_MARKS == 0`).

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod support;

use sofel_font::{Font, HbScale};
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::build::Buf;
use support::{font, lang, layout, lookup, pair_pos};

fn gdef_with_mark_sets(
    classes: &[(u16, u16)],
    mark_attach: &[(u16, u16)],
    mark_sets: &[&[u16]],
) -> Vec<u8> {
    let mut cd = classes.to_vec();
    cd.sort();
    let mut cd_buf = Buf::new().u16(2).u16(cd.len() as u16);
    for (g, c) in &cd {
        cd_buf = cd_buf.u16(*g).u16(*g).u16(*c);
    }
    let glyph_class_bytes = cd_buf.done();

    let mut ma = mark_attach.to_vec();
    ma.sort();
    let mut ma_buf = Buf::new().u16(2).u16(ma.len() as u16);
    for (g, c) in &ma {
        ma_buf = ma_buf.u16(*g).u16(*g).u16(*c);
    }
    let mark_attach_bytes = ma_buf.done();

    let covs: Vec<Vec<u8>> = mark_sets.iter().map(|s| support::coverage(s)).collect();
    let mut mgs = Buf::new().u16(1).u16(covs.len() as u16);
    let mut mgs_off = 4 + 4 * covs.len();
    for c in &covs {
        mgs = mgs.u32(mgs_off as u32);
        mgs_off += c.len();
    }
    for c in &covs {
        mgs = mgs.bytes(c);
    }
    let mgs_bytes = mgs.done();

    let header_len = 14usize;
    let gc_off = header_len;
    let ma_off = gc_off + glyph_class_bytes.len();
    let mgs_off = ma_off + mark_attach_bytes.len();
    Buf::new()
        .u32(0x0001_0002)
        .u16(gc_off as u16)
        .u16(0)
        .u16(0)
        .u16(ma_off as u16)
        .u16(mgs_off as u16)
        .bytes(&glyph_class_bytes)
        .bytes(&mark_attach_bytes)
        .bytes(&mgs_bytes)
        .done()
}

struct ShapedOut {
    infos: Vec<(u32, u32, u32)>,
    pos: Vec<(i32, i32, i32, i32)>,
    buf: UnicodeBuffer,
}

fn collect_out(out: sofel_shape::GlyphBuffer) -> ShapedOut {
    let infos: Vec<_> = out
        .glyph_infos()
        .iter()
        .map(|i| (i.glyph, i.cluster, i.flags.0))
        .collect();
    let pos: Vec<_> = out
        .glyph_positions()
        .iter()
        .map(|p| (p.x_advance, p.y_advance, p.x_offset, p.y_offset))
        .collect();
    ShapedOut {
        infos,
        pos,
        buf: out.into_unicode(),
    }
}

fn shape_cold_and_warm_vs_eager(font_bytes: &[u8], warmup: &[&str], inputs: &[&str]) {
    let f = Font::for_shaping(font_bytes, 0).expect("valid test font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        language: None,
        direction: Direction::Ltr,
    };
    let eager_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]).with_eager_lookups();

    for text in inputs {
        let cold_plan = ShapePlan::new(f.default_instance(), props.clone(), &[]);
        let mut cold_buf = UnicodeBuffer::new();
        cold_buf.set_flags(BufferFlags::default());
        cold_buf.push_utf8(text.as_bytes(), 0, None);
        let cold = collect_out(shape(f.default_instance(), &scale, &cold_plan, cold_buf));

        let mut eager_buf = UnicodeBuffer::new();
        eager_buf.set_flags(BufferFlags::default());
        eager_buf.push_utf8(text.as_bytes(), 0, None);
        let eager = collect_out(shape(f.default_instance(), &scale, &eager_plan, eager_buf));

        assert_eq!(cold.infos, eager.infos, "cold info mismatch for {text:?}");
        assert_eq!(cold.pos, eager.pos, "cold pos mismatch for {text:?}");
    }

    let lazy_plan = ShapePlan::new(f.default_instance(), props, &[]);
    let mut lazy_buf = UnicodeBuffer::new();
    for w in warmup {
        lazy_buf.set_flags(BufferFlags::default());
        lazy_buf.push_utf8(w.as_bytes(), 0, None);
        let out = shape(f.default_instance(), &scale, &lazy_plan, lazy_buf);
        lazy_buf = out.into_unicode();
    }

    for text in inputs {
        lazy_buf.set_flags(BufferFlags::default());
        lazy_buf.push_utf8(text.as_bytes(), 0, None);
        let lazy = collect_out(shape(f.default_instance(), &scale, &lazy_plan, lazy_buf));
        lazy_buf = lazy.buf;

        let mut eager_buf = UnicodeBuffer::new();
        eager_buf.set_flags(BufferFlags::default());
        eager_buf.push_utf8(text.as_bytes(), 0, None);
        let eager = collect_out(shape(f.default_instance(), &scale, &eager_plan, eager_buf));

        assert_eq!(lazy.infos, eager.infos, "warm info mismatch for {text:?}");
        assert_eq!(lazy.pos, eager.pos, "warm pos mismatch for {text:?}");
    }
}

#[test]
fn adr0484_i1_known_pairs_mark_only_props_when_no_marks_and_fallbacks() {
    // 'a'->10 (base), 'b'->11 (base), 'c'->12 (ligature), 'm'->13 (mark class 1), 'n'->14 (mark class 2)
    let map = [(0x61, 10), (0x62, 11), (0x63, 12), (0x6D, 13), (0x6E, 14)];
    let gdef_t = gdef_with_mark_sets(
        &[(10, 1), (11, 1), (12, 2), (13, 3), (14, 3)],
        &[(13, 1), (14, 2)],
        &[&[13]],
    );

    // Lookup 0: PairPos with IGNORE_MARKS (0x0008), kern (10, 11) -> -50
    let l0_ignore_marks = lookup(2, 0x0008, vec![pair_pos(10, 11, -50)]);
    // Lookup 1: PairPos with MARK_ATTACHMENT_TYPE=1 (0x0100), kern (11, 10) -> -30
    let l1_mark_attach = lookup(2, 0x0100, vec![pair_pos(11, 10, -30)]);
    // Lookup 2: PairPos with USE_MARK_FILTERING_SET (mark_set=0), kern (10, 10) -> -20
    let mut l2_mark_set = lookup(2, 0x0010, vec![pair_pos(10, 10, -20)]);
    l2_mark_set.mark_set = Some(0);
    // Lookup 3: PairPos with IGNORE_BASE_GLYPHS | IGNORE_MARKS (0x000A), kern (10, 12) -> -40
    // Must NOT enter apply_known_pairs even when HAS_MARKS == 0 because IGNORE_BASE_GLYPHS is set.
    let l3_ignore_base = lookup(2, 0x000A, vec![pair_pos(10, 12, -40)]);
    // Lookup 4: PairPos with IGNORE_LIGATURES | IGNORE_MARKS (0x000C), kern (12, 11) -> -25
    // Must NOT enter apply_known_pairs even when HAS_MARKS == 0 because IGNORE_LIGATURES is set.
    let l4_ignore_lig = lookup(2, 0x000C, vec![pair_pos(12, 11, -25)]);

    let gpos = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![0, 1, 2, 3, 4])],
        &[
            l0_ignore_marks,
            l1_mark_attach,
            l2_mark_set,
            l3_ignore_base,
            l4_ignore_lig,
        ],
    );
    let gsub = layout(&[(b"DFLT", vec![lang(None, &[])])], &[], &[]);
    let bytes = font(
        20,
        &map,
        &[500; 20],
        vec![(b"GDEF", gdef_t), (b"GPOS", gpos), (b"GSUB", gsub)],
    );

    let warmup = [
        "ababaabb",
        "aabbaabb",
        "abababab",
        "abababababab",
        "aacbcbab",
    ];
    // Alternate mark-free strings (HAS_MARKS == 0), mark-containing strings (HAS_MARKS != 0),
    // and base/ligature combinations that test IGNORE_BASE_GLYPHS / IGNORE_LIGATURES guards.
    let inputs = [
        "abaabacbacb",
        "ambanbmaam",
        "abaab",
        "amnbmaacbn",
        "abaaacbb",
    ];
    shape_cold_and_warm_vs_eager(&bytes, &warmup, &inputs);

    // Also verify kerning actually fired on mark-free input and ignored bases/ligatures on l3/l4.
    let f = Font::for_shaping(&bytes, 0).expect("valid font");
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let plan = ShapePlan::new(
        f.default_instance(),
        ResolvedProperties {
            script: Script::from_iso15924(b"Latn"),
            language: None,
            direction: Direction::Ltr,
        },
        &[],
    );
    let mut buf = UnicodeBuffer::new();
    for w in warmup {
        buf.push_utf8(w.as_bytes(), 0, None);
        buf = shape(f.default_instance(), &scale, &plan, buf).into_unicode();
    }
    buf.push_utf8(b"abacba", 0, None);
    let out = shape(f.default_instance(), &scale, &plan, buf);
    let advs: Vec<i32> = out.glyph_positions().iter().map(|p| p.x_advance).collect();
    // 'a' (before 'b'): 500 - 50 = 450; 'b' (before 'a'): 500 - 30 = 470;
    // 'a' (before 'c'): IGNORE_BASE_GLYPHS skips 'a' so 500; 'c' (before 'b'): IGNORE_LIGATURES skips 'c' so 500;
    // 'b' (before 'a'): 500 - 30 = 470; 'a': 500.
    assert_eq!(advs, vec![450, 470, 500, 500, 470, 500]);
}
