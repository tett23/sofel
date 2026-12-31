//! CFF and CFF2 outlines through `Outlines` (ADR 0021): points, contours,
//! the FontMatrix and the scale, as FreeType loads them without hinting.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::*;
use sofel_font::Font;
use sofel_font::read::GlyphId;
use sofel_font::read::cff::dict::op;
use sofel_geom::{Command, Fixed, FnPen};
use sofel_outline::{OutlineError, Outlines, Scale, Scratch};

use Cs::{F, I, Op};

fn draw_with(
    table: (&'static [u8; 4], Vec<u8>),
    glyph: u32,
    scale: Scale,
) -> Result<Vec<String>, OutlineError> {
    let bytes = otto_font(3, vec![table]);
    let font = Font::new(&bytes, 0).unwrap();
    let o = Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    let mut out = Vec::new();
    let info = o.draw(
        GlyphId(glyph),
        scale,
        &mut scratch,
        &mut FnPen(|c| {
            out.push(match c {
                Command::MoveTo(p) => format!("M {} {}", p.x, p.y),
                Command::LineTo(p) => format!("L {} {}", p.x, p.y),
                Command::QuadTo(c, p) => format!("Q {} {} {} {}", c.x, c.y, p.x, p.y),
                Command::CubicTo(a, b, p) => {
                    format!("C {} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y)
                }
                Command::Close => "Z".into(),
            })
        }),
    )?;
    assert!(!info.overlap);
    let b = info.cbox;
    out.push(format!(
        "cbox {} {} {} {}",
        b.x_min, b.y_min, b.x_max, b.y_max
    ));
    Ok(out)
}

fn spec_with(glyph: Vec<u8>) -> Cff1Spec {
    Cff1Spec::new(vec![charstring(&[Op(14)]), glyph, charstring(&[Op(14)])])
}

fn draw1(glyph: &[Cs]) -> Vec<String> {
    draw_with(
        (b"CFF ", cff1(&spec_with(charstring(glyph)))),
        1,
        Scale::Unscaled,
    )
    .unwrap()
}

#[test]
fn square_and_closing() {
    assert_eq!(
        draw1(&[
            I(0),
            I(0),
            Op(21),
            I(500),
            Op(6),
            I(700),
            Op(7),
            I(-500),
            Op(6),
            Op(14)
        ]),
        vec![
            "M 0 0",
            "L 500 0",
            "L 500 700",
            "L 0 700",
            "L 0 0",
            "Z",
            "cbox 0 0 500 700"
        ]
    );
    // An explicit line back to the start: the last point is dropped.
    assert_eq!(
        draw1(&[
            I(0),
            I(0),
            Op(21),
            I(500),
            Op(6),
            I(700),
            Op(7),
            I(-500),
            Op(6),
            I(-700),
            Op(7),
            Op(14)
        ]),
        vec![
            "M 0 0",
            "L 500 0",
            "L 500 700",
            "L 0 700",
            "L 0 0",
            "Z",
            "cbox 0 0 500 700"
        ]
    );
}

#[test]
fn fractions_are_truncated() {
    // 1.5 and -1.5 become 1 and -2 (an arithmetic shift).
    let half = 0x18000;
    assert_eq!(
        draw1(&[
            I(0),
            I(0),
            Op(21),
            F(half),
            Op(6),
            F(-2 * half),
            Op(7),
            Op(14)
        ]),
        vec!["M 0 0", "L 1 0", "L 1 -3", "L 0 0", "Z", "cbox 0 -3 1 0"]
    );
}

#[test]
fn moves_and_single_points() {
    // A move alone makes no contour; a contour of one point is dropped.
    assert_eq!(
        draw1(&[I(5), I(5), Op(21), I(9), I(9), Op(21), Op(14)]),
        vec!["cbox 0 0 0 0"]
    );
    assert_eq!(
        draw1(&[
            I(0),
            I(0),
            Op(21),
            F(16),
            Op(6),
            I(10),
            I(10),
            Op(21),
            I(5),
            Op(6),
            Op(14)
        ]),
        vec!["M 10 10", "L 15 10", "L 10 10", "Z", "cbox 10 10 15 10"]
    );
}

#[test]
fn curves_are_cubic() {
    assert_eq!(
        draw1(&[
            I(0),
            I(0),
            Op(21),
            I(10),
            I(20),
            I(30),
            I(40),
            I(50),
            I(60),
            Op(8),
            Op(14)
        ]),
        vec![
            "M 0 0",
            "C 10 20 40 60 90 120",
            "L 0 0",
            "Z",
            "cbox 0 0 90 120"
        ]
    );
}

#[test]
fn scaled_and_errors() {
    let t = (
        b"CFF ",
        cff1(&spec_with(charstring(&[
            I(0),
            I(0),
            Op(21),
            I(1000),
            Op(6),
            I(1000),
            Op(7),
            Op(14),
        ]))),
    );
    // 16 px at 1000 units per em: x_scale = 1024 / 1000 in 16.16.
    let s = Scale::Scaled {
        x: Fixed(67109),
        y: Fixed(67109),
    };
    let out = draw_with(t.clone(), 1, s).unwrap();
    assert_eq!(out[1], "L 1024 0");
    assert_eq!(
        draw_with(t.clone(), 3, Scale::Unscaled),
        Err(OutlineError::InvalidGlyphIndex)
    );
    let bad = (b"CFF ", cff1(&spec_with(charstring(&[Op(21)]))));
    assert_eq!(
        draw_with(bad, 1, Scale::Unscaled),
        Err(OutlineError::InvalidCharString)
    );
    let mut broken = cff1(&spec_with(Vec::new()));
    broken[0] = 9;
    assert_eq!(
        draw_with((b"CFF ", broken), 1, Scale::Unscaled),
        Err(OutlineError::InvalidCff)
    );
    let none = otto_font(3, vec![]);
    let font = Font::new(&none, 0).unwrap();
    assert_eq!(
        Outlines::new(font.default_instance()).load(
            GlyphId(0),
            Scale::Unscaled,
            &mut Scratch::default()
        ),
        Err(OutlineError::UnsupportedFormat)
    );
}

#[test]
fn font_matrix() {
    // FontMatrix 0.002 0 0.0005 0.001 0 0: units_per_em 1000, x doubled
    // and sheared.
    let mut spec = spec_with(charstring(&[
        I(0),
        I(0),
        Op(21),
        I(100),
        Op(6),
        I(100),
        Op(7),
        Op(14),
    ]));
    let mut m = Vec::new();
    for s in ["0.002", "0", "0.0005", "0.001", "0", "0"] {
        m.extend(d_real(s));
    }
    m.extend(d_op(op::FONT_MATRIX));
    spec.top = m;
    let out = draw_with((b"CFF ", cff1(&spec)), 1, Scale::Unscaled).unwrap();
    assert_eq!(
        out,
        vec![
            "M 0 0",
            "L 200 0",
            "L 250 100",
            "L 0 0",
            "Z",
            "cbox 0 0 250 100"
        ]
    );
}

#[test]
fn font_dict_units_per_em_scales_unscaled_outlines() {
    // A CID font whose Font DICT has 0.002 (units_per_em 500 against the
    // top's 1000): FreeType scales by 1000/500 even without a size.
    let mut spec = spec_with(charstring(&[
        I(0),
        I(0),
        Op(21),
        I(100),
        Op(6),
        I(100),
        Op(7),
        Op(14),
    ]));
    spec.private = None;
    spec.strings = vec![b"A".to_vec(), b"B".to_vec()];
    let mut fm = Vec::new();
    for s in ["0.002", "0", "0", "0.002", "0", "0"] {
        fm.extend(d_real(s));
    }
    fm.extend(d_op(op::FONT_MATRIX));
    spec.cid = Some(CidSpec {
        ros: (391, 392, 0),
        fds: vec![(fm, Vec::new(), Vec::new())],
        fd_select: vec![0, 0, 0, 0],
    });
    let out = draw_with((b"CFF ", cff1(&spec)), 1, Scale::Unscaled).unwrap();
    assert_eq!(
        out,
        vec![
            "M 0 0",
            "L 200 0",
            "L 200 200",
            "L 0 0",
            "Z",
            "cbox 0 0 200 200"
        ]
    );
}

#[test]
fn cff2_default_instance() {
    let store = item_variation_store(1, &[vec![(0, 0x4000, 0x4000)]], &[vec![0]]);
    let t = cff2(&Cff2Spec {
        charstrings: vec![
            Vec::new(),
            charstring(&[
                I(0),
                I(0),
                Op(21),
                I(100),
                I(50),
                I(1),
                Op(16),
                Op(6),
                I(100),
                Op(7),
            ]),
            Vec::new(),
        ],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(store),
        ..Default::default()
    });
    let out = draw_with((b"CFF2", t), 1, Scale::Unscaled).unwrap();
    assert_eq!(
        out,
        vec![
            "M 0 0",
            "L 100 0",
            "L 100 100",
            "L 0 0",
            "Z",
            "cbox 0 0 100 100"
        ]
    );
}

#[test]
fn random_restarts_at_every_draw() {
    let g = charstring(&[
        I(0),
        I(0),
        Op(21),
        Op(0x0C17),
        I(1000),
        Op(0x0C18),
        Op(6),
        I(10),
        Op(7),
        Op(14),
    ]);
    let t = (b"CFF ", cff1(&spec_with(g)));
    assert_eq!(
        draw_with(t.clone(), 1, Scale::Unscaled),
        draw_with(t, 1, Scale::Unscaled)
    );
}

#[test]
fn adr0254_i4_cff_accel_cid_and_cff2_location_switch() {
    // CID font with 2 Font DICTs having different FontMatrix / unitsPerEm and FDSelect format 3.
    let mut spec = Cff1Spec::new(vec![
        charstring(&[Op(14)]),
        charstring(&[I(0), I(0), Op(21), I(100), Op(6), I(100), Op(7), Op(14)]),
        charstring(&[I(0), I(0), Op(21), I(100), Op(6), I(100), Op(7), Op(14)]),
    ]);
    spec.private = None;
    spec.strings = vec![b"A".to_vec(), b"B".to_vec()];
    let mut fm0 = Vec::new();
    for s in ["0.001", "0", "0", "0.001", "0", "0"] {
        fm0.extend(d_real(s));
    }
    fm0.extend(d_op(op::FONT_MATRIX));
    let mut fm1 = Vec::new();
    for s in ["0.002", "0", "0", "0.002", "0", "0"] {
        fm1.extend(d_real(s));
    }
    fm1.extend(d_op(op::FONT_MATRIX));
    spec.cid = Some(CidSpec {
        ros: (391, 392, 0),
        fds: vec![(fm0, Vec::new(), Vec::new()), (fm1, Vec::new(), Vec::new())],
        fd_select: vec![0, 0, 1],
    });
    let cid_bytes = otto_font(3, vec![(b"CFF ", cff1(&spec))]);
    let cid_font = Font::new(&cid_bytes, 0).unwrap();
    let cid_outlines = Outlines::new(cid_font.default_instance());
    let mut scratch = Scratch::default();
    let mut g1 = Vec::new();
    let mut g2 = Vec::new();
    cid_outlines
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|c| g1.push(c)),
        )
        .unwrap();
    cid_outlines
        .draw(
            GlyphId(2),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|c| g2.push(c)),
        )
        .unwrap();
    assert_ne!(g1, g2, "FD 0 and FD 1 have distinct FontMatrix scales");
    let mut g2_load = Vec::new();
    cid_outlines
        .load(GlyphId(2), Scale::Unscaled, &mut scratch)
        .unwrap();
    scratch
        .decompose(
            sofel_geom::Point::default(),
            1,
            &mut FnPen(|c| g2_load.push(c)),
        )
        .unwrap();
    assert_eq!(g2, g2_load);

    // CFF2 with Outlines::with_location switching coordinates.
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(400 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let store = item_variation_store(1, &[vec![(0, 0x4000, 0x4000)]], &[vec![0]]);
    let t = cff2(&Cff2Spec {
        charstrings: vec![
            Vec::new(),
            charstring(&[
                I(0),
                I(0),
                Op(21),
                I(100),
                I(80),
                I(1),
                Op(16),
                Op(6),
                I(100),
                Op(7),
            ]),
        ],
        fds: vec![(Vec::new(), Vec::new())],
        vstore: Some(store),
        ..Default::default()
    });
    let cff2_bytes = otto_font(2, vec![(b"CFF2", t), (b"fvar", fvar)]);
    let cff2_font = Font::new(&cff2_bytes, 0).unwrap();
    let loc_default = sofel_font::var::Location::from_design(&cff2_font, &[400.0]);
    let loc_bold = sofel_font::var::Location::from_design(&cff2_font, &[900.0]);
    let o_def = Outlines::new(cff2_font.instance(&loc_default));
    let o_bold = o_def.with_location(&loc_bold);
    let mut cmds_def = Vec::new();
    let mut cmds_bold = Vec::new();
    o_def
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|c| cmds_def.push(c)),
        )
        .unwrap();
    o_bold
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|c| cmds_bold.push(c)),
        )
        .unwrap();
    assert_ne!(cmds_def, cmds_bold);
    let o_bold_fresh = Outlines::new(cff2_font.instance(&loc_bold));
    let mut cmds_bold_fresh = Vec::new();
    o_bold_fresh
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut scratch,
            &mut FnPen(|c| cmds_bold_fresh.push(c)),
        )
        .unwrap();
    assert_eq!(cmds_bold, cmds_bold_fresh);
}

#[test]
fn adr0254_i2_i5_darkening_tape_single_pass_reverse_winding() {
    use sofel_font::Cff;
    use sofel_font::read::cff::charstring::{
        self, Context, DarkeningRecorder, HintMapSnapshot, HintWork, PathSink, RecordedPathOp, Work,
    };
    use sofel_font::read::cff::{Hinting, Version};

    // Clockwise contour (negative winding_momentum) with hstem + hintmask + cubic.
    let cw = charstring(&[
        I(0),
        I(20),
        Op(1), // hstem
        I(480),
        I(20),
        Op(1), // hstem
        Op(19),
        Cs::Raw(vec![0x80]), // hintmask
        I(0),
        I(0),
        Op(21), // rmoveto
        I(500),
        Op(7), // vlineto -> (0, 500)
        I(500),
        Op(6), // hlineto -> (500, 500)
        Op(19),
        Cs::Raw(vec![0x40]), // hintmask switch mid-contour
        I(0),
        I(-200),
        I(-200),
        I(-200),
        I(-300),
        I(-100),
        Op(8), // rrcurveto -> (0, 0)
        Op(14),
    ]);
    let spec = Cff1Spec::new(vec![charstring(&[Op(14)]), cw]);
    let bytes = otto_font(2, vec![(b"CFF ", cff1(&spec))]);
    let font = Font::new(&bytes, 0).unwrap();
    let cff = Cff::new(&font).unwrap();
    let sub = cff.subfont(GlyphId(1)).unwrap();
    let cs = cff.char_strings().ft_element(1).unwrap();
    let (global_subrs, global_subrs_sorted) = cff.global_subrs();
    let blend = cff.default_blend();
    let ctx = Context {
        version: Version::Cff,
        char_strings: cff.char_strings(),
        charset: cff.charset(),
        global_subrs,
        global_subrs_sorted,
        local_subrs: sub.local_subrs,
        local_subrs_sorted: cff.local_subrs_sorted(sub.fd),
        charstring_type: cff.top_dict().charstring_type,
        default_width_x: sub.private.default_width_x,
        nominal_width_x: sub.private.nominal_width_x,
        max_stack: cff.top_dict().maxstack,
        has_variations: false,
        vsindex: sub.private.vsindex,
        blend: &blend,
        random_seed: 0,
        scale: 0x400,
    };
    let h = Hinting::new_with_darkening(
        &sub.private,
        0x400,
        0x400,
        1000,
        16,
        sofel_outline::PostScriptHintProperties::default().darkening_parameters,
    );
    assert!(h.is_darkened());

    #[derive(Default)]
    struct LogSink(Vec<(u8, (i32, i32), (i32, i32), (i32, i32))>);
    impl PathSink for LogSink {
        fn move_to(&mut self) {
            self.0.push((0, (0, 0), (0, 0), (0, 0)));
        }
        fn line_to(&mut self, _from: (i32, i32), to: (i32, i32)) {
            self.0.push((1, to, (0, 0), (0, 0)));
        }
        fn cubic_to(&mut self, _from: (i32, i32), c1: (i32, i32), c2: (i32, i32), to: (i32, i32)) {
            self.0.push((2, c1, c2, to));
        }
    }
    #[derive(Default)]
    struct Tape {
        maps: Vec<HintMapSnapshot>,
        ops: Vec<RecordedPathOp>,
    }
    impl DarkeningRecorder for Tape {
        fn record_map(&mut self, map: &HintMapSnapshot) -> u32 {
            let id = self.maps.len() as u32;
            self.maps.push(*map);
            id
        }
        fn record_op(&mut self, op: RecordedPathOp) {
            self.ops.push(op);
        }
    }

    let mut work = Work::default();
    let mut hint_work = HintWork::default();
    let mut ref_sink = LogSink::default();
    let reversed = h.with_reverse_winding();
    charstring::decode_hinted(
        cs,
        &ctx,
        &reversed,
        &mut work,
        &mut hint_work,
        &mut ref_sink,
    )
    .unwrap();

    let mut first_sink = LogSink::default();
    let mut tape = Tape::default();
    charstring::decode_hinted_recorded(
        cs,
        &ctx,
        &h,
        &mut work,
        &mut hint_work,
        &mut first_sink,
        &mut tape,
    )
    .unwrap();
    assert!(work.winding_momentum() < 0);

    let mut replay_sink = LogSink::default();
    charstring::replay_darkened_ops(&tape.ops, &tape.maps, &reversed, &mut replay_sink).unwrap();
    assert_eq!(replay_sink.0, ref_sink.0);
}

#[test]
fn adr0406_i1_plain_charstrings_match_full_interpreter() {
    let mut seed = 0x2545_F491u32;
    let mut next = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 8) % n
    };
    // Mostly steps of 0 and ±1 unit, some of a part of a unit.
    let number = |next: &mut dyn FnMut(u32) -> u32| match next(6) {
        0 => F(next(0x1_0000) as i32 - 0x8000),
        1 => I(0),
        _ => I(next(3) as i32 - 1),
    };
    let mut glyphs = Vec::new();
    for _ in 0..4000 {
        let mut cs = Vec::new();
        for _ in 0..=next(4) {
            cs.extend([number(&mut next), number(&mut next), Op(21)]);
            for _ in 0..next(5) {
                if next(4) == 0 {
                    cs.extend((0..6).map(|_| number(&mut next)));
                    cs.push(Op(8));
                } else {
                    cs.extend([number(&mut next), number(&mut next), Op(5)]);
                }
            }
        }
        cs.push(Op(14));
        glyphs.push(charstring(&cs));
    }
    let (mut a, mut b) = (Scratch::default(), Scratch::default());
    let half = Scale::Scaled {
        x: Fixed(0x8000),
        y: Fixed(0x1_8000),
    };
    let mut points = 0;
    // The ISOAdobe charset has 229 glyphs.
    for glyphs in glyphs.chunks(200) {
        let table = cff1(&Cff1Spec::new(glyphs.to_vec()));
        let bytes = otto_font(200, vec![(b"CFF ", table.clone())]);
        let font = Font::new(&bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let bare = sofel_font::Cff::from_bare(&table, 0).unwrap();
        let hb_cff = sofel_font::HbCff1::new(&font);
        for g in 0..200 {
            for scale in [Scale::Unscaled, half] {
                let ours = outlines.load(GlyphId(g), scale, &mut a);
                let full = sofel_outline::load_bare_cff(&bare, GlyphId(g), scale, &mut b);
                assert_eq!(ours, full, "glyph {g}");
                assert_eq!(a.points(), b.points(), "glyph {g}");
                assert_eq!(a.point_tags(), b.point_tags(), "glyph {g}");
                assert_eq!(a.contour_ends(), b.contour_ends(), "glyph {g}");
                points += a.points().len();
                let mut fast_commands = Vec::new();
                let mut full_commands = Vec::new();
                let fast_draw = outlines.draw(
                    GlyphId(g),
                    scale,
                    &mut a,
                    &mut FnPen(|c| fast_commands.push(c)),
                );
                let full_draw = sofel_outline::draw_bare_cff(
                    &bare,
                    GlyphId(g),
                    scale,
                    &mut b,
                    &mut FnPen(|c| full_commands.push(c)),
                );
                assert_eq!(fast_draw, full_draw, "draw glyph {g}");
                assert_eq!(fast_commands, full_commands, "commands glyph {g}");
            }
            assert_eq!(
                outlines.hb_extents().glyph_extents(GlyphId(g)),
                hb_cff
                    .as_ref()
                    .and_then(|c| sofel_outline::cff1_extents(c, g)),
                "hb_extents glyph {g}"
            );
        }
    }
    assert!(points > 10_000);

    // Explicit edge cases: empty, endchar-only, returning to start, rmoveto-only, truncated.
    let mut edge_spec = Cff1Spec::new(vec![
        Vec::new(),
        charstring(&[Op(14)]),
        // Contour returning to start explicitly, then an explicit extra return.
        charstring(&[
            I(0),
            I(0),
            Op(21),
            I(100),
            Op(6),
            I(100),
            Op(7),
            I(-100),
            Op(6),
            I(-100),
            Op(7),
            Op(14),
        ]),
        // Contour returning to start followed by rmoveto-only before endchar.
        charstring(&[
            I(0),
            I(0),
            Op(21),
            I(100),
            Op(6),
            I(100),
            Op(7),
            I(-100),
            I(-100),
            Op(5),
            I(10),
            I(10),
            Op(21),
            Op(14),
        ]),
        // rmoveto-only sequences (with and without endchar).
        charstring(&[I(10), I(20), Op(21), I(30), I(40), Op(21), Op(14)]),
        charstring(&[I(10), I(20), Op(21)]),
        // Truncated charstrings: 2-byte int, 5-byte fixed, 2-byte op, hintmask, empty subr call.
        vec![28, 1],
        vec![255, 0, 1],
        vec![12],
        charstring(&[I(0), I(20), Op(1), Op(19)]),
        charstring(&[I(-107), Op(10)]),
    ]);
    edge_spec.lsubrs = vec![Vec::new()];
    let edge_count = edge_spec.charstrings.len() as u16;
    let edge_table = cff1(&edge_spec);
    let edge_bytes = otto_font(edge_count, vec![(b"CFF ", edge_table.clone())]);
    let edge_font = Font::new(&edge_bytes, 0).unwrap();
    let edge_outlines = Outlines::new(edge_font.default_instance());
    let edge_bare = sofel_font::Cff::from_bare(&edge_table, 0).unwrap();
    let edge_hb = sofel_font::HbCff1::new(&edge_font);
    for g in 0..u32::from(edge_count) {
        for scale in [Scale::Unscaled, half] {
            let ours = edge_outlines.load(GlyphId(g), scale, &mut a);
            let full = sofel_outline::load_bare_cff(&edge_bare, GlyphId(g), scale, &mut b);
            assert_eq!(ours, full, "edge load glyph {g}");
            assert_eq!(a.points(), b.points(), "edge points glyph {g}");
            assert_eq!(a.point_tags(), b.point_tags(), "edge tags glyph {g}");
            assert_eq!(a.contour_ends(), b.contour_ends(), "edge ends glyph {g}");

            let mut fast_commands = Vec::new();
            let mut full_commands = Vec::new();
            let fast_draw = edge_outlines.draw(
                GlyphId(g),
                scale,
                &mut a,
                &mut FnPen(|c| fast_commands.push(c)),
            );
            let full_draw = sofel_outline::draw_bare_cff(
                &edge_bare,
                GlyphId(g),
                scale,
                &mut b,
                &mut FnPen(|c| full_commands.push(c)),
            );
            assert_eq!(fast_draw, full_draw, "edge draw glyph {g}");
            assert_eq!(fast_commands, full_commands, "edge commands glyph {g}");
        }
        assert_eq!(
            edge_outlines.hb_extents().glyph_extents(GlyphId(g)),
            edge_hb
                .as_ref()
                .and_then(|c| sofel_outline::cff1_extents(c, g)),
            "edge hb_extents glyph {g}"
        );
    }
}

#[test]
fn adr0406_i2_declined_charstring_emits_nothing() {
    use sofel_font::read::cff::plain;

    #[derive(Default)]
    struct TestSink(Vec<(u8, [i32; 6])>);
    impl plain::Sink<i32> for TestSink {
        fn move_to(&mut self, x: i32, y: i32) {
            self.0.push((0, [x, y, 0, 0, 0, 0]));
        }
        fn line_to(&mut self, x: i32, y: i32) {
            self.0.push((1, [x, y, 0, 0, 0, 0]));
        }
        fn curve_to(&mut self, points: [i32; 6]) {
            self.0.push((2, points));
        }
    }

    fn make_program<'a>(cs: &'a [u8]) -> plain::Program<'a, 'static, i32> {
        plain::Program {
            charstring: cs,
            global_subrs: plain::Objects::EMPTY,
            local_subrs: plain::Objects::EMPTY,
            cff2: false,
            implicit_end: true,
            max_stack: plain::STACK,
            max_calls: 16,
            max_bytes: 1_000_000,
            vsindex: 0,
            blend: &(),
        }
    }

    // 512 operands accepted vs 513 operands declined.
    let mut ops_512 = Vec::new();
    ops_512.extend(core::iter::repeat_n(I(1), 512));
    ops_512.push(Op(6));
    ops_512.push(Op(14));
    let cs_512 = charstring(&ops_512);
    let mut ops_513 = Vec::new();
    ops_513.extend(core::iter::repeat_n(I(1), 513));
    ops_513.push(Op(6));
    ops_513.push(Op(14));
    let cs_513 = charstring(&ops_513);

    let mut stack = [0i32; plain::STACK];
    let mut sink = TestSink::default();
    assert!(make_program(&cs_512).run(&mut stack, &mut sink).is_some());
    assert_eq!(sink.0.len(), 512);
    sink.0.clear();
    assert!(make_program(&cs_513).run(&mut stack, &mut sink).is_none());
    assert!(
        sink.0.is_empty(),
        "declining at 513 operands must not emit anything"
    );

    // Stem after contour, seac, random, and truncated op all decline in plain::Program::run.
    let stem_after_contour = charstring(&[
        I(0),
        I(0),
        Op(21),
        I(100),
        Op(6),
        I(0),
        I(20),
        Op(1),
        Op(14),
    ]);
    let seac_after_path = charstring(&[
        I(0),
        I(0),
        Op(21),
        I(100),
        Op(6),
        I(0),
        I(0),
        I(0),
        I(65),
        I(66),
        Op(14),
    ]);
    let random_after_path = charstring(&[
        I(0),
        I(0),
        Op(21),
        I(100),
        Op(6),
        Op(0x0C17),
        I(10),
        Op(5),
        Op(14),
    ]);
    let truncated_op_after_path = charstring(&[I(0), I(0), Op(21), I(100), Op(6), Op(12)]);
    for cs in [
        &stem_after_contour,
        &seac_after_path,
        &random_after_path,
        &truncated_op_after_path,
    ] {
        assert!(make_program(cs).run(&mut stack, &mut sink).is_none());
    }

    // Through Outlines::draw / Outlines::load: declined charstrings fall back cleanly
    // without partial Pen output or leftover Scratch points/tags/ends.
    let cff1_table = cff1(&Cff1Spec::new(vec![
        charstring(&[Op(14)]),
        stem_after_contour.clone(),
        seac_after_path.clone(),
        random_after_path.clone(),
        truncated_op_after_path.clone(),
    ]));
    let cff1_bytes = otto_font(5, vec![(b"CFF ", cff1_table.clone())]);
    let cff1_font = Font::new(&cff1_bytes, 0).unwrap();
    let cff1_outlines = Outlines::new(cff1_font.default_instance());
    let cff1_bare = sofel_font::Cff::from_bare(&cff1_table, 0).unwrap();
    let cff1_hb = sofel_font::HbCff1::new(&cff1_font);
    let (mut fast, mut full) = (Scratch::default(), Scratch::default());

    for g in 1..5u32 {
        let mut fast_cmds = Vec::new();
        let mut full_cmds = Vec::new();
        let a = cff1_outlines.draw(
            GlyphId(g),
            Scale::Unscaled,
            &mut fast,
            &mut FnPen(|c| fast_cmds.push(c)),
        );
        let b = sofel_outline::draw_bare_cff(
            &cff1_bare,
            GlyphId(g),
            Scale::Unscaled,
            &mut full,
            &mut FnPen(|c| full_cmds.push(c)),
        );
        assert_eq!(a, b, "cff1 draw {g}");
        assert_eq!(fast_cmds, full_cmds, "cff1 draw cmds {g}");

        let la = cff1_outlines.load(GlyphId(g), Scale::Unscaled, &mut fast);
        let lb = sofel_outline::load_bare_cff(&cff1_bare, GlyphId(g), Scale::Unscaled, &mut full);
        assert_eq!(la, lb, "cff1 load {g}");
        assert_eq!(fast.points(), full.points(), "cff1 load points {g}");
        assert_eq!(fast.point_tags(), full.point_tags(), "cff1 load tags {g}");
        assert_eq!(
            fast.contour_ends(),
            full.contour_ends(),
            "cff1 load ends {g}"
        );
        if la.is_err() {
            assert!(fast.points().is_empty(), "failed load {g} left points");
            assert!(fast.point_tags().is_empty(), "failed load {g} left tags");
            assert!(fast.contour_ends().is_empty(), "failed load {g} left ends");
        }
        assert_eq!(
            cff1_outlines.hb_extents().glyph_extents(GlyphId(g)),
            cff1_hb
                .as_ref()
                .and_then(|c| sofel_outline::cff1_extents(c, g)),
            "cff1 hb_extents {g}"
        );
    }

    // CFF2: 512 operands accepted by plain vs 513 operands declined (falls back to full),
    // and 514 operands declined by plain and rejected by full (nothing emitted).
    let mut cff2_512 = vec![I(0), I(0), Op(21)];
    cff2_512.extend(core::iter::repeat_n(I(2), 512));
    cff2_512.push(Op(6));
    let mut cff2_513 = vec![I(0), I(0), Op(21)];
    cff2_513.extend(core::iter::repeat_n(I(2), 513));
    cff2_513.push(Op(6));
    let mut cff2_514 = vec![I(0), I(0), Op(21), F(0x4000), I(0), Op(5)];
    cff2_514.extend(core::iter::repeat_n(I(2), 514));
    cff2_514.push(Op(6));
    let cff2_table = cff2(&Cff2Spec {
        top: Vec::new(),
        gsubrs: Vec::new(),
        charstrings: vec![
            Vec::new(),
            charstring(&cff2_512),
            charstring(&cff2_513),
            charstring(&cff2_514),
        ],
        fds: vec![(Vec::new(), Vec::new())],
        fd_select: Vec::new(),
        vstore: None,
    });
    let cff2_bytes = otto_font(4, vec![(b"CFF2", cff2_table)]);
    let cff2_font = Font::new(&cff2_bytes, 0).unwrap();
    let cff2_outlines = Outlines::new(cff2_font.default_instance());
    let cff2_bare = cff2_outlines.cff().unwrap();
    let cff2_hb = sofel_font::HbCff2::new(&cff2_font);
    for g in 1..4u32 {
        let mut fast_cmds = Vec::new();
        let mut full_cmds = Vec::new();
        let d_fast = cff2_outlines.draw(
            GlyphId(g),
            Scale::Unscaled,
            &mut fast,
            &mut FnPen(|c| fast_cmds.push(c)),
        );
        let d_full = sofel_outline::draw_bare_cff(
            cff2_bare,
            GlyphId(g),
            Scale::Unscaled,
            &mut full,
            &mut FnPen(|c| full_cmds.push(c)),
        );
        assert_eq!(d_fast, d_full, "cff2 draw {g}");
        assert_eq!(fast_cmds, full_cmds, "cff2 draw cmds {g}");
        let l_fast = cff2_outlines.load(GlyphId(g), Scale::Unscaled, &mut fast);
        let l_full =
            sofel_outline::load_bare_cff(cff2_bare, GlyphId(g), Scale::Unscaled, &mut full);
        assert_eq!(l_fast, l_full, "cff2 load {g}");
        assert_eq!(fast.points(), full.points(), "cff2 points {g}");
        assert_eq!(fast.point_tags(), full.point_tags(), "cff2 tags {g}");
        assert_eq!(fast.contour_ends(), full.contour_ends(), "cff2 ends {g}");
        if g == 3 {
            assert_eq!(d_fast, Err(OutlineError::InvalidCharString));
            assert!(fast_cmds.is_empty(), "cff2 514 draw emitted to Pen");
            assert!(fast.points().is_empty(), "cff2 514 load left points");
        }
        assert_eq!(
            cff2_outlines.hb_extents().glyph_extents(GlyphId(g)),
            cff2_hb
                .as_ref()
                .and_then(|c| sofel_outline::cff2_extents(c, g)),
            "cff2 hb_extents {g}"
        );
    }
}

#[test]
fn adr0406_i4_byte_budget_terminates_recursive_subrs() {
    use sofel_font::read::cff::plain;

    let bias = 107i32;
    // lsubr 0: self-recursive.
    // lsubr 1 <-> 2: mutually recursive.
    // lsubr 3..=17: depth-15 fan-out (4 calls per level -> 4^14 invocations, exceeding byte budget).
    let mut lsubrs = vec![
        charstring(&[I(-bias), Op(10), Op(11)]),
        charstring(&[I(2 - bias), Op(10), Op(11)]),
        charstring(&[I(1 - bias), Op(10), Op(11)]),
    ];
    for level in 3..17 {
        let mut s = Vec::new();
        for _ in 0..4 {
            s.push(I(level + 1 - bias));
            s.push(Op(10));
        }
        s.push(Op(11));
        lsubrs.push(charstring(&s));
    }
    let mut leaf_ops = Vec::new();
    for _ in 0..16 {
        leaf_ops.extend([I(0), I(0), Op(21)]);
    }
    leaf_ops.push(Op(11));
    lsubrs.push(charstring(&leaf_ops));

    // gsubr 0 <-> 1: mutually recursive global subrs.
    let gsubrs = vec![
        charstring(&[I(1 - bias), Op(29), Op(11)]),
        charstring(&[I(-bias), Op(29), Op(11)]),
    ];

    let mut spec = Cff1Spec::new(vec![
        charstring(&[Op(14)]),
        // glyph 1: self-recursive local subr
        charstring(&[I(0), I(0), Op(21), I(-bias), Op(10), Op(14)]),
        // glyph 2: mutually recursive local subrs
        charstring(&[I(0), I(0), Op(21), I(1 - bias), Op(10), Op(14)]),
        // glyph 3: mutually recursive global subrs
        charstring(&[I(0), I(0), Op(21), I(-bias), Op(29), Op(14)]),
        // glyph 4: huge byte-count fan-out within depth <= 16
        charstring(&[I(0), I(0), Op(21), I(3 - bias), Op(10), Op(14)]),
    ]);
    spec.lsubrs = lsubrs;
    spec.gsubrs = gsubrs;

    let table = cff1(&spec);
    let bytes = otto_font(5, vec![(b"CFF ", table.clone())]);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let bare = sofel_font::Cff::from_bare(&table, 0).unwrap();
    let cff = outlines.cff().unwrap();
    let (gsubrs_idx, _) = cff.global_subrs();
    let lsubrs_idx = cff.subfont(GlyphId(1)).unwrap().local_subrs;
    let mut stack = [0i32; plain::STACK];
    struct NullPlainSink;
    impl plain::Sink<i32> for NullPlainSink {
        fn move_to(&mut self, _: i32, _: i32) {}
        fn line_to(&mut self, _: i32, _: i32) {}
        fn curve_to(&mut self, _: [i32; 6]) {}
    }

    let (mut fast, mut full) = (Scratch::default(), Scratch::default());
    let hb_cff = sofel_font::HbCff1::new(&font);
    for g in 1..5u32 {
        let cs = cff.char_strings().ft_element(g).unwrap();
        let prog = plain::Program {
            charstring: cs,
            global_subrs: gsubrs_idx.objects().unwrap(),
            local_subrs: lsubrs_idx.objects().unwrap(),
            cff2: false,
            implicit_end: true,
            max_stack: 48,
            max_calls: 16,
            max_bytes: 1_000_000,
            vsindex: 0,
            blend: &(),
        };
        assert!(
            prog.run(&mut stack, &mut NullPlainSink).is_none(),
            "plain::Program must decline glyph {g}"
        );

        let mut fast_cmds = Vec::new();
        let mut full_cmds = Vec::new();
        let draw_fast = outlines.draw(
            GlyphId(g),
            Scale::Unscaled,
            &mut fast,
            &mut FnPen(|c| fast_cmds.push(c)),
        );
        let draw_full = sofel_outline::draw_bare_cff(
            &bare,
            GlyphId(g),
            Scale::Unscaled,
            &mut full,
            &mut FnPen(|c| full_cmds.push(c)),
        );
        assert_eq!(draw_fast, Err(OutlineError::InvalidCharString), "draw {g}");
        assert_eq!(draw_fast, draw_full, "draw matches full {g}");
        assert_eq!(fast_cmds, full_cmds, "draw cmds {g}");
        assert!(fast_cmds.is_empty(), "draw {g} emitted to Pen");

        let load_fast = outlines.load(GlyphId(g), Scale::Unscaled, &mut fast);
        let load_full = sofel_outline::load_bare_cff(&bare, GlyphId(g), Scale::Unscaled, &mut full);
        assert_eq!(load_fast, Err(OutlineError::InvalidCharString), "load {g}");
        assert_eq!(load_fast, load_full, "load matches full {g}");
        assert!(fast.points().is_empty(), "load {g} left points");
        assert!(fast.point_tags().is_empty(), "load {g} left tags");
        assert!(fast.contour_ends().is_empty(), "load {g} left ends");

        assert_eq!(
            outlines.hb_extents().glyph_extents(GlyphId(g)),
            None,
            "hb_extents {g}"
        );
        assert_eq!(
            hb_cff
                .as_ref()
                .and_then(|c| sofel_outline::cff1_extents(c, g)),
            None,
            "hb_cff full extents {g}"
        );
    }
}

#[test]
fn adr0436_i1_i2_plain_path_and_program_matches_bare_cff() {
    // Tests PlainPath & Program::run parity vs full interpreter across:
    // - 1/2/3/5-byte operands (including fractional 5-byte fixed values)
    // - 1..=48+ operand runs
    // - zero-length device lines & single-line closed contour drop
    // - Close vs CloseWithLine contours
    let mut run_48 = vec![I(0), I(0), Op(21)];
    run_48.extend(core::iter::repeat_n(I(10), 48));
    run_48.push(Op(6)); // hlineto
    run_48.push(Op(14));

    let mut run_49 = vec![I(0), I(0), Op(21)];
    run_49.extend(core::iter::repeat_n(I(10), 49));
    run_49.push(Op(6)); // declines in plain -> falls back cleanly
    run_49.push(Op(14));

    let glyph_cases = vec![
        charstring(&[Op(14)]),
        // Single-line zero-length contour followed by real closed triangle (`Close`).
        charstring(&[
            I(100),
            I(100),
            Op(21),
            I(0),
            I(0),
            Op(5),
            I(10),
            I(10),
            Op(21),
            I(200),
            Op(6),
            I(150),
            Op(7),
            I(-200),
            I(-150),
            Op(5),
            Op(14),
        ]),
        // Fractional 5-byte fixed coordinates + curves (`CloseWithLine` when end != start).
        charstring(&[
            F(0x0064_0020),
            F(-0x0032_0020),
            Op(21),
            F(0x0020_0010),
            F(0x0030_0030),
            I(40),
            I(-20),
            I(30),
            I(10),
            Op(8),
            I(100),
            I(50),
            I(0),
            I(60),
            Op(31), // hvcurveto
            I(0),
            I(40),
            I(-30),
            I(-20),
            Op(26), // vvcurveto
            Op(14),
        ]),
        charstring(&run_48),
        charstring(&run_49),
    ];

    let cff1_table = cff1(&Cff1Spec::new(glyph_cases));
    let bytes = otto_font(5, vec![(b"CFF ", cff1_table.clone())]);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());
    let bare = sofel_font::Cff::from_bare(&cff1_table, 0).unwrap();
    let hb_cff = sofel_font::HbCff1::new(&font);
    let (mut fast, mut full) = (Scratch::default(), Scratch::default());

    for scale in [Scale::Unscaled, Scale::pixels(&font, 48, 48)] {
        for g in 0..5u32 {
            let mut fast_cmds = Vec::new();
            let mut full_cmds = Vec::new();
            let d_fast = outlines.draw(
                GlyphId(g),
                scale,
                &mut fast,
                &mut FnPen(|c| fast_cmds.push(c)),
            );
            let d_full = sofel_outline::draw_bare_cff(
                &bare,
                GlyphId(g),
                scale,
                &mut full,
                &mut FnPen(|c| full_cmds.push(c)),
            );
            assert_eq!(d_fast, d_full, "draw g={g} scale={scale:?}");
            assert_eq!(fast_cmds, full_cmds, "draw cmds g={g} scale={scale:?}");

            let l_fast = outlines.load(GlyphId(g), scale, &mut fast);
            let l_full = sofel_outline::load_bare_cff(&bare, GlyphId(g), scale, &mut full);
            assert_eq!(l_fast, l_full, "load g={g} scale={scale:?}");
            assert_eq!(fast.points(), full.points(), "points g={g} scale={scale:?}");
            assert_eq!(
                fast.point_tags(),
                full.point_tags(),
                "tags g={g} scale={scale:?}"
            );
            assert_eq!(
                fast.contour_ends(),
                full.contour_ends(),
                "ends g={g} scale={scale:?}"
            );

            assert_eq!(
                outlines.hb_extents().glyph_extents(GlyphId(g)),
                hb_cff
                    .as_ref()
                    .and_then(|c| sofel_outline::cff1_extents(c, g)),
                "hb_extents g={g}"
            );
        }
    }
}

#[test]
fn adr0444_i1_i2_fused_replay_axis_lines_and_matrix_parity() {
    // Tests fused transform + cbox + replay, axis-specific h_line_to / v_line_to,
    // zero-length device suppression on single axis, contour Close parity,
    // identity vs non-identity FontMatrix + offset, and Fixed(i32::MAX) scale.
    let glyph_cases = vec![
        charstring(&[Op(14)]),
        // Mixed 1/2/5-byte operands with hlineto (1 arg, zero-length step) and vlineto (3 args).
        charstring(&[
            I(10),
            I(20),
            Op(21),
            F(0x0000_0001), // sub-unit delta that rounds to zero device move
            Op(6),          // hlineto (suppressed)
            I(250),
            I(-120),
            I(-250),
            Op(7), // vlineto (3 args: v, h, v)
            Op(14),
        ]),
        // Curves + contour Close parity.
        charstring(&[
            I(0),
            I(0),
            Op(21),
            I(200),
            I(100),
            I(300),
            I(-50),
            I(-100),
            I(-50),
            Op(8),
            I(150),
            I(25),
            I(-150),
            I(25),
            Op(31),
            Op(14),
        ]),
    ];

    // Case A: identity FontMatrix (0.001 0 0 0.001 0 0).
    let id_table = cff1(&Cff1Spec::new(glyph_cases.clone()));
    // Case B: non-identity FontMatrix + non-zero translation.
    let mut non_id_spec = Cff1Spec::new(glyph_cases);
    let mut top = Vec::new();
    for s in ["0.002", "0.0005", "-0.0002", "0.0015", "10", "-5"] {
        top.extend(d_real(s));
    }
    top.extend(d_op(op::FONT_MATRIX));
    non_id_spec.top = top;
    let non_id_table = cff1(&non_id_spec);

    for (label, table) in [("identity", id_table), ("non_identity", non_id_table)] {
        let bytes = otto_font(3, vec![(b"CFF ", table.clone())]);
        let font = Font::new(&bytes, 0).unwrap();
        let outlines = Outlines::new(font.default_instance());
        let bare = sofel_font::Cff::from_bare(&table, 0).unwrap();
        let (mut fast, mut full) = (Scratch::default(), Scratch::default());

        let huge_scale = Scale::Scaled {
            x: Fixed(i32::MAX),
            y: Fixed(i32::MAX),
        };
        for scale in [Scale::Unscaled, Scale::pixels(&font, 48, 48), huge_scale] {
            for g in 0..3u32 {
                let mut fast_cmds = Vec::new();
                let mut full_cmds = Vec::new();
                let d_fast = outlines.draw(
                    GlyphId(g),
                    scale,
                    &mut fast,
                    &mut FnPen(|c| fast_cmds.push(c)),
                );
                let d_full = sofel_outline::draw_bare_cff(
                    &bare,
                    GlyphId(g),
                    scale,
                    &mut full,
                    &mut FnPen(|c| full_cmds.push(c)),
                );
                assert_eq!(d_fast, d_full, "{label} draw g={g} scale={scale:?}");
                assert_eq!(fast_cmds, full_cmds, "{label} cmds g={g} scale={scale:?}");

                let l_fast = outlines.load(GlyphId(g), scale, &mut fast);
                let l_full = sofel_outline::load_bare_cff(&bare, GlyphId(g), scale, &mut full);
                assert_eq!(l_fast, l_full, "{label} load g={g} scale={scale:?}");
                assert_eq!(fast.points(), full.points(), "{label} points g={g}");
                assert_eq!(fast.point_tags(), full.point_tags(), "{label} tags g={g}");
                assert_eq!(
                    fast.contour_ends(),
                    full.contour_ends(),
                    "{label} ends g={g}"
                );
            }
        }
    }
}
