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
use sofel_geom::{Command, FnPen, Point, div_fix, mul_fix, vector_length};
use sofel_outline::{CBox, OutlineError, OutlineInfo, Scale, Scratch, draw};

fn p(x: i32, y: i32) -> Point {
    Point { x, y }
}

fn run(
    font: &[u8],
    glyph: u32,
    scale: impl Fn(&Font) -> Scale,
) -> (Vec<Command>, Result<OutlineInfo, OutlineError>) {
    let f = Font::new(font, 0).unwrap();
    let mut log = Vec::new();
    let mut scratch = Scratch::default();
    let r = draw(
        f.default_instance(),
        GlyphId(glyph),
        scale(&f),
        &mut scratch,
        &mut FnPen(|c| log.push(c)),
    );
    (log, r)
}

fn unscaled(font: &[u8], glyph: u32) -> Vec<Command> {
    let (log, r) = run(font, glyph, |_| Scale::Unscaled);
    r.unwrap();
    log
}

fn one(glyph: Vec<u8>) -> Vec<u8> {
    glyph_font(&[Vec::new(), glyph], false, false)
}

use Command::{Close as Z, CubicTo as C, LineTo as L, MoveTo as M, QuadTo as Q};

#[test]
fn lines() {
    let font = one(simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::On(0, 700),
            Pt::On(500, 700),
            Pt::On(500, 0),
        ]],
        false,
        &[],
    ));
    assert_eq!(
        unscaled(&font, 1),
        vec![
            M(p(0, 0)),
            L(p(0, 700)),
            L(p(500, 700)),
            L(p(500, 0)),
            L(p(0, 0)),
            Z
        ]
    );
}

#[test]
fn implied_points_truncate_toward_zero() {
    let font = one(simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::Off(100, 101),
            Pt::Off(201, -3),
            Pt::Off(-100, -6),
            Pt::On(300, 0),
        ]],
        false,
        &[],
    ));
    assert_eq!(
        unscaled(&font, 1),
        vec![
            M(p(0, 0)),
            Q(p(100, 101), p(150, 49)),
            // (-3 + -6) / 2 is -4, truncated toward zero.
            Q(p(201, -3), p(50, -4)),
            Q(p(-100, -6), p(300, 0)),
            L(p(0, 0)),
            Z
        ]
    );
}

#[test]
fn contours_starting_off_curve() {
    // The last point is on the curve: start there.
    let font = one(simple_glyph(
        &[&[Pt::Off(0, 100), Pt::On(100, 100), Pt::On(100, 0)]],
        false,
        &[],
    ));
    assert_eq!(
        unscaled(&font, 1),
        vec![M(p(100, 0)), Q(p(0, 100), p(100, 100)), L(p(100, 0)), Z]
    );
    // All off: start at the middle of the first and last points.
    let font = one(simple_glyph(
        &[&[Pt::Off(0, 0), Pt::Off(100, 0), Pt::Off(100, 100)]],
        false,
        &[],
    ));
    assert_eq!(
        unscaled(&font, 1),
        vec![
            M(p(50, 50)),
            Q(p(0, 0), p(50, 0)),
            Q(p(100, 0), p(100, 50)),
            Q(p(100, 100), p(50, 50)),
            Z
        ]
    );
}

#[test]
fn single_points_and_empty_glyphs() {
    let font = one(simple_glyph(&[&[Pt::On(5, 5)]], false, &[]));
    assert_eq!(unscaled(&font, 1), vec![M(p(5, 5)), L(p(5, 5)), Z]);
    let (log, r) = run(&font, 0, |_| Scale::Unscaled);
    assert!(log.is_empty());
    assert_eq!(
        r.unwrap(),
        OutlineInfo {
            overlap: false,
            cbox: CBox::default()
        }
    );
}

#[test]
fn cubic_curves_only_in_extended_fonts() {
    let g = simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::Cubic(10, 20),
            Pt::Cubic(30, 40),
            Pt::On(50, 0),
        ]],
        false,
        &[],
    );
    let ext = glyph_font(&[Vec::new(), g.clone()], false, true);
    assert_eq!(
        unscaled(&ext, 1),
        vec![M(p(0, 0)), C(p(10, 20), p(30, 40), p(50, 0)), L(p(0, 0)), Z]
    );
    let plain = one(g);
    assert_eq!(
        unscaled(&plain, 1),
        vec![
            M(p(0, 0)),
            Q(p(10, 20), p(20, 30)),
            Q(p(30, 40), p(50, 0)),
            L(p(0, 0)),
            Z
        ]
    );
}

#[test]
fn scaling_uses_mul_fix_without_rounding() {
    let font = one(simple_glyph(
        &[&[Pt::On(-7, 13), Pt::On(999, -1000)]],
        false,
        &[],
    ));
    let (log, r) = run(&font, 1, |f| Scale::pixels(f, 16, 16));
    r.unwrap();
    let s = div_fix(16 * 64, 1000);
    let sp = |x: i32, y: i32| p(mul_fix(x, s), mul_fix(y, s));
    assert_eq!(
        log,
        vec![M(sp(-7, 13)), L(sp(999, -1000)), L(sp(-7, 13)), Z]
    );
    // Different x and y sizes.
    let (log, _) = run(&font, 1, |f| Scale::pixels(f, 10, 20));
    assert_eq!(
        log[0],
        M(p(
            mul_fix(-7, div_fix(640, 1000)),
            mul_fix(13, div_fix(1280, 1000))
        ))
    );
}

#[test]
fn control_box_includes_off_curve_points() {
    let font = one(simple_glyph(
        &[&[Pt::On(0, 0), Pt::Off(-50, 900), Pt::On(100, 0)]],
        true,
        &[],
    ));
    let (_, r) = run(&font, 1, |_| Scale::Unscaled);
    assert_eq!(
        r.unwrap(),
        OutlineInfo {
            overlap: true,
            cbox: CBox {
                x_min: -50,
                y_min: 0,
                x_max: 100,
                y_max: 900
            }
        }
    );
}

fn tri() -> Vec<u8> {
    simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(100, 0), Pt::On(0, 200)]],
        false,
        &[],
    )
}

fn moves(cmds: &[Command]) -> Vec<Point> {
    cmds.iter()
        .filter_map(|c| match c {
            M(p) | L(p) => Some(*p),
            _ => None,
        })
        .collect()
}

#[test]
fn composite_offsets() {
    let font = glyph_font(
        &[
            Vec::new(),
            tri(),
            composite_glyph(
                &[comp(1, Args::Xy(10, -20)), comp(1, Args::Xy(0, 0))],
                [0; 4],
                false,
            ),
        ],
        false,
        false,
    );
    let m = moves(&unscaled(&font, 2));
    assert_eq!(&m[..4], &[p(10, -20), p(110, -20), p(10, 180), p(10, -20)]);
    assert_eq!(&m[4..], &[p(0, 0), p(100, 0), p(0, 200), p(0, 0)]);
    // Scaled: the offset is scaled like the points.
    let (log, _) = run(&font, 2, |f| Scale::pixels(f, 16, 16));
    let s = div_fix(1024, 1000);
    assert_eq!(
        log[0],
        M(p(
            mul_fix(0, s) + mul_fix(10, s),
            mul_fix(0, s) + mul_fix(-20, s)
        ))
    );
}

#[test]
fn composite_transforms() {
    let half = Comp {
        glyph: 1,
        args: Args::Xy(40, 40),
        xf: Xf::Scale(0x2000),
        flags: 0,
    };
    let half_scaled_offset = Comp {
        flags: SCALED_COMPONENT_OFFSET,
        ..half
    };
    let swap = Comp {
        glyph: 1,
        args: Args::Xy(0, 0),
        xf: Xf::TwoByTwo(0, 0x4000, 0x4000, 0),
        flags: 0,
    };
    let font = glyph_font(
        &[
            Vec::new(),
            tri(),
            composite_glyph(&[half], [0; 4], false),
            composite_glyph(&[half_scaled_offset], [0; 4], false),
            composite_glyph(&[swap], [0; 4], false),
        ],
        false,
        false,
    );
    assert_eq!(
        &moves(&unscaled(&font, 2))[..3],
        &[p(40, 40), p(90, 40), p(40, 140)]
    );
    // SCALED_COMPONENT_OFFSET scales the offset by hypot(xx, xy).
    let k = vector_length(0x8000, 0);
    let o = mul_fix(40, k);
    assert_eq!(
        &moves(&unscaled(&font, 3))[..3],
        &[p(o, o), p(50 + o, o), p(o, 100 + o)]
    );
    // xx=0, yx=1, xy=1, yy=0 swaps x and y.
    assert_eq!(
        &moves(&unscaled(&font, 4))[..3],
        &[p(0, 0), p(0, 100), p(200, 0)]
    );
}

#[test]
fn point_matching() {
    // Put component 2's point 0 on component 1's point 1.
    let c = composite_glyph(
        &[comp(1, Args::Xy(0, 0)), comp(1, Args::Points(1, 0))],
        [0; 4],
        false,
    );
    let font = glyph_font(&[Vec::new(), tri(), c], false, false);
    let m = moves(&unscaled(&font, 2));
    assert_eq!(&m[4..7], &[p(100, 0), p(200, 0), p(100, 200)]);
    // A point number out of range fails.
    let bad = composite_glyph(
        &[comp(1, Args::Xy(0, 0)), comp(1, Args::Points(3, 0))],
        [0; 4],
        false,
    );
    let font = glyph_font(&[Vec::new(), tri(), bad], false, false);
    assert_eq!(
        run(&font, 2, |_| Scale::Unscaled).1,
        Err(OutlineError::InvalidComposite)
    );
}

#[test]
fn nested_composites_and_their_limits() {
    let inner = composite_glyph(&[comp(1, Args::Xy(1, 1))], [0; 4], false);
    let outer = composite_glyph(&[comp(2, Args::Xy(10, 10))], [0; 4], false);
    let cycle = composite_glyph(&[comp(4, Args::Xy(0, 0))], [0; 4], false);
    let out_of_range = composite_glyph(&[comp(99, Args::Xy(0, 0))], [0; 4], false);
    let font = glyph_font(
        &[Vec::new(), tri(), inner, outer, cycle, out_of_range],
        false,
        false,
    );
    assert_eq!(moves(&unscaled(&font, 3))[0], p(11, 11));
    assert_eq!(
        run(&font, 4, |_| Scale::Unscaled).1,
        Err(OutlineError::InvalidComposite)
    );
    assert_eq!(
        run(&font, 5, |_| Scale::Unscaled).1,
        Err(OutlineError::InvalidComposite)
    );
    // A chain deeper than 100 levels fails.
    let mut glyphs = vec![Vec::new(), tri()];
    for i in 2..105u32 {
        glyphs.push(composite_glyph(
            &[comp(i - 1, Args::Xy(0, 0))],
            [0; 4],
            false,
        ));
    }
    let font = glyph_font(&glyphs, true, false);
    assert!(run(&font, 100, |_| Scale::Unscaled).1.is_ok());
    assert_eq!(
        run(&font, 104, |_| Scale::Unscaled).1,
        Err(OutlineError::InvalidComposite)
    );
}

#[test]
fn overlap_flags() {
    let first = Comp {
        flags: OVERLAP_COMPOUND,
        ..comp(1, Args::Xy(0, 0))
    };
    let font = glyph_font(
        &[
            Vec::new(),
            tri(),
            composite_glyph(&[first, comp(1, Args::Xy(5, 5))], [0; 4], false),
            composite_glyph(&[comp(1, Args::Xy(5, 5)), first], [0; 4], false),
            simple_glyph(&[&[Pt::On(0, 0), Pt::On(1, 1)]], true, &[]),
            composite_glyph(&[comp(4, Args::Xy(5, 5))], [0; 4], false),
        ],
        false,
        false,
    );
    let overlap = |g| run(&font, g, |_| Scale::Unscaled).1.unwrap().overlap;
    assert!(overlap(2));
    assert!(!overlap(3));
    assert!(overlap(4));
    assert!(overlap(5)); // a simple component with OVERLAP_SIMPLE
}

#[test]
fn errors() {
    let font = one(tri());
    assert_eq!(
        run(&font, 2, |_| Scale::Unscaled).1,
        Err(OutlineError::InvalidGlyphIndex)
    );
    let mut broken = tri();
    broken.truncate(broken.len() - 1);
    // Long loca: no padding byte that could stand in for the cut one.
    let font = glyph_font(&[Vec::new(), broken], true, false);
    assert_eq!(
        run(&font, 1, |_| Scale::Unscaled).1,
        Err(OutlineError::InvalidOutline)
    );
    let font = one(vec![0; 6]);
    assert_eq!(
        run(&font, 1, |_| Scale::Unscaled).1,
        Err(OutlineError::InvalidOutline)
    );
}

#[test]
fn loca_is_read_like_freetype() {
    // Glyphs 1 and 2 are triangles; break loca entries in the long format.
    let glyphs = vec![Vec::new(), tri(), tri()];
    let (glyf, loca) = glyf_loca(&glyphs, true);
    let build = |loca: &[u8]| {
        let base = glyph_font(&glyphs, true, false);
        // Replace the loca bytes in place (same length).
        let s = sofel_font::read::sfnt::Sfnt::new(&base).unwrap();
        let r = s.record(sofel_font::read::Tag::new(b"loca")).unwrap();
        let mut f = base.clone();
        f[r.offset as usize..r.offset as usize + loca.len()].copy_from_slice(loca);
        f
    };
    let n = glyf.len() as u32;
    // The last glyph ends past glyf: cut at the end of glyf.
    let mut l = loca.clone();
    l[12..16].copy_from_slice(&(n + 100).to_be_bytes());
    assert!(run(&build(&l), 2, |_| Scale::Unscaled).1.is_ok());
    // Another glyph ends past glyf: empty.
    let mut l = loca.clone();
    l[8..12].copy_from_slice(&(n + 100).to_be_bytes());
    let (log, r) = run(&build(&l), 1, |_| Scale::Unscaled);
    assert!(r.is_ok() && log.is_empty());
    // Unsorted: from the start to the end of glyf.
    let mut l = loca.clone();
    l[4..8].copy_from_slice(&(n / 2).to_be_bytes());
    l[8..12].copy_from_slice(&0u32.to_be_bytes());
    let (log, r) = run(&build(&l), 1, |_| Scale::Unscaled);
    assert!(r.is_ok() && !log.is_empty());
}

#[test]
fn scratch_is_reused() {
    let font = one(tri());
    let f = Font::new(&font, 0).unwrap();
    let mut scratch = Scratch::default();
    let mut a = Vec::new();
    let mut b = Vec::new();
    draw(
        f.default_instance(),
        GlyphId(1),
        Scale::Unscaled,
        &mut scratch,
        &mut FnPen(|c| a.push(c)),
    )
    .unwrap();
    draw(
        f.default_instance(),
        GlyphId(1),
        Scale::Unscaled,
        &mut scratch,
        &mut FnPen(|c| b.push(c)),
    )
    .unwrap();
    assert_eq!(a, b);
}

#[test]
fn decompose_moves_points_before_finding_implied_ones() {
    // Two off-curve points whose sum is odd and negative: -1 / 2 is 0
    // (toward zero), but after moving by 64, 127 / 2 is 63, i.e. -1.
    let font = one(simple_glyph(
        &[&[Pt::On(-10, 0), Pt::Off(-1, 5), Pt::Off(0, 5), Pt::On(10, 0)]],
        false,
        &[],
    ));
    let f = Font::new(&font, 0).unwrap();
    let mut scratch = Scratch::default();
    sofel_outline::load(
        f.default_instance(),
        GlyphId(1),
        Scale::Unscaled,
        &mut scratch,
    )
    .unwrap();
    let mut plain = Vec::new();
    scratch
        .decompose(p(0, 0), 1, &mut FnPen(|c| plain.push(c)))
        .unwrap();
    assert_eq!(plain[1], Q(p(-1, 5), p(0, 5)));
    let mut moved = Vec::new();
    scratch
        .decompose(p(64, 0), 1, &mut FnPen(|c| moved.push(c)))
        .unwrap();
    assert_eq!(moved[1], Q(p(63, 5), p(63, 5)));
    // Multiplying first leaves no remainder.
    let mut times4 = Vec::new();
    scratch
        .decompose(p(0, 0), 4, &mut FnPen(|c| times4.push(c)))
        .unwrap();
    assert_eq!(times4[1], Q(p(-4, 20), p(-2, 20)));
}

// Phantom point 1 (ADR 0018).

/// A font with `glyphs` and the given `hhea` count and `hmtx` bytes, or
/// neither.
fn metrics_font(glyphs: &[Vec<u8>], metrics: Option<(u16, Vec<u8>)>) -> Vec<u8> {
    let (glyf, loca) = glyf_loca(glyphs, true);
    let mut tables: Vec<(&'static [u8; 4], Vec<u8>)> = vec![
        (
            b"head",
            head(HeadSpec {
                index_to_loc_format: 1,
                ..Default::default()
            }),
        ),
        (b"maxp", maxp05(glyphs.len() as u16)),
        (b"glyf", glyf),
        (b"loca", loca),
    ];
    if let Some((n, data)) = metrics {
        tables.push((b"hhea", hhea(n)));
        tables.push((b"hmtx", data));
    }
    tables.sort_by_key(|(t, _)| **t);
    sfnt(&tables)
}

/// A triangle whose xMin is 100.
fn tri100() -> Vec<u8> {
    simple_glyph(
        &[&[Pt::On(100, 0), Pt::On(200, 0), Pt::On(100, 200)]],
        false,
        &[],
    )
}

fn info(font: &[u8], glyph: u32, scale: impl Fn(&Font) -> Scale) -> (Vec<Point>, CBox) {
    let (log, r) = run(font, glyph, scale);
    (moves(&log), r.unwrap().cbox)
}

#[test]
fn no_shift_when_lsb_is_x_min() {
    let font = metrics_font(
        &[Vec::new(), tri100()],
        Some((2, hmtx(&[(500, 0), (500, 100)], &[]))),
    );
    let (m, cbox) = info(&font, 1, |_| Scale::Unscaled);
    assert_eq!(&m[..3], &[p(100, 0), p(200, 0), p(100, 200)]);
    assert_eq!(cbox.x_min, 100);
}

#[test]
fn shift_by_x_min_minus_lsb() {
    // pp1.x = 100 - 30 = 70.
    let font = metrics_font(
        &[Vec::new(), tri100()],
        Some((2, hmtx(&[(500, 0), (500, 30)], &[]))),
    );
    let (m, cbox) = info(&font, 1, |_| Scale::Unscaled);
    assert_eq!(&m[..3], &[p(30, 0), p(130, 0), p(30, 200)]);
    assert_eq!(
        cbox,
        CBox {
            x_min: 30,
            y_min: 0,
            x_max: 130,
            y_max: 200
        }
    );
    // 48 pixels: the points and pp1.x are scaled with mul_fix, not rounded.
    let s = div_fix(48 * 64, 1000);
    let (m, cbox) = info(&font, 1, |f| Scale::pixels(f, 48, 48));
    let sx = |x: i32| mul_fix(x, s) - mul_fix(70, s);
    assert_eq!(
        &m[..3],
        &[p(sx(100), 0), p(sx(200), 0), p(sx(100), mul_fix(200, s))]
    );
    assert_eq!(cbox.x_min, sx(100));
    assert_eq!(cbox.x_max, sx(200));
    // A negative lsb shifts right.
    let font = metrics_font(
        &[Vec::new(), tri100()],
        Some((2, hmtx(&[(500, 0), (500, -20)], &[]))),
    );
    assert_eq!(info(&font, 1, |_| Scale::Unscaled).1.x_min, -20);
}

#[test]
fn lsb_is_read_like_freetype() {
    let glyphs = [Vec::new(), tri100(), tri100()];
    let x_min = |metrics| {
        info(&metrics_font(&glyphs, metrics), 2, |_| Scale::Unscaled)
            .1
            .x_min
    };
    // Beyond numberOfHMetrics: from the leftSideBearings array.
    assert_eq!(x_min(Some((1, hmtx(&[(500, 0)], &[7, 40])))), 40);
    // The array is cut short: 0.
    assert_eq!(x_min(Some((1, hmtx(&[(500, 0)], &[7])))), 0);
    // A long metric cut short: 0.
    let mut h = hmtx(&[(500, 0), (500, 0), (500, 40)], &[]);
    h.truncate(10);
    assert_eq!(x_min(Some((3, h))), 0);
    // numberOfHMetrics is 0: 0.
    assert_eq!(x_min(Some((0, hmtx(&[], &[40, 40, 40])))), 0);
    // No hhea and hmtx: 0.
    assert_eq!(x_min(None), 0);
}

#[test]
fn composites_use_their_own_phantom_points() {
    let glyphs = |flags: u16, x_min: i16, lsb: i16| {
        // Glyph 1 has pp1.x = 100 - 60 = 40; glyph 2 (the composite) has
        // pp1.x = x_min - lsb.
        let c = Comp {
            flags,
            ..comp(1, Args::Xy(10, 0))
        };
        metrics_font(
            &[
                Vec::new(),
                tri100(),
                composite_glyph(&[c], [x_min, 0, 210, 200], false),
            ],
            Some((3, hmtx(&[(500, 0), (500, 60), (500, lsb)], &[]))),
        )
    };
    // Without USE_MY_METRICS: the composite's own header and lsb.
    let (m, _) = info(&glyphs(0, 110, 100), 2, |_| Scale::Unscaled);
    assert_eq!(m[0], p(100, 0));
    let (m, _) = info(&glyphs(0, 110, 110), 2, |_| Scale::Unscaled);
    assert_eq!(m[0], p(110, 0));
    // With USE_MY_METRICS: the component's pp1.x (40), whatever the
    // composite says, and not moved by the component's offset.
    let (m, _) = info(&glyphs(USE_MY_METRICS, 110, 110), 2, |_| Scale::Unscaled);
    assert_eq!(m[0], p(70, 0));
    let s = div_fix(48 * 64, 1000);
    let (m, _) = info(&glyphs(USE_MY_METRICS, 110, 110), 2, |f| {
        Scale::pixels(f, 48, 48)
    });
    assert_eq!(m[0].x, mul_fix(100, s) + mul_fix(10, s) - mul_fix(40, s));
}

#[test]
fn use_my_metrics_in_nested_composites_and_empty_components() {
    let my = |glyph| Comp {
        flags: USE_MY_METRICS,
        ..comp(glyph, Args::Xy(0, 0))
    };
    let font = metrics_font(
        &[
            Vec::new(),
            tri100(),
            // 2: takes glyph 1's pp1.x = 100 - 60 = 40.
            composite_glyph(&[my(1)], [100, 0, 200, 200], false),
            // 3: plain component 2: its own pp1.x = 100 - 100 = 0.
            composite_glyph(&[comp(2, Args::Xy(0, 0))], [100, 0, 200, 200], false),
            // 4: USE_MY_METRICS on 2, which took 1's: 40.
            composite_glyph(&[my(2)], [100, 0, 200, 200], false),
            // 5: USE_MY_METRICS on the empty glyph 0 (lsb 15): pp1.x = 0 - 15,
            // and then the triangle.
            composite_glyph(&[my(0), comp(1, Args::Xy(0, 0))], [100, 0, 200, 200], false),
        ],
        Some((
            6,
            hmtx(
                &[
                    (500, 15),
                    (500, 60),
                    (500, 0),
                    (500, 100),
                    (500, 0),
                    (500, 100),
                ],
                &[],
            ),
        )),
    );
    let x = |g| info(&font, g, |_| Scale::Unscaled).0[0].x;
    assert_eq!(x(2), 60);
    assert_eq!(x(3), 100);
    assert_eq!(x(4), 60);
    assert_eq!(x(5), 115);
}

#[test]
fn empty_glyphs_do_not_move() {
    let font = metrics_font(
        &[Vec::new(), tri100()],
        Some((2, hmtx(&[(500, 40), (500, 30)], &[]))),
    );
    let (log, r) = run(&font, 0, |_| Scale::Unscaled);
    assert!(log.is_empty());
    assert_eq!(r.unwrap().cbox, CBox::default());
}

#[test]
fn adr0064_i1_mono_loader_executes_the_glyph_program() {
    let bytes = one(simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(100, 101), Pt::On(200, 0)]],
        false,
        &[0x00, 0xb1, 1, 128, 0x48],
    ));
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = sofel_outline::Outlines::new(font.default_instance());
    let mut scratch = Scratch::default();
    outlines
        .load_truetype_mono(GlyphId(1), 16, &mut scratch)
        .unwrap();
    assert_eq!(scratch.points()[1].y, 128);
}

#[test]
fn adr0064_i1_small_ppem_prep_disables_glyph_hinting() {
    let g = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(100, 101), Pt::On(200, 0)]],
        false,
        &[0x00, 0xb1, 1, 128, 0x48],
    );
    let bytes = glyph_font_with(
        &[Vec::new(), g],
        false,
        false,
        vec![(
            b"prep",
            vec![0x4b, 0xb0, 9, 0x50, 0x58, 0xb1, 1, 1, 0x8e, 0x59],
        )],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = sofel_outline::Outlines::new(font.default_instance());
    for ppem in [8, 9] {
        let mut s = Scratch::default();
        outlines
            .load(GlyphId(1), Scale::pixels(&font, ppem, ppem), &mut s)
            .unwrap();
        let unhinted = s.points()[1].y;
        outlines
            .load_truetype_mono(GlyphId(1), ppem, &mut s)
            .unwrap();
        assert_eq!(s.points()[1].y, if ppem == 8 { unhinted } else { 128 });
    }
}

#[test]
fn adr0064_i1_composite_runs_after_hinted_children_are_placed() {
    let child = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(70, 90), Pt::On(100, 0)]],
        false,
        &[0, 0xb1, 1, 64, 0x48],
    );
    let mut second = comp(1, Args::Xy(200, 0));
    second.flags = sofel_font::read::glyf::WE_HAVE_INSTRUCTIONS;
    let mut parent = composite_glyph(&[comp(1, Args::Xy(0, 0)), second], [0, 0, 300, 90], false);
    parent.extend_from_slice(&[0, 5, 0, 0xb1, 4, 150, 0x48]);
    let data = glyph_font(&[vec![], child, parent], false, false);
    let font = Font::new(&data, 0).unwrap();
    let mut scratch = Scratch::default();
    sofel_outline::Outlines::new(font.default_instance())
        .load_truetype_mono(GlyphId(2), 16, &mut scratch)
        .unwrap();
    assert_eq!(scratch.points()[1].y, 64);
    assert_eq!(scratch.points()[4].y, 150);
}

#[test]
fn adr0064_i1_flip_instructions_update_outline_curve_tags() {
    // FLIPRGON 1..2, FLIPRGOFF 2..3, SLOOP 2 then FLIPPT 0,3.
    let code = [
        0xb1, 1, 2, 0x81, 0xb1, 2, 3, 0x82, 0xb0, 2, 0x17, 0xb1, 0, 3, 0x80,
    ];
    let scratch = hinted_square(&code);
    // FreeType v35, 16 ppem, FT_LOAD_TARGET_MONO | FT_LOAD_NO_AUTOHINT.
    assert_eq!(scratch.point_tags(), &[4, 1, 0, 1]);
    assert_eq!(scratch.contour_ends(), &[3]);
}

#[test]
fn adr0064_i1_untouch_only_clears_the_freedom_vector_axes() {
    // Set the same control point in x and y, then untouch it along y.
    let scratch = hinted_square(&[
        0x01, 0xb1, 1, 64, 0x48, 0x00, 0xb1, 1, 128, 0x48, 0xb0, 1, 0x29,
    ]);
    assert_eq!(scratch.point_tags(), &[5, 8, 0, 1]);
    assert_eq!(scratch.points()[1], Point { x: 64, y: 128 });
}

fn hinted_square(code: &[u8]) -> Scratch {
    let glyph = simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::Off(0, 1000),
            Pt::Off(1000, 1000),
            Pt::On(1000, 0),
        ]],
        false,
        code,
    );
    let data = glyph_font(&[vec![], glyph], true, false);
    let font = Font::new(&data, 0).unwrap();
    let mut scratch = Scratch::default();
    sofel_outline::Outlines::new(font.default_instance())
        .load_truetype_mono(GlyphId(1), 16, &mut scratch)
        .unwrap();
    scratch
}

#[test]
fn adr0064_i1_diagonal_mdap_msirp_match_freetype_v35_outline() {
    let scratch = hinted_square(&[
        0x01, 0xb1, 1, 30, 0x48, 0x00, 0xb1, 1, 40, 0x48, 0xb1, 3, 4, 0x0a, 0x0e, 0xb0, 1, 0x2f,
        0xb1, 2, 100, 0x3b,
    ]);
    assert_eq!(
        scratch.points(),
        &[
            Point { x: 0, y: 0 },
            Point { x: 38, y: 51 },
            Point { x: 262, y: 8 },
            Point { x: 1024, y: 0 }
        ]
    );
    assert_eq!(scratch.point_tags(), &[5, 24, 24, 1]);
}

#[test]
fn adr0064_i1_shpix_matches_freetype_on_a_diagonal_negative_distance() {
    let scratch = hinted_square(&[0xb1, 3, 4, 0x0b, 0xb0, 1, 0xb8, 0xff, 0x9c, 0x38]);
    assert_eq!(scratch.points()[1], Point { x: -60, y: 944 });
    assert_eq!(scratch.point_tags(), &[5, 24, 0, 1]);
}

#[test]
fn adr0064_i1_isect_uses_the_crossing_or_parallel_midpoint() {
    for (indices, expected) in [
        ([0, 2, 1, 3], Point { x: 512, y: 512 }),
        ([0, 1, 0, 1], Point { x: 0, y: 512 }),
    ] {
        let [a0, a1, b0, b1] = indices;
        let scratch = hinted_square(&[0xb4, 3, a0, a1, b0, b1, 0x0f]);
        assert_eq!(scratch.points()[3], expected);
        assert_eq!(scratch.point_tags()[3], 25);
    }
}

#[test]
fn adr0064_i1_gx_instructions_read_the_selected_location() {
    use sofel_font::var::Location;
    let glyph = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(40, 0), Pt::On(0, 40)]],
        false,
        &[0x01, 0xb0, 1, 0x91, 0x48, 0x00, 0xb0, 1, 0x92, 0x48],
    );
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [-65536i32, 0, 65536] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    let gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 26, 0, 2, 0, 0, 0, 0, 0, 26, 0, 0, 0, 0, 0, 0,
    ];
    let bytes = glyph_font_with(
        &[vec![], glyph],
        false,
        false,
        vec![(b"fvar", fvar), (b"gvar", gvar)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    for (raw, expected) in [(0, 0), (67, 16), (-67, -17)] {
        let location = Location::from_normalized_16_16(&font, &[sofel_font::read::Fixed(raw)]);
        let outlines = sofel_outline::Outlines::new(font.instance(&location));
        let mut scratch = Scratch::default();
        outlines
            .load_truetype_mono(GlyphId(1), 16, &mut scratch)
            .unwrap();
        assert_eq!(scratch.points()[1], Point { x: expected, y: 17 });
    }
}

#[test]
fn adr0064_i1_conditional_jump_reaches_freetype_hint_coordinates() {
    for (flag, x) in [(0, 77), (1, 53)] {
        let scratch =
            hinted_square(&[0x01, 0xb1, 1, 53, 0xb1, 4, flag, 0x78, 0x21, 0xb0, 77, 0x48]);
        assert_eq!(scratch.points()[1], Point { x, y: 1024 });
        assert_eq!(scratch.point_tags()[1], 8);
    }
}

#[test]
fn adr0248_i1_i4_outlines_unprepared_and_foreign_location() {
    use sofel_font::read::Tag;
    use sofel_font::var::{Location, Variation};

    let glyf_bytes = {
        let g1 = simple_glyph(
            &[&[Pt::On(0, 0), Pt::On(100, 0), Pt::On(50, 100)]],
            false,
            &[],
        );
        let g2 = simple_glyph(
            &[&[
                Pt::On(10, 10),
                Pt::On(80, 10),
                Pt::On(80, 90),
                Pt::On(10, 90),
            ]],
            false,
            &[],
        );
        let fvar = Buf::new()
            .u32(0x0001_0000)
            .u16(16)
            .u16(2)
            .u16(1)
            .u16(20)
            .u16(0)
            .u16(8)
            .tag(b"wght")
            .i32(100 << 16)
            .i32(400 << 16)
            .i32(900 << 16)
            .u16(0)
            .u16(256)
            .done();
        let store = item_variation_store(1, &[vec![(0, 0x4000, 0x4000)]], &[vec![0]]);
        let hvar = Buf::new()
            .u32(0x0001_0000)
            .u32(20)
            .u32(0)
            .u32(0)
            .u32(0)
            .bytes(&store)
            .done();
        let gvar = Buf::new()
            .u32(0x0001_0000)
            .u16(1) // 1 axis
            .u16(1) // 1 shared tuple
            .u32(28) // shared tuples offset
            .u16(3) // 3 glyphs
            .u16(0) // short offsets
            .u32(30) // glyph variation data offset
            .u16(0)
            .u16(0)
            .u16(7) // 14 bytes for glyph 1
            .u16(7) // 0 bytes for glyph 2
            .i16(0x4000) // shared tuple 0
            // glyph 1: 1 tuple referencing shared peak 0, all points +10,+20
            .u16(1)
            .u16(6)
            .u16(0)
            .u16(0)
            .u8(2)
            .u8(10)
            .u8(10)
            .u8(10)
            .u8(2)
            .u8(20)
            .u8(20)
            .u8(20)
            .done();
        glyph_font_with(
            &[vec![], g1, g2],
            false,
            false,
            vec![(b"fvar", fvar), (b"HVAR", hvar), (b"gvar", gvar)],
        )
    };

    let cff2_bytes = {
        let fvar = Buf::new()
            .u32(0x0001_0000)
            .u16(16)
            .u16(2)
            .u16(1)
            .u16(20)
            .u16(0)
            .u16(8)
            .tag(b"wght")
            .i32(100 << 16)
            .i32(400 << 16)
            .i32(900 << 16)
            .u16(0)
            .u16(256)
            .done();
        let store = item_variation_store(1, &[vec![(0, 0x4000, 0x4000)]], &[vec![0]]);
        let cff2_table = cff2(&Cff2Spec {
            charstrings: vec![Vec::new(), vec![100, 100, 139, 10, 10, 15, 16, 14]],
            fds: vec![(Vec::new(), Vec::new())],
            vstore: Some(store),
            ..Cff2Spec::default()
        });
        otto_font(1, vec![(b"CFF2", cff2_table), (b"fvar", fvar)])
    };

    let glyf_font = Font::new(&glyf_bytes, 0).unwrap();
    let mut prepared_loc = Location::new(
        &glyf_font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    let unprepared_loc = prepared_loc.clone();
    prepared_loc.prepare(&glyf_font);

    let glyf_outlines_raw = sofel_outline::Outlines::new(glyf_font.instance(&unprepared_loc));
    let glyf_outlines_prep = sofel_outline::Outlines::new(glyf_font.instance(&prepared_loc));
    let glyf_outlines_with =
        sofel_outline::Outlines::new(glyf_font.default_instance()).with_location(&unprepared_loc);

    for gid in [GlyphId(1), GlyphId(2), GlyphId(1)] {
        let mut s_raw = Scratch::default();
        let mut s_prep = Scratch::default();
        let mut s_with = Scratch::default();
        assert_eq!(
            glyf_outlines_raw.load(gid, Scale::Unscaled, &mut s_raw),
            glyf_outlines_prep.load(gid, Scale::Unscaled, &mut s_prep)
        );
        assert_eq!(s_raw.points(), s_prep.points());
        assert_eq!(
            glyf_outlines_with.load(gid, Scale::Unscaled, &mut s_with),
            glyf_outlines_prep.load(gid, Scale::Unscaled, &mut s_prep)
        );
        assert_eq!(s_with.points(), s_prep.points());
        assert_eq!(
            glyf_outlines_raw.ft_glyph_metrics(gid, &mut s_raw),
            glyf_outlines_prep.ft_glyph_metrics(gid, &mut s_prep)
        );
        assert_eq!(
            glyf_outlines_raw.glyph_extents(gid),
            glyf_outlines_prep.glyph_extents(gid)
        );
        let mut s_direct = Scratch::default();
        assert_eq!(
            sofel_outline::load(
                glyf_font.instance(&unprepared_loc),
                gid,
                Scale::Unscaled,
                &mut s_direct
            ),
            glyf_outlines_prep.load(gid, Scale::Unscaled, &mut s_prep)
        );
        assert_eq!(s_direct.points(), s_prep.points());
        let mut cmds_direct = Vec::new();
        let mut cmds_prep = Vec::new();
        let mut pen_direct = sofel_geom::FnPen(|c| cmds_direct.push(c));
        let mut pen_prep = sofel_geom::FnPen(|c| cmds_prep.push(c));
        assert_eq!(
            sofel_outline::draw(
                glyf_font.instance(&unprepared_loc),
                gid,
                Scale::Unscaled,
                &mut s_direct,
                &mut pen_direct,
            ),
            glyf_outlines_prep.draw(gid, Scale::Unscaled, &mut s_prep, &mut pen_prep)
        );
        assert_eq!(cmds_direct, cmds_prep);
    }

    // Clone after lazy preparation must preserve equivalence and independence.
    let cloned = glyf_outlines_raw.clone();
    let mut s_clone = Scratch::default();
    let mut s_prep = Scratch::default();
    assert_eq!(
        cloned.load(GlyphId(1), Scale::Unscaled, &mut s_clone),
        glyf_outlines_prep.load(GlyphId(1), Scale::Unscaled, &mut s_prep)
    );
    assert_eq!(s_clone.points(), s_prep.points());

    // Foreign location passed into Outlines must match equivalent normalized location on target font.
    let other_font = Font::new(&cff2_bytes, 0).unwrap();
    let foreign_loc = Location::new(
        &other_font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    let foreign_outlines = sofel_outline::Outlines::new(glyf_font.instance(&foreign_loc));
    let mut target_norm =
        Location::from_normalized_2_14(&glyf_font, foreign_loc.coords_normalized());
    target_norm.prepare(&glyf_font);
    let target_outlines = sofel_outline::Outlines::new(glyf_font.instance(&target_norm));
    let mut s_foreign = Scratch::default();
    let mut s_target = Scratch::default();
    assert_eq!(
        foreign_outlines.load(GlyphId(1), Scale::Unscaled, &mut s_foreign),
        target_outlines.load(GlyphId(1), Scale::Unscaled, &mut s_target)
    );
    assert_eq!(s_foreign.points(), s_target.points());
    assert_eq!(
        foreign_outlines.glyph_extents(GlyphId(1)),
        target_outlines.glyph_extents(GlyphId(1))
    );

    // CFF2: unprepared vs prepared must match on repeated loads and glyph_extents.
    let mut cff2_prep_loc = Location::new(
        &other_font,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    let cff2_raw_loc = cff2_prep_loc.clone();
    cff2_prep_loc.prepare(&other_font);
    let cff2_raw = sofel_outline::Outlines::new(other_font.instance(&cff2_raw_loc));
    let cff2_prep = sofel_outline::Outlines::new(other_font.instance(&cff2_prep_loc));
    let mut c_raw = Scratch::default();
    let mut c_prep = Scratch::default();
    assert_eq!(
        cff2_raw.load(GlyphId(1), Scale::Unscaled, &mut c_raw),
        cff2_prep.load(GlyphId(1), Scale::Unscaled, &mut c_prep)
    );
    assert_eq!(c_raw.points(), c_prep.points());
    assert_eq!(
        cff2_raw.glyph_extents(GlyphId(1)),
        cff2_prep.glyph_extents(GlyphId(1))
    );
}

#[test]
fn adr0254_i3_one_pass_streaming_draw_matches_load_decompose() {
    let assert_draw_matches_load = |bytes: &[u8], loc_wght: Option<f32>, scale: Scale| {
        let font = Font::new(bytes, 0).unwrap();
        let mut loc = match loc_wght {
            Some(w) => sofel_font::var::Location::new(
                &font,
                None,
                &[sofel_font::var::Variation {
                    tag: sofel_font::read::Tag::new(b"wght"),
                    value: w,
                }],
            ),
            None => sofel_font::var::Location::default_ref().clone(),
        };
        if loc_wght.is_some() {
            loc.prepare(&font);
        }
        let inst = if loc_wght.is_some() {
            font.instance(&loc)
        } else {
            font.default_instance()
        };
        let outlines = sofel_outline::Outlines::new(inst);
        let mut s_draw = Scratch::default();
        let mut s_load = Scratch::default();
        for g in 0..font.num_glyphs() {
            let gid = GlyphId(g);
            let mut cmd_draw = Vec::new();
            let mut cmd_load = Vec::new();
            let res_draw = outlines.draw(gid, scale, &mut s_draw, &mut FnPen(|c| cmd_draw.push(c)));
            let res_load = outlines.load(gid, scale, &mut s_load).and_then(|info| {
                s_load.decompose(Point::default(), 1, &mut FnPen(|c| cmd_load.push(c)))?;
                Ok(info)
            });
            assert_eq!(res_draw, res_load, "glyph {g}");
            assert_eq!(cmd_draw, cmd_load, "commands glyph {g}");
        }
    };

    // Static glyf: empty, 1-point contour, off-curve only contour, multi-contour, composite, overlap.
    let glyf_bytes = glyph_font(
        &[
            Vec::new(),
            simple_glyph(&[&[Pt::On(50, 50)]], false, &[]),
            simple_glyph(
                &[&[Pt::Off(0, 0), Pt::Off(100, 100), Pt::Off(200, 0)]],
                true,
                &[],
            ),
            simple_glyph(
                &[
                    &[Pt::On(0, 0), Pt::On(100, 0), Pt::On(100, 100)],
                    &[Pt::Off(200, 200), Pt::On(300, 200), Pt::Off(250, 300)],
                ],
                false,
                &[],
            ),
            composite_glyph(
                &[comp(1, Args::Xy(10, 20)), comp(2, Args::Xy(30, 40))],
                [0, 0, 300, 300],
                false,
            ),
        ],
        false,
        false,
    );
    assert_draw_matches_load(&glyf_bytes, None, Scale::Unscaled);
    assert_draw_matches_load(
        &glyf_bytes,
        None,
        Scale::pixels(&Font::new(&glyf_bytes, 0).unwrap(), 48, 48),
    );

    // Variable glyf.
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
    let gvar = Buf::new()
        .u32(0x0001_0000)
        .u16(1)
        .u16(0)
        .u32(20)
        .u16(2)
        .u16(0)
        .u32(26)
        .u16(0)
        .u16(0)
        .u16(12)
        // Glyph 1: 1 tuple, embedded peak 1.0, all points (4 outline + 4 phantom = 8 points)
        .u16(1)
        .u16(10)
        .u16(14)
        .u16(0x8000)
        .i16(0x4000)
        .bytes(&[0, 7, 20, 20, 20, 20, 0, 0, 0, 0, 0, 0x87])
        .done();
    let var_glyf = glyph_font_with(
        &[
            Vec::new(),
            simple_glyph(
                &[&[
                    Pt::On(0, 0),
                    Pt::On(100, 0),
                    Pt::On(100, 100),
                    Pt::On(0, 100),
                ]],
                false,
                &[],
            ),
        ],
        false,
        false,
        vec![(b"fvar", fvar), (b"gvar", gvar)],
    );
    assert_draw_matches_load(&var_glyf, Some(650.0), Scale::Unscaled);
    assert_draw_matches_load(
        &var_glyf,
        Some(650.0),
        Scale::pixels(&Font::new(&var_glyf, 0).unwrap(), 48, 48),
    );

    // Static CFF: 1-point degenerate contour, closed line, closed cubic, multi-contour.
    use Cs::{I, Op};
    let cff_spec = Cff1Spec::new(vec![
        charstring(&[Op(14)]),
        // 1-point degenerate + valid contour
        charstring(&[
            I(10),
            I(10),
            Op(21),
            I(0),
            Op(6), // move(10,10), line(10,10) -> dropped
            I(50),
            I(50),
            Op(21),
            I(100),
            Op(6),
            I(100),
            Op(7),
            I(-100),
            Op(6),
            Op(14),
        ]),
        // closed cubic back to start
        charstring(&[
            I(0),
            I(0),
            Op(21),
            I(30),
            I(50),
            I(70),
            I(50),
            I(0),
            I(-100),
            Op(8),
            Op(14),
        ]),
    ]);
    let cff_bytes = otto_font(3, vec![(b"CFF ", cff1(&cff_spec))]);
    assert_draw_matches_load(&cff_bytes, None, Scale::Unscaled);
    assert_draw_matches_load(
        &cff_bytes,
        None,
        Scale::pixels(&Font::new(&cff_bytes, 0).unwrap(), 48, 48),
    );
}

#[test]
fn adr0405_i1_batched_glyf_and_gvar_match_reference() {
    // Empty, 1-point, 4-multiple +/- 1 (3, 4, 5, 7, 8, 9), and off-curve-only contours.
    let mut glyphs: Vec<Vec<u8>> = vec![Vec::new()];
    glyphs.push(simple_glyph(&[&[Pt::On(12, -34)]], false, &[]));
    for count in [3usize, 4, 5, 7, 8, 9] {
        let pts: Vec<Pt> = (0..count)
            .map(|i| {
                let n = i16::try_from(i).unwrap();
                let x = n * 41 - 60;
                let y = n * 29 - 20;
                if i % 2 == 0 {
                    Pt::On(x, y)
                } else {
                    Pt::Off(x, y)
                }
            })
            .collect();
        glyphs.push(simple_glyph(&[&pts], count % 2 == 1, &[]));
    }
    glyphs.push(simple_glyph(
        &[&[
            Pt::Off(0, 0),
            Pt::Off(100, 0),
            Pt::Off(100, 100),
            Pt::Off(0, 100),
        ]],
        false,
        &[],
    ));
    let bytes = glyph_font(&glyphs, false, false);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = sofel_outline::Outlines::new(font.default_instance());
    let mut s_draw = Scratch::default();
    let mut s_load = Scratch::default();
    for scale in [Scale::Unscaled, Scale::pixels(&font, 48, 48)] {
        for g in 0..font.num_glyphs() {
            let gid = GlyphId(g);
            let mut cmd_draw = Vec::new();
            let mut cmd_load = Vec::new();
            let info_draw = outlines
                .draw(gid, scale, &mut s_draw, &mut FnPen(|c| cmd_draw.push(c)))
                .unwrap();
            let info_load = outlines.load(gid, scale, &mut s_load).unwrap();
            s_load
                .decompose(Point::default(), 1, &mut FnPen(|c| cmd_load.push(c)))
                .unwrap();
            assert_eq!(info_draw, info_load, "glyph {g}");
            assert_eq!(cmd_draw, cmd_load, "commands glyph {g}");
        }
    }

    // Broken simple glyphs: flag repeat overflow and truncated coordinates fail with InvalidOutline.
    let mut bad_repeat = simple_glyph(
        &[&[Pt::On(0, 0), Pt::On(10, 0), Pt::On(10, 10), Pt::On(0, 10)]],
        false,
        &[],
    );
    let flags_at = 10 + 2 + 2;
    bad_repeat[flags_at] |= 0x08;
    bad_repeat.insert(flags_at + 1, 100);
    let bad_repeat_font = glyph_font(&[Vec::new(), bad_repeat], true, false);
    let f_rep = Font::new(&bad_repeat_font, 0).unwrap();
    let o_rep = sofel_outline::Outlines::new(f_rep.default_instance());
    assert_eq!(
        o_rep.draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut Scratch::default(),
            &mut FnPen(|_| {})
        ),
        Err(OutlineError::InvalidOutline)
    );
    assert_eq!(
        o_rep.load(GlyphId(1), Scale::Unscaled, &mut Scratch::default()),
        Err(OutlineError::InvalidOutline)
    );

    let full = simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::On(300, 0),
            Pt::On(300, 300),
            Pt::On(0, 300),
        ]],
        false,
        &[],
    );
    let trunc_font = glyph_font(&[Vec::new(), full[..full.len() - 1].to_vec()], true, false);
    let f_tr = Font::new(&trunc_font, 0).unwrap();
    let o_tr = sofel_outline::Outlines::new(f_tr.default_instance());
    assert_eq!(
        o_tr.draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut Scratch::default(),
            &mut FnPen(|_| {})
        ),
        Err(OutlineError::InvalidOutline)
    );
    assert_eq!(
        o_tr.load(GlyphId(1), Scale::Unscaled, &mut Scratch::default()),
        Err(OutlineError::InvalidOutline)
    );
}

fn build_var_glyf_test_font(with_hvar_vvar: bool, with_glyf_loca: bool) -> Vec<u8> {
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let g1 = simple_glyph(
        &[&[
            Pt::On(50, 0),
            Pt::On(50, 700),
            Pt::On(450, 700),
            Pt::On(450, 0),
        ]],
        false,
        &[],
    );
    let g2 = composite_glyph(
        &[Comp {
            glyph: 1,
            args: Args::Xy(20, 10),
            xf: Xf::None,
            flags: USE_MY_METRICS,
        }],
        [0, 0, 500, 700],
        false,
    );
    // gvar for 4 glyphs (0 empty, 1 simple, 2 composite, 3 empty).
    let mut gv = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 30, 0, 4, 0, 0, // shared tuples at 30, 4 glyphs, short offsets
        0, 0, 0, 32, // data at 32
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // 5 offsets
        0x40, 0x00, // shared tuple 0
    ];
    let g1_start = gv.len();
    gv.extend_from_slice(&[
        0, 1, 0, 8, // 1 tuple, data at 8
        0, 13, 0x20, 0, // size 13, private points, shared peak 0
        3, 2, 0, 2, 2, // 3 points: 0, 2, 4
        2, 10, 40, 20, // x deltas
        2, 0, 30, 0, // y deltas
        0, // pad to even
    ]);
    let g2_start = gv.len();
    gv.extend_from_slice(&[
        0, 1, 0, 8, // 1 tuple, data at 8
        0, 12, 0, 0, // size 12, shared peak 0, all points (1 comp + 4 phantoms = 5)
        4, 15, 25, 0, 0, 0, // x deltas (6 bytes)
        4, 5, 0, 0, 0, 0, // y deltas (6 bytes)
    ]);
    let end = gv.len();
    gv[22..24].copy_from_slice(
        &u16::try_from((g1_start - g1_start) / 2)
            .unwrap()
            .to_be_bytes(),
    );
    gv[24..26].copy_from_slice(
        &u16::try_from((g2_start - g1_start) / 2)
            .unwrap()
            .to_be_bytes(),
    );
    gv[26..28].copy_from_slice(&u16::try_from((end - g1_start) / 2).unwrap().to_be_bytes());
    gv[28..30].copy_from_slice(&u16::try_from((end - g1_start) / 2).unwrap().to_be_bytes());

    let mut extra = vec![(b"fvar", fvar), (b"gvar", gv)];
    if with_hvar_vvar {
        let store = item_variation_store(1, &[vec![(0, 0x4000, 0x4000)]], &[vec![50]]);
        let hvar = Buf::new()
            .u32(0x0001_0000)
            .u32(20)
            .u32(0)
            .u32(0)
            .u32(0)
            .bytes(&store)
            .done();
        let vvar = hvar.clone();
        extra.push((b"HVAR", hvar));
        extra.push((b"VVAR", vvar));
    }
    if with_glyf_loca {
        glyph_font_with(&[vec![], g1, g2, vec![]], false, false, extra)
    } else {
        let mut tables = sample_tables();
        tables.extend(extra);
        tables.sort_by_key(|(t, _)| **t);
        sfnt(&tables)
    }
}

#[test]
fn adr0433_i1_load_base_reuses_tables_and_matches_hvar_vvar() {
    for with_hvar_vvar in [false, true] {
        let bytes = build_var_glyf_test_font(with_hvar_vvar, true);
        let font = Font::new(&bytes, 0).unwrap();
        let loc = sofel_font::var::Location::from_normalized_16_16(
            &font,
            &[sofel_font::read::Fixed(0x8000)],
        );
        let outlines = sofel_outline::Outlines::new(font.instance(&loc));
        for scale in [Scale::Unscaled, Scale::pixels(&font, 24, 24)] {
            for gid in 0..4 {
                let g = GlyphId(gid);
                let mut s_outlines = Scratch::default();
                let mut s_single = Scratch::default();
                let info_outlines = outlines.load(g, scale, &mut s_outlines).unwrap();
                let info_single =
                    sofel_outline::load(font.instance(&loc), g, scale, &mut s_single).unwrap();
                assert_eq!(info_outlines, info_single);
                assert_eq!(s_outlines.points(), s_single.points());
                assert_eq!(s_outlines.point_tags(), s_single.point_tags());
                assert_eq!(s_outlines.contour_ends(), s_single.contour_ends());

                let mut cmd_load = Vec::new();
                s_outlines
                    .decompose(Point::default(), 1, &mut FnPen(|c| cmd_load.push(c)))
                    .unwrap();
                let mut cmd_draw = Vec::new();
                let info_draw = outlines
                    .draw(
                        g,
                        scale,
                        &mut Scratch::default(),
                        &mut FnPen(|c| cmd_draw.push(c)),
                    )
                    .unwrap();
                assert_eq!(info_outlines, info_draw);
                assert_eq!(cmd_load, cmd_draw);
            }
        }
    }

    let missing_glyf = build_var_glyf_test_font(false, false);
    let font = Font::new(&missing_glyf, 0).unwrap();
    let outlines = sofel_outline::Outlines::new(font.default_instance());
    assert_eq!(
        outlines.load(GlyphId(0), Scale::Unscaled, &mut Scratch::default()),
        Err(OutlineError::NoGlyphData)
    );
}

#[test]
fn adr0433_i3_non_native_vary_phantoms_matches_draw_and_native_hinting() {
    for with_hvar_vvar in [false, true] {
        let bytes = build_var_glyf_test_font(with_hvar_vvar, true);
        let font = Font::new(&bytes, 0).unwrap();
        let loc = sofel_font::var::Location::from_normalized_16_16(
            &font,
            &[sofel_font::read::Fixed(0x8000)],
        );
        let outlines = sofel_outline::Outlines::new(font.instance(&loc));
        let scale = Scale::pixels(&font, 48, 48);
        for gid in [1, 2, 3] {
            let g = GlyphId(gid);
            let mut s_draw = Scratch::default();
            let mut cmd_draw = Vec::new();
            let info_draw = outlines
                .draw(g, scale, &mut s_draw, &mut FnPen(|c| cmd_draw.push(c)))
                .unwrap();
            let mut s_load = Scratch::default();
            let info_load = outlines.load(g, scale, &mut s_load).unwrap();
            let mut cmd_load = Vec::new();
            s_load
                .decompose(Point::default(), 1, &mut FnPen(|c| cmd_load.push(c)))
                .unwrap();
            assert_eq!(info_draw, info_load);
            assert_eq!(cmd_draw, cmd_load);
        }

        // Native hinting (`native_metrics == true`) still computes all 4 phantoms & advance.
        let mut s_native = Scratch::default();
        let (info_native, advance) = outlines
            .load_truetype_v40(
                GlyphId(1),
                24,
                sofel_outline::HintTarget::Normal,
                &mut s_native,
            )
            .unwrap();
        assert!(!s_native.points().is_empty());
        assert!(advance > 0);
        assert!(info_native.cbox.x_max > info_native.cbox.x_min);
    }
}

#[test]
fn adr0446_i3_composite_metrics_and_decompose_quads_parity() {
    // Verify composite glyphs with mixed USE_MY_METRICS=0 and USE_MY_METRICS=1 components,
    // 1-point off-curve contours, and Scratch::decompose parity with draw.
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let head = Buf::new()
        .u32(0x0001_0000)
        .u32(0x0001_0000)
        .u32(0)
        .u32(0x5F0F_3CF5)
        .u16(0)
        .u16(1000)
        .i64(0)
        .i64(0)
        .i16(0)
        .i16(0)
        .i16(300)
        .i16(300)
        .u16(0)
        .u16(8)
        .i16(2)
        .i16(1)
        .i16(0)
        .done();
    let maxp = Buf::new()
        .u32(0x0001_0000)
        .u16(4)
        .u16(8)
        .u16(2)
        .u16(8)
        .u16(2)
        .u16(2)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(2)
        .u16(0)
        .done();
    let hhea = Buf::new()
        .u32(0x0001_0000)
        .i16(800)
        .i16(-200)
        .i16(0)
        .u16(1000)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(1)
        .i16(0)
        .i16(0)
        .i64(0)
        .i16(0)
        .u16(4)
        .done();
    let mut hmtx = Buf::new();
    for lsb in [0i16, 15, 25, 35] {
        hmtx = hmtx.u16(600).i16(lsb);
    }
    let hmtx = hmtx.done();
    // g1: simple glyph with contour 0 (3 points: off, on, off) + contour 1 (1 off-curve point)
    let g1 = vec![
        0, 2, 0, 15, 0, 0, 0, 120, 0, 120, // header (xMin=15 == lsb=15)
        0, 2, 0, 3, // endPts = [2, 3]
        0, 0, // instrLen = 0
        0x00, 0x01, 0x00, 0x00, // flags: off, on, off, off (all i16)
        0, 15, 0, 105, 0, 0, 0xff, 0xb0, // dx: 15, +105 (120), 0 (120), -80 (40)
        0, 0, 0, 0, 0, 120, 0xff, 0xc4, // dy: 0, 0, +120, -60 (60)
    ];
    // g2: composite without USE_MY_METRICS (g1 at +10, +20)
    let g2 = vec![
        0xff, 0xff, 0, 0, 0, 0, 0, 150, 0, 150, // header (xMin=0 != lsb=25)
        0x00, 0x02, // ARGS_ARE_XY_VALUES
        0, 1, // glyph 1
        10, 20,
    ];
    // g3: composite with two components: first without USE_MY_METRICS, second with USE_MY_METRICS
    let g3 = vec![
        0xff, 0xff, 0, 0, 0, 0, 0, 200, 0, 200, // header
        0x00, 0x22, // MORE_COMPONENTS | ARGS_ARE_XY_VALUES
        0, 1, // glyph 1
        0, 0, // dx=0, dy=0
        0x02, 0x02, // ARGS_ARE_XY_VALUES | USE_MY_METRICS
        0, 1, // glyph 1
        40, 50, // dx=40, dy=50
    ];
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in [&[][..], &g1[..], &g2[..], &g3[..]] {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
    let gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, // v1.0, 1 axis, 1 shared tuple
        0, 0, 0, 30, 0, 4, 0, 0, // shared at 30, 4 glyphs, short offsets
        0, 0, 0, 32, // data at 32
        0, 0, 0, 0, 0, 13, 0, 13, 0, 13, // glyph 1 only (26 bytes)
        0x40, 0x00, // shared 0 = +1.0
        // g1: 1 tuple (shared 0, All points: 4 + 4 phantoms = 8)
        0, 1, 0, 8, 0, 18, 0, 0, // hdr
        7, 8, 8, 8, 8, 8, 8, 8, 8, // dx = +8
        7, 4, 4, 4, 4, 4, 4, 4, 4, // dy = +4
    ];
    let mut tables = vec![
        (b"fvar", fvar),
        (b"glyf", glyf),
        (b"gvar", gvar),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let font = Font::new(&bytes, 0).unwrap();
    let loc =
        sofel_font::var::Location::from_normalized_16_16(&font, &[sofel_font::read::Fixed(0x8000)]);
    let outlines = sofel_outline::Outlines::new(font.instance(&loc));
    for scale in [Scale::Unscaled, Scale::pixels(&font, 48, 48)] {
        for gid in [1u32, 2, 3] {
            let mut s_draw = Scratch::default();
            let mut cmd_draw = Vec::new();
            let info_draw = outlines
                .draw(
                    GlyphId(gid),
                    scale,
                    &mut s_draw,
                    &mut FnPen(|c| cmd_draw.push(c)),
                )
                .unwrap();
            let mut s_load = Scratch::default();
            let info_load = outlines.load(GlyphId(gid), scale, &mut s_load).unwrap();
            let mut cmd_load = Vec::new();
            s_load
                .decompose(Point::default(), 1, &mut FnPen(|c| cmd_load.push(c)))
                .unwrap();
            assert_eq!(info_draw, info_load, "gid={gid} {scale:?}");
            assert_eq!(cmd_draw, cmd_load, "gid={gid} {scale:?}");
            // Non-zero offset uses general decompose_contour path.
            let mut cmd_off = Vec::new();
            s_load
                .decompose(Point { x: 5, y: -3 }, 1, &mut FnPen(|c| cmd_off.push(c)))
                .unwrap();
            assert_ne!(cmd_off, cmd_load);
        }
    }

    // Also test TAG_CUBIC and invalid tag value 2 (single cubic point) via wide GLYF.
    let wide_head = Buf::new()
        .u32(0x0001_0000)
        .u32(0x0001_0000)
        .u32(0)
        .u32(0x5F0F_3CF5)
        .u16(0)
        .u16(1000)
        .i64(0)
        .i64(0)
        .i16(0)
        .i16(0)
        .i16(300)
        .i16(300)
        .u16(0)
        .u16(8)
        .i16(2)
        .i16(1)
        .i16(0)
        .done();
    let wide_maxp = Buf::new()
        .u32(0x0001_0000)
        .u16(3)
        .u16(8)
        .u16(1)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .done();
    let wide_hhea = Buf::new()
        .u32(0x0001_0000)
        .i16(800)
        .i16(-200)
        .i16(0)
        .u16(1000)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(1)
        .i16(0)
        .i16(0)
        .i64(0)
        .i16(0)
        .u16(3)
        .done();
    let wide_hmtx = Buf::new()
        .u16(600)
        .i16(0)
        .u16(600)
        .i16(0)
        .u16(600)
        .i16(0)
        .done();
    // g1: valid 4-point cubic contour (ON, CUBIC, CUBIC, ON)
    let cg1 = vec![
        0, 1, 0, 0, 0, 0, 0, 100, 0, 100, // header
        0, 3, // endPts
        0, 0, // instrLen
        0x01, 0x80, 0x80, 0x01, // flags
        0, 0, 0, 30, 0, 40, 0, 30, // dx
        0, 0, 0, 80, 0, 0, 0xff, 0xb0, // dy
    ];
    // g2: invalid single CUBIC point (tag == 2)
    let cg2 = vec![
        0, 1, 0, 0, 0, 0, 0, 10, 0, 10, // header
        0, 0, // endPts
        0, 0,    // instrLen
        0x80, // CUBIC alone -> tag 2
        0, 10, 0, 10,
    ];
    let mut wide_glyf = Vec::new();
    let mut wide_loca = Vec::new();
    for g in [&[][..], &cg1[..], &cg2[..]] {
        wide_loca.extend_from_slice(&u32::try_from(wide_glyf.len()).unwrap().to_be_bytes());
        wide_glyf.extend_from_slice(g);
    }
    wide_loca.extend_from_slice(&u32::try_from(wide_glyf.len()).unwrap().to_be_bytes());
    let mut wide_tables = vec![
        (b"GLYF", wide_glyf),
        (b"LOCA", wide_loca),
        (b"head", wide_head),
        (b"hhea", wide_hhea),
        (b"hmtx", wide_hmtx),
        (b"maxp", wide_maxp),
    ];
    wide_tables.sort_by_key(|(t, _)| **t);
    let wide_bytes = sfnt(&wide_tables);
    let wide_font = Font::new(&wide_bytes, 0).unwrap();
    let wide_outlines = sofel_outline::Outlines::new(wide_font.default_instance());
    let mut s_cubic = Scratch::default();
    wide_outlines
        .load(GlyphId(1), Scale::Unscaled, &mut s_cubic)
        .unwrap();
    let mut cmd_cubic_load = Vec::new();
    s_cubic
        .decompose(Point::default(), 1, &mut FnPen(|c| cmd_cubic_load.push(c)))
        .unwrap();
    let mut cmd_cubic_draw = Vec::new();
    wide_outlines
        .draw(
            GlyphId(1),
            Scale::Unscaled,
            &mut Scratch::default(),
            &mut FnPen(|c| cmd_cubic_draw.push(c)),
        )
        .unwrap();
    assert_eq!(cmd_cubic_load, cmd_cubic_draw);
    assert!(
        cmd_cubic_load
            .iter()
            .any(|c| matches!(c, Command::CubicTo(..)))
    );

    let mut s_bad = Scratch::default();
    wide_outlines
        .load(GlyphId(2), Scale::Unscaled, &mut s_bad)
        .unwrap();
    assert_eq!(
        s_bad.decompose(Point::default(), 1, &mut FnPen(|_| {})),
        Err(OutlineError::InvalidOutline)
    );
}

#[test]
fn adr0448_i4_vary_points_zero_and_nonzero_pp1_parity() {
    let fvar = Buf::new()
        .u32(0x0001_0000)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(20)
        .u16(0)
        .u16(8)
        .tag(b"wght")
        .i32(100 << 16)
        .i32(400 << 16)
        .i32(900 << 16)
        .u16(0)
        .u16(256)
        .done();
    let head = Buf::new()
        .u32(0x0001_0000)
        .u32(0x0001_0000)
        .u32(0)
        .u32(0x5F0F_3CF5)
        .u16(0)
        .u16(1000)
        .i64(0)
        .i64(0)
        .i16(0)
        .i16(0)
        .i16(500)
        .i16(500)
        .u16(0)
        .u16(8)
        .i16(2)
        .i16(1)
        .i16(0)
        .done();
    let maxp = Buf::new()
        .u32(0x0001_0000)
        .u16(4)
        .u16(16)
        .u16(2)
        .u16(16)
        .u16(2)
        .u16(1)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .done();
    let hhea = Buf::new()
        .u32(0x0001_0000)
        .i16(800)
        .i16(-200)
        .i16(0)
        .u16(600)
        .i16(0)
        .i16(0)
        .i16(0)
        .i16(1)
        .i16(0)
        .i16(0)
        .i64(0)
        .i16(0)
        .u16(4)
        .done();
    // g1: xMin=30, lsb=30 (pp1_x = 0 initially, varied by gvar phantom0 -> non-zero pp1_x)
    // g2: xMin=30, lsb=30 (pp1_x = 0, gvar phantom0 = 0 -> pp1_x == 0!)
    // g3: composite of g1 (no USE_MY_METRICS, offset 0,0) + g2 (USE_MY_METRICS, offset 20,10)
    let hmtx = Buf::new()
        .u16(500)
        .i16(0)
        .u16(600)
        .i16(30)
        .u16(600)
        .i16(30)
        .u16(600)
        .i16(30)
        .done();
    let make_rect = |x_min: i16| {
        vec![
            0,
            1,
            (x_min >> 8) as u8,
            x_min as u8,
            0,
            0,
            0,
            130,
            0,
            100,
            0,
            3,
            0,
            0,
            0x01 | 0x02 | 0x10 | 0x20,
            0x01 | 0x02 | 0x10 | 0x20,
            0x01 | 0x04 | 0x10 | 0x20,
            0x01 | 0x02 | 0x20,
            x_min as u8,
            100,
            100,
            100,
        ]
    };
    let g1 = make_rect(30);
    let g2 = make_rect(30);
    let g3 = Buf::new()
        .i16(-1)
        .i16(30)
        .i16(0)
        .i16(200)
        .i16(200)
        // c0: offset (0, 0)
        .u16(0x0002 | 0x0020)
        .u16(1)
        .u8(0)
        .u8(0)
        // c1: USE_MY_METRICS, offset (20, 10)
        .u16(0x0200 | 0x0002)
        .u16(2)
        .u8(20)
        .u8(10)
        .done();
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in [&[][..], &g1[..], &g2[..], &g3[..]] {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());

    let mut gvar = vec![
        0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 30, 0, 4, 0, 0, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0x40, 0x00,
    ];
    let data_base = gvar.len();
    let mut add_glyph = |idx: usize, chunk: &[u8]| {
        let off = (gvar.len() - data_base) / 2;
        gvar[20 + idx * 2..22 + idx * 2]
            .copy_from_slice(&u16::try_from(off).unwrap().to_be_bytes());
        gvar.extend_from_slice(chunk);
        if (gvar.len() - data_base) % 2 != 0 {
            gvar.push(0);
        }
        let end = (gvar.len() - data_base) / 2;
        gvar[20 + (idx + 1) * 2..22 + (idx + 1) * 2]
            .copy_from_slice(&u16::try_from(end).unwrap().to_be_bytes());
    };
    // g1: 4 outline + 4 phantom; phantom0 dx=+12 -> pp1_x != 0!
    add_glyph(
        1,
        &[
            0, 1, 0, 8, 0, 18, 0, 0, 7, 10, 10, 10, 10, 12, 0, 0, 0, 7, 4, 4, 4, 4, 0, 0, 0, 0,
        ],
    );
    // g2: 4 outline + 4 phantom; phantom0 dx=0 -> pp1_x == 0!
    add_glyph(
        2,
        &[
            0, 1, 0, 8, 0, 18, 0, 0, 7, 20, 20, 20, 20, 0, 0, 0, 0, 7, 8, 8, 8, 8, 0, 0, 0, 0,
        ],
    );
    // g3: 2 components + 4 phantoms; all zero deltas
    add_glyph(3, &[0, 1, 0, 8, 0, 2, 0, 0, 0x85, 0x85]);

    let mut tables = vec![
        (b"fvar", fvar),
        (b"glyf", glyf),
        (b"gvar", gvar),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    tables.sort_by_key(|(t, _)| **t);
    let font_bytes = sfnt(&tables);
    let font = Font::new(&font_bytes, 0).unwrap();
    let mut loc = sofel_font::var::Location::from_normalized_2_14(&font, &[0x2000]);
    loc.prepare(&font);
    let outlines = sofel_outline::Outlines::new(font.instance(&loc));

    for scale in [Scale::Unscaled, Scale::pixels(&font, 48, 48)] {
        for gid in [1u32, 2, 3] {
            let mut s_load = Scratch::default();
            let info_load = outlines.load(GlyphId(gid), scale, &mut s_load).unwrap();
            let mut cmd_load = Vec::new();
            s_load
                .decompose(Point::default(), 1, &mut FnPen(|c| cmd_load.push(c)))
                .unwrap();

            let mut cmd_draw = Vec::new();
            let mut s_draw = Scratch::default();
            let info_draw = outlines
                .draw(
                    GlyphId(gid),
                    scale,
                    &mut s_draw,
                    &mut FnPen(|c| cmd_draw.push(c)),
                )
                .unwrap();
            assert_eq!(info_load, info_draw, "gid={gid} scale={scale:?}");
            assert_eq!(cmd_load, cmd_draw, "gid={gid} scale={scale:?}");
        }
    }
    // Check unscaled coordinates directly for gid=1 (pp1_x = 6, outline shifted -6) and gid=2 (pp1_x = 0).
    let mut s = Scratch::default();
    outlines.load(GlyphId(1), Scale::Unscaled, &mut s).unwrap();
    assert_eq!(s.points()[0], p(29, 2)); // 30 + 5 - 6 = 29, 0 + 2 = 2
    outlines.load(GlyphId(2), Scale::Unscaled, &mut s).unwrap();
    assert_eq!(s.points()[0], p(40, 4)); // 30 + 10 = 40, 0 + 4 = 4
}

#[test]
fn adr0450_i1_i2_composite_child_cache_parity_and_invalidation() {
    use sofel_font::read::Tag;
    use sofel_font::var::{Location, Variation};
    use sofel_outline::Outlines;
    use std::path::PathBuf;

    let make_rect = |pts: usize, overlap: bool| {
        let mut pts_vec = Vec::with_capacity(pts);
        for i in 0..pts {
            pts_vec.push(Pt::On((i * 10) as i16, ((i % 2) * 100) as i16));
        }
        let mut g = simple_glyph(&[&pts_vec], false, &[]);
        if overlap {
            // first flag byte is after header (10) + 1 contour end (2) + instrLen (2) = 14
            g[14] |= sofel_font::read::glyf::OVERLAP_SIMPLE;
        }
        g
    };
    let composite = |c0: u16, use_metrics_0: bool, c1: u16, use_metrics_1: bool| {
        let f0 = 0x0002 | 0x0020 | if use_metrics_0 { 0x0200 } else { 0 };
        let f1 = 0x0002 | if use_metrics_1 { 0x0200 } else { 0 };
        Buf::new()
            .i16(-1)
            .i16(0)
            .i16(0)
            .i16(500)
            .i16(500)
            .u16(f0)
            .u16(c0)
            .u8(5)
            .u8(7)
            .u16(f1)
            .u16(c1)
            .u8(20)
            .u8(10)
            .done()
    };

    // Build synthetic font with >16,384 child points across distinct children to test ring wrap & 2-way eviction.
    // GIDs 30, 263, 640 all map to bucket 277 under `(g * 0x9E37_79B1 >> 23) & 0x1ff`.
    let mut glyphs = vec![Vec::new()];
    // 1..=35: 500-point simple glyphs (35 * 500 = 17,500 > 16,384 ring cap), glyph 2 has OVERLAP_SIMPLE.
    for i in 1..=35 {
        glyphs.push(make_rect(500, i == 2));
    }
    glyphs.resize(641, Vec::new());
    glyphs[263] = make_rect(500, false);
    glyphs[640] = make_rect(500, false);
    let comp_start = glyphs.len() as u16;
    // comp_start: (1 without USE_MY_METRICS, 2 with overlap)
    glyphs.push(composite(1, false, 2, false));
    // comp_start + 1: (1 WITH USE_MY_METRICS, 3 without) -> tests delayed USE_MY_METRICS upgrade
    glyphs.push(composite(1, true, 3, false));
    // comp_start + 2..4: genuine 2-way collision & eviction on bucket 277 (30, 263, 640)
    glyphs.push(composite(30, false, 263, false));
    glyphs.push(composite(640, true, 30, false));
    // Additional composites wrapping the 16,384-point ring
    for pair in 0..17u16 {
        let a = 1 + (pair * 2) % 35;
        let b = 1 + (pair * 2 + 1) % 35;
        glyphs.push(composite(a, pair % 2 == 0, b, false));
    }

    let n_glyphs = glyphs.len() as u16;
    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes());
    let mut maxp = vec![0u8; 32];
    maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    maxp[4..6].copy_from_slice(&n_glyphs.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea[34..36].copy_from_slice(&n_glyphs.to_be_bytes());
    let mut hmtx = Vec::new();
    for g in 0..n_glyphs {
        hmtx.extend_from_slice(&(500u16 + g).to_be_bytes());
        hmtx.extend_from_slice(&((g as i16) * 3 - 20).to_be_bytes());
    }
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in &glyphs {
        loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
        glyf.extend_from_slice(g);
    }
    loca.extend_from_slice(&u32::try_from(glyf.len()).unwrap().to_be_bytes());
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
    let mut gvar = vec![0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let shared_off = 20 + (usize::from(n_glyphs) + 1) * 4;
    gvar[8..12].copy_from_slice(&(shared_off as u32).to_be_bytes());
    gvar[12..14].copy_from_slice(&n_glyphs.to_be_bytes());
    gvar[14..16].copy_from_slice(&1u16.to_be_bytes()); // long offsets
    let data_off = shared_off + 2;
    gvar[16..20].copy_from_slice(&(data_off as u32).to_be_bytes());
    gvar.resize(data_off, 0);
    gvar[shared_off..shared_off + 2].copy_from_slice(&0x4000i16.to_be_bytes());
    for g in 0..n_glyphs {
        let off = gvar.len() - data_off;
        gvar[20 + usize::from(g) * 4..24 + usize::from(g) * 4]
            .copy_from_slice(&(off as u32).to_be_bytes());
        if (1..=35).contains(&g) || g == 263 || g == 640 {
            // 504 points all delta +3 on x, +2 on y
            let mut deltas = Vec::new();
            let mut rem = 504usize;
            while rem > 0 {
                let n = rem.min(64);
                deltas.push((n - 1) as u8);
                deltas.extend(core::iter::repeat_n(3u8, n));
                rem -= n;
            }
            let mut rem = 504usize;
            while rem > 0 {
                let n = rem.min(64);
                deltas.push((n - 1) as u8);
                deltas.extend(core::iter::repeat_n(2u8, n));
                rem -= n;
            }
            let mut chunk = vec![0, 1, 0, 8];
            chunk.extend_from_slice(&(deltas.len() as u16).to_be_bytes());
            chunk.extend_from_slice(&0u16.to_be_bytes());
            chunk.extend_from_slice(&deltas);
            gvar.extend_from_slice(&chunk);
        }
    }
    let end = gvar.len() - data_off;
    gvar[20 + usize::from(n_glyphs) * 4..24 + usize::from(n_glyphs) * 4]
        .copy_from_slice(&(end as u32).to_be_bytes());

    let mut tables = vec![
        (b"fvar", fvar),
        (b"glyf", glyf),
        (b"gvar", gvar),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    tables.sort_by_key(|(t, _)| **t);
    let bytes = sfnt(&tables);
    let font1 = Font::new(&bytes, 0).unwrap();
    let copy_bytes = bytes.clone();
    let font2 = Font::new(&copy_bytes, 0).unwrap();

    let mut loc_500 = Location::new(
        &font1,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 500.0,
        }],
    );
    loc_500.prepare(&font1);
    let mut loc_800 = Location::new(
        &font1,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 800.0,
        }],
    );
    loc_800.prepare(&font1);

    let o_def = Outlines::new(font1.default_instance());
    let o_500 = Outlines::new(font1.instance(&loc_500));
    let o_800 = Outlines::new(font1.instance(&loc_800));
    let loc_f2 = Location::new(
        &font2,
        None,
        &[Variation {
            tag: Tag::new(b"wght"),
            value: 650.0,
        }],
    );
    let o_f2 = Outlines::new(font2.instance(&loc_f2));

    let mut reused = Scratch::default();
    for (outlines, scale) in [
        (&o_500, Scale::Unscaled),
        (&o_500, Scale::pixels(&font1, 48, 48)),
        (&o_800, Scale::pixels(&font1, 48, 48)),
        (&o_def, Scale::Unscaled),
        (&o_f2, Scale::Unscaled),
    ] {
        // Two full passes on reused `Scratch` across all composite glyphs (including ring wrap & collisions).
        for _ in 0..2 {
            for gid in u32::from(comp_start)..u32::from(n_glyphs) {
                let mut fresh = Scratch::default();
                let mut cmds_reused = Vec::new();
                let mut cmds_fresh = Vec::new();
                let info_r = outlines
                    .draw(
                        GlyphId(gid),
                        scale,
                        &mut reused,
                        &mut FnPen(|c| cmds_reused.push(c)),
                    )
                    .unwrap();
                let info_f = outlines
                    .draw(
                        GlyphId(gid),
                        scale,
                        &mut fresh,
                        &mut FnPen(|c| cmds_fresh.push(c)),
                    )
                    .unwrap();
                assert_eq!(info_r, info_f, "draw info gid={gid} scale={scale:?}");
                assert_eq!(
                    cmds_reused, cmds_fresh,
                    "draw cmds gid={gid} scale={scale:?}"
                );

                let load_r = outlines.load(GlyphId(gid), scale, &mut reused).unwrap();
                let load_f = outlines.load(GlyphId(gid), scale, &mut fresh).unwrap();
                assert_eq!(load_r, load_f, "load info gid={gid} scale={scale:?}");
                assert_eq!(reused.points(), fresh.points(), "points gid={gid}");
                assert_eq!(reused.point_tags(), fresh.point_tags(), "tags gid={gid}");
                assert_eq!(
                    reused.contour_ends(),
                    fresh.contour_ends(),
                    "ends gid={gid}"
                );
            }
        }
    }

    // Real variable fonts parity check (Unscaled and 48px at wght=500).
    let root = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"));
    for rel in [
        "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
        "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
    ] {
        let path = root.join(rel);
        let Ok(data) = std::fs::read(&path) else {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "missing {}",
                path.display()
            );
            continue;
        };
        let font = Font::new(&data, 0).unwrap();
        let mut loc = Location::new(
            &font,
            None,
            &[Variation {
                tag: Tag::new(b"wght"),
                value: 500.0,
            }],
        );
        loc.prepare(&font);
        let outlines = Outlines::new(font.instance(&loc));
        let mut reused = Scratch::default();
        for scale in [Scale::Unscaled, Scale::pixels(&font, 48, 48)] {
            for gid in 0..font.num_glyphs() {
                let mut fresh = Scratch::default();
                let mut cmds_r = Vec::new();
                let mut cmds_f = Vec::new();
                let r1 = outlines.draw(
                    GlyphId(gid),
                    scale,
                    &mut reused,
                    &mut FnPen(|c| cmds_r.push(c)),
                );
                let r2 = outlines.draw(
                    GlyphId(gid),
                    scale,
                    &mut fresh,
                    &mut FnPen(|c| cmds_f.push(c)),
                );
                assert_eq!(r1, r2, "{rel} gid={gid} scale={scale:?}");
                assert_eq!(cmds_r, cmds_f, "{rel} cmds gid={gid} scale={scale:?}");
            }
        }
    }
}

#[test]
fn adr0450_i2_composite_child_cache_limits_and_errors() {
    use sofel_font::read::Tag;
    use sofel_font::var::Location;
    use sofel_outline::Outlines;

    let big_rect = {
        let pts: Vec<_> = (0..1200)
            .map(|i| Pt::On((i % 100) as i16, (i / 100) as i16))
            .collect();
        simple_glyph(&[&pts], false, &[])
    };
    // Composite referencing big_rect 55 times -> 55 * 1200 = 66,000 > MAX_POINTS (65,535).
    let mut overflow_comp = Buf::new().i16(-1).i16(0).i16(0).i16(100).i16(100);
    for i in 0..55 {
        let more = if i + 1 < 55 { 0x0020 } else { 0 };
        overflow_comp = overflow_comp.u16(0x0002 | more).u16(1).u8(0).u8(0);
    }
    // Deep composite chain (> 100 depth) hitting simple child 1 at depth 101.
    let mut glyphs = vec![Vec::new(), big_rect, overflow_comp.done()];
    for d in 0..105u16 {
        let target = if d == 0 { 1 } else { 2 + d };
        glyphs.push(
            Buf::new()
                .i16(-1)
                .i16(0)
                .i16(0)
                .i16(100)
                .i16(100)
                .u16(0x0002)
                .u16(target)
                .u8(0)
                .u8(0)
                .done(),
        );
    }
    // Composite with only 2 refs to warm cache for gid 1, then hit overflow_comp (gid 2).
    let warm_comp = glyphs.len() as u32;
    glyphs.push(
        Buf::new()
            .i16(-1)
            .i16(0)
            .i16(0)
            .i16(100)
            .i16(100)
            .u16(0x0002)
            .u16(1)
            .u8(0)
            .u8(0)
            .done(),
    );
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
    let bytes = glyph_font_with(&glyphs, false, false, vec![(b"fvar", fvar)]);
    let font = Font::new(&bytes, 0).unwrap();
    let outlines = Outlines::new(font.default_instance());

    let mut reused = Scratch::default();
    let mut fresh = Scratch::default();
    // Warm gid 1 into cache via warm_comp.
    outlines
        .draw(
            GlyphId(warm_comp),
            Scale::Unscaled,
            &mut reused,
            &mut FnPen(|_| {}),
        )
        .unwrap();

    // Point-limit overflow must match fresh error.
    let err_r = outlines.draw(GlyphId(2), Scale::Unscaled, &mut reused, &mut FnPen(|_| {}));
    let err_f = outlines.draw(GlyphId(2), Scale::Unscaled, &mut fresh, &mut FnPen(|_| {}));
    assert_eq!(err_r, Err(OutlineError::InvalidOutline));
    assert_eq!(err_r, err_f);

    // Recursion depth limit must match fresh error even when gid 1 is cached.
    let deep_gid = warm_comp - 1;
    let err_deep_r = outlines.draw(
        GlyphId(deep_gid),
        Scale::Unscaled,
        &mut reused,
        &mut FnPen(|_| {}),
    );
    let err_deep_f = outlines.draw(
        GlyphId(deep_gid),
        Scale::Unscaled,
        &mut fresh,
        &mut FnPen(|_| {}),
    );
    assert_eq!(err_deep_r, Err(OutlineError::InvalidComposite));
    assert_eq!(err_deep_r, err_deep_f);

    // Location with ft_error must bypass cache and return InvalidOutline even if cached at default.
    let err_loc = Location::named_instance(&font, 99);
    assert!(err_loc.ft_error().is_some());
    let outlines_err = Outlines::new(font.instance(&err_loc));
    let res_err = outlines_err.draw(
        GlyphId(warm_comp),
        Scale::Unscaled,
        &mut reused,
        &mut FnPen(|_| {}),
    );
    let res_err_fresh = outlines_err.draw(
        GlyphId(warm_comp),
        Scale::Unscaled,
        &mut fresh,
        &mut FnPen(|_| {}),
    );
    assert_eq!(res_err, res_err_fresh);
    let _ = Tag::new(b"glyf");
}
