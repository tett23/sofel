//! Integration tests for ADR 0471:
//! - I1: Fast reverse `prev_cursive_pos` scan across `IGNORE_FLAGS` (including
//!   `RIGHT_TO_LEFT | IGNORE_MARKS` and `RIGHT_TO_LEFT | IGNORE_LIGATURES | IGNORE_MARKS`),
//!   masked-out glyphs, buffer start, default ignorables, and `PRODUCE_UNSAFE_TO_CONCAT`
//!   matches `ShapePlan::with_eager_lookups()`.
//! - I2: `Kept::Cursive` cache (`apply_cursives` + `finish_cursive_horiz`) matches
//!   `ShapePlan::with_eager_lookups()` across RTL/LTR cursive chains, non-attaching pairs,
//!   nested `MarkBase` cross-offsets, `Anchor::Format3` device `ppem`/`scale`/serial changes,
//!   variable font coordinates, and vertical `Ttb` fallback.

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
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};
use support::build::Buf;

type Out = Vec<(u32, u32, u32, i32, i32, i32, i32)>;

fn collect_out(g: &sofel_shape::GlyphBuffer) -> Out {
    g.glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| {
            (
                i.glyph,
                i.cluster,
                i.flags.0,
                p.x_advance,
                p.y_advance,
                p.x_offset,
                p.y_offset,
            )
        })
        .collect()
}

fn anchor_fmt1(x: i16, y: i16) -> Vec<u8> {
    Buf::new().u16(1).i16(x).i16(y).done()
}

fn anchor_fmt3(x: i16, y: i16, x_dev: Option<&[u8]>, y_dev: Option<&[u8]>) -> Vec<u8> {
    let mut b = Buf::new().u16(3).i16(x).i16(y);
    let mut off = 10usize;
    let xo = x_dev.map_or(0, |d| {
        let o = off;
        off += d.len();
        o
    });
    let yo = y_dev.map_or(0, |_| off);
    b = b.u16(xo as u16).u16(yo as u16);
    if let Some(d) = x_dev {
        b = b.bytes(d);
    }
    if let Some(d) = y_dev {
        b = b.bytes(d);
    }
    b.done()
}

fn device_format3(start: u16, deltas: &[i8]) -> Vec<u8> {
    let mut words = Vec::new();
    let mut i = 0;
    while i < deltas.len() {
        let b0 = deltas[i] as u8;
        let b1 = if i + 1 < deltas.len() {
            deltas[i + 1] as u8
        } else {
            0
        };
        words.push(u16::from_be_bytes([b0, b1]));
        i += 2;
    }
    let mut dev = Buf::new()
        .u16(start)
        .u16(start + deltas.len() as u16 - 1)
        .u16(3);
    for w in words {
        dev = dev.u16(w);
    }
    dev.done()
}

fn variation_index(outer: u16, inner: u16) -> Vec<u8> {
    Buf::new().u16(outer).u16(inner).u16(0x8000).done()
}

type EntryExitRecord = (u16, Option<Vec<u8>>, Option<Vec<u8>>);

/// Cursive attachment format 1 (`GPOS` lookup type 3):
/// `records` is `&[(glyph_id, Option<entry_anchor>, Option<exit_anchor>)]`.
fn cursive_pos(records: &[EntryExitRecord]) -> Vec<u8> {
    let mut recs: Vec<_> = records.to_vec();
    recs.sort_by_key(|r| r.0);
    let cov = support::coverage(&recs.iter().map(|r| r.0).collect::<Vec<_>>());
    let header = 6 + 4 * recs.len();
    let cov_off = header;
    let body_off = cov_off + cov.len();
    let mut b = Buf::new().u16(1).u16(cov_off as u16).u16(recs.len() as u16);
    let mut anchors = Vec::new();
    for (_, entry, exit) in &recs {
        let eo = match entry {
            Some(a) => {
                let o = body_off + anchors.len();
                anchors.extend_from_slice(a);
                o as u16
            }
            None => 0,
        };
        let xo = match exit {
            Some(a) => {
                let o = body_off + anchors.len();
                anchors.extend_from_slice(a);
                o as u16
            }
            None => 0,
        };
        b = b.u16(eo).u16(xo);
    }
    let _ = body_off;
    b.bytes(&cov).bytes(&anchors).done()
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

fn gdef_with_ivs(classes: &[(u16, u16)], deltas: &[i16]) -> Vec<u8> {
    let gdef_10 = support::gdef(classes);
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

fn shape_with(
    font: &Font<'_>,
    wght: Option<f32>,
    scale_val: i32,
    ppem: u32,
    plan: &ShapePlan<'_>,
    cps: &[u32],
    flags: BufferFlags,
    warm_cps: Option<&[u32]>,
    mut buf: UnicodeBuffer,
) -> (Out, UnicodeBuffer) {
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
    if let Some(w) = warm_cps {
        for _ in 0..3 {
            buf.set_flags(flags);
            buf.push_codepoints(w, 0, None);
            buf = shape(instance, &scale, plan, buf).into_unicode();
        }
    }
    buf.set_flags(flags);
    buf.push_codepoints(cps, 0, None);
    let g = shape(instance, &scale, plan, buf);
    let out = collect_out(&g);
    (out, g.into_unicode())
}

#[test]
fn adr0471_i1_cursive_ignore_flags_and_mark_mask_match_eager() {
    // Glyphs: 1=baseA, 2=baseB, 3=ligC, 4=markM, 5=unmaskedBase, 6=ZWNJ(DI)
    let cmap = [
        (0x0628, 1),
        (0x062A, 2),
        (0x062B, 3),
        (0x064E, 4),
        (0x062C, 5),
        (0x200C, 6),
    ];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 2), (4, 3), (5, 1)]);
    // Lookup 0: curs flag 0x000D (RTL | IGNORE_LIGATURES | IGNORE_MARKS) on glyphs 1, 2
    // Lookup 1: curs flag 0x0009 (RTL | IGNORE_MARKS) on glyphs 1, 2, 3
    let curs_d = cursive_pos(&[
        (1, Some(anchor_fmt1(100, 10)), Some(anchor_fmt1(400, 20))),
        (2, Some(anchor_fmt1(150, 30)), Some(anchor_fmt1(450, 40))),
    ]);
    let curs_9 = cursive_pos(&[
        (1, Some(anchor_fmt1(120, 15)), Some(anchor_fmt1(380, 25))),
        (2, Some(anchor_fmt1(160, 35)), Some(anchor_fmt1(440, 45))),
        (3, Some(anchor_fmt1(180, 5)), Some(anchor_fmt1(410, 50))),
    ]);
    let gpos = support::layout(
        &[(b"arab", vec![support::lang(None, &[0, 1])])],
        &[(b"curs", vec![0]), (b"kern", vec![1])],
        &[
            support::lookup(3, 0x000D, vec![curs_d]),
            support::lookup(3, 0x0009, vec![curs_9]),
        ],
    );
    let bytes = support::font(8, &cmap, &[500; 8], vec![(b"GDEF", gdef), (b"GPOS", gpos)]);
    let font = Font::for_shaping(&bytes, 0).unwrap();
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Arab"),
        language: None,
        direction: Direction::Rtl,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    // Leading mark, intervening marks + ligature, unmasked gap, ZWNJ default ignorable.
    let mut long_warm = Vec::new();
    for _ in 0..32 {
        long_warm.extend_from_slice(&[
            0x064E, 0x0628, 0x064E, 0x062B, 0x064E, 0x062A, 0x062C, 0x0628,
        ]);
    }
    let cases: &[&[u32]] = &[
        &[0x0628],
        &[0x064E, 0x0628, 0x064E, 0x064E, 0x062A],
        &[0x0628, 0x064E, 0x062B, 0x064E, 0x062A, 0x0628],
        &[0x0628, 0x062C, 0x062A],
        &[0x0628, 0x200C, 0x062A, 0x064E, 0x0628],
        &long_warm,
    ];
    for &flags in &[BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        for &cps in cases {
            // Cold
            let (out_l, _) = shape_with(
                &font,
                None,
                1000,
                0,
                &lazy,
                cps,
                flags,
                None,
                UnicodeBuffer::new(),
            );
            let (out_e, _) = shape_with(
                &font,
                None,
                1000,
                0,
                &eager,
                cps,
                flags,
                None,
                UnicodeBuffer::new(),
            );
            assert_eq!(out_l, out_e, "cold mismatch for cps={cps:?}");
            // Warm (hits Kept::Cursive + fast prev_cursive_pos)
            let (out_lw, _) = shape_with(
                &font,
                None,
                1000,
                0,
                &lazy,
                cps,
                flags,
                Some(&long_warm),
                UnicodeBuffer::new(),
            );
            let (out_ew, _) = shape_with(
                &font,
                None,
                1000,
                0,
                &eager,
                cps,
                flags,
                Some(&long_warm),
                UnicodeBuffer::new(),
            );
            assert_eq!(out_lw, out_ew, "warm mismatch for cps={cps:?}");
        }
    }
}

#[test]
fn adr0471_i2_cursive_cache_rtl_ltr_device_var_and_chain_parity() {
    // 1..3: cursive bases, 4: mark attached after cursive, 5: non-cursive base
    let cmap = [
        (0x0628, 1),
        (0x062A, 2),
        (0x062B, 3),
        (0x064E, 4),
        (0x062C, 5),
    ];
    let dev_x = device_format3(10, &[3, -5, 7, -2, 4]);
    let dev_y = device_format3(10, &[-4, 6, -3, 8, -1]);
    let make_font = |use_var: bool, d0: i16, d1: i16, rtl_flag: u16| {
        let (a1_en, a1_ex, a2_en, a2_ex) = if use_var {
            let vi0 = variation_index(0, 0);
            let vi1 = variation_index(0, 1);
            (
                anchor_fmt3(80, 10, Some(&vi0), Some(&vi1)),
                anchor_fmt3(420, 35, Some(&vi1), Some(&vi0)),
                anchor_fmt3(110, -20, Some(&vi0), Some(&vi0)),
                anchor_fmt3(390, 50, Some(&vi1), Some(&vi1)),
            )
        } else {
            (
                anchor_fmt3(80, 10, Some(&dev_x), Some(&dev_y)),
                anchor_fmt3(420, 35, Some(&dev_y), Some(&dev_x)),
                anchor_fmt3(110, -20, Some(&dev_x), Some(&dev_x)),
                anchor_fmt3(390, 50, Some(&dev_y), Some(&dev_y)),
            )
        };
        let curs = cursive_pos(&[
            (1, Some(a1_en), Some(a1_ex)),
            (2, Some(a2_en), Some(a2_ex)),
            (3, Some(anchor_fmt1(140, 25)), Some(anchor_fmt1(400, -15))),
        ]);
        let mark = support::mark_base(&[(4, 50, 100)], &[(1, 200, 400), (2, 220, 420)]);
        let gpos = support::layout(
            &[(b"arab", vec![support::lang(None, &[0, 1])])],
            &[(b"curs", vec![0]), (b"mark", vec![1])],
            &[
                support::lookup(3, rtl_flag | 0x0008, vec![curs]),
                support::lookup(4, 0, vec![mark]),
            ],
        );
        let gdef = if use_var {
            gdef_with_ivs(&[(1, 1), (2, 1), (3, 1), (4, 3), (5, 1)], &[d0, d1])
        } else {
            support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 3), (5, 1)])
        };
        let mut tables = vec![(b"GDEF", gdef), (b"GPOS", gpos)];
        if use_var {
            tables.push((b"fvar", fvar_wght()));
        }
        support::font(7, &cmap, &[500; 7], tables)
    };

    // 1. RTL (flag 0x0009) and LTR (flag 0x0008) + TTB fallback + multi-glyph chain + marks
    for &(dir, rtl_flag) in &[
        (Direction::Rtl, 0x0001u16),
        (Direction::Ltr, 0x0000u16),
        (Direction::Ttb, 0x0001u16),
    ] {
        let bytes = make_font(false, 0, 0, rtl_flag);
        let font = Font::for_shaping(&bytes, 0).unwrap();
        let props = ResolvedProperties {
            script: Script::from_iso15924(b"Arab"),
            language: None,
            direction: dir,
        };
        let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
        let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();
        let seq: Vec<u32> = [
            0x0628, 0x064E, 0x062A, 0x064E, 0x062B, 0x062C, 0x0628, 0x062A,
        ]
        .repeat(18);
        let (out_l, _) = shape_with(
            &font,
            None,
            1000,
            12,
            &lazy,
            &seq,
            BufferFlags::DEFAULT,
            Some(&seq),
            UnicodeBuffer::new(),
        );
        let (out_e, _) = shape_with(
            &font,
            None,
            1000,
            12,
            &eager,
            &seq,
            BufferFlags::DEFAULT,
            Some(&seq),
            UnicodeBuffer::new(),
        );
        assert_eq!(out_l, out_e, "dir={dir:?} rtl_flag={rtl_flag}");
    }

    // 2. Device ppem, scale, and font serial invalidation on a reused warm buffer.
    let bytes1 = make_font(false, 0, 0, 0x0001);
    let mut bytes2 = make_font(false, 0, 0, 0x0001);
    // Tweak device table by changing font bytes identically in length (different x anchors).
    let pos_seq: Vec<u32> = [0x0628, 0x062A, 0x062B, 0x064E, 0x0628, 0x062A].repeat(24);
    let mut mutable = bytes1.clone();
    let mut buf = UnicodeBuffer::new();
    {
        let font = Font::for_shaping(&mutable, 0).unwrap();
        let props = ResolvedProperties {
            script: Script::from_iso15924(b"Arab"),
            language: None,
            direction: Direction::Rtl,
        };
        let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
        let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

        let (exp_10, _) = shape_with(
            &font,
            None,
            1000,
            10,
            &eager,
            &pos_seq,
            BufferFlags::DEFAULT,
            None,
            UnicodeBuffer::new(),
        );
        let (out_10, b1) = shape_with(
            &font,
            None,
            1000,
            10,
            &lazy,
            &pos_seq,
            BufferFlags::DEFAULT,
            Some(&pos_seq),
            buf,
        );
        assert_eq!(out_10, exp_10);

        let (exp_12, _) = shape_with(
            &font,
            None,
            1000,
            12,
            &eager,
            &pos_seq,
            BufferFlags::DEFAULT,
            None,
            UnicodeBuffer::new(),
        );
        assert_ne!(exp_12, exp_10);
        let (out_12, b2) = shape_with(
            &font,
            None,
            1000,
            12,
            &lazy,
            &pos_seq,
            BufferFlags::DEFAULT,
            None,
            b1,
        );
        assert_eq!(out_12, exp_12);

        let (exp_2000, _) = shape_with(
            &font,
            None,
            2000,
            12,
            &eager,
            &pos_seq,
            BufferFlags::DEFAULT,
            None,
            UnicodeBuffer::new(),
        );
        assert_ne!(exp_2000, exp_12);
        let (out_2000, b3) = shape_with(
            &font,
            None,
            2000,
            12,
            &lazy,
            &pos_seq,
            BufferFlags::DEFAULT,
            None,
            b2,
        );
        assert_eq!(out_2000, exp_2000);
        buf = b3;
    }

    // Mutate font at same address & length -> font_serial invalidates Kept::Cursive.
    let mut b2_mut = make_font(false, 0, 0, 0x0001);
    let _ = &mut bytes2;
    let delta_pat = [3u8, 251u8, 7u8, 254u8];
    if let Some(pos) = b2_mut.windows(delta_pat.len()).position(|w| w == delta_pat) {
        b2_mut[pos] = 20;
        b2_mut[pos + 1] = 230;
    }
    mutable.copy_from_slice(&b2_mut);
    let font2 = Font::for_shaping(&mutable, 0).unwrap();
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Arab"),
        language: None,
        direction: Direction::Rtl,
    };
    let lazy2 = ShapePlan::new(font2.default_instance(), props.clone(), &[]);
    let eager2 = ShapePlan::new(font2.default_instance(), props.clone(), &[]).with_eager_lookups();
    let (exp_s, _) = shape_with(
        &font2,
        None,
        2000,
        12,
        &eager2,
        &pos_seq,
        BufferFlags::DEFAULT,
        None,
        UnicodeBuffer::new(),
    );
    let (out_s, _) = shape_with(
        &font2,
        None,
        2000,
        12,
        &lazy2,
        &pos_seq,
        BufferFlags::DEFAULT,
        None,
        buf,
    );
    assert_eq!(out_s, exp_s);

    // 3. Variable font coordinate invalidation on a reused warm buffer.
    let var_bytes = make_font(true, 60, -80, 0x0001);
    let vfont = Font::for_shaping(&var_bytes, 0).unwrap();
    let vlazy = ShapePlan::new(vfont.default_instance(), props.clone(), &[]);
    let veager = ShapePlan::new(vfont.default_instance(), props, &[]).with_eager_lookups();
    let (exp_w400, _) = shape_with(
        &vfont,
        Some(400.0),
        1000,
        0,
        &veager,
        &pos_seq,
        BufferFlags::DEFAULT,
        None,
        UnicodeBuffer::new(),
    );
    let (exp_w900, _) = shape_with(
        &vfont,
        Some(900.0),
        1000,
        0,
        &veager,
        &pos_seq,
        BufferFlags::DEFAULT,
        None,
        UnicodeBuffer::new(),
    );
    assert_ne!(exp_w400, exp_w900);
    let (out_w400, vb) = shape_with(
        &vfont,
        Some(400.0),
        1000,
        0,
        &vlazy,
        &pos_seq,
        BufferFlags::DEFAULT,
        Some(&pos_seq),
        UnicodeBuffer::new(),
    );
    assert_eq!(out_w400, exp_w400);
    let (out_w900, vb2) = shape_with(
        &vfont,
        Some(900.0),
        1000,
        0,
        &vlazy,
        &pos_seq,
        BufferFlags::DEFAULT,
        None,
        vb,
    );
    assert_eq!(out_w900, exp_w900);
    let (out_w400_again, _) = shape_with(
        &vfont,
        Some(400.0),
        1000,
        0,
        &vlazy,
        &pos_seq,
        BufferFlags::DEFAULT,
        None,
        vb2,
    );
    assert_eq!(out_w400_again, exp_w400);
}
