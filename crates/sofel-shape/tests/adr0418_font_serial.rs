//! Reused-buffer font identification tests for ADR 0418 I1.
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::var::{Location, Variation};
use sofel_shape::{
    Direction, GlyphInfo, GlyphPosition, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;

type Line = Vec<(u32, i32, i32)>;

const CMAP: [(u32, u16); 4] = [(0x61, 1), (0x62, 2), (0x63, 3), (0x64, 4)];
const ADVANCES: [u16; 5] = [500, 510, 520, 530, 540];

fn latn_props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

fn wght_location<'a>(font: &Font<'a>, value: f32) -> Location<'a> {
    Location::new(
        font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value,
        }],
    )
}

fn shape_with_plan(
    bytes: &[u8],
    plan: &ShapePlan<'_>,
    wght: Option<f32>,
    text: &str,
    mut buffer: UnicodeBuffer,
) -> (Line, UnicodeBuffer) {
    let font = Font::new(bytes, 0).unwrap();
    let loc = wght.map(|v| wght_location(&font, v));
    let instance = match loc.as_ref() {
        Some(l) => font.instance(l),
        None => font.default_instance(),
    };
    buffer.push_utf8(text.as_bytes(), 0, None);
    let g = shape(instance, &Scale::unscaled(&font), plan, buffer);
    let out = g
        .glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| (i.glyph, p.x_advance, p.x_offset))
        .collect();
    (out, g.into_unicode())
}

fn line(
    bytes: &[u8],
    wght: Option<f32>,
    text: &str,
    buffer: UnicodeBuffer,
) -> (Line, UnicodeBuffer) {
    let font = Font::new(bytes, 0).unwrap();
    let loc = wght.map(|v| wght_location(&font, v));
    let instance = match loc.as_ref() {
        Some(l) => font.instance(l),
        None => font.default_instance(),
    };
    let plan = ShapePlan::new(instance, latn_props(), &[]);
    shape_with_plan(bytes, &plan, wght, text, buffer)
}

fn shape_full(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    wght: Option<f32>,
    text: &str,
    mut buffer: UnicodeBuffer,
) -> (Vec<GlyphInfo>, Vec<GlyphPosition>, UnicodeBuffer) {
    let loc = wght.map(|v| wght_location(font, v));
    let instance = match loc.as_ref() {
        Some(l) => font.instance(l),
        None => font.default_instance(),
    };
    buffer.push_utf8(text.as_bytes(), 0, None);
    let g = shape(instance, &Scale::unscaled(font), plan, buffer);
    let infos = g.glyph_infos().to_vec();
    let positions = g.glyph_positions().to_vec();
    (infos, positions, g.into_unicode())
}

fn variable_font(adv_1: u16, hvar_delta_1: i16, gdef_delta: i16) -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 400 << 16, 900 << 16] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);

    // ItemVariationStore for HVAR (outer=0, inner=0 -> glyph 0, inner=1 -> glyph 1, ...).
    let mut hvar_store = vec![
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, 0, 2, 0, 1, 0, 1,
        0, 0,
    ];
    hvar_store.extend_from_slice(&0i16.to_be_bytes());
    hvar_store.extend_from_slice(&hvar_delta_1.to_be_bytes());
    let mut hvar = vec![0, 1, 0, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    hvar.extend_from_slice(&hvar_store);

    // GPOS SinglePos format 1 with x_advance=0 and VariationIndex(outer=0, inner=0) device table.
    let dev_var_idx = Buf::new().u16(0).u16(0).u16(0x8000).done();
    let cov = support::coverage(&[1]);
    let single_pos_var = Buf::new()
        .u16(1)
        .u16(10)
        .u16(0x0044)
        .i16(0)
        .u16(10 + cov.len() as u16)
        .bytes(&cov)
        .bytes(&dev_var_idx)
        .done();
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(1, 0, vec![single_pos_var])],
    );

    // GDEF 1.3 with GlyphClassDef + ItemVariationStore (outer=0, inner=0 -> gdef_delta at wght=500).
    let gdef_10 = support::gdef(&[(1, 1), (2, 1)]);
    let old_gcd_off = u16::from_be_bytes([gdef_10[4], gdef_10[5]]);
    let mut ivs = vec![
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, 0, 1, 0, 1, 0, 1,
        0, 0,
    ];
    ivs.extend_from_slice(&gdef_delta.to_be_bytes());
    let ivs_off = 18 + (gdef_10.len() - 12);
    let gdef = Buf::new()
        .u32(0x0001_0003)
        .u16(old_gcd_off + 6)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u32(ivs_off as u32)
        .bytes(&gdef_10[12..])
        .bytes(&ivs)
        .done();

    support::font(
        5,
        &CMAP,
        &[500, adv_1, 520, 530, 540],
        vec![
            (b"fvar", fvar),
            (b"HVAR", hvar),
            (b"GPOS", gpos),
            (b"GDEF", gdef),
        ],
    )
}

fn wrong_lengths(one: &[u8], two: &[u8], wght: Option<f32>) -> Vec<usize> {
    assert_eq!(one.len(), two.len());
    let mut bytes = one.to_vec();
    let lengths = [1usize, 2, 10, 40, 200, 4000];
    lengths
        .into_iter()
        .filter(|&target_len| {
            let text: String = "ab".chars().cycle().take(target_len).collect();
            bytes.copy_from_slice(one);
            let (_, mut buffer) = line(&bytes, wght, &text, UnicodeBuffer::new());
            for _ in 0..3 {
                buffer = line(&bytes, wght, &text, buffer).1;
            }
            bytes.copy_from_slice(two);
            let (got, _) = line(&bytes, wght, &text, buffer);
            let (want, _) = line(two, wght, &text, UnicodeBuffer::new());
            got != want
        })
        .collect()
}

#[test]
fn adr0418_i1_overwritten_memory_tables_match_fresh_buffer() {
    let plain = |map: &[(u32, u16)], adv: &[u16]| support::font(5, map, adv, vec![]);
    let gsub = |g: &[(u16, u16)]| {
        let t = support::simple_layout(
            &[b"ccmp"],
            vec![support::lookup(1, 0, vec![support::single_subst(g)])],
        );
        support::font(5, &CMAP, &ADVANCES, vec![(b"GSUB", t)])
    };
    let gpos = |a: u16, b: u16, x: i16| {
        let t = support::simple_layout(
            &[b"kern"],
            vec![support::lookup(2, 0, vec![support::pair_pos(a, b, x)])],
        );
        support::font(5, &CMAP, &ADVANCES, vec![(b"GPOS", t)])
    };
    let gdef = |c: u16| {
        let s = support::simple_layout(
            &[b"ccmp"],
            vec![support::lookup(
                1,
                8,
                vec![support::single_subst(&[(1, 3)])],
            )],
        );
        support::font(
            5,
            &CMAP,
            &ADVANCES,
            vec![(b"GSUB", s), (b"GDEF", support::gdef(&[(1, c), (2, 1)]))],
        )
    };
    let swapped = [(0x61, 2), (0x62, 1), (0x63, 3), (0x64, 4)];
    let cases = [
        (
            "cmap",
            plain(&CMAP, &ADVANCES),
            plain(&swapped, &ADVANCES),
            None,
        ),
        (
            "hmtx",
            plain(&CMAP, &ADVANCES),
            plain(&CMAP, &[500, 610, 620, 530, 540]),
            None,
        ),
        ("GSUB value", gsub(&[(1, 3)]), gsub(&[(1, 4)]), None),
        ("GSUB coverage", gsub(&[(1, 3)]), gsub(&[(2, 3)]), None),
        ("GPOS value", gpos(1, 2, -30), gpos(1, 2, -90), None),
        ("GPOS coverage", gpos(1, 2, -30), gpos(2, 1, -30), None),
        ("GDEF class", gdef(1), gdef(3), None),
        (
            "var hmtx",
            variable_font(510, 40, 0),
            variable_font(710, 40, 0),
            Some(500.0),
        ),
        (
            "var HVAR",
            variable_font(510, 40, 0),
            variable_font(510, 120, 0),
            Some(500.0),
        ),
        (
            "var GDEF IVS",
            variable_font(510, 40, 10),
            variable_font(510, 40, 75),
            Some(500.0),
        ),
    ];

    let mut bad = Vec::new();
    for (name, one, two, wght) in &cases {
        let wrong = wrong_lengths(one, two, *wght);
        if !wrong.is_empty() {
            bad.push((*name, wrong));
        }
    }
    assert!(bad.is_empty(), "stale cache mismatches: {bad:?}");
}

#[test]
fn adr0418_i1_alternating_two_fonts_matches_fresh_buffer() {
    let font_a_bytes = support::font(
        5,
        &CMAP,
        &ADVANCES,
        vec![
            (
                b"GSUB",
                support::simple_layout(
                    &[b"ccmp"],
                    vec![support::lookup(
                        1,
                        0,
                        vec![support::single_subst(&[(1, 3)])],
                    )],
                ),
            ),
            (
                b"GPOS",
                support::simple_layout(
                    &[b"kern"],
                    vec![support::lookup(2, 0, vec![support::pair_pos(1, 2, -30)])],
                ),
            ),
        ],
    );
    let font_b_bytes = support::font(
        5,
        &[(0x61, 2), (0x62, 1), (0x63, 3), (0x64, 4)],
        &[500, 610, 620, 530, 540],
        vec![
            (
                b"GSUB",
                support::simple_layout(
                    &[b"ccmp"],
                    vec![support::lookup(
                        1,
                        0,
                        vec![support::single_subst(&[(2, 4)])],
                    )],
                ),
            ),
            (
                b"GPOS",
                support::simple_layout(
                    &[b"kern"],
                    vec![support::lookup(2, 0, vec![support::pair_pos(2, 1, -80)])],
                ),
            ),
        ],
    );
    let font_a = Font::new(&font_a_bytes, 0).unwrap();
    let font_b = Font::new(&font_b_bytes, 0).unwrap();
    let plan_a = ShapePlan::new(font_a.default_instance(), latn_props(), &[]);
    let plan_b = ShapePlan::new(font_b.default_instance(), latn_props(), &[]);

    let mut buffer = UnicodeBuffer::new();
    for &len in &[1usize, 5, 40, 4000] {
        let text: String = "ab".chars().cycle().take(len).collect();
        for round in 0..4 {
            let (font, plan) = if round % 2 == 0 {
                (&font_a, &plan_a)
            } else {
                (&font_b, &plan_b)
            };
            let (got_i, got_p, recycled) = shape_full(font, plan, None, &text, buffer);
            buffer = recycled;
            let (want_i, want_p, _) = shape_full(font, plan, None, &text, UnicodeBuffer::new());
            assert_eq!(got_i, want_i, "infos len={len} round={round}");
            assert_eq!(got_p, want_p, "positions len={len} round={round}");
        }
    }
}

#[test]
fn adr0418_i1_mismatched_shape_plan_matches_fresh_buffer() {
    let bytes_a = variable_font(510, 40, 10);
    let bytes_b = support::font(
        5,
        &[(0x61, 2), (0x62, 1), (0x63, 3), (0x64, 4)],
        &[500, 710, 720, 530, 540],
        vec![
            (b"fvar", bytes_a_table(&bytes_a, b"fvar")),
            (b"HVAR", variable_font_hvar(120)),
            (
                b"GPOS",
                support::simple_layout(
                    &[b"kern"],
                    vec![support::lookup(2, 0, vec![support::pair_pos(2, 1, -70)])],
                ),
            ),
            (b"GDEF", support::gdef(&[(1, 3), (2, 1)])),
        ],
    );

    let font_a = Font::new(&bytes_a, 0).unwrap();
    let font_b = Font::new(&bytes_b, 0).unwrap();
    let loc_a = wght_location(&font_a, 500.0);
    let plan_a = ShapePlan::new(font_a.instance(&loc_a), latn_props(), &[]);

    let mut buffer = UnicodeBuffer::new();
    for &text in &["ab", "abababababababababab"] {
        let (_, _, recycled) = shape_full(&font_a, &plan_a, Some(500.0), text, buffer);
        buffer = recycled;
        // Shape Font B using ShapePlan A on the reused buffer.
        let (got_i, got_p, recycled) = shape_full(&font_b, &plan_a, Some(500.0), text, buffer);
        buffer = recycled;
        let (want_i, want_p, _) =
            shape_full(&font_b, &plan_a, Some(500.0), text, UnicodeBuffer::new());
        assert_eq!(got_i, want_i, "mismatched plan infos for {text}");
        assert_eq!(got_p, want_p, "mismatched plan positions for {text}");
    }
}

fn bytes_a_table(font_bytes: &[u8], tag: &[u8; 4]) -> Vec<u8> {
    Font::new(font_bytes, 0)
        .unwrap()
        .table(Tag::new(tag))
        .unwrap()
        .to_vec()
}

fn variable_font_hvar(delta_1: i16) -> Vec<u8> {
    let mut store = vec![
        0, 1, 0, 0, 0, 12, 0, 1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, 0, 2, 0, 1, 0, 1,
        0, 0,
    ];
    store.extend_from_slice(&0i16.to_be_bytes());
    store.extend_from_slice(&delta_1.to_be_bytes());
    let mut hvar = vec![0, 1, 0, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    hvar.extend_from_slice(&store);
    hvar
}

#[test]
fn adr0418_i1_switch_font_after_empty_and_single_char_runs() {
    let one = support::font(
        5,
        &CMAP,
        &ADVANCES,
        vec![(
            b"GSUB",
            support::simple_layout(
                &[b"ccmp"],
                vec![support::lookup(
                    1,
                    0,
                    vec![support::single_subst(&[(1, 3)])],
                )],
            ),
        )],
    );
    let two = support::font(
        5,
        &[(0x61, 2), (0x62, 1), (0x63, 3), (0x64, 4)],
        &ADVANCES,
        vec![(
            b"GSUB",
            support::simple_layout(
                &[b"ccmp"],
                vec![support::lookup(
                    1,
                    0,
                    vec![support::single_subst(&[(2, 4)])],
                )],
            ),
        )],
    );
    assert_eq!(one.len(), two.len());

    for final_run in ["", "a"] {
        let mut bytes = one.clone();
        let (_, mut buffer) = line(&bytes, None, "abababababababababab", UnicodeBuffer::new());
        buffer = line(&bytes, None, final_run, buffer).1;
        bytes.copy_from_slice(&two);
        let (got, _) = line(&bytes, None, "abab", buffer);
        let (want, _) = line(&two, None, "abab", UnicodeBuffer::new());
        assert_eq!(got, want, "after final_run={final_run:?}");
    }
}

#[test]
fn adr0418_i1_i2_reopen_identical_bytes_produces_matching_output() {
    let bytes = variable_font(510, 40, 10);
    let mut buffer = UnicodeBuffer::new();
    for text in ["a", "abab", "abababababababababab"] {
        let f1 = Font::new(&bytes, 0).unwrap();
        let l1 = wght_location(&f1, 500.0);
        let p1 = ShapePlan::new(f1.instance(&l1), latn_props(), &[]);
        let (i1, pos1, recycled) = shape_full(&f1, &p1, Some(500.0), text, buffer);
        buffer = recycled;

        let f2 = Font::new(&bytes, 0).unwrap();
        let l2 = wght_location(&f2, 500.0);
        let p2 = ShapePlan::new(f2.instance(&l2), latn_props(), &[]);
        let (i2, pos2, recycled) = shape_full(&f2, &p2, Some(500.0), text, buffer);
        buffer = recycled;

        assert_eq!(i1, i2, "reopened identical bytes infos for {text}");
        assert_eq!(pos1, pos2, "reopened identical bytes positions for {text}");
    }
}
