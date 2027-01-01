//! Cold and warm reused-buffer shaping parity vs `ShapePlan::with_eager_lookups()`
//! for root ADR 0481 `Extension` (GSUB 7 / GPOS 9) lookups.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_font::read::{gpos, gsub};
use sofel_shape::{
    BufferFlags, Direction, GlyphInfo, GlyphPosition, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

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

fn to_shaped(infos: &[GlyphInfo], positions: &[GlyphPosition]) -> Vec<ShapedGlyph> {
    infos
        .iter()
        .zip(positions.iter())
        .map(|(i, p)| ShapedGlyph {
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

fn shape_out(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    cps: &[u32],
    reusable: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let mut buf = reusable.unwrap_or_default();
    buf.clear();
    buf.set_flags(BufferFlags::DEFAULT);
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
    let out = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    let shaped = to_shaped(out.glyph_infos(), out.glyph_positions());
    (shaped, out.into_unicode())
}

#[test]
fn adr0481_i1_extension_cold_and_warm_buffer_eager_parity() {
    let map: &[(u32, u16)] = &[(0x0061, 1), (0x0062, 2), (0x0063, 3), (0x0301, 4)];
    let advances = vec![500u16; 10];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 3), (5, 1), (6, 2)]);
    let gsub_bytes = support::simple_layout(
        &[b"liga", b"ccmp"],
        vec![
            support::lookup(
                gsub::EXTENSION,
                0,
                vec![support::build::extension(
                    gsub::SINGLE,
                    support::single_subst(&[(1, 5)]),
                )],
            ),
            support::lookup(
                gsub::EXTENSION,
                0,
                vec![support::build::extension(
                    gsub::LIGATURE,
                    support::ligature_subst(5, &[(&[2], 6)]),
                )],
            ),
        ],
    );
    let gpos_bytes = support::simple_layout(
        &[b"kern", b"mark"],
        vec![
            support::lookup(
                gpos::EXTENSION,
                0,
                vec![support::build::extension(
                    gpos::PAIR,
                    support::pair_pos(6, 3, -30),
                )],
            ),
            support::lookup(
                gpos::EXTENSION,
                0,
                vec![support::build::extension(
                    gpos::MARK_BASE,
                    support::mark_base(&[(4, 10, 20)], &[(6, 250, 400)]),
                )],
            ),
        ],
    );
    let bytes = support::font(
        10,
        map,
        &advances,
        vec![
            (b"GDEF", gdef),
            (b"GSUB", gsub_bytes),
            (b"GPOS", gpos_bytes),
        ],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let inst = font.default_instance();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy_plan = ShapePlan::new(inst, props.clone(), &[]);
    let eager_plan = ShapePlan::new(inst, props, &[]).with_eager_lookups();

    let short_run = [0x0061u32, 0x0062, 0x0301, 0x0063];
    let long_run: Vec<u32> = std::iter::repeat_n(short_run.as_slice(), 6)
        .flatten()
        .copied()
        .collect();

    let mut lazy_warm: Option<UnicodeBuffer> = None;
    let mut eager_warm: Option<UnicodeBuffer> = None;
    for cps in [
        short_run.as_slice(),
        long_run.as_slice(),
        short_run.as_slice(),
    ] {
        let (lc, _) = shape_out(&font, &lazy_plan, cps, None);
        let (ec, _) = shape_out(&font, &eager_plan, cps, None);
        assert_eq!(lc, ec, "cold lazy vs eager mismatch");

        let (lw, next_l) = shape_out(&font, &lazy_plan, cps, lazy_warm);
        let (ew, next_e) = shape_out(&font, &eager_plan, cps, eager_warm);
        lazy_warm = Some(next_l);
        eager_warm = Some(next_e);
        assert_eq!(lw, ew, "warm reused-buffer lazy vs eager mismatch");
    }
}
