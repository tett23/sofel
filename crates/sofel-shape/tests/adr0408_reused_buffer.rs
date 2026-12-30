//! Reused-buffer and cold/warm boundary tests for ADR 0408 I1, I2, I3, and I5.
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_shape::{Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape};

type Line = Vec<(u32, i32, i32)>;

const CMAP: [(u32, u16); 6] = [
    (0x61, 1),
    (0x62, 2),
    (0x63, 3),
    (0x64, 4),
    (0x0416, 1),
    (0x0417, 2),
];
const ADVANCES: [u16; 5] = [500, 510, 520, 530, 540];

fn line(bytes: &[u8], text: &str, mut buffer: UnicodeBuffer) -> (Line, UnicodeBuffer) {
    let font = Font::new(bytes, 0).unwrap();
    let instance = font.default_instance();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let plan = ShapePlan::new(instance, props, &[]);
    buffer.push_utf8(text.as_bytes(), 0, None);
    let g = shape(instance, &Scale::unscaled(&font), &plan, buffer);
    let out = g.glyph_infos().iter().zip(g.glyph_positions());
    (
        out.map(|(i, p)| (i.glyph, p.x_advance, p.x_offset))
            .collect(),
        g.into_unicode(),
    )
}

fn wrong(one: &[u8], two: &[u8], unit: &str) -> Vec<usize> {
    assert_eq!(one.len(), two.len());
    let mut bytes = one.to_vec();
    [1usize, 5, 20, 100, 2000]
        .into_iter()
        .filter(|&n| {
            let text = unit.repeat(n);
            bytes.copy_from_slice(one);
            let (_, mut buffer) = line(&bytes, &text, UnicodeBuffer::new());
            for _ in 0..3 {
                buffer = line(&bytes, &text, buffer).1;
            }
            bytes.copy_from_slice(two);
            line(&bytes, &text, buffer).0 != line(two, &text, UnicodeBuffer::new()).0
        })
        .collect()
}

#[test]
fn adr0408_i1_i3_i5_a_reused_buffer_reads_the_font_it_is_given() {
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
    let swapped = [
        (0x61, 2),
        (0x62, 1),
        (0x63, 3),
        (0x64, 4),
        (0x0416, 2),
        (0x0417, 1),
    ];
    let cases = [
        (
            "cmap latin",
            "ab",
            plain(&CMAP, &ADVANCES),
            plain(&swapped, &ADVANCES),
        ),
        (
            "cmap cyrillic",
            "\u{416}\u{417}",
            plain(&CMAP, &ADVANCES),
            plain(&swapped, &ADVANCES),
        ),
        (
            "hmtx",
            "ab",
            plain(&CMAP, &ADVANCES),
            plain(&CMAP, &[500, 610, 620, 530, 540]),
        ),
        ("GSUB value", "ab", gsub(&[(1, 3)]), gsub(&[(1, 4)])),
        ("GSUB coverage", "ab", gsub(&[(1, 3)]), gsub(&[(2, 3)])),
        ("GPOS value", "ab", gpos(1, 2, -30), gpos(1, 2, -90)),
        ("GPOS coverage", "ab", gpos(1, 2, -30), gpos(2, 1, -30)),
        ("GDEF class", "ab", gdef(1), gdef(3)),
    ];
    let mut bad = Vec::new();
    for (name, unit, one, two) in &cases {
        let w = wrong(one, two, unit);
        if !w.is_empty() {
            bad.push((*name, w));
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn adr0408_i1_i2_cold_and_warm_run_boundaries_match_fresh_buffer() {
    let gsub = support::simple_layout(
        &[b"liga", b"ccmp"],
        vec![
            support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 3)])]),
            support::lookup(1, 8, vec![support::single_subst(&[(4, 1)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(3, 1, -25)])],
    );
    let gdef = support::gdef(&[(1, 1), (2, 3), (3, 2), (4, 1)]);
    let bytes = support::font(
        5,
        &CMAP,
        &ADVANCES,
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let instance = font.default_instance();
    let scale = Scale::unscaled(&font);
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let plan = ShapePlan::new(instance, props, &[]);

    let pattern = ['a', 'b', '\u{416}', '\u{417}', 'd'];
    let mut warm_buf = UnicodeBuffer::new();
    for len in [0usize, 1, 8, 9, 127, 128, 255, 256, 257] {
        let text: String = pattern.into_iter().cycle().take(len).collect();
        let mut fresh = UnicodeBuffer::new();
        fresh.push_utf8(text.as_bytes(), 0, None);
        let expected = shape(instance, &scale, &plan, fresh);

        warm_buf.push_utf8(text.as_bytes(), 0, None);
        let actual = shape(instance, &scale, &plan, warm_buf);
        assert_eq!(actual.glyph_infos(), expected.glyph_infos(), "len={len}");
        assert_eq!(
            actual.glyph_positions(),
            expected.glyph_positions(),
            "len={len}"
        );
        warm_buf = actual.into_unicode();
    }
}
