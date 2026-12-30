//! Tests for ADR 0420: Device/VariationIndex pairs in PairCache,
//! non-contextual rule bypass, deferred Device parsing, and words == 1 collect_present.
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::var::{Location, Variation};
use sofel_font::{Font, HbScale};
use sofel_shape::{
    BufferFlags, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;

const CMAP: [(u32, u16); 6] = [
    (0x61, 1), // a
    (0x62, 2), // b
    (0x63, 3), // c
    (0x64, 4), // d
    (0x65, 5), // e
    (0x66, 6), // f
];
const ADVANCES: [u16; 7] = [500, 510, 520, 530, 540, 550, 560];

fn props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

fn device_format3(start: u16, deltas: &[i8]) -> Vec<u8> {
    let mut b = Buf::new()
        .u16(start)
        .u16(start + deltas.len() as u16 - 1)
        .u16(3);
    for pair in deltas.chunks(2) {
        let hi = pair[0] as u8 as u16;
        let lo = pair.get(1).map_or(0, |&v| v as u8 as u16);
        b = b.u16((hi << 8) | lo);
    }
    b.done()
}

fn variation_index(outer: u16, inner: u16) -> Vec<u8> {
    Buf::new().u16(outer).u16(inner).u16(0x8000).done()
}

/// PairPos format 1 (`valueFormat1 = 0x0044`: X_ADVANCE | X_ADVANCE_DEVICE, `valueFormat2 = 0`).
fn pair_pos1_adv_dev(first: u16, second: u16, adv: i16, dev: &[u8]) -> Vec<u8> {
    let set_hdr = 2 + 2 + 2 + 2; // count + second + x_advance + dev_off
    let set = Buf::new()
        .u16(1)
        .u16(second)
        .i16(adv)
        .u16(set_hdr as u16)
        .bytes(dev)
        .done();
    let cov = support::coverage(&[first]);
    Buf::new()
        .u16(1)
        .u16(12)
        .u16(0x0044)
        .u16(0)
        .u16(1)
        .u16(12 + cov.len() as u16)
        .bytes(&cov)
        .bytes(&set)
        .done()
}

/// PairPos format 1 (`valueFormat1 = 0x0055`: X_PLACEMENT | X_ADVANCE | X_PLACEMENT_DEVICE | X_ADVANCE_DEVICE, `valueFormat2 = 0`).
fn pair_pos1_place_adv_dev(
    first: u16,
    second: u16,
    dx: i16,
    ax: i16,
    dx_dev: &[u8],
    ax_dev: &[u8],
) -> Vec<u8> {
    let set_hdr = 2 + 2 + 8; // count + second + (x_place, x_adv, x_place_dev, x_adv_dev)
    let dx_off = set_hdr as u16;
    let ax_off = dx_off + dx_dev.len() as u16;
    let set = Buf::new()
        .u16(1)
        .u16(second)
        .i16(dx)
        .i16(ax)
        .u16(dx_off)
        .u16(ax_off)
        .bytes(dx_dev)
        .bytes(ax_dev)
        .done();
    let cov = support::coverage(&[first]);
    Buf::new()
        .u16(1)
        .u16(12)
        .u16(0x0055)
        .u16(0)
        .u16(1)
        .u16(12 + cov.len() as u16)
        .bytes(&cov)
        .bytes(&set)
        .done()
}

/// PairPos format 2 (`valueFormat1 = 0x0044`, `valueFormat2 = 0`), class1=1 for `first`, class2=1 for `second`.
fn pair_pos2_adv_dev(first: u16, second: u16, adv: i16, dev: &[u8]) -> Vec<u8> {
    let cov = support::coverage(&[first]);
    let cd1 = Buf::new().u16(2).u16(1).u16(first).u16(first).u16(1).done();
    let cd2 = Buf::new()
        .u16(2)
        .u16(1)
        .u16(second)
        .u16(second)
        .u16(1)
        .done();
    let header_and_records = 16 + 4 * 4; // 2x2 records, 4 bytes each
    let cov_off = header_and_records;
    let cd1_off = cov_off + cov.len();
    let cd2_off = cd1_off + cd1.len();
    let dev_off = cd2_off + cd2.len();
    Buf::new()
        .u16(2)
        .u16(cov_off as u16)
        .u16(0x0044)
        .u16(0)
        .u16(cd1_off as u16)
        .u16(cd2_off as u16)
        .u16(2)
        .u16(2)
        // c1=0, c2=0..2
        .i16(0)
        .u16(0)
        .i16(0)
        .u16(0)
        // c1=1, c2=0
        .i16(0)
        .u16(0)
        // c1=1, c2=1
        .i16(adv)
        .u16(dev_off as u16)
        .bytes(&cov)
        .bytes(&cd1)
        .bytes(&cd2)
        .bytes(dev)
        .done()
}

fn shape_line(
    font: &Font<'_>,
    wght: Option<f32>,
    scale_val: i32,
    ppem: u32,
    plan: &ShapePlan<'_>,
    text: &str,
    flags: BufferFlags,
    mut buf: UnicodeBuffer,
) -> (Vec<(u32, i32, i32, GlyphFlags)>, UnicodeBuffer) {
    let loc = wght.map(|v| {
        let var = Variation::parse(&format!("wght={v}")).unwrap();
        Location::new(font, None, &[var])
    });
    let instance = match loc.as_ref() {
        Some(l) => font.instance(l),
        None => font.default_instance(),
    };
    let scale = Scale::new(
        HbScale::new(scale_val, scale_val, font.hb_units_per_em()),
        ppem,
        ppem,
    );
    buf.set_flags(flags);
    buf.push_utf8(text.as_bytes(), 0, None);
    let g = shape(instance, &scale, plan, buf);
    let out = g
        .glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| (i.glyph, p.x_advance, p.x_offset, i.flags))
        .collect();
    (out, g.into_unicode())
}

fn fvar_wght() -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 400 << 16, 900 << 16] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    fvar
}

fn gdef_with_ivs(deltas: &[i16]) -> Vec<u8> {
    let gdef_10 = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 1), (5, 3), (6, 1)]);
    let old_gcd_off = u16::from_be_bytes([gdef_10[4], gdef_10[5]]);
    let mut ivs = vec![
        0,
        1,
        0,
        0,
        0,
        12,
        0,
        1,
        0,
        0,
        0,
        22,
        0,
        1,
        0,
        1,
        0,
        0,
        0x40,
        0,
        0x40,
        0,
        0,
        deltas.len() as u8,
        0,
        1,
        0,
        1,
        0,
        0,
    ];
    for d in deltas {
        ivs.extend_from_slice(&d.to_be_bytes());
    }
    let ivs_off = 18 + (gdef_10.len() - 12);
    Buf::new()
        .u32(0x0001_0003)
        .u16(old_gcd_off + 6)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u32(ivs_off as u32)
        .bytes(&gdef_10[12..])
        .bytes(&ivs)
        .done()
}

#[test]
fn adr0420_i1_i2_device_pair_cache_invalidates_on_ppem_scale_and_serial() {
    let dev_a = device_format3(10, &[2, 6, -4, 9, 1]);
    let dev_b = device_format3(10, &[-5, 3, 8, -2, 4]);
    let make_bytes = |deltas_a: &[i8], deltas_b: &[i8]| {
        let da = device_format3(10, deltas_a);
        let db = device_format3(10, deltas_b);
        let gpos = support::simple_layout(
            &[b"kern"],
            vec![
                support::lookup(2, 0, vec![pair_pos1_adv_dev(1, 2, -20, &da)]),
                support::lookup(2, 0, vec![pair_pos2_adv_dev(3, 4, -15, &db)]),
                support::lookup(2, 0, vec![pair_pos1_place_adv_dev(5, 6, 12, -10, &da, &db)]),
            ],
        );
        support::font(7, &CMAP, &ADVANCES, vec![(b"GPOS", gpos)])
    };

    let bytes1 = make_bytes(&[2, 6, -4, 9, 1], &[-5, 3, 8, -2, 4]);
    let bytes2 = make_bytes(&[11, -9, 7, -3, 5], &[9, -8, -4, 6, -7]);
    assert_eq!(bytes1.len(), bytes2.len());
    let _ = (dev_a, dev_b);

    let mut mutable = bytes1.clone();
    let text = "abcdef".repeat(30); // >= 128 glyphs so PairCache is active on first run too.
    let mut buf = UnicodeBuffer::new();

    {
        let font = Font::new(&mutable, 0).unwrap();
        let plan = ShapePlan::new(font.default_instance(), props(), &[]);

        // Warm up at ppem=10, scale=1000 and hit PairCache repeatedly.
        let (expected_10, _) = shape_line(
            &font,
            None,
            1000,
            10,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        for _ in 0..3 {
            let (out, next) = shape_line(
                &font,
                None,
                1000,
                10,
                &plan,
                &text,
                BufferFlags::DEFAULT,
                buf,
            );
            assert_eq!(out, expected_10);
            buf = next;
        }

        // Switch ppem to 12 at the same scale and font.
        let (expected_12, _) = shape_line(
            &font,
            None,
            1000,
            12,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        assert_ne!(expected_12, expected_10);
        let (out_12, next) = shape_line(
            &font,
            None,
            1000,
            12,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_12, expected_12);
        buf = next;

        // Switch ppem to 0 (disables Device adjustments).
        let (expected_0, _) = shape_line(
            &font,
            None,
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        assert_ne!(expected_0, expected_12);
        let (out_0, next) = shape_line(
            &font,
            None,
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_0, expected_0);
        buf = next;

        // Switch ppem back to 12 then change scale from 1000 to 2000.
        let (out_12_again, next) = shape_line(
            &font,
            None,
            1000,
            12,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_12_again, expected_12);
        buf = next;

        let (expected_2000, _) = shape_line(
            &font,
            None,
            2000,
            12,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        assert_ne!(expected_2000, expected_12);
        let (out_2000, next) = shape_line(
            &font,
            None,
            2000,
            12,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_2000, expected_2000);
        buf = next;

        // Warm at ppem=11, scale=1000 before overwriting font bytes in place.
        let (expected_11, _) = shape_line(
            &font,
            None,
            1000,
            11,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        let (out_11, next) = shape_line(
            &font,
            None,
            1000,
            11,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_11, expected_11);
        buf = next;
    }

    // Overwrite same address/length with different Device deltas.
    mutable.copy_from_slice(&bytes2);
    let font2 = Font::new(&mutable, 0).unwrap();
    let plan2 = ShapePlan::new(font2.default_instance(), props(), &[]);
    let (expected_b2, _) = shape_line(
        &font2,
        None,
        1000,
        11,
        &plan2,
        &text,
        BufferFlags::DEFAULT,
        UnicodeBuffer::new(),
    );
    let (expected_b1, _) = shape_line(
        &Font::new(&bytes1, 0).unwrap(),
        None,
        1000,
        11,
        &ShapePlan::new(
            Font::new(&bytes1, 0).unwrap().default_instance(),
            props(),
            &[],
        ),
        &text,
        BufferFlags::DEFAULT,
        UnicodeBuffer::new(),
    );
    assert_ne!(expected_b2, expected_b1);
    let (out_b2, _) = shape_line(
        &font2,
        None,
        1000,
        11,
        &plan2,
        &text,
        BufferFlags::DEFAULT,
        buf,
    );
    assert_eq!(out_b2, expected_b2);
}

#[test]
fn adr0420_i1_i2_variation_index_pair_cache_invalidates_on_coords_and_serial() {
    let vi0 = variation_index(0, 0);
    let vi1 = variation_index(0, 1);
    let make_var_font = |d0: i16, d1: i16| {
        let gpos = support::simple_layout(
            &[b"kern"],
            vec![
                support::lookup(2, 0, vec![pair_pos1_adv_dev(1, 2, -20, &vi0)]),
                support::lookup(2, 0, vec![pair_pos2_adv_dev(3, 4, -10, &vi1)]),
                support::lookup(2, 0, vec![pair_pos1_place_adv_dev(5, 6, 8, -5, &vi0, &vi1)]),
            ],
        );
        support::font(
            7,
            &CMAP,
            &ADVANCES,
            vec![
                (b"fvar", fvar_wght()),
                (b"GPOS", gpos),
                (b"GDEF", gdef_with_ivs(&[d0, d1])),
            ],
        )
    };

    let bytes1 = make_var_font(40, -60);
    let bytes2 = make_var_font(-85, 95);
    assert_eq!(bytes1.len(), bytes2.len());
    let mut mutable = bytes1.clone();

    let text = "abcdef".repeat(30);
    let mut buf = UnicodeBuffer::new();

    {
        let font = Font::new(&mutable, 0).unwrap();
        let plan = ShapePlan::new(font.default_instance(), props(), &[]);

        let (exp_400, _) = shape_line(
            &font,
            Some(400.0),
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        for _ in 0..3 {
            let (out, next) = shape_line(
                &font,
                Some(400.0),
                1000,
                0,
                &plan,
                &text,
                BufferFlags::DEFAULT,
                buf,
            );
            assert_eq!(out, exp_400);
            buf = next;
        }

        let (exp_650, _) = shape_line(
            &font,
            Some(650.0),
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        assert_ne!(exp_650, exp_400);
        let (out_650, next) = shape_line(
            &font,
            Some(650.0),
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_650, exp_650);
        buf = next;

        let (exp_900, _) = shape_line(
            &font,
            Some(900.0),
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            UnicodeBuffer::new(),
        );
        assert_ne!(exp_900, exp_650);
        let (out_900, next) = shape_line(
            &font,
            Some(900.0),
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_900, exp_900);
        buf = next;

        let (out_400_again, next) = shape_line(
            &font,
            Some(400.0),
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_400_again, exp_400);
        buf = next;

        // Leave cache warm at wght=900 before overwriting font bytes in place.
        let (out_900_again, next) = shape_line(
            &font,
            Some(900.0),
            1000,
            0,
            &plan,
            &text,
            BufferFlags::DEFAULT,
            buf,
        );
        assert_eq!(out_900_again, exp_900);
        buf = next;
    }

    mutable.copy_from_slice(&bytes2);
    let font2 = Font::new(&mutable, 0).unwrap();
    let plan2 = ShapePlan::new(font2.default_instance(), props(), &[]);
    let (exp_b2, _) = shape_line(
        &font2,
        Some(900.0),
        1000,
        0,
        &plan2,
        &text,
        BufferFlags::DEFAULT,
        UnicodeBuffer::new(),
    );
    let (out_b2, _) = shape_line(
        &font2,
        Some(900.0),
        1000,
        0,
        &plan2,
        &text,
        BufferFlags::DEFAULT,
        buf,
    );
    assert_eq!(out_b2, exp_b2);
}

#[test]
fn adr0420_i4_unscaled_default_coords_skips_device_and_break_flag() {
    let dev = device_format3(10, &[7, 7, 7]);
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(
            2,
            0,
            vec![pair_pos1_adv_dev(1, 2, 0, &dev)],
        )],
    );
    let bytes = support::font(4, &CMAP, &ADVANCES, vec![(b"GPOS", gpos)]);
    let font = Font::new(&bytes, 0).unwrap();
    let plan = ShapePlan::new(font.default_instance(), props(), &[]);

    // ppem=0 & default coords: dev_off != 0 and adv == 0 must NOT apply or set UNSAFE_TO_BREAK.
    let mut buf = UnicodeBuffer::new();
    for _ in 0..3 {
        let (out, next) = shape_line(
            &font,
            None,
            1000,
            0,
            &plan,
            "ab",
            BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
            buf,
        );
        assert_eq!(out[0].1, 510);
        assert!(!out[1].3.contains(GlyphFlags::UNSAFE_TO_BREAK));
        buf = next;
    }

    // ppem=10: Device applies (+7 px = +700 units at scale=1000) and sets UNSAFE_TO_BREAK.
    let (out_10, next) = shape_line(
        &font,
        None,
        1000,
        10,
        &plan,
        "ab",
        BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
        buf,
    );
    assert_eq!(out_10[0].1, 1210);
    assert!(out_10[1].3.contains(GlyphFlags::UNSAFE_TO_BREAK));

    // Warm PairCache path (BufferFlags::DEFAULT) with repeated long run: ppem=0 skips Device, ppem=10 applies it.
    let long = "ab".repeat(70);
    let mut warm = next;
    let (out_warm_0, next) = shape_line(
        &font,
        None,
        1000,
        0,
        &plan,
        &long,
        BufferFlags::DEFAULT,
        warm,
    );
    assert_eq!(out_warm_0[0].1, 510);
    assert!(!out_warm_0[1].3.contains(GlyphFlags::UNSAFE_TO_BREAK));
    warm = next;
    let (out_warm_10, _) = shape_line(
        &font,
        None,
        1000,
        10,
        &plan,
        &long,
        BufferFlags::DEFAULT,
        warm,
    );
    assert_eq!(out_warm_10[0].1, 1210);
    assert!(out_warm_10[1].3.contains(GlyphFlags::UNSAFE_TO_BREAK));
}

#[test]
fn adr0420_i3_warm_mixed_context_and_non_context_lookups_match_fresh_buffer() {
    let dev = device_format3(12, &[5]);
    // GSUB lookups:
    // 0: SingleSubst (4 -> 5)
    // 1: MultipleSubst (6 -> [1, 2])
    // 2: LigatureSubst (1, 2 -> 3)
    // 3: ReverseChainSingleSubst format 1 (replace 3 -> 4 when preceded by 5)
    let rcs = {
        let cov = support::coverage(&[3]);
        let bt = support::coverage(&[5]);
        let hdr = 10;
        let bt_off = hdr + cov.len();
        let sub_off = bt_off + bt.len();
        // header: fmt=1, covOff, btGlyphCount=1, btCovOff[0], laGlyphCount=0, substCount=1, subst[0]=4
        let _ = sub_off;
        Buf::new()
            .u16(1)
            .u16(hdr as u16)
            .u16(1)
            .u16((hdr + cov.len()) as u16)
            .u16(0)
            .u16(1)
            .u16(4)
            .bytes(&cov)
            .bytes(&bt)
            .done()
    };
    let gsub = support::simple_layout(
        &[b"ccmp", b"calt", b"liga", b"rclt"],
        vec![
            support::lookup(1, 0, vec![support::single_subst(&[(4, 5)])]),
            support::lookup(2, 0, vec![support::multiple_subst(6, &[1, 2])]),
            support::lookup(4, 0, vec![support::ligature_subst(1, &[(&[2], 3)])]),
            support::lookup(8, 0, vec![rcs]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern", b"mark"],
        vec![
            support::lookup(2, 0, vec![pair_pos1_adv_dev(5, 3, -15, &dev)]),
            support::lookup(
                4,
                0,
                vec![support::mark_base(&[(5, 10, 20)], &[(3, 100, 200)])],
            ),
        ],
    );
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 1), (5, 3), (6, 1)]);
    let bytes = support::font(
        7,
        &CMAP,
        &ADVANCES,
        vec![(b"GSUB", gsub), (b"GPOS", gpos), (b"GDEF", gdef)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let plan = ShapePlan::new(font.default_instance(), props(), &[]);

    let lines = ["dfab", "abdf", "fadbab", &"dfabf".repeat(30)];
    for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        let mut warm = UnicodeBuffer::new();
        for text in lines.iter().chain(lines.iter()) {
            let (expected, _) = shape_line(
                &font,
                None,
                1000,
                12,
                &plan,
                text,
                flags,
                UnicodeBuffer::new(),
            );
            let (actual, next) = shape_line(&font, None, 1000, 12, &plan, text, flags, warm);
            assert_eq!(actual, expected, "text={text} flags={flags:?}");
            warm = next;
        }
    }
}
